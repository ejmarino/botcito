//! The public keys that sign the updates (`keys/update-keys.pub`) and the
//! layout of `botcito-update.json.sig`. Only the standard library: `build.rs`
//! and the program include this file too. See
//! `openspec/changes/signed-updates/design.md` (D2, D5).

/// The file with the trusted public keys, from the root of the repository.
pub const KEYS_FILE: &str = "keys/update-keys.pub";
/// The largest signature file that is read.
pub const MAX_SIGNATURE: u64 = 4 * 1024;
/// The most signatures a signature file can hold.
pub const MAX_BLOCKS: usize = 4;

/// What a key is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// Used by the workflow (the GitHub secret).
    Signing,
    /// Kept offline, used by hand when the signing key is lost or leaked.
    Recovery,
    /// A throwaway key: never in a release build.
    Test,
}

/// One line of the keys file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyEntry {
    /// The minisign public key, base64.
    pub base64: String,
    pub id: [u8; 8],
    pub role: Role,
}

/// The id of a key as minisign prints it: 16 hex digits, most significant first.
pub fn id_hex(id: &[u8; 8]) -> String {
    id.iter().rev().map(|b| format!("{b:02X}")).collect()
}

/// Standard base64 with padding, as minisign writes it.
pub fn base64_decode(text: &str) -> Option<Vec<u8>> {
    let text = text.trim().as_bytes();
    if text.is_empty() || !text.len().is_multiple_of(4) {
        return None;
    }
    let value = |c: u8| -> Option<u32> {
        Some(match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        } as u32)
    };
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    for (i, chunk) in text.chunks(4).enumerate() {
        let last = i == text.len() / 4 - 1;
        let pad = chunk.iter().rev().take_while(|&&c| c == b'=').count();
        if pad > 2 || (pad > 0 && !last) {
            return None;
        }
        let mut n = 0u32;
        for &c in &chunk[..4 - pad] {
            n = (n << 6) | value(c)?;
        }
        n <<= 6 * pad as u32;
        let bytes = [(n >> 16) as u8, (n >> 8) as u8, n as u8];
        out.extend_from_slice(&bytes[..3 - pad]);
    }
    Some(out)
}

/// The id of an Ed25519 minisign public key, if `base64` is one.
pub fn public_key_id(base64: &str) -> Option<[u8; 8]> {
    let bin = base64_decode(base64)?;
    (bin.len() == 42 && &bin[..2] == b"Ed").then(|| bin[2..10].try_into().unwrap())
}

/// Reads `keys/update-keys.pub`: `#` comments and empty lines, and lines
/// `<public key> <signing|recovery|test> [anything else]`.
pub fn parse_keys(text: &str) -> Result<Vec<KeyEntry>, String> {
    let mut keys: Vec<KeyEntry> = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut words = line.split_whitespace();
        let base64 = words.next().unwrap_or_default();
        let at = || format!("{KEYS_FILE}, line {}", n + 1);
        let id = public_key_id(base64)
            .ok_or_else(|| format!("{}: not an Ed25519 minisign public key", at()))?;
        let role = match words.next() {
            Some("signing") => Role::Signing,
            Some("recovery") => Role::Recovery,
            Some("test") => Role::Test,
            _ => {
                return Err(format!(
                    "{}: the key must be followed by signing, recovery or test",
                    at()
                ));
            }
        };
        if keys.iter().any(|k| k.id == id) {
            return Err(format!("{}: the key {} is twice", at(), id_hex(&id)));
        }
        keys.push(KeyEntry {
            base64: base64.to_string(),
            id,
            role,
        });
    }
    Ok(keys)
}

/// Why a keys file can't go into a release build.
pub fn release_problem(keys: &[KeyEntry], allow_none: bool) -> Option<String> {
    if let Some(k) = keys.iter().find(|k| k.role == Role::Test) {
        return Some(format!(
            "{KEYS_FILE} has the test key {}: a release build can't trust it. Remove it.",
            id_hex(&k.id)
        ));
    }
    if keys.is_empty() && !allow_none {
        return Some(format!(
            "{KEYS_FILE} has no keys, so this build could never verify an update. \
             Add the real public keys (docs/release/signing.md), or set \
             BOTCITO_ALLOW_NO_KEYS=1 for a local build that never installs updates."
        ));
    }
    None
}

/// The signature blocks of a signature file: 4 lines each, at most
/// `MAX_BLOCKS`, empty lines between them allowed.
pub fn signature_blocks(text: &str) -> Result<Vec<String>, String> {
    if text.len() as u64 > MAX_SIGNATURE {
        return Err("the signature file is too big".into());
    }
    let lines: Vec<&str> = text
        .lines()
        .map(str::trim_end)
        .filter(|l| !l.is_empty())
        .collect();
    if lines.is_empty() || !lines.len().is_multiple_of(4) {
        return Err("the signature file does not have 4 lines per signature".into());
    }
    let blocks: Vec<String> = lines.chunks(4).map(|c| c.join("\n") + "\n").collect();
    if blocks.len() > MAX_BLOCKS {
        return Err(format!("more than {MAX_BLOCKS} signatures"));
    }
    for b in &blocks {
        if !b.starts_with("untrusted comment: ") || signature_key_id(b).is_none() {
            return Err("a signature is not in minisign format".into());
        }
    }
    Ok(blocks)
}

/// The key id of one signature block.
pub fn signature_key_id(block: &str) -> Option<[u8; 8]> {
    let bin = base64_decode(block.lines().nth(1)?)?;
    (bin.len() >= 10).then(|| bin[2..10].try_into().unwrap())
}

#[cfg(test)]
mod tests {
    use super::*;

    // "Ed" + id 0102030405060708 + 32 bytes of 0x11.
    fn key(id: u8) -> String {
        let mut bin = b"Ed".to_vec();
        bin.extend([id; 8]);
        bin.extend([0x11; 32]);
        encode(&bin)
    }

    fn encode(bin: &[u8]) -> String {
        const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut s = String::new();
        for c in bin.chunks(3) {
            let n = (c[0] as u32) << 16
                | (*c.get(1).unwrap_or(&0) as u32) << 8
                | *c.get(2).unwrap_or(&0) as u32;
            for i in 0..4 {
                s.push(if i <= c.len() {
                    T[(n >> (18 - 6 * i) & 63) as usize] as char
                } else {
                    '='
                });
            }
        }
        s
    }

    #[test]
    fn base64() {
        for bin in [&b"a"[..], b"ab", b"abc", b"abcd", &[0, 255, 7, 9, 200]] {
            assert_eq!(base64_decode(&encode(bin)).unwrap(), bin);
        }
        assert_eq!(base64_decode("YWJj").unwrap(), b"abc");
        for bad in ["", "YWJ", "YW=j", "Y===", "YWJj!AAA"] {
            assert_eq!(base64_decode(bad), None, "{bad}");
        }
    }

    #[test]
    fn keys_file() {
        let text = format!(
            "# comment\n\n{} signing since 2027-01-05\r\n{} recovery\n",
            key(1),
            key(2)
        );
        let keys = parse_keys(&text).unwrap();
        assert_eq!(keys.len(), 2);
        assert_eq!(keys[0].role, Role::Signing);
        assert_eq!(keys[1].role, Role::Recovery);
        assert_eq!(id_hex(&keys[0].id), "0101010101010101");
        assert_eq!(release_problem(&keys, false), None);

        assert!(parse_keys(&format!("{}\n", key(1))).is_err(), "no role");
        assert!(parse_keys(&format!("{} other\n", key(1))).is_err());
        assert!(parse_keys("RWQ= signing\n").is_err(), "malformed");
        assert!(parse_keys(&format!("{0} signing\n{0} recovery\n", key(1))).is_err());
        let mut sl = b"SL".to_vec();
        sl.extend([1; 40]);
        assert!(parse_keys(&format!("{} signing\n", encode(&sl))).is_err());

        let none = parse_keys("# nothing yet\n").unwrap();
        assert!(release_problem(&none, false).is_some());
        assert_eq!(release_problem(&none, true), None);
        let test = parse_keys(&format!("{} test\n", key(3))).unwrap();
        assert!(release_problem(&test, true).unwrap().contains("test key"));
    }

    #[test]
    fn blocks() {
        let mut sig = b"ED".to_vec();
        sig.extend([9u8; 8]);
        sig.extend([0u8; 64]);
        let block = format!(
            "untrusted comment: x\n{}\ntrusted comment: y\n{}\n",
            encode(&sig),
            encode(&[0u8; 64])
        );
        let one = signature_blocks(&block).unwrap();
        assert_eq!(one.len(), 1);
        assert_eq!(signature_key_id(&one[0]), Some([9; 8]));
        let two = signature_blocks(&format!("{block}\r\n{}", block.replace('\n', "\r\n"))).unwrap();
        assert_eq!(two.len(), 2);
        assert!(signature_blocks(&block.repeat(5)).is_err());
        assert!(signature_blocks("").is_err());
        assert!(signature_blocks("a\nb\nc\n").is_err());
        assert!(signature_blocks(&block.replace("untrusted", "trusted")).is_err());
        assert!(signature_blocks(&"x".repeat(5000)).is_err());
    }
}
