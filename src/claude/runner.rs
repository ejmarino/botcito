//! The Claude Code chat backend: checks the setup, starts `claude` when the
//! chat opens (and asks it for its commands and models), pumps its lines
//! through [`SessionState`], and restarts it with `--resume` if it exits.

use super::process::{Auth, ClaudeProcess, ProcessEvent, child_env};
use super::protocol::parse_line;
use super::session::{SessionState, default_plans_dir};
use super::setup::{self, Ready, SetupProblem};
use crate::chat::agent::AgentEvent;
use crate::chat::backend::{ChatBackend, Command, Session, SessionConfig};
use crate::config::{ClaudeMode, ClaudeSettings};
use futures::channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use futures::{FutureExt, StreamExt};
use gpui::App;

pub struct ClaudeBackend;

impl ChatBackend for ClaudeBackend {
    fn open(&self, cfg: SessionConfig, cx: &mut App) -> (Session, UnboundedReceiver<AgentEvent>) {
        let settings = cx.global::<crate::app::AppState>().config.claude.clone();
        let persona = crate::i18n::tf("chat.persona", &[("pet", &cfg.pet_name)]);
        let (cmd_tx, cmd_rx) = unbounded();
        let (tx, rx) = unbounded();
        cx.background_executor()
            .spawn(run(cfg, settings, persona, cmd_rx, tx))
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

/// Command-line arguments for one `claude` process.
pub fn launch_args(
    cfg: &SessionConfig,
    persona: &str,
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
    a.push("--append-system-prompt".into());
    a.push(persona.into());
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
}

enum Input {
    Cmd(Option<Command>),
    Proc(Option<ProcessEvent>),
}

/// Starts `claude` and sends `initialize` (commands and models for the UI).
fn start(
    ready: &Ready,
    cfg: &SessionConfig,
    persona: &str,
    session_id: &str,
    resume: bool,
    auth: &Auth,
) -> std::io::Result<Live> {
    let args = launch_args(cfg, persona, session_id, resume);
    let env = child_env(std::env::vars(), auth);
    let (process, lines) = ClaudeProcess::spawn(&ready.program, &args, &cfg.cwd, env)?;
    let mut state = SessionState::new(Some(cfg.cwd.clone()), default_plans_dir());
    process.send(state.initialize());
    Ok(Live {
        process,
        lines,
        state,
    })
}

async fn run(
    mut cfg: SessionConfig,
    settings: ClaudeSettings,
    persona: String,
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
    let mut has_turn = cfg.resume;
    // Start now, so the "/" list has the commands before the first message.
    let mut live: Option<Live> = start(&ready, &cfg, &persona, &session_id, has_turn, &auth).ok();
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
                        match start(&ready, &cfg, &persona, &session_id, has_turn, &auth) {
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

    #[test]
    fn first_launch_and_resume_args() {
        let a = launch_args(&cfg(), "persona", "abc", false);
        let pos = |k: &str| a.iter().position(|x| x == k).unwrap();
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
            launch_args(&temp, "p", "abc", false).contains(&"--no-session-persistence".to_string())
        );
        let a = launch_args(&cfg(), "persona", "abc", true);
        assert!(a.contains(&"--resume".to_string()));
        assert!(!a.contains(&"--session-id".to_string()));
    }

    #[test]
    fn exit_message_prefers_stderr() {
        assert_eq!(exit_message(Some(1), "a\n\nb\nc\nd\n"), "b\nc\nd");
    }
}
