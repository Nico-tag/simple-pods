//! A PC that sleeps or shuts
//! down hands them back, worn as well, unless he switched that off. And a desktop, which has no lid,
//! must not lose the Bluetooth that its keyboard needs to wake it.
//!
//! In his log there is one sleep with them connected (0.5.4, 4424, 5 s): they stayed. What the iPhone
//! does after a hand back in the last second before a sleep, no log shows yet.

use super::*;
use Command::Connect;

const MINUTE: Millis = 60_000;

fn laptop() -> Faults {
    Faults { calls_from_case: true, says_asleep: true, stays_connected_asleep: true, iphone_takes: Some(5_000), ..Faults::default() }
}

fn desktop() -> Faults {
    Faults { desktop: true, door_stuck: false, ..laptop() }
}

impl Sim {
    fn off_once(&self) -> bool {
        self.w.borrow().was_off
    }
    /// In his ears next to the sleeping laptop, and 2 s after its lid he puts them into their case. The
    /// iPhone was not quick enough, so they call whoever had them last.
    fn sleep_and_put_away(&mut self, ms: Millis) {
        self.sleep_while(ms, |w| {
            if w.holder == Has::Nobody && w.last == Has::Laptop {
                w.drop_plans(&[Ev::IphoneTakes]);
                if w.answers && w.radio_on {
                    w.note("the sleeping laptop answers the closed case");
                    (w.holder, w.link, w.sound, w.came_at) = (Has::Laptop, true, true, w.now);
                } else {
                    w.iphone_has_them();
                }
            }
        });
    }
}

/// The laptop's lid with both in the ears: after half an hour, after 40 s, and 3 s after Connect. No
/// waiting then: later there is nobody to let go. That soon the iPhone of `world.rs` does not take them
/// (the six misses in laptop test 6, point 3), but this PC does not keep them either.
#[test]
fn sleep_11_the_iphone_has_them() {
    for stay in [30 * MINUTE, 40_000, 3_000] {
        let mut s = Sim::with_turns(false, laptop());
        s.connect_and_wait();
        s.wait(stay);
        let t = s.now();
        s.sleep(10 * MINUTE);
        let whose = if stay < 14_500 { Has::Nobody } else { Has::Iphone };
        assert_eq!((s.hand_backs(t - 1), s.whose()), (1, whose), "here for {stay} ms");
        s.wait(MINUTE);
        // Awake again it leaves them there, and Bluetooth is on.
        assert_eq!((s.whose(), s.sound(), s.requests(t), s.w.borrow().radio_on), (whose, false, 0, true));
        s.click(Connect);
        s.wait(5_000);
        assert!(s.sound());
    }
}

/// A video plays. It is paused with them, and does not start by itself in the morning, not aloud and
/// not with the first Connect.
#[test]
fn sleep_12_what_plays_stops() {
    let mut s = Sim::with_turns(false, laptop());
    s.connect_and_wait();
    s.play();
    s.wait(5 * MINUTE);
    s.sleep(8 * 60 * MINUTE);
    s.wait(20_000);
    assert!(!s.is_playing() && s.w.borrow().leaked <= 500, "{} ms aloud", s.w.borrow().leaked);
    s.click(Connect);
    s.wait(10_000);
    assert!(s.sound() && !s.is_playing());
}

/// The switch is off: they stay, as they did at 4424, and nothing is switched for the sleep.
#[test]
fn sleep_13_or_they_stay() {
    let mut s = Sim::with_turns(false, Faults { door_stuck: false, ..laptop() });
    s.set("hand_back_on_sleep", false);
    s.connect_and_wait();
    s.wait(MINUTE);
    let t = s.now();
    s.deliver(Msg::Sleeping);
    assert!(s.answers(), "they could not come back");
    s.sleep(5_000);
    s.wait(5_000);
    assert_eq!((s.hand_backs(t - 1), s.sound(), s.off_once()), (0, true, false));
    // The case is another matter: that is putting them away.
    s.puts_them_away();
    s.wait(1_300);
    s.sleep_and_wear(MINUTE);
    assert_eq!(s.whose(), Has::Iphone);
}

/// First the laptop's lid, then the case, before the iPhone was there: the sleeping laptop answers. From
/// 0.5.7 to 0.7.0 Bluetooth was off against that, at the price of `wake_01` and of slow Connects. Those are
/// the seconds after the lid only: known and accepted. They stay then, and the button gives them back.
#[test]
fn sleep_14_and_then_into_the_case() {
    let mut s = Sim::with_turns(false, laptop());
    s.connect_and_wait();
    s.wait(MINUTE);
    s.sleep_and_put_away(10 * MINUTE);
    s.wait(MINUTE);
    assert!(!s.off_once());
    assert_eq!((s.whose(), s.sound()), (Has::Laptop, true));
    s.click(Command::Disconnect);
    s.wait(MINUTE);
    assert_eq!((s.whose(), s.sound()), (Has::Iphone, false));
}

/// Still on the way here when the lid shuts.
#[test]
fn sleep_15_while_they_connect() {
    for after in [100, 600, 1_100, 1_400] {
        let mut s = Sim::with_turns(false, laptop());
        s.click(Connect);
        s.wait(after);
        s.sleep(10 * MINUTE);
        s.wait(10_000);
        assert!(!s.sound() && s.whose() != Has::Laptop, "asleep {after} ms after Connect: {:?}", s.whose());
        assert!(s.w.borrow().radio_on);
    }
}

/// The iPhone has them anyway: a sleep is no reason to do anything.
#[test]
fn sleep_16_not_here() {
    let mut s = Sim::with_turns(false, laptop());
    s.wait(MINUTE);
    let t = s.now();
    s.sleep(MINUTE);
    s.wait(5_000);
    assert_eq!((s.hand_backs(t - 1), s.whose(), s.off_once()), (0, Has::Iphone, false));
}

// ------------------------------------------------------------------ a desktop

/// Asleep it hands them back as well. Its mouse and keyboard may be on Bluetooth and have to wake it:
/// Bluetooth stays on, and it goes on taking calls.
#[test]
fn desktop_01_sleep() {
    for case_first in [false, true] {
        let mut s = Sim::with_turns(false, desktop());
        s.connect_and_wait();
        s.wait(MINUTE);
        if case_first {
            s.puts_them_away();
            s.wait(1_000);
        }
        s.deliver(Msg::Sleeping);
        s.wait(1_000);
        assert!(s.answers() && s.w.borrow().radio_on && !s.sound(), "the keyboard cannot wake it");
        s.sleep(10 * MINUTE);
        assert!(!s.off_once());
        if !case_first {
            assert_eq!(s.whose(), Has::Iphone);
        }
    }
}

/// Shut down, started anew or signed out. What plays is paused first, or it would go on aloud.
#[test]
fn desktop_02_shutting_down() {
    for faults in [desktop(), laptop()] {
        let mut s = Sim::with_turns(false, faults);
        s.connect_and_wait();
        s.play();
        s.wait(MINUTE);
        let t = s.now();
        s.shut_down();
        assert_eq!((s.hand_backs(t - 1), s.off_once()), (1, false));
        assert!(!s.is_playing());
        s.wait(10_000);
        assert_eq!(s.whose(), Has::Iphone);
    }
    let mut s = Sim::with_turns(false, desktop());
    s.set("hand_back_on_sleep", false);
    s.connect_and_wait();
    s.wait(MINUTE);
    let t = s.now();
    s.shut_down();
    assert_eq!(s.hand_backs(t - 1), 0);
}

// ------------------------------------------------------------------ he walks away

/// Out of reach with a video on. It is paused; nobody lets go, for there is no link left to do it with.
/// Back in reach nothing starts by itself. Who has them out there is not told here: no log has it.
#[test]
fn away_01_out_of_reach() {
    let mut s = Sim::with_turns(false, desktop());
    s.connect_and_wait();
    s.play();
    s.wait(MINUTE);
    let t = s.now();
    s.walk_away();
    s.wait(MINUTE);
    assert_eq!((s.audio(), s.is_playing(), s.hand_backs(t)), (Audio::Disconnected, false, 0));
    assert!(s.w.borrow().leaked <= 500);
    s.come_back();
    s.wait(MINUTE);
    assert_eq!((s.is_playing(), s.requests(t)), (false, 0));
}
