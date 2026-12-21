//! The chat window. A single click on the pet opens it *around* the pet: the
//! window is created hidden at a rectangle whose bottom-right corner holds the
//! pet at exactly the pixels the pet window uses, shown, and only then the pet
//! window is hidden. The pet never moves; the panel fades in around it. While
//! the chat is open the pet belongs to the window (it moves and resizes with
//! it); closing reverses the handoff wherever the window is.

pub mod agent;
pub mod backend;
mod cards;
mod history;
pub(crate) mod input;
mod markdown;
mod memory_commands;
mod memory_notice;
mod pickers;
mod select;
mod sessions_ui;
mod textnav;
mod theme;
mod typing;

use crate::app::AppState;
use crate::claude::setup::{self, SetupProblem};
use crate::monitors::{Extent, Layout, PetShape};
use crate::pet::FrameRef;
use crate::pet::{CELL_H, CELL_W, Pet};
use crate::pet_view::{
    Anim, Button, Place, Press, double_click_window, float_lift, frame_at, press_action, sprite,
};
use crate::platform::{self, Handle, Rect};
use agent::AgentEvent;
use backend::{ChatBackend, Command, Role, Session, SessionConfig};
use futures::StreamExt;
use gpui::{
    AnyElement, App, AppContext, Bounds, ClickEvent, Context, CursorStyle, Entity, FocusHandle,
    Focusable, FontWeight, InteractiveElement, IntoElement, KeyBinding, MouseButton,
    MouseDownEvent, ParentElement, Pixels, Render, ScrollHandle, SharedString, Size,
    StatefulInteractiveElement, Styled, Subscription, Task, Window, WindowBackgroundAppearance,
    WindowBounds, WindowKind, WindowOptions, actions, div, point, prelude::*, px, size, svg,
};
use input::{InputEvent, TextInput};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};
use typing::TypingAnim;

actions!(
    chat_window,
    [EscapePressed, CopySelection, FocusNext, FocusPrev]
);

/// Logical pixels of soft shadow kept around the panel (left, top, bottom).
const SHADOW: f32 = 14.;
/// Share of the pet's cell width that sticks out past the panel's right edge.
const OVERHANG: f32 = 0.36;
const DEFAULT_PANEL: [f32; 2] = [420., 560.];
const MIN_PANEL_W: f32 = 320.;
const MIN_PANEL_H_EXTRA: f32 = 200.;
const TOP_BAR: f32 = 36.;
const PAD: f32 = 16.;
/// Grab zone of the resize edges, straddling the panel border.
const EDGE: f32 = 6.;
/// Plain fades, used when Windows animations are turned off.
/// After the user stops typing, the pet keeps showing the review row this long.
const TYPING_REVIEW_HOLD: Duration = Duration::from_secs(3);
/// A pause this long counts as attentive instead of writing: longer than the
/// normal gap between keys, clearly shorter than `TYPING_REVIEW_HOLD`.
const TYPING_ATTENTIVE_AFTER: Duration = Duration::from_millis(700);

/// The pet's state in the chat when nothing one-shot is playing: the review
/// row while the user types (and for `TYPING_REVIEW_HOLD` after), the running
/// row while Claude thinks or writes, idle otherwise (also while a card waits
/// for an answer).
fn chat_anim(typing: bool, turn_active: bool, open_cards: usize) -> Anim {
    if typing {
        Anim::Review
    } else if turn_active && open_cards == 0 {
        Anim::Working
    } else {
        Anim::Rest
    }
}

const FADE_IN: Duration = Duration::from_millis(120);
const FADE_OUT: Duration = Duration::from_millis(110);
/// "Beam" transition: the panel materialises out of twinkling sparks.
const BEAM_IN: Duration = Duration::from_millis(820);
const BEAM_OUT: Duration = Duration::from_millis(680);
const SPARKS: usize = 110;
const STREAKS: usize = 7;
/// The chat window must have painted the pet before the pet window disappears.
const SHOW_AFTER: Duration = Duration::from_millis(40);
const HIDE_PET_AFTER: Duration = Duration::from_millis(90);
const DRAG_THRESHOLD: i32 = 4;

pub fn init(cx: &mut App) {
    input::bind_keys(cx);
    cx.bind_keys([
        // Esc interrupts a running reply; it never closes the chat.
        KeyBinding::new("escape", EscapePressed, Some("ChatWindow")),
        KeyBinding::new("ctrl-c", CopySelection, Some("ChatWindow")),
        KeyBinding::new("ctrl-insert", CopySelection, Some("ChatWindow")),
        KeyBinding::new("tab", FocusNext, Some("ChatWindow")),
        KeyBinding::new("shift-tab", FocusPrev, Some("ChatWindow")),
    ]);
}

pub struct OpenRequest {
    pub pet: Rc<Pet>,
    pub pet_handle: Handle,
    /// Pet window rectangle (screen, physical px).
    pub pet_rect: Rect,
    pub scale_factor: f32,
    pub anim: Anim,
    pub anim_start: Instant,
    /// Reference time of the floating bob, so it continues without a jump.
    pub born: Instant,
}

/// Physical geometry of the chat window for a pet rect and a panel size.
struct Geometry {
    rect: Rect,
    shadow: i32,
    overhang: i32,
}

fn geometry(layout: &Layout, pet: Rect, panel: [f32; 2], f: f32) -> Geometry {
    let shadow = (SHADOW * f).round() as i32;
    let overhang = (pet.w as f32 * OVERHANG).round() as i32;
    let min_w = (MIN_PANEL_W * f).round() as i32;
    let min_h = pet.h + (MIN_PANEL_H_EXTRA * f).round() as i32;
    let mut pw = ((panel[0] * f).round() as i32).max(min_w);
    let mut ph = ((panel[1] * f).round() as i32).max(min_h);
    // Shrink the panel first if the screen is too small to the left or above.
    let wa = layout
        .monitor_at(Extent::from(pet).center())
        .map_or(pet, |m| m.work);
    let right = pet.x + pet.w;
    let bottom = pet.y + pet.h;
    let room_w = right - wa.x - shadow - overhang;
    let room_h = bottom - wa.y - 2 * shadow;
    pw = pw.min(room_w.max(min_w));
    ph = ph.min(room_h.max(min_h));
    let w = shadow + pw + overhang;
    let h = (shadow + ph + shadow).max(pet.h);
    let mut rect = Rect {
        x: right - w,
        y: bottom - h,
        w,
        h,
    };
    // Still no room: keep the window on screen (the pet slides in this rare case).
    rect.x = rect.x.max(wa.x);
    rect.y = rect.y.max(wa.y);
    Geometry {
        rect,
        shadow,
        overhang,
    }
}

/// Whether the user can still get to the pet and to the bar that moves the chat.
fn reachable(layout: &Layout, pet_body: Extent, top_bar: Extent) -> bool {
    layout.is_valid(pet_body) && layout.is_valid(top_bar)
}

pub fn open(req: OpenRequest, cx: &mut App) {
    let f = req.scale_factor;
    let panel = cx
        .global::<AppState>()
        .config
        .chat_size
        .unwrap_or(DEFAULT_PANEL);
    let geo = geometry(&cx.global::<AppState>().layout, req.pet_rect, panel, f);
    let r = geo.rect;
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(
            point(px(r.x as f32 / f), px(r.y as f32 / f)),
            size(px(r.w as f32 / f), px(r.h as f32 / f)),
        ))),
        titlebar: None,
        kind: WindowKind::PopUp,
        focus: false,
        show: false,
        is_movable: false,
        is_resizable: false,
        is_minimizable: false,
        window_background: WindowBackgroundAppearance::Transparent,
        app_id: Some("botcito".into()),
        ..Default::default()
    };
    let pet_handle = req.pet_handle;
    let task = cx.open_window(options, move |window, cx| {
        cx.new(|cx| ChatView::new(req, geo, window, cx))
    });
    cx.spawn(async move |cx| {
        if let Err(e) = task.await {
            eprintln!("botcito: could not open the chat window: {e:#}");
            // Give the pet back.
            cx.update(|cx| {
                platform::set_visible(pet_handle, true);
                if let Some(h) = cx.global::<AppState>().pet_window {
                    let _ = h.update(cx, |v, window, cx| {
                        let r = platform::window_rect(pet_handle);
                        let still = (Anim::Rest, Instant::now());
                        v.end_chat((r.x, r.y), false, still, window, cx)
                    });
                }
            });
        }
    })
    .detach();
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Phase {
    /// Created, not shown yet.
    Opening { since: Instant },
    /// Visible; `since` is when it was shown (start of the fade-in).
    Open { since: Instant, pet_hidden: bool },
    /// Fading out; then the pet goes back to its own window.
    Closing { since: Instant },
    /// The pet window is back; this window is about to be removed.
    Handed,
    /// Minimized to the taskbar. The pet is back on the desktop in its own
    /// window; restoring rebuilds the window around wherever the pet is then.
    Minimized,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Edge {
    Left,
    Right,
    Top,
    Bottom,
    TopLeft,
    TopRight,
    BottomLeft,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Gesture {
    Move {
        cursor: (i32, i32),
        rect: Rect,
    },
    Resize {
        edge: Edge,
        cursor: (i32, i32),
        rect: Rect,
    },
    /// Pressed on the pet: a click closes the chat, a drag becomes a `Move`.
    Pet {
        cursor: (i32, i32),
        rect: Rect,
    },
}

impl Gesture {
    /// A press on the pet dragged past the click threshold is the same gesture
    /// as dragging the title bar, so the pet keeps what it is showing.
    fn past_click(self, cursor: (i32, i32)) -> Gesture {
        match self {
            Gesture::Pet { cursor: c0, rect }
                if (cursor.0 - c0.0).abs() > DRAG_THRESHOLD
                    || (cursor.1 - c0.1).abs() > DRAG_THRESHOLD =>
            {
                Gesture::Move { cursor: c0, rect }
            }
            other => other,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Status {
    Streaming,
    Done,
    Failed(String),
    /// The user pressed stop.
    Stopped,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum ToolState {
    Running,
    Done,
    Failed,
}

/// Lines of tool output kept for the card.
const TOOL_OUTPUT_LINES: usize = 200;

#[derive(Clone)]
struct ToolPiece {
    id: String,
    name: String,
    summary: String,
    state: ToolState,
    output: String,
    expanded: bool,
}

/// A piece of a pet message, in order.
#[derive(Clone)]
enum Piece {
    Text(String),
    Tool(ToolPiece),
    Setup(SetupProblem),
    /// A permission, question or plan card.
    Card(Box<cards::CardPiece>),
    /// A short muted note from Botcito (not from Claude).
    Note(String),
    /// A memory line saved or forgotten, with Undo.
    Memory(memory_notice::MemoryNotice),
}

#[derive(Clone)]
struct Message {
    role: Role,
    pieces: Vec<Piece>,
    options: Vec<String>,
    status: Status,
    copied: Option<Instant>,
}

impl Message {
    fn user(text: String) -> Self {
        Self {
            role: Role::User,
            pieces: vec![Piece::Text(text)],
            options: Vec::new(),
            status: Status::Done,
            copied: None,
        }
    }
    fn pet(text: String, options: Vec<String>, status: Status) -> Self {
        Self {
            role: Role::Pet,
            pieces: if text.is_empty() {
                Vec::new()
            } else {
                vec![Piece::Text(text)]
            },
            options,
            status,
            copied: None,
        }
    }
    fn setup(problem: SetupProblem) -> Self {
        Self {
            role: Role::Pet,
            pieces: vec![Piece::Setup(problem)],
            options: Vec::new(),
            status: Status::Done,
            copied: None,
        }
    }
    /// All text pieces, for copying and the user bubble.
    fn text(&self) -> String {
        self.pieces
            .iter()
            .filter_map(|p| match p {
                Piece::Text(t) => Some(t.as_str()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n\n")
    }
    fn is_setup(&self) -> bool {
        matches!(self.pieces.first(), Some(Piece::Setup(_)))
    }
    fn append_text(&mut self, t: &str) {
        if let Some(Piece::Text(last)) = self.pieces.last_mut() {
            last.push_str(t);
        } else {
            let t = t.trim_start_matches('\n');
            if !t.is_empty() {
                self.pieces.push(Piece::Text(t.to_string()));
            }
        }
    }
    fn tool_mut(&mut self, id: &str) -> Option<&mut ToolPiece> {
        self.pieces.iter_mut().find_map(|p| match p {
            Piece::Tool(t) if t.id == id => Some(t),
            _ => None,
        })
    }
}

/// What the ticker must do outside the entity update (calls that re-enter
/// gpui's window procedure must not run while the app is borrowed).
#[derive(Default)]
struct TickOut {
    delay: Duration,
    set_rect: Option<Rect>,
    /// New place of the hidden pet window, whose size the chat uses.
    set_pet: Option<Rect>,
    show: bool,
    hide_pet: bool,
    remove: bool,
    minimize: bool,
}

pub struct ChatView {
    pet: Rc<Pet>,
    pet_handle: Handle,
    handle: Option<Handle>,
    rect: Rect,
    shadow: i32,
    overhang: i32,
    scale_factor: f32,
    /// Where Botcito itself put the pet (window corner); anywhere else means
    /// the user moved the chat.
    pet_home: (i32, i32),
    /// The user moved the chat, even if it was fitted again afterwards.
    moved: bool,
    /// The last `AppState::layout_gen` and `recall_gen` this window reacted to.
    layout_gen: u64,
    recall_gen: u64,
    /// The pet size this window was fitted to.
    size: f32,
    anim: Anim,
    anim_start: Instant,
    born: Instant,
    next_blink: Instant,
    /// Last time chat activity was passed on to the pet window (minimized).
    pet_activity_noted: Option<Instant>,
    /// Last time the user typed in the chat input or a card field.
    typed_at: Option<Instant>,
    /// Writing, attentive or ending, while `anim` is `Review`.
    typing_anim: Option<TypingAnim>,
    phase: Phase,
    gesture: Option<Gesture>,
    pending_click: Option<Instant>,
    messages: Vec<Message>,
    input: Entity<TextInput>,
    scroll: ScrollHandle,
    focus: FocusHandle,
    backend: Rc<dyn ChatBackend>,
    /// The open Claude session; `None` before the first open or after a setup problem.
    session: Option<Session>,
    events_task: Option<Task<()>>,
    /// A reply is being produced (send is disabled, stop is shown).
    turn_active: bool,
    /// Working folder of the session.
    cwd: PathBuf,
    /// Model reported by Claude, shown in the top bar.
    model: Option<String>,
    /// The last message the user sent, for Retry.
    last_user: Option<String>,
    /// Selected message text (one run at a time).
    selection: Option<select::Selection>,
    /// Text of the selectable runs drawn in the last frame.
    run_texts: select::RunTexts,
    /// "Copied" tooltip after a right-click copy: where and when.
    copied_tip: Option<(gpui::Point<Pixels>, Instant)>,
    /// Top of the composer in the last frame (window coordinates), to fit
    /// the popovers above it.
    composer_top: Rc<std::cell::Cell<Option<Pixels>>>,
    /// Windows animations are on: use the sparkle transition.
    effects: bool,
    /// Seed of this window's spark layout.
    seed: u64,
    _ticker: Task<()>,
    _input_sub: Subscription,
    /// Subscriptions to the text fields inside cards.
    card_subs: Vec<Subscription>,
    /// Commands and models Claude Code reported for this session.
    commands: Vec<agent::CommandInfo>,
    models: Vec<agent::ModelInfo>,
    /// Model picked by the user (a `value` from `models`), if any.
    model_choice: Option<String>,
    permission_mode: String,
    /// The open picker popover.
    menu: Option<pickers::Menu>,
    /// Selected row of the "/" list.
    slash_ix: usize,
    /// Payment mode the open session was started with; a change in Options
    /// starts a new process (resuming the conversation) before the next message.
    opened_mode: crate::config::ClaudeMode,
    /// Saved conversations.
    store: history::Store,
    /// The conversation shown now.
    current: sessions_ui::Current,
    /// The history panel covers the conversation.
    history_open: bool,
    /// Conversation being renamed in the history panel, with its field.
    rename: Option<(String, Entity<TextInput>, Subscription)>,
    /// Input text for which the user closed the "/" list with Esc.
    slash_dismissed: Option<String>,
    /// The "/" query of the last frame, to reset the selected row when it changes.
    slash_last: Option<String>,
}

/// The working folder for a new chat: the last one used, else the home folder.
fn default_folder(cx: &App) -> PathBuf {
    cx.global::<AppState>()
        .config
        .claude
        .last_folder
        .clone()
        .filter(|p| p.is_dir())
        .or_else(|| std::env::var_os("USERPROFILE").map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from("."))
}

/// Last path component, for the folder chip.
fn folder_label(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| p.to_string_lossy().to_string())
}

fn blink_delay() -> Duration {
    Duration::from_millis(fastrand::u64(2500..=7000))
}

impl ChatView {
    fn new(req: OpenRequest, geo: Geometry, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let handle = platform::handle_of(window);
        if let Some(h) = handle {
            platform::prepare_chat_window(h);
            platform::set_window_rect(h, geo.rect);
            let (rgba, w, hh) = req.pet.icon_rgba(32);
            platform::set_window_icon(h, &rgba, w, hh);
            cx.global_mut::<AppState>().chat_window = Some(h);
        }
        window.set_window_title(&req.pet.display_name);
        // The taskbar's Close (or Alt+F4) closes the chat like the X does: the
        // window goes away with the beam and the pet stays on the desktop.
        let weak = cx.entity().downgrade();
        window.on_window_should_close(cx, move |_, cx| {
            weak.update(cx, |this, cx| this.close_requested(cx))
                .unwrap_or(true)
        });
        let pet_name = req.pet.display_name.clone();
        let input = cx.new(|cx| {
            TextInput::new(
                crate::i18n::tf("chat.placeholder", &[("pet", &pet_name)]),
                cx,
            )
        });
        let input_sub =
            cx.subscribe_in(
                &input,
                window,
                |this, _, ev: &InputEvent, window, cx| match ev {
                    InputEvent::Submit(text) => this.send(text.clone(), window, cx),
                    InputEvent::Edited => this.note_typing(),
                    InputEvent::Menu(key) => this.on_menu_key(*key, window, cx),
                },
            );
        let ticker = cx.spawn_in(window, async move |this, cx| {
            loop {
                let Ok(out) = this.update_in(cx, |this, window, cx| this.tick(window, cx)) else {
                    break;
                };
                let Ok(h) = this.read_with(cx, |this, _| this.handle) else {
                    break;
                };
                if let Some(r) = out.set_pet
                    && let Ok(pet) = this.read_with(cx, |this, _| this.pet_handle)
                {
                    platform::place_window(pet, r);
                }
                if let Some(h) = h {
                    if let Some(r) = out.set_rect {
                        platform::place_window(h, r);
                        let _ = this.update(cx, |this, cx| {
                            this.update_region();
                            cx.notify();
                        });
                    }
                    if out.show && crate::app::takes_focus() {
                        platform::show_and_activate(h);
                    } else if out.show {
                        platform::set_visible(h, true);
                    }
                    if out.minimize {
                        platform::minimize(h);
                    }
                }
                if out.hide_pet {
                    let pet = this.read_with(cx, |this, _| this.pet_handle);
                    if let Ok(pet) = pet {
                        platform::set_visible(pet, false);
                    }
                }
                if out.remove {
                    let _ = this.update_in(cx, |_, window, cx| {
                        let state = cx.global_mut::<AppState>();
                        state.chat_window = None;
                        state.chat_busy = false;
                        window.remove_window()
                    });
                    break;
                }
                cx.background_executor().timer(out.delay).await;
            }
        });
        let now = Instant::now();
        let greeting = Message::pet(
            crate::i18n::tf("chat.greeting", &[("pet", &req.pet.display_name)]),
            vec![
                crate::i18n::t("chat.suggest.plan"),
                crate::i18n::t("chat.suggest.joke"),
                crate::i18n::t("chat.suggest.what"),
            ],
            Status::Done,
        );
        let pet_size = cx.global::<AppState>().prefs_of(&req.pet).scale;
        let view = Self {
            pet: req.pet,
            pet_handle: req.pet_handle,
            handle,
            rect: geo.rect,
            shadow: geo.shadow,
            overhang: geo.overhang,
            scale_factor: req.scale_factor,
            pet_home: (
                geo.rect.x + geo.rect.w - req.pet_rect.w,
                geo.rect.y + geo.rect.h - req.pet_rect.h,
            ),
            moved: false,
            layout_gen: cx.global::<AppState>().layout_gen,
            recall_gen: cx.global::<AppState>().recall_gen,
            size: pet_size,
            anim: req.anim,
            anim_start: req.anim_start,
            pet_activity_noted: None,
            typed_at: None,
            typing_anim: None,
            born: req.born,
            next_blink: now + blink_delay(),
            phase: Phase::Opening { since: now },
            gesture: None,
            pending_click: None,
            messages: vec![greeting],
            input,
            scroll: ScrollHandle::new(),
            focus: cx.focus_handle(),
            backend: backend::default_backend(),
            session: None,
            events_task: None,
            turn_active: false,
            cwd: default_folder(cx),
            model: None,
            last_user: None,
            selection: None,
            run_texts: Default::default(),
            copied_tip: None,
            composer_top: Default::default(),
            effects: platform::animations_enabled(),
            seed: fastrand::u64(..),
            _ticker: ticker,
            _input_sub: input_sub,
            card_subs: Vec::new(),
            commands: Vec::new(),
            models: Vec::new(),
            model_choice: cx.global::<AppState>().config.claude.default_model.clone(),
            permission_mode: cx
                .global::<AppState>()
                .config
                .claude
                .default_permission_mode
                .clone()
                .unwrap_or_else(|| "default".into()),
            menu: None,
            slash_ix: 0,
            slash_dismissed: None,
            slash_last: None,
            opened_mode: cx.global::<AppState>().config.claude.mode,
            store: history::Store::load(history::Store::default_path()),
            current: sessions_ui::Current::new(false),
            history_open: false,
            rename: None,
        };
        view.update_region();
        let mut view = view;
        view.open_default(window, cx);
        // Debug builds: run UI actions at start (scripted tests and screenshots).
        if cfg!(debug_assertions)
            && let Ok(actions) = std::env::var("BOTCITO_CHAT_ACTIONS")
        {
            for a in actions.split(',') {
                match a.trim() {
                    "new" => view.new_conversation(false, window, cx),
                    "temporary" => view.new_conversation(true, window, cx),
                    "history" => view.history_open = true,
                    "terminal" => view.continue_in_terminal(cx),
                    "model-menu" => view.menu = Some(pickers::Menu::Model),
                    "mode-menu" => view.menu = Some(pickers::Menu::Mode),
                    _ => {}
                }
            }
        }
        // Debug builds: send a first message at once (for scripted UI tests).
        if cfg!(debug_assertions)
            && let Ok(text) = std::env::var("BOTCITO_CHAT_SEND")
        {
            view.send(text, window, cx);
        }
        // Debug builds: start with this text in the input (e.g. "/con").
        if cfg!(debug_assertions)
            && let Ok(text) = std::env::var("BOTCITO_CHAT_DRAFT")
        {
            view.input.update(cx, |i, cx| i.set_text(text, window, cx));
        }
        view
    }

    fn pet_size(&self) -> (i32, i32) {
        let r = platform::window_rect(self.pet_handle);
        (r.w, r.h)
    }

    /// The pet window's rectangle as drawn in this window.
    fn pet_rect(&self) -> Rect {
        let (w, h) = self.pet_size();
        Rect {
            x: self.rect.x + self.rect.w - w,
            y: self.rect.y + self.rect.h - h,
            w,
            h,
        }
    }

    /// Rebuilds the window around the pet at `pet`, fitted to its monitor.
    fn fit_around(&mut self, pet: Rect, cx: &App) -> Rect {
        let state = cx.global::<AppState>();
        let panel = state.config.chat_size.unwrap_or(DEFAULT_PANEL);
        let scale = state
            .layout
            .monitor_at(Extent::from(pet).center())
            .map_or(self.scale_factor, |m| m.scale);
        let geo = geometry(&state.layout, pet, panel, scale);
        self.size = self.shape(cx).size;
        self.scale_factor = scale;
        self.shadow = geo.shadow;
        self.overhang = geo.overhang;
        self.rect = geo.rect;
        self.pet_home = (
            geo.rect.x + geo.rect.w - pet.w,
            geo.rect.y + geo.rect.h - pet.h,
        );
        self.rect
    }

    /// After a monitor change: moves the open chat to where the pet belongs if
    /// the pet or the top bar can't be reached any more. Returns the new
    /// rectangles of this window and the pet's.
    fn follow_monitors(&mut self, cx: &App) -> Option<(Rect, Rect)> {
        let state = cx.global::<AppState>();
        if state.layout_gen == self.layout_gen || self.gesture.is_some() {
            return None;
        }
        self.layout_gen = state.layout_gen;
        let recalled = state.recall_gen != self.recall_gen;
        self.recall_gen = state.recall_gen;
        let shape = self.shape(cx);
        if !recalled
            && reachable(
                &state.layout,
                shape.body_at(self.pet_rect()),
                self.top_bar_rect(),
            )
        {
            return None;
        }
        let pet = state.layout.resting_place(state.config.position, &shape)?;
        self.moved = false;
        Some((self.fit_around(pet, cx), pet))
    }

    /// The pet as the geometry sees it. Another one may have been chosen while
    /// this chat is open, so it is not always the one of `AppState`.
    fn shape(&self, cx: &App) -> PetShape {
        PetShape {
            body: self.pet.body,
            size: cx.global::<AppState>().prefs_of(&self.pet).scale,
        }
    }

    /// After the size of the pet changed: fits the chat around the new size.
    /// Returns the new rectangles of this window and the pet's.
    fn follow_size(&mut self, cx: &App) -> Option<(Rect, Rect)> {
        let shape = self.shape(cx);
        if shape.size == self.size || self.gesture.is_some() {
            return None;
        }
        let state = cx.global::<AppState>();
        let old = self.pet_rect();
        let size = shape.window(self.scale_factor);
        let pet = state.layout.resized(old, size, &shape);
        let saved = state.config.position;
        if saved.is_some_and(|p| {
            let at = state.layout.pet_rect(&shape, p);
            state.layout.is_valid(shape.body_at(at))
        }) {
            // The pet stays here when the chat closes, instead of going back
            // to a place that was for another size.
            self.moved = true;
        }
        Some((self.fit_around(pet, cx), pet))
    }

    /// Screen rectangle of the top bar, which moves the chat.
    fn top_bar_rect(&self) -> Extent {
        let r = self.rect;
        Extent::new(
            (r.x + self.shadow) as f32,
            (r.y + self.shadow) as f32,
            (r.x + r.w - self.overhang) as f32,
            (r.y + self.shadow) as f32 + TOP_BAR * self.scale_factor,
        )
    }

    /// Clip the window to the panel (with its shadow) plus the pet's cell, so
    /// the transparent strip above the pet lets clicks through.
    fn update_region(&self) {
        let Some(h) = self.handle else { return };
        let (pw, ph) = self.pet_size();
        let r = self.rect;
        platform::set_window_region_rects(
            h,
            &[
                Rect {
                    x: 0,
                    y: 0,
                    w: (r.w - self.overhang + self.shadow).min(r.w),
                    h: r.h,
                },
                Rect {
                    x: r.w - pw,
                    y: r.h - ph,
                    w: pw,
                    h: ph,
                },
            ],
        );
    }

    fn set_anim(&mut self, anim: Anim) {
        if self.anim != anim {
            let now = Instant::now();
            self.anim = anim;
            self.anim_start = now;
            self.typing_anim =
                (anim == Anim::Review).then(|| TypingAnim::new(now, self.typing_phase(now)));
        }
    }

    /// The pet's frame now, and whether a one-shot is done.
    fn pet_frame(&self, now: Instant) -> ((usize, usize), bool) {
        match &self.typing_anim {
            Some(t) => (t.frame(&self.pet.recipes), false),
            None => frame_at(&self.pet, self.anim, self.anim_start, now),
        }
    }

    fn typing_phase(&self, now: Instant) -> typing::Phase {
        self.typed_at.map_or(typing::Phase::Ending, |t| {
            typing::phase_for(now.saturating_duration_since(t))
        })
    }

    /// The user is writing or paused, or the typing animation is not over yet.
    fn typing(&self, now: Instant) -> bool {
        self.typing_anim.is_some() || self.typing_phase(now) != typing::Phase::Ending
    }

    /// The user typed in the chat input or a card field.
    pub(super) fn note_typing(&mut self) {
        let now = Instant::now();
        self.typed_at = Some(now);
        self.settle_anim(now);
    }

    /// Shows the state `chat_anim` picks. Idle keeps a blink that is playing.
    pub(super) fn settle_anim(&mut self, now: Instant) {
        let anim = chat_anim(self.typing(now), self.turn_active, self.open_cards());
        if anim == Anim::Rest && self.anim == Anim::Blink {
            return;
        }
        self.set_anim(anim);
    }

    fn is_replying(&self) -> bool {
        self.turn_active
    }

    /// A setup card is showing: nothing can be sent until it is fixed.
    fn blocked(&self) -> bool {
        self.messages.last().is_some_and(Message::is_setup)
    }

    /// Opens a session in `self.cwd`, replacing any previous one (which ends
    /// its process). The setup checks run first; a problem arrives as an event.
    fn open_session(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.session = None;
        self.events_task = None;
        self.turn_active = false;
        self.opened_mode = cx.global::<AppState>().config.claude.mode;
        let cfg = {
            let c = &cx.global::<AppState>().config.claude;
            SessionConfig {
                pet_name: self.pet.display_name.clone(),
                pet_id: self.pet.data_id(),
                personality_seed: self.pet.personality_seed(),
                cwd: self.cwd.clone(),
                session_id: self.current.id.clone(),
                resume: self.current.started,
                temporary: self.current.temporary,
                model: c.default_model.clone(),
                permission_mode: c.default_permission_mode.clone(),
            }
        };
        let (session, mut rx) = self.backend.open(cfg, cx);
        self.session = Some(session);
        self.events_task = Some(cx.spawn_in(window, async move |this, cx| {
            while let Some(ev) = rx.next().await {
                if this.update(cx, |this, cx| this.on_event(ev, cx)).is_err() {
                    break;
                }
            }
        }));
    }

    fn command(&mut self, c: Command) {
        if let Some(s) = &self.session {
            s.command(c);
        }
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        if let Phase::Open { .. } | Phase::Opening { .. } = self.phase {
            self.phase = Phase::Closing {
                since: Instant::now(),
            };
            self.gesture = None;
            cx.notify();
        }
    }

    /// Esc: interrupt the running reply; otherwise nothing (closing is on the X).
    fn on_escape(&mut self, _: &EscapePressed, _: &mut Window, cx: &mut Context<Self>) {
        // Menus and panels first; then a running reply. Never closes the window.
        if self.rename.take().is_some() {
            cx.notify();
            return;
        }
        if self.slash_query(cx).is_some() {
            self.slash_dismissed = Some(self.input.read(cx).text().to_string());
            cx.notify();
            return;
        }
        if self.menu.take().is_some() {
            cx.notify();
            return;
        }
        if self.history_open {
            self.history_open = false;
            cx.notify();
            return;
        }
        self.stop(cx);
    }

    /// Right-click on a message: copy the selection if there is one, else
    /// the whole message, and show "Copied" next to the pointer.
    fn copy_on_right_click(&mut self, ix: usize, at: gpui::Point<Pixels>, cx: &mut Context<Self>) {
        let selected = self
            .selection
            .map(|s| s.text(&self.run_texts.borrow()))
            .unwrap_or_default();
        let text = if !selected.is_empty() {
            selected
        } else {
            self.messages.get(ix).map(Message::text).unwrap_or_default()
        };
        if text.trim().is_empty() {
            return;
        }
        cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
        self.copied_tip = Some((at, Instant::now()));
        cx.notify();
    }

    /// Ctrl+C with message text selected.
    fn on_copy(&mut self, _: &CopySelection, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(sel) = &self.selection {
            let text = sel.text(&self.run_texts.borrow());
            if !text.is_empty() {
                cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
            }
        }
    }

    /// The OS asked to close the window (taskbar Close, Alt+F4). Always handled
    /// here: open, it beams out; minimized, the pet is already home, so it just goes.
    fn close_requested(&mut self, cx: &mut Context<Self>) -> bool {
        match self.phase {
            Phase::Minimized => self.phase = Phase::Handed,
            _ => self.close(cx),
        }
        false
    }

    /// Pet back to the desktop (its own window, same pixels) while the chat
    /// sits minimized in the taskbar.
    fn park(&mut self, cx: &mut Context<Self>) {
        self.gesture = None;
        self.pending_click = None;
        self.hand_back(cx);
        self.phase = Phase::Minimized;
    }

    /// Restored from the taskbar: take the pet again and rebuild the window
    /// around wherever it is now. Returns the new window rect, or `None` when
    /// the pet is busy (in an interaction, being dragged): stay minimized.
    fn unpark(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<Rect> {
        let pet_window = cx.global::<AppState>().pet_window?;
        let taken = pet_window
            .update(cx, |v, _, cx| v.resume_chat(cx))
            .ok()
            .flatten()?;
        let (pet_rect, anim, start) = taken;
        self.anim = anim;
        self.anim_start = start;
        let rect = self.fit_around(pet_rect, cx);
        self.moved = false;
        self.layout_gen = cx.global::<AppState>().layout_gen;
        self.recall_gen = cx.global::<AppState>().recall_gen;
        self.phase = Phase::Open {
            since: Instant::now(),
            pet_hidden: false,
        };
        let focus = self.input.focus_handle(cx);
        window.focus(&focus, cx);
        Some(rect)
    }

    fn send(&mut self, text: String, window: &mut Window, cx: &mut Context<Self>) {
        if text.trim().is_empty() || self.is_replying() || self.blocked() {
            return;
        }
        for m in &mut self.messages {
            m.options.clear();
        }
        if let Some(cmd) = memory_commands::parse(&text) {
            self.run_memory_command(&cmd, text, cx);
            return;
        }
        self.messages.push(Message::user(text.clone()));
        self.last_user = Some(text.clone());
        // Open (or reopen) the session first: a conversation with no message
        // yet must start fresh, not with --resume.
        self.start_reply(window, cx);
        self.note_sent(&text);
    }

    fn start_reply(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(text) = self.last_user.clone() else {
            return;
        };
        // A new session after a payment mode change, so the process gets the
        // right environment (plan mode never carries a key).
        if self.session.is_none() || cx.global::<AppState>().config.claude.mode != self.opened_mode
        {
            self.open_session(window, cx);
        }
        self.messages
            .push(Message::pet(String::new(), Vec::new(), Status::Streaming));
        self.turn_active = true;
        // Sending ends typing: Claude's turn shows the running row at once.
        self.typed_at = None;
        self.set_anim(Anim::Working);
        self.note_pet_activity(cx);
        self.command(Command::Send(text));
        self.scroll.scroll_to_bottom();
        cx.notify();
    }

    fn stop(&mut self, cx: &mut Context<Self>) {
        if self.turn_active {
            self.command(Command::Interrupt);
            cx.notify();
        }
    }

    /// The reply being produced, if any.
    fn streaming(&mut self) -> Option<&mut Message> {
        self.messages
            .last_mut()
            .filter(|m| m.role == Role::Pet && m.status == Status::Streaming)
    }

    fn end_turn(&mut self, status: Status) {
        let failed = matches!(status, Status::Failed(_));
        if let Some(m) = self.streaming() {
            for p in &mut m.pieces {
                if let Piece::Tool(t) = p
                    && t.state == ToolState::Running
                {
                    t.state = ToolState::Failed;
                }
            }
            m.status = status;
        }
        self.turn_active = false;
        if failed {
            self.set_anim(Anim::Failed);
        } else {
            self.settle_anim(Instant::now());
        }
    }

    /// Chat activity keeps the pet awake. While the chat is minimized the
    /// pet is in its own window, so tell it (at most once a second).
    fn note_pet_activity(&mut self, cx: &mut Context<Self>) {
        if self.phase != Phase::Minimized {
            return;
        }
        let now = Instant::now();
        if self
            .pet_activity_noted
            .is_some_and(|t| now.duration_since(t) < Duration::from_secs(1))
        {
            return;
        }
        self.pet_activity_noted = Some(now);
        if let Some(h) = cx.global::<AppState>().pet_window {
            let _ = h.update(cx, |v, _, _| v.note_activity());
        }
    }

    fn on_event(&mut self, ev: AgentEvent, cx: &mut Context<Self>) {
        // (The pet's state follows `chat_anim`; see `settle_anim`.)
        self.note_pet_activity(cx);
        let near_bottom = {
            let max = self.scroll.max_offset().y;
            max - (-self.scroll.offset().y) < px(48.)
        };
        match ev {
            AgentEvent::Setup(problem) => {
                self.session = None;
                // A message sent before the check finished is dropped with it.
                if self.streaming().is_some() {
                    self.messages.pop();
                }
                self.turn_active = false;
                // Nothing reached Claude yet: do not keep this conversation in
                // the list, and start it fresh (new id) once fixed.
                let had_reply = self
                    .messages
                    .iter()
                    .skip(1)
                    .any(|m| m.role == Role::Pet && m.status == Status::Done && !m.is_setup());
                if !had_reply && self.current.started && !self.current.temporary {
                    self.store.remove(&self.current.id);
                    self.current = sessions_ui::Current::new(false);
                }
                self.messages.retain(|m| !m.is_setup());
                self.messages.push(Message::setup(problem));
                self.set_anim(Anim::Failed);
            }
            AgentEvent::Ready {
                model,
                permission_mode,
                ..
            } => {
                self.model = Some(model);
                self.permission_mode = permission_mode;
            }
            AgentEvent::Commands(c) => self.commands = c,
            AgentEvent::Models(m) => self.models = m,
            AgentEvent::PermissionMode(m) => self.permission_mode = m,
            AgentEvent::TerminalOnly => {
                if let Some(m) = self.streaming() {
                    m.pieces
                        .push(Piece::Note(crate::i18n::t("chat.slash.terminal_only")));
                }
            }
            AgentEvent::Thinking => self.settle_anim(Instant::now()),
            AgentEvent::TextDelta(t) => {
                if let Some(m) = self.streaming() {
                    m.append_text(&t);
                }
                self.settle_anim(Instant::now());
            }
            AgentEvent::ToolStarted { id, name, summary } => {
                if let Some(m) = self.streaming() {
                    m.pieces.push(Piece::Tool(ToolPiece {
                        id,
                        name,
                        summary,
                        state: ToolState::Running,
                        output: String::new(),
                        expanded: false,
                    }));
                }
                self.settle_anim(Instant::now());
            }
            AgentEvent::ToolFinished { id, ok, output } => {
                if let Some(t) = self.streaming().and_then(|m| m.tool_mut(&id)) {
                    t.state = if ok {
                        ToolState::Done
                    } else {
                        ToolState::Failed
                    };
                    t.output = output
                        .lines()
                        .take(TOOL_OUTPUT_LINES)
                        .collect::<Vec<_>>()
                        .join("\n");
                }
            }
            // Cards arrive with tasks section 5; slice 1 refuses them in the backend.
            ev @ (AgentEvent::Permission(_) | AgentEvent::Question(_) | AgentEvent::Plan(_)) => {
                self.open_card(ev, cx)
            }
            AgentEvent::CardCancelled(id) => self.cancel_card(&id, cx),
            AgentEvent::Memory(change) => {
                self.push_memory_notice(memory_notice::MemoryNotice::new(change))
            }
            AgentEvent::Options(o) => {
                if let Some(m) = self.streaming() {
                    m.options = o;
                }
            }
            AgentEvent::TurnDone => self.end_turn(Status::Done),
            AgentEvent::TurnStopped => self.end_turn(Status::Stopped),
            AgentEvent::TurnFailed(e) => self.end_turn(Status::Failed(e)),
            AgentEvent::Exited { error } => {
                // The CLI exited with an error or crashed: the pet looks sad.
                let crashed = error.is_some();
                // A temporary conversation is not on disk: it is gone.
                if error.is_some() && self.current.temporary && self.current.started {
                    let mut m = Message::pet(String::new(), Vec::new(), Status::Done);
                    m.pieces.push(Piece::Note(crate::i18n::t("chat.temp.lost")));
                    if self.turn_active {
                        self.end_turn(Status::Failed(String::new()));
                    }
                    self.messages.push(m);
                    self.current = sessions_ui::Current::new(true);
                    self.session = None;
                } else if let Some(e) = error
                    && self.turn_active
                {
                    let e = crate::i18n::tf("chat.error.exited", &[("error", &e)]);
                    self.end_turn(Status::Failed(e));
                }
                if crashed {
                    self.set_anim(Anim::Failed);
                }
            }
        }
        if near_bottom {
            self.scroll.scroll_to_bottom();
        }
        cx.notify();
    }

    /// "Check again" on a setup card.
    fn check_again(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        setup::clear_cache();
        self.messages.retain(|m| !m.is_setup());
        self.set_anim(Anim::Rest);
        self.open_session(window, cx);
        cx.notify();
    }

    /// Lets the user pick the working folder; a new folder starts a new session.
    fn choose_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.turn_active {
            return;
        }
        let rx = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(crate::i18n::t("chat.folder.choose").into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = rx.await else {
                return;
            };
            let Some(dir) = paths.into_iter().next() else {
                return;
            };
            let _ = this.update_in(cx, |this, window, cx| this.set_folder(dir, window, cx));
        })
        .detach();
    }

    fn set_folder(&mut self, dir: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        crate::app::update_config(cx, |c| c.claude.last_folder = Some(dir.clone()));
        self.cwd = dir;
        // A new folder is a new conversation.
        self.new_conversation(false, window, cx);
    }

    fn retry(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_replying() || self.blocked() {
            return;
        }
        if matches!(self.messages.last(), Some(m) if matches!(m.status, Status::Failed(_))) {
            self.messages.pop();
            self.start_reply(window, cx);
        }
    }

    fn begin(&mut self, gesture: Gesture) {
        if matches!(self.phase, Phase::Open { .. }) {
            self.gesture = Some(gesture);
        }
    }

    fn tick(&mut self, window: &mut Window, cx: &mut Context<Self>) -> TickOut {
        let now = Instant::now();
        let mut out = TickOut {
            delay: Duration::from_millis(33),
            ..Default::default()
        };
        match self.phase {
            Phase::Opening { since } => {
                if now.duration_since(since) >= SHOW_AFTER {
                    self.phase = Phase::Open {
                        since: now,
                        pet_hidden: false,
                    };
                    out.show = true;
                    let focus = self.input.focus_handle(cx);
                    window.focus(&focus, cx);
                }
                out.delay = Duration::from_millis(8);
            }
            Phase::Open { .. } if self.handle.is_some_and(platform::is_minimized) => {
                // Minimized from the taskbar or the top bar button.
                self.park(cx);
                out.delay = Duration::from_millis(50);
                return out;
            }
            Phase::Minimized => {
                out.delay = Duration::from_millis(50);
                if !self.handle.is_some_and(platform::is_minimized) {
                    match self.unpark(window, cx) {
                        Some(r) => {
                            out.set_rect = Some(r);
                            out.delay = Duration::from_millis(8);
                        }
                        None => out.minimize = true,
                    }
                    cx.notify();
                }
                return out;
            }
            Phase::Open { since, pet_hidden } => {
                if !pet_hidden && now.duration_since(since) >= HIDE_PET_AFTER {
                    self.phase = Phase::Open {
                        since,
                        pet_hidden: true,
                    };
                    out.hide_pet = true;
                }
                if now.duration_since(since) < self.durations().0 + HIDE_PET_AFTER {
                    out.delay = Duration::from_millis(8);
                }
            }
            Phase::Closing { since } => {
                if now.duration_since(since) >= self.durations().1 {
                    self.hand_back(cx);
                    self.phase = Phase::Handed;
                    out.delay = Duration::from_millis(60);
                } else {
                    out.delay = Duration::from_millis(8);
                }
                cx.notify();
                return out;
            }
            Phase::Handed => {
                out.remove = true;
                return out;
            }
        }

        // The user edited the pet's recipes.
        let current = &cx.global::<AppState>().pet;
        if !Rc::ptr_eq(current, &self.pet) && current.same_pictures(&self.pet) {
            self.pet = current.clone();
        }

        let refit = self.follow_monitors(cx).or_else(|| self.follow_size(cx));
        if let Some((chat, pet)) = refit {
            out.set_rect = Some(chat);
            out.set_pet = Some(pet);
            out.delay = Duration::from_millis(8);
            cx.notify();
            return out;
        }

        // For the updates: whether closing Botcito would cut something.
        let busy = self.turn_active || self.open_cards() > 0;
        if cx.global::<AppState>().chat_busy != busy {
            cx.global_mut::<AppState>().chat_busy = busy;
        }

        // Pending single click on the pet: close once no second click came.
        if let Some(t) = self.pending_click
            && now.duration_since(t) >= double_click_window()
        {
            self.pending_click = None;
            self.close(cx);
        }

        let wanted = self.typing_phase(now);
        if let Some(t) = &mut self.typing_anim
            && t.advance(now, wanted, &self.pet.recipes)
        {
            // The ending has played: `chat_anim` picks what follows.
            self.set_anim(Anim::Rest);
            self.next_blink = now + blink_delay();
        }

        if let Some(g) = self.gesture {
            out.delay = Duration::from_millis(8);
            (out.set_rect, out.set_pet) = self.track_gesture(g, now, cx);
        } else {
            let (_, finished) = self.pet_frame(now);
            match self.anim {
                Anim::Working | Anim::Review | Anim::Rest | Anim::Blink => {
                    let want = chat_anim(self.typing(now), self.turn_active, self.open_cards());
                    if want != Anim::Rest {
                        self.set_anim(want);
                    } else if self.anim == Anim::Blink && finished || self.anim == Anim::Working {
                        self.set_anim(Anim::Rest);
                        self.next_blink = now + blink_delay();
                    } else if self.anim == Anim::Rest && now >= self.next_blink {
                        self.set_anim(Anim::Blink);
                    }
                }
                _ if finished => {
                    self.set_anim(Anim::Rest);
                    self.next_blink = now + blink_delay();
                }
                _ => {}
            }
        }
        cx.notify();
        out
    }

    /// Returns new rectangles for this window and for the hidden pet window.
    fn track_gesture(
        &mut self,
        g: Gesture,
        now: Instant,
        cx: &mut Context<Self>,
    ) -> (Option<Rect>, Option<Rect>) {
        let Some(h) = self.handle else {
            return (None, None);
        };
        let cursor = platform::cursor_pos();
        let released = !platform::primary_button_down();
        let before = g;
        let g = if released { g } else { g.past_click(cursor) };
        if g != before {
            self.gesture = Some(g);
            self.pending_click = None;
        }
        match g {
            Gesture::Move { cursor: c0, rect } => {
                if released {
                    self.gesture = None;
                    return self.dropped(h, cx);
                }
                self.rect.x = rect.x + cursor.0 - c0.0;
                self.rect.y = rect.y + cursor.1 - c0.1;
                platform::move_window(h, self.rect.x, self.rect.y);
                (None, None)
            }
            Gesture::Resize {
                edge,
                cursor: c0,
                rect,
            } => {
                if released {
                    self.gesture = None;
                    let f = self.scale_factor;
                    let panel = [
                        (self.rect.w - self.shadow - self.overhang) as f32 / f,
                        (self.rect.h - 2 * self.shadow) as f32 / f,
                    ];
                    crate::app::update_config(cx, |c| c.chat_size = Some(panel));
                    return (None, None);
                }
                let r = self.resized(edge, rect, (cursor.0 - c0.0, cursor.1 - c0.1));
                if r != self.rect {
                    self.rect = r;
                    return (Some(r), None);
                }
                (None, None)
            }
            // A press on the pet that is still a click (see `past_click`).
            Gesture::Pet { .. } => {
                if released {
                    self.gesture = None;
                    if self.pending_click.take().is_some() {
                        // Double click: wave instead of closing.
                        self.set_anim(Anim::Wave);
                    } else {
                        self.pending_click = Some(now);
                    }
                }
                (None, None)
            }
        }
    }

    /// The chat was dropped after a drag. On a monitor with another scale it
    /// takes the sizes it has there.
    fn dropped(&mut self, h: Handle, cx: &App) -> (Option<Rect>, Option<Rect>) {
        let state = cx.global::<AppState>();
        let old = self.pet_rect();
        let scale = state
            .layout
            .monitor_at(Extent::from(old).center())
            .map_or(self.scale_factor, |m| m.scale);
        if scale == self.scale_factor {
            return (
                (platform::window_rect(h) != self.rect).then_some(self.rect),
                None,
            );
        }
        let (w, hgt) = self.shape(cx).window(scale);
        let pet = Rect {
            x: old.x + old.w - w,
            y: old.y + old.h - hgt,
            w,
            h: hgt,
        };
        self.moved = true;
        (Some(self.fit_around(pet, cx)), Some(pet))
    }

    fn resized(&self, edge: Edge, r: Rect, (dx, dy): (i32, i32)) -> Rect {
        let f = self.scale_factor;
        let (_, ph) = self.pet_size();
        let min_w = self.shadow + (MIN_PANEL_W * f).round() as i32 + self.overhang;
        let min_h = 2 * self.shadow + ph + (MIN_PANEL_H_EXTRA * f).round() as i32;
        let (left, top, right, bottom) = match edge {
            Edge::Left => (true, false, false, false),
            Edge::Right => (false, false, true, false),
            Edge::Top => (false, true, false, false),
            Edge::Bottom => (false, false, false, true),
            Edge::TopLeft => (true, true, false, false),
            Edge::TopRight => (false, true, true, false),
            Edge::BottomLeft => (true, false, false, true),
        };
        let mut n = r;
        if left {
            n.w = (r.w - dx).max(min_w);
            n.x = r.x + r.w - n.w;
        }
        if right {
            n.w = (r.w + dx).max(min_w);
        }
        if top {
            n.h = (r.h - dy).max(min_h);
            n.y = r.y + r.h - n.h;
        }
        if bottom {
            n.h = (r.h + dy).max(min_h);
        }
        n
    }

    /// Gives the pet back to its own window, at the pixels it occupies here.
    fn hand_back(&mut self, cx: &mut Context<Self>) {
        let r = self.pet_rect();
        let pos = (r.x, r.y);
        let moved = self.moved || pos != self.pet_home;
        let shown = (self.anim, self.anim_start);
        if let Some(h) = cx.global::<AppState>().pet_window {
            let _ = h.update(cx, |v, window, cx| {
                v.end_chat(pos, moved, shown, window, cx)
            });
        }
        platform::set_visible(self.pet_handle, true);
    }

    fn durations(&self) -> (Duration, Duration) {
        let (din, dout) = if self.effects {
            (BEAM_IN, BEAM_OUT)
        } else {
            (FADE_IN, FADE_OUT)
        };
        // Debug builds: `BOTCITO_SLOWMO=8` stretches the transitions to inspect them.
        let slow = if cfg!(debug_assertions) {
            std::env::var("BOTCITO_SLOWMO")
                .ok()
                .and_then(|v| v.parse::<u32>().ok())
                .unwrap_or(1)
                .max(1)
        } else {
            1
        };
        (din * slow, dout * slow)
    }

    /// Progress (0..1) of the running open or close transition, and whether it
    /// is the closing one. `None` when no transition is running.
    fn transition(&self, now: Instant) -> Option<(f32, bool)> {
        let (din, dout) = self.durations();
        match self.phase {
            Phase::Open { since, .. } => {
                let t = now.duration_since(since).as_secs_f32() / din.as_secs_f32();
                (t < 1.0).then_some((t, false))
            }
            Phase::Closing { since } => Some((
                (now.duration_since(since).as_secs_f32() / dout.as_secs_f32()).min(1.0),
                true,
            )),
            _ => None,
        }
    }

    fn panel_opacity(&self, now: Instant) -> f32 {
        let ease = |t: f32| 1.0 - (1.0 - t.clamp(0., 1.)).powi(3);
        let smooth = |t: f32| {
            let t = t.clamp(0., 1.);
            t * t * (3. - 2. * t)
        };
        match (self.phase, self.transition(now)) {
            (Phase::Opening { .. } | Phase::Handed | Phase::Minimized, _) => 0.0,
            (_, None) => 1.0,
            // With sparks: the panel solidifies in the middle of the shimmer.
            (_, Some((t, false))) if self.effects => smooth((t - 0.3) / 0.55),
            (_, Some((t, true))) if self.effects => 1.0 - smooth((t - 0.05) / 0.5),
            (_, Some((t, false))) => ease(t),
            (_, Some((t, true))) => 1.0 - ease(t),
        }
    }

    /// The sparkle layer of the beam transition: twinkling points of light and
    /// faint vertical streaks over the panel, swelling and fading with the
    /// transition. Deterministic per window (seeded), animated by time.
    fn sparkles(&self, panel: Bounds<Pixels>, now: Instant) -> Vec<AnyElement> {
        let Some((t, _)) = self.transition(now).filter(|_| self.effects) else {
            return Vec::new();
        };
        let env = (std::f32::consts::PI * t).sin().max(0.).powf(0.8);
        if env <= 0.01 {
            return Vec::new();
        }
        let clock = match self.phase {
            Phase::Open { since, .. } | Phase::Closing { since } => {
                now.duration_since(since).as_secs_f32()
            }
            _ => 0.0,
        };
        let mut rng = fastrand::Rng::with_seed(self.seed);
        let (w, h) = (f32::from(panel.size.width), f32::from(panel.size.height));
        let colors = [0xffffff_u32, 0xffe7b0, 0xd2e7ff];
        let mut out = Vec::with_capacity(SPARKS + STREAKS * 2);

        for _ in 0..STREAKS {
            let x = rng.f32() * w;
            let width = 8. + rng.f32() * 18.;
            let flicker = 0.6 + 0.4 * (clock * (6. + rng.f32() * 8.) + rng.f32() * 6.).sin();
            let alpha = env * 0.16 * flicker;
            let c = gpui::rgb(colors[rng.usize(..colors.len())]);
            let solid = gpui::Hsla::from(c).opacity(alpha);
            let clear = gpui::Hsla::from(c).opacity(0.);
            let half = h / 2.;
            for (top, from, to) in [(0., clear, solid), (half, solid, clear)] {
                out.push(
                    div()
                        .absolute()
                        .left(panel.left() + px(x - width / 2.))
                        .top(panel.top() + px(top))
                        .w(px(width))
                        .h(px(half))
                        .bg(gpui::linear_gradient(
                            180.,
                            gpui::linear_color_stop(from, 0.),
                            gpui::linear_color_stop(to, 1.),
                        ))
                        .into_any_element(),
                );
            }
        }

        for _ in 0..SPARKS {
            let x = rng.f32() * w;
            let y0 = rng.f32() * h;
            let size = 1.5 + rng.f32() * 2.5;
            let freq = 9. + rng.f32() * 14.;
            let phase = rng.f32() * std::f32::consts::TAU;
            let c = gpui::rgb(colors[rng.usize(..colors.len())]);
            let twinkle = 0.5 + 0.5 * (phase + clock * freq).sin();
            let b = env * (0.25 + 0.75 * twinkle * twinkle);
            // Sparks drift upwards a little while they shimmer.
            let y = (y0 - 26. * t).rem_euclid(h);
            out.push(
                div()
                    .absolute()
                    .left(panel.left() + px(x - size / 2.))
                    .top(panel.top() + px(y - size / 2.))
                    .size(px(size))
                    .rounded_full()
                    .bg(gpui::Hsla::from(c).opacity(b))
                    .shadow(vec![gpui::BoxShadow {
                        color: gpui::Hsla::from(c).opacity(b * 0.85),
                        offset: point(px(0.), px(0.)),
                        blur_radius: px(size * 2.5),
                        spread_radius: px(size * 0.4),
                        inset: false,
                    }])
                    .into_any_element(),
            );
        }
        out
    }
}

impl Focusable for ChatView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

fn icon(path: &'static str, size: f32, color: gpui::Hsla) -> impl IntoElement {
    svg()
        .path(path)
        .size(px(size))
        .flex_none()
        .text_color(color)
}

impl ChatView {
    fn top_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("top-bar")
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .h(px(TOP_BAR))
            .px(px(PAD))
            .flex()
            .items_center()
            .justify_between()
            .border_b_1()
            .border_color(theme::hairline())
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _: &MouseDownEvent, _, _| {
                    let h = this.handle;
                    if h.is_some() {
                        this.begin(Gesture::Move {
                            cursor: platform::cursor_pos(),
                            rect: this.rect,
                        });
                    }
                }),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .min_w_0()
                    .child(
                        div()
                            .flex_none()
                            .text_size(px(14.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(self.pet.display_name.clone()),
                    )
                    .child(
                        div()
                            .id("folder")
                            .tab_index(98)
                            .flex()
                            .items_center()
                            .gap(px(5.))
                            .min_w_0()
                            .px(px(6.))
                            .py(px(2.))
                            .rounded(px(6.))
                            .border_1()
                            .border_color(gpui::transparent_black())
                            .focus_visible(|s| s.border_color(theme::accent()))
                            .text_size(px(12.))
                            .text_color(theme::muted())
                            .when(!self.turn_active, |s| {
                                s.cursor(CursorStyle::PointingHand)
                                    .hover(|s| s.bg(theme::hover()))
                            })
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                                this.choose_folder(window, cx)
                            }))
                            .child(icon("icons/folder.svg", 13., theme::muted()))
                            .child(
                                div()
                                    .overflow_hidden()
                                    .text_ellipsis()
                                    .whitespace_nowrap()
                                    .child(folder_label(&self.cwd)),
                            ),
                    )
                    .children(self.temp_badge()),
            )
            .child(
                div()
                    .flex()
                    .gap(px(2.))
                    .children(self.session_buttons(cx))
                    .child(
                        bar_button("minimize", 99, "icons/minimize.svg").on_click(cx.listener(
                            |this, _: &ClickEvent, _, cx| {
                                // ShowWindow re-enters gpui: run it after this update.
                                if let Some(h) = this.handle {
                                    cx.spawn(async move |_, _| platform::minimize(h)).detach();
                                }
                            },
                        )),
                    )
                    .child(
                        bar_button("close", 100, "icons/close.svg")
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.close(cx))),
                    ),
            )
    }

    fn message(&self, ix: usize, m: &Message, last: bool, cx: &mut Context<Self>) -> AnyElement {
        match m.role {
            Role::User => div()
                .w_full()
                .flex()
                .justify_end()
                .child(
                    div()
                        .max_w(relative_px(0.85))
                        .px(px(13.))
                        .py(px(8.))
                        .rounded(px(14.))
                        .bg(theme::bubble())
                        .child(markdown::Selector::text(
                            &mut select::Runs {
                                view: cx.entity(),
                                msg: ix,
                                piece: 0,
                                next: 0,
                                selection: self.selection.as_ref(),
                                texts: self.run_texts.clone(),
                            },
                            m.text(),
                            Vec::new(),
                        )),
                )
                .into_any_element(),
            Role::Pet => {
                let mut col = div().w_full().flex().flex_col().gap(px(10.));
                for (pi, piece) in m.pieces.iter().enumerate() {
                    col = col.child(match piece {
                        Piece::Text(t) => markdown::render(
                            t,
                            &mut select::Runs {
                                view: cx.entity(),
                                msg: ix,
                                piece: pi,
                                next: 0,
                                selection: self.selection.as_ref(),
                                texts: self.run_texts.clone(),
                            },
                        ),
                        Piece::Tool(t) => self.tool_card(ix, pi, t, cx),
                        Piece::Setup(p) => self.setup_card(ix, p, cx),
                        Piece::Card(c) => self.card_view(ix, pi, c, cx),
                        Piece::Note(n) => div()
                            .text_size(px(12.5))
                            .text_color(theme::muted())
                            .child(n.clone())
                            .into_any_element(),
                        Piece::Memory(n) => self.memory_notice(ix, pi, n, cx),
                    });
                }
                let has_text = m.pieces.iter().any(|p| matches!(p, Piece::Text(_)));
                let waiting_card = m
                    .pieces
                    .iter()
                    .any(|p| matches!(p, Piece::Card(c) if c.state == cards::CardState::Open));
                if m.status == Status::Streaming && !has_text && !waiting_card {
                    col = col.child(
                        div()
                            .text_color(theme::muted())
                            .child(crate::i18n::t("chat.thinking")),
                    );
                }
                if m.status == Status::Stopped {
                    col = col.child(
                        div()
                            .text_size(px(12.))
                            .text_color(theme::muted())
                            .child(crate::i18n::t("chat.stopped")),
                    );
                }
                if let Status::Failed(e) = &m.status {
                    col = col.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.))
                            .child(
                                div()
                                    .text_color(theme::error())
                                    .child(crate::i18n::tf("chat.error", &[("error", e)])),
                            )
                            .when(last && !self.blocked(), |row| {
                                row.child(
                                    text_button(
                                        SharedString::from(format!("retry-{ix}")),
                                        crate::i18n::t("chat.retry"),
                                    )
                                    .tab_index(5)
                                    .on_click(cx.listener(
                                        |this, _: &ClickEvent, window, cx| this.retry(window, cx),
                                    )),
                                )
                            }),
                    );
                }
                if last && m.status == Status::Done && !m.options.is_empty() && !self.is_replying()
                {
                    let mut row = div().flex().flex_wrap().gap(px(8.));
                    for (oi, o) in m.options.iter().enumerate() {
                        let label = o.clone();
                        row = row.child(
                            div()
                                .id(SharedString::from(format!("opt-{ix}-{oi}")))
                                .tab_index(10 + oi as isize)
                                .px(px(12.))
                                .py(px(6.))
                                .rounded(px(8.))
                                .border_1()
                                .border_color(theme::control_border())
                                .bg(theme::surface())
                                .text_size(px(13.))
                                .cursor(CursorStyle::PointingHand)
                                .hover(|s| {
                                    s.bg(theme::hover())
                                        .border_color(theme::control_border_strong())
                                })
                                .focus_visible(|s| s.border_color(theme::accent()))
                                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                                    this.send(label.clone(), window, cx)
                                }))
                                .child(o.clone()),
                        );
                    }
                    col = col.child(row);
                }
                if m.status == Status::Done && has_text && ix > 0 {
                    let copied = m
                        .copied
                        .is_some_and(|t| t.elapsed() < Duration::from_millis(1500));
                    let (path, label) = if copied {
                        ("icons/check.svg", crate::i18n::t("chat.copied"))
                    } else {
                        ("icons/copy.svg", crate::i18n::t("chat.copy"))
                    };
                    col = col.child(
                        div().flex().child(
                            div()
                                .id(SharedString::from(format!("copy-{ix}")))
                                .tab_index(60)
                                .flex()
                                .items_center()
                                .gap(px(6.))
                                .px(px(6.))
                                .py(px(3.))
                                .rounded(px(6.))
                                .border_1()
                                .border_color(gpui::transparent_black())
                                .focus_visible(|s| s.border_color(theme::accent()))
                                .text_size(px(12.))
                                .text_color(theme::muted())
                                .cursor(CursorStyle::PointingHand)
                                .hover(|s| s.bg(theme::hover()))
                                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                    if let Some(m) = this.messages.get_mut(ix) {
                                        cx.write_to_clipboard(gpui::ClipboardItem::new_string(
                                            m.text(),
                                        ));
                                        m.copied = Some(Instant::now());
                                        cx.notify();
                                    }
                                }))
                                .child(icon(path, 13., theme::muted()))
                                .child(label),
                        ),
                    );
                }
                col.into_any_element()
            }
        }
    }

    /// A compact card for one tool use: status, tool, what it works on.
    /// Clicking it shows or hides the output.
    /// `/recordar`, `/olvidar` and their English names: handled here, never
    /// sent to Claude, so there is no Claude turn.
    fn run_memory_command(
        &mut self,
        cmd: &memory_commands::MemoryCommand,
        text: String,
        cx: &mut Context<Self>,
    ) {
        self.messages.push(Message::user(text));
        let pet = crate::pet_data::PetData::open(&self.pet.data_id());
        let today = crate::pet_data::today();
        match memory_commands::run(cmd, &pet, self.current.temporary, &today) {
            memory_commands::Outcome::Changed(change) => {
                self.push_memory_notice(memory_notice::MemoryNotice::new(change))
            }
            memory_commands::Outcome::Note(note) => {
                let mut m = Message::pet(String::new(), Vec::new(), Status::Done);
                m.pieces.push(Piece::Note(note));
                self.messages.push(m);
            }
        }
        self.scroll.scroll_to_bottom();
        cx.notify();
    }

    /// Adds a memory notice to the reply being written, or as its own message.
    fn push_memory_notice(&mut self, notice: memory_notice::MemoryNotice) {
        match self.streaming() {
            Some(m) => m.pieces.push(Piece::Memory(notice)),
            None => {
                let mut m = Message::pet(String::new(), Vec::new(), Status::Done);
                m.pieces.push(Piece::Memory(notice));
                self.messages.push(m);
            }
        }
    }

    fn undo_memory(&mut self, ix: usize, pi: usize, cx: &mut Context<Self>) {
        if let Some(Piece::Memory(n)) = self.messages.get_mut(ix).and_then(|m| m.pieces.get_mut(pi))
        {
            let pet = crate::pet_data::PetData::open(&n.change.pet);
            n.undo_in(&pet);
            cx.notify();
        }
    }

    fn memory_notice(
        &self,
        ix: usize,
        pi: usize,
        n: &memory_notice::MemoryNotice,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        use memory_notice::NoticeState;
        let undone = n.state == NoticeState::Undone;
        let row = div()
            .id(SharedString::from(format!("memory-{ix}-{pi}")))
            .w_full()
            .flex()
            .items_center()
            .gap(px(10.))
            .px(px(10.))
            .py(px(6.))
            .rounded(px(8.))
            .border_1()
            .border_color(theme::hairline())
            .bg(theme::surface())
            .text_size(px(12.5))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_color(if undone { theme::muted() } else { theme::ink() })
                    .when(undone, |d| d.line_through())
                    .child(n.text()),
            );
        match &n.state {
            NoticeState::Active => row.child(
                text_button(
                    SharedString::from(format!("memory-undo-{ix}-{pi}")),
                    crate::i18n::t("chat.memory.undo"),
                )
                .flex_none()
                .tab_index(5)
                .on_click(
                    cx.listener(move |this, _: &ClickEvent, _, cx| this.undo_memory(ix, pi, cx)),
                ),
            ),
            NoticeState::Undone => row.child(
                div()
                    .flex_none()
                    .text_color(theme::muted())
                    .child(crate::i18n::t("chat.memory.undone")),
            ),
            NoticeState::UndoFailed(e) => row.child(
                div()
                    .flex_none()
                    .text_color(theme::error())
                    .child(crate::i18n::tf("chat.memory.undo_failed", &[("error", e)])),
            ),
            NoticeState::Past => row,
        }
        .into_any_element()
    }

    fn tool_card(&self, ix: usize, pi: usize, t: &ToolPiece, cx: &mut Context<Self>) -> AnyElement {
        let (mark, color) = match t.state {
            ToolState::Running => ("…", theme::muted()),
            ToolState::Done => ("✓", theme::muted()),
            ToolState::Failed => ("✕", theme::error()),
        };
        let can_expand = !t.output.trim().is_empty();
        let mut card = div()
            .id(SharedString::from(format!("tool-{ix}-{pi}")))
            .w_full()
            .flex()
            .flex_col()
            .gap(px(6.))
            .px(px(10.))
            .py(px(6.))
            .rounded(px(8.))
            .border_1()
            .border_color(theme::hairline())
            .bg(theme::surface())
            .text_size(px(12.5))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .min_w_0()
                    .child(div().w(px(12.)).flex_none().text_color(color).child(mark))
                    .child(
                        div()
                            .flex_none()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(t.name.clone()),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .text_ellipsis()
                            .whitespace_nowrap()
                            .text_color(theme::muted())
                            .child(t.summary.clone()),
                    )
                    .when(can_expand, |row| {
                        row.child(div().flex_none().child(icon(
                            "icons/chevron.svg",
                            12.,
                            theme::muted(),
                        )))
                    }),
            );
        if can_expand {
            card = card
                .cursor(CursorStyle::PointingHand)
                .hover(|s| s.bg(theme::hover()))
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    if let Some(Piece::Tool(t)) =
                        this.messages.get_mut(ix).and_then(|m| m.pieces.get_mut(pi))
                    {
                        t.expanded = !t.expanded;
                        cx.notify();
                    }
                }));
        }
        if t.expanded && can_expand {
            card = card.child(
                div()
                    .px(px(8.))
                    .py(px(6.))
                    .rounded(px(6.))
                    .bg(theme::ground())
                    .font_family("Cascadia Mono")
                    .text_size(px(12.))
                    .line_height(px(17.))
                    .child(t.output.clone()),
            );
        }
        card.into_any_element()
    }

    /// Explains why Claude Code cannot be used yet and offers the next step.
    fn setup_card(&self, ix: usize, p: &SetupProblem, cx: &mut Context<Self>) -> AnyElement {
        use crate::i18n::{t, tf};
        let (title, body) = match p {
            SetupProblem::NotInstalled => (
                t("chat.setup.not_installed.title"),
                t("chat.setup.not_installed.body"),
            ),
            SetupProblem::TooOld { found, min } => (
                t("chat.setup.too_old.title"),
                tf("chat.setup.too_old.body", &[("found", found), ("min", min)]),
            ),
            SetupProblem::NotSignedIn => (
                t("chat.setup.not_signed_in.title"),
                t("chat.setup.not_signed_in.body"),
            ),
            SetupProblem::NoApiKey => (
                t("chat.setup.no_api_key.title"),
                t("chat.setup.no_api_key.body"),
            ),
            SetupProblem::InvalidApiKey => (
                t("chat.setup.invalid_api_key.title"),
                t("chat.setup.invalid_api_key.body"),
            ),
            SetupProblem::FolderMissing(f) => (
                t("chat.setup.folder_missing.title"),
                tf(
                    "chat.setup.folder_missing.body",
                    &[("folder", &f.to_string_lossy())],
                ),
            ),
            SetupProblem::SessionGone => (
                t("chat.history.missing.title"),
                t("chat.history.missing.body"),
            ),
        };
        let mut buttons = div().flex().flex_wrap().gap(px(8.));
        let button = |id: &str, label: String| {
            text_button(SharedString::from(format!("setup-{id}-{ix}")), label).tab_index(5)
        };
        match p {
            SetupProblem::NotInstalled => {
                buttons = buttons.child(
                    button("install", t("chat.setup.install"))
                        .on_click(|_, _, cx: &mut App| cx.open_url(setup::INSTALL_URL)),
                );
            }
            SetupProblem::TooOld { .. } => {
                buttons = buttons.child(button("update", t("chat.setup.update")).on_click(
                    cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.run_in_terminal(&["update"], cx)
                    }),
                ));
            }
            SetupProblem::NotSignedIn => {
                buttons = buttons.child(button("signin", t("chat.setup.sign_in")).on_click(
                    cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.run_in_terminal(&["auth", "login"], cx)
                    }),
                ));
            }
            SetupProblem::FolderMissing(_) => {
                buttons = buttons.child(button("folder", t("chat.folder.choose")).on_click(
                    cx.listener(|this, _: &ClickEvent, window, cx| this.choose_folder(window, cx)),
                ));
            }
            SetupProblem::NoApiKey | SetupProblem::InvalidApiKey => {
                buttons = buttons.child(
                    button("options", t("chat.setup.open_options"))
                        .on_click(|_, _, cx: &mut App| crate::app::open_options(cx)),
                );
            }
            SetupProblem::SessionGone => {
                buttons = buttons.child(button("newhere", t("chat.history.start_new")).on_click(
                    cx.listener(|this, _: &ClickEvent, window, cx| {
                        this.new_conversation(false, window, cx)
                    }),
                ));
            }
        }
        if *p != SetupProblem::SessionGone {
            buttons = buttons.child(button("again", t("chat.setup.check_again")).on_click(
                cx.listener(|this, _: &ClickEvent, window, cx| this.check_again(window, cx)),
            ));
        }
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(8.))
            .px(px(14.))
            .py(px(12.))
            .rounded(px(10.))
            .border_1()
            .border_color(theme::control_border())
            .bg(theme::surface())
            .child(div().font_weight(FontWeight::SEMIBOLD).child(title))
            .child(markdown::render(&body, &mut markdown::Plain))
            .child(buttons)
            .into_any_element()
    }

    /// Opens a terminal running `claude <args>` in the home folder, so the
    /// user can sign in or update with Claude Code's own screens.
    fn run_in_terminal(&self, args: &[&str], cx: &App) {
        let home = std::env::var_os("USERPROFILE")
            .map(PathBuf::from)
            .unwrap_or_else(|| self.cwd.clone());
        let program = setup::resolve_binary(cx.global::<AppState>().config.claude.path.as_deref())
            .unwrap_or_else(|| PathBuf::from("claude"));
        if let Err(e) = crate::claude::process::open_terminal(&program, args, &home) {
            eprintln!("botcito: could not open a terminal: {e}");
        }
    }

    fn composer(
        &self,
        width: Pixels,
        popover_max: Pixels,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let top_cell = self.composer_top.clone();
        let focused = self.input.focus_handle(cx).is_focused(window);
        let replying = self.is_replying();
        let can_send = !self.input.read(cx).is_empty() && !replying && !self.blocked();
        let input = self.input.clone();
        div()
            .id("composer")
            .absolute()
            .left(px(PAD))
            .bottom(px(PAD))
            .w(width)
            .min_h(px(84.))
            .max_h(px(176.))
            .flex()
            .flex_col()
            .gap(px(6.))
            .px(px(12.))
            .pt(px(10.))
            .pb(px(8.))
            .rounded(px(16.))
            .border_1()
            .border_color(if focused {
                theme::control_border_strong()
            } else {
                theme::control_border()
            })
            .bg(theme::surface())
            .shadow(vec![gpui::BoxShadow {
                color: theme::composer_shadow(),
                offset: point(px(0.), px(1.)),
                blur_radius: px(3.),
                spread_radius: px(0.),
                inset: false,
            }])
            .child(
                div()
                    .id("composer-scroll")
                    .flex_1()
                    .overflow_y_scroll()
                    .child(self.input.clone()),
            )
            .children(
                self.slash_view(cx)
                    .or_else(|| self.menu_view(cx))
                    .map(|pop| {
                        // Always inside the window: as tall as the room above
                        // the composer allows, scrolling when the list is longer.
                        div()
                            .absolute()
                            .left_0()
                            .right_0()
                            .bottom(gpui::relative(1.))
                            .pb(px(6.))
                            .child(
                                div()
                                    .id("popover-scroll")
                                    .max_h(popover_max)
                                    .overflow_y_scroll()
                                    .rounded(px(10.))
                                    .child(pop),
                            )
                    }),
            )
            .child(
                gpui::canvas(
                    move |bounds, _, _| top_cell.set(Some(bounds.top())),
                    |_, _, _, _| {},
                )
                .absolute()
                .size_full(),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .child(self.picker_row(cx))
                    .child(if replying {
                        div()
                            .id("stop")
                            .tab_index(2)
                            .flex_none()
                            .size(px(30.))
                            .rounded(px(8.))
                            .border_1()
                            .border_color(gpui::transparent_black())
                            .focus_visible(|s| s.border_color(theme::ink()))
                            .flex()
                            .items_center()
                            .justify_center()
                            .bg(theme::accent())
                            .cursor(CursorStyle::PointingHand)
                            .hover(|s| s.bg(theme::accent_hover()))
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.stop(cx)))
                            .child(icon("icons/stop.svg", 14., theme::on_accent()))
                            .into_any_element()
                    } else {
                        div()
                            .id("send")
                            .tab_index(2)
                            .flex_none()
                            .size(px(30.))
                            .rounded(px(8.))
                            .border_1()
                            .border_color(gpui::transparent_black())
                            .focus_visible(|s| s.border_color(theme::ink()))
                            .flex()
                            .items_center()
                            .justify_center()
                            .bg(theme::accent())
                            .when(!can_send, |s| s.opacity(0.35))
                            .when(can_send, |s| {
                                s.cursor(CursorStyle::PointingHand)
                                    .hover(|s| s.bg(theme::accent_hover()))
                            })
                            .on_click(move |_, window, cx| {
                                input.update(cx, |i, cx| i.take_and_submit(window, cx))
                            })
                            .child(icon("icons/arrow-up.svg", 16., theme::on_accent()))
                            .into_any_element()
                    }),
            )
    }

    fn edges(
        &self,
        panel: Bounds<Pixels>,
        pet_top: Pixels,
        pet_left: Pixels,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let e = px(EDGE);
        let (x0, y0) = (panel.left(), panel.top());
        let (x1, y1) = (panel.right(), panel.bottom());
        let zones = [
            (
                Edge::Left,
                x0 - e,
                y0 + e,
                e * 2.,
                (y1 - y0) - e * 2.,
                CursorStyle::ResizeLeftRight,
            ),
            (
                Edge::Top,
                x0 + e,
                y0 - e,
                (x1 - x0) - e * 2.,
                e * 2.,
                CursorStyle::ResizeUpDown,
            ),
            (
                Edge::Right,
                x1 - e,
                y0 + e,
                e * 2.,
                (pet_top - y0 - e).max(px(0.)),
                CursorStyle::ResizeLeftRight,
            ),
            (
                Edge::Bottom,
                x0 + e,
                y1 - e,
                (pet_left - x0 - e).max(px(0.)),
                e * 2.,
                CursorStyle::ResizeUpDown,
            ),
            (
                Edge::TopLeft,
                x0 - e,
                y0 - e,
                e * 2.,
                e * 2.,
                CursorStyle::ResizeUpLeftDownRight,
            ),
            (
                Edge::TopRight,
                x1 - e,
                y0 - e,
                e * 2.,
                e * 2.,
                CursorStyle::ResizeUpRightDownLeft,
            ),
            (
                Edge::BottomLeft,
                x0 - e,
                y1 - e,
                e * 2.,
                e * 2.,
                CursorStyle::ResizeUpRightDownLeft,
            ),
        ];
        zones
            .into_iter()
            .map(|(edge, x, y, w, h, cursor)| {
                div()
                    .id(SharedString::from(format!("edge-{edge:?}")))
                    .absolute()
                    .left(x)
                    .top(y)
                    .w(w)
                    .h(h)
                    .cursor(cursor)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _: &MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            this.begin(Gesture::Resize {
                                edge,
                                cursor: platform::cursor_pos(),
                                rect: this.rect,
                            });
                        }),
                    )
                    .into_any_element()
            })
            .collect()
    }
}

/// A width relative to the parent, for `max_w`.
fn relative_px(f: f32) -> gpui::DefiniteLength {
    gpui::relative(f)
}

/// A 26px icon button of the top bar (minimize, close).
fn bar_button(id: &'static str, tab: isize, icon_path: &'static str) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .tab_index(tab)
        .size(px(26.))
        .rounded(px(6.))
        .border_1()
        .border_color(gpui::transparent_black())
        .focus_visible(|s| s.border_color(theme::accent()))
        .flex()
        .items_center()
        .justify_center()
        .cursor(CursorStyle::PointingHand)
        .hover(|s| s.bg(theme::hover()))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(icon(icon_path, 14., theme::muted()))
}

fn text_button(id: SharedString, label: String) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .px(px(10.))
        .py(px(4.))
        .rounded(px(6.))
        .border_1()
        .border_color(theme::control_border())
        .bg(theme::surface())
        .text_size(px(13.))
        .cursor(CursorStyle::PointingHand)
        .hover(|s| s.bg(theme::hover()))
        .focus_visible(|s| s.border_color(theme::accent()))
        .child(label)
}

impl ChatView {
    /// A thin scroll indicator for the conversation, shown only when it overflows.
    fn scroll_thumb(&self, viewport: Pixels) -> Option<AnyElement> {
        let max = self.scroll.max_offset().y;
        if max <= px(1.) || viewport <= px(40.) {
            return None;
        }
        let content = viewport + max;
        let thumb = (viewport * (viewport / content)).max(px(28.));
        let progress = ((-self.scroll.offset().y) / max).clamp(0., 1.);
        let top = px(TOP_BAR) + px(4.) + (viewport - thumb - px(8.)) * progress;
        Some(
            div()
                .absolute()
                .right(px(3.))
                .top(top)
                .w(px(4.))
                .h(thumb)
                .rounded(px(2.))
                .bg(theme::scrollbar())
                .into_any_element(),
        )
    }
}

impl Render for ChatView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::appearance::apply(window, cx);
        let now = Instant::now();
        let f = self.scale_factor;
        let vp: Size<Pixels> = window.viewport_size();
        // The pet window is `pw_p` x `ph_p` physical pixels and draws the sprite at
        // `window_size(scale)` from its top-left corner; reproduce exactly that.
        let (pw_p, ph_p) = self.pet_size();
        let prefs = cx.global::<AppState>().prefs_of(&self.pet);
        let scale = prefs.scale;
        let cell = crate::pet_view::window_size(scale);
        let pet_left = vp.width - px(pw_p as f32 / f);
        let pet_top = vp.height - px(ph_p as f32 / f);
        let sh = px(self.shadow as f32 / f);
        let over = px(self.overhang as f32 / f);
        let panel = Bounds::new(
            point(sh, sh),
            size(vp.width - sh - over, vp.height - sh * 2.),
        );
        let sx = f32::from(cell.width) / CELL_W as f32;
        let sy = f32::from(cell.height) / CELL_H as f32;
        let (bx0, by0, bx1, by1) = self.pet.body;
        let body_left = pet_left + px(bx0 as f32 * sx);
        let body_top = pet_top + px(by0 as f32 * sy);

        // Panel-relative layout.
        let log_bottom = (panel.bottom() - body_top + px(8.)).max(px(PAD));
        let composer_w = (body_left - panel.left() - px(PAD) - px(12.)).max(px(160.));

        let opacity = self.panel_opacity(now);
        if self.transition(now).is_some() || matches!(self.phase, Phase::Opening { .. }) {
            window.request_animation_frame();
        }

        let shadow_on = prefs.shadow;
        let lift = float_lift(self.born, now, prefs.idle_mode);
        let (frame, _) = self.pet_frame(now);

        let count = self.messages.len();
        // Room for popovers: from under the top bar down to the composer.
        let popover_max = self
            .composer_top
            .get()
            .map(|top| top - panel.top() - px(TOP_BAR) - px(16.))
            .unwrap_or(px(240.))
            .max(px(60.));
        self.run_texts.borrow_mut().clear();
        // While the "/" list shows, the input hands Up/Down/Enter/Tab to it.
        let slash = self.slash_query(cx);
        if slash != self.slash_last {
            self.slash_ix = 0;
            self.slash_last = slash.clone();
        }
        let slash_open = slash.is_some();
        self.input.update(cx, |i, _| i.menu_open = slash_open);
        let mut log = div()
            .flex()
            .flex_col()
            .justify_end()
            .min_h_full()
            .gap(px(18.))
            .px(px(PAD))
            .py(px(14.));
        for ix in 0..count {
            let el = {
                let m = &self.messages[ix];
                // Borrow-friendly: render from a snapshot of the message.
                let snap = m.clone();
                self.message(ix, &snap, ix + 1 == count, cx)
            };
            log = log.child(
                div()
                    .w_full()
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                            this.copy_on_right_click(ix, ev.position, cx)
                        }),
                    )
                    .child(el),
            );
        }

        let panel_el = div()
            .absolute()
            .left(panel.left())
            .top(panel.top())
            .w(panel.size.width)
            .h(panel.size.height)
            .opacity(opacity)
            .rounded(px(12.))
            .border_1()
            .border_color(theme::hairline())
            .bg(theme::ground())
            .shadow(vec![gpui::BoxShadow {
                color: theme::shadow(),
                offset: point(px(0.), px(6.)),
                blur_radius: px(sh.into()),
                spread_radius: px(-4.),
                inset: false,
            }])
            .font_family(theme::FONT)
            .text_size(px(14.))
            .line_height(px(21.))
            .text_color(theme::ink())
            .child(self.top_bar(cx))
            .child(
                div()
                    .id("log")
                    .absolute()
                    .top(px(TOP_BAR))
                    .left_0()
                    .right_0()
                    .bottom(log_bottom)
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .child(log),
            )
            .children(self.scroll_thumb(panel.size.height - px(TOP_BAR) - log_bottom))
            .children(self.history_open.then(|| {
                div()
                    .absolute()
                    .top(px(TOP_BAR))
                    .left_0()
                    .right_0()
                    .bottom(log_bottom)
                    .rounded_b(px(12.))
                    .child(self.history_view(cx))
            }))
            .child(self.composer(composer_w, popover_max, window, cx));

        let pet_hit = div()
            .id("chat-pet")
            .absolute()
            .left(body_left)
            .top(body_top)
            .w(px((bx1 - bx0) as f32 * sx))
            .h(px((by1 - by0) as f32 * sy))
            .cursor(CursorStyle::PointingHand)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    let keys = cx.global::<AppState>().config.interaction_keys;
                    let held = platform::modifiers_down();
                    if press_action(Button::Left, held, keys, Place::Chat) == Press::Nothing {
                        // Interactions are for the pet on its own; here the press
                        // must not close the chat.
                        return;
                    }
                    this.begin(Gesture::Pet {
                        cursor: platform::cursor_pos(),
                        rect: this.rect,
                    });
                }),
            );

        let mut root = div()
            .id("chat-root")
            .key_context("ChatWindow")
            .track_focus(&self.focus)
            .on_action(cx.listener(Self::on_escape))
            .on_action(cx.listener(Self::on_copy))
            .on_action(cx.listener(|_, _: &FocusNext, window, cx| window.focus_next(cx)))
            .on_action(cx.listener(|_, _: &FocusPrev, window, cx| window.focus_prev(cx)))
            .relative()
            .size_full()
            .child(panel_el)
            .children(self.sparkles(panel, now));
        if matches!(self.phase, Phase::Open { .. }) && self.gesture.is_none() {
            root = root.children(self.edges(panel, pet_top + px(by0 as f32 * sy), body_left, cx));
        }
        if let Some((at, since)) = self.copied_tip {
            if since.elapsed() < Duration::from_millis(1200) {
                root = root.child(
                    div()
                        .absolute()
                        .left(at.x + px(12.))
                        .top(at.y - px(30.))
                        .px(px(8.))
                        .py(px(3.))
                        .rounded(px(6.))
                        .bg(theme::ink())
                        .text_color(theme::ground())
                        .font_family(theme::FONT)
                        .text_size(px(12.))
                        .child(crate::i18n::t("chat.copied")),
                );
            } else {
                self.copied_tip = None;
            }
        }
        if self.phase == Phase::Minimized {
            // The pet is on the desktop in its own window meanwhile.
            return root;
        }
        root.child(
            sprite(
                &self.pet,
                FrameRef::Cell(frame.0, frame.1),
                cell,
                lift,
                shadow_on,
            )
            .absolute()
            .left(pet_left)
            .top(pet_top),
        )
        .child(pet_hit)
    }
}

#[cfg(test)]
mod placement_tests {
    use super::*;
    use crate::monitors::PetShape;
    use crate::monitors::testing::owner;

    const PET: PetShape = PetShape {
        body: (30, 25, 163, 202),
        size: 0.8,
    };

    fn fit(x: i32, y: i32) -> (Rect, Rect) {
        let pet = owner().pet_rect(&PET, [x, y]);
        (geometry(&owner(), pet, [900., 665.], 1.0).rect, pet)
    }

    #[test]
    fn the_chat_fits_the_monitor_of_the_pet() {
        // With room, the pet keeps its place at the bottom right corner.
        for (x, y) in [(1700, 850), (2800, 1080), (2800, -100)] {
            let (chat, pet) = fit(x, y);
            assert_eq!(
                (chat.x + chat.w, chat.y + chat.h),
                (pet.x + pet.w, pet.y + pet.h)
            );
        }
        // On the portrait monitor it never reaches over to the primary.
        for (x, y) in [(2800, 1080), (2300, 500), (1930, -600)] {
            let (chat, _) = fit(x, y);
            assert!(chat.x >= 1920 && chat.y >= -615, "{chat:?}");
        }
        // Near the left and top edges the chat stays on screen.
        let (chat, _) = fit(5, 5);
        assert_eq!((chat.x, chat.y), (0, 0));
    }

    #[test]
    fn an_unreachable_pet_or_top_bar_is_noticed() {
        let l = owner();
        let body = |x, y| PET.body_at(l.pet_rect(&PET, [x, y]));
        let bar = |x: f32, y: f32| Extent::new(x, y, x + 800., y + 36.);
        assert!(reachable(&l, body(2800, 1080), bar(2000., 400.)));
        // The pet below the screen, or the bar above it.
        assert!(!reachable(&l, body(1000, 1200), bar(200., 500.)));
        assert!(!reachable(&l, body(1000, 500), bar(200., -100.)));
        // The portrait monitor is gone.
        let one = Layout(vec![l.0[0]]);
        assert!(!reachable(&one, body(2800, 1080), bar(2000., 400.)));
    }
}

#[cfg(test)]
mod pet_state_tests {
    use super::*;

    #[test]
    fn dragging_the_pet_is_the_same_gesture_as_the_title_bar() {
        let cursor = (500, 400);
        let rect = Rect {
            x: 10,
            y: 20,
            w: 600,
            h: 700,
        };
        let pet = Gesture::Pet { cursor, rect };
        let title_bar = Gesture::Move { cursor, rect };
        // Up to the threshold it is still a click.
        for c in [(500, 400), (504, 396), (496, 404)] {
            assert_eq!(pet.past_click(c), pet);
        }
        // Past it, in any direction, it is a plain move from the same origin:
        // nothing in it changes what the pet shows.
        for c in [(505, 400), (495, 400), (500, 405), (500, 395)] {
            assert_eq!(pet.past_click(c), title_bar);
        }
        assert_eq!(title_bar.past_click((900, 900)), title_bar);
    }

    #[test]
    fn chat_pet_state_follows_typing_claude_and_idle() {
        // Nothing going on, or a card waiting for an answer: idle.
        assert_eq!(chat_anim(false, false, 0), Anim::Rest);
        assert_eq!(chat_anim(false, true, 1), Anim::Rest);
        // Claude thinking or writing: running row.
        assert_eq!(chat_anim(false, true, 0), Anim::Working);
        // The user writing (until the ending has played): over the rest.
        assert_eq!(chat_anim(true, false, 0), Anim::Review);
        assert_eq!(chat_anim(true, true, 0), Anim::Review);
        assert_eq!(chat_anim(true, true, 1), Anim::Review);
        assert_eq!(TYPING_REVIEW_HOLD, Duration::from_secs(3));
    }
}
