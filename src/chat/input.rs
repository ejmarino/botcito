//! Multi-line text field with soft wrapping, selection, clipboard and IME,
//! adapted from gpui's `input` example. Enter submits; Shift+Enter breaks the line.

use super::{textnav, theme};
use gpui::{
    App, AvailableSpace, Bounds, ClipboardItem, Context, CursorStyle, ElementId,
    ElementInputHandler, Entity, EntityInputHandler, EventEmitter, FocusHandle, Focusable,
    GlobalElementId, KeyBinding, LayoutId, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, PaintQuad, Pixels, Point, SharedString, Style, TextRun, UTF16Selection,
    UnderlineStyle, Window, WrappedLine, actions, div, fill, point, prelude::*, px, relative, size,
};
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation as _;

actions!(
    chat_input,
    [
        Backspace,
        Delete,
        Left,
        Right,
        Up,
        Down,
        SelectLeft,
        SelectRight,
        SelectUp,
        SelectDown,
        SelectAll,
        Home,
        End,
        Paste,
        Cut,
        Copy,
        Submit,
        Newline,
        MenuTab,
        SelectHome,
        SelectEnd,
        WordLeft,
        WordRight,
        SelectWordLeft,
        SelectWordRight,
        PageUp,
        PageDown,
        SelectPageUp,
        SelectPageDown,
        DocStart,
        DocEnd,
        SelectDocStart,
        SelectDocEnd,
        DeleteWordLeft,
        DeleteWordRight,
    ]
);

/// Lines moved by PageUp / PageDown (about what the input shows at most).
const PAGE_LINES: f32 = 6.;

const CONTEXT: &str = "ChatInput";
pub const LINE_HEIGHT: f32 = 21.;
pub const FONT_SIZE: f32 = 14.;

pub fn bind_keys(cx: &mut App) {
    let c = Some(CONTEXT);
    cx.bind_keys([
        KeyBinding::new("backspace", Backspace, c),
        KeyBinding::new("delete", Delete, c),
        KeyBinding::new("left", Left, c),
        KeyBinding::new("right", Right, c),
        KeyBinding::new("up", Up, c),
        KeyBinding::new("down", Down, c),
        KeyBinding::new("shift-left", SelectLeft, c),
        KeyBinding::new("shift-right", SelectRight, c),
        KeyBinding::new("shift-up", SelectUp, c),
        KeyBinding::new("shift-down", SelectDown, c),
        KeyBinding::new("ctrl-a", SelectAll, c),
        KeyBinding::new("ctrl-v", Paste, c),
        KeyBinding::new("shift-insert", Paste, c),
        KeyBinding::new("ctrl-c", Copy, c),
        KeyBinding::new("ctrl-x", Cut, c),
        KeyBinding::new("shift-delete", Cut, c),
        KeyBinding::new("ctrl-insert", Copy, c),
        KeyBinding::new("home", Home, c),
        KeyBinding::new("end", End, c),
        KeyBinding::new("enter", Submit, c),
        KeyBinding::new("shift-enter", Newline, c),
        KeyBinding::new("tab", MenuTab, c),
        // The usual Windows text box keys.
        KeyBinding::new("shift-home", SelectHome, c),
        KeyBinding::new("shift-end", SelectEnd, c),
        KeyBinding::new("ctrl-left", WordLeft, c),
        KeyBinding::new("ctrl-right", WordRight, c),
        KeyBinding::new("ctrl-shift-left", SelectWordLeft, c),
        KeyBinding::new("ctrl-shift-right", SelectWordRight, c),
        KeyBinding::new("pageup", PageUp, c),
        KeyBinding::new("pagedown", PageDown, c),
        KeyBinding::new("shift-pageup", SelectPageUp, c),
        KeyBinding::new("shift-pagedown", SelectPageDown, c),
        KeyBinding::new("ctrl-home", DocStart, c),
        KeyBinding::new("ctrl-end", DocEnd, c),
        KeyBinding::new("ctrl-shift-home", SelectDocStart, c),
        KeyBinding::new("ctrl-shift-end", SelectDocEnd, c),
        KeyBinding::new("ctrl-backspace", DeleteWordLeft, c),
        KeyBinding::new("ctrl-delete", DeleteWordRight, c),
    ]);
}

pub enum InputEvent {
    Submit(String),
    /// The user changed the text (typing, deleting, pasting, cutting).
    Edited,
    /// Keys taken while a suggestion menu is open (see `TextInput::menu_open`).
    Menu(MenuKey),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MenuKey {
    Up,
    Down,
    /// Enter or Tab.
    Pick,
}

/// One shaped paragraph (text between newlines) and where it sits.
struct Para {
    start: usize,
    y: Pixels,
    line: WrappedLine,
}

pub struct TextInput {
    focus_handle: FocusHandle,
    content: String,
    placeholder: SharedString,
    selected_range: Range<usize>,
    selection_reversed: bool,
    marked_range: Option<Range<usize>>,
    paras: Vec<Para>,
    last_bounds: Option<Bounds<Pixels>>,
    is_selecting: bool,
    /// Set by the owner while a suggestion menu is shown: Up, Down, Enter and
    /// Tab then go to the menu instead of the text.
    pub menu_open: bool,
    /// Enter adds a line break instead of submitting (Options text fields).
    pub enter_is_newline: bool,
}

impl EventEmitter<InputEvent> for TextInput {}

impl TextInput {
    pub fn new(placeholder: impl Into<SharedString>, cx: &mut Context<Self>) -> Self {
        Self {
            focus_handle: cx.focus_handle().tab_index(1).tab_stop(true),
            content: String::new(),
            placeholder: placeholder.into(),
            selected_range: 0..0,
            selection_reversed: false,
            marked_range: None,
            paras: Vec::new(),
            last_bounds: None,
            is_selecting: false,
            menu_open: false,
            enter_is_newline: false,
        }
    }

    pub fn text(&self) -> &str {
        &self.content
    }

    /// Replaces the whole text and puts the cursor at the end.
    pub fn set_text(&mut self, text: String, window: &mut Window, cx: &mut Context<Self>) {
        self.content = text;
        let end = self.content.len();
        self.selected_range = end..end;
        self.selection_reversed = false;
        self.marked_range = None;
        window.notify_text_input_changed(&self.focus_handle);
        cx.notify();
    }

    fn menu_tab(&mut self, _: &MenuTab, _: &mut Window, cx: &mut Context<Self>) {
        if self.menu_open {
            cx.emit(InputEvent::Menu(MenuKey::Pick));
        } else {
            // Not ours: let Tab move the focus as usual.
            cx.propagate();
        }
    }

    pub fn is_empty(&self) -> bool {
        self.content.trim().is_empty()
    }

    fn submit(&mut self, _: &Submit, window: &mut Window, cx: &mut Context<Self>) {
        if self.enter_is_newline {
            self.replace_text_in_range(
                None, "
", window, cx,
            );
            return;
        }
        if self.menu_open && self.marked_range.is_none() {
            cx.emit(InputEvent::Menu(MenuKey::Pick));
            return;
        }
        if self.marked_range.is_some() || self.is_empty() {
            return;
        }
        let text = std::mem::take(&mut self.content).trim().to_string();
        self.selected_range = 0..0;
        self.selection_reversed = false;
        window.notify_text_input_changed(&self.focus_handle);
        cx.emit(InputEvent::Submit(text));
        cx.notify();
    }

    /// Takes the text out as if Enter had been pressed (for the Send button).
    pub fn take_and_submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.submit(&Submit, window, cx);
    }

    fn newline(&mut self, _: &Newline, window: &mut Window, cx: &mut Context<Self>) {
        self.replace_text_in_range(None, "\n", window, cx);
    }

    fn left(&mut self, _: &Left, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            self.move_to(self.previous_boundary(self.cursor_offset()), window, cx);
        } else {
            self.move_to(self.selected_range.start, window, cx)
        }
    }

    fn right(&mut self, _: &Right, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            self.move_to(self.next_boundary(self.selected_range.end), window, cx);
        } else {
            self.move_to(self.selected_range.end, window, cx)
        }
    }

    fn up(&mut self, _: &Up, window: &mut Window, cx: &mut Context<Self>) {
        if self.menu_open {
            cx.emit(InputEvent::Menu(MenuKey::Up));
            return;
        }
        let to = self.vertical(self.cursor_offset(), -1.);
        self.move_to(to, window, cx);
    }

    fn down(&mut self, _: &Down, window: &mut Window, cx: &mut Context<Self>) {
        if self.menu_open {
            cx.emit(InputEvent::Menu(MenuKey::Down));
            return;
        }
        let to = self.vertical(self.cursor_offset(), 1.);
        self.move_to(to, window, cx);
    }

    fn select_left(&mut self, _: &SelectLeft, window: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.previous_boundary(self.cursor_offset()), window, cx);
    }

    fn select_right(&mut self, _: &SelectRight, window: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.next_boundary(self.cursor_offset()), window, cx);
    }

    fn select_up(&mut self, _: &SelectUp, window: &mut Window, cx: &mut Context<Self>) {
        let to = self.vertical(self.cursor_offset(), -1.);
        self.select_to(to, window, cx);
    }

    fn select_down(&mut self, _: &SelectDown, window: &mut Window, cx: &mut Context<Self>) {
        let to = self.vertical(self.cursor_offset(), 1.);
        self.select_to(to, window, cx);
    }

    fn select_all(&mut self, _: &SelectAll, window: &mut Window, cx: &mut Context<Self>) {
        self.move_to(0, window, cx);
        self.select_to(self.content.len(), window, cx)
    }

    /// Start and end of the visual (wrapped) line holding `offset`; the
    /// unwrapped line when there is no layout yet.
    fn line_bounds(&self, offset: usize) -> (usize, usize) {
        let logical = (
            textnav::line_start(&self.content, offset),
            textnav::line_end(&self.content, offset),
        );
        let Some(p) = self.position_for(offset) else {
            return logical;
        };
        let y = p.y + px(LINE_HEIGHT / 2.);
        let start = self.index_at(point(px(0.), y)).max(logical.0);
        let end = self.index_at(point(px(100_000.), y)).min(logical.1);
        if start <= offset && offset <= end {
            (start, end)
        } else {
            logical
        }
    }

    fn home(&mut self, _: &Home, window: &mut Window, cx: &mut Context<Self>) {
        let (start, _) = self.line_bounds(self.cursor_offset());
        self.move_to(start, window, cx);
    }

    fn end(&mut self, _: &End, window: &mut Window, cx: &mut Context<Self>) {
        let (_, end) = self.line_bounds(self.cursor_offset());
        self.move_to(end, window, cx);
    }

    fn select_home(&mut self, _: &SelectHome, window: &mut Window, cx: &mut Context<Self>) {
        let (start, _) = self.line_bounds(self.cursor_offset());
        self.select_to(start, window, cx);
    }

    fn select_end(&mut self, _: &SelectEnd, window: &mut Window, cx: &mut Context<Self>) {
        let (_, end) = self.line_bounds(self.cursor_offset());
        self.select_to(end, window, cx);
    }

    fn word_left(&mut self, _: &WordLeft, window: &mut Window, cx: &mut Context<Self>) {
        let to = textnav::word_left(&self.content, self.cursor_offset());
        self.move_to(to, window, cx);
    }

    fn word_right(&mut self, _: &WordRight, window: &mut Window, cx: &mut Context<Self>) {
        let to = textnav::word_right(&self.content, self.cursor_offset());
        self.move_to(to, window, cx);
    }

    fn select_word_left(
        &mut self,
        _: &SelectWordLeft,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let to = textnav::word_left(&self.content, self.cursor_offset());
        self.select_to(to, window, cx);
    }

    fn select_word_right(
        &mut self,
        _: &SelectWordRight,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let to = textnav::word_right(&self.content, self.cursor_offset());
        self.select_to(to, window, cx);
    }

    fn page_up(&mut self, _: &PageUp, window: &mut Window, cx: &mut Context<Self>) {
        let to = self.vertical(self.cursor_offset(), -PAGE_LINES);
        self.move_to(to, window, cx);
    }

    fn page_down(&mut self, _: &PageDown, window: &mut Window, cx: &mut Context<Self>) {
        let to = self.vertical(self.cursor_offset(), PAGE_LINES);
        self.move_to(to, window, cx);
    }

    fn select_page_up(&mut self, _: &SelectPageUp, window: &mut Window, cx: &mut Context<Self>) {
        let to = self.vertical(self.cursor_offset(), -PAGE_LINES);
        self.select_to(to, window, cx);
    }

    fn select_page_down(
        &mut self,
        _: &SelectPageDown,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let to = self.vertical(self.cursor_offset(), PAGE_LINES);
        self.select_to(to, window, cx);
    }

    fn doc_start(&mut self, _: &DocStart, window: &mut Window, cx: &mut Context<Self>) {
        self.move_to(0, window, cx);
    }

    fn doc_end(&mut self, _: &DocEnd, window: &mut Window, cx: &mut Context<Self>) {
        self.move_to(self.content.len(), window, cx);
    }

    fn select_doc_start(
        &mut self,
        _: &SelectDocStart,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.select_to(0, window, cx);
    }

    fn select_doc_end(&mut self, _: &SelectDocEnd, window: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.content.len(), window, cx);
    }

    /// Ctrl+Backspace: delete the selection, or back to the start of the word.
    fn delete_word_left(
        &mut self,
        _: &DeleteWordLeft,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.selected_range.is_empty() {
            let to = textnav::word_left(&self.content, self.cursor_offset());
            if to == self.cursor_offset() {
                return;
            }
            self.select_to(to, window, cx);
        }
        self.replace_text_in_range(None, "", window, cx)
    }

    /// Ctrl+Delete: delete the selection, or up to the start of the next word.
    fn delete_word_right(
        &mut self,
        _: &DeleteWordRight,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.selected_range.is_empty() {
            let to = textnav::word_right(&self.content, self.cursor_offset());
            if to == self.cursor_offset() {
                return;
            }
            self.select_to(to, window, cx);
        }
        self.replace_text_in_range(None, "", window, cx)
    }

    fn backspace(&mut self, _: &Backspace, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            let prev = self.previous_boundary(self.cursor_offset());
            if self.cursor_offset() == prev {
                return;
            }
            self.select_to(prev, window, cx)
        }
        self.replace_text_in_range(None, "", window, cx)
    }

    fn delete(&mut self, _: &Delete, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            let next = self.next_boundary(self.cursor_offset());
            if self.cursor_offset() == next {
                return;
            }
            self.select_to(next, window, cx)
        }
        self.replace_text_in_range(None, "", window, cx)
    }

    fn on_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.is_selecting = true;
        window.focus(&self.focus_handle, cx);
        let index = self.index_for_position(event.position);
        if event.modifiers.shift {
            self.select_to(index, window, cx);
        } else {
            self.move_to(index, window, cx)
        }
    }

    fn on_mouse_up(&mut self, _: &MouseUpEvent, _window: &mut Window, _: &mut Context<Self>) {
        self.is_selecting = false;
    }

    fn on_mouse_move(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_selecting {
            self.select_to(self.index_for_position(event.position), window, cx);
        }
    }

    fn paste(&mut self, _: &Paste, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            self.replace_text_in_range(None, &text.replace("\r\n", "\n"), window, cx);
        }
    }

    fn copy(&mut self, _: &Copy, _: &mut Window, cx: &mut Context<Self>) {
        if !self.selected_range.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(
                self.content[self.selected_range.clone()].to_string(),
            ));
        }
    }

    fn cut(&mut self, _: &Cut, window: &mut Window, cx: &mut Context<Self>) {
        if !self.selected_range.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(
                self.content[self.selected_range.clone()].to_string(),
            ));
            self.replace_text_in_range(None, "", window, cx)
        }
    }

    fn move_to(&mut self, offset: usize, window: &Window, cx: &mut Context<Self>) {
        self.selected_range = offset..offset;
        self.selection_reversed = false;
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify()
    }

    fn cursor_offset(&self) -> usize {
        if self.selection_reversed {
            self.selected_range.start
        } else {
            self.selected_range.end
        }
    }

    fn select_to(&mut self, offset: usize, window: &Window, cx: &mut Context<Self>) {
        if self.selection_reversed {
            self.selected_range.start = offset
        } else {
            self.selected_range.end = offset
        };
        if self.selected_range.end < self.selected_range.start {
            self.selection_reversed = !self.selection_reversed;
            self.selected_range = self.selected_range.end..self.selected_range.start;
        }
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify()
    }

    /// Position (relative to the text origin) of a byte offset.
    fn position_for(&self, offset: usize) -> Option<Point<Pixels>> {
        let lh = px(LINE_HEIGHT);
        let para = self
            .paras
            .iter()
            .rev()
            .find(|p| p.start <= offset && offset <= p.start + p.line.len())?;
        let p = para.line.position_for_index(offset - para.start, lh)?;
        Some(point(p.x, p.y + para.y))
    }

    /// Byte offset closest to a position relative to the text origin.
    fn index_at(&self, pos: Point<Pixels>) -> usize {
        let lh = px(LINE_HEIGHT);
        if self.paras.is_empty() || pos.y < px(0.) {
            return 0;
        }
        let para = self
            .paras
            .iter()
            .rev()
            .find(|p| p.y <= pos.y)
            .unwrap_or(&self.paras[0]);
        let local = point(pos.x.max(px(0.)), pos.y - para.y);
        let i = match para.line.closest_index_for_position(local, lh) {
            Ok(i) | Err(i) => i,
        };
        (para.start + i).min(self.content.len())
    }

    fn index_for_position(&self, position: Point<Pixels>) -> usize {
        match self.last_bounds {
            Some(b) => self.index_at(point(position.x - b.left(), position.y - b.top())),
            None => 0,
        }
    }

    fn vertical(&self, offset: usize, dir: f32) -> usize {
        let Some(p) = self.position_for(offset) else {
            return offset;
        };
        let target = point(p.x, p.y + px(LINE_HEIGHT * dir + LINE_HEIGHT / 2.));
        if target.y < px(0.) {
            return 0;
        }
        let bottom = self
            .paras
            .last()
            .map(|p| p.y + p.line.size(px(LINE_HEIGHT)).height)
            .unwrap_or(px(0.));
        if target.y >= bottom {
            return self.content.len();
        }
        self.index_at(target)
    }

    fn offset_from_utf16(&self, offset: usize) -> usize {
        let mut utf8_offset = 0;
        let mut utf16_count = 0;
        for ch in self.content.chars() {
            if utf16_count >= offset {
                break;
            }
            utf16_count += ch.len_utf16();
            utf8_offset += ch.len_utf8();
        }
        utf8_offset
    }

    fn offset_to_utf16(&self, offset: usize) -> usize {
        let mut utf16_offset = 0;
        let mut utf8_count = 0;
        for ch in self.content.chars() {
            if utf8_count >= offset {
                break;
            }
            utf8_count += ch.len_utf8();
            utf16_offset += ch.len_utf16();
        }
        utf16_offset
    }

    fn range_to_utf16(&self, range: &Range<usize>) -> Range<usize> {
        self.offset_to_utf16(range.start)..self.offset_to_utf16(range.end)
    }

    fn range_from_utf16(&self, range_utf16: &Range<usize>) -> Range<usize> {
        self.offset_from_utf16(range_utf16.start)..self.offset_from_utf16(range_utf16.end)
    }

    fn previous_boundary(&self, offset: usize) -> usize {
        self.content
            .grapheme_indices(true)
            .rev()
            .find_map(|(idx, _)| (idx < offset).then_some(idx))
            .unwrap_or(0)
    }

    fn next_boundary(&self, offset: usize) -> usize {
        self.content
            .grapheme_indices(true)
            .find_map(|(idx, _)| (idx > offset).then_some(idx))
            .unwrap_or(self.content.len())
    }
}

impl EntityInputHandler for TextInput {
    fn text_for_range(
        &mut self,
        range_utf16: Range<usize>,
        actual_range: &mut Option<Range<usize>>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<String> {
        let range = self.range_from_utf16(&range_utf16);
        actual_range.replace(self.range_to_utf16(&range));
        Some(self.content[range].to_string())
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.range_to_utf16(&self.selected_range),
            reversed: self.selection_reversed,
        })
    }

    fn set_selected_text_range(
        &mut self,
        range_utf16: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.selected_range = self.range_from_utf16(&range_utf16);
        self.selection_reversed = false;
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }

    fn text_length_utf16(
        &mut self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        Some(self.content.encode_utf16().count())
    }

    fn marked_text_range(
        &self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Range<usize>> {
        self.marked_range
            .as_ref()
            .map(|range| self.range_to_utf16(range))
    }

    fn unmark_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.marked_range = None;
        window.notify_text_input_changed(&self.focus_handle);
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range_utf16
            .as_ref()
            .map(|range_utf16| self.range_from_utf16(range_utf16))
            .or(self.marked_range.clone())
            .unwrap_or(self.selected_range.clone());
        self.content =
            self.content[0..range.start].to_owned() + new_text + &self.content[range.end..];
        self.selected_range = range.start + new_text.len()..range.start + new_text.len();
        self.selection_reversed = false;
        self.marked_range.take();
        window.notify_text_input_changed(&self.focus_handle);
        cx.emit(InputEvent::Edited);
        cx.notify();
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        new_selected_range_utf16: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range_utf16
            .as_ref()
            .map(|range_utf16| self.range_from_utf16(range_utf16))
            .or(self.marked_range.clone())
            .unwrap_or(self.selected_range.clone());
        self.content =
            self.content[0..range.start].to_owned() + new_text + &self.content[range.end..];
        self.marked_range =
            (!new_text.is_empty()).then(|| range.start..range.start + new_text.len());
        cx.emit(InputEvent::Edited);
        let insertion_start_utf16 = self.offset_to_utf16(range.start);
        let inserted_length_utf16 = new_text.encode_utf16().count();
        self.selected_range = new_selected_range_utf16
            .map(|selected| {
                self.range_from_utf16(
                    &(insertion_start_utf16 + selected.start.min(inserted_length_utf16)
                        ..insertion_start_utf16 + selected.end.min(inserted_length_utf16)),
                )
            })
            .unwrap_or_else(|| range.start + new_text.len()..range.start + new_text.len());
        self.selection_reversed = false;
        window.notify_text_input_changed(&self.focus_handle);
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        bounds: Bounds<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let range = self.range_from_utf16(&range_utf16);
        let a = self.position_for(range.start)?;
        let b = self.position_for(range.end).unwrap_or(a);
        Some(Bounds::from_corners(
            point(bounds.left() + a.x, bounds.top() + a.y),
            point(
                bounds.left() + b.x.max(a.x),
                bounds.top() + b.y + px(LINE_HEIGHT),
            ),
        ))
    }

    fn character_index_for_point(
        &mut self,
        point: Point<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        let b = self.last_bounds?;
        let i = self.index_at(gpui::point(point.x - b.left(), point.y - b.top()));
        Some(self.offset_to_utf16(i))
    }
}

/// Shapes `text` into paragraphs wrapped at `width`.
fn shape(
    text: &str,
    runs_for: impl Fn(usize, usize) -> Vec<TextRun>,
    width: Pixels,
    window: &mut Window,
) -> Vec<Para> {
    let lh = px(LINE_HEIGHT);
    let mut out = Vec::new();
    let mut start = 0;
    let mut y = px(0.);
    for piece in text.split('\n') {
        let runs = runs_for(start, piece.len());
        let lines = window
            .text_system()
            .shape_text(
                SharedString::from(piece.to_string()),
                px(FONT_SIZE),
                &runs,
                Some(width),
                None,
            )
            .unwrap_or_default();
        for line in lines {
            let h = line.size(lh).height.max(lh);
            out.push(Para { start, y, line });
            y += h;
        }
        start += piece.len() + 1;
    }
    out
}

struct TextElement {
    input: Entity<TextInput>,
}

struct PrepaintState {
    paras: Vec<Para>,
    cursor: Option<PaintQuad>,
    selections: Vec<PaintQuad>,
    placeholder: bool,
}

impl Element for TextElement {
    type RequestLayoutState = ();
    type PrepaintState = PrepaintState;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        let input = self.input.read(cx);
        let text = if input.content.is_empty() {
            input.placeholder.to_string()
        } else {
            input.content.clone()
        };
        let font = window.text_style().font();
        let layout = window.request_measured_layout(style, move |known, available, window, _cx| {
            let width = known.width.unwrap_or(match available.width {
                AvailableSpace::Definite(w) => w,
                _ => px(10_000.),
            });
            let run = |_: usize, len: usize| {
                vec![TextRun {
                    len,
                    font: font.clone(),
                    color: theme::ink(),
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                }]
            };
            let paras = shape(&text, run, width, window);
            let h = paras
                .last()
                .map(|p| p.y + p.line.size(px(LINE_HEIGHT)).height.max(px(LINE_HEIGHT)))
                .unwrap_or(px(LINE_HEIGHT));
            size(width, h)
        });
        (layout, ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let input = self.input.read(cx);
        let placeholder = input.content.is_empty();
        let text = if placeholder {
            input.placeholder.to_string()
        } else {
            input.content.clone()
        };
        let font = window.text_style().font();
        let color = if placeholder {
            theme::placeholder()
        } else {
            theme::ink()
        };
        let marked = input.marked_range.clone();
        let runs_for = |start: usize, len: usize| -> Vec<TextRun> {
            let base = TextRun {
                len,
                font: font.clone(),
                color,
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            let Some(m) = marked.as_ref() else {
                return vec![base];
            };
            let (a, b) = (
                m.start.clamp(start, start + len),
                m.end.clamp(start, start + len),
            );
            [
                (a - start, None),
                (
                    b - a,
                    Some(UnderlineStyle {
                        color: Some(color),
                        thickness: px(1.),
                        wavy: false,
                    }),
                ),
                (start + len - b, None),
            ]
            .into_iter()
            .filter(|(l, _)| *l > 0)
            .map(|(l, underline)| TextRun {
                len: l,
                underline,
                ..base.clone()
            })
            .collect()
        };
        let paras = shape(&text, runs_for, bounds.size.width, window);

        // Measure with the fresh layout (placeholder text never has a caret inside).
        let input = self.input.read(cx);
        let tmp = TextInput {
            focus_handle: input.focus_handle.clone(),
            content: if placeholder {
                String::new()
            } else {
                text.clone()
            },
            placeholder: input.placeholder.clone(),
            selected_range: input.selected_range.clone(),
            selection_reversed: input.selection_reversed,
            marked_range: None,
            paras,
            last_bounds: None,
            is_selecting: false,
            menu_open: false,
            enter_is_newline: false,
        };
        let lh = px(LINE_HEIGHT);
        let at = |p: Point<Pixels>| point(bounds.left() + p.x, bounds.top() + p.y);
        let range = tmp.selected_range.clone();
        let mut selections = Vec::new();
        let mut cursor = None;
        if range.is_empty() {
            let p = if placeholder {
                Some(point(px(0.), px(0.)))
            } else {
                tmp.position_for(tmp.cursor_offset())
            };
            if let Some(p) = p {
                cursor = Some(fill(Bounds::new(at(p), size(px(1.5), lh)), theme::accent()));
            }
        } else if let (Some(a), Some(b)) =
            (tmp.position_for(range.start), tmp.position_for(range.end))
        {
            let right = bounds.size.width;
            let mut y = a.y;
            while y <= b.y {
                let x0 = if y == a.y { a.x } else { px(0.) };
                let x1 = if y == b.y { b.x } else { right };
                if x1 > x0 {
                    selections.push(fill(
                        Bounds::from_corners(at(point(x0, y)), at(point(x1, y + lh))),
                        theme::selection(),
                    ));
                }
                y += lh;
            }
        }
        PrepaintState {
            paras: tmp.paras,
            cursor,
            selections,
            placeholder,
        }
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let focus_handle = self.input.read(cx).focus_handle.clone();
        window.handle_input(
            &focus_handle,
            ElementInputHandler::new(bounds, self.input.clone()),
            cx,
        );
        for s in prepaint.selections.drain(..) {
            window.paint_quad(s);
        }
        let lh = px(LINE_HEIGHT);
        for para in &prepaint.paras {
            let origin = point(bounds.left(), bounds.top() + para.y);
            let _ = para
                .line
                .paint(origin, lh, gpui::TextAlign::Left, None, window, cx);
        }
        if focus_handle.is_focused(window)
            && let Some(cursor) = prepaint.cursor.take()
        {
            window.paint_quad(cursor);
        }
        let paras = std::mem::take(&mut prepaint.paras);
        let placeholder = prepaint.placeholder;
        self.input.update(cx, |input, _| {
            input.paras = if placeholder { Vec::new() } else { paras };
            input.last_bounds = Some(bounds);
        });
    }
}

impl Render for TextInput {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("chat-input")
            .key_context(CONTEXT)
            .track_focus(&self.focus_handle(cx))
            .cursor(CursorStyle::IBeam)
            .on_action(cx.listener(Self::backspace))
            .on_action(cx.listener(Self::delete))
            .on_action(cx.listener(Self::left))
            .on_action(cx.listener(Self::right))
            .on_action(cx.listener(Self::up))
            .on_action(cx.listener(Self::down))
            .on_action(cx.listener(Self::select_left))
            .on_action(cx.listener(Self::select_right))
            .on_action(cx.listener(Self::select_up))
            .on_action(cx.listener(Self::select_down))
            .on_action(cx.listener(Self::select_all))
            .on_action(cx.listener(Self::home))
            .on_action(cx.listener(Self::end))
            .on_action(cx.listener(Self::select_home))
            .on_action(cx.listener(Self::select_end))
            .on_action(cx.listener(Self::word_left))
            .on_action(cx.listener(Self::word_right))
            .on_action(cx.listener(Self::select_word_left))
            .on_action(cx.listener(Self::select_word_right))
            .on_action(cx.listener(Self::page_up))
            .on_action(cx.listener(Self::page_down))
            .on_action(cx.listener(Self::select_page_up))
            .on_action(cx.listener(Self::select_page_down))
            .on_action(cx.listener(Self::doc_start))
            .on_action(cx.listener(Self::doc_end))
            .on_action(cx.listener(Self::select_doc_start))
            .on_action(cx.listener(Self::select_doc_end))
            .on_action(cx.listener(Self::delete_word_left))
            .on_action(cx.listener(Self::delete_word_right))
            .on_action(cx.listener(Self::paste))
            .on_action(cx.listener(Self::cut))
            .on_action(cx.listener(Self::copy))
            .on_action(cx.listener(Self::submit))
            .on_action(cx.listener(Self::menu_tab))
            .on_action(cx.listener(Self::newline))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .w_full()
            .text_size(px(FONT_SIZE))
            .line_height(px(LINE_HEIGHT))
            .text_color(theme::ink())
            .child(TextElement { input: cx.entity() })
    }
}

impl Focusable for TextInput {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}
