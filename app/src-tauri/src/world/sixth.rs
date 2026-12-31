//! What the sixth test on the laptop showed (0.5.4, laptop test 6), told again with the
//! pair of `world.rs`. This Windows refuses to take no calls, as the real one did 29 times of 29.
//! Each story failed before its fix, except where it says so.

use super::*;
use Command::Connect;

const MINUTE: Millis = 60_000;

fn as_on_the_laptop() -> Faults {
    Faults { calls_from_case: true, says_asleep: true, stays_connected_asleep: true, iphone_takes: Some(9_000), ..Faults::default() }
}

impl Sim {
    fn radio(&self) -> bool {
        self.w.borrow().radio_on
    }
}

// ------------------------------------------------------------------ the case, then the laptop's lid

/// 01:52:19 and 01:55:08: here for 24 minutes and for 40 s, into the case, the laptop's lid shut 3.8
/// and 2.8 s later. They call the laptop out of the closed case 3 to 5 s after they were let go, and
/// there it was falling asleep. In his ears, both times nobody had them.
#[test]
fn lid_01_the_iphone_has_them() {
    for (stay, then, asleep) in [(24 * MINUTE, 1_300, 114_000), (40_000, 500, 81_000), (40_000, 6_000, 81_000), (3_000, 500, 8 * 60 * MINUTE)] {
        for turns in [false, true] {
            let mut s = Sim::with_turns(turns, as_on_the_laptop());
            s.connect_and_wait();
            s.wait(stay);
            s.puts_them_away();
            s.wait(then);
            s.sleep_and_wear(asleep);
            assert_eq!(s.whose(), Has::Iphone, "here for {stay} ms, laptop shut {then} ms after the case");
            s.wait(5_000);
            assert!(s.radio(), "Bluetooth stays off");
            assert_eq!((s.whose(), s.sound()), (Has::Iphone, false));
            // And the laptop can have them again.
            s.click(Connect);
            s.wait(5_000);
            assert!(s.sound());
        }
    }
}

/// Bluetooth is only switched off for the sleep when they would call this PC: not when the iPhone has
/// them, not while they are to stay connected here, and not without another device.
#[test]
fn lid_02_only_when_it_helps() {
    let mut s = Sim::with_turns(false, as_on_the_laptop());
    s.set("hand_back_on_sleep", false);
    s.connect_and_wait();
    s.sleep(MINUTE);
    assert!(!s.w.borrow().was_off, "still connected");
    s.wait(20_000);
    s.press();
    assert!(s.until_the_iphone_has_them(20_000).is_some());
    s.wait(5_000);
    s.sleep(MINUTE);
    assert!(!s.w.borrow().was_off, "the iPhone has them");

    let mut s = Sim::new(Faults { iphone_takes: None, ..as_on_the_laptop() });
    s.lid(true);
    s.wait(1_000);
    s.put(Side::Right, Ear);
    s.put(Side::Left, Ear);
    s.lid(false);
    s.wait(3_000);
    s.connect_and_wait();
    s.wait(30_000);
    s.puts_them_away();
    s.sleep(MINUTE);
    assert!(!s.w.borrow().was_off, "there is no other device");
}

/// He had switched Bluetooth off himself: then it stays off.
#[test]
fn lid_03_his_own_switch() {
    let mut s = Sim::with_turns(false, as_on_the_laptop());
    s.connect_and_wait();
    s.wait(30_000);
    s.puts_them_away();
    s.bluetooth(false);
    s.wait(1_000);
    s.sleep(MINUTE);
    s.wait(MINUTE);
    assert!(!s.radio());
}

/// Asleep, a PC like his lets programs run for a moment now and then, and does not say so (assumed).
/// It must not take calls then. If it is awake for good and Windows never says it, Bluetooth comes
/// back all the same.
#[test]
fn lid_04_a_moment_awake_in_the_night() {
    let mut s = Sim::with_turns(false, Faults { says_awake_after: None, ..as_on_the_laptop() });
    s.connect_and_wait();
    s.wait(30_000);
    s.puts_them_away();
    s.sleep(20 * MINUTE);
    s.wait(1_000);
    assert!(!s.radio());
    s.w.borrow_mut().faults.says_asleep = false;
    s.sleep_and_wear(20 * MINUTE);
    assert_eq!(s.whose(), Has::Iphone);
    s.wait(15_000);
    assert!(s.radio(), "Bluetooth stays off");
}

/// Windows does not let the app switch Bluetooth: then it asks to take no calls, as before.
#[test]
fn lid_05_if_that_is_refused() {
    let mut s = Sim::with_turns(false, Faults { radio_refused: true, door_stuck: false, ..as_on_the_laptop() });
    s.connect_and_wait();
    s.wait(30_000);
    s.puts_them_away();
    s.wait(1_000);
    s.sleep_and_wear(MINUTE);
    assert_eq!(s.whose(), Has::Iphone);
    s.wait(20_000);
    assert!(s.radio() && s.answers());
}

/// The laptop does not sleep after all, or only for a second: Bluetooth is back soon.
#[test]
fn lid_06_never_off_for_long() {
    for ms in [100, 5_000] {
        let mut s = Sim::with_turns(false, as_on_the_laptop());
        s.connect_and_wait();
        s.wait(30_000);
        s.puts_them_away();
        s.sleep(ms);
        s.wait(3_000);
        assert!(s.radio(), "after a sleep of {ms} ms");
    }
    let mut s = Sim::with_turns(false, as_on_the_laptop());
    s.connect_and_wait();
    s.wait(30_000);
    s.puts_them_away();
    s.deliver(Msg::Sleeping);
    s.wait(1_000);
    assert!(!s.radio());
    s.wait(MINUTE + 5_000);
    assert!(s.radio(), "Windows said that it would sleep, and did not");
}

/// The laptop stays open and awake: Windows makes it answer the closed case, and it lets go at once.
/// Out of the case they may call it once more, and it passes them on. Whether the iPhone takes them
/// after such a short visit is not told here: it did at 16:24:32 and did not at 16:47:14, in the log
/// of 0.5.2. Held before this round as well.
#[test]
fn lid_07_the_laptop_stays_awake() {
    let mut s = Sim::with_turns(false, as_on_the_laptop());
    s.connect_and_wait();
    s.wait(30_000);
    s.puts_them_away();
    s.wait(MINUTE);
    assert_eq!(s.whose(), Has::Nobody);
    let t = s.now();
    s.lid(true);
    s.wait(700);
    s.put(Side::Right, Ear);
    s.put(Side::Left, Ear);
    s.wait(5_000);
    assert_eq!((s.whose(), s.requests(t), s.radio(), s.w.borrow().was_off), (Has::Nobody, 0, true, false));
}

/// The app or the laptop starts anew while nobody has them, as in the stretch of 02:05:35. It has not
/// heard of an iPhone since then, but it did before.
#[test]
fn lid_08_it_remembers_that_there_is_an_iphone() {
    let mut s = Sim::with_turns(false, as_on_the_laptop());
    s.connect_and_wait();
    s.wait(20_000);
    s.w.borrow_mut().faults.iphone_takes = None;
    s.press();
    s.wait(40_000);
    s.start_the_app_again();
    s.wait(5_000);
    s.w.borrow_mut().faults.iphone_takes = Some(9_000);
    s.connect_and_wait();
    s.wait(30_000);
    s.puts_them_away();
    s.wait(1_300);
    s.sleep_and_wear(MINUTE);
    assert_eq!((s.whose(), s.w.borrow().was_off), (Has::Iphone, true));
}

// ------------------------------------------------------------------ the button, when nobody takes them

/// 02:01:39 to 02:05:35: connected while nobody had them, and handed back five times in a row, none of
/// them to anybody. The app's own second try was one of the five. It takes them out of his ears again
/// just when he would pick them on the iPhone, so there is none any more. After 24 s the window says
/// what helps.
#[test]
fn button_01_no_second_try() {
    let mut s = Sim::with_turns(false, as_on_the_laptop());
    s.connect_and_wait();
    s.wait(5 * MINUTE);
    s.w.borrow_mut().faults.iphone_takes = None;
    let t = s.now();
    s.press();
    s.wait(24_500);
    assert!(s.view().waits, "{:?}", s.phase());
    s.wait(9 * MINUTE);
    assert_eq!((s.hand_backs(t - 1), s.requests(t)), (1, 0));
}

/// Handed back with the button, worn, this PC goes on taking calls: 7 of 8 went well that way, and no
/// log shows a call from them there.
#[test]
fn button_02_the_door_is_left_alone() {
    let mut s = Sim::with_turns(false, Faults { door_stuck: false, ..as_on_the_laptop() });
    s.connect_and_wait();
    s.wait(20_000);
    s.press();
    for _ in 0..200 {
        s.wait(50);
        assert!(s.answers());
    }
}

/// The line in the log says who had them before they came, so that the next log can tell whether that
/// matters.
#[test]
fn button_03_the_log_says_who_had_them() {
    let mut s = Sim::with_turns(false, as_on_the_laptop());
    s.connect_and_wait();
    s.wait(20_000);
    s.w.borrow_mut().faults.iphone_takes = None;
    s.press();
    s.wait(40_000);
    s.connect_and_wait();
    s.wait(20_000);
    s.press();
    s.wait(2 * MINUTE);
    let log = std::fs::read_to_string(s.dir.join("simple-pods.log")).unwrap();
    let lines: Vec<_> = log.lines().filter_map(|l| l.split_once("HAND BACK ").map(|p| p.1)).collect();
    println!("{lines:#?}");
    assert!(lines[0].contains("from the other device"), "{}", lines[0]);
    assert!(lines[1].contains("from nobody"), "{}", lines[1]);
}

/// From 01:52 to 02:18 nobody took them, eleven hand backs in a row. The app started anew at 02:14, and
/// he picked them on the iPhone in between: at 02:15:00 and 02:16:59 they were not taken again. Then
/// he picked them there once more, closed them in the case for 41 s, and all four after went well. The
/// window says so after the second time.
#[test]
fn button_04_twice_in_a_row() {
    let mut s = Sim::with_turns(false, Faults { stuck: true, ..as_on_the_laptop() });
    s.connect_and_wait();
    s.wait(20_000);
    s.press();
    s.wait(25_000);
    assert!(s.view().waits && !s.view().stuck, "once can happen");
    s.wait(8_000);
    assert_eq!((s.phase(), s.view().stuck), (Phase::Released, false));
    s.picks_on_the_iphone();
    s.wait(5_000);
    s.connect_and_wait();
    assert!(!s.view().stuck);
    s.wait(35_000);
    s.press();
    s.wait(22_000);
    assert!(!s.view().stuck, "it may still come");
    s.wait(3_000);
    assert!(s.view().stuck);
    s.wait(8_000);
    assert_eq!((s.phase(), s.view().stuck), (Phase::Released, true));
    s.puts_them_away();
    s.wait(41_000);
    assert!(!s.view().stuck);
    s.lid(true);
    s.wait(700);
    s.put(Side::Right, Ear);
    s.put(Side::Left, Ear);
    s.wait(5_000);
    s.picks_on_the_iphone();
    s.connect_and_wait();
    s.wait(20_000);
    s.press();
    assert!(s.until_the_iphone_has_them(12_000).is_some());
    assert!(!s.view().stuck);
}
