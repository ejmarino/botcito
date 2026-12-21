//! A stand-in for the installer in trial runs of the updates: it writes the
//! arguments it was given to `fake-installer-args.txt` next to itself and
//! ends, installing nothing. `cargo xtask fake-release --installer` takes it.

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let exe = std::path::PathBuf::from(&args[0]);
    let out = exe.with_file_name("fake-installer-args.txt");
    let _ = std::fs::write(out, args[1..].join("\n"));
}
