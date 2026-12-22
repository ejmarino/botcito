//! What to offer, from what was found (design D4).

use super::source::{Channel, Details, LookupError};
use super::version::Version;
use crate::config::Follow;

/// The builds followed: the setting, or by the running version when automatic.
pub fn channel(follow: Follow, running: &Version) -> Channel {
    match follow {
        Follow::Main => Channel::Main,
        Follow::Releases => Channel::Release,
        Follow::Auto if running.pre.is_empty() => Channel::Release,
        Follow::Auto => Channel::Main,
    }
}

/// What a check found for one place: `Ok(None)` is nothing published.
pub type Lookup = Result<Option<Details>, LookupError>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// Nothing newer.
    UpToDate,
    /// This one is newer than the running version.
    Offer(Details),
    /// Following releases, the running version is newer than the latest
    /// release: nothing is offered, but it can be installed anyway.
    Ahead(Details),
    /// Nothing has been published where it looked.
    NothingPublished,
    /// Nothing usable: the network, GitHub, or a signature problem.
    Failed(LookupError),
}

/// `main` is only looked at when following main.
pub fn decide(
    running: &Version,
    channel: Channel,
    release: Lookup,
    main: Option<Lookup>,
) -> Outcome {
    let lookups: Vec<Lookup> = match channel {
        Channel::Release => vec![release],
        Channel::Main => vec![release, main.unwrap_or(Ok(None))],
    };
    let mut error = None;
    let mut found: Vec<Details> = Vec::new();
    for lookup in lookups {
        match lookup {
            Ok(Some(d)) => found.push(d),
            Ok(None) => {}
            Err(e) => error = error.or(Some(e)),
        }
    }
    // A place whose signature failed is ignored when the other place gave
    // an answer; it is told apart (`signed-updates`, "Mixed results").
    if !found.is_empty() && error.as_ref().is_some_and(LookupError::is_signature) {
        error = None;
    }
    // The newest; on a tie the release, which is the same version.
    let newest = found
        .iter()
        .max_by(|a, b| {
            a.version
                .cmp(&b.version)
                .then((a.channel == Channel::Release).cmp(&(b.channel == Channel::Release)))
        })
        .cloned();
    if let Some(n) = &newest
        && n.version > *running
    {
        return Outcome::Offer(n.clone());
    }
    if let Some(e) = error {
        return Outcome::Failed(e);
    }
    match newest {
        None => Outcome::NothingPublished,
        // Only a main build gets "install anyway": a release that finds an
        // older release is being shown an old file (`signed-updates`).
        Some(n)
            if channel == Channel::Release && n.version < *running && !running.pre.is_empty() =>
        {
            Outcome::Ahead(n)
        }
        Some(_) => Outcome::UpToDate,
    }
}

/// Whether the tray should say that an update is there.
pub fn tells(outcome: &Outcome, skipped: Option<&str>) -> Option<Details> {
    match outcome {
        Outcome::Offer(d) if skipped.and_then(Version::parse) != Some(d.version.clone()) => {
            Some(d.clone())
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::updates::http::FetchError;
    use crate::updates::source::MAIN_TAG;

    fn v(t: &str) -> Version {
        Version::parse(t).unwrap()
    }

    fn found(version: &str, channel: Channel) -> Lookup {
        let tag = match channel {
            Channel::Main => MAIN_TAG.to_string(),
            Channel::Release => format!("v{version}"),
        };
        Ok(Some(Details {
            version: v(version),
            channel,
            tag,
            commit: String::new(),
            date: String::new(),
            name: "botcito-setup-x.exe".into(),
            size: 1,
            sha256: "0".repeat(64),
        }))
    }

    fn rel(version: &str) -> Lookup {
        found(version, Channel::Release)
    }

    fn main(version: &str) -> Option<Lookup> {
        Some(found(version, Channel::Main))
    }

    fn offered(o: &Outcome) -> Option<String> {
        match o {
            Outcome::Offer(d) => Some(d.version.to_string()),
            _ => None,
        }
    }

    #[test]
    fn default_follow() {
        assert_eq!(channel(Follow::Auto, &v("1.2.3")), Channel::Release);
        assert_eq!(
            channel(Follow::Auto, &v("0.1.0-alpha.0.108")),
            Channel::Main
        );
        assert_eq!(channel(Follow::Main, &v("1.2.3")), Channel::Main);
        assert_eq!(
            channel(Follow::Releases, &v("1.2.4-alpha.0.5")),
            Channel::Release
        );
    }

    /// One case per row of the table in design D4.
    #[test]
    fn table() {
        use Channel::{Main, Release};
        // 1.2.3, releases, release 1.2.4: 1.2.4.
        let o = decide(&v("1.2.3"), Release, rel("1.2.4"), main("1.2.5-alpha.0.1"));
        assert_eq!(offered(&o).as_deref(), Some("1.2.4"));
        // 1.2.3, releases, main newer: main is not asked.
        let o = decide(&v("1.2.3"), Release, rel("1.2.3"), main("1.2.4-alpha.0.5"));
        assert_eq!(o, Outcome::UpToDate);
        // 1.2.3, main: the main build.
        let o = decide(&v("1.2.3"), Main, rel("1.2.3"), main("1.2.4-alpha.0.5"));
        assert_eq!(offered(&o).as_deref(), Some("1.2.4-alpha.0.5"));
        // A main build, main: the newest of both.
        let o = decide(
            &v("1.2.4-alpha.0.5"),
            Main,
            rel("1.2.4"),
            main("1.2.5-alpha.0.1"),
        );
        assert_eq!(offered(&o).as_deref(), Some("1.2.5-alpha.0.1"));
        let o = decide(&v("1.2.4-alpha.0.5"), Main, rel("1.2.4"), main("1.2.4"));
        assert_eq!(o, Outcome::Offer(rel("1.2.4").unwrap().unwrap()));
        // A main build, releases, a newer release.
        let o = decide(&v("1.2.4-alpha.0.5"), Release, rel("1.2.4"), None);
        assert_eq!(offered(&o).as_deref(), Some("1.2.4"));
        // A main build, releases, an older release: ahead.
        let o = decide(&v("1.2.4-alpha.0.5"), Release, rel("1.2.3"), None);
        assert_eq!(o, Outcome::Ahead(rel("1.2.3").unwrap().unwrap()));
        // The first tag after untagged builds.
        let o = decide(
            &v("0.1.0-alpha.0.108"),
            Main,
            rel("0.1.0"),
            main("0.1.0-alpha.0.108"),
        );
        assert_eq!(offered(&o).as_deref(), Some("0.1.0"));
        // The same version: nothing.
        let o = decide(&v("1.2.3"), Main, rel("1.2.3"), main("1.2.3"));
        assert_eq!(o, Outcome::UpToDate);
    }

    #[test]
    fn nothing_and_failures() {
        use Channel::{Main, Release};
        assert_eq!(
            decide(&v("1.2.3"), Release, Ok(None), None),
            Outcome::NothingPublished
        );
        assert_eq!(
            decide(&v("1.2.3"), Main, Ok(None), Some(Ok(None))),
            Outcome::NothingPublished
        );
        // Main being replaced (404) with the release up to date.
        assert_eq!(
            decide(&v("1.2.3"), Main, rel("1.2.3"), Some(Ok(None))),
            Outcome::UpToDate
        );
        assert_eq!(
            decide(
                &v("1.2.3"),
                Release,
                Err(LookupError::Fetch(FetchError::Offline)),
                None
            ),
            Outcome::Failed(LookupError::Fetch(FetchError::Offline))
        );
        // One place failed, the other has something newer: offered.
        let o = decide(
            &v("1.2.3"),
            Main,
            Err(LookupError::Fetch(FetchError::Timeout)),
            main("1.2.4-alpha.0.1"),
        );
        assert_eq!(offered(&o).as_deref(), Some("1.2.4-alpha.0.1"));
        // One failed and the other is not newer: it couldn't tell.
        let o = decide(
            &v("1.2.3"),
            Main,
            rel("1.2.3"),
            Some(Err(LookupError::Fetch(FetchError::Timeout))),
        );
        assert_eq!(o, Outcome::Failed(LookupError::Fetch(FetchError::Timeout)));
    }

    /// Signature problems (`signed-updates`, design D3).
    #[test]
    fn signatures() {
        use Channel::{Main, Release};
        let bad = || Err(LookupError::NotVerified("invalid".into()));
        // Following releases, the release is not signed: nothing, and why.
        assert_eq!(
            decide(&v("1.2.3"), Release, Err(LookupError::Unsigned), None),
            Outcome::Failed(LookupError::Unsigned)
        );
        // A main build following releases: a bad release gives no "install anyway".
        assert!(matches!(
            decide(&v("1.2.4-alpha.0.5"), Release, bad(), None),
            Outcome::Failed(LookupError::NotVerified(_))
        ));
        // Following main: unsigned release (v0.1.1), signed newer main build.
        let o = decide(
            &v("0.1.1"),
            Main,
            Err(LookupError::Unsigned),
            main("0.1.2-alpha.0.3"),
        );
        assert_eq!(offered(&o).as_deref(), Some("0.1.2-alpha.0.3"));
        // The same, with the main build already installed: up to date.
        let o = decide(
            &v("0.1.2-alpha.0.3"),
            Main,
            Err(LookupError::Unsigned),
            main("0.1.2-alpha.0.3"),
        );
        assert_eq!(o, Outcome::UpToDate);
        // A bad main build and a good newer release: the release.
        let o = decide(&v("1.2.3"), Main, rel("1.2.4"), Some(bad()));
        assert_eq!(offered(&o).as_deref(), Some("1.2.4"));
        // Both bad: the problem.
        assert!(matches!(
            decide(&v("1.2.3"), Main, bad(), Some(Err(LookupError::Unsigned))),
            Outcome::Failed(LookupError::NotVerified(_))
        ));
        // An old signed release replayed at the latest address: nothing.
        assert_eq!(
            decide(&v("1.3.0"), Release, rel("1.2.0"), None),
            Outcome::UpToDate
        );
    }

    #[test]
    fn skipped() {
        let o = decide(&v("1.2.3"), Channel::Release, rel("1.2.4"), None);
        assert!(tells(&o, None).is_some());
        assert!(tells(&o, Some("1.2.4")).is_none());
        // A newer one is told again.
        let o = decide(&v("1.2.3"), Channel::Release, rel("1.2.5"), None);
        assert!(tells(&o, Some("1.2.4")).is_some());
        assert!(tells(&Outcome::UpToDate, None).is_none());
    }
}
