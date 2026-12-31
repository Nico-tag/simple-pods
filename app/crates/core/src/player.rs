//! May the app pause what plays here? Only when it is what the buds were playing. And did it stop?

use crate::Millis;

/// The sound is off the buds for good this soon before the app hears that they are gone.
const JUST_LOST: Millis = 3_000;

/// Where Windows sends the sound, as far as the app has looked.
#[derive(Clone, Copy, Debug, Default)]
pub struct Outlet {
    to_the_buds: Option<bool>,
    lost_at: Option<Millis>,
}

impl Outlet {
    /// `there`: the buds are still an output of this PC. If not, nobody chose other speakers:
    /// the sound fell out of the buds.
    pub fn looked(&mut self, now: Millis, to_the_buds: bool, there: bool) {
        if to_the_buds {
            self.lost_at = None;
        } else if self.to_the_buds == Some(true) && !there {
            self.lost_at = Some(now);
        }
        self.to_the_buds = Some(to_the_buds);
    }

    pub fn is_known(&self) -> bool {
        self.to_the_buds.is_some()
    }

    /// `lost`: because the pair is gone, not because a bud came out.
    pub fn may_pause(&self, now: Millis, lost: bool) -> bool {
        // When Windows does not say, assume yes: pausing is what the user expects.
        self.to_the_buds.unwrap_or(true) || (lost && self.lost_at.is_some_and(|t| now < t + JUST_LOST))
    }
}

/// Letting go of the pair: the sound driver is asked, and then the link is cut.
pub mod letting_go {
    use crate::Millis;

    /// The link is not cut before the driver has answered, unless that takes longer than this after
    /// the click. It answered within 32 to 127 ms, 20 times.
    ///
    /// 0.5.1 cut after 40 ms in any case. Seven times of 27 the driver was not done by then, and
    /// hung for 10 s. The iPhone then needed 4 to 18 s for the pair, or did not get it. With a driver
    /// that was done it always had the pair after 1.4 to 4.2 s (laptop test 4).
    pub const LIMIT: Millis = 400;
    /// And not before Windows has taken the sound away from the pair, unless that takes longer than
    /// this after the click. So did 0.2.0: 164 to 317 ms after the click, and the iPhone had the pair
    /// within 7.2 s 9 times of 9. Since 0.5.0, which cut at once, it took longer 6 times of 26. That
    /// can be chance (laptop test 5).
    pub const SILENT: Millis = 700;

    /// When to cut, after the click. `answered`: the driver did, after so long. `silent`: the sound
    /// was gone.
    pub fn cut_at(answered: Option<Millis>, silent: Option<Millis>) -> Millis {
        match answered.filter(|t| *t < LIMIT) {
            None => LIMIT,
            Some(t) => silent.unwrap_or(SILENT).clamp(t, SILENT),
        }
    }
}

/// A player can say yes to a pause and play on. In the log of 0.5.0 Chrome did that 4 times of 13;
/// once a second request came by chance, 2.4 s later, and it stopped. So the app looks, and asks again.
/// It ends when the player has stopped for a moment: what plays after that, the user started.
#[derive(Clone, Copy, Debug)]
pub struct Insist {
    since: Millis,
    asked: usize,
}

/// One that obeys has stopped 17 to 29 ms after the request.
const AGAIN_AFTER: [Millis; 5] = [150, 400, 900, 1_800, 3_000];
/// From this one on it is told to stop. Chrome gives a pause to the web page if the page wants it, and
/// the page can do nothing with it. A stop ends the sound in Chrome itself (`Suspend` and `Stop` in
/// chromium/content/browser/media/session/media_session_impl.cc). In the log of 0.5.2 up to 10
/// requests to pause in a row were in vain.
const THEN_STOP: usize = 2;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum After {
    /// Look again in [`Insist::LOOK_EVERY`].
    Wait,
    Ask,
    /// Harder: it cannot be made to go on afterwards.
    Stop,
    GiveUp,
    Stopped,
}

impl Insist {
    pub const LOOK_EVERY: Millis = 50;

    pub fn new(now: Millis) -> Self {
        Insist { since: now, asked: 0 }
    }

    /// It plays, and has not stopped since the first request.
    pub fn still_plays(&mut self, now: Millis) -> After {
        match AGAIN_AFTER.get(self.asked) {
            Some(after) if now < self.since + after => After::Wait,
            Some(_) => {
                self.asked += 1;
                if self.asked > THEN_STOP { After::Stop } else { After::Ask }
            }
            None if now < self.since + AGAIN_AFTER[AGAIN_AFTER.len() - 1] + AGAIN_AFTER[0] => After::Wait,
            None => After::GiveUp,
        }
    }

    /// How often it was asked again.
    pub fn asked(&self) -> usize {
        self.asked
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asks_twice_more_then_stops_it_and_gives_up() {
        let mut i = Insist::new(1_000);
        let said: Vec<_> = (1_000..6_000).step_by(Insist::LOOK_EVERY as usize).map(|t| (t, i.still_plays(t))).filter(|s| s.1 != After::Wait).collect();
        let at: Vec<_> = said.iter().filter(|s| s.1 != After::GiveUp).map(|s| s.0 - 1_000).collect();
        assert_eq!(at, AGAIN_AFTER);
        let harder: Vec<_> = said.iter().take(6).map(|s| s.1).collect();
        assert_eq!(harder, [After::Ask, After::Ask, After::Stop, After::Stop, After::Stop, After::GiveUp]);
        assert_eq!(said[5], (4_150, After::GiveUp));
        assert_eq!(i.asked(), 5);
    }

    #[test]
    fn other_speakers_are_left_alone() {
        let mut o = Outlet::default();
        assert!(o.may_pause(0, false));
        o.looked(0, true, true);
        assert!(o.may_pause(10, false));
        // The user chose other speakers; the buds are still connected.
        o.looked(1_000, false, true);
        assert!(!o.may_pause(1_010, false));
        assert!(!o.may_pause(1_010, true));
    }

    #[test]
    fn what_fell_out_of_the_buds_is_paused_for_a_moment() {
        let mut o = Outlet::default();
        o.looked(0, true, true);
        o.looked(1_000, false, false);
        o.looked(1_050, false, false);
        assert!(o.may_pause(1_100, true));
        // A bud that comes out then says nothing about those speakers.
        assert!(!o.may_pause(1_100, false));
        assert!(!o.may_pause(1_000 + JUST_LOST, true));
    }
}
