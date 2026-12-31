//! Is there a Bluetooth link to the pair? Windows is asked in two ways, because one of them can fall silent:
//! in the whole log of 0.5.7 it told of no link that came or went, not even over Bluetooth off and on, and
//! the app took "up" for the truth for two hours (laptop test 7).
//!
//! Whichever answer changed last is right. The one that no longer moves then does no harm.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LinkState {
    told: Option<bool>,
    asked: Option<bool>,
    up: Option<bool>,
}

impl LinkState {
    /// Windows' event, or the value behind it. The link, if that is news.
    pub fn told(&mut self, up: bool) -> Option<bool> {
        let moved = self.told.replace(up) != Some(up);
        self.now(moved, up)
    }

    /// The radio driver's own answer. The link, if that is news.
    pub fn asked(&mut self, up: bool) -> Option<bool> {
        let moved = self.asked.replace(up) != Some(up);
        self.now(moved, up)
    }

    fn now(&mut self, moved: bool, up: bool) -> Option<bool> {
        (moved && self.up.replace(up) != Some(up)).then_some(up)
    }

    /// The app cut it, and that was done long enough ago: down, whatever the two say.
    pub fn cut(&mut self) {
        (self.told, self.up) = (Some(false), Some(false));
    }

    pub fn is_up(&self) -> bool {
        self.up == Some(true)
    }

    /// For the log: the two say different things.
    pub fn contradicts(&self) -> bool {
        self.told.zip(self.asked).is_some_and(|(a, b)| a != b)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_say_the_same_one_after_the_other() {
        let mut l = LinkState::default();
        assert_eq!((l.told(false), l.asked(false)), (Some(false), None));
        // The event is first, or the question.
        assert_eq!((l.told(true), l.asked(true)), (Some(true), None));
        assert_eq!((l.asked(false), l.told(false)), (Some(false), None));
        assert!(!l.is_up() && !l.contradicts());
    }

    /// 21:08:55 to the end of that log: "up", and never another word.
    #[test]
    fn one_of_them_has_gone_silent() {
        for silent_says in [false, true] {
            let mut l = LinkState::default();
            l.told(silent_says);
            l.asked(silent_says);
            for up in [!silent_says, silent_says, !silent_says] {
                assert_eq!((l.asked(up), l.told(silent_says)), (Some(up), None));
                assert_eq!(l.is_up(), up);
            }
            assert!(l.contradicts());
            l.cut();
            assert!(!l.is_up() && l.told(false).is_none() && l.told(true) == Some(true));
            // The other way round: it cannot be asked, or always says the same.
            let mut l = LinkState::default();
            l.asked(silent_says);
            l.told(silent_says);
            for up in [!silent_says, silent_says, !silent_says] {
                assert_eq!((l.told(up), l.asked(silent_says)), (Some(up), None));
            }
        }
    }
}
