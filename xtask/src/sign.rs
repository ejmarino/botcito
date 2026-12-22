//! Keys and signatures of the updates: `keygen`, `sign` and `verify`
//! (`openspec/changes/signed-updates`, design D5, D7). Private keys never
//! go inside the repository; tests make throwaway keys in temporary folders.

use crate::keys::{self, KeyEntry, Role, id_hex};
use crate::publish;
use crate::sigcheck;
use minisign::{KeyAlgorithm, KeyPair, SecretKey, SecretKeyBox};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

type Result<T = ()> = std::result::Result<T, String>;

/// The variable with the signing key (the text of its file), as in the workflow.
pub const KEY_VAR: &str = "UPDATE_SIGNING_KEY";
/// The password of a protected key, for scripts and tests; asked otherwise.
pub const PASSWORD_VAR: &str = "BOTCITO_KEY_PASSWORD";

/// Whether `path` (which may not exist yet) is inside `tree`.
pub fn inside(path: &Path, tree: &Path) -> bool {
    let Ok(tree) = tree.canonicalize() else {
        return false;
    };
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir().unwrap_or_default().join(path)
    };
    // The nearest folder that exists, made canonical, plus the rest.
    let mut existing = absolute.as_path();
    let mut rest = Vec::new();
    while !existing.exists() {
        match (existing.parent(), existing.file_name()) {
            (Some(parent), Some(name)) => {
                rest.push(name.to_owned());
                existing = parent;
            }
            _ => return false,
        }
    }
    let Ok(mut full) = existing.canonicalize() else {
        return false;
    };
    for name in rest.into_iter().rev() {
        full.push(name);
    }
    full.starts_with(&tree)
}

fn today() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    publish::utc_date(secs)[..10].to_string()
}

/// A password from `BOTCITO_KEY_PASSWORD`; `None`: minisign asks for it.
fn password() -> Option<String> {
    std::env::var(PASSWORD_VAR).ok()
}

/// `cargo xtask keygen --role <signing|recovery> --out <file>`. Returns the
/// line for `keys/update-keys.pub`.
pub fn keygen(role: &str, out: &Path, repo: &Path) -> Result<String> {
    let role = match role {
        "signing" => Role::Signing,
        "recovery" => Role::Recovery,
        "test" => Role::Test,
        _ => return Err("--role must be signing or recovery".into()),
    };
    if inside(out, repo) {
        return Err(format!(
            "{} is inside the repository; write private keys somewhere else",
            out.display()
        ));
    }
    if out.exists() {
        return Err(format!("{} already exists", out.display()));
    }
    let pair = match role {
        // The owner's decision: the signing key has no password (one secret).
        Role::Signing | Role::Test => KeyPair::generate_unencrypted_keypair(KeyAlgorithm::Ed25519),
        // Asked twice when not given.
        Role::Recovery => KeyPair::generate_encrypted_keypair(KeyAlgorithm::Ed25519, password()),
    }
    .map_err(|e| e.to_string())?;
    let role_name = match role {
        Role::Signing => "signing",
        Role::Recovery => "recovery",
        Role::Test => "test",
    };
    let comment = format!("botcito {role_name} key, {}", today());
    let text = pair
        .sk
        .to_box(Some(&comment))
        .map_err(|e| e.to_string())?
        .into_string();
    if let Some(dir) = out.parent().filter(|d| !d.as_os_str().is_empty()) {
        fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(out)
        .map_err(|e| format!("{}: {e}", out.display()))?;
    file.write_all(text.as_bytes())
        .map_err(|e| format!("{}: {e}", out.display()))?;
    Ok(format!(
        "{} {role_name} since {}",
        pair.pk.to_base64(),
        today()
    ))
}

/// The secret key: from `--key <file outside the repository>`, or the text
/// in `UPDATE_SIGNING_KEY`.
fn secret_key(key_file: Option<&Path>, repo: &Path) -> Result<SecretKey> {
    let text = match key_file {
        Some(file) => {
            if inside(file, repo) {
                return Err(format!(
                    "{} is inside the repository; private keys never go there",
                    file.display()
                ));
            }
            fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?
        }
        None => std::env::var(KEY_VAR)
            .map_err(|_| format!("no key: set {KEY_VAR} or give --key <file>"))?,
    };
    let sk_box = SecretKeyBox::from_string(text.trim()).map_err(|e| e.to_string())?;
    match SecretKey::from_unencrypted_box(sk_box.clone()) {
        Ok(sk) => Ok(sk),
        // Protected (the recovery key): asked when not given.
        Err(_) => SecretKey::from_box(sk_box, password())
            .map_err(|e| format!("the key or its password: {e}")),
    }
}

/// The public keys of a keys file.
pub fn read_keys(file: &Path) -> Result<Vec<KeyEntry>> {
    let text = fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?;
    keys::parse_keys(&text)
}

/// Checks that `details` (the bytes) are a valid details file for `installer`:
/// the same rules as Botcito, the size and SHA-256 of the installer, and a
/// channel that agrees with the tag. Returns (version, channel).
pub fn check_details(details: &[u8], installer: Option<&Path>) -> Result<(String, String)> {
    let v: serde_json::Value =
        serde_json::from_slice(details).map_err(|e| format!("not JSON: {e}"))?;
    let s = |k: &str| {
        v.get(k)
            .and_then(|x| x.as_str())
            .unwrap_or_default()
            .to_string()
    };
    let inst = v.get("installer").cloned().unwrap_or_default();
    let name = inst
        .get("name")
        .and_then(|x| x.as_str())
        .unwrap_or_default();
    let size = inst.get("size").and_then(|x| x.as_u64()).unwrap_or(0);
    let sha = inst
        .get("sha256")
        .and_then(|x| x.as_str())
        .unwrap_or_default();
    let (version, channel, tag) = (s("version"), s("channel"), s("tag"));
    if v.get("schema").and_then(|x| x.as_u64()) != Some(1) {
        return Err("schema is not 1".into());
    }
    let parsed = crate::version::Version::parse(&version)
        .ok_or_else(|| format!("not a version: {version}"))?;
    if !publish::safe_name(&tag)
        || !publish::safe_name(name)
        || !name.starts_with("botcito-setup-")
        || !name.ends_with(".exe")
        || size == 0
        || sha.len() != 64
        || !sha.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Err("the tag, the installer's name, size or SHA-256 are not valid".into());
    }
    match channel.as_str() {
        "main" if tag == publish::MAIN_TAG => {}
        "release" if tag != publish::MAIN_TAG && tag == format!("v{parsed}") => {}
        _ => {
            return Err(format!(
                "channel {channel} does not agree with tag {tag} and version {version}"
            ));
        }
    }
    if let Some(installer) = installer {
        let (real_size, real_sha) = publish::size_and_sha256(installer)?;
        if real_size != size || real_sha != sha.to_ascii_lowercase() {
            return Err(format!(
                "{} is {real_size} bytes {real_sha}, the details say {size} bytes {sha}",
                installer.display()
            ));
        }
    }
    Ok((version, channel))
}

/// `cargo xtask sign`: checks the details against the installer, signs them,
/// adds the signature to `<details>.sig`, and verifies the result with
/// `keys_file`. Returns the id of the key that signed.
pub fn sign(
    details: &Path,
    installer: Option<&Path>,
    key_file: Option<&Path>,
    keys_file: &Path,
    repo: &Path,
) -> Result<String> {
    let data = fs::read(details).map_err(|e| format!("{}: {e}", details.display()))?;
    let (version, channel) = check_details(&data, installer)?;
    let sk = secret_key(key_file, repo)?;
    let trusted = read_keys(keys_file)?;
    let text = signed_text(details, &data, &version, &channel, &sk)?;
    let id = verify_bytes(&data, text.as_bytes(), &trusted)?;
    fs::write(sig_path(details), &text).map_err(|e| format!("{}: {e}", details.display()))?;
    Ok(id)
}

/// The signature file of `details` with a new block by `sk` added.
fn signed_text(
    details: &Path,
    data: &[u8],
    version: &str,
    channel: &str,
    sk: &SecretKey,
) -> Result<String> {
    let sig_path = sig_path(details);
    let mut existing = fs::read_to_string(&sig_path).unwrap_or_default();
    if !existing.is_empty() {
        let blocks = keys::signature_blocks(&existing)?;
        if blocks.len() >= keys::MAX_BLOCKS {
            return Err(format!(
                "{} already has {} signatures",
                sig_path.display(),
                blocks.len()
            ));
        }
        if !existing.ends_with('\n') {
            existing.push('\n');
        }
    }
    let comment = format!("botcito-update.json {version} {channel}");
    let block = minisign::sign(None, sk, data, Some(&comment), None)
        .map_err(|e| e.to_string())?
        .into_string();
    Ok(existing + &block)
}

/// For fake releases only: signs `details` with the key in `key_file`
/// (anywhere, a throwaway key), without checking it against a keys file.
pub fn sign_for_trials(details: &Path, key_file: &Path) -> Result {
    let data = fs::read(details).map_err(|e| format!("{}: {e}", details.display()))?;
    let (version, channel) = check_details(&data, None)?;
    let text = fs::read_to_string(key_file).map_err(|e| format!("{}: {e}", key_file.display()))?;
    let sk_box = SecretKeyBox::from_string(text.trim()).map_err(|e| e.to_string())?;
    let sk = SecretKey::from_unencrypted_box(sk_box.clone())
        .or_else(|_| SecretKey::from_box(sk_box, password()))
        .map_err(|e| e.to_string())?;
    let text = signed_text(details, &data, &version, &channel, &sk)?;
    fs::write(sig_path(details), text).map_err(|e| format!("{}: {e}", details.display()))
}

/// The throwaway key of `dir/test.key` (made when missing): its public key.
pub fn test_key(dir: &Path, repo: &Path) -> Result<(PathBuf, String)> {
    let key = dir.join("test.key");
    let public = dir.join("test.pub");
    if !key.exists() {
        let line = keygen("test", &key, repo)?;
        fs::write(&public, &line).map_err(|e| format!("{}: {e}", public.display()))?;
    }
    let line = fs::read_to_string(&public).map_err(|e| format!("{}: {e}", public.display()))?;
    Ok((
        key,
        line.split_whitespace()
            .next()
            .unwrap_or_default()
            .to_string(),
    ))
}

/// `<details>.sig`.
pub fn sig_path(details: &Path) -> PathBuf {
    let mut s = details.as_os_str().to_owned();
    s.push(".sig");
    PathBuf::from(s)
}

fn verify_bytes(data: &[u8], sig: &[u8], trusted: &[KeyEntry]) -> Result<String> {
    let list: Vec<String> = trusted.iter().map(|k| k.base64.clone()).collect();
    sigcheck::verify(data, sig, &list).map_err(|e| {
        let known: Vec<String> = trusted.iter().map(|k| id_hex(&k.id)).collect();
        format!("{e} (trusted keys: {})", known.join(", "))
    })
}

/// `cargo xtask verify`: the signature, the details, and the installer if given.
pub fn verify(details: &Path, installer: Option<&Path>, keys_file: &Path) -> Result<String> {
    let data = fs::read(details).map_err(|e| format!("{}: {e}", details.display()))?;
    let sig_path = sig_path(details);
    let sig = fs::read(&sig_path).map_err(|e| format!("{}: {e}", sig_path.display()))?;
    let id = verify_bytes(&data, &sig, &read_keys(keys_file)?)?;
    check_details(&data, installer)?;
    Ok(id)
}

#[cfg(test)]
/// Whether a text holds a minisign secret key: a line that starts like a
/// secret key box (`Ed`, then `Sc` or no KDF, then `B2`, in base64).
pub fn looks_like_secret_key(text: &str) -> bool {
    text.lines()
        .any(|l| l.starts_with("RWRTY0Iy") || l.starts_with("RWQAAEIy"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("xtask-sign-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn repo() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .to_path_buf()
    }

    /// An installer and its details file in `dir`.
    fn release(dir: &Path, tag: &str, version: &str) -> (PathBuf, PathBuf) {
        let installer = dir.join("setup.exe");
        fs::write(&installer, b"an installer").unwrap();
        let (size, sha) = publish::size_and_sha256(&installer).unwrap();
        let version = crate::version::Version::parse(version).unwrap();
        let name = publish::installer_name(tag, &version);
        let text = publish::details(&publish::Info {
            version: &version,
            tag,
            commit: "",
            date: "",
            name: &name,
            size,
            sha256: &sha,
        })
        .unwrap();
        let details = dir.join("botcito-update.json");
        fs::write(&details, text).unwrap();
        (installer, details)
    }

    /// A keys file with these lines.
    fn keys_file(dir: &Path, lines: &[&str]) -> PathBuf {
        let file = dir.join(format!("update-keys-{}.pub", lines.len()));
        fs::write(&file, lines.join("\n")).unwrap();
        file
    }

    #[test]
    fn inside_the_repository() {
        let repo = repo();
        assert!(inside(&repo.join("botcito.key"), &repo));
        assert!(inside(&repo.join("new").join("dir").join("k.key"), &repo));
        assert!(inside(
            Path::new("x.key"),
            &std::env::current_dir().unwrap()
        ));
        assert!(!inside(&std::env::temp_dir().join("k.key"), &repo));
        let dir = temp("inside");
        let err = keygen("signing", &repo.join("never.key"), &repo).unwrap_err();
        assert!(err.contains("inside the repository"), "{err}");
        assert!(!repo.join("never.key").exists());
        assert!(keygen("other", &dir.join("a.key"), &repo).is_err());
        fs::write(dir.join("there.key"), "x").unwrap();
        assert!(
            keygen("signing", &dir.join("there.key"), &repo)
                .unwrap_err()
                .contains("exists")
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    /// keygen, sign and verify together, with the cases of task 2.2.
    /// One test, because it sets `BOTCITO_KEY_PASSWORD` and `UPDATE_SIGNING_KEY`.
    #[test]
    fn keygen_sign_verify() {
        let dir = temp("all");
        let repo = repo();
        // SAFETY: the only test in xtask that touches these variables.
        unsafe {
            std::env::set_var(PASSWORD_VAR, "test password");
            std::env::remove_var(KEY_VAR);
        }
        let signing = dir.join("signing.key");
        let recovery = dir.join("recovery.key");
        let stranger = dir.join("stranger.key");
        let signing_line = keygen("signing", &signing, &repo).unwrap();
        let recovery_line = keygen("recovery", &recovery, &repo).unwrap();
        keygen("signing", &stranger, &repo).unwrap();
        assert!(signing_line.contains(" signing since "));
        assert!(
            fs::read_to_string(&recovery)
                .unwrap()
                .lines()
                .nth(1)
                .unwrap()
                .starts_with("RWRTY0Iy")
        );
        assert!(looks_like_secret_key(
            &fs::read_to_string(&signing).unwrap()
        ));
        assert!(looks_like_secret_key(
            &fs::read_to_string(&recovery).unwrap()
        ));
        let keys = keys_file(&dir, &[&signing_line, &recovery_line]);

        // Good, with the key from the variable as in the workflow.
        let (installer, details) = release(&dir, "alpha", "1.2.4-alpha.0.5");
        unsafe { std::env::set_var(KEY_VAR, fs::read_to_string(&signing).unwrap()) };
        sign(&details, Some(&installer), None, &keys, &repo).unwrap();
        unsafe { std::env::remove_var(KEY_VAR) };
        verify(&details, Some(&installer), &keys).unwrap();
        let sig = fs::read_to_string(sig_path(&details)).unwrap();
        assert!(sig.contains("trusted comment: botcito-update.json 1.2.4-alpha.0.5 main"));

        // A second block by the recovery key (rotation, or by hand).
        sign(&details, Some(&installer), Some(&recovery), &keys, &repo).unwrap();
        let blocks = keys::signature_blocks(&fs::read_to_string(sig_path(&details)).unwrap());
        assert_eq!(blocks.unwrap().len(), 2);
        // Each key alone accepts it.
        for line in [&signing_line, &recovery_line] {
            let one = keys_file(&dir, &[line]);
            verify(&details, Some(&installer), &one).unwrap();
        }
        // Up to 4 blocks.
        sign(&details, None, Some(&signing), &keys, &repo).unwrap();
        sign(&details, None, Some(&signing), &keys, &repo).unwrap();
        assert!(sign(&details, None, Some(&signing), &keys, &repo).is_err());

        // The installer changed after the details were written.
        let _ = fs::remove_file(sig_path(&details));
        fs::write(&installer, b"another installer").unwrap();
        let err = sign(&details, Some(&installer), Some(&signing), &keys, &repo).unwrap_err();
        assert!(err.contains("the details say"), "{err}");
        assert!(!sig_path(&details).exists());

        // A key that is not in the list.
        let (installer, details) = release(&dir, "v1.2.3", "1.2.3");
        let err = sign(&details, Some(&installer), Some(&stranger), &keys, &repo).unwrap_err();
        assert!(err.contains("unknown keys"), "{err}");
        assert!(!sig_path(&details).exists());
        // A wrong recovery password.
        unsafe { std::env::set_var(PASSWORD_VAR, "wrong") };
        assert!(sign(&details, Some(&installer), Some(&recovery), &keys, &repo).is_err());
        unsafe { std::env::set_var(PASSWORD_VAR, "test password") };
        // A key file inside the repository is refused.
        assert!(
            sign(&details, None, Some(&repo.join("x.key")), &keys, &repo)
                .unwrap_err()
                .contains("inside the repository")
        );

        // One byte changed after signing.
        sign(&details, Some(&installer), Some(&signing), &keys, &repo).unwrap();
        let text = fs::read_to_string(&details)
            .unwrap()
            .replace("1.2.3", "1.2.9");
        fs::write(&details, text).unwrap();
        assert!(
            verify(&details, None, &keys)
                .unwrap_err()
                .contains("does not match")
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn channel_and_tag() {
        let dir = temp("channel");
        let main_wrong = r#"{"schema":1,"version":"1.2.4-alpha.0.5","channel":"main","tag":"v1.2.4","installer":{"name":"botcito-setup-latest.exe","size":1,"sha256":"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"}}"#;
        assert!(check_details(main_wrong.as_bytes(), None).is_err());
        let release_alpha = main_wrong
            .replace(r#""channel":"main""#, r#""channel":"release""#)
            .replace("v1.2.4", "alpha");
        assert!(check_details(release_alpha.as_bytes(), None).is_err());
        let release_other_tag = main_wrong
            .replace(r#""channel":"main""#, r#""channel":"release""#)
            .replace("1.2.4-alpha.0.5", "1.2.3");
        assert!(check_details(release_other_tag.as_bytes(), None).is_err());
        let good = release_other_tag.replace("v1.2.4", "v1.2.3");
        assert!(check_details(good.as_bytes(), None).is_ok());
        assert!(check_details(good.replace("ba78", "zz78").as_bytes(), None).is_err());
        fs::remove_dir_all(&dir).unwrap();
    }

    /// No private key in the repository (design D7): every tracked file and
    /// every file that git would add.
    #[test]
    fn no_secret_keys_in_the_repository() {
        let repo = repo();
        let out = std::process::Command::new("git")
            .args(["ls-files", "--cached", "--others", "--exclude-standard"])
            .current_dir(&repo)
            .output()
            .unwrap();
        let mut found = Vec::new();
        for name in String::from_utf8_lossy(&out.stdout).lines() {
            if let Ok(text) = fs::read_to_string(repo.join(name))
                && looks_like_secret_key(&text)
                && !name.ends_with(".rs")
            {
                found.push(name.to_string());
            }
        }
        assert!(
            found.is_empty(),
            "private keys in the repository: {found:?}"
        );
        // And the check sees one.
        let dir = temp("secret");
        keygen("test", &dir.join("t.key"), &repo).unwrap();
        assert!(looks_like_secret_key(
            &fs::read_to_string(dir.join("t.key")).unwrap()
        ));
        fs::remove_dir_all(&dir).unwrap();
    }
}
