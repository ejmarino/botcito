//! Gives the program its version from the git tags, embeds every
//! `locales/*.json` file into the binary, and puts the bundled
//! assistants (`assets/pets`) in a `pets` folder next to the built program.
//! Adding a language or an assistant only requires adding its files.
use std::{env, fs, io, path::Path};

#[path = "xtask/src/version.rs"]
#[allow(dead_code)]
mod version;

#[path = "xtask/src/keys.rs"]
#[allow(dead_code)]
mod keys;

fn main() {
    let root = env::var("CARGO_MANIFEST_DIR").unwrap();
    let out_dir = env::var("OUT_DIR").unwrap();
    embed_locales(&Path::new(&root).join("locales"), Path::new(&out_dir));
    embed_update_keys(Path::new(&root), Path::new(&out_dir));

    // The version, from the git tags (see xtask/src/version.rs).
    let version = version::current(Path::new(&root), &env::var("CARGO_PKG_VERSION").unwrap());
    println!("cargo:rustc-env=BOTCITO_VERSION={version}");
    println!("cargo:rerun-if-env-changed=BOTCITO_VERSION");
    println!("cargo:rerun-if-changed=xtask/src/version.rs");
    for file in version::watched_files(Path::new(&root)) {
        println!("cargo:rerun-if-changed={file}");
    }

    // Cargo looks at every file inside the folder.
    println!("cargo:rerun-if-changed=assets/pets");
    // OUT_DIR is somewhere inside `<target>/<profile>/build`; how deep depends
    // on the version of cargo.
    let profile_dir = Path::new(&out_dir)
        .ancestors()
        .find(|p| p.file_name().is_some_and(|n| n == "build"))
        .and_then(Path::parent)
        .expect("OUT_DIR is inside the build folder of the profile");
    let to = profile_dir.join("pets");
    // From scratch, so an assistant that was removed does not stay.
    if to.exists() {
        fs::remove_dir_all(&to).expect("clean the old pets folder");
    }
    copy_dir(&Path::new(&root).join("assets/pets"), &to).expect("copy assets/pets");
}

fn copy_dir(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

fn embed_locales(dir: &Path, out_dir: &Path) {
    println!("cargo:rerun-if-changed=locales");
    let mut entries: Vec<_> = fs::read_dir(dir)
        .expect("locales directory")
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    entries.sort();
    let mut out = String::from("pub static LOCALES: &[(&str, &str)] = &[\n");
    for path in entries {
        println!("cargo:rerun-if-changed={}", path.display());
        let code = path.file_stem().unwrap().to_string_lossy().to_string();
        out.push_str(&format!(
            "    ({:?}, include_str!({:?})),\n",
            code,
            path.display().to_string()
        ));
    }
    out.push_str("];\n");
    fs::write(out_dir.join("locales.rs"), out).unwrap();
}

/// The public keys that sign the updates, from `keys/update-keys.pub`, as
/// `UPDATE_KEYS` in `update_keys.rs`. A release build refuses test keys, and
/// a file without keys unless `BOTCITO_ALLOW_NO_KEYS=1` (design D5).
fn embed_update_keys(root: &Path, out_dir: &Path) {
    let file = root.join(keys::KEYS_FILE);
    println!("cargo:rerun-if-changed={}", keys::KEYS_FILE);
    println!("cargo:rerun-if-env-changed=BOTCITO_ALLOW_NO_KEYS");
    let text = fs::read_to_string(&file).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
    let list = keys::parse_keys(&text).unwrap_or_else(|e| panic!("{e}"));
    let release = env::var("PROFILE").is_ok_and(|p| p != "debug");
    let allow_none = env::var("BOTCITO_ALLOW_NO_KEYS").is_ok_and(|v| v == "1");
    if release {
        if let Some(problem) = keys::release_problem(&list, allow_none) {
            panic!("{problem}");
        }
    } else if list.is_empty() {
        println!(
            "cargo:warning={} has no keys yet: this build trusts only BOTCITO_UPDATE_TEST_KEY",
            keys::KEYS_FILE
        );
    }
    let items: String = list
        .iter()
        .map(|k| format!("    {:?},\n", k.base64))
        .collect();
    let code = format!(
        "/// From `keys/update-keys.pub`.\npub const UPDATE_KEYS: &[&str] = &[\n{items}];\n"
    );
    fs::write(out_dir.join("update_keys.rs"), code).expect("write update_keys.rs");
}
