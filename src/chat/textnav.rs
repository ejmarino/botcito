//! Text navigation that does not depend on layout: word jumps (Ctrl+Left /
//! Ctrl+Right, Ctrl+Backspace / Ctrl+Delete) and line starts/ends, all on
//! byte offsets at grapheme boundaries, like a Windows text box.

use unicode_segmentation::UnicodeSegmentation as _;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Class {
    Space,
    Word,
    Punct,
}

fn class(g: &str) -> Class {
    let c = g.chars().next().unwrap_or(' ');
    if c.is_whitespace() {
        Class::Space
    } else if c.is_alphanumeric() || c == '_' {
        Class::Word
    } else {
        Class::Punct
    }
}

/// Ctrl+Left: back over spaces, then to the start of that word (or run of
/// punctuation). A line break counts as a stop of its own.
pub fn word_left(text: &str, offset: usize) -> usize {
    let gs: Vec<(usize, &str)> = text
        .grapheme_indices(true)
        .take_while(|(i, _)| *i < offset)
        .collect();
    let mut i = gs.len();
    // Skip spaces (but stop after a line break, as Windows does).
    while i > 0 && class(gs[i - 1].1) == Class::Space {
        if gs[i - 1].1.contains('\n') {
            return if i == gs.len() { gs[i - 1].0 } else { gs[i].0 };
        }
        i -= 1;
    }
    if i == 0 {
        return 0;
    }
    let k = class(gs[i - 1].1);
    while i > 0 && class(gs[i - 1].1) == k {
        i -= 1;
    }
    gs.get(i).map_or(0, |g| g.0)
}

/// Ctrl+Right: past the current word (or punctuation run), then past the
/// spaces after it, to the start of the next word. Stops at a line break.
pub fn word_right(text: &str, offset: usize) -> usize {
    let gs: Vec<(usize, &str)> = text
        .grapheme_indices(true)
        .skip_while(|(i, _)| *i < offset)
        .collect();
    if gs.is_empty() {
        return text.len();
    }
    let mut i = 0;
    if gs[0].1.contains('\n') {
        return gs.get(1).map_or(text.len(), |g| g.0);
    }
    let k = class(gs[0].1);
    if k != Class::Space {
        while i < gs.len() && class(gs[i].1) == k {
            i += 1;
        }
    }
    while i < gs.len() && class(gs[i].1) == Class::Space && !gs[i].1.contains('\n') {
        i += 1;
    }
    gs.get(i).map_or(text.len(), |g| g.0)
}

/// Start of the (unwrapped) line holding `offset`.
pub fn line_start(text: &str, offset: usize) -> usize {
    text[..offset].rfind('\n').map_or(0, |i| i + 1)
}

/// End of the (unwrapped) line holding `offset`, before its line break.
pub fn line_end(text: &str, offset: usize) -> usize {
    text[offset..].find('\n').map_or(text.len(), |i| offset + i)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ctrl_right_goes_to_next_word_start() {
        let t = "hola mundo, chau";
        assert_eq!(word_right(t, 0), 5); // "mundo"
        assert_eq!(word_right(t, 5), 10); // ","
        assert_eq!(word_right(t, 10), 12); // "chau"
        assert_eq!(word_right(t, 12), t.len());
        assert_eq!(word_right(t, t.len()), t.len());
        assert_eq!(word_right(t, 2), 5); // from inside a word
    }

    #[test]
    fn ctrl_left_goes_to_word_start() {
        let t = "hola mundo, chau";
        assert_eq!(word_left(t, t.len()), 12);
        assert_eq!(word_left(t, 12), 10);
        assert_eq!(word_left(t, 10), 5);
        assert_eq!(word_left(t, 7), 5); // from inside a word
        assert_eq!(word_left(t, 5), 0);
        assert_eq!(word_left(t, 0), 0);
    }

    #[test]
    fn line_breaks_stop_word_jumps() {
        let t = "uno\ndos";
        assert_eq!(word_right(t, 0), 3); // end of "uno", before the break
        assert_eq!(word_right(t, 3), 4); // over the break
        assert_eq!(word_left(t, 4), 3); // back over the break
        assert_eq!(word_left(t, 7), 4);
    }

    #[test]
    fn words_with_accents_and_emoji() {
        let t = "año 👋 más";
        assert_eq!(word_right(t, 0), "año ".len());
        assert_eq!(word_right(t, "año ".len()), "año 👋 ".len());
        assert_eq!(word_left(t, t.len()), "año 👋 ".len());
        assert_eq!(word_left(t, "año 👋 ".len()), "año ".len());
    }

    #[test]
    fn line_start_and_end() {
        let t = "uno\ndos tres\n";
        assert_eq!(line_start(t, 6), 4);
        assert_eq!(line_end(t, 6), 12);
        assert_eq!(line_start(t, 2), 0);
        assert_eq!(line_end(t, 2), 3);
        assert_eq!(line_end(t, t.len()), t.len());
    }
}
