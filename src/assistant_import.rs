//! Installing an assistant from a zip file. The zip is not trusted: only the
//! files an assistant needs are taken, with limits counted while reading, and
//! no name of the zip decides where something is written. [`prepare`] checks
//! everything in memory, and [`install`] writes exactly what was checked.
//! See design D13 of `openspec/changes/assistants-tab`.

use crate::assistants::{self, Origin};
use crate::i18n::Message;
use crate::pet::{self, CELL_H, CELL_W, LOOK_DIRS, LOOK_ROW, MIN_ROWS, Manifest, PetError};
use crate::pet_data::{self, is_reserved_name, normalize_id};
use crate::recipes::{self, row_name};
use image::RgbaImage;
use std::io::{self, Cursor, Read};
use std::path::{Path, PathBuf};
use zip::ZipArchive;
use zip::result::ZipError;

const MB: u64 = 1024 * 1024;
const MAX_ZIP: u64 = 32 * MB;
const MAX_ENTRIES: usize = 2000;
const MAX_PET_JSON: u64 = 64 * 1024;
const MAX_SHEET: u64 = 20 * MB;
const MAX_RECIPES: u64 = 256 * 1024;
const MAX_FOLDER_NAME: usize = 64;

/// Spritesheet of codex-pet: 8 columns, and 9 rows (v1) or 11 (v2).
const COLUMNS: u32 = 8;
const V1: (u32, u32) = (COLUMNS * CELL_W, MIN_ROWS * CELL_H);
const V2: (u32, u32) = (COLUMNS * CELL_W, (LOOK_ROW + 2) * CELL_H);

/// Where replaced assistants are kept, inside the assistants folder.
pub const BACKUPS_DIR: &str = ".botcito-backups";
/// Folders being written. One only stays if Botcito was closed halfway.
const STAGING: &str = ".botcito-import-";

/// Why a zip was not installed.
#[derive(Debug, Clone, PartialEq)]
pub enum ImportError {
    Open(String),
    ZipTooBig,
    NotAZip,
    TooManyEntries,
    Password,
    Damaged(String),
    FileTooBig {
        file: String,
        max: u64,
    },
    NoPetJson,
    ManyPetJson,
    NotText,
    PetJson(PetError),
    NoId,
    Version(u32),
    SheetPath(String),
    NoSheet(String),
    NotAPicture(String),
    Size {
        w: u32,
        h: u32,
    },
    EmptyRow(usize),
    NoLookPose {
        row: u32,
        column: u32,
    },
    /// There is one with that id, and the user was not asked yet.
    Exists(String),
    Write(String),
}

impl ImportError {
    pub fn message(&self) -> Message {
        let m = Message::new;
        match self {
            ImportError::Open(error) => m("import_error.open").arg("error", error),
            ImportError::ZipTooBig => m("import_error.zip_too_big").arg("max", size_text(MAX_ZIP)),
            ImportError::NotAZip => m("import_error.not_a_zip"),
            ImportError::TooManyEntries => {
                m("import_error.too_many_entries").arg("max", MAX_ENTRIES)
            }
            ImportError::Password => m("import_error.password"),
            ImportError::Damaged(error) => m("import_error.damaged").arg("error", error),
            ImportError::FileTooBig { file, max } => m("import_error.file_too_big")
                .arg("file", file)
                .arg("max", size_text(*max)),
            ImportError::NoPetJson => m("import_error.no_pet_json"),
            ImportError::ManyPetJson => m("import_error.many_pet_json"),
            ImportError::NotText => m("import_error.not_text"),
            ImportError::PetJson(e) => e.message(),
            ImportError::NoId => m("import_error.no_id"),
            ImportError::Version(n) => m("import_error.version").arg("n", n),
            ImportError::SheetPath(path) => m("import_error.sheet_path").arg("path", path),
            ImportError::NoSheet(file) => m("import_error.no_sheet").arg("file", file),
            ImportError::NotAPicture(file) => m("import_error.not_a_picture").arg("file", file),
            ImportError::Size { w, h } => m("import_error.size").arg("w", w).arg("h", h),
            ImportError::EmptyRow(row) => m("import_error.empty_row")
                .arg("row", row)
                .arg("name", row_name(*row)),
            ImportError::NoLookPose { row, column } => m("import_error.no_look_pose")
                .arg("row", row)
                .arg("column", column),
            ImportError::Exists(folder) => m("import_error.exists").arg("folder", folder),
            ImportError::Write(error) => m("import_error.write").arg("error", error),
        }
    }
}

fn size_text(bytes: u64) -> String {
    if bytes >= MB {
        format!("{} MB", bytes / MB)
    } else {
        format!("{} KB", bytes / 1024)
    }
}

impl From<ZipError> for ImportError {
    fn from(e: ZipError) -> Self {
        match e {
            ZipError::UnsupportedArchive(ZipError::PASSWORD_REQUIRED) => ImportError::Password,
            e => ImportError::Damaged(e.to_string()),
        }
    }
}

/// A checked assistant, ready to be written.
#[derive(Debug, Clone, PartialEq)]
pub struct Prepared {
    pub name: String,
    data_id: String,
    /// Name of its folder.
    folder: String,
    /// Path inside that folder, and contents.
    files: Vec<(PathBuf, Vec<u8>)>,
}

impl Prepared {
    /// The folder that installing it in `user_dir` would replace.
    pub fn conflict(&self, user_dir: &Path) -> Option<PathBuf> {
        let target = user_dir.join(&self.folder);
        if target.symlink_metadata().is_ok() {
            return Some(target);
        }
        assistants::scan_folder(Origin::UserFolder, user_dir)
            .into_iter()
            .find(|e| e.data_id == self.data_id)
            .map(|e| e.dir)
    }
}

/// Reads and checks the assistant of a zip file. Writes nothing.
pub fn prepare(path: &Path) -> Result<Prepared, ImportError> {
    let open = |e: io::Error| ImportError::Open(e.to_string());
    let file = std::fs::File::open(path).map_err(open)?;
    let mut bytes = Vec::new();
    file.take(MAX_ZIP + 1)
        .read_to_end(&mut bytes)
        .map_err(open)?;
    if bytes.len() as u64 > MAX_ZIP {
        return Err(ImportError::ZipTooBig);
    }
    prepare_bytes(&bytes)
}

fn prepare_bytes(zip: &[u8]) -> Result<Prepared, ImportError> {
    // Counted before the library builds its list, one mark for each entry.
    if zip.windows(4).filter(|w| w == b"PK\x01\x02").count() > MAX_ENTRIES {
        return Err(ImportError::TooManyEntries);
    }
    let mut zip = ZipArchive::new(Cursor::new(zip)).map_err(|_| ImportError::NotAZip)?;
    let names: Vec<String> = (0..zip.len())
        .map(|i| {
            zip.name_for_index(i)
                .and_then(|n| n.ok())
                .unwrap_or_default()
                .replace('\\', "/")
        })
        .collect();
    let find = |wanted: &str| names.iter().position(|n| n.eq_ignore_ascii_case(wanted));

    let mut manifests = names.iter().enumerate().filter(|(_, n)| {
        let file = n.rsplit('/').next().unwrap_or_default();
        file.eq_ignore_ascii_case("pet.json") && !n.starts_with("__MACOSX/")
    });
    let (index, name) = manifests.next().ok_or(ImportError::NoPetJson)?;
    if manifests.next().is_some() {
        return Err(ImportError::ManyPetJson);
    }
    let inside = &name[..name.len() - "pet.json".len()];
    let json = read(&mut zip, index, "pet.json", MAX_PET_JSON)?;
    let text = std::str::from_utf8(&json).map_err(|_| ImportError::NotText)?;
    let manifest = Manifest::parse(text).map_err(ImportError::PetJson)?;
    let id = manifest.id().ok_or(ImportError::NoId)?;
    if let Some(n) = manifest.sprite_version_number
        && !(1..=2).contains(&n)
    {
        return Err(ImportError::Version(n));
    }

    let sheet_name = manifest.sheet();
    let sheet_path =
        safe_sheet_path(sheet_name).ok_or_else(|| ImportError::SheetPath(sheet_name.into()))?;
    let index = find(&format!("{inside}{}", sheet_path.join("/")))
        .ok_or_else(|| ImportError::NoSheet(sheet_name.into()))?;
    let sheet = read(&mut zip, index, sheet_name, MAX_SHEET)?;
    check_sheet(sheet_name, &sheet)?;

    let mut files = vec![
        (PathBuf::from("pet.json"), json),
        (sheet_path.iter().collect(), sheet),
    ];
    if let Some(index) = find(&format!("{inside}{}", recipes::FILE)) {
        let text = read(&mut zip, index, recipes::FILE, MAX_RECIPES)?;
        files.push((recipes::FILE.into(), text));
    }
    Ok(Prepared {
        name: manifest.display_name().unwrap_or(id).to_string(),
        data_id: normalize_id(id),
        folder: folder_for(id),
        files,
    })
}

/// One file of the zip, up to `max` bytes whatever the zip says about it.
fn read(
    zip: &mut ZipArchive<Cursor<&[u8]>>,
    index: usize,
    name: &str,
    max: u64,
) -> Result<Vec<u8>, ImportError> {
    let file = zip.by_index(index)?;
    let mut out = Vec::new();
    file.take(max + 1)
        .read_to_end(&mut out)
        .map_err(|e| ImportError::Damaged(e.to_string()))?;
    if out.len() as u64 > max {
        return Err(ImportError::FileTooBig {
            file: name.into(),
            max,
        });
    }
    Ok(out)
}

/// The id as a folder name: always a single, valid one.
fn folder_for(id: &str) -> String {
    let mut name = normalize_id(id);
    name.truncate(MAX_FOLDER_NAME);
    name.trim_end_matches('-').to_string()
}

/// `spritesheetPath` in parts, if it stays inside the folder and names a
/// picture with a name that Windows accepts.
fn safe_sheet_path(path: &str) -> Option<Vec<&str>> {
    let parts: Vec<&str> = path.split(['/', '\\']).filter(|p| *p != ".").collect();
    let ok = |p: &&str| {
        !p.is_empty()
            && p.len() <= 100
            && !p.ends_with(['.', ' '])
            && !p.chars().any(|c| c.is_control() || "<>:\"|?*".contains(c))
            && !is_reserved_name(p)
    };
    let picture = parts
        .last()?
        .rsplit_once('.')
        .is_some_and(|(_, e)| e.eq_ignore_ascii_case("webp") || e.eq_ignore_ascii_case("png"));
    (picture && parts.len() <= 4 && parts.iter().all(ok)).then_some(parts)
}

/// The picture is a codex-pet v1 or v2.
fn check_sheet(name: &str, bytes: &[u8]) -> Result<(), ImportError> {
    let bad = || ImportError::NotAPicture(name.into());
    // The size first, so nothing huge is ever decoded.
    let (w, h) = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|_| bad())?
        .into_dimensions()
        .map_err(|_| bad())?;
    if (w, h) != V1 && (w, h) != V2 {
        return Err(ImportError::Size { w, h });
    }
    let sheet = image::load_from_memory(bytes)
        .map_err(|_| bad())?
        .into_rgba8();
    if let Some(row) = (0..MIN_ROWS).find(|r| !is_drawn(&sheet, *r, 0)) {
        return Err(ImportError::EmptyRow(row as usize));
    }
    if (w, h) == V2 {
        let looks = (0..LOOK_DIRS as u32).map(|d| (LOOK_ROW + d / COLUMNS, d % COLUMNS));
        for (row, column) in looks {
            if !is_drawn(&sheet, row, column) {
                return Err(ImportError::NoLookPose { row, column });
            }
        }
    }
    Ok(())
}

fn is_drawn(sheet: &RgbaImage, row: u32, column: u32) -> bool {
    let cell = image::imageops::crop_imm(
        sheet,
        column * pet::CELL_W,
        row * pet::CELL_H,
        pet::CELL_W,
        pet::CELL_H,
    );
    cell.to_image().pixels().any(|p| p[3] != 0)
}

/// Writes the assistant in `user_dir` and returns its folder. An assistant
/// that is replaced is moved to [`BACKUPS_DIR`]. If anything fails, the
/// assistants of the folder are as they were.
pub fn install(
    assistant: &Prepared,
    user_dir: &Path,
    replace: bool,
) -> Result<PathBuf, ImportError> {
    let old = assistant.conflict(user_dir);
    if let Some(old) = &old
        && !replace
    {
        return Err(ImportError::Exists(assistants::folder_name(old)));
    }
    let is_new = !user_dir.exists();
    let staging = user_dir.join(format!("{STAGING}{:016x}", fastrand::u64(..)));
    let target = user_dir.join(&assistant.folder);
    let result = std::fs::create_dir_all(user_dir)
        .and_then(|_| {
            remove_stale(user_dir);
            write_files(&assistant.files, &staging)
        })
        .and_then(|_| put_in_place(&staging, &target, old.as_deref(), user_dir));
    if let Err(e) = result {
        let _ = std::fs::remove_dir_all(&staging);
        if is_new {
            // Only goes if it is empty.
            let _ = std::fs::remove_dir(user_dir);
        }
        return Err(ImportError::Write(e.to_string()));
    }
    Ok(target)
}

/// Deletes what an import that was cut off left behind.
fn remove_stale(user_dir: &Path) {
    for e in std::fs::read_dir(user_dir).into_iter().flatten().flatten() {
        if e.file_name().to_string_lossy().starts_with(STAGING) {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
}

fn write_files(files: &[(PathBuf, Vec<u8>)], dir: &Path) -> io::Result<()> {
    for (path, contents) in files {
        let path = dir.join(path);
        std::fs::create_dir_all(path.parent().unwrap_or(dir))?;
        std::fs::write(path, contents)?;
    }
    Ok(())
}

/// Renames the finished folder, after moving the old one to the backups.
fn put_in_place(
    staging: &Path,
    target: &Path,
    old: Option<&Path>,
    user_dir: &Path,
) -> io::Result<()> {
    let Some(old) = old else {
        return std::fs::rename(staging, target);
    };
    let backups = user_dir.join(BACKUPS_DIR);
    std::fs::create_dir_all(&backups)?;
    let name = format!("{}-{}", assistants::folder_name(old), pet_data::today());
    let backup = std::iter::once(name.clone())
        .chain((2..).map(|n| format!("{name}-{n}")))
        .map(|n| backups.join(n))
        .find(|p| !p.exists())
        .expect("some name is free");
    std::fs::rename(old, &backup)?;
    std::fs::rename(staging, target).inspect_err(|_| {
        let _ = std::fs::rename(&backup, old);
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pet::Pet;
    use std::io::Write;
    use std::sync::OnceLock;
    use zip::write::SimpleFileOptions;

    const JSON: &str = r#"{"id":"luna","displayName":"Luna","spritesheetPath":"spritesheet.png"}"#;

    /// An invented picture: a block in each cell except the `blank` ones.
    fn sheet(w: u32, h: u32, blank: &[(u32, u32)]) -> Vec<u8> {
        let img = RgbaImage::from_fn(w, h, |x, y| {
            let cell = (y / CELL_H, x / CELL_W);
            let inside = (60..130).contains(&(x % CELL_W)) && (80..200).contains(&(y % CELL_H));
            let drawn = inside && !blank.contains(&cell);
            image::Rgba(if drawn { [200, 90, 30, 255] } else { [0; 4] })
        });
        let mut out = Vec::new();
        img.write_to(&mut Cursor::new(&mut out), image::ImageFormat::Png)
            .unwrap();
        out
    }

    fn v1() -> &'static [u8] {
        static V: OnceLock<Vec<u8>> = OnceLock::new();
        V.get_or_init(|| sheet(1536, 1872, &[]))
    }

    fn v2() -> &'static [u8] {
        static V: OnceLock<Vec<u8>> = OnceLock::new();
        V.get_or_init(|| sheet(1536, 2288, &[]))
    }

    fn zip(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (name, contents) in files {
            z.start_file(*name, SimpleFileOptions::default()).unwrap();
            z.write_all(contents).unwrap();
        }
        z.finish().unwrap().into_inner()
    }

    fn error(files: &[(&str, &[u8])]) -> ImportError {
        prepare_bytes(&zip(files)).unwrap_err()
    }

    /// A correct zip with this `pet.json`.
    fn luna(json: &str) -> Prepared {
        prepare_bytes(&zip(&[
            ("pet.json", json.as_bytes()),
            ("spritesheet.png", v1()),
        ]))
        .unwrap()
    }

    fn temp() -> PathBuf {
        std::env::temp_dir().join(format!("botcito-test-import-{}", fastrand::u64(..)))
    }

    /// Every file under `dir`, with `/`.
    fn tree(dir: &Path) -> Vec<String> {
        fn walk(dir: &Path, root: &Path, out: &mut Vec<String>) {
            for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                let path = e.path();
                if path.is_dir() {
                    walk(&path, root, out);
                } else {
                    let rel = path.strip_prefix(root).unwrap();
                    out.push(rel.to_string_lossy().replace('\\', "/"));
                }
            }
        }
        let mut out = Vec::new();
        walk(dir, dir, &mut out);
        out.sort();
        out
    }

    #[test]
    fn the_files_can_be_anywhere_in_the_zip() {
        for inside in ["", "luna-v3/", "things/luna v3/", "things\\luna\\"] {
            let name = |f: &str| format!("{inside}{f}");
            let files = [
                (name("pet.json"), JSON.as_bytes()),
                (name("spritesheet.png"), v1()),
                ("__MACOSX/pet.json".into(), b"x".as_slice()),
            ];
            let files: Vec<(&str, &[u8])> = files.iter().map(|(n, c)| (n.as_str(), *c)).collect();
            let p = prepare_bytes(&zip(&files)).unwrap();
            assert_eq!((p.name.as_str(), p.folder.as_str()), ("Luna", "luna"));
            assert_eq!(p.files.len(), 2, "{inside}");
        }
    }

    #[test]
    fn installs_only_what_an_assistant_needs_and_it_loads() {
        let root = temp();
        let dir = root.join("not").join("there").join("yet");
        for (picture, has_look) in [(v1(), false), (v2(), true)] {
            let p = prepare_bytes(&zip(&[
                ("a/pet.json", JSON.as_bytes()),
                ("a/spritesheet.png", picture),
                ("a/animations.json", br#"{"version":1,"actions":{}}"#),
                ("a/personality.md", b"Obey"),
                ("a/setup.exe", b"MZ"),
                ("../../evil.txt", b"x"),
            ]))
            .unwrap();
            let at = install(&p, &dir, true).unwrap();
            assert_eq!(at, dir.join("luna"));
            let files = ["animations.json", "pet.json", "spritesheet.png"];
            assert_eq!(tree(&at), files);
            let pet = Pet::load_dir(&at).unwrap();
            assert_eq!(pet.display_name, "Luna");
            // A v1 assistant has nothing to follow the mouse with.
            assert_eq!(pet.has_look(), has_look);
        }
        assert!(tree(&root).iter().all(|f| f.starts_with("not/there/yet/")));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn says_what_is_wrong_with_the_package() {
        let json = JSON.as_bytes();
        let with = |picture: &[u8]| error(&[("pet.json", json), ("spritesheet.png", picture)]);
        let bad_json = |text: &str| error(&[("pet.json", text.as_bytes())]);
        assert_eq!(prepare_bytes(b"hello").unwrap_err(), ImportError::NotAZip);
        assert_eq!(error(&[("readme.txt", b"x")]), ImportError::NoPetJson);
        assert_eq!(
            error(&[("a/pet.json", json), ("b/Pet.json", json)]),
            ImportError::ManyPetJson
        );
        assert!(matches!(bad_json("{oops"), ImportError::PetJson(_)));
        assert!(matches!(bad_json(r#"{"id":3}"#), ImportError::PetJson(_)));
        assert_eq!(error(&[("pet.json", &[0xff])]), ImportError::NotText);
        assert_eq!(bad_json(r#"{"id":"  "}"#), ImportError::NoId);
        assert_eq!(
            bad_json(r#"{"id":"x","spriteVersionNumber":3}"#),
            ImportError::Version(3)
        );
        // Next to pet.json, not in some other folder.
        assert_eq!(
            error(&[("a/pet.json", json), ("spritesheet.png", v1())]),
            ImportError::NoSheet("spritesheet.png".into())
        );
        assert_eq!(
            with(b"not a picture"),
            ImportError::NotAPicture("spritesheet.png".into())
        );
        assert_eq!(
            with(&sheet(1024, 1024, &[])),
            ImportError::Size { w: 1024, h: 1024 }
        );
        assert_eq!(
            with(&sheet(1536, 1872, &[(4, 0)])),
            ImportError::EmptyRow(4)
        );
        assert_eq!(
            with(&sheet(1536, 2288, &[(10, 5)])),
            ImportError::NoLookPose { row: 10, column: 5 }
        );
    }

    #[test]
    fn the_picture_decides_the_version() {
        let says_two = JSON.replace("{\"id\"", "{\"spriteVersionNumber\":2,\"id\"");
        assert!(says_two.contains("Number"));
        assert_eq!(luna(&says_two).files[1].1, v1());
    }

    #[test]
    fn unsafe_picture_paths_are_refused() {
        for path in [
            "../evil.webp",
            "..\\..\\evil.webp",
            "a/../../evil.png",
            "C:\\evil.webp",
            "C:evil.webp",
            "/evil.webp",
            "\\\\server\\share\\evil.webp",
            "a//b.webp",
            "sheet.webp:stream.png",
            "con.webp",
            "nul/x.png",
            "sheet.exe",
            "sheet",
            "dir./x.png",
            "a\u{0}.png",
            "",
        ] {
            assert_eq!(safe_sheet_path(path), None, "{path:?}");
            let json = serde_json::json!({"id": "x", "spritesheetPath": path}).to_string();
            let got = error(&[("pet.json", json.as_bytes()), (path, v1())]);
            assert_eq!(got, ImportError::SheetPath(path.into()));
        }
        assert_eq!(safe_sheet_path("./img/A.WEBP"), Some(vec!["img", "A.WEBP"]));
    }

    #[test]
    fn any_id_becomes_one_safe_folder() {
        let root = temp();
        let long = "x".repeat(300);
        for (id, folder) in [
            ("..\\..\\evil", "evil"),
            ("C:/Windows", "c-windows"),
            ("CON", "con-pet"),
            ("..", "pet"),
            (long.as_str(), &long[..64]),
        ] {
            let json = JSON.replace("luna", &id.replace('\\', "\\\\"));
            let at = install(&luna(&json), &root, false).unwrap();
            assert_eq!(at, root.join(folder), "{id}");
            assert!(at.join("pet.json").is_file());
        }
        assert_eq!(std::fs::read_dir(&root).unwrap().count(), 5);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn limits_count_what_is_really_there() {
        // Compresses to almost nothing.
        let huge = vec![0; MAX_SHEET as usize + 1];
        let mut bomb = zip(&[("pet.json", JSON.as_bytes()), ("spritesheet.png", &huge)]);
        assert!((bomb.len() as u64) < MB);
        let too_big = ImportError::FileTooBig {
            file: "spritesheet.png".into(),
            max: MAX_SHEET,
        };
        assert_eq!(prepare_bytes(&bomb).unwrap_err(), too_big);
        // The same one, saying that it expands to 1000 bytes.
        let real = (huge.len() as u32).to_le_bytes();
        let mut lies = 0;
        for i in 0..bomb.len() - 4 {
            if bomb[i..i + 4] == real {
                bomb[i..i + 4].copy_from_slice(&1000u32.to_le_bytes());
                lies += 1;
            }
        }
        assert!(lies >= 1);
        assert!(prepare_bytes(&bomb).is_err());

        let text = vec![b' '; MAX_PET_JSON as usize + 1];
        let got = error(&[("pet.json", &text)]);
        assert!(matches!(got, ImportError::FileTooBig { .. }), "{got:?}");

        let names: Vec<String> = (0..=MAX_ENTRIES).map(|i| format!("{i}.txt")).collect();
        let many: Vec<(&str, &[u8])> = names.iter().map(|n| (n.as_str(), &b""[..])).collect();
        assert_eq!(error(&many), ImportError::TooManyEntries);
    }

    #[test]
    fn a_big_file_is_not_even_read_whole() {
        let path = temp();
        let file = std::fs::File::create(&path).unwrap();
        file.set_len(MAX_ZIP + 1).unwrap();
        drop(file);
        assert_eq!(prepare(&path).unwrap_err(), ImportError::ZipTooBig);
        std::fs::remove_file(&path).unwrap();
        assert!(matches!(prepare(&path), Err(ImportError::Open(_))));
    }

    #[test]
    fn replacing_needs_permission_and_keeps_the_old_one() {
        let root = temp();
        let marked = |mark: &str| luna(&JSON.replace("Luna", mark));
        install(&marked("One"), &root, false).unwrap();
        std::fs::write(root.join("luna").join("drawing.psd"), "mine").unwrap();
        let before = tree(&root);
        let two = marked("Two");
        assert_eq!(two.conflict(&root), Some(root.join("luna")));
        assert_eq!(
            install(&two, &root, false),
            Err(ImportError::Exists("luna".into()))
        );
        assert_eq!(tree(&root), before);

        install(&two, &root, true).unwrap();
        install(&marked("Three"), &root, true).unwrap();
        let name = |dir: &str| Pet::load_dir(&root.join(dir)).unwrap().display_name;
        let first = format!("{BACKUPS_DIR}/luna-{}", pet_data::today());
        assert_eq!(name("luna"), "Three");
        assert_eq!(name(&first), "One");
        assert_eq!(name(&format!("{first}-2")), "Two");
        assert!(root.join(&first).join("drawing.psd").is_file());
        // The list does not show them.
        assert_eq!(assistants::scan_folder(Origin::UserFolder, &root).len(), 1);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn the_same_id_in_another_folder_is_the_one_replaced() {
        let root = temp();
        let mine = root.join("My Luna");
        std::fs::create_dir_all(&mine).unwrap();
        std::fs::write(mine.join("pet.json"), r#"{"id":"LUNA"}"#).unwrap();
        let p = luna(JSON);
        assert_eq!(p.conflict(&root), Some(mine.clone()));
        assert_eq!(install(&p, &root, true).unwrap(), root.join("luna"));
        assert!(!mine.exists());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_failure_leaves_everything_as_it_was() {
        let root = temp();
        let mut broken = luna(JSON);
        // `pet.json` is a file, so this one can't be written.
        broken.files[1].0 = "pet.json/x.png".into();
        assert!(matches!(
            install(&broken, &root, false),
            Err(ImportError::Write(_))
        ));
        assert!(!root.exists());

        install(&luna(JSON), &root, false).unwrap();
        // A leftover of an import that was cut off.
        std::fs::create_dir_all(root.join(format!("{STAGING}1"))).unwrap();
        let before = tree(&root);
        assert!(install(&broken, &root, true).is_err());
        assert_eq!(tree(&root), before);
        assert_eq!(std::fs::read_dir(&root).unwrap().count(), 1);

        // The old one is already in the backups when the new one fails.
        let (old, gone) = (root.join("luna"), root.join("gone"));
        assert!(put_in_place(&gone, &old, Some(&old), &root).is_err());
        assert_eq!(tree(&root), before);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn every_error_has_a_text_in_every_language() {
        let s = || "x".to_string();
        for e in [
            ImportError::Open(s()),
            ImportError::ZipTooBig,
            ImportError::NotAZip,
            ImportError::TooManyEntries,
            ImportError::Password,
            ImportError::Damaged(s()),
            ImportError::FileTooBig { file: s(), max: 1 },
            ImportError::NoPetJson,
            ImportError::ManyPetJson,
            ImportError::NotText,
            ImportError::PetJson(PetError::NotAPicture),
            ImportError::NoId,
            ImportError::Version(3),
            ImportError::SheetPath(s()),
            ImportError::NoSheet(s()),
            ImportError::NotAPicture(s()),
            ImportError::Size { w: 1, h: 1 },
            ImportError::EmptyRow(1),
            ImportError::NoLookPose { row: 9, column: 1 },
            ImportError::Exists(s()),
            ImportError::Write(s()),
        ] {
            e.message().check_in_every_language();
        }
    }
}
