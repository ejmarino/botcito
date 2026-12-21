//! Addresses and the rules for following a redirect (design D7).

/// An address split in the parts WinHTTP wants.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Url {
    pub https: bool,
    pub host: String,
    pub port: u16,
    /// From the `/`, with the query if any.
    pub path: String,
}

impl Url {
    /// `https://host[:port]/path` or `http://...`. Nothing else: no user,
    /// no fragment, no spaces.
    pub fn parse(text: &str) -> Option<Url> {
        let (https, rest) = if let Some(r) = text.strip_prefix("https://") {
            (true, r)
        } else {
            (false, text.strip_prefix("http://")?)
        };
        if text
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || c == '#')
        {
            return None;
        }
        let (authority, path) = match rest.find('/') {
            Some(i) => (&rest[..i], &rest[i..]),
            None => (rest, "/"),
        };
        if authority.contains('@') || authority.is_empty() {
            return None;
        }
        let (host, port) = match authority.rsplit_once(':') {
            Some((h, p)) => (h, p.parse().ok()?),
            None => (authority, if https { 443 } else { 80 }),
        };
        let host_ok = !host.is_empty()
            && host
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-');
        host_ok.then(|| Url {
            https,
            host: host.to_ascii_lowercase(),
            port,
            path: path.to_string(),
        })
    }

    pub fn is_loopback(&self) -> bool {
        self.host == "127.0.0.1"
    }
}

impl std::fmt::Display for Url {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let scheme = if self.https { "https" } else { "http" };
        let default = if self.https { 443 } else { 80 };
        if self.port == default {
            write!(f, "{scheme}://{}{}", self.host, self.path)
        } else {
            write!(f, "{scheme}://{}:{}{}", self.host, self.port, self.path)
        }
    }
}

/// GitHub's own hosts: the site and where it keeps the files of releases.
pub fn github_host(host: &str) -> bool {
    host == "github.com" || host.ends_with(".githubusercontent.com")
}

/// Where a redirect from `from` to `location` may go: `https` on GitHub's
/// hosts, or, only when testing with a local server, the same local server.
pub fn follow(from: &Url, location: &str) -> Option<Url> {
    let to = if location.starts_with('/') && !location.starts_with("//") {
        Url {
            path: location.to_string(),
            ..from.clone()
        }
    } else {
        Url::parse(location)?
    };
    let allowed = if from.is_loopback() {
        to.host == from.host && to.port == from.port
    } else {
        to.https && to.port == 443 && github_host(&to.host)
    };
    allowed.then_some(to)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parsing() {
        let u = Url::parse("https://github.com/ejmarino/botcito/releases/latest/download/x.json")
            .unwrap();
        assert!(u.https);
        assert_eq!(u.host, "github.com");
        assert_eq!(u.port, 443);
        assert_eq!(u.path, "/ejmarino/botcito/releases/latest/download/x.json");
        assert_eq!(
            u.to_string(),
            "https://github.com/ejmarino/botcito/releases/latest/download/x.json"
        );
        let local = Url::parse("http://127.0.0.1:8123/a?b=c").unwrap();
        assert_eq!((local.port, local.path.as_str()), (8123, "/a?b=c"));
        for bad in [
            "ftp://github.com/x",
            "github.com/x",
            "https://user@github.com/x",
            "https://github.com/a b",
            "https://github.com/x#y",
            "https://:443/x",
            "https://gith\u{fc}b.com/x",
            "https://github.com:99999/x",
        ] {
            assert_eq!(Url::parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn redirects() {
        let from =
            Url::parse("https://github.com/ejmarino/botcito/releases/latest/download/x").unwrap();
        for good in [
            "https://release-assets.githubusercontent.com/github-production-release-asset/1?sig=a",
            "https://objects.githubusercontent.com/x",
            "https://github.com/ejmarino/botcito/releases/download/v1.2.3/x",
            "/ejmarino/botcito/releases/download/v1.2.3/x",
        ] {
            assert!(follow(&from, good).is_some(), "{good}");
        }
        for bad in [
            "http://objects.githubusercontent.com/x",
            "https://example.com/x",
            "https://githubusercontent.com.evil.com/x",
            "https://evilgithubusercontent.com/x",
            "https://objects.githubusercontent.com:8443/x",
            "//example.com/x",
            "javascript:alert(1)",
        ] {
            assert!(follow(&from, bad).is_none(), "{bad}");
        }
        let local = Url::parse("http://127.0.0.1:8123/a").unwrap();
        assert!(follow(&local, "/b").is_some());
        assert!(follow(&local, "http://127.0.0.1:8123/b").is_some());
        assert!(follow(&local, "http://127.0.0.1:9999/b").is_none());
        assert!(follow(&local, "https://example.com/b").is_none());
    }
}
