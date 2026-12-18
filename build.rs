//! Gives the program its version from the git tags, embeds every
//! `locales/*.json` file into the binary, and puts the bundled
//! assistants (`assets/pets`) in a `pets` folder next to the built program.
//! Adding a language or an assistant only requires adding its files.
use std::{env, fs, io, path::Path};

#[path = "xtask/src/version.rs"]
#[allow(dead_code)]
mod version;

fn main() {
    let root = env::var("CARGO_MANIFEST_DIR").unwrap();
    let out_dir = env::var("OUT_DIR").unwrap();
    embed_locales(&Path::new(&root).join("locales"), Path::new(&out_dir));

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
