//! `cargo xtask <task>`: what `cargo` alone does not do, in Windows and in Linux.
//! The alias is in `.cargo/config.toml`. Run it without a task to see the list.

// `build.rs` uses the rest of it.
#[allow(dead_code)]
mod version;

// `build.rs` and the program use the rest of it.
#[allow(dead_code)]
mod keys;
mod publish;
mod sigcheck;
mod sign;

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::{env, fs};

const HELP: &str = "\
cargo xtask <task> [--debug]

  build       botcito.exe and the interaction plugins next to it
  plugins     only the plugins, next to the botcito.exe of that configuration
  run         build, and start Botcito (debug unless --release)
  test        cargo fmt --check, clippy and every test of the workspace
  installer   build, and dist\\botcito-setup-<version>.exe (needs Inno Setup 6)
  version     the version of this commit, from the git tags (--file: four numbers)
  update-info botcito-update.json for an installer:
                --tag <alpha|tag> --installer <file> --out <file> [--version <v>]
  fake-release a folder like the releases on GitHub, for BOTCITO_UPDATE_SOURCE:
                <folder> --tag <alpha|tag> [--latest] [--version <v>] [--installer <file>]
                [--sign-test-key <dir> | --key <file>] [--bad-signature]
                (unsigned without --sign-test-key or --key)
  keygen      a new key for the updates, written outside the repository:
                --role <signing|recovery> --out <file>
  sign        signs botcito-update.json into botcito-update.json.sig:
                <details> --installer <file> [--key <file>] [--keys <file>]
                (the key from UPDATE_SIGNING_KEY without --key)
  verify      checks a details file, its signature and its installer:
                <details> [--installer <file>] [--keys <file>]

  --debug     the debug configuration (build and plugins are release by default)
";

const WASM: &str = "wasm32-unknown-unknown";

type Result<T = ()> = std::result::Result<T, String>;

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let has = |flag: &str| args.iter().any(|a| a == flag);
    let task = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(String::as_str);
    let value = |flag: &str| {
        args.iter()
            .position(|a| a == flag)
            .and_then(|i| args.get(i + 1))
            .map(String::as_str)
    };
    let release = match task {
        Some("run") => has("--release"),
        _ => !has("--debug"),
    };
    let done = match task {
        Some("build") => build(release),
        Some("plugins") => plugins(release),
        Some("run") => build(release).and_then(|()| run(release)),
        Some("test") => test(),
        Some("installer") => build(true).and_then(|()| installer()),
        Some("update-info") => update_info(
            value("--tag"),
            value("--installer"),
            value("--out"),
            value("--version"),
        ),
        Some("fake-release") => fake_release(
            args.get(1).map(String::as_str),
            value("--tag"),
            has("--latest"),
            value("--version"),
            value("--installer"),
            value("--sign-test-key")
                .or(value("--key"))
                .map(|v| (v, has("--key"))),
            has("--bad-signature"),
        ),
        Some("keygen") => keygen(value("--role"), value("--out")),
        Some("sign") => sign_task(
            args.get(1).map(String::as_str),
            value("--installer"),
            value("--key"),
            value("--keys"),
        ),
        Some("verify") => verify_task(
            args.get(1).map(String::as_str),
            value("--installer"),
            value("--keys"),
        ),
        Some("version") => {
            let v = current_version();
            println!(
                "{}",
                if has("--file") {
                    v.file_version()
                } else {
                    v.to_string()
                }
            );
            Ok(())
        }
        _ => {
            eprint!("{HELP}");
            return ExitCode::FAILURE;
        }
    };
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("xtask: {e}");
            ExitCode::FAILURE
        }
    }
}

/// The root of the repository.
fn root() -> PathBuf {
    let xtask = Path::new(env!("CARGO_MANIFEST_DIR"));
    xtask
        .parent()
        .expect("xtask is in the repository")
        .to_path_buf()
}

/// Where cargo builds: `target`, unless `CARGO_TARGET_DIR` says otherwise.
fn target_dir() -> PathBuf {
    match env::var_os("CARGO_TARGET_DIR") {
        Some(dir) => root().join(dir),
        None => root().join("target"),
    }
}

fn configuration(release: bool) -> &'static str {
    if release { "release" } else { "debug" }
}

/// Runs cargo with these arguments, in the root.
fn cargo(args: &[&str]) -> Result {
    let cargo = env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let status = Command::new(cargo)
        .args(args)
        .current_dir(root())
        .status()
        .map_err(|e| format!("cargo can't start: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("cargo {} failed", args.join(" ")))
    }
}

fn build(release: bool) -> Result {
    let mut args = vec!["build", "--locked"];
    if release {
        args.push("--release");
    }
    cargo(&args)?;
    plugins(release)
}

/// The folders of `action-plugins` with a `plugin.json`. Each one is a crate
/// with the same name.
fn plugin_names() -> Result<Vec<String>> {
    let dir = root().join("action-plugins");
    let entries = fs::read_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let mut names: Vec<String> = entries
        .flatten()
        .filter(|e| e.path().join("plugin.json").is_file())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    Ok(names)
}

/// Builds the plugins for WebAssembly, and puts each one in
/// `<target>/<configuration>/action-plugins/<name>`.
fn plugins(release: bool) -> Result {
    let names = plugin_names()?;
    let mut args = vec!["build", "--locked", "--profile", "plugin", "--target", WASM];
    for name in &names {
        args.extend(["-p", name]);
    }
    cargo(&args)?;
    let target = target_dir();
    let to = target.join(configuration(release)).join("action-plugins");
    // From scratch, so a plugin that was removed does not stay.
    if to.exists() {
        fs::remove_dir_all(&to).map_err(|e| format!("{}: {e}", to.display()))?;
    }
    for name in &names {
        let dir = to.join(name);
        let copy = |from: PathBuf, to: PathBuf| {
            fs::copy(&from, &to).map_err(|e| format!("{}: {e}", from.display()))
        };
        fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let source = root().join("action-plugins").join(name);
        copy(source.join("plugin.json"), dir.join("plugin.json"))?;
        let wasm = format!("{}.wasm", name.replace('-', "_"));
        let built = target.join(WASM).join("plugin").join(wasm);
        copy(built, dir.join("plugin.wasm"))?;
    }
    println!("Plugins: {} in {}", names.join(", "), to.display());
    Ok(())
}

fn run(release: bool) -> Result {
    let exe = target_dir()
        .join(configuration(release))
        .join(format!("botcito{}", env::consts::EXE_SUFFIX));
    Command::new(&exe)
        .status()
        .map_err(|e| format!("{}: {e}", exe.display()))?;
    Ok(())
}

fn test() -> Result {
    cargo(&["fmt", "--all", "--check"])?;
    cargo(&[
        "clippy",
        "--workspace",
        "--all-targets",
        "--",
        "-D",
        "warnings",
    ])?;
    cargo(&["test", "--workspace"])
}

/// The version of the commit checked out, from the git tags. See `version.rs`.
fn current_version() -> version::Version {
    let text = fs::read_to_string(root().join("Cargo.toml")).unwrap_or_default();
    // The first `version` is the one of the package.
    let line = text.lines().find(|l| l.trim_start().starts_with("version"));
    let cargo = line.and_then(|l| l.split('"').nth(1)).unwrap_or("0.0.0");
    version::current(&root(), cargo)
}

/// Inno Setup's compiler: `ISCC`, or where winget and its installer put it.
fn iscc() -> Result<PathBuf> {
    let mut places: Vec<PathBuf> = env::var_os("ISCC").map(PathBuf::from).into_iter().collect();
    for (var, under) in [
        ("LOCALAPPDATA", "Programs"),
        ("ProgramFiles(x86)", ""),
        ("ProgramFiles", ""),
    ] {
        if let Some(base) = env::var_os(var) {
            places.push(
                PathBuf::from(base)
                    .join(under)
                    .join("Inno Setup 6")
                    .join("ISCC.exe"),
            );
        }
    }
    places.into_iter().find(|p| p.is_file()).ok_or(
        "Inno Setup 6 not found. Install it with: winget install --id JRSoftware.InnoSetup -e --scope user (or set ISCC)."
            .into(),
    )
}

fn installer() -> Result {
    let iscc = iscc()?;
    let version = current_version();
    let build = target_dir().join("release");
    let script = root().join("installer").join("botcito.iss");
    let status = Command::new(iscc)
        .arg(format!("/DAppVersion={version}"))
        .arg(format!("/DFileVersion={}", version.file_version()))
        .arg(format!("/DBuildDir={}", build.display()))
        .arg(&script)
        .status()
        .map_err(|e| format!("ISCC can't start: {e}"))?;
    if !status.success() {
        return Err("ISCC failed".into());
    }
    let out = root()
        .join("dist")
        .join(format!("botcito-setup-{version}.exe"));
    println!("Installer: {}", out.display());
    Ok(())
}

/// The version given with `--version`, or the one of this commit.
fn version_or_current(given: Option<&str>) -> Result<version::Version> {
    match given {
        Some(v) => version::Version::parse(v).ok_or(format!("not a version: {v}")),
        None => Ok(current_version()),
    }
}

fn git_out(args: &[&str]) -> Option<String> {
    let out = Command::new("git")
        .args(args)
        .current_dir(root())
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// The details of an installer, as `botcito-update.json`. The commit and its
/// date are the ones checked out, so building the same commit again gives the
/// same file.
fn details_for(
    tag: &str,
    installer: &Path,
    name: &str,
    version: &version::Version,
) -> Result<String> {
    let (size, sha256) = publish::size_and_sha256(installer)?;
    let commit = git_out(&["rev-parse", "HEAD"]).unwrap_or_default();
    let secs = git_out(&["show", "-s", "--format=%ct", "HEAD"])
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    publish::details(&publish::Info {
        version,
        tag,
        commit: &commit,
        date: &publish::utc_date(secs),
        name,
        size,
        sha256: &sha256,
    })
}

fn update_info(
    tag: Option<&str>,
    installer: Option<&str>,
    out: Option<&str>,
    version: Option<&str>,
) -> Result {
    let (Some(tag), Some(installer), Some(out)) = (tag, installer, out) else {
        return Err("update-info needs --tag, --installer and --out".into());
    };
    let version = version_or_current(version)?;
    let name = publish::installer_name(tag, &version);
    let text = details_for(tag, Path::new(installer), &name, &version)?;
    fs::write(out, &text).map_err(|e| format!("{out}: {e}"))?;
    print!("{text}");
    Ok(())
}

/// The first argument after the task, if it is not a flag.
fn positional(arg: Option<&str>) -> Option<&str> {
    arg.filter(|a| !a.starts_with("--"))
}

fn keys_file(given: Option<&str>) -> PathBuf {
    given
        .map(PathBuf::from)
        .unwrap_or_else(|| root().join(keys::KEYS_FILE))
}

fn keygen(role: Option<&str>, out: Option<&str>) -> Result {
    let (Some(role), Some(out)) = (role, out) else {
        return Err(
            "keygen needs --role <signing|recovery> and --out <file outside the repository>".into(),
        );
    };
    let line = sign::keygen(role, Path::new(out), &root())?;
    println!("Private key written to {out}. Keep it offline (docs/release/signing.md).");
    println!("Add this line to {}:", keys::KEYS_FILE);
    println!();
    println!("{line}");
    Ok(())
}

fn sign_task(
    details: Option<&str>,
    installer: Option<&str>,
    key: Option<&str>,
    keys: Option<&str>,
) -> Result {
    let (Some(details), Some(installer)) = (positional(details), installer) else {
        return Err("sign needs <details> and --installer <file>".into());
    };
    let id = sign::sign(
        Path::new(details),
        Some(Path::new(installer)),
        key.map(Path::new),
        &keys_file(keys),
        &root(),
    )?;
    println!(
        "Signed with key {id}: {}",
        sign::sig_path(Path::new(details)).display()
    );
    Ok(())
}

fn verify_task(details: Option<&str>, installer: Option<&str>, keys: Option<&str>) -> Result {
    let Some(details) = positional(details) else {
        return Err("verify needs <details>".into());
    };
    let id = sign::verify(
        Path::new(details),
        installer.map(Path::new),
        &keys_file(keys),
    )?;
    println!("Good signature by key {id}.");
    Ok(())
}

/// `<folder>/<tag>/` with the installer and its details, and the same in
/// `<folder>/latest/` with `--latest`: the layout `BOTCITO_UPDATE_SOURCE` reads.
/// Signed with a throwaway key (`--sign-test-key <dir>`) or a given key
/// (`--key <file>`); `--bad-signature` changes the details after signing.
fn fake_release(
    folder: Option<&str>,
    tag: Option<&str>,
    latest: bool,
    version: Option<&str>,
    installer: Option<&str>,
    signer: Option<(&str, bool)>,
    bad_signature: bool,
) -> Result {
    let (Some(folder), Some(tag)) = (folder.filter(|f| !f.starts_with("--")), tag) else {
        return Err("fake-release needs a folder and --tag".into());
    };
    let version = version_or_current(version)?;
    let installer = match installer {
        Some(file) => PathBuf::from(file),
        None => root()
            .join("dist")
            .join(format!("botcito-setup-{}.exe", current_version())),
    };
    let name = publish::installer_name(tag, &version);
    let text = details_for(tag, &installer, &name, &version)?;
    let (key, public) = match signer {
        Some((file, true)) => (Some(PathBuf::from(file)), None),
        Some((dir, false)) => {
            fs::create_dir_all(dir).map_err(|e| format!("{dir}: {e}"))?;
            let (key, public) = sign::test_key(Path::new(dir), &root())?;
            (Some(key), Some(public))
        }
        None => (None, None),
    };
    let mut dirs = vec![Path::new(folder).join(tag)];
    if latest {
        dirs.push(Path::new(folder).join("latest"));
    }
    for dir in dirs {
        fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        fs::copy(&installer, dir.join(&name))
            .map_err(|e| format!("{}: {e}", installer.display()))?;
        let details = dir.join("botcito-update.json");
        fs::write(&details, &text).map_err(|e| format!("{}: {e}", dir.display()))?;
        let _ = fs::remove_file(sign::sig_path(&details));
        if let Some(key) = &key {
            sign::sign_for_trials(&details, key)?;
        }
        if bad_signature {
            // One byte of the size changed after signing.
            fs::write(&details, text.replacen("\"size\": ", "\"size\": 1", 1))
                .map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        println!("Fake release: {}", dir.display());
    }
    if let Some(public) = public {
        println!("Trust its key in a debug build with:");
        println!("  $env:BOTCITO_UPDATE_TEST_KEY = \"{public}\"");
    }
    Ok(())
}
