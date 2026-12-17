//! Loading codex-pet packages (`pet.json` + spritesheet). See `docs/codex-pet-format.md`.

use crate::recipes::{FILE, Recipes, Source};
use anyhow::{Context as _, Result, bail};
use gpui::RenderImage;
use image::{Frame, ImageBuffer, Rgba, RgbaImage, imageops};
use serde::Deserialize;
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

/// Pets embedded in the binary:
/// `(id, pet.json, spritesheet, personality.md, animations.json)`.
/// The first one is the default.
const BUNDLED: &[(&str, &str, &[u8], &str, &str)] = &[
    (
        "otto",
        include_str!("../assets/pets/otto/pet.json"),
        include_bytes!("../assets/pets/otto/spritesheet.webp"),
        include_str!("../assets/pets/otto/personality.md"),
        include_str!("../assets/pets/otto/animations.json"),
    ),
    (
        "gesia",
        include_str!("../assets/pets/gesia/pet.json"),
        include_bytes!("../assets/pets/gesia/spritesheet.webp"),
        include_str!("../assets/pets/gesia/personality.md"),
        include_str!("../assets/pets/gesia/animations.json"),
    ),
];

/// Optional file in a pet package with the default personality.
pub const PERSONALITY_SEED_FILE: &str = "personality.md";

/// Ids of the bundled pets, default first.
pub fn bundled_ids() -> impl Iterator<Item = &'static str> {
    BUNDLED.iter().map(|(id, _, _, _, _)| *id)
}

/// Id of the default bundled pet.
pub const DEFAULT_BUNDLED: &str = "otto";

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Manifest {
    id: Option<String>,
    display_name: Option<String>,
    description: Option<String>,
    spritesheet_path: Option<String>,
    /// codex-pet atlas version (absent or 1 = v1, 2 = v2). Only a hint: the
    /// image decides whether look poses are used.
    sprite_version_number: Option<u32>,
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

pub struct Pet {
    pub id: String,
    pub display_name: String,
    pub description: String,
    /// Text of the package's optional `personality.md`.
    pub personality_file: Option<String>,
    /// `rows[row][col]`; each row only holds its non-empty leading cells.
    pub rows: Vec<Vec<PetFrame>>,
    /// The 16 look poses of a v2 atlas, indexed by direction (0 = up,
    /// clockwise). `None` unless all 16 cells are drawn.
    pub look: Option<Box<[PetFrame; LOOK_DIRS]>>,
    /// First idle frame, RGBA, used for the tray icon.
    pub icon_source: RgbaImage,
    /// Bounding box of the solid body in the first idle frame, cell pixels
    /// `(x0, y0, x1, y1)`, end exclusive. Used for collisions.
    pub body: (u32, u32, u32, u32),
    /// Number of solid pixels in the first idle frame; drives the estimated mass.
    pub area: u32,
    /// Animation recipes: built-in defaults with the pet's `animations.json`
    /// files layered on top.
    pub recipes: Recipes,
}

/// Reads an optional recipe file for layering.
fn recipe_source(label: String, path: &Path) -> Source {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => Ok(Some(t)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.to_string()),
    };
    Source { label, text }
}

/// The pet's user data folder, where the owner may put an `animations.json`
/// that overrides the package's. Tests never read the real one.
fn user_data_dir(data_id: &str) -> Option<PathBuf> {
    if cfg!(test) {
        return None;
    }
    Some(crate::pet_data::PetData::open(data_id).dir().to_path_buf())
}

impl Pet {
    /// A bundled pet by id; unknown ids fall back to the default pet.
    pub fn bundled(id: &str) -> Pet {
        let (bid, json, sheet, personality, animations) = BUNDLED
            .iter()
            .find(|(i, _, _, _, _)| *i == id)
            .unwrap_or(&BUNDLED[0]);
        let mut pet = Self::from_parts(json, sheet, bid).expect("bundled pet is valid");
        pet.personality_file = Some(personality.to_string());
        let user = user_data_dir(&pet.data_id());
        let package = Source {
            label: format!("{FILE} (bundled {bid})"),
            text: Ok(Some(animations.to_string())),
        };
        pet.load_recipes(vec![package], user.as_deref());
        pet
    }

    /// Display name of a bundled pet, read from its `pet.json`.
    pub fn bundled_display_name(id: &str) -> String {
        BUNDLED
            .iter()
            .find(|(i, _, _, _, _)| *i == id)
            .and_then(|(_, json, _, _, _)| serde_json::from_str::<Manifest>(json).ok())
            .and_then(|m| m.display_name)
            .unwrap_or_else(|| id.to_string())
    }

    /// Personality seed of a bundled pet, without decoding its spritesheet.
    pub fn bundled_personality(id: &str) -> String {
        BUNDLED
            .iter()
            .find(|(i, _, _, _, _)| *i == id)
            .map(|(_, _, _, p, _)| p.trim().to_string())
            .unwrap_or_default()
    }

    pub fn load_dir(dir: &Path) -> Result<Pet> {
        let mut pet = Self::load_package(dir)?;
        let user = user_data_dir(&pet.data_id());
        let package = recipe_source(format!("{} (pet folder)", FILE), &dir.join(FILE));
        pet.load_recipes(vec![package], user.as_deref());
        Ok(pet)
    }

    /// Layers `package` sources, then the user data folder's file, over the
    /// built-in recipes.
    fn load_recipes(&mut self, mut sources: Vec<Source>, user_dir: Option<&Path>) {
        if let Some(dir) = user_dir {
            sources.push(recipe_source(
                format!("{} (user folder)", FILE),
                &dir.join(FILE),
            ));
        }
        self.recipes = Recipes::resolve(self.has_look(), &self.row_counts(), &sources);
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

    /// `pet.json`, the spritesheet and `personality.md` of a pet folder.
    fn load_package(dir: &Path) -> Result<Pet> {
        let json_path = dir.join("pet.json");
        let json = std::fs::read_to_string(&json_path)
            .with_context(|| format!("{} not found", json_path.display()))?;
        let manifest: Manifest = serde_json::from_str(&json).context("pet.json is not valid")?;
        let sheet_name = manifest
            .spritesheet_path
            .clone()
            .unwrap_or_else(|| "spritesheet.webp".into());
        let sheet_path = dir.join(&sheet_name);
        let bytes = std::fs::read(&sheet_path)
            .with_context(|| format!("{} not found", sheet_path.display()))?;
        let folder = dir
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "pet".into());
        let mut pet = Self::from_parts(&json, &bytes, &folder)?;
        // Optional and only read: a package without it loads as before.
        pet.personality_file = std::fs::read_to_string(dir.join(PERSONALITY_SEED_FILE))
            .ok()
            .filter(|t| !t.trim().is_empty());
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
    fn from_parts(json: &str, sheet: &[u8], fallback_id: &str) -> Result<Pet> {
        let manifest: Manifest = serde_json::from_str(json).context("pet.json is not valid")?;
        let sheet = image::load_from_memory(sheet)
            .context("could not decode the spritesheet")?
            .into_rgba8();
        let (w, h) = sheet.dimensions();
        if w % CELL_W != 0 || h % CELL_H != 0 || h / CELL_H < MIN_ROWS {
            bail!(
                "unexpected spritesheet size {w}x{h} (expected a grid of {CELL_W}x{CELL_H} cells with at least {MIN_ROWS} rows, e.g. 1536x1872)"
            );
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
            bail!("the idle row (row 0) is empty");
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
        let id = manifest
            .id
            .clone()
            .filter(|i| !i.trim().is_empty())
            .unwrap_or_else(|| fallback_id.to_string());
        Ok(Pet {
            display_name: manifest.display_name.clone().unwrap_or_else(|| id.clone()),
            description: manifest.description.clone().unwrap_or_default(),
            personality_file: None,
            id,
            recipes: Recipes::defaults(look.is_some()),
            rows,
            look,
            icon_source,
            body: (x0, y0, x1, y1),
            area: area.max(1),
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
        let src = &self.icon_source;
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
fn load_look(sheet: &RgbaImage, cols: u32) -> Option<Box<[PetFrame; LOOK_DIRS]>> {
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
    frames.try_into().ok().map(Box::new)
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

    #[test]
    fn bundled_pets_match_the_codex_layout() {
        for id in bundled_ids() {
            let pet = Pet::bundled(id);
            assert_eq!(pet.id, id);
            let counts: Vec<usize> = (0..9).map(|r| pet.frame_count(r)).collect();
            // v2 art: the idle row has one more frame than the guide's 6.
            assert_eq!(counts, vec![7, 8, 8, 4, 5, 8, 6, 6, 6], "{id}");
            assert!(pet.has_look(), "{id}");
        }
    }

    #[test]
    fn bundled_sheet_cropped_to_nine_rows_has_no_look() {
        let src = image::load_from_memory(BUNDLED[0].2).unwrap().into_rgba8();
        let v1 = imageops::crop_imm(&src, 0, 0, src.width(), MIN_ROWS * CELL_H).to_image();
        let mut bytes = Vec::new();
        v1.write_to(
            &mut std::io::Cursor::new(&mut bytes),
            image::ImageFormat::Png,
        )
        .unwrap();
        let pet = Pet::from_parts(BUNDLED[0].1, &bytes, "otto").unwrap();
        assert!(!pet.has_look());
        assert_eq!(pet.frame_count(row::IDLE), 7);
    }

    #[test]
    fn bundled_pets_seed_from_their_personality_file() {
        for id in bundled_ids() {
            let pet = Pet::bundled(id);
            assert!(pet.personality_file.is_some(), "{id}");
            assert!(pet.personality_seed().contains(&pet.display_name), "{id}");
            assert_eq!(Pet::bundled_personality(id), pet.personality_seed());
        }
    }

    /// Copies a bundled pet's files into a temp folder, as a user package.
    fn package(name: &str, json: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir()
            .join(format!("botcito-test-pkg-{}", fastrand::u64(..)))
            .join(name);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("pet.json"), json).unwrap();
        std::fs::write(dir.join("spritesheet.webp"), BUNDLED[0].2).unwrap();
        dir
    }

    #[test]
    fn package_without_personality_file_loads_as_before_and_seeds_from_description() {
        let dir = package("my-pet", BUNDLED[0].1);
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
        let src = image::load_from_memory(BUNDLED[0].2).unwrap().into_rgba8();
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
            let pet = Pet::bundled(id);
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
        let dir = package("recipe-pet", BUNDLED[0].1);
        let user = dir.parent().unwrap().join("user");
        std::fs::create_dir_all(&user).unwrap();
        let load = |dir: &Path, user: &Path| {
            let mut pet = Pet::load_package(dir).unwrap();
            let pkg = recipe_source("pkg".into(), &dir.join(FILE));
            pet.load_recipes(vec![pkg], Some(user));
            pet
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
    fn unknown_bundled_id_falls_back_to_default() {
        assert_eq!(Pet::bundled("nope").id, DEFAULT_BUNDLED);
    }
}
