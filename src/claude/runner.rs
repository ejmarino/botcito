//! The Claude Code chat backend: checks the setup, starts `claude` when the
//! chat opens (and asks it for its commands and models), pumps its lines
//! through [`SessionState`], and restarts it with `--resume` if it exits.

use super::memory_tool;
use super::process::{Auth, ClaudeProcess, ProcessEvent, child_env};
use super::prompt::{self, PromptParts, RunFile};
use super::protocol::parse_line;
use super::session::{SessionState, default_plans_dir};
use super::setup::{self, Ready, SetupProblem};
use crate::chat::agent::AgentEvent;
use crate::chat::backend::{ChatBackend, Command, Session, SessionConfig};
use crate::config::{ClaudeMode, ClaudeSettings};
use futures::channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use futures::{FutureExt, StreamExt};
use gpui::App;
use std::path::{Path, PathBuf};

pub struct ClaudeBackend;

impl ChatBackend for ClaudeBackend {
    fn open(&self, cfg: SessionConfig, cx: &mut App) -> (Session, UnboundedReceiver<AgentEvent>) {
        let settings = cx.global::<crate::app::AppState>().config.claude.clone();
        let (cmd_tx, cmd_rx) = unbounded();
        let (tx, rx) = unbounded();
        cx.background_executor()
            .spawn(run(cfg, settings, cmd_rx, tx))
            .detach();
        (Session::new(cmd_tx), rx)
    }
}

/// A random version-4 UUID, for `--session-id`.
pub fn new_session_id() -> String {
    let mut b: [u8; 16] = std::array::from_fn(|_| fastrand::u8(..));
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let h: String = b.iter().map(|x| format!("{x:02x}")).collect();
    format!(
        "{}-{}-{}-{}-{}",
        &h[0..8],
        &h[8..12],
        &h[12..16],
        &h[16..20],
        &h[20..32]
    )
}

/// Files a `claude` process is started with.
pub struct LaunchFiles<'a> {
    /// The appended system prompt (too long for a `cmd /c` command line).
    pub prompt: &'a Path,
    /// The `--mcp-config` file declaring the memory server; `None` in
    /// temporary conversations, which never write memory.
    pub mcp: Option<&'a Path>,
    /// `%APPDATA%\botcito\pets`: Claude's file tools may not write there.
    pub pets_root: &'a Path,
}

/// A path in the form the CLI's permission rules match against: `//c/Users/...`
/// for `C:\Users\...` (absolute, forward slashes, lower-case drive).
pub fn rule_path(path: &Path) -> String {
    let p = path.to_string_lossy().replace('\\', "/");
    let p = p.trim_end_matches('/');
    let b = p.as_bytes();
    if b.len() >= 2 && b[1] == b':' && b[0].is_ascii_alphabetic() {
        format!("//{}{}", (b[0] as char).to_ascii_lowercase(), &p[2..])
    } else {
        format!("/{p}")
    }
}

/// `--disallowedTools` rules: no file tool may write in the pets folder.
pub fn deny_rules(pets_root: &Path) -> Vec<String> {
    let dir = rule_path(pets_root);
    ["Edit", "Write", "MultiEdit", "NotebookEdit"]
        .iter()
        .map(|t| format!("{t}({dir}/**)"))
        .collect()
}

/// Command-line arguments for one `claude` process.
pub fn launch_args(
    cfg: &SessionConfig,
    files: &LaunchFiles,
    session_id: &str,
    resume: bool,
) -> Vec<String> {
    let mut a: Vec<String> = [
        "-p",
        "--input-format",
        "stream-json",
        "--output-format",
        "stream-json",
        "--verbose",
        "--include-partial-messages",
        "--permission-prompt-tool",
        "stdio",
        "--permission-mode",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    a.push(
        cfg.permission_mode
            .clone()
            .unwrap_or_else(|| "default".into()),
    );
    a.push("--append-system-prompt-file".into());
    a.push(files.prompt.to_string_lossy().into_owned());
    if let Some(mcp) = files.mcp {
        a.push("--mcp-config".into());
        a.push(mcp.to_string_lossy().into_owned());
        a.push("--allowedTools".into());
        a.extend(memory_tool::allowed_tools());
    }
    a.push("--disallowedTools".into());
    a.extend(deny_rules(files.pets_root));
    if resume {
        a.push("--resume".into());
    } else {
        a.push("--session-id".into());
    }
    a.push(session_id.into());
    if cfg.temporary {
        a.push("--no-session-persistence".into());
    }
    if let Some(m) = &cfg.model {
        a.push("--model".into());
        a.push(m.clone());
    }
    a
}

struct Live {
    process: ClaudeProcess,
    lines: UnboundedReceiver<ProcessEvent>,
    state: SessionState,
    /// Removed when the process ends (when `Live` is dropped).
    _prompt: RunFile,
    _mcp: Option<RunFile>,
}

/// Writes the pet's prompt, built from its current files, to `run\`.
fn write_prompt(cfg: &SessionConfig, run_dir: &Path, session_id: &str) -> std::io::Result<RunFile> {
    let pet = crate::pet_data::PetData::open(&cfg.pet_id);
    let parts = PromptParts::read(&pet, &cfg.pet_name, &cfg.personality_seed, cfg.temporary);
    RunFile::write(
        run_dir,
        &format!("{session_id}.prompt.md"),
        &prompt::build(&parts),
    )
}

enum Input {
    Cmd(Option<Command>),
    Proc(Option<ProcessEvent>),
}

/// Starts `claude` and sends `initialize` (commands and models for the UI).
/// The prompt is rebuilt at every start, so edits apply to the next one.
fn start(
    ready: &Ready,
    cfg: &SessionConfig,
    run_dir: &Path,
    session_id: &str,
    resume: bool,
    auth: &Auth,
) -> std::io::Result<Live> {
    let prompt = write_prompt(cfg, run_dir, session_id)?;
    // Temporary conversations read memory but get no tool to change it.
    let mcp = if cfg.temporary {
        None
    } else {
        Some(RunFile::write(
            run_dir,
            &format!("{session_id}.mcp.json"),
            &memory_tool::mcp_config(),
        )?)
    };
    let pets_root = crate::pet_data::default_root();
    let files = LaunchFiles {
        prompt: prompt.path(),
        mcp: mcp.as_ref().map(RunFile::path),
        pets_root: &pets_root,
    };
    let args = launch_args(cfg, &files, session_id, resume);
    let env = child_env(std::env::vars(), auth);
    let (process, lines) = ClaudeProcess::spawn(&ready.program, &args, &cfg.cwd, env)?;
    let mut state = SessionState::new(Some(cfg.cwd.clone()), default_plans_dir());
    if !cfg.temporary {
        let pet = crate::pet_data::PetData::open(&cfg.pet_id);
        state = state.with_memory(memory_tool::MemoryServer::new(pet));
    }
    process.send(state.initialize());
    Ok(Live {
        process,
        lines,
        state,
        _prompt: prompt,
        _mcp: mcp,
    })
}

async fn run(
    mut cfg: SessionConfig,
    settings: ClaudeSettings,
    mut cmds: UnboundedReceiver<Command>,
    tx: UnboundedSender<AgentEvent>,
) {
    if !cfg.cwd.is_dir() {
        let _ = tx.unbounded_send(AgentEvent::Setup(SetupProblem::FolderMissing(
            cfg.cwd.clone(),
        )));
        return;
    }
    let ready: Ready = match setup::check(&settings) {
        Ok(r) => r,
        Err(p) => {
            let _ = tx.unbounded_send(AgentEvent::Setup(p));
            return;
        }
    };
    // Plan mode never passes a key (child_env also strips any inherited one);
    // API key mode reads it from Credential Manager now, only for this process.
    let auth = match settings.mode {
        ClaudeMode::Plan => Auth::Plan,
        ClaudeMode::ApiKey => match super::credentials::read(super::credentials::TARGET) {
            Some(key) => Auth::ApiKey(key),
            None => {
                let _ = tx.unbounded_send(AgentEvent::Setup(SetupProblem::NoApiKey));
                return;
            }
        },
    };
    // `has_turn`: a message was sent under this id, so a restart must resume it.
    let session_id = cfg.session_id.clone();
    let run_dir: PathBuf = prompt::default_run_dir();
    let mut has_turn = cfg.resume;
    // Start now, so the "/" list has the commands before the first message.
    let mut live: Option<Live> = start(&ready, &cfg, &run_dir, &session_id, has_turn, &auth).ok();
    let mut turn_active = false;

    loop {
        let input = match live.as_mut() {
            Some(l) => futures::select_biased! {
                p = l.lines.next().fuse() => Input::Proc(p),
                c = cmds.next().fuse() => Input::Cmd(c),
            },
            None => Input::Cmd(cmds.next().await),
        };
        match input {
            // The chat window closed the session: dropping `live` ends claude.
            Input::Cmd(None) => return,
            Input::Cmd(Some(cmd)) => match cmd {
                Command::Send(text) => {
                    if live.is_none() {
                        match start(&ready, &cfg, &run_dir, &session_id, has_turn, &auth) {
                            Ok(l) => live = Some(l),
                            Err(e) => {
                                let _ = tx.unbounded_send(AgentEvent::TurnFailed(e.to_string()));
                                continue;
                            }
                        }
                    }
                    let l = live.as_mut().unwrap();
                    let line = l.state.user_message(&text);
                    turn_active = l.process.send(line);
                    // A temporary session is not on disk: it can never be resumed.
                    has_turn = !cfg.temporary;
                    if !turn_active {
                        let _ = tx.unbounded_send(AgentEvent::TurnFailed(crate::i18n::t(
                            "chat.error.dropped",
                        )));
                    }
                }
                Command::Answer(id, answer) => {
                    if let Some(l) = live.as_mut() {
                        for line in l.state.answer(&id, answer) {
                            l.process.send(line);
                        }
                    }
                }
                Command::Interrupt => {
                    if let Some(l) = live.as_mut() {
                        let line = l.state.interrupt();
                        l.process.send(line);
                    }
                }
                Command::SetModel(m) => {
                    // Kept for restarts too.
                    cfg.model = Some(m.clone());
                    if let Some(l) = live.as_mut() {
                        let line = l.state.set_model(&m);
                        l.process.send(line);
                    }
                }
                Command::SetPermissionMode(m) => {
                    cfg.permission_mode = Some(m.clone());
                    if let Some(l) = live.as_mut() {
                        let line = l.state.set_permission_mode(&m);
                        l.process.send(line);
                    }
                }
            },
            Input::Proc(Some(ProcessEvent::Line(line))) => {
                let Some(msg) = parse_line(&line) else {
                    continue;
                };
                let l = live.as_mut().unwrap();
                let out = l.state.feed(msg);
                for r in out.replies {
                    l.process.send(r);
                }
                for ev in out.events {
                    if matches!(
                        ev,
                        AgentEvent::TurnDone | AgentEvent::TurnFailed(_) | AgentEvent::TurnStopped
                    ) {
                        turn_active = false;
                    }
                    if tx.unbounded_send(ev).is_err() {
                        return;
                    }
                }
            }
            Input::Proc(exit) => {
                // claude exited on its own. The next message starts it again
                // (with --resume once a message was sent), so the conversation continues.
                let (code, stderr) = match exit {
                    Some(ProcessEvent::Exited { code, stderr }) => (code, stderr),
                    _ => (None, String::new()),
                };
                live = None;
                let error = (turn_active || code != Some(0)).then(|| exit_message(code, &stderr));
                turn_active = false;
                if tx.unbounded_send(AgentEvent::Exited { error }).is_err() {
                    return;
                }
            }
        }
    }
}

/// A short, readable reason for an unexpected exit: the last stderr lines.
fn exit_message(code: Option<i32>, stderr: &str) -> String {
    let tail: Vec<&str> = stderr
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .rev()
        .take(3)
        .collect();
    let tail: Vec<&str> = tail.into_iter().rev().collect();
    match (code, tail.is_empty()) {
        (_, false) => tail.join("\n"),
        (Some(c), true) => crate::i18n::tf("chat.error.exit_code", &[("code", &c.to_string())]),
        (None, true) => crate::i18n::t("chat.error.dropped"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg() -> SessionConfig {
        SessionConfig {
            pet_name: "Otto".into(),
            pet_id: "otto".into(),
            personality_seed: "Seed".into(),
            cwd: r"C:\work".into(),
            session_id: "abc".into(),
            resume: false,
            temporary: false,
            model: Some("haiku".into()),
            permission_mode: None,
        }
    }

    #[test]
    fn session_ids_are_v4_uuids() {
        let id = new_session_id();
        assert_eq!(id.len(), 36);
        assert_eq!(&id[14..15], "4");
        assert!(matches!(&id[19..20], "8" | "9" | "a" | "b"));
        assert_ne!(id, new_session_id());
    }

    fn files() -> LaunchFiles<'static> {
        LaunchFiles {
            prompt: Path::new(r"C:\data\run\abc.prompt.md"),
            mcp: Some(Path::new(r"C:\data\run\abc.mcp.json")),
            pets_root: Path::new(r"C:\Users\Ana Paz\AppData\Roaming\botcito\pets"),
        }
    }

    #[test]
    fn rule_paths_use_the_cli_form() {
        assert_eq!(
            rule_path(Path::new(r"C:\Users\Ana Paz\AppData\Roaming\botcito\pets\")),
            "//c/Users/Ana Paz/AppData/Roaming/botcito/pets"
        );
        assert_eq!(rule_path(Path::new("/home/u/pets")), "//home/u/pets");
        assert_eq!(
            deny_rules(Path::new(r"D:\x")),
            [
                "Edit(//d/x/**)",
                "Write(//d/x/**)",
                "MultiEdit(//d/x/**)",
                "NotebookEdit(//d/x/**)"
            ]
        );
    }

    /// The values after `flag`, up to the next flag.
    fn values<'a>(a: &'a [String], flag: &str) -> Vec<&'a str> {
        let Some(i) = a.iter().position(|x| x == flag) else {
            return Vec::new();
        };
        a[i + 1..]
            .iter()
            .take_while(|x| !x.starts_with("--"))
            .map(String::as_str)
            .collect()
    }

    #[test]
    fn normal_sessions_get_the_memory_server_and_all_get_deny_rules() {
        let a = launch_args(&cfg(), &files(), "abc", false);
        assert_eq!(values(&a, "--mcp-config"), [r"C:\data\run\abc.mcp.json"]);
        assert_eq!(
            values(&a, "--allowedTools"),
            ["mcp__botcito__remember", "mcp__botcito__forget"]
        );
        let deny = values(&a, "--disallowedTools");
        assert_eq!(deny.len(), 4);
        assert!(deny.contains(&"Edit(//c/Users/Ana Paz/AppData/Roaming/botcito/pets/**)"));
        assert!(deny.contains(&"Write(//c/Users/Ana Paz/AppData/Roaming/botcito/pets/**)"));
        // Temporary: no memory server, no allowed tools, same deny rules.
        let temp = SessionConfig {
            temporary: true,
            ..cfg()
        };
        let files = LaunchFiles {
            mcp: None,
            ..files()
        };
        let t = launch_args(&temp, &files, "abc", false);
        assert!(!t.contains(&"--mcp-config".to_string()));
        assert!(!t.contains(&"--allowedTools".to_string()));
        assert_eq!(values(&t, "--disallowedTools"), deny);
    }

    #[test]
    fn first_launch_and_resume_args() {
        let files = LaunchFiles {
            mcp: None,
            ..files()
        };
        let a = launch_args(&cfg(), &files, "abc", false);
        let pos = |k: &str| a.iter().position(|x| x == k).unwrap();
        assert_eq!(
            a[pos("--append-system-prompt-file") + 1],
            r"C:\data\run\abc.prompt.md"
        );
        assert!(!a.contains(&"--append-system-prompt".to_string()));
        assert_eq!(a[pos("--permission-prompt-tool") + 1], "stdio");
        assert_eq!(a[pos("--permission-mode") + 1], "default");
        assert_eq!(a[pos("--session-id") + 1], "abc");
        assert_eq!(a[pos("--model") + 1], "haiku");
        assert!(!a.contains(&"--allowedTools".to_string()));
        assert!(!a.contains(&"--resume".to_string()));
        assert!(!a.contains(&"--no-session-persistence".to_string()));
        let temp = SessionConfig {
            temporary: true,
            ..cfg()
        };
        assert!(
            launch_args(&temp, &files, "abc", false)
                .contains(&"--no-session-persistence".to_string())
        );
        let a = launch_args(&cfg(), &files, "abc", true);
        assert!(a.contains(&"--resume".to_string()));
        assert!(!a.contains(&"--session-id".to_string()));
    }

    #[test]
    fn exit_message_prefers_stderr() {
        assert_eq!(exit_message(Some(1), "a\n\nb\nc\nd\n"), "b\nc\nd");
    }
}
