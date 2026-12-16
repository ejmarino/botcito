//! A small Markdown subset for the pet's replies: headings, paragraphs, bullet
//! and numbered lists, tables, fenced code, rules, inline bold, italic and code,
//! and flow diagrams: a line of steps joined by `->` (or `→`) draws as boxes
//! linked by arrows.

use super::theme;
use gpui::{
    AnyElement, FontStyle, FontWeight, HighlightStyle, IntoElement, ParentElement, SharedString,
    Styled, StyledText, div, px, svg,
};
use std::ops::Range;

#[derive(Debug, PartialEq)]
enum Block {
    Heading(String),
    Paragraph(String),
    Bullets(Vec<String>),
    Numbered(Vec<String>),
    Code(String),
    Rule,
    /// Steps of a flow, drawn as boxes joined by arrows.
    Flow(Vec<String>),
    /// Header row, then body rows.
    Table(Vec<String>, Vec<Vec<String>>),
}

/// `A -> B -> C` (or with `→`): at least two short steps.
fn flow(line: &str) -> Option<Vec<String>> {
    let sep = if line.contains(" → ") {
        " → "
    } else {
        " -> "
    };
    let steps: Vec<String> = line.split(sep).map(|s| s.trim().to_string()).collect();
    (steps.len() >= 2
        && steps
            .iter()
            .all(|s| !s.is_empty() && s.chars().count() <= 40))
    .then_some(steps)
}

fn table_row(line: &str) -> Option<Vec<String>> {
    let inner = line.strip_prefix('|')?.strip_suffix('|')?;
    Some(inner.split('|').map(|c| c.trim().to_string()).collect())
}

fn is_table_rule(cells: &[String]) -> bool {
    cells
        .iter()
        .all(|c| !c.is_empty() && c.chars().all(|ch| matches!(ch, '-' | ':')))
}

fn parse(src: &str) -> Vec<Block> {
    let mut blocks = Vec::new();
    let mut para: Vec<&str> = Vec::new();
    let mut lines = src.lines().peekable();
    let flush = |para: &mut Vec<&str>, blocks: &mut Vec<Block>| {
        if !para.is_empty() {
            blocks.push(Block::Paragraph(para.join(" ")));
            para.clear();
        }
    };
    while let Some(line) = lines.next() {
        let trimmed = line.trim();
        if trimmed.starts_with("```") {
            flush(&mut para, &mut blocks);
            let mut code = Vec::new();
            for l in lines.by_ref() {
                if l.trim().starts_with("```") {
                    break;
                }
                code.push(l);
            }
            blocks.push(Block::Code(code.join("\n")));
        } else if trimmed.is_empty() {
            flush(&mut para, &mut blocks);
        } else if let Some(h) = trimmed
            .strip_prefix("### ")
            .or_else(|| trimmed.strip_prefix("## "))
            .or_else(|| trimmed.strip_prefix("# "))
        {
            flush(&mut para, &mut blocks);
            blocks.push(Block::Heading(h.to_string()));
        } else if trimmed == "---" || trimmed == "***" {
            flush(&mut para, &mut blocks);
            blocks.push(Block::Rule);
        } else if let Some(head) = table_row(trimmed)
            && lines
                .peek()
                .and_then(|l| table_row(l.trim()))
                .is_some_and(|r| is_table_rule(&r))
        {
            flush(&mut para, &mut blocks);
            lines.next();
            let mut rows = Vec::new();
            while let Some(row) = lines.peek().and_then(|l| table_row(l.trim())) {
                rows.push(row);
                lines.next();
            }
            blocks.push(Block::Table(head, rows));
        } else if let Some(steps) = flow(trimmed) {
            flush(&mut para, &mut blocks);
            blocks.push(Block::Flow(steps));
        } else if let Some(item) = bullet(trimmed) {
            flush(&mut para, &mut blocks);
            match blocks.last_mut() {
                Some(Block::Bullets(items)) => items.push(item.to_string()),
                _ => blocks.push(Block::Bullets(vec![item.to_string()])),
            }
        } else if let Some(item) = numbered(trimmed) {
            flush(&mut para, &mut blocks);
            match blocks.last_mut() {
                Some(Block::Numbered(items)) => items.push(item.to_string()),
                _ => blocks.push(Block::Numbered(vec![item.to_string()])),
            }
        } else {
            para.push(trimmed);
        }
    }
    flush(&mut para, &mut blocks);
    blocks
}

fn bullet(line: &str) -> Option<&str> {
    line.strip_prefix("- ").or_else(|| line.strip_prefix("* "))
}

fn numbered(line: &str) -> Option<&str> {
    let digits = line.find(|c: char| !c.is_ascii_digit())?;
    if digits == 0 {
        return None;
    }
    line[digits..]
        .strip_prefix(". ")
        .or_else(|| line[digits..].strip_prefix(") "))
}

/// Strips inline markers and returns the plain text plus highlight ranges.
fn inline(src: &str) -> (String, Vec<(Range<usize>, HighlightStyle)>) {
    let mut out = String::with_capacity(src.len());
    let mut highlights = Vec::new();
    let mut rest = src;
    while !rest.is_empty() {
        let marker = [("**", 0u8), ("`", 1), ("_", 2)]
            .into_iter()
            .filter_map(|(m, kind)| rest.find(m).map(|i| (i, m, kind)))
            .min_by_key(|(i, _, _)| *i);
        let Some((i, m, kind)) = marker else {
            out.push_str(rest);
            break;
        };
        let after = &rest[i + m.len()..];
        // "_" only counts at word edges, so snake_case stays intact.
        let edge_ok = kind != 2
            || (rest[..i]
                .chars()
                .last()
                .is_none_or(|c| !c.is_alphanumeric()));
        match after.find(m) {
            Some(end) if end > 0 && edge_ok => {
                out.push_str(&rest[..i]);
                let start = out.len();
                out.push_str(&after[..end]);
                let style = match kind {
                    0 => HighlightStyle {
                        font_weight: Some(FontWeight::SEMIBOLD),
                        ..Default::default()
                    },
                    1 => HighlightStyle {
                        background_color: Some(theme::code_bg()),
                        ..Default::default()
                    },
                    _ => HighlightStyle {
                        font_style: Some(FontStyle::Italic),
                        color: Some(theme::muted()),
                        ..Default::default()
                    },
                };
                highlights.push((start..out.len(), style));
                rest = &after[end + m.len()..];
            }
            _ => {
                out.push_str(&rest[..i + m.len()]);
                rest = after;
            }
        }
    }
    (out, highlights)
}

/// Makes the elements for runs of text, so the chat can make them selectable.
pub trait Selector {
    fn text(&mut self, text: String, highlights: Vec<(Range<usize>, HighlightStyle)>)
    -> AnyElement;
    /// A fenced code block's text.
    fn code(&mut self, code: String) -> AnyElement;
}

/// Plain, non-selectable text (setup cards and other fixed text).
pub struct Plain;

impl Selector for Plain {
    fn text(
        &mut self,
        text: String,
        highlights: Vec<(Range<usize>, HighlightStyle)>,
    ) -> AnyElement {
        StyledText::new(SharedString::from(text))
            .with_highlights(highlights)
            .into_any_element()
    }
    fn code(&mut self, code: String) -> AnyElement {
        code.into_any_element()
    }
}

fn rich(src: &str, s: &mut dyn Selector) -> AnyElement {
    let (text, highlights) = inline(src);
    s.text(text, highlights)
}

/// Renders a reply as a column of blocks.
pub fn render(src: &str, s: &mut dyn Selector) -> AnyElement {
    let mut col = div().flex().flex_col().gap(px(10.)).w_full();
    for block in parse(src) {
        col = col.child(match block {
            Block::Heading(t) => div()
                .pt(px(6.))
                .font_family(theme::FONT_DISPLAY)
                .text_size(px(17.))
                .font_weight(FontWeight::SEMIBOLD)
                .line_height(px(23.))
                .child(rich(&t, s))
                .into_any_element(),
            Block::Flow(steps) => flow_diagram(steps, s),
            Block::Table(head, rows) => table(head, rows, s),
            Block::Paragraph(t) => div().child(rich(&t, s)).into_any_element(),
            Block::Bullets(items) => list(items, |_| "•".to_string(), s),
            Block::Numbered(items) => list(items, |i| format!("{}.", i + 1), s),
            Block::Code(code) => div()
                .w_full()
                .px(px(12.))
                .py(px(10.))
                .rounded(px(8.))
                .bg(theme::code_bg())
                .font_family("Cascadia Mono")
                .text_size(px(13.))
                .line_height(px(19.))
                .child(s.code(code))
                .into_any_element(),
            Block::Rule => div()
                .h(px(1.))
                .w_full()
                .bg(theme::hairline())
                .into_any_element(),
        });
    }
    col.into_any_element()
}

/// Boxes joined by arrows; wraps onto more rows when the panel is narrow.
fn flow_diagram(steps: Vec<String>, s: &mut dyn Selector) -> AnyElement {
    let last = steps.len() - 1;
    let mut row = div().flex().flex_wrap().items_center().gap(px(6.));
    for (i, step) in steps.iter().enumerate() {
        row = row.child(
            div()
                .px(px(10.))
                .py(px(5.))
                .rounded(px(8.))
                .border_1()
                .border_color(theme::control_border())
                .bg(theme::surface())
                .text_size(px(13.))
                .line_height(px(18.))
                .child(rich(step, s)),
        );
        if i < last {
            row = row.child(
                svg()
                    .path("icons/arrow-right.svg")
                    .size(px(14.))
                    .flex_none()
                    .text_color(theme::muted()),
            );
        }
    }
    row.into_any_element()
}

fn table(head: Vec<String>, rows: Vec<Vec<String>>, s: &mut dyn Selector) -> AnyElement {
    let cols = head.len().max(1);
    // Columns share the width by their longest cell, so short columns stay narrow.
    let weights: Vec<f32> = (0..cols)
        .map(|i| {
            std::iter::once(&head)
                .chain(rows.iter())
                .filter_map(|r| r.get(i))
                .map(|c| inline(c).0.chars().count())
                .max()
                .unwrap_or(1)
                .clamp(8, 28) as f32
        })
        .collect();
    let total: f32 = weights.iter().sum();
    let row_el = |cells: &[String], header: bool, s: &mut dyn Selector| {
        let mut r = div().flex().w_full();
        for (i, weight) in weights.iter().enumerate() {
            let text = cells.get(i).map(String::as_str).unwrap_or("");
            let mut cell = div()
                .flex_none()
                .w(gpui::relative(weight / total))
                .min_w_0()
                .px(px(10.))
                .py(px(6.))
                .text_size(px(13.))
                .line_height(px(19.))
                .child(rich(text, s));
            if header {
                cell = cell.font_weight(FontWeight::SEMIBOLD);
            }
            r = r.child(cell);
        }
        r
    };
    let mut t = div()
        .w_full()
        .flex()
        .flex_col()
        .rounded(px(8.))
        .border_1()
        .border_color(theme::control_border())
        .overflow_hidden()
        .child(row_el(&head, true, s).bg(theme::code_bg()));
    for r in &rows {
        t = t.child(
            row_el(r, false, s)
                .border_t_1()
                .border_color(theme::hairline()),
        );
    }
    t.into_any_element()
}

fn list(items: Vec<String>, marker: impl Fn(usize) -> String, s: &mut dyn Selector) -> AnyElement {
    let mut col = div().flex().flex_col().gap(px(4.));
    for (i, item) in items.iter().enumerate() {
        col = col.child(
            div()
                .flex()
                .gap(px(8.))
                .child(
                    div()
                        .w(px(16.))
                        .flex_none()
                        .text_color(theme::muted())
                        .child(marker(i)),
                )
                .child(div().flex_1().min_w_0().child(rich(item, s))),
        );
    }
    col.into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_blocks() {
        let b =
            parse("## Plan\n\nFirst line\nsame para\n\n- a\n- b\n1. x\n2) y\n```\ncode\n```\n---");
        assert_eq!(
            b,
            vec![
                Block::Heading("Plan".into()),
                Block::Paragraph("First line same para".into()),
                Block::Bullets(vec!["a".into(), "b".into()]),
                Block::Numbered(vec!["x".into(), "y".into()]),
                Block::Code("code".into()),
                Block::Rule,
            ]
        );
    }

    #[test]
    fn inline_markers() {
        let (t, h) = inline("a **b** `c` _d_ snake_case x");
        assert_eq!(t, "a b c d snake_case x");
        assert_eq!(h.len(), 3);
        assert_eq!(&t[h[0].0.clone()], "b");
        assert_eq!(&t[h[2].0.clone()], "d");
    }

    #[test]
    fn flows_and_tables() {
        let b = parse(
            "Plan -> Diseño → no\nA → B → C\n\n| a | b |\n|---|:-:|\n| 1 | 2 |\n| 3 | 4 |\nafter",
        );
        assert_eq!(
            b,
            vec![
                // Mixed separators: split on the first kind found ("→").
                Block::Flow(vec!["Plan -> Diseño".into(), "no".into()]),
                Block::Flow(vec!["A".into(), "B".into(), "C".into()]),
                Block::Table(
                    vec!["a".into(), "b".into()],
                    vec![vec!["1".into(), "2".into()], vec!["3".into(), "4".into()]]
                ),
                Block::Paragraph("after".into()),
            ]
        );
        assert_eq!(
            parse("x -> y is fine"),
            vec![Block::Flow(vec!["x".into(), "y is fine".into()])]
        );
        assert_eq!(
            parse("no arrows here"),
            vec![Block::Paragraph("no arrows here".into())]
        );
    }

    #[test]
    fn unclosed_marker_is_literal() {
        let (t, h) = inline("2 ** 3");
        assert_eq!(t, "2 ** 3");
        assert!(h.is_empty());
    }
}
