//! Animation recipes: which row, frames and timings each Botcito action plays.
//!
//! Every animation is a `Recipe`. The built-in defaults reproduce Botcito's
//! behaviour; a pet can override any action with an optional `animations.json`
//! (see `docs/pet-recipes.md`).

use crate::pet::row;
use crate::prefs::{OwnSettings, Setting};
pub use crate::problems::{Problem, What, Which, Why};
use serde_json::Value;
use std::sync::RwLock;
use std::time::Duration;

/// A frame: column of the recipe's row and how long it shows (ms).
pub type Frame = (usize, u64);

/// Everything Botcito makes a pet do by itself, except the gaze (see `Gaze`).
/// The interactions bring their own (see [`PluginAction`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Action {
    Rest,
    Blink,
    Wave,
    Wake,
    FallAsleep,
    Sleep,
    Stir,
    DragRight,
    DragLeft,
    WalkRight,
    WalkLeft,
    ChatTyping,
    ChatAttentive,
    ChatRunning,
    ChatFailed,
}

impl Action {
    pub const ALL: [Action; 15] = [
        Action::Rest,
        Action::Blink,
        Action::Wave,
        Action::Wake,
        Action::FallAsleep,
        Action::Sleep,
        Action::Stir,
        Action::DragRight,
        Action::DragLeft,
        Action::WalkRight,
        Action::WalkLeft,
        Action::ChatTyping,
        Action::ChatAttentive,
        Action::ChatRunning,
        Action::ChatFailed,
    ];

    /// Name used in `animations.json`.
    pub fn name(self) -> &'static str {
        match self {
            Action::Rest => "rest",
            Action::Blink => "blink",
            Action::Wave => "wave",
            Action::Wake => "wake",
            Action::FallAsleep => "fall_asleep",
            Action::Sleep => "sleep",
            Action::Stir => "stir",
            Action::DragRight => "drag_right",
            Action::DragLeft => "drag_left",
            Action::WalkRight => "walk_right",
            Action::WalkLeft => "walk_left",
            Action::ChatTyping => "chat_typing",
            Action::ChatAttentive => "chat_attentive",
            Action::ChatRunning => "chat_running",
            Action::ChatFailed => "chat_failed",
        }
    }

    pub fn from_name(name: &str) -> Option<Action> {
        Action::ALL.into_iter().find(|a| a.name() == name)
    }

    /// Frames advance with distance or speed, not time: only their order counts.
    pub fn speed_driven(self) -> bool {
        matches!(self, Action::DragRight | Action::DragLeft)
    }

    /// Whether Botcito ever asks this action to end (so an outro can play).
    pub fn has_end(self) -> bool {
        self == Action::ChatTyping
    }

    fn index(self) -> usize {
        Action::ALL.iter().position(|a| *a == self).unwrap_or(0)
    }
}

/// How one action plays: `intro` once, then `loop` while the action lasts,
/// then `outro` once when the action is asked to end.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recipe {
    pub row: usize,
    pub intro: Vec<Frame>,
    pub looped: Vec<Frame>,
    pub outro: Vec<Frame>,
    /// Without a loop: keep the last frame instead of finishing.
    pub hold: bool,
}

fn total(frames: &[Frame]) -> u64 {
    frames.iter().map(|f| f.1).sum()
}

/// The frame of `frames` at `t` ms into them (`t` < total).
fn pick(frames: &[Frame], mut t: u64) -> usize {
    for (col, ms) in frames {
        if t < *ms {
            return *col;
        }
        t -= ms;
    }
    frames.last().map_or(0, |f| f.0)
}

impl Recipe {
    fn new(row: usize, intro: &[Frame], looped: &[Frame]) -> Recipe {
        Recipe {
            row,
            intro: intro.to_vec(),
            looped: looped.to_vec(),
            outro: Vec::new(),
            hold: false,
        }
    }

    /// Column to show `elapsed` after the action started, and whether it has
    /// finished. `end` is how long after the start the action was asked to
    /// end (an outro then plays), if it was.
    pub fn frame(&self, elapsed: Duration, end: Option<Duration>) -> (usize, bool) {
        let t = elapsed.as_millis() as u64;
        if let Some(e) = end.map(|e| e.as_millis() as u64)
            && e <= t
        {
            let u = t - e;
            if u < total(&self.outro) {
                return (pick(&self.outro, u), false);
            }
            let last = self
                .outro
                .last()
                .or(self.looped.last())
                .or(self.intro.last())
                .map_or(0, |f| f.0);
            return (last, true);
        }
        let intro = total(&self.intro);
        if t < intro {
            return (pick(&self.intro, t), false);
        }
        if !self.looped.is_empty() {
            let lt = total(&self.looped).max(1);
            return (pick(&self.looped, (t - intro) % lt), false);
        }
        let last = self.intro.last().map_or(0, |f| f.0);
        (last, !self.hold)
    }

    /// End of the last pass completed by `elapsed` after the start: the intro
    /// or a whole turn of the loop. Without a loop, the last frame stays after
    /// the intro, so any moment from there on counts. `None` during the first.
    pub fn last_pass_end(&self, elapsed: Duration) -> Option<Duration> {
        let t = elapsed.as_millis() as u64;
        let intro = total(&self.intro);
        if t < intro {
            return None;
        }
        let end = if self.looped.is_empty() {
            t
        } else {
            let pass = total(&self.looped).max(1);
            intro + (t - intro) / pass * pass
        };
        (end > 0).then(|| Duration::from_millis(end))
    }

    /// Same row and frames, leaving the outro aside.
    pub fn same_sequence(&self, other: &Recipe) -> bool {
        self.row == other.row
            && self.intro == other.intro
            && self.looped == other.looped
            && self.hold == other.hold
    }

    fn without_outro(mut self) -> Recipe {
        self.outro.clear();
        self
    }

    /// The `i`-th frame of a speed-driven cycle (wraps around).
    pub fn cycle(&self, i: usize) -> usize {
        let frames = if self.looped.is_empty() {
            &self.intro
        } else {
            &self.looped
        };
        frames.get(i % frames.len().max(1)).map_or(0, |f| f.0)
    }
}

/// Settings of the gaze (following the mouse with the look poses).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Gaze {
    /// Time per 22.5° turning step.
    pub step_ms: u64,
    /// `(row, col)` shown when the pointer is on or near the pet.
    pub deadzone: (usize, usize),
}

impl Default for Gaze {
    fn default() -> Self {
        Gaze {
            step_ms: 50,
            deadzone: (row::IDLE, 0),
        }
    }
}

/// Guide timing: `n` frames of `each` ms, the last one `last` ms.
fn guide(n: usize, each: u64, last: u64) -> Vec<Frame> {
    (0..n)
        .map(|c| (c, if c + 1 == n { last } else { each }))
        .collect()
}

/// Built-in default for `action`. `has_look`: the pet has the v2 look poses,
/// so it sleeps on its waiting row (drawn as falling asleep in v2 Otto,
/// Gesia and Vera); v1 pets sleep on part of the failed row.
pub fn default_recipe(action: Action, has_look: bool) -> Recipe {
    let speed = |r| Recipe::new(r, &[], &(0..8).map(|c| (c, 0)).collect::<Vec<_>>());
    match action {
        Action::Rest => Recipe::new(row::IDLE, &[], &[(0, 1000)]),
        Action::Blink => Recipe::new(
            row::IDLE,
            &[(0, 280), (1, 110), (2, 110), (3, 140), (4, 140), (5, 320)],
            &[],
        ),
        Action::Wave => {
            let once = guide(4, 140, 280);
            Recipe::new(row::WAVING, &[once.clone(), once].concat(), &[])
        }
        Action::Wake => Recipe::new(row::JUMPING, &guide(5, 140, 280), &[]),
        Action::FallAsleep if has_look => {
            Recipe::new(row::WAITING, &[(0, 500), (1, 500), (2, 500)], &[])
        }
        Action::FallAsleep => Recipe::new(
            row::FAILED,
            &[(0, 260), (1, 260), (2, 300), (3, 360), (4, 500)],
            &[],
        ),
        Action::Sleep if has_look => {
            Recipe::new(row::WAITING, &[], &[(3, 1200), (4, 1200), (5, 1600)])
        }
        Action::Sleep => Recipe::new(row::FAILED, &[], &[(4, 1200), (5, 1200)]),
        Action::Stir if has_look => Recipe::new(row::WAITING, &[(2, 250), (1, 250), (0, 250)], &[]),
        Action::Stir => Recipe::new(
            row::FAILED,
            &[(4, 500), (3, 360), (2, 300), (1, 260), (0, 260)],
            &[],
        ),
        Action::DragRight => speed(row::RUNNING_RIGHT),
        Action::DragLeft => speed(row::RUNNING_LEFT),
        Action::WalkRight => Recipe::new(row::RUNNING_RIGHT, &[], &guide(8, 120, 220)),
        Action::WalkLeft => Recipe::new(row::RUNNING_LEFT, &[], &guide(8, 120, 220)),
        Action::ChatTyping => Recipe {
            // Taking notes on the tablet (cols 0-2, ping-pong), then the
            // "done" frames once when the user stops typing.
            outro: vec![(3, 150), (4, 150), (5, 280)],
            ..Recipe::new(row::REVIEW, &[], &[(0, 150), (1, 150), (2, 150), (1, 150)])
        },
        // Paused while writing: the writing loop goes on. `Recipes::resolve`
        // follows the pet's own `chat_typing` the same way.
        Action::ChatAttentive => default_recipe(Action::ChatTyping, has_look).without_outro(),
        Action::ChatRunning => Recipe::new(row::RUNNING, &[], &guide(6, 120, 220)),
        Action::ChatFailed => Recipe::new(row::FAILED, &guide(8, 140, 240), &[]),
    }
}

/// An action that an interaction plugin brings, with its default recipe. An
/// `animations.json` can change it by its name, like the others.
#[derive(Debug, Clone, PartialEq)]
pub struct PluginAction {
    pub name: String,
    pub recipe: Recipe,
    /// Frames advance with the speed, not time: the loop is a list of columns.
    pub follows_speed: bool,
    /// Frames that the sheet does not have are skipped in the default recipe.
    pub skip_missing: bool,
}

impl PluginAction {
    /// Reads an entry of `actions` in a `plugin.json`: a recipe for any sheet.
    pub fn parse(name: &str, v: &Value) -> Option<PluginAction> {
        let mut v = v.clone();
        let skip_missing = match v.as_object_mut()?.remove("skip_missing") {
            None => false,
            Some(skip) => skip.as_bool()?,
        };
        let bare = |l: &Vec<Value>| !l.is_empty() && l.iter().all(Value::is_number);
        let follows_speed = v.get("loop").and_then(Value::as_array).is_some_and(bare);
        Some(PluginAction {
            name: name.to_string(),
            recipe: parse_recipe(follows_speed, false, &v, &[8; MAX_ROW as usize + 1]).ok()?,
            follows_speed,
            skip_missing,
        })
    }
}

static PLUGIN_ACTIONS: RwLock<Vec<PluginAction>> = RwLock::new(Vec::new());

/// The actions of the plugins in use. Tests have those of the bundled ones.
pub fn plugin_actions() -> Vec<PluginAction> {
    #[cfg(test)]
    return tests::bundled_actions();
    #[cfg(not(test))]
    PLUGIN_ACTIONS.read().unwrap().clone()
}

/// Changes them, for the recipes resolved from now on. Returns whether they
/// are different.
pub fn set_plugin_actions(actions: Vec<PluginAction>) -> bool {
    let mut now = PLUGIN_ACTIONS.write().unwrap();
    let changed = *now != actions;
    *now = actions;
    changed
}

/// The recipes a pet plays, after layering its files over the defaults.
#[derive(Debug, Clone, PartialEq)]
pub struct Recipes {
    by_action: Vec<Recipe>,
    /// The actions of the interactions, with their names.
    plugins: Vec<(PluginAction, Recipe)>,
    pub gaze: Gaze,
    /// The settings that the files say for this pet alone.
    pub settings: OwnSettings,
    /// Problems found in the pet's recipe files, for Options.
    pub warnings: Vec<Problem>,
}

impl Recipes {
    pub fn defaults(has_look: bool) -> Recipes {
        Recipes {
            by_action: Action::ALL
                .iter()
                .map(|a| default_recipe(*a, has_look))
                .collect(),
            plugins: plugin_actions()
                .iter()
                .map(|a| (a.clone(), a.recipe.clone()))
                .collect(),
            gaze: Gaze::default(),
            settings: OwnSettings::default(),
            warnings: Vec::new(),
        }
    }

    pub fn get(&self, action: Action) -> &Recipe {
        &self.by_action[action.index()]
    }

    /// The recipe of an action by its name, and whether it follows the speed.
    pub fn named(&self, name: &str) -> Option<(&Recipe, bool)> {
        if let Some(a) = Action::from_name(name) {
            return Some((self.get(a), a.speed_driven()));
        }
        let found = self.plugins.iter().find(|(a, _)| a.name == name);
        found.map(|(a, recipe)| (recipe, a.follows_speed))
    }

    /// The actions of the interactions and what this pet plays in them.
    pub fn of_plugins(&self) -> impl Iterator<Item = (&PluginAction, &Recipe)> {
        self.plugins.iter().map(|(a, r)| (a, r))
    }

    pub(crate) fn set(&mut self, action: Action, recipe: Recipe) {
        self.by_action[action.index()] = recipe;
    }
}

/// Name of the optional recipe file, in the pet folder and in the pet's user
/// data folder.
pub const FILE: &str = "animations.json";

/// One recipe file to layer.
#[derive(Debug, Clone)]
pub struct Source {
    pub file: Which,
    /// `Ok(None)` is a missing file (skipped silently); `Err` an unreadable one.
    pub text: Result<Option<String>, String>,
    /// For a file that started as a copy of the original: that original. What
    /// is still equal to it was not edited, so it does not override anything.
    pub base: Option<String>,
}

/// `actions` or `settings` of a recipe file, empty if it has none.
fn part_of(text: Option<&str>, name: &str) -> serde_json::Map<String, Value> {
    let root = text.and_then(|t| serde_json::from_str(t).ok());
    let part = match root {
        Some(Value::Object(mut root)) => root.remove(name),
        _ => None,
    };
    match part {
        Some(Value::Object(part)) => part,
        _ => Default::default(),
    }
}

const ROW_NAMES: [(&str, usize); 9] = [
    ("idle", row::IDLE),
    ("running-right", row::RUNNING_RIGHT),
    ("running-left", row::RUNNING_LEFT),
    ("waving", row::WAVING),
    ("jumping", row::JUMPING),
    ("failed", row::FAILED),
    ("waiting", row::WAITING),
    ("running", row::RUNNING),
    ("review", row::REVIEW),
];
const MAX_ROW: u64 = 10;
pub const MS_RANGE: std::ops::RangeInclusive<u64> = 16..=60_000;
pub const STEP_RANGE: std::ops::RangeInclusive<u64> = 16..=1000;

/// The codex-pet name of a row, or its number.
pub fn row_name(r: usize) -> String {
    ROW_NAMES
        .iter()
        .find(|(_, n)| *n == r)
        .map_or_else(|| r.to_string(), |(name, _)| name.to_string())
}

/// A row given as a number or a codex-pet state name, drawn in the sheet.
/// `counts[r]` is the number of drawn cells of row `r`.
fn parse_row(v: &Value, counts: &[usize]) -> Result<usize, Why> {
    let r = match v {
        Value::Number(n) => match n.as_u64() {
            Some(r) if r <= MAX_ROW => r as usize,
            _ => {
                return Err(Why::RowNumber {
                    row: n.to_string(),
                    max: MAX_ROW,
                });
            }
        },
        Value::String(name) => ROW_NAMES
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, r)| *r)
            .ok_or_else(|| Why::RowName(name.clone()))?,
        _ => return Err(Why::RowType),
    };
    if counts.get(r).copied().unwrap_or(0) == 0 {
        return Err(Why::RowEmpty(row_name(r)));
    }
    Ok(r)
}

fn parse_col(v: &Value, r: usize, counts: &[usize]) -> Result<usize, Why> {
    let n = counts[r];
    match v.as_u64() {
        Some(c) if (c as usize) < n => Ok(c as usize),
        Some(c) => Err(Why::Column {
            column: c,
            row: row_name(r),
            n,
        }),
        None => Err(Why::ColumnType),
    }
}

/// A list of `[col, ms]` frames (bare columns allowed when `speed`).
fn parse_frames(
    field: &'static str,
    v: &Value,
    r: usize,
    counts: &[usize],
    speed: bool,
) -> Result<Vec<Frame>, Why> {
    let list = v.as_array().ok_or(Why::List(field))?;
    let mut out = Vec::with_capacity(list.len());
    for f in list {
        match f {
            Value::Number(_) if speed => out.push((parse_col(f, r, counts)?, 0)),
            Value::Array(pair) if pair.len() == 2 => {
                let col = parse_col(&pair[0], r, counts)?;
                let ms = pair[1].as_u64().ok_or(Why::MsType(field))?;
                if !speed && !MS_RANGE.contains(&ms) {
                    return Err(Why::Ms { field, ms });
                }
                out.push((col, if speed { 0 } else { ms }));
            }
            _ if speed => return Err(Why::SpeedFrame(field)),
            _ => return Err(Why::Frame(field)),
        }
    }
    Ok(out)
}

/// `speed`: the action follows the speed. `has_end`: it can be asked to end.
fn parse_recipe(speed: bool, has_end: bool, v: &Value, counts: &[usize]) -> Result<Recipe, Why> {
    let obj = v.as_object().ok_or(Why::NotAnObject)?;
    let allowed: &[&str] = if speed {
        &["row", "loop"]
    } else if has_end {
        &["row", "intro", "frames", "loop", "outro", "hold"]
    } else {
        &["row", "intro", "frames", "loop", "hold"]
    };
    if let Some(k) = obj.keys().find(|k| !allowed.contains(&k.as_str())) {
        return Err(Why::Field(k.clone()));
    }
    let r = parse_row(obj.get("row").ok_or(Why::RowMissing)?, counts)?;
    let frames = |field: &'static str| -> Result<Vec<Frame>, Why> {
        obj.get(field)
            .map_or(Ok(Vec::new()), |v| parse_frames(field, v, r, counts, speed))
    };
    if obj.contains_key("intro") && obj.contains_key("frames") {
        return Err(Why::IntroAndFrames);
    }
    let intro = if obj.contains_key("frames") {
        frames("frames")?
    } else {
        frames("intro")?
    };
    let looped = frames("loop")?;
    let outro = frames("outro")?;
    let hold = match obj.get("hold") {
        None => false,
        Some(Value::Bool(b)) => *b,
        Some(_) => return Err(Why::Hold),
    };
    if speed && looped.is_empty() || intro.is_empty() && looped.is_empty() {
        return Err(Why::NoFrames);
    }
    Ok(Recipe {
        row: r,
        intro,
        looped,
        outro,
        hold,
    })
}

fn parse_gaze(v: &Value, counts: &[usize]) -> Result<Gaze, Why> {
    let obj = v.as_object().ok_or(Why::NotAnObject)?;
    if let Some(k) = obj
        .keys()
        .find(|k| !["step_ms", "deadzone"].contains(&k.as_str()))
    {
        return Err(Why::Field(k.clone()));
    }
    let mut g = Gaze::default();
    if let Some(v) = obj.get("step_ms") {
        match v.as_u64() {
            Some(ms) if STEP_RANGE.contains(&ms) => g.step_ms = ms,
            _ => return Err(Why::Step),
        }
    }
    if let Some(v) = obj.get("deadzone") {
        let pair = v.as_array().filter(|p| p.len() == 2).ok_or(Why::Deadzone)?;
        let r = parse_row(&pair[0], counts)?;
        g.deadzone = (r, parse_col(&pair[1], r, counts)?);
    }
    Ok(g)
}

impl Recipes {
    /// Layers `sources` (lowest priority first) over the defaults. For each
    /// action the last source with a valid recipe wins; anything wrong is
    /// skipped with a warning, never an error.
    pub fn resolve(has_look: bool, counts: &[usize], sources: &[Source]) -> Recipes {
        let mut out = Recipes::defaults(has_look);
        // Some actions cycle only through the drawn cells, instead of showing
        // the last one again (as dragging does).
        for (a, r) in &mut out.plugins {
            let n = counts.get(r.row).copied().unwrap_or(0);
            if n > 0 && (a.follows_speed || a.skip_missing) {
                r.looped.retain(|f| f.0 < n);
            }
        }
        let mut own_attentive = false;
        for src in sources {
            let mut warn = |what: What| {
                out.warnings.push(Problem {
                    file: src.file,
                    what,
                })
            };
            let text = match &src.text {
                Ok(None) => continue,
                Ok(Some(t)) => t.trim_start_matches('\u{feff}'),
                Err(e) => {
                    warn(What::Unreadable(e.clone()));
                    continue;
                }
            };
            let doc: Value = match serde_json::from_str(text) {
                Ok(v) => v,
                Err(e) => {
                    warn(What::NotJson {
                        line: e.line(),
                        column: e.column(),
                    });
                    continue;
                }
            };
            let Some(root) = doc.as_object() else {
                warn(What::NotAnObject);
                continue;
            };
            if root.get("version").and_then(|v| v.as_u64()) != Some(1) {
                warn(What::Version);
                continue;
            }
            for k in root
                .keys()
                .filter(|k| !["version", "actions", "settings"].contains(&k.as_str()))
            {
                warn(What::UnknownField(k.clone()));
            }
            let none = serde_json::Map::new();
            let settings = match root.get("settings") {
                None => &none,
                Some(Value::Object(settings)) => settings,
                Some(_) => {
                    warn(What::Settings);
                    &none
                }
            };
            let base = part_of(src.base.as_deref(), "settings");
            for (name, v) in settings {
                // Notes, what the next source decides, and what was not edited.
                if name.starts_with('_') || v.is_null() || base.get(name) == Some(v) {
                    continue;
                }
                match Setting::from_name(name) {
                    None => warn(What::UnknownSetting(name.clone())),
                    Some(setting) => {
                        if !out.settings.set(setting, src.file, v) {
                            warn(What::Setting(setting));
                        }
                    }
                }
            }
            let actions = match root.get("actions") {
                None => &none,
                Some(Value::Object(actions)) => actions,
                Some(_) => {
                    warn(What::Actions);
                    continue;
                }
            };
            let base = part_of(src.base.as_deref(), "actions");
            for (name, v) in actions.iter().filter(|(k, v)| base.get(*k) != Some(v)) {
                let why = if name == "gaze" {
                    parse_gaze(v, counts).map(|g| out.gaze = g)
                } else if let Some((a, own)) = out.plugins.iter_mut().find(|p| p.0.name == *name) {
                    parse_recipe(a.follows_speed, false, v, counts).map(|r| *own = r)
                } else if let Some(action) = Action::from_name(name) {
                    parse_recipe(action.speed_driven(), action.has_end(), v, counts).map(|r| {
                        own_attentive |= action == Action::ChatAttentive;
                        out.by_action[action.index()] = r;
                    })
                } else {
                    warn(What::UnknownAction(name.clone()));
                    continue;
                };
                if let Err(why) = why {
                    warn(What::Action {
                        name: name.clone(),
                        why,
                    });
                }
            }
        }
        if !own_attentive {
            // Attentive not defined by the pet: same as its writing action,
            // whichever file that came from.
            let typing = out.get(Action::ChatTyping).clone().without_outro();
            out.set(Action::ChatAttentive, typing);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub fn bundled_actions() -> Vec<PluginAction> {
        static ACTIONS: std::sync::OnceLock<Vec<PluginAction>> = std::sync::OnceLock::new();
        let read = || {
            let all = crate::interactions::manifest::tests::bundled();
            all.into_iter().flat_map(|m| m.actions).collect()
        };
        ACTIONS.get_or_init(read).clone()
    }

    fn named<'a>(rs: &'a Recipes, name: &str) -> &'a Recipe {
        rs.named(name).unwrap().0
    }

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    fn r(intro: &[Frame], looped: &[Frame], outro: &[Frame], hold: bool) -> Recipe {
        Recipe {
            row: 0,
            intro: intro.to_vec(),
            looped: looped.to_vec(),
            outro: outro.to_vec(),
            hold,
        }
    }

    /// Drawn cells per row of the bundled v2 sheets.
    const COUNTS: [usize; 11] = [7, 8, 8, 4, 5, 8, 6, 6, 6, 8, 8];

    fn src(file: Which, text: &str) -> Source {
        Source {
            file,
            text: Ok(Some(text.into())),
            base: None,
        }
    }

    fn one(text: &str) -> Recipes {
        Recipes::resolve(true, &COUNTS, &[src(Which::Assistant, text)])
    }

    #[test]
    fn a_valid_recipe_overrides_only_its_action() {
        let rs = one(
            r#"{"version":1,"actions":{"blink":{"row":"idle","intro":[[0,400],[2,200],[0,400]]}}}"#,
        );
        assert!(rs.warnings.is_empty(), "{:?}", rs.warnings);
        assert_eq!(
            rs.get(Action::Blink).intro,
            vec![(0, 400), (2, 200), (0, 400)]
        );
        assert_eq!(rs.get(Action::Sleep), &default_recipe(Action::Sleep, true));
    }

    #[test]
    fn rejections_fall_back_and_warn_without_hiding_others() {
        let bad = [
            (r#""dance":{"row":0,"loop":[[0,100]]}"#, "unknown action"),
            (
                r#""blink":{"row":0,"intro":[[0,100]],"speed":1}"#,
                "not supported",
            ),
            (
                r#""blink":{"row":"sideways","intro":[[0,100]]}"#,
                "unknown row",
            ),
            (r#""blink":{"row":11,"intro":[[0,100]]}"#, "not 0-10"),
            (r#""blink":{"row":"idle","intro":[[9,100]]}"#, "not drawn"),
            (r#""blink":{"row":"idle","intro":[[0,5]]}"#, "outside"),
            (r#""blink":{"row":"idle","intro":[]}"#, "no frames"),
            (
                r#""blink":{"row":"idle","intro":[[0,100]],"outro":[[1,100]]}"#,
                "not supported",
            ),
            (
                r#""drag_right":{"row":1,"intro":[[0,100]]}"#,
                "not supported",
            ),
            (r#""blink":{"row":"idle","intro":[0]}"#, "[column, ms]"),
            (
                r#""blink":{"row":"idle","intro":[[0,100]],"hold":"yes"}"#,
                "true or false",
            ),
            (r#""gaze":{"step_ms":5}"#, "step_ms"),
        ];
        for (action, reason) in bad {
            let rs = one(&format!(
                r#"{{"version":1,"actions":{{{action},"wake":{{"row":"jumping","intro":[[1,100]]}}}}}}"#
            ));
            assert_eq!(rs.warnings.len(), 1, "{action}: {:?}", rs.warnings);
            assert!(
                rs.warnings[0].text().contains(reason),
                "{action}: {}",
                rs.warnings[0].text()
            );
            assert_eq!(rs.warnings[0].file, Which::Assistant);
            assert_eq!(rs.get(Action::Blink), &default_recipe(Action::Blink, true));
            assert_eq!(rs.gaze, Gaze::default());
            // The good recipe next to the bad one still applies.
            assert_eq!(rs.get(Action::Wake).intro, vec![(1, 100)]);
        }
    }

    #[test]
    fn speed_driven_takes_bare_columns_and_gaze_its_settings() {
        let rs = one(r#"{"version":1,"actions":{
                "drag_left":{"row":"running-left","loop":[0,2,4,6]},
                "gaze":{"step_ms":80,"deadzone":["review",0]}}}"#);
        assert!(rs.warnings.is_empty(), "{:?}", rs.warnings);
        assert_eq!(rs.get(Action::DragLeft).cycle(1), 2);
        assert_eq!(
            rs.gaze,
            Gaze {
                step_ms: 80,
                deadzone: (row::REVIEW, 0)
            }
        );
    }

    #[test]
    fn broken_files_are_skipped_whole() {
        for (text, reason) in [
            ("{not json", "not valid JSON"),
            ("[1]", "JSON object"),
            (r#"{"version":2,"actions":{}}"#, "\"version\" must be 1"),
            (
                r#"{"version":1,"actions":[]}"#,
                "\"actions\" must be an object",
            ),
        ] {
            let rs = one(text);
            assert_eq!(rs.warnings.len(), 1, "{text}");
            let text = rs.warnings[0].text();
            assert!(text.contains(reason), "{text}");
            assert_eq!(rs.get(Action::Blink), &default_recipe(Action::Blink, true));
        }
        let unreadable = Recipes::resolve(
            true,
            &COUNTS,
            &[Source {
                file: Which::User,
                text: Err("denied".into()),
                base: None,
            }],
        );
        assert!(unreadable.warnings[0].text().contains("can't be read"));
        let missing = Recipes::resolve(
            true,
            &COUNTS,
            &[Source {
                file: Which::User,
                text: Ok(None),
                base: None,
            }],
        );
        assert!(missing.warnings.is_empty());
    }

    #[test]
    fn user_file_wins_over_package_and_bad_user_recipes_fall_through() {
        let pkg = src(
            Which::Assistant,
            r#"{"version":1,"actions":{"sleep":{"row":"waiting","loop":[[3,900]]},"wake":{"row":"jumping","intro":[[2,100]]}}}"#,
        );
        let user = src(
            Which::User,
            r#"{"version":1,"actions":{"sleep":{"row":"waiting","loop":[[4,2000]]},"wake":{"row":"jumping","intro":[[9,100]]}}}"#,
        );
        let rs = Recipes::resolve(true, &COUNTS, &[pkg, user]);
        assert_eq!(rs.get(Action::Sleep).looped, vec![(4, 2000)]);
        // The user's bad "wake" is rejected: the package's applies.
        assert_eq!(rs.get(Action::Wake).intro, vec![(2, 100)]);
        assert_eq!(rs.warnings.len(), 1);
        assert_eq!(rs.warnings[0].file, Which::User);
        assert!(rs.warnings[0].text().contains("\"wake\""));
    }

    #[test]
    fn broken_json_says_the_line_and_the_column() {
        let text = "{\n  \"version\": 1,\n  \"actions\": {\n    \"rest\": { \"row\": 0, \"loop\": [[0, 1000]] }\n    \"wave\": {}\n  }\n}";
        let rs = one(text);
        // The comma is missing at the end of line 4; it is noticed on line 5.
        assert_eq!(
            rs.warnings[0].what,
            What::NotJson { line: 5, column: 5 },
            "{}",
            rs.warnings[0].text()
        );
        assert!(rs.warnings[0].text().contains("line 5, column 5"));
    }

    fn edited(base: Option<&str>, text: &str) -> Source {
        Source {
            base: base.map(str::to_string),
            ..src(Which::User, text)
        }
    }

    #[test]
    fn only_what_differs_from_the_copy_overrides() {
        let file = |sleep: u64, blink: u64, step: u64| {
            format!(
                r#"{{"version":1,"actions":{{
                    "sleep":{{"row":"waiting","loop":[[3,{sleep}]]}},
                    "blink":{{"row":"idle","intro":[[1,{blink}]]}},
                    "gaze":{{"step_ms":{step}}}}}}}"#
            )
        };
        let was = file(900, 100, 50);
        let play = |own: &str, user: Source| {
            let rs = Recipes::resolve(true, &COUNTS, &[src(Which::Assistant, own), user]);
            assert!(rs.warnings.is_empty(), "{:?}", rs.warnings);
            (
                rs.get(Action::Sleep).looped[0].1,
                rs.get(Action::Blink).intro[0].1,
                rs.gaze.step_ms,
            )
        };
        // The user edited only `sleep`; a later version changed everything.
        let now = file(800, 200, 60);
        let mine = file(700, 100, 50);
        assert_eq!(play(&now, edited(Some(&was), &mine)), (700, 200, 60));
        // Only spaces changed: nothing is the user's.
        let spaced = was.replace([' ', '\n'], "").replace(':', " : ");
        assert_eq!(play(&now, edited(Some(&was), &spaced)), (800, 200, 60));
        // Only the gaze.
        let gaze = file(900, 100, 70);
        assert_eq!(play(&now, edited(Some(&was), &gaze)), (800, 200, 70));
        // Made by hand, with nothing to compare with: all of it counts.
        assert_eq!(play(&now, edited(None, &was)), (900, 100, 50));
        // An action the original no longer defines goes back to the default.
        let none = r#"{"version":1,"actions":{}}"#;
        let default = default_recipe(Action::Sleep, true).looped[0].1;
        assert_eq!(play(none, edited(Some(&was), &was)).0, default);
    }

    #[test]
    fn settings_come_from_the_user_then_the_assistant() {
        let file = |settings: &str| format!(r#"{{"version":1,"settings":{{{settings}}}}}"#);
        let resolve = |own: &str, user: Source| {
            Recipes::resolve(true, &COUNTS, &[src(Which::Assistant, &file(own)), user])
        };
        let own = r#""size":90,"shadow":false,"idle_mode":"floating""#;
        let user = file(
            r#""_help":["x"],"size":120,"shadow":null,"idle_mode":"up","speed":1,
               "blink_every_seconds":0,"drag_max_fps":8"#,
        );
        let rs = resolve(own, edited(None, &user));
        let says = |s| (rs.settings.value(s).cloned(), rs.settings.source(s));
        let (mine, its) = (Some(Which::User), Some(Which::Assistant));
        assert_eq!(says(Setting::Size), (Some(120.into()), mine));
        // Missing, null or wrong: the next source.
        assert_eq!(says(Setting::Shadow), (Some(false.into()), its));
        assert_eq!(says(Setting::IdleMode), (Some("floating".into()), its));
        assert_eq!(says(Setting::BlinkEvery), (None, None));
        assert_eq!(says(Setting::DragMaxFps), (Some(8.into()), mine));
        assert_eq!(says(Setting::FollowMouse), (None, None));
        // Each wrong one is listed, and only those.
        let mut wrong: Vec<What> = rs.warnings.iter().map(|w| w.what.clone()).collect();
        wrong.sort_by_key(|w| format!("{w:?}"));
        assert_eq!(
            wrong,
            [
                What::Setting(Setting::BlinkEvery),
                What::Setting(Setting::IdleMode),
                What::UnknownSetting("speed".into()),
            ]
        );
        assert_eq!(rs.get(Action::Rest), &default_recipe(Action::Rest, true));

        // Not edited: it follows the assistant, also when it has none any more.
        let base = file(r#""size":90,"shadow":null"#);
        for (own, size) in [(r#""size":100"#, Some(100.into())), ("", None)] {
            let rs = resolve(own, edited(Some(&base), &base));
            assert!(rs.warnings.is_empty());
            assert_eq!(rs.settings.value(Setting::Size), size.as_ref());
        }
        // Not even an object: the actions still apply.
        let rs = one(
            r#"{"version":1,"settings":[],"actions":{"blink":{"row":"idle","intro":[[0,400]]}}}"#,
        );
        assert_eq!(rs.warnings[0].what, What::Settings);
        assert_eq!(rs.get(Action::Blink).intro, [(0, 400)]);
    }

    #[test]
    fn the_examples_of_the_document_load_without_problems() {
        let doc = include_str!("../docs/pet-recipes.md").replace("\r\n", "\n");
        let blocks = doc.split("```json\n").skip(1);
        let files: Vec<&str> = blocks
            .map(|b| b.split("```").next().unwrap())
            .filter(|b| b.starts_with('{'))
            .collect();
        assert!(files.len() >= 4);
        let mut sizes = Vec::new();
        for text in files {
            let rs = one(text);
            assert!(rs.warnings.is_empty(), "{:?}\n{text}", rs.warnings);
            sizes.extend(rs.settings.value(Setting::Size).cloned());
        }
        assert_eq!(sizes, [Value::from(120)]);
        for s in Setting::ALL {
            assert!(doc.contains(&format!("| `{}` |", s.name())));
        }
    }

    #[test]
    fn an_unedited_attentive_still_follows_the_writing_action() {
        let file = |typing: usize| {
            format!(
                r#"{{"version":1,"actions":{{
                    "chat_typing":{{"row":"review","loop":[[{typing},200]]}},
                    "chat_attentive":{{"row":"review","loop":[[0,150]]}}}}}}"#
            )
        };
        // The copy spells out both, though the assistant defined neither.
        let user = edited(Some(&file(0)), &file(2));
        let rs = Recipes::resolve(true, &COUNTS, &[user]);
        assert_eq!(rs.get(Action::ChatAttentive).looped, [(2, 200)]);
    }

    #[test]
    fn flight_and_escape_cycle_through_drawn_cells_and_drag_keeps_eight() {
        // A sheet whose running rows have only 6 drawn frames.
        let counts = [6, 6, 6, 4, 5, 8, 6, 6, 6];
        let rs = Recipes::resolve(false, &counts, &[]);
        for a in ["slingshot_flight_right", "stalked_escape_left"] {
            assert_eq!(named(&rs, a).cycle(6), 0, "{a}");
            assert_eq!(named(&rs, a).cycle(7), 1, "{a}");
        }
        // Dragging keeps the 8-frame order (the renderer clamps), as before.
        assert_eq!(rs.get(Action::DragRight).cycle(7), 7);
    }

    #[test]
    fn attentive_falls_back_to_the_effective_writing_action() {
        let file = |file: Which, actions: &str| {
            src(file, &format!(r#"{{"version":1,"actions":{{{actions}}}}}"#))
        };
        let typing = |col: usize| {
            format!(r#""chat_typing":{{"row":"review","loop":[[{col},200]],"outro":[[5,100]]}}"#)
        };
        let attentive =
            |col: usize| format!(r#""chat_attentive":{{"row":"review","loop":[[{col},200]]}}"#);
        let looped = |sources: &[Source]| {
            let rs = Recipes::resolve(true, &COUNTS, sources);
            let a = rs.get(Action::ChatAttentive);
            assert!(a.outro.is_empty());
            (a.looped.clone(), rs.warnings.len())
        };
        // No files: the built-in writing loop.
        assert_eq!(
            looped(&[]),
            (default_recipe(Action::ChatTyping, true).looped, 0)
        );
        // Only writing defined: the user's one, the effective one, is used.
        let files = [
            file(Which::Assistant, &typing(1)),
            file(Which::User, &typing(2)),
        ];
        assert_eq!(looped(&files), (vec![(2, 200)], 0));
        // Defined in either file: its own recipe, whatever writing does.
        let pkg = format!("{},{}", typing(1), attentive(0));
        let files = [file(Which::Assistant, &pkg), file(Which::User, &typing(2))];
        assert_eq!(looped(&files), (vec![(0, 200)], 0));
        // A rejected one (not drawn, or with an outro) counts as missing.
        let bad = r#""chat_attentive":{"row":"review","loop":[[0,200]],"outro":[[5,100]]}"#;
        for bad in [attentive(6).as_str(), bad] {
            let pkg = format!("{},{bad}", typing(1));
            assert_eq!(looped(&[file(Which::Assistant, &pkg)]), (vec![(1, 200)], 1));
        }
    }

    #[test]
    fn pass_ends_are_the_intro_and_each_turn_of_the_loop() {
        let ends = |rc: &Recipe, times: &[u64]| -> Vec<Option<u64>> {
            times
                .iter()
                .map(|t| rc.last_pass_end(ms(*t)).map(|d| d.as_millis() as u64))
                .collect()
        };
        let rc = r(&[(0, 100)], &[(1, 50), (2, 50)], &[], false);
        assert_eq!(
            ends(&rc, &[0, 99, 100, 199, 200, 350]),
            [None, None, Some(100), Some(100), Some(200), Some(300)]
        );
        let no_intro = r(&[], &[(1, 50)], &[], false);
        assert_eq!(ends(&no_intro, &[0, 49, 50]), [None, None, Some(50)]);
        let no_loop = r(&[(0, 100)], &[], &[], true);
        assert_eq!(
            ends(&no_loop, &[99, 100, 170]),
            [None, Some(100), Some(170)]
        );
    }

    #[test]
    fn rows_without_frames_are_rejected() {
        // A v1 sheet: no look rows.
        let counts = [6, 8, 8, 4, 5, 8, 6, 6, 6];
        let rs = Recipes::resolve(
            false,
            &counts,
            &[src(
                Which::Assistant,
                r#"{"version":1,"actions":{"rest":{"row":9,"loop":[[0,100]]}}}"#,
            )],
        );
        assert!(
            rs.warnings[0].text().contains("no frames"),
            "{:?}",
            rs.warnings
        );
        assert_eq!(rs.get(Action::Rest), &default_recipe(Action::Rest, false));
    }

    #[test]
    fn intro_then_loop() {
        let rc = r(&[(0, 100)], &[(3, 50), (4, 50)], &[], false);
        assert_eq!(rc.frame(ms(0), None), (0, false));
        assert_eq!(rc.frame(ms(99), None), (0, false));
        assert_eq!(rc.frame(ms(100), None), (3, false));
        assert_eq!(rc.frame(ms(150), None), (4, false));
        assert_eq!(rc.frame(ms(200), None), (3, false));
        assert!(!rc.frame(ms(10_000), None).1);
    }

    #[test]
    fn one_shot_ends_and_hold_keeps_the_last_frame() {
        let once = r(&[(1, 100), (2, 100)], &[], &[], false);
        assert_eq!(once.frame(ms(150), None), (2, false));
        assert_eq!(once.frame(ms(200), None), (2, true));
        let held = r(&[(5, 700)], &[], &[], true);
        assert_eq!(held.frame(ms(5000), None), (5, false));
    }

    #[test]
    fn outro_plays_after_the_end_request_then_finishes() {
        let rc = r(&[], &[(0, 150), (1, 150)], &[(3, 100), (4, 100)], false);
        // End requested 1 s in: the outro starts there.
        assert_eq!(rc.frame(ms(999), Some(ms(1000))), (0, false));
        assert_eq!(rc.frame(ms(1000), Some(ms(1000))), (3, false));
        assert_eq!(rc.frame(ms(1150), Some(ms(1000))), (4, false));
        assert_eq!(rc.frame(ms(1200), Some(ms(1000))), (4, true));
        // Without an outro, the end request finishes at once.
        let plain = r(&[], &[(0, 150)], &[], false);
        assert!(plain.frame(ms(500), Some(ms(400))).1);
    }

    #[test]
    fn cycle_wraps() {
        let rc = default_recipe(Action::DragRight, true);
        assert_eq!(rc.cycle(0), 0);
        assert_eq!(rc.cycle(7), 7);
        assert_eq!(rc.cycle(9), 1);
    }

    #[test]
    fn floating_uses_the_airborne_frames_and_can_be_overridden() {
        let cols = |rs: &Recipes| {
            let rc = named(rs, "stalked_thrusters");
            let at = [0, 180, 440, 620, 880].map(|t| rc.frame(ms(t), None).0);
            (rc.row, at)
        };
        let plain = Recipes::resolve(false, &COUNTS[..9], &[]);
        assert!(plain.warnings.is_empty());
        assert_eq!(cols(&plain), (row::JUMPING, [1, 2, 3, 2, 1]));
        // A jumping row with only three frames drawn.
        let mut short = COUNTS;
        short[row::JUMPING] = 3;
        assert_eq!(
            named(&Recipes::resolve(true, &short, &[]), "stalked_thrusters").looped,
            [(1, 180), (2, 260), (2, 260)]
        );
        let own =
            one(r#"{"version":1,"actions":{"stalked_thrusters":{"row":"idle","loop":[[0,300]]}}}"#);
        assert!(own.warnings.is_empty(), "{:?}", own.warnings);
        assert_eq!(cols(&own), (row::IDLE, [0; 5]));
    }

    #[test]
    fn the_first_mode_shows_the_last_cell_when_one_is_missing() {
        // Waving with three frames drawn: the fourth one shows the third.
        let mut short = COUNTS;
        short[row::WAVING] = 3;
        let rs = Recipes::resolve(true, &short, &[]);
        assert_eq!(named(&rs, "slingshot_aim").looped.len(), 4);
    }

    #[test]
    fn names_round_trip() {
        for a in Action::ALL {
            assert_eq!(Action::from_name(a.name()), Some(a));
        }
        assert_eq!(Action::from_name("dance"), None);
    }

    /// Defaults equal the tables Botcito used before recipes.
    #[test]
    fn defaults_match_the_previous_tables() {
        // Speed-driven actions: the running rows' 8 frames in order.
        let all = Recipes::defaults(true);
        for a in [
            "drag_right",
            "slingshot_flight_right",
            "stalked_escape_right",
        ] {
            let (d, follows_speed) = all.named(a).unwrap();
            assert!(follows_speed);
            assert_eq!(d.row, row::RUNNING_RIGHT);
            assert_eq!(
                (0..8).map(|i| d.cycle(i)).collect::<Vec<_>>(),
                (0..8).collect::<Vec<_>>()
            );
        }
        // Slingshot aim and stalked annoyed: the waving loop (140, last 280),
        // as `Pet::waving_col` played it.
        for a in ["slingshot_aim", "stalked_annoyed"] {
            let d = named(&all, a);
            let cols: Vec<usize> = [0, 139, 140, 420, 699, 700, 1500]
                .iter()
                .map(|t| d.frame(ms(*t), None).0)
                .collect();
            assert_eq!(cols, [0, 0, 1, 3, 3, 0, 0], "{a:?}");
        }
        // Slingshot landed: failed col 5, held.
        assert_eq!(
            named(&all, "slingshot_landed").frame(ms(9999), None),
            (5, false)
        );
        // Gaze: one step every 50 ms, idle face in the deadzone.
        assert_eq!(
            Gaze::default().step_ms,
            crate::gaze::DEFAULT_STEP.as_millis() as u64
        );
        assert_eq!(Gaze::default().deadzone, (row::IDLE, 0));
    }
}
