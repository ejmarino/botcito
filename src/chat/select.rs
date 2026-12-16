//! Selectable message text. gpui 0.3 has no selectable text element, so each
//! run of text (a paragraph, list item, table cell, code block...) is a
//! `StyledText` whose layout turns mouse positions into byte offsets. A
//! selection goes from an anchor to a head, each a (run, offset) point, so
//! it can span several runs and several messages. Runs are ordered by their
//! key, which follows the reading order of the conversation.

use super::ChatView;
use super::markdown::Selector;
use super::theme;
use gpui::{
    AnyElement, ClipboardItem, CursorStyle, Entity, HighlightStyle, InteractiveElement,
    IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, StyledText, div, px, svg,
};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::ops::Range;
use std::rc::Rc;

/// (message index, piece index, run index within the piece)
pub type SelKey = (usize, usize, usize);
/// A point in the conversation's text: a run and a byte offset in it.
pub type SelPoint = (SelKey, usize);

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Selection {
    pub anchor: SelPoint,
    pub head: SelPoint,
}

impl Selection {
    fn ordered(&self) -> (SelPoint, SelPoint) {
        if self.anchor <= self.head {
            (self.anchor, self.head)
        } else {
            (self.head, self.anchor)
        }
    }

    /// The selected byte range inside run `key` of length `len`, if any.
    pub fn range_in(&self, key: SelKey, len: usize) -> Option<Range<usize>> {
        let ((sk, si), (ek, ei)) = self.ordered();
        if key < sk || key > ek {
            return None;
        }
        let start = if key == sk { si.min(len) } else { 0 };
        let end = if key == ek { ei.min(len) } else { len };
        (start < end).then_some(start..end)
    }

    /// The selected text, runs joined with line breaks.
    pub fn text(&self, runs: &BTreeMap<SelKey, SharedString>) -> String {
        let mut parts = Vec::new();
        for (key, text) in runs {
            if let Some(r) = self.range_in(*key, text.len())
                && let Some(t) = text.get(r)
            {
                parts.push(t);
            }
        }
        parts.join("\n")
    }
}

/// Text of every run drawn in the last frame, by key.
pub type RunTexts = Rc<RefCell<BTreeMap<SelKey, SharedString>>>;

/// Adds `style` over `sel` to sorted, non-overlapping `highlights`, keeping
/// them sorted and non-overlapping (what `StyledText` expects).
pub fn overlay(
    text_len: usize,
    highlights: Vec<(Range<usize>, HighlightStyle)>,
    sel: Range<usize>,
    style: HighlightStyle,
) -> Vec<(Range<usize>, HighlightStyle)> {
    if sel.is_empty() {
        return highlights;
    }
    let mut cuts = vec![0, text_len, sel.start, sel.end];
    for (r, _) in &highlights {
        cuts.push(r.start);
        cuts.push(r.end);
    }
    cuts.sort_unstable();
    cuts.dedup();
    let mut out: Vec<(Range<usize>, HighlightStyle)> = Vec::new();
    for w in cuts.windows(2) {
        let piece = w[0]..w[1];
        if piece.is_empty() || piece.end > text_len {
            continue;
        }
        let base = highlights
            .iter()
            .find(|(r, _)| r.start <= piece.start && piece.end <= r.end)
            .map(|(_, h)| *h);
        let in_sel = sel.start <= piece.start && piece.end <= sel.end;
        let h = match (base, in_sel) {
            (Some(b), true) => Some(b.highlight(style)),
            (Some(b), false) => Some(b),
            (None, true) => Some(style),
            (None, false) => None,
        };
        if let Some(h) = h {
            out.push((piece, h));
        }
    }
    out
}

/// Builds the selectable runs of one message piece.
pub struct Runs<'a> {
    pub view: Entity<ChatView>,
    pub msg: usize,
    pub piece: usize,
    pub next: usize,
    pub selection: Option<&'a Selection>,
    pub texts: RunTexts,
}

impl Runs<'_> {
    fn key(&mut self) -> SelKey {
        let k = (self.msg, self.piece, self.next);
        self.next += 1;
        k
    }

    fn styled(
        &self,
        key: SelKey,
        text: &SharedString,
        highlights: Vec<(Range<usize>, HighlightStyle)>,
    ) -> StyledText {
        self.texts.borrow_mut().insert(key, text.clone());
        let highlights = match self.selection.and_then(|s| s.range_in(key, text.len())) {
            Some(r) => overlay(
                text.len(),
                highlights,
                r,
                HighlightStyle {
                    background_color: Some(theme::selection()),
                    ..Default::default()
                },
            ),
            None => highlights,
        };
        StyledText::new(text.clone()).with_highlights(highlights)
    }

    fn selectable(&self, key: SelKey, styled: StyledText) -> AnyElement {
        let layout = styled.layout().clone();
        let layout2 = layout.clone();
        let view = self.view.clone();
        let view2 = self.view.clone();
        div()
            .cursor(CursorStyle::IBeam)
            .on_mouse_down(MouseButton::Left, move |ev: &MouseDownEvent, window, cx| {
                let ix = layout.index_for_position(ev.position).unwrap_or_else(|i| i);
                view.update(cx, |this, cx| {
                    let point = (key, ix);
                    this.selection = Some(if ev.modifiers.shift {
                        // Shift+click extends the selection.
                        let anchor = this.selection.map(|s| s.anchor).unwrap_or(point);
                        Selection {
                            anchor,
                            head: point,
                        }
                    } else {
                        Selection {
                            anchor: point,
                            head: point,
                        }
                    });
                    // Ctrl+C goes to the chat (not the input) while text is selected.
                    window.focus(&this.focus, cx);
                    cx.notify();
                });
            })
            .on_mouse_move(move |ev: &MouseMoveEvent, _, cx| {
                if ev.pressed_button != Some(MouseButton::Left) {
                    return;
                }
                let ix = layout2
                    .index_for_position(ev.position)
                    .unwrap_or_else(|i| i);
                view2.update(cx, |this, cx| {
                    if let Some(s) = this.selection.as_mut()
                        && s.head != (key, ix)
                    {
                        s.head = (key, ix);
                        cx.notify();
                    }
                });
            })
            .child(styled)
            .into_any_element()
    }
}

impl Selector for Runs<'_> {
    fn text(
        &mut self,
        text: String,
        highlights: Vec<(Range<usize>, HighlightStyle)>,
    ) -> AnyElement {
        let key = self.key();
        let text = SharedString::from(text);
        let styled = self.styled(key, &text, highlights);
        self.selectable(key, styled)
    }

    fn code(&mut self, code: String) -> AnyElement {
        let key = self.key();
        let text = SharedString::from(code.clone());
        let styled = self.styled(key, &text, Vec::new());
        let body = self.selectable(key, styled);
        div()
            .relative()
            .w_full()
            .child(body)
            .child(
                div()
                    .id(SharedString::from(format!(
                        "code-copy-{}-{}-{}",
                        key.0, key.1, key.2
                    )))
                    .absolute()
                    .top(px(-6.))
                    .right(px(-8.))
                    .size(px(22.))
                    .rounded(px(5.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor(CursorStyle::PointingHand)
                    .hover(|s| s.bg(theme::hover()))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(move |_, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(code.clone()))
                    })
                    .child(
                        svg()
                            .path("icons/copy.svg")
                            .size(px(12.))
                            .text_color(theme::muted()),
                    ),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::FontWeight;

    fn bold() -> HighlightStyle {
        HighlightStyle {
            font_weight: Some(FontWeight::BOLD),
            ..Default::default()
        }
    }

    #[test]
    fn overlay_splits_and_stays_sorted() {
        let sel = HighlightStyle {
            font_style: Some(gpui::FontStyle::Italic),
            ..Default::default()
        };
        let out = overlay(7, vec![(2..5, bold())], 1..4, sel);
        let ranges: Vec<_> = out.iter().map(|(r, _)| r.clone()).collect();
        assert_eq!(ranges, vec![1..2, 2..4, 4..5]);
        assert_eq!(out[1].1.font_weight, Some(FontWeight::BOLD));
        assert_eq!(out[1].1.font_style, Some(gpui::FontStyle::Italic));
        assert_eq!(out[2].1.font_style, None);
        assert_eq!(overlay(7, vec![(2..5, bold())], 3..3, sel).len(), 1);
    }

    #[test]
    fn selection_inside_one_run() {
        let s = Selection {
            anchor: ((1, 0, 0), 8),
            head: ((1, 0, 0), 2),
        };
        let mut runs = BTreeMap::new();
        runs.insert((1, 0, 0), SharedString::from("hello world"));
        assert_eq!(s.text(&runs), "llo wo");
    }

    #[test]
    fn selection_across_messages() {
        let mut runs = BTreeMap::new();
        runs.insert((1, 0, 0), SharedString::from("first message"));
        runs.insert((2, 0, 0), SharedString::from("middle"));
        runs.insert((2, 0, 1), SharedString::from("second para"));
        runs.insert((3, 0, 0), SharedString::from("last one"));
        // Dragged backwards, from "last" up to "message".
        let s = Selection {
            anchor: ((3, 0, 0), 4),
            head: ((1, 0, 0), 6),
        };
        assert_eq!(s.text(&runs), "message\nmiddle\nsecond para\nlast");
        assert_eq!(s.range_in((2, 0, 0), 6), Some(0..6));
        assert_eq!(s.range_in((0, 0, 0), 5), None);
    }
}
