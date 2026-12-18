//! The version of Botcito, from the git tags, in the way of MinVer:
//!
//! - A commit with a version tag (`1.2.3` or `v1.2.3`) has that version.
//! - A commit after `1.2.3` is `1.2.4-alpha.0.<height>`, where the height is the
//!   number of commits since the tag. After `1.2.3-beta.1` it is
//!   `1.2.3-beta.1.<height>`.
//! - Without a tag: `<minimum>-alpha.0.<height>`, with the height counted from
//!   the first commit. The minimum is the major and minor of `Cargo.toml`, and a
//!   tag below it counts as if it were the minimum.
//!
//! `BOTCITO_VERSION` overrides all of it. Without git, the version of
//! `Cargo.toml` is used.
//!
//! Shared by `build.rs` and `xtask`, so it only uses the standard library.

use std::path::Path;
use std::process::Command;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
    /// The parts after the `-`, as `["alpha", "0", "5"]`.
    pub pre: Vec<String>,
    /// Commits since the tag that it comes from; 0 on the tag.
    pub height: u64,
}

impl Version {
    /// `1.2.3`, `v1.2.3`, `1.2.3-rc.1` or `1.2.3+build`, with nothing else.
    pub fn parse(text: &str) -> Option<Version> {
        let text = text.strip_prefix('v').unwrap_or(text);
        let text = text.split('+').next()?;
        let (core, pre) = match text.split_once('-') {
            Some((core, pre)) => (core, Some(pre)),
            None => (text, None),
        };
        let mut numbers = core.split('.').map(|n| {
            let leading_zero = n.len() > 1 && n.starts_with('0');
            (!leading_zero).then(|| n.parse::<u64>().ok()).flatten()
        });
        let (major, minor, patch) = (numbers.next()??, numbers.next()??, numbers.next()??);
        if numbers.next().is_some() {
            return None;
        }
        let pre: Vec<String> = match pre {
            None => Vec::new(),
            Some(pre) => pre.split('.').map(str::to_string).collect(),
        };
        let ok =
            |p: &String| !p.is_empty() && p.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
        pre.iter().all(ok).then_some(Version {
            major,
            minor,
            patch,
            pre,
            height: 0,
        })
    }

    /// The version `height` commits after this tag.
    pub fn after(&self, height: u64) -> Version {
        if height == 0 {
            return self.clone();
        }
        let mut next = self.clone();
        next.height = height;
        if self.pre.is_empty() {
            next.patch += 1;
            next.pre = vec!["alpha".into(), "0".into(), height.to_string()];
        } else {
            next.pre.push(height.to_string());
        }
        next
    }

    /// For Windows, which only takes four numbers: `major.minor.patch.height`.
    pub fn file_version(&self) -> String {
        let height = self.height.min(65535);
        format!("{}.{}.{}.{height}", self.major, self.minor, self.patch)
    }
}

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)?;
        if !self.pre.is_empty() {
            write!(f, "-{}", self.pre.join("."))?;
        }
        Ok(())
    }
}

/// The version from the tag found by `git describe` and the commits after it
/// (`None`: no version tag), or else the commits since the start.
pub fn from_tag(tag: Option<(&str, u64)>, commits: u64, minimum: (u64, u64)) -> Version {
    let first = Version {
        major: minimum.0,
        minor: minimum.1,
        patch: 0,
        pre: vec!["alpha".into(), "0".into()],
        height: 0,
    };
    let below = |v: &Version| (v.major, v.minor) < minimum;
    match tag.and_then(|(t, h)| Version::parse(t).map(|v| (v, h))) {
        Some((v, height)) if !below(&v) => v.after(height),
        _ => first.after_start(commits),
    }
}

impl Version {
    /// `<minimum>-alpha.0.<commits>`.
    fn after_start(mut self, commits: u64) -> Version {
        self.height = commits;
        self.pre.push(commits.to_string());
        self
    }
}

fn git(dir: &Path, args: &[&str]) -> Option<String> {
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// The version of the commit checked out in `dir`. `cargo` is the version of
/// `Cargo.toml`.
pub fn current(dir: &Path, cargo: &str) -> Version {
    if let Some(v) = std::env::var("BOTCITO_VERSION")
        .ok()
        .and_then(|v| Version::parse(&v))
    {
        return v;
    }
    let from_cargo = Version::parse(cargo).unwrap_or(Version {
        major: 0,
        minor: 0,
        patch: 0,
        pre: Vec::new(),
        height: 0,
    });
    let Some(commits) = git(dir, &["rev-list", "--count", "HEAD"]) else {
        return from_cargo;
    };
    let commits = commits.parse().unwrap_or(0);
    // The nearest tag that looks like a version, and the commits after it.
    let described = git(
        dir,
        &[
            "describe", "--tags", "--long", "--match", "v[0-9]*", "--match", "[0-9]*",
        ],
    );
    let tag = described.as_deref().and_then(|d| {
        let mut parts = d.rsplitn(3, '-');
        let (_hash, height, tag) = (parts.next()?, parts.next()?, parts.next()?);
        Some((tag, height.parse().ok()?))
    });
    from_tag(tag, commits, (from_cargo.major, from_cargo.minor))
}

/// The files that git changes when a commit or a tag is made, for `build.rs`.
pub fn watched_files(dir: &Path) -> Vec<String> {
    let path = |args: &[&str]| git(dir, args).map(|p| dir.join(p));
    let (Some(git_dir), Some(common)) = (
        path(&["rev-parse", "--git-dir"]),
        path(&["rev-parse", "--git-common-dir"]),
    ) else {
        return Vec::new();
    };
    let mut out = vec![git_dir.join("HEAD"), common.join("packed-refs")];
    out.push(common.join("refs").join("tags"));
    if let Some(branch) = git(dir, &["symbolic-ref", "-q", "HEAD"]) {
        out.push(common.join(branch));
    }
    out.iter().map(|p| p.display().to_string()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(tag: Option<(&str, u64)>, commits: u64) -> String {
        from_tag(tag, commits, (0, 1)).to_string()
    }

    #[test]
    fn like_minver() {
        // On a tag, its version.
        assert_eq!(v(Some(("v1.2.3", 0)), 50), "1.2.3");
        assert_eq!(v(Some(("1.2.3", 0)), 50), "1.2.3");
        assert_eq!(v(Some(("v2.0.0-rc.1", 0)), 50), "2.0.0-rc.1");
        // After it.
        assert_eq!(v(Some(("v1.2.3", 4)), 50), "1.2.4-alpha.0.4");
        assert_eq!(v(Some(("v2.0.0-rc.1", 3)), 50), "2.0.0-rc.1.3");
        // No tag, or one below the minimum: from the minimum.
        assert_eq!(v(None, 97), "0.1.0-alpha.0.97");
        assert_eq!(v(Some(("v0.0.9", 2)), 97), "0.1.0-alpha.0.97");
        // Tags that are not versions don't count.
        assert_eq!(v(Some(("v1.2", 2)), 97), "0.1.0-alpha.0.97");
    }

    #[test]
    fn parsing() {
        for bad in [
            "1.2",
            "1.2.3.4",
            "01.2.3",
            "1.2.x",
            "1.2.3-",
            "1.2.3-a..b",
            "alpha",
        ] {
            assert_eq!(Version::parse(bad), None, "{bad}");
        }
        let full = Version::parse("v1.2.3-beta.2+sha.1").unwrap();
        assert_eq!(full.to_string(), "1.2.3-beta.2");
        assert_eq!(full.after(5).file_version(), "1.2.3.5");
    }
}
