//! Loading codex-pet packages (`pet.json` + spritesheet). See `docs/codex-pet-format.md`.

use crate::i18n::Message;
use crate::recipes::{FILE, Recipes, Source, Which};
use gpui::RenderImage;
use image::{Frame, ImageBuffer, Rgba, RgbaImage, imageops};
use serde::Deserialize;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub const CELL_W: u32 = 192;
pub const CELL_H: u32 = 208;
pub const MIN_ROWS: u32 = 9;
/// codex-pet v2: rows 9 and 10 hold 16 look poses (0° up, clockwise, 22.5° steps).
pub const LOOK_ROW: u32 = 9;
pub const LOOK_DIRS: usize = 16;

/// Standard rows of the codex-pet atlas (v1 and v2 share rows 0-8).
pub mod row {
    pub const IDLE: usize = 0;
    pub const RUNNING_RIGHT: usize = 1;
    pub const RUNNING_LEFT: usize = 2;
    pub const WAVING: usize = 3;
    pub const JUMPING: usize = 4;
    pub const FAILED: usize = 5;
    #[allow(dead_code)]
    pub const WAITING: usize = 6;
    #[allow(dead_code)]
    pub const RUNNING: usize = 7;
    #[allow(dead_code)]
    pub const REVIEW: usize = 8;
}

/// Optional file in a pet package with the default personality.
pub const PERSONALITY_SEED_FILE: &str = "personality.md";

/// Id of the default bundled pet.
pub const DEFAULT_BUNDLED: &str = "otto";

/// The folder with the bundled pets, one subfolder each, next to the program.
pub fn bundled_dir() -> PathBuf {
    #[cfg(test)]
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    #[cfg(not(test))]
    let dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .unwrap_or_default();
    dir.join("pets")
}

/// `pet.json`.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    id: Option<String>,
    display_name: Option<String>,
    description: Option<String>,
    spritesheet_path: Option<String>,
    /// codex-pet atlas version (absent or 1 = v1, 2 = v2). Only a hint: the
    /// image decides whether look poses are used.
    pub sprite_version_number: Option<u32>,
}

impl Manifest {
    pub fn parse(json: &str) -> Result<Manifest, PetError> {
        serde_json::from_str(json.trim_start_matches('\u{feff}')).map_err(|e| PetError::Json {
            line: e.line(),
            column: e.column(),
        })
    }

    /// Reads the `pet.json` of a pet folder.
    pub fn read(dir: &Path) -> Result<Manifest, PetError> {
        let path = dir.join("pet.json");
        let json = std::fs::read_to_string(&path).map_err(|e| PetError::file(&path, e))?;
        Self::parse(&json)
    }

    /// The spritesheet, relative to the pet folder.
    pub fn sheet(&self) -> &str {
        self.spritesheet_path
            .as_deref()
            .unwrap_or("spritesheet.webp")
    }

    /// The id, unless it is missing or blank.
    pub fn id(&self) -> Option<&str> {
        self.id.as_deref().filter(|i| !i.trim().is_empty())
    }

    pub fn display_name(&self) -> Option<&str> {
        self.display_name.as_deref().or(self.id())
    }
}

/// Why a pet can't be loaded.
#[derive(Debug, Clone, PartialEq)]
pub enum PetError {
    Missing(String),
    Unreadable { file: String, error: String },
    Json { line: usize, column: usize },
    NotAPicture,
    SheetSize { w: u32, h: u32 },
    NoIdleFrames,
}

impl PetError {
    fn file(path: &Path, e: std::io::Error) -> PetError {
        let file = path.display().to_string();
        match e.kind() {
            ErrorKind::NotFound => PetError::Missing(file),
            _ => PetError::Unreadable {
                file,
                error: e.to_string(),
            },
        }
    }

    pub fn message(&self) -> Message {
        match self {
            PetError::Missing(file) => Message::new("pet_error.missing").arg("file", file),
            PetError::Unreadable { file, error } => Message::new("pet_error.unreadable")
                .arg("file", file)
                .arg("error", error),
            PetError::Json { line, column } => Message::new("pet_error.json")
                .arg("line", line)
                .arg("column", column),
            PetError::NotAPicture => Message::new("pet_error.not_a_picture"),
            PetError::SheetSize { w, h } => {
                Message::new("pet_error.sheet_size").arg("w", w).arg("h", h)
            }
            PetError::NoIdleFrames => Message::new("pet_error.no_idle_frames"),
        }
    }
}

/// Which frame of a pet to show: a cell of the standard rows, or a look pose.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameRef {
    Cell(usize, usize),
    /// Look direction 0..16 (0 = up, clockwise).
    Look(usize),
}

/// Horizontal run of opaque pixels: `(y, x_start, x_end_exclusive)` in cell pixels.
pub type Run = (u16, u16, u16);

pub struct PetFrame {
    pub image: Arc<RenderImage>,
    pub shadow: Arc<RenderImage>,
    /// Opaque area of the sprite alone.
    pub runs: Vec<Run>,
    /// Opaque area of sprite + shadow.
    pub runs_with_shadow: Vec<Run>,
}

/// A loaded pet. The pictures are shared, so a clone with other recipes is cheap.
#[derive(Clone)]
pub struct Pet {
    pub id: String,
    pub display_name: String,
    pub description: String,
    /// Text of the package's optional `personality.md`.
    pub personality_file: Option<String>,
    /// `rows[row][col]`; each row only holds its non-empty leading cells.
    pub rows: Arc<Vec<Vec<PetFrame>>>,
    /// The 16 look poses of a v2 atlas, indexed by direction (0 = up,
    /// clockwise). `None` unless all 16 cells are drawn.
    pub look: Option<Arc<[PetFrame; LOOK_DIRS]>>,
    /// First idle frame, RGBA, used for the tray icon.
    pub icon_source: Arc<RgbaImage>,
    /// Bounding box of the solid body in the first idle frame, cell pixels
    /// `(x0, y0, x1, y1)`, end exclusive. Used for collisions.
    pub body: (u32, u32, u32, u32),
    /// Number of solid pixels in the first idle frame; drives the estimated mass.
    pub area: u32,
    /// Animation recipes: built-in defaults with the pet's `animations.json`
    /// files layered on top.
    pub recipes: Recipes,
    /// The package's `animations.json`, as it was when the pet was loaded.
    own_recipes: Source,
}

/// Reads an optional text file: `Ok(None)` when it is not there.
pub fn read_optional(path: &Path) -> Result<Option<String>, String> {
    match std::fs::read_to_string(path) {
        Ok(t) => Ok(Some(t)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}

impl Pet {
    /// The copy of the default pet inside the program, for when no pet can be
    /// loaded: without one there would be nothing to show or click.
    pub fn built_in() -> Pet {
        let mut pet = Self::from_parts(
            include_str!("../assets/pets/otto/pet.json"),
            include_bytes!("../assets/pets/otto/spritesheet.webp"),
            DEFAULT_BUNDLED,
        )
        .expect("the built-in pet is valid");
        pet.personality_file = Some(include_str!("../assets/pets/otto/personality.md").into());
        pet.own_recipes.text = Ok(Some(
            include_str!("../assets/pets/otto/animations.json").into(),
        ));
        pet.with_user_recipes()
    }

    /// A bundled pet, by id.
    #[cfg(test)]
    pub fn bundled(id: &str) -> Pet {
        Pet::load_dir(&bundled_dir().join(id)).unwrap()
    }

    /// Otto's pictures, with or without the look poses, and `own` as its
    /// `animations.json`.
    #[cfg(test)]
    pub fn for_tests(own: Option<&str>, has_look: bool) -> Pet {
        static OTTO: std::sync::OnceLock<Pet> = std::sync::OnceLock::new();
        let mut pet = OTTO.get_or_init(|| Pet::bundled(DEFAULT_BUNDLED)).clone();
        if !has_look {
            pet.look = None;
        }
        pet.own_recipes.text = Ok(own.map(str::to_string));
        pet.with_user_recipes()
    }

    /// Loads a pet folder, with the user's recipes on top.
    pub fn load_dir(dir: &Path) -> Result<Pet, PetError> {
        Ok(Self::load_package(dir)?.with_user_recipes())
    }

    /// The same pet with the user's `animations.json` as it is now.
    pub fn with_user_recipes(&self) -> Pet {
        // Tests never read the real user folder.
        if cfg!(test) {
            return self.with_recipes_in(None);
        }
        self.with_recipes_in(Some(self.data().dir()))
    }

    pub(crate) fn with_recipes_in(&self, user_dir: Option<&Path>) -> Pet {
        let mut sources = vec![self.own_recipes.clone()];
        sources.extend(user_dir.map(crate::recipe_copy::user_source));
        Pet {
            recipes: Recipes::resolve(self.has_look(), &self.row_counts(), &sources),
            ..self.clone()
        }
    }

    /// The same pet without the user's file.
    pub fn original(&self) -> Pet {
        self.with_recipes_in(None)
    }

    /// The package's `animations.json` can't be used at all.
    pub fn own_recipes_broken(&self) -> bool {
        use crate::recipes::What;
        self.original().recipes.warnings.iter().any(|w| {
            !matches!(
                w.what,
                What::UnknownField(_)
                    | What::UnknownAction(_)
                    | What::Action { .. }
                    | What::Settings
                    | What::UnknownSetting(_)
                    | What::Setting(_)
            )
        })
    }

    /// The pet's personality, memory and recipes of the user.
    pub fn data(&self) -> crate::pet_data::PetData {
        crate::pet_data::PetData::open(&self.data_id())
    }

    /// Whether both show the very same loaded pictures.
    pub fn same_pictures(&self, other: &Pet) -> bool {
        Arc::ptr_eq(&self.rows, &other.rows)
    }

    /// Drawn cells of each row, rows 0-10 (look rows count 8 when present).
    pub fn row_counts(&self) -> Vec<usize> {
        let mut counts: Vec<usize> = self.rows.iter().map(|r| r.len()).collect();
        if self.has_look() {
            counts.resize(LOOK_ROW as usize, 0);
            counts.extend([8, 8]);
        }
        counts
    }

    /// The files of a pet folder.
    fn load_package(dir: &Path) -> Result<Pet, PetError> {
        let path = dir.join("pet.json");
        let json = std::fs::read_to_string(&path).map_err(|e| PetError::file(&path, e))?;
        let sheet = dir.join(Manifest::parse(&json)?.sheet());
        let bytes = std::fs::read(&sheet).map_err(|e| PetError::file(&sheet, e))?;
        let folder = dir
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "pet".into());
        let mut pet = Self::from_parts(&json, &bytes, &folder)?;
        // Optional and only read: a package without it loads as before.
        pet.personality_file = std::fs::read_to_string(dir.join(PERSONALITY_SEED_FILE))
            .ok()
            .filter(|t| !t.trim().is_empty());
        pet.own_recipes.text = read_optional(&dir.join(FILE));
        Ok(pet)
    }

    /// The id used for the pet's data folder (personality and memory).
    pub fn data_id(&self) -> String {
        crate::pet_data::normalize_id(&self.id)
    }

    /// The personality used while the user has not saved one: the package's
    /// `personality.md`, else the `pet.json` description.
    pub fn personality_seed(&self) -> String {
        match &self.personality_file {
            Some(t) => t.trim().to_string(),
            None => self.description.trim().to_string(),
        }
    }

    /// `fallback_id` is used when `pet.json` has no `id` (the folder name).
    pub fn from_parts(json: &str, sheet: &[u8], fallback_id: &str) -> Result<Pet, PetError> {
        let manifest = Manifest::parse(json)?;
        let sheet = image::load_from_memory(sheet)
            .map_err(|_| PetError::NotAPicture)?
            .into_rgba8();
        let (w, h) = sheet.dimensions();
        if w % CELL_W != 0 || h % CELL_H != 0 || h / CELL_H < MIN_ROWS {
            return Err(PetError::SheetSize { w, h });
        }
        let cols = w / CELL_W;
        let mut rows = Vec::new();
        for r in 0..MIN_ROWS {
            let mut frames = Vec::new();
            for c in 0..cols {
                let cell =
                    imageops::crop_imm(&sheet, c * CELL_W, r * CELL_H, CELL_W, CELL_H).to_image();
                if cell.pixels().all(|p| p[3] == 0) {
                    break;
                }
                frames.push(make_frame(cell));
            }
            rows.push(frames);
        }
        if rows[row::IDLE].is_empty() {
            return Err(PetError::NoIdleFrames);
        }
        let look = load_look(&sheet, cols);
        let declared_v2 = manifest.sprite_version_number == Some(2);
        if declared_v2 != look.is_some() {
            eprintln!(
                "pet {fallback_id}: spriteVersionNumber is {:?} but the spritesheet {} look poses; using the image",
                manifest.sprite_version_number,
                if look.is_some() {
                    "has"
                } else {
                    "has no complete"
                }
            );
        }
        let icon_source = imageops::crop_imm(&sheet, 0, 0, CELL_W, CELL_H).to_image();
        let (mut area, mut x0, mut y0, mut x1, mut y1) = (0u32, CELL_W, CELL_H, 0u32, 0u32);
        for (x, y, p) in icon_source.enumerate_pixels() {
            if p[3] > 128 {
                area += 1;
                x0 = x0.min(x);
                y0 = y0.min(y);
                x1 = x1.max(x + 1);
                y1 = y1.max(y + 1);
            }
        }
        if area == 0 {
            (x0, y0, x1, y1) = (0, 0, CELL_W, CELL_H);
        }
        let id = manifest.id().unwrap_or(fallback_id).to_string();
        Ok(Pet {
            display_name: manifest.display_name.clone().unwrap_or_else(|| id.clone()),
            description: manifest.description.clone().unwrap_or_default(),
            personality_file: None,
            id,
            recipes: Recipes::defaults(look.is_some()),
            rows: Arc::new(rows),
            look,
            icon_source: Arc::new(icon_source),
            body: (x0, y0, x1, y1),
            area: area.max(1),
            own_recipes: Source {
                file: Which::Assistant,
                text: Ok(None),
                base: None,
            },
        })
    }

    #[cfg(test)]
    pub fn frame_count(&self, row: usize) -> usize {
        self.rows.get(row).map_or(0, |r| r.len())
    }

    /// Whether the pet has the 16 look poses of a codex-pet v2 atlas.
    pub fn has_look(&self) -> bool {
        self.look.is_some()
    }

    /// The frame for `f`; a look pose on a pet without them falls back to idle.
    pub fn frame_ref(&self, f: FrameRef) -> &PetFrame {
        match f {
            FrameRef::Cell(r, c) => self.frame(r, c),
            FrameRef::Look(d) => match &self.look {
                Some(look) => &look[d % LOOK_DIRS],
                None => self.frame(row::IDLE, 0),
            },
        }
    }

    /// Returns the requested frame, clamping the column and falling back to idle.
    pub fn frame(&self, row: usize, col: usize) -> &PetFrame {
        match self.rows.get(row) {
            Some(frames) if !frames.is_empty() => &frames[col.min(frames.len() - 1)],
            _ => &self.rows[row::IDLE][0],
        }
    }

    /// Square RGBA icon of `size`x`size` pixels cropped around the idle sprite.
    pub fn icon_rgba(&self, size: u32) -> (Vec<u8>, u32, u32) {
        let src = &*self.icon_source;
        let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0, 0);
        for (x, y, p) in src.enumerate_pixels() {
            if p[3] > 16 {
                x0 = x0.min(x);
                y0 = y0.min(y);
                x1 = x1.max(x);
                y1 = y1.max(y);
            }
        }
        if x0 > x1 {
            (x0, y0, x1, y1) = (0, 0, CELL_W - 1, CELL_H - 1);
        }
        let side = (x1 - x0 + 1).max(y1 - y0 + 1);
        let mut square = RgbaImage::new(side, side);
        let ox = (side - (x1 - x0 + 1)) / 2;
        let oy = (side - (y1 - y0 + 1)) / 2;
        let crop = imageops::crop_imm(src, x0, y0, x1 - x0 + 1, y1 - y0 + 1).to_image();
        imageops::overlay(&mut square, &crop, ox as i64, oy as i64);
        let icon = imageops::resize(&square, size, size, imageops::FilterType::Lanczos3);
        (icon.into_raw(), size, size)
    }
}

/// Rows 9-10 as 16 look poses, only when the sheet has them and every cell is drawn.
fn load_look(sheet: &RgbaImage, cols: u32) -> Option<Arc<[PetFrame; LOOK_DIRS]>> {
    let rows = sheet.height() / CELL_H;
    if rows < LOOK_ROW + 2 || cols < 8 {
        return None;
    }
    let mut cells = Vec::with_capacity(LOOK_DIRS);
    for d in 0..LOOK_DIRS as u32 {
        let (r, c) = (LOOK_ROW + d / 8, d % 8);
        let cell = imageops::crop_imm(sheet, c * CELL_W, r * CELL_H, CELL_W, CELL_H).to_image();
        if cell.pixels().all(|p| p[3] == 0) {
            return None;
        }
        cells.push(cell);
    }
    let frames: Vec<PetFrame> = cells.into_iter().map(make_frame).collect();
    frames.try_into().ok().map(Arc::new)
}

fn make_frame(cell: RgbaImage) -> PetFrame {
    let shadow = make_shadow(&cell);
    let runs = opaque_runs(|x, y| cell.get_pixel(x, y)[3] > 24);
    let runs_with_shadow =
        opaque_runs(|x, y| cell.get_pixel(x, y)[3] > 24 || shadow.get_pixel(x, y)[3] > 24);
    PetFrame {
        image: to_render_image(cell),
        shadow: to_render_image(shadow),
        runs,
        runs_with_shadow,
    }
}

/// Soft drop shadow: the sprite silhouette, shifted down and blurred.
fn make_shadow(cell: &RgbaImage) -> RgbaImage {
    const OFFSET_Y: i32 = 4;
    const RADIUS: i32 = 5;
    const OPACITY: f32 = 0.45;
    let (w, h) = (CELL_W as i32, CELL_H as i32);
    let mut alpha = vec![0f32; (w * h) as usize];
    for y in 0..h {
        let sy = y - OFFSET_Y;
        if sy < 0 {
            continue;
        }
        for x in 0..w {
            alpha[(y * w + x) as usize] = cell.get_pixel(x as u32, sy as u32)[3] as f32;
        }
    }
    for _ in 0..2 {
        alpha = box_blur(&alpha, w, h, RADIUS);
    }
    ImageBuffer::from_fn(CELL_W, CELL_H, |x, y| {
        let a = alpha[(y as i32 * w + x as i32) as usize] * OPACITY;
        Rgba([0, 0, 0, a.round().clamp(0.0, 255.0) as u8])
    })
}

fn box_blur(src: &[f32], w: i32, h: i32, r: i32) -> Vec<f32> {
    let norm = 1.0 / (2 * r + 1) as f32;
    let mut tmp = vec![0f32; src.len()];
    for y in 0..h {
        for x in 0..w {
            let mut sum = 0.0;
            for k in -r..=r {
                let xx = (x + k).clamp(0, w - 1);
                sum += src[(y * w + xx) as usize];
            }
            tmp[(y * w + x) as usize] = sum * norm;
        }
    }
    let mut out = vec![0f32; src.len()];
    for y in 0..h {
        for x in 0..w {
            let mut sum = 0.0;
            for k in -r..=r {
                let yy = (y + k).clamp(0, h - 1);
                sum += tmp[(yy * w + x) as usize];
            }
            out[(y * w + x) as usize] = sum * norm;
        }
    }
    out
}

fn opaque_runs(opaque: impl Fn(u32, u32) -> bool) -> Vec<Run> {
    // Grow runs a little so anti-aliased edges are never clipped by the window region.
    const PAD: i32 = 2;
    let mut runs = Vec::new();
    for y in 0..CELL_H {
        let mut x = 0;
        while x < CELL_W {
            if opaque(x, y) {
                let start = x;
                while x < CELL_W && opaque(x, y) {
                    x += 1;
                }
                let s = (start as i32 - PAD).max(0) as u16;
                let e = (x as i32 + PAD).min(CELL_W as i32) as u16;
                match runs.last_mut() {
                    Some((ry, _, re)) if *ry == y as u16 && *re >= s => *re = e,
                    _ => runs.push((y as u16, s, e)),
                }
            } else {
                x += 1;
            }
        }
    }
    runs
}

/// gpui expects BGRA with straight alpha.
fn to_render_image(mut img: RgbaImage) -> Arc<RenderImage> {
    for p in img.pixels_mut() {
        p.0.swap(0, 2);
    }
    Arc::new(RenderImage::new([Frame::new(img)]))
}

#[cfg(test)]
mod tests {
    use super::*;

    const OTTO_JSON: &str = include_str!("../assets/pets/otto/pet.json");
    const OTTO_SHEET: &[u8] = include_bytes!("../assets/pets/otto/spritesheet.webp");

    /// Every folder in `assets/pets`.
    fn bundled_ids() -> Vec<String> {
        let ids: Vec<String> = std::fs::read_dir(bundled_dir())
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        assert!(ids.iter().any(|i| i == DEFAULT_BUNDLED) && ids.len() >= 2);
        ids
    }

    #[test]
    fn bundled_pets_match_the_codex_layout() {
        for id in bundled_ids() {
            let pet = Pet::bundled(&id);
            assert_eq!(pet.id, id);
            let counts: Vec<usize> = (0..9).map(|r| pet.frame_count(r)).collect();
            // v2 art: the idle row has one more frame than the guide's 6.
            assert_eq!(counts, vec![7, 8, 8, 4, 5, 8, 6, 6, 6], "{id}");
            assert!(pet.has_look(), "{id}");
        }
    }

    #[test]
    fn bundled_sheet_cropped_to_nine_rows_has_no_look() {
        let src = image::load_from_memory(OTTO_SHEET).unwrap().into_rgba8();
        let v1 = imageops::crop_imm(&src, 0, 0, src.width(), MIN_ROWS * CELL_H).to_image();
        let mut bytes = Vec::new();
        v1.write_to(
            &mut std::io::Cursor::new(&mut bytes),
            image::ImageFormat::Png,
        )
        .unwrap();
        let pet = Pet::from_parts(OTTO_JSON, &bytes, "otto").unwrap();
        assert!(!pet.has_look());
        assert_eq!(pet.frame_count(row::IDLE), 7);
    }

    #[test]
    fn bundled_pets_seed_from_their_personality_file() {
        for id in bundled_ids() {
            let pet = Pet::bundled(&id);
            assert!(pet.personality_file.is_some(), "{id}");
            assert!(pet.personality_seed().contains(&pet.display_name), "{id}");
        }
    }

    /// Copies a bundled pet's files into a temp folder, as a user package.
    fn package(name: &str, json: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir()
            .join(format!("botcito-test-pkg-{}", fastrand::u64(..)))
            .join(name);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("pet.json"), json).unwrap();
        std::fs::write(dir.join("spritesheet.webp"), OTTO_SHEET).unwrap();
        dir
    }

    #[test]
    fn package_without_personality_file_loads_as_before_and_seeds_from_description() {
        let dir = package("my-pet", OTTO_JSON);
        let pet = Pet::load_dir(&dir).unwrap();
        assert_eq!(pet.id, "otto");
        assert_eq!(pet.display_name, "Otto");
        assert_eq!(pet.personality_file, None);
        assert_eq!(pet.personality_seed(), pet.description);
        assert_eq!(pet.frame_count(row::IDLE), 7);
        std::fs::write(dir.join(PERSONALITY_SEED_FILE), "Calm and kind.\n").unwrap();
        let pet = Pet::load_dir(&dir).unwrap();
        assert_eq!(pet.personality_seed(), "Calm and kind.");
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    #[test]
    fn missing_id_uses_the_folder_name() {
        let dir = package("Folder Pet", r#"{"displayName":"F","description":"d"}"#);
        let pet = Pet::load_dir(&dir).unwrap();
        assert_eq!(pet.id, "Folder Pet");
        assert_eq!(pet.data_id(), "folder-pet");
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    /// A sheet built from the first bundled sheet: `rows` rows, where row
    /// `dst` is a copy of row `src` for each `(dst, src)` in `copies`.
    fn sheet_bytes(rows: u32, copies: &[(u32, u32)], blank: &[(u32, u32)]) -> Vec<u8> {
        let src = image::load_from_memory(OTTO_SHEET).unwrap().into_rgba8();
        let mut out = RgbaImage::new(8 * CELL_W, rows * CELL_H);
        let keep = (src.height() / CELL_H).min(rows);
        let top = imageops::crop_imm(&src, 0, 0, 8 * CELL_W, keep * CELL_H).to_image();
        imageops::replace(&mut out, &top, 0, 0);
        for &(dst, from) in copies {
            let strip = imageops::crop_imm(&src, 0, from * CELL_H, 8 * CELL_W, CELL_H).to_image();
            imageops::replace(&mut out, &strip, 0, (dst * CELL_H) as i64);
        }
        for &(r, c) in blank {
            let empty = RgbaImage::new(CELL_W, CELL_H);
            imageops::replace(&mut out, &empty, (c * CELL_W) as i64, (r * CELL_H) as i64);
        }
        let mut bytes = Vec::new();
        out.write_to(
            &mut std::io::Cursor::new(&mut bytes),
            image::ImageFormat::Png,
        )
        .unwrap();
        bytes
    }

    const V2_JSON: &str = r#"{"id":"t","spriteVersionNumber":2}"#;

    #[test]
    fn full_look_rows_give_sixteen_poses() {
        let sheet = sheet_bytes(11, &[(9, 1), (10, 2)], &[]);
        let pet = Pet::from_parts(V2_JSON, &sheet, "t").unwrap();
        assert!(pet.has_look());
        // Standard rows are untouched.
        assert_eq!(pet.frame_count(row::RUNNING_RIGHT), 8);
    }

    #[test]
    fn version_two_with_a_v1_image_loads_without_look() {
        let sheet = sheet_bytes(9, &[], &[]);
        let pet = Pet::from_parts(V2_JSON, &sheet, "t").unwrap();
        assert!(!pet.has_look());
        assert_eq!(pet.frame_count(row::IDLE), 7);
        // A look pose falls back to the idle frame.
        assert!(std::ptr::eq(
            pet.frame_ref(FrameRef::Look(3)),
            pet.frame(row::IDLE, 0)
        ));
    }

    #[test]
    fn incomplete_look_rows_load_without_look() {
        let sheet = sheet_bytes(11, &[(9, 1), (10, 2)], &[(10, 5)]);
        let pet = Pet::from_parts(V2_JSON, &sheet, "t").unwrap();
        assert!(!pet.has_look());
    }

    #[test]
    fn seven_idle_frames_load_and_blink_uses_six() {
        let mut sheet = image::load_from_memory(&sheet_bytes(9, &[], &[]))
            .unwrap()
            .into_rgba8();
        let extra = imageops::crop_imm(&sheet, 0, 0, CELL_W, CELL_H).to_image();
        imageops::replace(&mut sheet, &extra, (6 * CELL_W) as i64, 0);
        let mut bytes = Vec::new();
        sheet
            .write_to(
                &mut std::io::Cursor::new(&mut bytes),
                image::ImageFormat::Png,
            )
            .unwrap();
        let pet = Pet::from_parts(r#"{"id":"t"}"#, &bytes, "t").unwrap();
        assert_eq!(pet.frame_count(row::IDLE), 7);
        let blink = pet.recipes.get(crate::recipes::Action::Blink);
        assert_eq!(blink.row, row::IDLE);
        assert_eq!(blink.intro.iter().map(|f| f.0).max(), Some(5));
    }

    #[test]
    fn bundled_recipe_files_load_cleanly_and_equal_the_v2_defaults() {
        use crate::recipes::{Action, Recipes};
        let defaults = Recipes::defaults(true);
        for id in bundled_ids() {
            let pet = Pet::bundled(&id);
            assert!(
                pet.recipes.warnings.is_empty(),
                "{id}: {:?}",
                pet.recipes.warnings
            );
            // Writing in the chat is each pet's own (see `chat::typing`).
            let own = [Action::ChatTyping, Action::ChatAttentive];
            for a in Action::ALL.into_iter().filter(|a| !own.contains(a)) {
                assert_eq!(pet.recipes.get(a), defaults.get(a), "{id} {a:?}");
            }
            assert_eq!(pet.recipes.gaze, defaults.gaze, "{id}");
        }
    }

    #[test]
    fn recipe_files_layer_user_over_package_over_defaults() {
        use crate::recipes::{Action, default_recipe};
        let dir = package("recipe-pet", OTTO_JSON);
        let user = dir.parent().unwrap().join("user");
        std::fs::create_dir_all(&user).unwrap();
        let load = |dir: &Path, user: &Path| {
            let pet = Pet::load_package(dir).unwrap();
            pet.with_recipes_in(Some(user))
        };
        let sleep = |pet: &Pet| pet.recipes.get(Action::Sleep).looped.clone();
        let default_sleep = default_recipe(Action::Sleep, true).looped;

        // No files: defaults, no warnings.
        let pet = load(&dir, &user);
        assert_eq!(sleep(&pet), default_sleep);
        assert!(pet.recipes.warnings.is_empty());

        // Package only.
        let pkg = r#"{"version":1,"actions":{"sleep":{"row":"waiting","loop":[[3,900]]}}}"#;
        std::fs::write(dir.join(FILE), pkg).unwrap();
        assert_eq!(sleep(&load(&dir, &user)), vec![(3, 900)]);

        // Both: the user file wins.
        let usr = r#"{"version":1,"actions":{"sleep":{"row":"waiting","loop":[[4,2000]]}}}"#;
        std::fs::write(user.join(FILE), usr).unwrap();
        assert_eq!(sleep(&load(&dir, &user)), vec![(4, 2000)]);

        // User only.
        std::fs::remove_file(dir.join(FILE)).unwrap();
        assert_eq!(sleep(&load(&dir, &user)), vec![(4, 2000)]);

        // Broken JSON and a wrong version: skipped with a warning each.
        std::fs::write(dir.join(FILE), "{oops").unwrap();
        std::fs::write(user.join(FILE), r#"{"version":7,"actions":{}}"#).unwrap();
        let pet = load(&dir, &user);
        assert_eq!(sleep(&pet), default_sleep);
        assert_eq!(pet.recipes.warnings.len(), 2, "{:?}", pet.recipes.warnings);
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    #[test]
    fn the_built_in_pet_equals_the_bundled_default() {
        let (a, b) = (Pet::built_in(), Pet::bundled(DEFAULT_BUNDLED));
        assert_eq!((&a.id, &a.description), (&b.id, &b.description));
        assert_eq!(a.personality_seed(), b.personality_seed());
        assert_eq!(a.recipes, b.recipes);
        assert!(a.has_look() && !a.same_pictures(&b));
        assert!(a.with_user_recipes().same_pictures(&a));
    }

    #[test]
    fn errors_say_what_is_wrong() {
        let dir = package("bad", "{\n  \"id\": \"x\"\n  \"displayName\": 1 }");
        let error = || Pet::load_dir(&dir).err().unwrap();
        assert_eq!(error(), PetError::Json { line: 3, column: 3 });
        let no_sheet = r#"{"id":"x","spritesheetPath":"other.webp"}"#;
        std::fs::write(dir.join("pet.json"), no_sheet).unwrap();
        assert!(matches!(error(), PetError::Missing(f) if f.ends_with("other.webp")));
        std::fs::write(dir.join("other.webp"), "not a picture").unwrap();
        assert_eq!(error(), PetError::NotAPicture);
        std::fs::remove_file(dir.join("pet.json")).unwrap();
        assert!(matches!(error(), PetError::Missing(f) if f.ends_with("pet.json")));
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    #[test]
    fn every_error_has_a_text_in_every_language() {
        for e in [
            PetError::Missing("f".into()),
            PetError::Unreadable {
                file: "f".into(),
                error: "e".into(),
            },
            PetError::Json { line: 1, column: 2 },
            PetError::NotAPicture,
            PetError::SheetSize { w: 1, h: 2 },
            PetError::NoIdleFrames,
        ] {
            e.message().check_in_every_language();
        }
    }
}
