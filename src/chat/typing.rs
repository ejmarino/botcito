//! The pet while the user writes in the chat: writing down, attentive during a
//! pause, and the ending. Pure logic, driven by the chat's tick.

use super::{TYPING_ATTENTIVE_AFTER, TYPING_REVIEW_HOLD};
use crate::recipes::{Action, Recipe, Recipes};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Phase {
    /// Keys are being pressed (`chat_typing`).
    Writing,
    /// A pause, still within the hold (`chat_attentive`).
    Attentive,
    /// The user stopped: the outro of `chat_typing`, once.
    Ending,
}

/// The phase that fits a last key pressed `since_key` ago.
pub(super) fn phase_for(since_key: Duration) -> Phase {
    if since_key < TYPING_ATTENTIVE_AFTER {
        Phase::Writing
    } else if since_key < TYPING_REVIEW_HOLD {
        Phase::Attentive
    } else {
        Phase::Ending
    }
}

#[derive(Debug, Clone, Copy)]
pub(super) struct TypingAnim {
    phase: Phase,
    /// When the current sequence started.
    start: Instant,
    /// Time of the last `advance`, which is also the time drawn. Drawing a
    /// later time could show the first frame of a pass that the next tick
    /// then replaces.
    seen: Instant,
}

impl TypingAnim {
    pub(super) fn new(now: Instant, phase: Phase) -> Self {
        Self {
            phase,
            start: now,
            seen: now,
        }
    }

    fn recipe<'a>(&self, recipes: &'a Recipes) -> &'a Recipe {
        recipes.get(match self.phase {
            Phase::Attentive => Action::ChatAttentive,
            Phase::Writing | Phase::Ending => Action::ChatTyping,
        })
    }

    /// Moves to `now`, heading for the `wanted` phase. A running pass always
    /// plays to its end before the phase changes; only the ending is cut short,
    /// when the user writes again. Returns true once the ending has played.
    pub(super) fn advance(&mut self, now: Instant, wanted: Phase, recipes: &Recipes) -> bool {
        if self.phase == Phase::Ending {
            if wanted != Phase::Ending {
                *self = Self::new(now, wanted);
                return false;
            }
        } else if wanted != self.phase {
            let elapsed = now.saturating_duration_since(self.start);
            let pass_end = self
                .recipe(recipes)
                .last_pass_end(elapsed)
                .map(|d| self.start + d);
            // Only a pass that ended since the last tick: an older one means
            // that another pass is already on screen.
            if let Some(end) = pass_end.filter(|e| *e > self.seen) {
                // Writing and attentive with the same sequence are one loop:
                // it goes on without starting over.
                let goes_on = wanted != Phase::Ending
                    && recipes
                        .get(Action::ChatTyping)
                        .same_sequence(recipes.get(Action::ChatAttentive));
                if !goes_on {
                    self.start = end;
                }
                self.phase = wanted;
            }
        }
        self.seen = now;
        self.phase == Phase::Ending && self.playing(recipes).1
    }

    /// Column at the time of the last `advance`, and whether it has finished.
    fn playing(&self, recipes: &Recipes) -> (usize, bool) {
        let end = (self.phase == Phase::Ending).then_some(Duration::ZERO);
        self.recipe(recipes)
            .frame(self.seen.saturating_duration_since(self.start), end)
    }

    /// `(row, col)` to draw.
    pub(super) fn frame(&self, recipes: &Recipes) -> (usize, usize) {
        (self.recipe(recipes).row, self.playing(recipes).0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pet::{Pet, row};
    use crate::recipes::{Source, Which};

    /// Recipes of a v2 pet whose only file is `actions`.
    fn recipes(actions: &str) -> Recipes {
        let text = format!(r#"{{"version":1,"actions":{{{actions}}}}}"#);
        let counts = [7, 8, 8, 4, 5, 8, 6, 6, 6, 8, 8];
        let source = Source {
            file: Which::Assistant,
            text: Ok(Some(text)),
            base: None,
        };
        let rs = Recipes::resolve(true, &counts, &[source]);
        assert!(rs.warnings.is_empty(), "{:?}", rs.warnings);
        rs
    }

    /// Runs the animation with keys at `keys` ms (the first one at 0) and a
    /// tick every 10 ms, until the ending is over or `until` ms. Returns each
    /// column shown with the time it appeared, and when it finished.
    fn run(rs: &Recipes, keys: &[u64], until: u64) -> (Vec<(u64, usize)>, Option<u64>) {
        let t0 = Instant::now();
        let mut anim = TypingAnim::new(t0, Phase::Writing);
        let mut shown = vec![(0, anim.frame(rs).1)];
        for ms in (10..=until).step_by(10) {
            let key = keys.iter().filter(|k| **k <= ms).max().unwrap();
            let wanted = phase_for(Duration::from_millis(ms - key));
            if anim.advance(t0 + Duration::from_millis(ms), wanted, rs) {
                return (shown, Some(ms));
            }
            let col = anim.frame(rs).1;
            if shown.last().unwrap().1 != col {
                shown.push((ms, col));
            }
        }
        (shown, None)
    }

    /// Long passes that end off the thresholds: writing 0-1 (800 ms),
    /// attentive 2-3 (1000 ms), ending 4-5 (200 ms).
    fn long_passes() -> Recipes {
        recipes(
            r#""chat_typing":{"row":"review","loop":[[0,400],[1,400]],"outro":[[4,100],[5,100]]},
               "chat_attentive":{"row":"review","loop":[[2,500],[3,500]]}"#,
        )
    }

    #[test]
    fn phases_follow_the_time_since_the_last_key() {
        let at = |ms| phase_for(Duration::from_millis(ms));
        assert_eq!([at(0), at(699)], [Phase::Writing; 2]);
        assert_eq!([at(700), at(2999)], [Phase::Attentive; 2]);
        assert_eq!(at(3000), Phase::Ending);
    }

    #[test]
    fn writing_to_attentive_waits_for_the_end_of_the_pass() {
        // Last key at 200: the pause counts from 900, in the second pass
        // (800-1600), which plays whole.
        let (shown, _) = run(&long_passes(), &[0, 200], 2000);
        assert_eq!(shown, [(0, 0), (400, 1), (800, 0), (1200, 1), (1600, 2)]);
    }

    #[test]
    fn attentive_to_writing_waits_for_the_end_of_the_pass() {
        // Attentive from 800; a key at 1000 lets that pass end at 1800.
        let (shown, _) = run(&long_passes(), &[0, 1000, 1500], 2100);
        assert_eq!(shown, [(0, 0), (400, 1), (800, 2), (1300, 3), (1800, 0)]);
    }

    #[test]
    fn changing_back_before_the_pass_ends_keeps_looping() {
        // Paused from 900 to 1200, inside the pass 800-1600: never attentive.
        let (shown, _) = run(&long_passes(), &[0, 200, 1200, 1800], 2300);
        assert_eq!(
            shown,
            [(0, 0), (400, 1), (800, 0), (1200, 1), (1600, 0), (2000, 1)]
        );
        // The same while attentive: a key at 2300 and then a pause again
        // before that pass (1800-2800) ends.
        let rs = long_passes();
        let t0 = Instant::now();
        let mut anim = TypingAnim::new(t0, Phase::Attentive);
        for ms in (10..=1500).step_by(10) {
            let wanted = if (500..900).contains(&ms) {
                Phase::Writing
            } else {
                Phase::Attentive
            };
            anim.advance(t0 + Duration::from_millis(ms), wanted, &rs);
            let expected = if ms % 1000 < 500 { 2 } else { 3 };
            assert_eq!(anim.frame(&rs).1, expected, "{ms} ms");
        }
    }

    #[test]
    fn the_ending_from_attentive_waits_for_the_pass_and_plays_once() {
        // Attentive passes: 800-1800, 1800-2800, 2800-3800. The hold ends at
        // 3000, so the ending starts at 3800.
        let (shown, done) = run(&long_passes(), &[0], 9000);
        assert_eq!(shown[shown.len() - 3..], [(3300, 3), (3800, 4), (3900, 5)]);
        assert_eq!(done, Some(4000));
    }

    #[test]
    fn the_ending_from_writing_waits_for_the_pass_and_plays_once() {
        // A writing pass longer than the hold: never attentive, same ending.
        let rs = recipes(
            r#""chat_typing":{"row":"review","loop":[[0,2000],[1,2000]],"outro":[[4,100],[5,100]]},
               "chat_attentive":{"row":"review","loop":[[2,500]]}"#,
        );
        let (shown, done) = run(&rs, &[0], 9000);
        assert_eq!(shown, [(0, 0), (2000, 1), (4000, 4), (4100, 5)]);
        assert_eq!(done, Some(4200));
    }

    #[test]
    fn a_key_while_waiting_for_the_ending_cancels_it() {
        // Hold over at 3000, key at 3500, pass ends at 3800: writing again.
        let (shown, done) = run(&long_passes(), &[0, 3500], 4000);
        assert_eq!(shown[shown.len() - 2..], [(3300, 3), (3800, 0)]);
        assert_eq!(done, None);
    }

    #[test]
    fn writing_again_during_the_ending_goes_back_at_once() {
        let (shown, done) = run(&long_passes(), &[0, 3850], 4200);
        assert_eq!(shown[shown.len() - 2..], [(3800, 4), (3850, 0)]);
        assert_eq!(done, None);
    }

    #[test]
    fn without_an_attentive_recipe_the_writing_loop_goes_on() {
        let typing = r#""chat_typing":{"row":"review","intro":[[5,100]],"loop":[[0,300],[1,300]],"outro":[[4,100]]}"#;
        let (shown, done) = run(&recipes(typing), &[0], 9000);
        // The intro plays only once, and the pause changes nothing until the
        // ending, at the first pass end after the hold (100 + 5 x 600).
        let mut expected = vec![(0, 5)];
        expected.extend((0..10).map(|i| (100 + 300 * i, i as usize % 2)));
        expected.push((3100, 4));
        assert_eq!(shown, expected);
        assert_eq!(done, Some(3200));
    }

    #[test]
    fn a_late_tick_starts_the_next_sequence_on_the_pass_end() {
        let rs = long_passes();
        let t0 = Instant::now();
        let at = |ms| t0 + Duration::from_millis(ms);
        let mut anim = TypingAnim::new(t0, Phase::Writing);
        anim.advance(at(790), Phase::Attentive, &rs);
        assert_eq!(anim.frame(&rs).1, 1);
        anim.advance(at(830), Phase::Attentive, &rs);
        // Counted from 800, not from 830.
        anim.advance(at(1300), Phase::Attentive, &rs);
        assert_eq!(anim.frame(&rs).1, 3);
    }

    #[test]
    fn bundled_pets_write_pause_and_end_on_their_frames() {
        // Otto and Gesia end on the guide's columns 3, 4, 5; Vera first puts
        // her tablet away (column 2), as the owner asked.
        let guide = vec![(3, 150), (4, 150), (5, 280)];
        let vera = vec![(2, 150), (3, 150), (4, 150), (5, 280)];
        // Vera's attentive pose loops review 2-3 slowly (400 ms), as the
        // owner asked.
        for (id, writing, attentive, attentive_ms, outro) in [
            ("otto", vec![1, 2], vec![0], 150, guide.clone()),
            ("gesia", vec![0, 1], vec![0], 150, guide),
            ("vera", vec![0, 1], vec![2, 3], 400, vera),
        ] {
            let pet = Pet::bundled(id);
            let rs = &pet.recipes;
            assert!(rs.warnings.is_empty(), "{id}: {:?}", rs.warnings);
            let cols = |a| -> Vec<usize> { rs.get(a).looped.iter().map(|f| f.0).collect() };
            assert_eq!(rs.get(Action::ChatTyping).row, row::REVIEW, "{id}");
            assert_eq!(rs.get(Action::ChatAttentive).row, row::REVIEW, "{id}");
            assert_eq!(cols(Action::ChatTyping), writing, "{id}");
            assert_eq!(cols(Action::ChatAttentive), attentive, "{id}");
            // Guide timings: 150 ms per frame, 280 on the last of the row.
            assert!(
                rs.get(Action::ChatTyping).looped.iter().all(|f| f.1 == 150),
                "{id}"
            );
            let paused = &rs.get(Action::ChatAttentive).looped;
            assert!(paused.iter().all(|f| f.1 == attentive_ms), "{id}");
            assert_eq!(rs.get(Action::ChatTyping).outro, outro, "{id}");

            let (shown, done) = run(rs, &[0], 9000);
            let cols: Vec<usize> = shown.iter().map(|s| s.1).collect();
            // The whole outro plays at the end; its first column merges with
            // the last attentive one when both are the same column.
            let tail: Vec<usize> = outro.iter().map(|f| f.0).collect();
            assert!(cols.ends_with(&tail[1..]), "{id}: {cols:?}");
            // The pause is the run of attentive columns (or the outro's first)
            // right before the rest of the outro; everything before it is
            // writing. Gesia writes and waits on the same column 0.
            let body = &cols[..cols.len() - (tail.len() - 1)];
            let waits = |c: &usize| attentive.contains(c) || *c == tail[0];
            let kept = body.iter().rev().take_while(|c| waits(c)).count();
            let (written, waited) = body.split_at(body.len() - kept);
            assert!(!written.is_empty(), "{id}: {cols:?}");
            assert!(
                written.iter().all(|c| writing.contains(c)),
                "{id}: {cols:?}"
            );
            assert!(
                waited.iter().any(|c| attentive.contains(c)),
                "{id}: {cols:?}"
            );
            assert!(done.is_some(), "{id}");
        }
    }
}
