//! Checks before the first message: is Claude Code installed, new enough, and
//! signed in? Only the CLI's own commands are used; Botcito never reads
//! Claude's credential files.

use super::process::{run_capture, which};
use crate::config::{ClaudeMode, ClaudeSettings};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

/// Oldest Claude Code version Botcito was tested with.
pub const MIN_CLI_VERSION: (u32, u32, u32) = (2, 1, 337);
const CHECK_TIMEOUT: Duration = Duration::from_secs(10);
pub const INSTALL_URL: &str = "https://code.claude.com/docs/en/setup";

#[derive(Debug, Clone, PartialEq)]
pub enum SetupProblem {
    NotInstalled,
    TooOld {
        found: String,
        min: String,
    },
    NotSignedIn,
    NoApiKey,
    FolderMissing(PathBuf),
    /// A saved conversation whose transcript Claude Code no longer has.
    SessionGone,
    /// Anthropic rejected the API key (wrong, revoked or out of credit).
    InvalidApiKey,
}

/// A Claude Code that passed the checks.
#[derive(Debug, Clone, PartialEq)]
pub struct Ready {
    pub program: PathBuf,
    pub version: String,
}

static CACHE: Mutex<Option<Result<Ready, SetupProblem>>> = Mutex::new(None);

/// Forget the cached result ("Check again").
pub fn clear_cache() {
    *CACHE.lock().unwrap() = None;
}

/// Runs the checks (blocking: call it off the UI thread). The result is
/// cached for this run of Botcito.
pub fn check(settings: &ClaudeSettings) -> Result<Ready, SetupProblem> {
    if let Some(cached) = CACHE.lock().unwrap().clone() {
        return cached;
    }
    let result = check_uncached(settings);
    *CACHE.lock().unwrap() = Some(result.clone());
    result
}

/// Debug-only overrides for testing the setup cards without touching the
/// real `claude.exe` (design Decision 14). Release builds ignore them.
#[derive(Debug, Default, PartialEq)]
pub struct DebugOverrides {
    /// `BOTCITO_CLAUDE_PATH`: the program to use instead of `claude`.
    pub path: Option<PathBuf>,
    /// `BOTCITO_FAKE_CLAUDE_VERSION`: pretend `claude --version` printed this.
    pub version: Option<String>,
}

impl DebugOverrides {
    pub fn read(debug: bool, var: impl Fn(&str) -> Option<String>) -> Self {
        if !debug {
            return Self::default();
        }
        Self {
            path: var("BOTCITO_CLAUDE_PATH").map(PathBuf::from),
            version: var("BOTCITO_FAKE_CLAUDE_VERSION"),
        }
    }

    fn from_env() -> Self {
        Self::read(cfg!(debug_assertions), |k| std::env::var(k).ok())
    }
}

fn check_uncached(settings: &ClaudeSettings) -> Result<Ready, SetupProblem> {
    let debug = DebugOverrides::from_env();
    let custom = debug.path.as_deref().or(settings.path.as_deref());
    let program = resolve_binary(custom).ok_or(SetupProblem::NotInstalled)?;
    let out = match debug.version {
        Some(v) => v,
        None => run_capture(&program, &["--version"], CHECK_TIMEOUT)
            .ok_or(SetupProblem::NotInstalled)?,
    };
    let version = parse_version(&out).ok_or(SetupProblem::NotInstalled)?;
    if version < MIN_CLI_VERSION {
        return Err(SetupProblem::TooOld {
            found: fmt_version(version),
            min: fmt_version(MIN_CLI_VERSION),
        });
    }
    match settings.mode {
        ClaudeMode::Plan => {
            let out = run_capture(&program, &["auth", "status", "--json"], CHECK_TIMEOUT);
            if !out.as_deref().and_then(parse_logged_in).unwrap_or(false) {
                return Err(SetupProblem::NotSignedIn);
            }
        }
        // The key itself is only read when `claude` starts.
        ClaudeMode::ApiKey => {
            if super::credentials::read(super::credentials::TARGET).is_none() {
                return Err(SetupProblem::NoApiKey);
            }
        }
    }
    Ok(Ready {
        program,
        version: fmt_version(version),
    })
}

/// The user's `claude`: the path set in Options, else PATH, else the usual
/// install locations.
pub fn resolve_binary(custom: Option<&Path>) -> Option<PathBuf> {
    if let Some(p) = custom {
        return p.is_file().then(|| p.to_path_buf());
    }
    for name in ["claude.exe", "claude.cmd", "claude"] {
        if let Some(p) = which(name) {
            return Some(p);
        }
    }
    let home = std::env::var_os("USERPROFILE").map(PathBuf::from);
    let appdata = std::env::var_os("APPDATA").map(PathBuf::from);
    [
        home.map(|h| h.join(".local").join("bin").join("claude.exe")),
        appdata.map(|a| a.join("npm").join("claude.cmd")),
    ]
    .into_iter()
    .flatten()
    .find(|p| p.is_file())
}

/// `"2.1.337 (Claude Code)"` gives `(2, 1, 337)`.
pub fn parse_version(s: &str) -> Option<(u32, u32, u32)> {
    let token = s
        .split_whitespace()
        .find(|t| t.chars().next().is_some_and(|c| c.is_ascii_digit()))?;
    let mut parts = token.split(['.', '-', '+']).map(|p| p.parse::<u32>());
    Some((
        parts.next()?.ok()?,
        parts.next()?.ok()?,
        parts.next()?.ok()?,
    ))
}

fn fmt_version(v: (u32, u32, u32)) -> String {
    format!("{}.{}.{}", v.0, v.1, v.2)
}

/// Reads only `loggedIn` from `claude auth status --json`; the rest (it
/// includes account details) is dropped.
pub fn parse_logged_in(json: &str) -> Option<bool> {
    let v: serde_json::Value = serde_json::from_str(json.trim()).ok()?;
    v.get("loggedIn")?.as_bool()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions() {
        assert_eq!(parse_version("2.1.337 (Claude Code)"), Some((2, 1, 337)));
        assert_eq!(parse_version("2.10.0\n"), Some((2, 10, 0)));
        assert_eq!(parse_version("claude 3.0.1-beta"), Some((3, 0, 1)));
        assert_eq!(parse_version("nope"), None);
        assert!(parse_version("2.1.336").unwrap() < MIN_CLI_VERSION);
        assert!(parse_version("2.2.0").unwrap() > MIN_CLI_VERSION);
        assert!(parse_version("2.1.337").unwrap() >= MIN_CLI_VERSION);
    }

    #[test]
    fn auth_status() {
        assert_eq!(
            parse_logged_in(r#"{"loggedIn":true,"authMethod":"claude.ai","email":"x@y"}"#),
            Some(true)
        );
        assert_eq!(parse_logged_in(r#"{"loggedIn":false}"#), Some(false));
        assert_eq!(parse_logged_in("garbage"), None);
    }

    #[test]
    fn debug_overrides_only_in_debug_builds() {
        let var = |k: &str| match k {
            "BOTCITO_CLAUDE_PATH" => Some(r"Z:\nope\claude.exe".to_string()),
            "BOTCITO_FAKE_CLAUDE_VERSION" => Some("2.1.100".to_string()),
            _ => None,
        };
        assert_eq!(DebugOverrides::read(false, var), DebugOverrides::default());
        let d = DebugOverrides::read(true, var);
        assert_eq!(d.version.as_deref(), Some("2.1.100"));
        assert!(d.path.is_some());
    }

    #[test]
    fn custom_path_must_exist() {
        assert_eq!(
            resolve_binary(Some(Path::new("Z:\\nope\\claude.exe"))),
            None
        );
    }
}
