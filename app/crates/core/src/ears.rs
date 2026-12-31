//! Which buds are in an ear? Each bud can broadcast, and each says something about both.
//!
//! What a bud says about itself is right. What it says about the other one can be old: with
//! AirPods Pro 3 the bud without the microphone went on being "in the ear" for over a minute
//! after it came out (seen by others too: d4rken-org/capod#750). So here
//! - a bud's word about itself always counts,
//! - its word about the other one counts when it is news, not when it repeats itself against
//!   what that other bud said. News is a change, and "the other one is out" from a worn bud that
//!   was silent before: when the broadcasting bud comes out, the other one takes over.

use crate::Millis;
use crate::advert::Side;

/// After this much silence of a bud, what the other one keeps saying about it is accepted.
const SPOKE_LATELY: Millis = 20_000;
/// A bud that broadcasts is heard more often than this.
const TAKES_OVER: Millis = 1_000;
/// Worn, they were silent for 7.1 s at most. Longer, while the one in the hand goes on speaking:
/// then it is right that the other one is out as well.
const GONE_QUIET: Millis = 10_000;
/// Right after a hand back the speaking bud often has no word of the other one, for 0.8 to 3.9 s:
/// battery unknown, and in no ear. That says nothing about the ear. After this long it does.
const NO_WORD: Millis = 5_000;

#[derive(Clone, Copy, Debug)]
struct Report {
    at: Millis,
    other: bool,
}

#[derive(Debug, Default)]
pub struct Ears {
    /// The last report by the left and by the right bud.
    heard: [Option<Report>; 2],
    worn: [bool; 2],
    /// Counted as worn again only because the other bud went on saying so.
    assumed: [bool; 2],
    /// Since when the speaking bud has had no word of the worn other one.
    no_word_since: Option<Millis>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reading {
    pub left: bool,
    pub right: bool,
    /// False when an old contradiction was settled by waiting: good enough to know the state,
    /// not to start or stop the music.
    pub sure: bool,
    /// The change was told by the other bud, which can be late.
    pub hearsay: bool,
    /// This bud had been assumed to be back, and now says so itself.
    pub back: bool,
}

impl Ears {
    /// `knows`: the bud that speaks is in touch with the other one, or one is in the case.
    pub fn observe(&mut self, now: Millis, by: Side, left: bool, right: bool, knows: bool) -> Reading {
        let (me, you) = if by == Side::Left { (0, 1) } else { (1, 0) };
        let mut said = [left, right];
        let no_word = !knows && !said[you] && self.worn[you];
        self.no_word_since = self.no_word_since.or(Some(now)).filter(|_| no_word);
        said[you] |= self.no_word_since.is_some_and(|t| now < t + NO_WORD);
        let (mut sure, mut hearsay) = (true, false);
        self.worn[me] = said[me];
        let back = std::mem::take(&mut self.assumed[me]) && said[me];
        if self.worn[you] != said[you] {
            let takes_over = |r: Report| said[me] && !said[you] && now.saturating_sub(r.at) >= TAKES_OVER;
            let gone_quiet = !said[me] && !said[you] && self.heard[you].is_some_and(|r| now.saturating_sub(r.at) >= GONE_QUIET);
            let news = gone_quiet || self.heard[me].is_none_or(|r| r.other != said[you] || takes_over(r));
            let lately = self.heard[you].is_some_and(|r| now.saturating_sub(r.at) < SPOKE_LATELY);
            if news || !lately {
                self.worn[you] = said[you];
                sure = knows && (news || self.heard[you].is_none());
                hearsay = sure;
                self.assumed[you] = !sure && said[you];
            }
        }
        self.heard[me] = Some(Report { at: now, other: said[you] });
        Reading { left: self.worn[0], right: self.worn[1], sure, hearsay, back }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Side::{Left, Right};

    fn read(e: &mut Ears, now: Millis, by: Side, left: bool, right: bool) -> (bool, bool, bool) {
        let r = e.observe(now, by, left, right, true);
        (r.left, r.right, r.sure)
    }

    #[test]
    fn an_old_word_about_the_other_bud_does_not_undo_its_own() {
        let mut e = Ears::default();
        assert_eq!(read(&mut e, 0, Right, true, true), (true, true, true));
        // The left one comes out and says so; the right one goes on saying "both in".
        assert_eq!(read(&mut e, 1_000, Left, false, true), (false, true, true));
        for t in 1..10 {
            assert_eq!(read(&mut e, 1_000 + t * 200, Right, true, true), (false, true, true));
        }
        assert_eq!(read(&mut e, 4_000, Left, true, true), (true, true, true));
    }

    #[test]
    fn news_about_the_other_bud_counts_at_once() {
        // As on the laptop: the right one comes out, and the left one is the one that says it.
        let mut e = Ears::default();
        read(&mut e, 0, Right, true, true);
        assert_eq!(read(&mut e, 900, Left, true, false), (true, false, true));
        assert_eq!(read(&mut e, 2_900, Left, true, true), (true, true, true));
    }

    #[test]
    fn a_bud_in_the_hand_may_be_wrong_about_the_one_in_the_ear() {
        let mut e = Ears::default();
        read(&mut e, 0, Right, true, true);
        read(&mut e, 500, Left, false, false);
        assert_eq!(read(&mut e, 700, Right, true, true), (false, true, true));
        // It repeats itself; the right one has spoken for itself.
        assert_eq!(read(&mut e, 900, Left, false, false), (false, true, true));
        assert_eq!(read(&mut e, 1_500, Left, true, false), (true, true, true));
    }

    #[test]
    fn the_worn_bud_takes_over_when_the_broadcasting_one_comes_out() {
        let mut e = Ears::default();
        for round in 0..5 {
            let t = round * 10_000;
            assert_eq!(read(&mut e, t, Left, true, true), (true, true, true));
            assert_eq!(read(&mut e, t + 5_000, Right, false, true), (false, true, true));
        }
        // From the hand that means nothing: a bud there does not see the worn one.
        assert_eq!(read(&mut e, 60_000, Right, true, true), (true, true, true));
        assert_eq!(read(&mut e, 61_000, Left, false, false), (false, false, true));
        assert_eq!(read(&mut e, 61_200, Right, true, true), (false, true, true));
        assert_eq!(read(&mut e, 65_000, Left, false, false), (false, true, true));
    }

    #[test]
    fn the_last_one_comes_out_and_only_the_other_one_speaks() {
        let mut e = Ears::default();
        read(&mut e, 0, Left, false, false);
        assert_eq!(read(&mut e, 1_000, Right, false, true), (false, true, true));
        // The left one, in the hand, says "both out". At first that means nothing.
        assert_eq!(read(&mut e, 5_000, Left, false, false), (false, true, true));
        assert_eq!(read(&mut e, 10_900, Left, false, false), (false, true, true));
        assert_eq!(read(&mut e, 11_100, Left, false, false), (false, false, true));
    }

    #[test]
    fn a_long_contradiction_ends_quietly() {
        let mut e = Ears::default();
        read(&mut e, 0, Right, true, true);
        read(&mut e, 1_000, Left, false, true);
        assert_eq!(read(&mut e, 20_000, Right, true, true), (false, true, true));
        assert_eq!(read(&mut e, 21_000, Right, true, true), (true, true, false));
        // The left one speaks again: now it is certain, once.
        assert!(e.observe(30_000, Left, true, true, true).back);
        assert!(!e.observe(31_000, Left, true, true, true).back);
    }
}
