//! The Anthropic API key, kept in Windows Credential Manager as a generic
//! credential (never in `config.json` or logs). The secret is stored as
//! UTF-16, like `cmdkey /generic:... /pass:...` does.

/// Credential Manager target name of the key.
pub const TARGET: &str = "Botcito/AnthropicApiKey";

/// `sk-ant-api03-…ab12`: enough to recognise a key, never the whole of it.
pub fn masked(key: &str) -> String {
    let key = key.trim();
    let chars: Vec<char> = key.chars().collect();
    if chars.len() <= 12 {
        return "•".repeat(chars.len().max(4));
    }
    // Keep the "sk-ant-api03-" style prefix (dashes within the first 16 chars).
    let head: String = match key
        .match_indices('-')
        .map(|(i, _)| i)
        .take_while(|i| *i < 16)
        .last()
    {
        Some(i) => key[..=i].to_string(),
        None => chars[..4].iter().collect(),
    };
    let tail: String = chars[chars.len() - 4..].iter().collect();
    format!("{head}…{tail}")
}

/// What a pasted text must look like to be taken as a key.
pub fn plausible(key: &str) -> bool {
    let k = key.trim();
    k.len() >= 20 && k.len() <= 400 && !k.chars().any(char::is_whitespace)
}

#[cfg(windows)]
pub use imp::{delete, read, write};

#[cfg(windows)]
mod imp {
    use windows::Win32::Security::Credentials::{
        CRED_FLAGS, CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CredDeleteW,
        CredFree, CredReadW, CredWriteW,
    };
    use windows::core::{HSTRING, PWSTR};

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// Saves (or replaces) the secret under `target`.
    pub fn write(target: &str, secret: &str) -> windows::core::Result<()> {
        let mut name = wide(target);
        let mut user = wide("botcito");
        let blob: Vec<u8> = secret
            .trim()
            .encode_utf16()
            .flat_map(|u| u.to_le_bytes())
            .collect();
        let cred = CREDENTIALW {
            Flags: CRED_FLAGS(0),
            Type: CRED_TYPE_GENERIC,
            TargetName: PWSTR(name.as_mut_ptr()),
            CredentialBlobSize: blob.len() as u32,
            CredentialBlob: blob.as_ptr() as *mut u8,
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            UserName: PWSTR(user.as_mut_ptr()),
            ..Default::default()
        };
        unsafe { CredWriteW(&cred, 0) }
    }

    /// The secret under `target`, if there is one.
    pub fn read(target: &str) -> Option<String> {
        let mut out: *mut CREDENTIALW = std::ptr::null_mut();
        unsafe {
            CredReadW(&HSTRING::from(target), CRED_TYPE_GENERIC, None, &mut out).ok()?;
            let cred = &*out;
            let bytes =
                std::slice::from_raw_parts(cred.CredentialBlob, cred.CredentialBlobSize as usize);
            let units: Vec<u16> = bytes
                .as_chunks::<2>()
                .0
                .iter()
                .map(|c| u16::from_le_bytes(*c))
                .collect();
            let secret = String::from_utf16(&units).ok();
            CredFree(out as *const core::ffi::c_void);
            secret.filter(|s| !s.is_empty())
        }
    }

    /// Removes the secret under `target` (no error if there was none).
    pub fn delete(target: &str) -> windows::core::Result<()> {
        match unsafe { CredDeleteW(&HSTRING::from(target), CRED_TYPE_GENERIC, None) } {
            Err(e) if e.code() == windows::Win32::Foundation::ERROR_NOT_FOUND.to_hresult() => {
                Ok(())
            }
            r => r,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masking_never_shows_the_middle() {
        let key = "sk-ant-api03-FAKEFAKEFAKEFAKEFAKE-wxyz";
        let m = masked(key);
        assert_eq!(m, "sk-ant-api03-…wxyz");
        assert!(!m.contains("FAKE"));
        assert_eq!(masked("short"), "•••••");
        assert_eq!(masked("abcdefghijklmnopqrstuvwxyz"), "abcd…wxyz");
    }

    #[test]
    fn plausible_keys() {
        assert!(plausible("sk-ant-api03-not-a-real-key-000000"));
        assert!(!plausible("hello world this is text"));
        assert!(!plausible("short"));
    }

    /// Round trip on a throwaway target, so the user's real entry is never touched.
    #[test]
    #[cfg(windows)]
    fn credential_round_trip() {
        let target = format!("Botcito/Test-{}", fastrand::u64(..));
        assert_eq!(read(&target), None);
        write(&target, "  sk-ant-api03-test-not-a-real-key  ").unwrap();
        assert_eq!(
            read(&target).as_deref(),
            Some("sk-ant-api03-test-not-a-real-key")
        );
        write(&target, "sk-ant-api03-replaced-key-0000000").unwrap();
        assert_eq!(
            read(&target).as_deref(),
            Some("sk-ant-api03-replaced-key-0000000")
        );
        delete(&target).unwrap();
        assert_eq!(read(&target), None);
        delete(&target).unwrap();
    }
}
