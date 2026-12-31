//! The driver objects of the pair. Windows has one for music and one for calls, and a request to connect
//! or to let go goes to both. Finding them takes a look at every sound device of the PC, so it is done
//! ahead, and what was found is kept.
//!
//! Right after waking Windows can list only one of them. Until 0.5.8 that list was kept until the app ended
//! (laptop test 8). So half a list is looked at again, and never replaces a whole one.

/// The number of the music service (A2DP) in the name of its driver object. The other one is for calls.
const MUSIC: &str = "{0000110b-";

pub fn is_music(filter: &str) -> bool {
    filter.to_ascii_lowercase().contains(MUSIC)
}

/// Windows, or a test. `Of` is the pair.
pub trait Sound {
    type Of: Copy + PartialEq;
    type Answer;
    type Error;
    fn find(&self, of: Self::Of) -> Result<Vec<String>, Self::Error>;
    fn send(&self, to: &[String]) -> Result<Vec<Self::Answer>, Self::Error>;
    fn is_ok(answer: &Self::Answer) -> bool;
}

#[derive(Clone)]
pub struct Drivers<Of> {
    of: Option<Of>,
    known: Vec<String>,
}

impl<Of> Default for Drivers<Of> {
    fn default() -> Self {
        Drivers { of: None, known: Vec::new() }
    }
}

impl<Of: Copy + PartialEq> Drivers<Of> {
    pub fn forget(&mut self) {
        self.of = None;
    }

    pub fn of(&self) -> Option<Of> {
        self.of
    }

    /// Music and calls. A pair without a microphone never has both, and is looked up a few times more.
    pub fn is_whole(&self) -> bool {
        self.known.iter().any(|f| is_music(f)) && self.known.iter().any(|f| !is_music(f))
    }

    pub fn look<S: Sound<Of = Of>>(&mut self, sound: &S, of: Of) -> Result<(), S::Error> {
        let mut found = sound.find(of)?;
        if self.of == Some(of) {
            let missing = |f: &String| !found.iter().any(|g| is_music(g) == is_music(f));
            let before: Vec<_> = self.known.drain(..).filter(missing).collect();
            found.extend(before);
            found.sort_by_key(|f| !is_music(f));
        }
        (self.known, self.of) = (found, Some(of));
        Ok(())
    }

    /// Looks again if a half is missing. Returns what is new.
    pub fn complete<S: Sound<Of = Of>>(&mut self, sound: &S, of: Of) -> Vec<String> {
        if self.of == Some(of) && self.is_whole() {
            return Vec::new();
        }
        let before = self.known.clone();
        // Without an answer, the half stays what it was.
        let _ = self.look(sound, of);
        self.known.iter().filter(|f| !before.contains(f)).cloned().collect()
    }

    pub fn ask<S: Sound<Of = Of>>(&mut self, sound: &S, of: Of) -> Result<Vec<S::Answer>, S::Error> {
        let ready = self.of == Some(of) && !self.known.is_empty();
        let answers = if ready { sound.send(&self.known) } else { Ok(Vec::new()) };
        // Never looked up, or no longer true.
        if !answers.as_ref().is_ok_and(|a| a.iter().any(S::is_ok)) {
            self.forget();
            self.look(sound, of)?;
            return sound.send(&self.known);
        }
        // What is known has been asked by now, so nobody waits for this look.
        let more = self.complete(sound, of);
        let mut answers = answers?;
        if !more.is_empty() {
            answers.extend(sound.send(&more)?);
        }
        Ok(answers)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    const MUSIC_PART: &str = r"\\?\bthenum#{0000110b-0000-1000-8000-00805f9b34fb}#music";
    const CALLS_PART: &str = r"\\?\bthhfenum#calls";

    /// What Windows lists now, and what works now.
    struct Pc {
        lists: RefCell<Vec<&'static str>>,
        works: RefCell<Vec<&'static str>>,
        asked: RefCell<Vec<String>>,
        looks: RefCell<usize>,
    }

    impl Pc {
        fn new(parts: &[&'static str]) -> Self {
            Pc { lists: RefCell::new(parts.to_vec()), works: RefCell::new(parts.to_vec()), asked: RefCell::default(), looks: RefCell::new(0) }
        }
        fn has(&self, parts: &[&'static str]) {
            *self.lists.borrow_mut() = parts.to_vec();
            *self.works.borrow_mut() = parts.to_vec();
        }
        fn asked(&self) -> Vec<String> {
            std::mem::take(&mut self.asked.borrow_mut())
        }
        fn looks(&self) -> usize {
            std::mem::take(&mut self.looks.borrow_mut())
        }
    }

    impl Sound for Pc {
        type Of = u8;
        type Answer = bool;
        type Error = ();
        fn find(&self, _: u8) -> Result<Vec<String>, ()> {
            *self.looks.borrow_mut() += 1;
            Ok(self.lists.borrow().iter().map(|s| s.to_string()).collect())
        }
        fn send(&self, to: &[String]) -> Result<Vec<bool>, ()> {
            self.asked.borrow_mut().extend_from_slice(to);
            Ok(to.iter().map(|t| self.works.borrow().iter().any(|w| w == t)).collect())
        }
        fn is_ok(answer: &bool) -> bool {
            *answer
        }
    }

    /// 14:11:23 in the log of 0.5.8 (UTC-3): looked up right after waking, Windows had only the part for music.
    /// That stayed so until the app ended, and each of the five requests to connect took 8.7 to 13.7 s
    /// instead of one.
    #[test]
    fn the_missing_half_is_looked_for_again() {
        for (first, second) in [(MUSIC_PART, CALLS_PART), (CALLS_PART, MUSIC_PART)] {
            let pc = Pc::new(&[first]);
            let mut d = Drivers::default();
            d.look(&pc, 1).unwrap();
            pc.has(&[MUSIC_PART, CALLS_PART]);
            d.ask(&pc, 1).unwrap();
            assert_eq!(pc.asked(), [first, second], "what is known at once, then the other one");
            d.ask(&pc, 1).unwrap();
            assert_eq!(pc.asked().len(), 2);
        }
    }

    /// The app had both, and looks again when Bluetooth is back after a sleep. Half a list is no reason to
    /// forget the other half.
    #[test]
    fn half_a_list_does_not_replace_a_whole_one() {
        let pc = Pc::new(&[MUSIC_PART, CALLS_PART]);
        let mut d = Drivers::default();
        d.look(&pc, 1).unwrap();
        *pc.lists.borrow_mut() = vec![MUSIC_PART];
        d.look(&pc, 1).unwrap();
        d.ask(&pc, 1).unwrap();
        assert_eq!(pc.asked(), [MUSIC_PART, CALLS_PART]);
        // Another pair has nothing to do with it.
        d.look(&pc, 2).unwrap();
        d.ask(&pc, 2).unwrap();
        assert_eq!(pc.asked(), [MUSIC_PART]);
    }

    /// With both, one look is enough for good: it is slow, and he waits.
    #[test]
    fn a_whole_list_is_not_looked_up_again() {
        let pc = Pc::new(&[MUSIC_PART, CALLS_PART]);
        let mut d = Drivers::default();
        d.look(&pc, 1).unwrap();
        for _ in 0..5 {
            d.ask(&pc, 1).unwrap();
        }
        assert_eq!((pc.looks(), pc.asked().len()), (1, 10));
    }

    /// Paired anew: the old names are gone, and nothing of them stays.
    #[test]
    fn what_no_longer_works_goes() {
        let pc = Pc::new(&[MUSIC_PART, CALLS_PART]);
        let mut d = Drivers::default();
        d.look(&pc, 1).unwrap();
        const ANEW: &str = r"\\?\bthenum#{0000110b-0000-1000-8000-00805f9b34fb}#anew";
        pc.has(&[ANEW]);
        d.ask(&pc, 1).unwrap();
        pc.asked();
        d.ask(&pc, 1).unwrap();
        assert_eq!(pc.asked(), [ANEW]);
    }
}
