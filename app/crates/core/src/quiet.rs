//! Since when this PC is silent, and whether anybody is at it. For "Auto hand back" alone: it only
//! knows the time, and the engine then does what the button does. The rule as the settings tell it is
//! `quietRule` in ui/src/words.ts.

use crate::Millis;
use crate::turns::Usage;

/// A single "ding" is no sign that anybody listens. The app looks once a second, so one seems to last
/// a second.
pub const SIGNAL: Millis = 1_500;

/// The two times he sets, in minutes. Whichever is over first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Times {
    /// No sound, and nobody at the mouse or the keyboard either.
    pub unused: u8,
    /// No sound, though somebody types.
    pub silent: u8,
}

#[derive(Debug, Default)]
pub struct Quiet {
    playing: bool,
    /// `None`: Windows has not said. Then nobody knows whether it is quiet.
    usage: Option<Usage>,
    since: Option<Millis>,
    /// Something can be heard since then, and it may be over in a moment.
    heard: Option<Millis>,
    hands: Hands,
}

/// The mouse and the keyboard.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Hands {
    /// Not asked yet: they may have rested all the time.
    #[default]
    Unasked,
    /// At `at` Windows said that they were used last at `last`.
    Rest { last: Millis, at: Millis },
    /// Windows does not say.
    Unknown,
}

const MINUTE: Millis = 60_000;

impl Quiet {
    pub fn playing(&mut self, now: Millis, on: bool) {
        self.playing = on;
        self.look(now);
    }

    pub fn used(&mut self, now: Millis, usage: Option<Usage>) {
        self.usage = usage;
        self.look(now);
    }

    /// The answer to [`Quiet::asks_for_hands`].
    pub fn hands(&mut self, now: Millis, last: Option<Millis>) {
        self.hands = last.map_or(Hands::Unknown, |last| Hands::Rest { last, at: now });
    }

    pub fn look(&mut self, now: Millis) {
        // An open microphone is a call or dictation, also while nobody says a word. What plays counts
        // wherever it plays: a film over the loudspeakers is no reason to do anything.
        let used = self.playing || self.usage.is_none_or(|u| u.microphone || u.call);
        let sound = self.usage.is_some_and(|u| u.sound);
        if self.heard.is_some_and(|t| now >= t + SIGNAL) || used {
            self.since = None;
        }
        self.heard = self.heard.or(Some(now)).filter(|_| sound);
        if !used && !sound {
            self.since = self.since.or(Some(now));
        }
    }

    /// The pair has just come, a bud is back in the ear, or he has set another time.
    pub fn anew(&mut self, now: Millis) {
        self.since = self.since.map(|_| now);
    }

    /// The PC slept: what was known is old.
    pub fn forget(&mut self) {
        *self = Quiet { playing: self.playing, ..Quiet::default() };
    }

    fn silent_at(&self, t: Times) -> Option<Millis> {
        self.since.map(|s| s + Millis::from(t.silent) * MINUTE)
    }

    /// As far as is known. Nobody follows the mouse all the time: it is asked for when this is over.
    fn unused_at(&self, t: Times) -> Option<Millis> {
        let rest = match self.hands {
            Hands::Unknown => return None,
            Hands::Unasked => 0,
            Hands::Rest { last, .. } => last,
        };
        self.since.map(|s| s.max(rest) + Millis::from(t.unused) * MINUTE)
    }

    pub fn asks_for_hands(&self, now: Millis, t: Times) -> bool {
        self.unused_at(t).is_some_and(|at| now >= at) && !matches!(self.hands, Hands::Rest { at, .. } if at == now)
    }

    /// Why they go now, if they do.
    pub fn is_over(&self, now: Millis, t: Times) -> Option<&'static str> {
        let looked = matches!(self.hands, Hands::Rest { at, .. } if at == now);
        if looked && self.unused_at(t).is_some_and(|at| now >= at) {
            return Some("no sound here, and nobody at the mouse or the keyboard, for as long as he set: they go back");
        }
        self.silent_at(t).filter(|at| now >= *at).map(|_| "no sound here for as long as he set: they go back")
    }

    /// When to look again.
    pub fn next(&self, t: Times) -> Option<Millis> {
        let signal = self.since.and(self.heard).map(|t| t + SIGNAL);
        [self.silent_at(t), self.unused_at(t), signal].into_iter().flatten().min()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SILENT: Option<Usage> = Some(Usage { sound: false, microphone: false, call: false, voice: false, listens: false });
    const SOUND: Option<Usage> = Some(Usage { sound: true, microphone: false, call: false, voice: false, listens: false });
    const T: Times = Times { unused: 3, silent: 30 };

    #[test]
    fn unknown_is_not_quiet() {
        let mut q = Quiet::default();
        q.playing(1_000, false);
        assert_eq!(q.next(T), None);
        q.used(2_000, SILENT);
        assert_eq!(q.next(T), Some(182_000));
        q.used(3_000, None);
        assert_eq!(q.next(T), None);
    }

    #[test]
    fn a_signal_does_not_count_and_a_video_does() {
        let mut q = Quiet::default();
        q.used(1_000, SILENT);
        q.used(60_000, SOUND);
        q.used(61_000, SILENT);
        assert_eq!(q.since, Some(1_000));
        q.used(90_000, SOUND);
        assert_eq!(q.next(T), Some(91_500));
        q.look(91_500);
        assert_eq!(q.next(T), None);
        q.used(95_000, SILENT);
        assert_eq!(q.since, Some(95_000));
    }

    /// Windows is asked for the mouse when the short time could be over, and not before.
    #[test]
    fn hands_are_asked_for_when_it_matters() {
        let mut q = Quiet::default();
        q.used(1_000, SILENT);
        assert!(!q.asks_for_hands(180_999, T) && q.asks_for_hands(181_000, T));
        // Nobody has said yet that they rest.
        assert_eq!(q.is_over(181_000, T), None);
        q.hands(181_000, Some(100_000));
        assert_eq!((q.is_over(181_000, T), q.next(T)), (None, Some(280_000)));
        q.hands(280_000, Some(100_000));
        assert!(q.is_over(280_000, T).is_some() && !q.asks_for_hands(280_000, T));
        // Windows does not say: then only the long time counts, and nobody asks again and again.
        q.hands(280_000, None);
        assert!(!q.asks_for_hands(281_000, T));
        assert_eq!((q.is_over(281_000, T), q.next(T)), (None, Some(1_801_000)));
        assert!(q.is_over(1_801_000, T).is_some());
    }
}
