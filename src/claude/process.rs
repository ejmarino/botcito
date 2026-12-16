//! The `claude` child process: spawning (no console window, inside a Job
//! Object so it dies with Botcito), a stdout line reader, a stdin writer and
//! a short stderr tail for error messages.

use futures::channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};

/// How Claude is paid for in this process.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Auth {
    /// The user's own Claude Code sign-in. No credential is added.
    Plan,
    /// An Anthropic Console key, passed only to this process (tasks section 7).
    #[allow(dead_code)]
    ApiKey(String),
}

/// Variables removed from the inherited environment in plan mode, so a stray
/// key does not silently switch the user to API billing.
const KEY_VARS: &[&str] = &["ANTHROPIC_API_KEY", "ANTHROPIC_AUTH_TOKEN"];
pub const ENTRYPOINT_VAR: &str = "CLAUDE_CODE_ENTRYPOINT";
pub const ENTRYPOINT: &str = "botcito";

/// The child's environment: the inherited one, minus key variables, plus the
/// entrypoint and (in API key mode) the key. Names compare case-insensitively,
/// as Windows does.
pub fn child_env(
    inherited: impl IntoIterator<Item = (String, String)>,
    auth: &Auth,
) -> Vec<(String, String)> {
    let drop = |k: &str| {
        KEY_VARS.iter().any(|v| v.eq_ignore_ascii_case(k)) || k.eq_ignore_ascii_case(ENTRYPOINT_VAR)
    };
    let mut env: Vec<(String, String)> = inherited.into_iter().filter(|(k, _)| !drop(k)).collect();
    env.push((ENTRYPOINT_VAR.into(), ENTRYPOINT.into()));
    if let Auth::ApiKey(key) = auth {
        env.push(("ANTHROPIC_API_KEY".into(), key.clone()));
    }
    env
}

/// What the reader thread reports.
#[derive(Debug)]
pub enum ProcessEvent {
    Line(String),
    /// stdout closed and the process ended. `stderr` is the last part of it.
    Exited {
        code: Option<i32>,
        stderr: String,
    },
}

const STDERR_KEEP: usize = 64 * 1024;

pub struct ClaudeProcess {
    child: Arc<Mutex<Child>>,
    stdin: Option<std::sync::mpsc::Sender<String>>,
    #[cfg(windows)]
    _job: Option<job::Job>,
}

impl ClaudeProcess {
    /// Starts `program args...` in `cwd`. Lines and the exit arrive on the
    /// returned receiver.
    pub fn spawn(
        program: &Path,
        args: &[String],
        cwd: &Path,
        env: Vec<(String, String)>,
    ) -> std::io::Result<(Self, UnboundedReceiver<ProcessEvent>)> {
        let mut cmd = command_for(program);
        cmd.args(args)
            .current_dir(cwd)
            .env_clear()
            .envs(env)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = cmd.spawn()?;
        #[cfg(windows)]
        let job = job::Job::kill_on_close()
            .and_then(|j| j.assign(&child).map(|_| j))
            .ok();
        let stdout = child.stdout.take().expect("piped stdout");
        let stderr = child.stderr.take().expect("piped stderr");
        let mut stdin = child.stdin.take().expect("piped stdin");
        let child = Arc::new(Mutex::new(child));

        let tail = Arc::new(Mutex::new(VecDeque::<u8>::new()));
        {
            let tail = tail.clone();
            std::thread::spawn(move || {
                let mut r = BufReader::new(stderr);
                let mut buf = [0u8; 4096];
                while let Ok(n) = r.read(&mut buf) {
                    if n == 0 {
                        break;
                    }
                    let mut t = tail.lock().unwrap();
                    t.extend(&buf[..n]);
                    while t.len() > STDERR_KEEP {
                        t.pop_front();
                    }
                }
            });
        }

        let (tx, rx) = unbounded();
        {
            let child = child.clone();
            std::thread::spawn(move || read_stdout(stdout, tx, child, tail));
        }

        let (in_tx, in_rx) = std::sync::mpsc::channel::<String>();
        std::thread::spawn(move || {
            for line in in_rx {
                if stdin.write_all(line.as_bytes()).is_err()
                    || stdin.write_all(b"\n").is_err()
                    || stdin.flush().is_err()
                {
                    break;
                }
            }
            // Dropping stdin tells claude there is no more input.
        });

        Ok((
            Self {
                child,
                stdin: Some(in_tx),
                #[cfg(windows)]
                _job: job,
            },
            rx,
        ))
    }

    /// Queues one line for stdin. Returns false once the process is gone.
    pub fn send(&self, line: String) -> bool {
        self.stdin.as_ref().is_some_and(|s| s.send(line).is_ok())
    }
}

impl Drop for ClaudeProcess {
    fn drop(&mut self) {
        // Close stdin, then end the process (the Job takes its children too).
        self.stdin.take();
        if let Ok(mut c) = self.child.lock() {
            let _ = c.kill();
        }
    }
}

fn read_stdout(
    stdout: impl Read,
    tx: UnboundedSender<ProcessEvent>,
    child: Arc<Mutex<Child>>,
    tail: Arc<Mutex<VecDeque<u8>>>,
) {
    let mut r = BufReader::new(stdout);
    let mut line = Vec::new();
    loop {
        line.clear();
        match r.read_until(b'\n', &mut line) {
            Ok(0) | Err(_) => break,
            Ok(_) => {
                let text = String::from_utf8_lossy(&line).trim_end().to_string();
                if !text.is_empty() && tx.unbounded_send(ProcessEvent::Line(text)).is_err() {
                    break;
                }
            }
        }
    }
    // stdout closed: the process is ending; wait briefly for its code.
    let mut code = None;
    for _ in 0..50 {
        if let Ok(Some(s)) = child.lock().unwrap().try_wait() {
            code = s.code();
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    // Give the stderr thread a moment to drain.
    std::thread::sleep(std::time::Duration::from_millis(50));
    let stderr = {
        let t = tail.lock().unwrap();
        let bytes: Vec<u8> = t.iter().copied().collect();
        String::from_utf8_lossy(&bytes).to_string()
    };
    let _ = tx.unbounded_send(ProcessEvent::Exited { code, stderr });
}

/// `.cmd`/`.bat` shims (npm installs) must run through `cmd /c`.
fn command_for(program: &Path) -> Command {
    let ext = program
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    if ext == "cmd" || ext == "bat" {
        let mut c = Command::new("cmd");
        c.arg("/d").arg("/s").arg("/c").arg(program);
        c
    } else {
        Command::new(program)
    }
}

/// Runs `program args` to completion with a timeout; returns stdout.
pub fn run_capture(program: &Path, args: &[&str], timeout: std::time::Duration) -> Option<String> {
    let mut cmd = command_for(program);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let mut child = cmd.spawn().ok()?;
    let mut out = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = out.read_to_string(&mut s);
        s
    });
    let start = std::time::Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if start.elapsed() < timeout => {
                std::thread::sleep(std::time::Duration::from_millis(25))
            }
            _ => {
                let _ = child.kill();
                return None;
            }
        }
    }
    reader.join().ok()
}

/// Opens a new terminal window running `program args` in `cwd`: Windows
/// Terminal when installed, a console window otherwise.
pub fn open_terminal(program: &Path, args: &[&str], cwd: &Path) -> std::io::Result<()> {
    let wt = which("wt.exe");
    let mut cmd = if let Some(wt) = wt {
        let mut c = Command::new(wt);
        c.arg("-d").arg(cwd).arg(program).args(args);
        c
    } else {
        let mut c = Command::new("cmd");
        c.arg("/c")
            .arg("start")
            .arg("")
            .arg("/D")
            .arg(cwd)
            .arg("cmd")
            .arg("/k")
            .arg(program)
            .args(args);
        c
    };
    cmd.current_dir(cwd).spawn().map(|_| ())
}

/// Finds `name` on PATH.
pub fn which(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|d| d.join(name))
        .find(|p| p.is_file())
}

#[cfg(windows)]
mod job {
    use std::os::windows::io::AsRawHandle;
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
        SetInformationJobObject,
    };
    use windows::core::PCWSTR;

    /// A Job Object that kills its processes when its last handle closes,
    /// including when Botcito itself dies.
    pub struct Job(HANDLE);

    impl Job {
        pub fn kill_on_close() -> windows::core::Result<Self> {
            unsafe {
                let h = CreateJobObjectW(None, PCWSTR::null())?;
                let job = Job(h);
                let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
                info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                SetInformationJobObject(
                    h,
                    JobObjectExtendedLimitInformation,
                    &info as *const _ as *const core::ffi::c_void,
                    std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                )?;
                Ok(job)
            }
        }

        pub fn assign(&self, child: &std::process::Child) -> windows::core::Result<()> {
            unsafe { AssignProcessToJobObject(self.0, HANDLE(child.as_raw_handle())) }
        }
    }

    impl Drop for Job {
        fn drop(&mut self) {
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }

    // The handle is only used to close it.
    unsafe impl Send for Job {}
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn plan_mode_strips_keys_and_sets_entrypoint() {
        let out = child_env(
            env(&[
                ("PATH", "C:\\bin"),
                ("anthropic_api_key", "sk-stray"),
                ("ANTHROPIC_AUTH_TOKEN", "tok"),
                ("CLAUDE_CODE_ENTRYPOINT", "cli"),
            ]),
            &Auth::Plan,
        );
        assert!(out.iter().any(|(k, v)| k == "PATH" && v == "C:\\bin"));
        assert!(
            !out.iter()
                .any(|(k, _)| k.eq_ignore_ascii_case("ANTHROPIC_API_KEY"))
        );
        assert!(!out.iter().any(|(k, _)| k == "ANTHROPIC_AUTH_TOKEN"));
        let entry: Vec<_> = out.iter().filter(|(k, _)| k == ENTRYPOINT_VAR).collect();
        assert_eq!(entry.len(), 1);
        assert_eq!(entry[0].1, "botcito");
    }

    #[test]
    fn api_key_mode_passes_only_our_key() {
        let out = child_env(
            env(&[("ANTHROPIC_API_KEY", "sk-stray")]),
            &Auth::ApiKey("sk-ours".into()),
        );
        let keys: Vec<_> = out
            .iter()
            .filter(|(k, _)| k == "ANTHROPIC_API_KEY")
            .map(|(_, v)| v.as_str())
            .collect();
        assert_eq!(keys, vec!["sk-ours"]);
    }
}
