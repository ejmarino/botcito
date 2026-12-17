//! Each pet's own data in `%APPDATA%\botcito\pets\<id>\`: its personality,
//! its "what to remember" text and its memory. Every write goes through this
//! module: a temp file replaces the old one, the memory keeps 5 backups, and
//! one lock per pet keeps a tool call and an Options edit from interleaving.
//! See `openspec/changes/pet-personality-memory/design.md`.

use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

/// Most characters in the personality and "what to remember" texts.
pub const TEXT_LIMIT: usize = 4000;
/// Most characters in one memory line (without its date).
pub const FACT_LIMIT: usize = 300;
/// The prompt gets at most this many memory lines...
pub const LOAD_LINES: usize = 100;
/// ...and at most this many characters of them.
pub const LOAD_CHARS: usize = 8000;
/// Number of `MEMORY.md.bak<n>` files kept.
pub const BACKUPS: usize = 5;

pub const PERSONALITY_FILE: &str = "PERSONALITY.md";
pub const REMEMBER_FILE: &str = "REMEMBER.md";
pub const MEMORY_FILE: &str = "MEMORY.md";
const MEMORY_HEADING: &str = "# Memory";

/// A pet id reduced to `[a-z0-9-]`, so it is always a safe folder name.
pub fn normalize_id(raw: &str) -> String {
    let mut out = String::new();
    for c in raw.trim().chars().flat_map(char::to_lowercase) {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    let out = out.trim_matches('-').to_string();
    if out.is_empty() {
        "pet".into()
    } else if is_reserved_name(&out) {
        format!("{out}-pet")
    } else {
        out
    }
}

/// A name that Windows keeps for devices, with or without an extension.
pub fn is_reserved_name(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or_default().trim_end();
    let stem = stem.to_ascii_lowercase();
    let port = |p: &str| {
        stem.strip_prefix(p)
            .is_some_and(|n| n.chars().count() == 1 && "0123456789¹²³".contains(n))
    };
    ["con", "prn", "aux", "nul", "conin$", "conout$"].contains(&stem.as_str())
        || port("com")
        || port("lpt")
}

/// `%APPDATA%\botcito\pets`.
pub fn default_root() -> PathBuf {
    crate::config::Config::dir().join("pets")
}

/// One lock per pet folder, shared by every [`PetData`] of that folder.
fn lock_for(dir: &Path) -> Arc<Mutex<()>> {
    static LOCKS: OnceLock<Mutex<HashMap<PathBuf, Arc<Mutex<()>>>>> = OnceLock::new();
    let mut map = LOCKS
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    map.entry(dir.to_path_buf()).or_default().clone()
}

/// Writes `contents` to `path` through a temp file in the same folder, then
/// replaces the old file. With `backups`, the old file is first kept as
/// `<name>.bak1` and older copies move up to `.bak<backups>`.
pub fn replace_file(path: &Path, contents: &str, backups: usize) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    if backups > 0 && path.exists() {
        rotate_backups(path, backups)?;
    }
    let tmp = sibling(path, ".tmp");
    std::fs::write(&tmp, contents)?;
    std::fs::rename(&tmp, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

fn sibling(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(suffix);
    path.with_file_name(name)
}

pub fn backup_path(path: &Path, n: usize) -> PathBuf {
    sibling(path, &format!(".bak{n}"))
}

/// Copies the file to `.bak1`, after moving the older backups up.
pub fn rotate_backups(path: &Path, keep: usize) -> io::Result<()> {
    let _ = std::fs::remove_file(backup_path(path, keep));
    for n in (1..keep).rev() {
        let from = backup_path(path, n);
        if from.exists() {
            std::fs::rename(&from, backup_path(path, n + 1))?;
        }
    }
    std::fs::copy(path, backup_path(path, 1)).map(|_| ())
}

/// Today's local date as `YYYY-MM-DD`.
pub fn today() -> String {
    #[cfg(windows)]
    {
        // SAFETY: GetLocalTime only fills the returned struct.
        let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
        format!("{:04}-{:02}-{:02}", t.wYear, t.wMonth, t.wDay)
    }
    #[cfg(not(windows))]
    {
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        civil_date((secs / 86_400) as i64)
    }
}

/// `YYYY-MM-DD` for a count of days since 1970-01-01 (UTC).
#[cfg(any(test, not(windows)))]
fn civil_date(days: i64) -> String {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

// ---- Memory lines ----

/// One remembered fact.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemoryLine {
    /// `YYYY-MM-DD`, or empty for a hand-written line without a date.
    pub date: String,
    pub text: String,
}

impl MemoryLine {
    /// The line as written in the file and in the prompt, without the `- `.
    pub fn display(&self) -> String {
        if self.date.is_empty() {
            self.text.clone()
        } else {
            format!("{} {}", self.date, self.text)
        }
    }
}

/// The memory file's facts, newest first.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Memory {
    pub lines: Vec<MemoryLine>,
}

/// Why a fact was not saved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    Empty,
    TooLong,
    MultiLine,
    Secret,
    Duplicate,
}

/// A change to a pet's memory made during a conversation (shown in the chat
/// with Undo).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemoryChange {
    /// Data id of the pet.
    pub pet: String,
    pub kind: MemoryChangeKind,
    /// The line saved or removed, with its date.
    pub line: MemoryLine,
    /// Where the line was (forgotten) or was put (saved).
    pub position: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemoryChangeKind {
    Saved,
    Forgotten,
}

/// What a `forget` found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Forgot {
    /// Removed `line`, which was at `position`.
    Removed { line: MemoryLine, position: usize },
    /// No line matched; up to three close ones.
    NoMatch { close: Vec<MemoryLine> },
}

fn is_date(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 10
        && b[4] == b'-'
        && b[7] == b'-'
        && b.iter()
            .enumerate()
            .all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit())
}

/// Splits a leading `YYYY-MM-DD ` off `s`.
fn split_date(s: &str) -> (&str, &str) {
    let s = s.trim();
    match s.get(..10) {
        Some(d) if is_date(d) && s[10..].starts_with(char::is_whitespace) => (d, s[10..].trim()),
        Some(d) if is_date(d) && s.len() == 10 => (d, ""),
        _ => ("", s),
    }
}

/// Text used to compare lines: no date, lower case, single spaces.
pub fn match_key(text: &str) -> String {
    let (_, text) = split_date(text);
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

impl Memory {
    /// Reads `- YYYY-MM-DD fact` lines; headings, blank lines and other text are skipped.
    pub fn parse(s: &str) -> Memory {
        let lines = s
            .lines()
            .filter_map(|l| {
                let l = l.trim();
                let rest = l.strip_prefix("- ").or_else(|| l.strip_prefix("* "))?;
                let (date, text) = split_date(rest);
                (!text.is_empty()).then(|| MemoryLine {
                    date: date.to_string(),
                    text: text.to_string(),
                })
            })
            .collect();
        Memory { lines }
    }

    pub fn render(&self) -> String {
        let mut s = format!("{MEMORY_HEADING}\n\n");
        for l in &self.lines {
            s.push_str("- ");
            s.push_str(&l.display());
            s.push('\n');
        }
        s
    }

    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    fn position(&self, text: &str) -> Option<usize> {
        let key = match_key(text);
        self.lines.iter().position(|l| match_key(&l.text) == key)
    }

    /// Adds `fact` dated `date` at the top, after the checks every save gets.
    pub fn remember(&mut self, fact: &str, date: &str) -> Result<MemoryLine, Refusal> {
        let text = check_fact(fact)?;
        if self.position(&text).is_some() {
            return Err(Refusal::Duplicate);
        }
        let line = MemoryLine {
            date: date.to_string(),
            text,
        };
        self.lines.insert(0, line.clone());
        Ok(line)
    }

    /// Removes the line whose text matches `fact` (date, case and spaces ignored).
    pub fn forget(&mut self, fact: &str) -> Forgot {
        match self.position(fact) {
            Some(position) => Forgot::Removed {
                line: self.lines.remove(position),
                position,
            },
            None => Forgot::NoMatch {
                close: self.close_to(fact),
            },
        }
    }

    /// Replaces the text of line `index` (Options), keeping its date. The new
    /// text gets the same checks as a save; a line may keep its own text.
    pub fn edit(&mut self, index: usize, text: &str) -> Result<MemoryLine, Refusal> {
        let text = check_fact(text)?;
        if self.position(&text).is_some_and(|i| i != index) {
            return Err(Refusal::Duplicate);
        }
        let Some(line) = self.lines.get_mut(index) else {
            return Err(Refusal::Empty);
        };
        line.text = text;
        Ok(line.clone())
    }

    /// Puts `line` back at `position` (or at the top), unless it is already there.
    pub fn restore(&mut self, line: MemoryLine, position: usize) -> bool {
        if self.position(&line.text).is_some() {
            return false;
        }
        self.lines.insert(position.min(self.lines.len()), line);
        true
    }

    /// Removes this exact line (same date and text), if present.
    pub fn remove_exact(&mut self, line: &MemoryLine) -> bool {
        match self.lines.iter().position(|l| l == line) {
            Some(i) => {
                self.lines.remove(i);
                true
            }
            None => false,
        }
    }

    /// Up to three lines sharing the most words with `text`.
    pub fn close_to(&self, text: &str) -> Vec<MemoryLine> {
        let words = |s: &str| -> Vec<String> {
            match_key(s)
                .split(|c: char| !c.is_alphanumeric())
                .filter(|w| w.chars().count() > 1)
                .map(str::to_string)
                .collect()
        };
        let want = words(text);
        let mut scored: Vec<(usize, usize, &MemoryLine)> = self
            .lines
            .iter()
            .enumerate()
            .filter_map(|(i, l)| {
                let have = words(&l.text);
                let common = want.iter().filter(|w| have.contains(w)).count();
                (common > 0).then_some((common, i, l))
            })
            .collect();
        scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        scored
            .into_iter()
            .take(3)
            .map(|(_, _, l)| l.clone())
            .collect()
    }

    /// The lines the prompt gets (newest first, capped) and how many were left out.
    pub fn loaded(&self) -> (&[MemoryLine], usize) {
        let mut chars = 0;
        let mut n = 0;
        for l in self.lines.iter().take(LOAD_LINES) {
            let len = l.display().chars().count() + 3;
            if chars + len > LOAD_CHARS {
                break;
            }
            chars += len;
            n += 1;
        }
        (&self.lines[..n], self.lines.len() - n)
    }
}

/// The trimmed fact, or why it cannot be saved.
pub fn check_fact(fact: &str) -> Result<String, Refusal> {
    let text = fact.trim();
    if text.contains(['\n', '\r']) {
        return Err(Refusal::MultiLine);
    }
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.is_empty() {
        return Err(Refusal::Empty);
    }
    if text.chars().count() > FACT_LIMIT {
        return Err(Refusal::TooLong);
    }
    if looks_secret(&text) {
        return Err(Refusal::Secret);
    }
    Ok(text)
}

/// Text that looks like a password, key or token.
pub fn looks_secret(text: &str) -> bool {
    let lower = text.to_lowercase();
    const LABELS: &[&str] = &[
        "password",
        "passwd",
        "contraseña",
        "contrasena",
        "clave",
        "api key",
        "api_key",
        "apikey",
        "secret",
        "token",
        "pin",
    ];
    for label in LABELS {
        let mut from = 0;
        while let Some(i) = lower[from..].find(label) {
            let at = from + i;
            let before_ok = lower[..at]
                .chars()
                .next_back()
                .is_none_or(|c| !c.is_alphanumeric());
            let after = lower[at + label.len()..].trim_start();
            if before_ok && (after.starts_with(':') || after.starts_with('=')) {
                return true;
            }
            from = at + label.len();
        }
    }
    const PREFIXES: &[&str] = &[
        "sk-",
        "sk_",
        "ghp_",
        "gho_",
        "ghs_",
        "github_pat_",
        "xoxb-",
        "xoxp-",
        "akia",
        "aiza",
        "glpat-",
        "eyj",
    ];
    text.split(|c: char| c.is_whitespace() || "\"'`,;()[]{}<>".contains(c))
        .any(|word| {
            let w = word.to_lowercase();
            let tokenish = word
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "-_+/=.".contains(c));
            if !tokenish {
                return false;
            }
            let len = word.len();
            let has_digit = word.chars().any(|c| c.is_ascii_digit());
            let has_alpha = word.chars().any(|c| c.is_ascii_alphabetic());
            (len >= 16 && PREFIXES.iter().any(|p| w.starts_with(p)))
                || (len >= 32 && has_digit && has_alpha && !word.contains("..") && !w.contains('/'))
        })
}

// ---- Files of one pet ----

/// Reason of [`MemoryState::Unreadable`] for a file that is not UTF-8 text.
pub const NOT_UTF8: &str = "not valid UTF-8";

/// Reading the memory file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MemoryState {
    Ok(Memory),
    /// The file exists but cannot be read (not UTF-8, or an I/O error). It is
    /// treated as empty for the prompt and never overwritten until reset.
    Unreadable(String),
}

impl MemoryState {
    /// The memory, or an empty one when unreadable.
    pub fn memory(&self) -> Memory {
        match self {
            MemoryState::Ok(m) => m.clone(),
            MemoryState::Unreadable(_) => Memory::default(),
        }
    }
}

/// Why a memory change did not happen.
#[derive(Debug)]
pub enum ChangeError {
    Unreadable,
    Io(io::Error),
}

impl std::fmt::Display for ChangeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ChangeError::Unreadable => write!(f, "the memory file cannot be read"),
            ChangeError::Io(e) => write!(f, "{e}"),
        }
    }
}

/// The data folder of one pet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PetData {
    pub id: String,
    dir: PathBuf,
}

impl PetData {
    /// The data of pet `id` (normalised) under `root`.
    pub fn new(root: &Path, id: &str) -> Self {
        let id = normalize_id(id);
        Self {
            dir: root.join(&id),
            id,
        }
    }

    /// The data of pet `id` in `%APPDATA%\botcito\pets`.
    pub fn open(id: &str) -> Self {
        Self::new(&default_root(), id)
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Runs `f` with the folder, while nothing else writes in it.
    pub fn locked<R>(&self, f: impl FnOnce(&Path) -> R) -> R {
        let lock = lock_for(&self.dir);
        let _guard = lock.lock().unwrap_or_else(|e| e.into_inner());
        f(&self.dir)
    }

    pub fn memory_path(&self) -> PathBuf {
        self.dir.join(MEMORY_FILE)
    }

    fn read_text(&self, name: &str) -> Option<String> {
        std::fs::read_to_string(self.dir.join(name)).ok()
    }

    /// Writes a text file, or removes it when `text` is `None`.
    fn write_text(&self, name: &str, text: Option<&str>) -> io::Result<()> {
        let lock = lock_for(&self.dir);
        let _guard = lock.lock().unwrap_or_else(|e| e.into_inner());
        let path = self.dir.join(name);
        match text {
            Some(t) => replace_file(&path, t, 0),
            None => match std::fs::remove_file(&path) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
                _ => Ok(()),
            },
        }
    }

    /// The saved personality; `None` means "use the seed".
    pub fn personality(&self) -> Option<String> {
        self.read_text(PERSONALITY_FILE)
    }

    /// Saves the personality; `None` removes it, so the seed is used again.
    pub fn set_personality(&self, text: Option<&str>) -> io::Result<()> {
        self.write_text(PERSONALITY_FILE, text)
    }

    /// The "what to remember" text; `None` or empty means none.
    pub fn remember_text(&self) -> Option<String> {
        self.read_text(REMEMBER_FILE)
            .filter(|t| !t.trim().is_empty())
    }

    pub fn set_remember_text(&self, text: Option<&str>) -> io::Result<()> {
        self.write_text(REMEMBER_FILE, text.filter(|t| !t.trim().is_empty()))
    }

    pub fn memory(&self) -> MemoryState {
        match std::fs::read(self.memory_path()) {
            Ok(bytes) => match String::from_utf8(bytes) {
                Ok(s) => MemoryState::Ok(Memory::parse(&s)),
                Err(_) => MemoryState::Unreadable(NOT_UTF8.into()),
            },
            Err(e) if e.kind() == io::ErrorKind::NotFound => MemoryState::Ok(Memory::default()),
            Err(e) => MemoryState::Unreadable(e.to_string()),
        }
    }

    /// Runs `f` on the memory under the pet's lock and writes the result back
    /// (with a backup) when `f` says it changed something.
    pub fn change_memory<R>(
        &self,
        f: impl FnOnce(&mut Memory) -> (R, bool),
    ) -> Result<R, ChangeError> {
        let lock = lock_for(&self.dir);
        let _guard = lock.lock().unwrap_or_else(|e| e.into_inner());
        let MemoryState::Ok(mut memory) = self.memory() else {
            return Err(ChangeError::Unreadable);
        };
        let (r, changed) = f(&mut memory);
        if changed {
            replace_file(&self.memory_path(), &memory.render(), BACKUPS)
                .map_err(ChangeError::Io)?;
        }
        Ok(r)
    }

    /// Replaces the whole memory, also when the file was unreadable (Options'
    /// reset and "Clear memory"). The old file is kept as a backup.
    pub fn reset_memory(&self, memory: &Memory) -> io::Result<()> {
        let lock = lock_for(&self.dir);
        let _guard = lock.lock().unwrap_or_else(|e| e.into_inner());
        replace_file(&self.memory_path(), &memory.render(), BACKUPS)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub fn temp_root(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("botcito-test-pets-{name}-{}", fastrand::u64(..)))
    }

    fn line(date: &str, text: &str) -> MemoryLine {
        MemoryLine {
            date: date.into(),
            text: text.into(),
        }
    }

    #[test]
    fn ids_are_safe_folder_names() {
        assert_eq!(normalize_id("otto"), "otto");
        assert_eq!(normalize_id("  My Pet_2! "), "my-pet-2");
        assert_eq!(normalize_id("..\\..\\evil"), "evil");
        assert_eq!(normalize_id("Ñandú"), "and");
        assert_eq!(normalize_id("---"), "pet");
        assert_eq!(normalize_id(""), "pet");
        assert_eq!(normalize_id("NUL"), "nul-pet");
        for name in ["con", "Aux.webp", "COM1", "lpt².png", "nul .txt"] {
            assert!(is_reserved_name(name), "{name}");
        }
        for name in ["", "console", "com", "com10", "otto.con"] {
            assert!(!is_reserved_name(name), "{name}");
        }
        let root = Path::new("C:\\data");
        assert_eq!(PetData::new(root, "../x").dir(), root.join("x"));
    }

    #[test]
    fn replace_writes_through_a_temp_file() {
        let root = temp_root("replace");
        let path = root.join("a").join("F.md");
        replace_file(&path, "one", 0).unwrap();
        replace_file(&path, "two", 0).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "two");
        assert!(!sibling(&path, ".tmp").exists());
        assert!(!backup_path(&path, 1).exists());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn backups_rotate_and_keep_five() {
        let root = temp_root("backups");
        let path = root.join(MEMORY_FILE);
        for i in 0..8 {
            replace_file(&path, &format!("v{i}"), BACKUPS).unwrap();
        }
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "v7");
        for n in 1..=5 {
            let b = std::fs::read_to_string(backup_path(&path, n)).unwrap();
            assert_eq!(b, format!("v{}", 7 - n));
        }
        assert!(!backup_path(&path, 6).exists());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn texts_round_trip_and_none_restores_the_seed() {
        let root = temp_root("texts");
        let pet = PetData::new(&root, "otto");
        assert_eq!(pet.personality(), None);
        pet.set_personality(Some("Calm.")).unwrap();
        assert_eq!(pet.personality().as_deref(), Some("Calm."));
        pet.set_personality(None).unwrap();
        assert_eq!(pet.personality(), None);
        pet.set_personality(None).unwrap();
        pet.set_remember_text(Some("  ")).unwrap();
        assert_eq!(pet.remember_text(), None);
        pet.set_remember_text(Some("Project names")).unwrap();
        assert_eq!(pet.remember_text().as_deref(), Some("Project names"));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn dates_from_day_counts() {
        assert_eq!(civil_date(0), "1970-01-01");
        assert_eq!(civil_date(20_439), "2025-12-17");
        assert_eq!(civil_date(11_016), "2000-02-29");
        assert!(is_date(&today()));
    }

    #[test]
    fn parse_and_render() {
        let m = Memory::parse(
            "# Memory\n\n- 2026-12-17 Likes tea\n-  2026-12-01   Works on Botcito \nnot a line\n- hand written\n- 2026-12-02\n",
        );
        assert_eq!(
            m.lines,
            vec![
                line("2026-12-17", "Likes tea"),
                line("2026-12-01", "Works on Botcito"),
                line("", "hand written"),
            ]
        );
        assert_eq!(
            m.render(),
            "# Memory\n\n- 2026-12-17 Likes tea\n- 2026-12-01 Works on Botcito\n- hand written\n"
        );
        assert_eq!(Memory::parse(&m.render()), m);
    }

    #[test]
    fn remember_inserts_newest_first_and_refuses_duplicates() {
        let mut m = Memory::default();
        m.remember("Likes tea", "2026-12-01").unwrap();
        let l = m.remember("  Works   on Botcito ", "2026-12-02").unwrap();
        assert_eq!(l, line("2026-12-02", "Works on Botcito"));
        assert_eq!(m.lines[0], l);
        assert_eq!(
            m.remember("LIKES  tea", "2026-12-03"),
            Err(Refusal::Duplicate)
        );
        assert_eq!(m.lines.len(), 2);
    }

    #[test]
    fn fact_rules() {
        assert_eq!(check_fact("   "), Err(Refusal::Empty));
        assert_eq!(check_fact("a\nb"), Err(Refusal::MultiLine));
        assert_eq!(check_fact(&"x".repeat(301)), Err(Refusal::TooLong));
        assert!(check_fact(&"x".repeat(300)).is_ok());
        assert_eq!(
            check_fact(&"ñ".repeat(300)).map(|t| t.chars().count()),
            Ok(300)
        );
    }

    #[test]
    fn secrets_are_refused() {
        for s in [
            "my password: hunter2",
            "La contraseña = perro123",
            "API key: abc",
            "token=xyz",
            "use sk-ant-api03-abcdefghijklmnopqrstu",
            "ghp_abcdefghijklmnop1234",
            "AKIAABCDEFGHIJKLMNOP",
            "the key is 9f8e7d6c5b4a39281706f5e4d3c2b1a0ffeeddcc",
        ] {
            assert_eq!(check_fact(s), Err(Refusal::Secret), "{s}");
        }
        for s in [
            "The user's dog is called Toto",
            "Prefers answers in Spanish",
            "Uses tokens sparingly",
            "Main project lives in E:/Development/botcito",
            "Asks about passwords policy often",
        ] {
            assert!(check_fact(s).is_ok(), "{s}");
        }
    }

    #[test]
    fn forget_matches_ignoring_date_case_and_spaces() {
        let mut m = Memory::parse("- 2026-12-03 Los viernes no trabajo\n- 2026-12-01 Likes tea\n");
        assert_eq!(
            m.forget("2026-12-09  los VIERNES no  trabajo"),
            Forgot::Removed {
                line: line("2026-12-03", "Los viernes no trabajo"),
                position: 0
            }
        );
        assert_eq!(m.lines.len(), 1);
    }

    #[test]
    fn forget_without_match_suggests_close_lines() {
        let mut m = Memory::parse(
            "- 2026-12-05 Likes green tea\n- 2026-12-04 Dog is Toto\n- 2026-12-03 Drinks tea at night\n- 2026-12-02 Tea with milk\n- 2026-12-01 Hates coffee\n",
        );
        let Forgot::NoMatch { close } = m.forget("tea at work") else {
            panic!("should not match");
        };
        assert_eq!(close.len(), 3);
        assert_eq!(close[0].text, "Drinks tea at night");
        assert!(close.iter().all(|l| l.text.to_lowercase().contains("tea")));
        assert_eq!(m.lines.len(), 5);
        let Forgot::NoMatch { close } = m.forget("something never saved") else {
            panic!();
        };
        assert!(close.is_empty());
    }

    #[test]
    fn restore_and_remove_exact() {
        let mut m = Memory::parse("- 2026-12-02 B\n- 2026-12-01 A\n");
        let a = line("2026-12-01", "A");
        assert!(m.remove_exact(&a));
        assert!(!m.remove_exact(&a));
        assert!(m.restore(a.clone(), 1));
        assert!(!m.restore(a.clone(), 0));
        assert_eq!(m.lines[1], a);
        assert!(m.restore(line("2026-11-01", "Z"), 99));
        assert_eq!(m.lines[2].text, "Z");
    }

    #[test]
    fn edit_keeps_the_date_and_checks_the_text() {
        let mut m = Memory::parse(
            "- 2026-12-02 B
- 2026-12-01 A
",
        );
        assert_eq!(
            m.edit(1, " A, but longer ").unwrap(),
            line("2026-12-01", "A, but longer")
        );
        assert_eq!(m.edit(1, "a, BUT longer").unwrap().text, "a, BUT longer");
        assert_eq!(m.edit(0, "a, but longer"), Err(Refusal::Duplicate));
        assert_eq!(m.edit(0, "token: abc"), Err(Refusal::Secret));
        assert_eq!(
            m.edit(
                0,
                "two
lines"
            ),
            Err(Refusal::MultiLine)
        );
        assert_eq!(m.edit(9, "x"), Err(Refusal::Empty));
        assert_eq!(m.lines[0], line("2026-12-02", "B"));
    }

    #[test]
    fn loaded_lines_are_capped() {
        let mut m = Memory::default();
        for i in 0..150 {
            m.lines.push(line("2026-12-01", &format!("fact {i}")));
        }
        let (lines, left) = m.loaded();
        assert_eq!((lines.len(), left), (100, 50));
        assert_eq!(lines[0].text, "fact 0");
        let mut m = Memory::default();
        for _ in 0..60 {
            m.lines.push(line("2026-12-01", &"x".repeat(280)));
        }
        let (lines, left) = m.loaded();
        let chars: usize = lines.iter().map(|l| l.display().chars().count() + 3).sum();
        assert!(chars <= LOAD_CHARS);
        assert_eq!(lines.len() + left, 60);
        assert!(left > 0);
    }

    #[test]
    fn change_memory_writes_with_backup() {
        let root = temp_root("change");
        let pet = PetData::new(&root, "gesia");
        let saved = pet
            .change_memory(|m| {
                let r = m.remember("Likes tea", "2026-12-01");
                let ok = r.is_ok();
                (r, ok)
            })
            .unwrap()
            .unwrap();
        assert_eq!(saved.text, "Likes tea");
        pet.change_memory(|m| ((), m.remember("Dog is Toto", "2026-12-02").is_ok()))
            .unwrap();
        let MemoryState::Ok(m) = pet.memory() else {
            panic!()
        };
        assert_eq!(m.lines.len(), 2);
        let bak = std::fs::read_to_string(backup_path(&pet.memory_path(), 1)).unwrap();
        assert_eq!(
            Memory::parse(&bak).lines,
            vec![line("2026-12-01", "Likes tea")]
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn unreadable_file_is_empty_for_the_prompt_and_never_overwritten() {
        let root = temp_root("unreadable");
        let pet = PetData::new(&root, "otto");
        std::fs::create_dir_all(pet.dir()).unwrap();
        let bad = [0xff, 0xfe, b'-', b' ', 0xc3];
        std::fs::write(pet.memory_path(), bad).unwrap();
        let state = pet.memory();
        assert!(matches!(state, MemoryState::Unreadable(_)));
        assert!(state.memory().is_empty());
        let r = pet.change_memory(|m| ((), m.remember("Likes tea", "2026-12-01").is_ok()));
        assert!(matches!(r, Err(ChangeError::Unreadable)));
        assert_eq!(std::fs::read(pet.memory_path()).unwrap(), bad);
        // Options' reset replaces it and keeps the bad file as a backup.
        pet.reset_memory(&Memory::default()).unwrap();
        assert_eq!(pet.memory(), MemoryState::Ok(Memory::default()));
        assert_eq!(
            std::fs::read(backup_path(&pet.memory_path(), 1)).unwrap(),
            bad
        );
        let _ = std::fs::remove_dir_all(root);
    }
}
