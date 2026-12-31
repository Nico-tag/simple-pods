//! Do both lie in the case? A bud knows about itself at once, and about the other one up to a
//! second later: taken out, the left one says "out" while the right one still says "both in the
//! case". So both have to say it. What one says alone counts only when the other one is no longer
//! heard.

use crate::Millis;
use crate::advert::{Advert, Side};

/// So long one bud must go on saying "both in the case" when the other one, last heard outside,
/// says nothing. Old words were up to 1 s old.
const HEARSAY: Millis = 2_000;

#[derive(Debug, Default)]
pub struct Stowed {
    /// Did each bud last say "both in the case"?
    said: [bool; 2],
    heard: [Millis; 2],
    /// Nobody has said anything else since then.
    both_since: Option<Millis>,
}

impl Stowed {
    pub fn observe(&mut self, now: Millis, ad: &Advert) -> bool {
        let by = (ad.primary == Side::Right) as usize;
        // For a moment, one that is being pushed in counts as in the case and in the ear.
        let both = ad.both_in_case && !ad.left.in_ear && !ad.right.in_ear;
        self.said[by] = both;
        self.heard[by] = now;
        if !both {
            self.both_since = None;
            return false;
        }
        let since = *self.both_since.get_or_insert(now);
        self.said[1 - by] || now >= since + HEARSAY && now >= self.heard[1 - by] + HEARSAY
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::Frame;

    fn says(left: bool, f: Frame) -> Advert {
        Advert::parse(&Frame { left_primary: left, ..f }.bytes()).unwrap()
    }
    fn both(left: bool) -> Advert {
        says(left, Frame::in_case(80, 80, 60))
    }
    fn out(left: bool) -> Advert {
        says(left, Frame { one_in_case: true, ..Frame::worn(80, 80, false, false) })
    }

    #[test]
    fn both_have_to_say_it() {
        let mut s = Stowed::default();
        assert!(!s.observe(0, &out(true)));
        assert!(!s.observe(100, &both(false)));
        assert!(s.observe(300, &both(true)));
    }

    #[test]
    fn an_old_word_about_the_other_one_does_not_count() {
        let mut s = Stowed::default();
        s.observe(0, &both(true));
        assert!(s.observe(50, &both(false)));
        // The left one is taken out. The right one has not noticed.
        s.observe(1_000, &out(true));
        for t in [1_200, 1_500, 1_900] {
            assert!(!s.observe(t, &both(false)), "{t}");
        }
    }

    /// 1551.72 s in the log: the left one, in the case, noticed first that the right one was out.
    #[test]
    fn nor_an_old_word_of_the_one_that_is_out() {
        let mut s = Stowed::default();
        s.observe(0, &both(true));
        s.observe(50, &both(false));
        let alone = Frame { this_in_case: true, one_in_case: true, ..Frame::worn(80, 80, false, false) };
        assert!(!s.observe(1_000, &says(true, alone)));
        assert!(!s.observe(1_140, &both(false)));
    }

    #[test]
    fn unless_the_other_one_is_silent() {
        let mut s = Stowed::default();
        s.observe(0, &out(true));
        assert!(!s.observe(400, &both(false)));
        assert!(!s.observe(2_300, &both(false)));
        assert!(s.observe(2_500, &both(false)));
    }

    #[test]
    fn in_the_case_and_in_the_ear_is_neither() {
        // 1824.80 s in the log: 2d.
        let mut s = Stowed::default();
        s.observe(0, &both(false));
        assert!(!s.observe(100, &says(true, Frame { left_ear: true, ..Frame::in_case(80, 80, 60) })));
    }
}
