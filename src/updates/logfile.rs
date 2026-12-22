//! `updates.log`: what the updater did and why something failed, in
//! `%LOCALAPPDATA%\botcito\updates` (design D4 of `signed-updates`). Release
//! builds have no console, so this is where the details go. Nothing in it is
//! sent anywhere.

use std::fs;
use std::io::Write;
use std::path::Path;

pub const NAME: &str = "updates.log";
const OLD: &str = "updates.log.old";
/// Past this size the log becomes `updates.log.old`.
pub const MAX: u64 = 256 * 1024;

/// One line: `<UTC time> <text>`, also to stderr.
pub fn line_at(dir: &Path, secs: u64, text: &str) {
    let line = format!("{} {}\n", utc(secs), text.replace(['\r', '\n'], " "));
    eprint!("botcito: {line}");
    let file = dir.join(NAME);
    if fs::metadata(&file).is_ok_and(|m| m.len() >= MAX) {
        let _ = fs::rename(&file, dir.join(OLD));
    }
    let _ = fs::create_dir_all(dir);
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(&file) {
        let _ = f.write_all(line.as_bytes());
    }
}

/// A line now, in the updates folder.
pub fn line(text: &str) {
    line_at(&super::state::dir(), super::state::now_secs(), text);
}

/// `2026-12-22T14:03:11Z`.
fn utc(secs: u64) -> String {
    let secs = secs as i64;
    let days = secs.div_euclid(86_400);
    let rest = secs.rem_euclid(86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rest / 3600,
        rest / 60 % 60,
        rest % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_and_rotation() {
        let dir = std::env::temp_dir().join(format!("botcito-log-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        line_at(
            &dir,
            1_797_602_591,
            "signature release reason=invalid\nsecond",
        );
        let text = fs::read_to_string(dir.join(NAME)).unwrap();
        assert_eq!(
            text,
            "2026-12-18T14:03:11Z signature release reason=invalid second\n"
        );
        fs::write(dir.join(NAME), vec![b'x'; MAX as usize]).unwrap();
        line_at(&dir, 0, "after");
        assert_eq!(fs::metadata(dir.join(OLD)).unwrap().len(), MAX);
        assert_eq!(
            fs::read_to_string(dir.join(NAME)).unwrap(),
            "1970-01-01T00:00:00Z after\n"
        );
        fs::remove_dir_all(&dir).unwrap();
    }
}
