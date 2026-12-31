//! The test of 0.5.8 on the laptop.

use super::*;
use Command::{Connect, Disconnect};

const MINUTE: Millis = 60_000;

fn runs(usual: u32) -> u32 {
    std::env::var("PODS_RUNS").ok().and_then(|n| n.parse().ok()).unwrap_or(usual)
}

fn laptop(calls_on_waking: Option<Millis>) -> Faults {
    Faults { says_asleep: true, calls_on_waking, calls_after_radio_only: true, ..Faults::default() }
}

/// Here for a while, with "Take back when it wakes" as given. "Hand back when this PC sleeps" is on, as
/// it is unless he switches it off.
fn here(back_on_wake: bool, faults: Faults) -> Sim {
    let mut s = Sim::with_turns(false, faults);
    s.set("back_on_wake", back_on_wake);
    s.connect_and_wait();
    s.wait(5 * MINUTE);
    s
}

impl Sim {
    /// Lid shut, the iPhone has them and does something, lid open, and he types his password.
    fn lid_shut_and_open(&mut self, iphone: Iphone) {
        self.sleep_while(10 * MINUTE, |w| {
            w.iphone_has_them();
            w.iphone = iphone;
        });
        self.types(10_000);
    }
}

// ------------------------------------------------------------------ "Take back when it wakes"

/// "when i opened the lid again it connected back to the laptop": Windows had called them after the app
/// had switched Bluetooth off and on for the sleep. Worn, they need no such switch.
#[test]
fn wake_01_off_the_iphone_keeps_them() {
    for says_asleep in [true, false] {
        for says_awake_after in [Some(300), None] {
            for iphone in [Iphone::Quiet, Iphone::Music] {
                let mut s = here(false, Faults { says_asleep, says_awake_after, ..laptop(Some(8_000)) });
                let t = s.now();
                s.lid_shut_and_open(iphone);
                s.wait(MINUTE);
                assert_eq!((s.whose(), s.requests(t), s.sound()), (Has::Iphone, 0, false), "{iphone:?}");
            }
        }
    }
}

/// If Windows calls them all the same, they stay: "prefiero que lo sostenga y que queden los auriculares en
/// la laptop". Never to the laptop and back.
#[test]
fn wake_11_never_back_and_forth() {
    for after in [500, 3_000, 9_000, 31_000] {
        for says_asleep in [true, false] {
            let mut s = here(false, Faults { says_asleep, calls_after_radio_only: false, ..laptop(Some(after)) });
            s.lid_shut_and_open(Iphone::Quiet);
            let t = s.now();
            s.wait(5 * MINUTE);
            assert_eq!((s.whose(), s.sound(), s.hand_backs(t)), (Has::Laptop, true, 0), "{after} ms");
            s.click(Disconnect);
            s.wait(MINUTE);
            assert_eq!(s.whose(), Has::Iphone);
        }
    }
}

/// A video ran on the speakers when he closed the lid, and goes on when he opens it. He did not start it.
#[test]
fn wake_10_what_went_on_through_the_sleep() {
    let mut s = Sim::with_turns(false, laptop(Some(3_000)));
    s.connect_and_wait();
    s.wait(MINUTE);
    s.click(Disconnect);
    s.wait(MINUTE);
    s.play();
    s.wait(MINUTE);
    s.lid_shut_and_open(Iphone::Quiet);
    s.wait(MINUTE);
    assert_eq!((s.whose(), s.is_playing()), (Has::Iphone, true));
}

/// The same when they had been with the iPhone before the sleep, and whatever the switch for it says:
/// nothing was here that could come back.
#[test]
fn wake_02_not_what_was_not_here() {
    for on in [false, true] {
        for on_sleep in [false, true] {
            let mut s = Sim::with_turns(false, laptop(Some(3_000)));
            s.set("back_on_wake", on);
            s.set("hand_back_on_sleep", on_sleep);
            s.connect_and_wait();
            s.wait(MINUTE);
            s.click(Disconnect);
            s.wait(MINUTE);
            let t = s.now();
            s.lid_shut_and_open(Iphone::Quiet);
            s.wait(MINUTE);
            assert_eq!((s.whose(), s.requests(t)), (Has::Iphone, 0), "back {on}, on sleep {on_sleep}");
        }
    }
}

/// Switched on: handed back for the sleep, and here again after it. Whether Windows calls them or not.
#[test]
fn wake_03_on_they_come_back() {
    for (on_sleep, says_asleep) in [(true, true), (false, true), (true, false), (false, false)] {
        for calls in [None, Some(500), Some(6_000)] {
            let mut s = here(true, Faults { says_asleep, ..laptop(calls) });
            s.set("hand_back_on_sleep", on_sleep);
            s.lid_shut_and_open(Iphone::Quiet);
            s.wait(5_000);
            assert!(s.sound(), "on sleep {on_sleep}, {calls:?}");
            let t = s.now();
            s.wait(5 * MINUTE);
            assert_eq!((s.whose(), s.hand_backs(t)), (Has::Laptop, 0));
        }
    }
}

/// Never out of music or a call, not even when Windows does it.
#[test]
fn wake_04_on_not_from_music_or_a_call() {
    for calls in [None, Some(3_000), Some(9_000)] {
        for iphone in [Iphone::Music, Iphone::Call] {
            let mut s = here(true, laptop(calls));
            let t = s.now();
            s.lid_shut_and_open(iphone);
            s.wait(MINUTE);
            assert_eq!((s.whose(), s.requests(t)), (Has::Iphone, 0), "{calls:?}, {iphone:?}");
        }
    }
}

/// The app gave them back by itself, because nobody was here, and then the PC fell asleep. He did not send
/// them away, so they come back. Put into the case in between, they don't.
#[test]
fn wake_05_after_auto_hand_back() {
    for case in [false, true] {
        let mut s = here(true, laptop(None));
        s.set("auto_hand_back", true);
        s.set("unused_minutes", 1);
        s.wait(2 * MINUTE);
        assert_eq!(s.whose(), Has::Iphone);
        if case {
            s.puts_them_away();
            s.wait(MINUTE);
            s.lid(true);
            s.wait(700);
            s.put(Side::Right, Ear);
            s.put(Side::Left, Ear);
            s.wait(5_000);
        }
        s.lid_shut_and_open(Iphone::Quiet);
        s.wait(5_000);
        assert_eq!(s.sound(), !case);
    }
}

/// His click counts for more than the switch.
#[test]
fn wake_06_off_but_he_wants_them() {
    for after in [100, 2_000, 5_000] {
        let mut s = here(false, laptop(Some(3_000)));
        s.sleep_while(10 * MINUTE, |w| w.iphone_has_them());
        s.wait(after);
        s.click(Connect);
        s.wait(MINUTE);
        assert!(s.sound(), "{after} ms");
    }
}

/// No iPhone, only this PC: Windows' own way is left alone, or nobody would have them.
#[test]
fn wake_07_nobody_else_uses_them() {
    let mut s = Sim::new(Faults { iphone_takes: None, calls_after_radio_only: false, ..laptop(Some(3_000)) });
    s.lid(true);
    s.wait(1_500);
    s.put(Side::Right, Ear);
    s.put(Side::Left, Ear);
    s.wait(500);
    s.lid(false);
    s.connect_and_wait();
    s.wait(MINUTE);
    s.sleep(10 * MINUTE);
    s.wait(MINUTE);
    assert_eq!((s.whose(), s.sound()), (Has::Laptop, true));
}

/// Much later it is no longer the waking: what comes then was his choice in Windows.
#[test]
fn wake_08_only_right_after_waking() {
    let mut s = here(false, laptop(None));
    s.sleep_while(10 * MINUTE, |w| w.iphone_has_them());
    s.wait(2 * MINUTE);
    s.w.borrow_mut().plan(10, Ev::WindowsTakesBack);
    s.wait(MINUTE);
    assert!(s.sound());
}

// ------------------------------------------------------------------ "Take when something plays here"

fn takes(faults: Faults) -> Sim {
    let mut s = Sim::with_turns(false, faults);
    s.set("take_for_media", true);
    s.wait(2_000);
    s
}

/// Worn, the iPhone is silent, and a video starts here: they come, and the video goes on meanwhile. They
/// stay when it is over. Off, nothing happens.
#[test]
fn media_01_a_video_starts() {
    for on in [true, false] {
        let mut s = takes(Faults::default());
        s.set("take_for_media", on);
        let t = s.now();
        s.play();
        s.wait(6_000);
        assert_eq!((s.sound(), s.requests(t - 1), s.is_playing()), (on, on as usize, true));
        s.stop();
        s.wait(5 * MINUTE);
        assert_eq!((s.sound(), s.hand_backs(t)), (on, 0));
    }
}

/// Not out of music or a call on the iPhone, not when they are not in his ears.
#[test]
fn media_02_not_from_the_iphone_and_only_worn() {
    for iphone in [Iphone::Music, Iphone::Call, Iphone::Ringing] {
        let mut s = takes(Faults::default());
        s.iphone(iphone);
        s.wait(5_000);
        s.play();
        s.wait(MINUTE);
        assert_eq!((s.whose(), s.w.borrow().asked.len()), (Has::Iphone, 0), "{iphone:?}");
    }
    let mut s = takes(Faults::default());
    s.puts_them_away();
    s.wait(MINUTE);
    let t = s.now();
    s.play();
    s.wait(MINUTE);
    assert_eq!(s.requests(t), 0, "in the case");
}

/// A microphone never does it: dictation, a call, or a call in a program that also says that it plays.
#[test]
fn media_03_never_for_a_microphone() {
    let mut s = takes(Faults::default());
    s.w.borrow_mut().dictates = true;
    s.wait(MINUTE);
    s.w.borrow_mut().dictates = false;
    s.wait(MINUTE);
    s.call_here(true);
    s.wait(5 * MINUTE);
    assert_eq!(s.w.borrow().asked.len(), 0);
    s.play();
    s.wait(MINUTE);
    assert_eq!(s.w.borrow().asked.len(), 0, "in a call");
    // A program that takes dictation stops the player and starts it again. That is no start.
    let mut s = Sim::with_turns(false, Faults::default());
    s.play();
    s.wait(10_000);
    s.set("take_for_media", true);
    s.wait(5_000);
    s.w.borrow_mut().dictates = true;
    s.wait(2_000);
    s.stop();
    s.wait(10_000);
    s.w.borrow_mut().dictates = false;
    s.wait(300);
    s.play();
    s.wait(MINUTE);
    assert_eq!(s.w.borrow().asked.len(), 0, "after dictation");
}

/// He hands them back. A player that says yes to the pause and plays on, or wavers, does not fetch them.
/// What he starts later does.
#[test]
fn media_04_after_hand_back() {
    for plays_on in [0, 1, 3, 9] {
        let mut s = takes(Faults::default());
        s.play();
        s.wait(MINUTE);
        s.w.borrow_mut().faults.plays_on = plays_on;
        let t = s.now();
        s.press();
        s.wait(700);
        s.w.borrow_mut().playing = false;
        s.wait(400);
        s.w.borrow_mut().playing = true;
        s.wait(300);
        s.w.borrow_mut().playing = false;
        s.wait(20_000);
        assert_eq!((s.whose(), s.requests(t)), (Has::Iphone, 0), "{plays_on}");
        s.play();
        s.wait(6_000);
        assert!(s.sound(), "{plays_on}");
    }
}

/// With Auto hand back: they go when he is away, and come when he plays something again.
#[test]
fn media_05_with_auto_hand_back() {
    let mut s = takes(Faults::default());
    s.set("auto_hand_back", true);
    s.set("unused_minutes", 1);
    for _ in 0..3 {
        s.play();
        s.wait(2 * MINUTE);
        assert_eq!(s.whose(), Has::Laptop);
        s.stop();
        s.wait(2 * MINUTE);
        assert_eq!(s.whose(), Has::Iphone);
    }
}

/// Windows is slow, as in the test of 0.5.7: it waits for it, as after a click.
#[test]
fn media_06_a_slow_windows() {
    let mut s = takes(Faults { sound_after_link: 20_800, ..Faults::default() });
    s.play();
    s.wait(35_000);
    assert!(s.sound());
    assert!(!s.story().contains(&Phase::ConnectFailed));
}

/// Opening the laptop is not pressing play, also with this switch on.
#[test]
fn media_07_not_by_waking() {
    let mut s = takes(laptop(Some(3_000)));
    s.play();
    s.wait(5 * MINUTE);
    let t = s.now();
    s.lid_shut_and_open(Iphone::Quiet);
    s.wait(MINUTE);
    assert_eq!((s.whose(), s.requests(t)), (Has::Iphone, 0));
    s.play();
    s.wait(6_000);
    assert!(s.sound());
}

/// All of it at once, with the two switches on or off. Whatever happens: nothing is taken out of music or a
/// call but by his click, a microphone alone takes nothing. After a sleep the iPhone keeps them unless
/// Bluetooth was off for it, and what Windows brings here stays: never here and back again.
#[test]
fn chaos_the_two_switches() {
    for seed in 0..runs(150) {
        let (wakes, takes) = (seed % 2 == 1, seed / 2 % 2 == 1);
        let mut s = Sim::with_turns(false, Faults {
            lost: seed % 5 * 12,
            says_asleep: seed % 3 != 1,
            says_awake_after: (seed % 7 != 4).then_some(300),
            stays_connected_asleep: seed % 8 < 3,
            no_link_news: seed % 5 == 2,
            calls_on_waking: (seed % 4 != 3).then_some(300 + seed as Millis % 40 * 300),
            calls_after_radio_only: seed % 8 != 6,
            sound_after_link: if seed % 9 == 3 { 12_000 } else { 300 },
            plays_on: (seed % 6 == 5) as u8 * 2,
            iphone_takes: Some(1_000 + seed as Millis % 100 * 40),
            ..Faults::default()
        });
        s.w.borrow_mut().rnd = seed.wrapping_mul(15_485_863) | 3;
        s.set("back_on_wake", wakes);
        s.set("take_for_media", takes);
        s.set("hand_back_on_sleep", seed % 5 != 1);
        s.set("auto_hand_back", seed % 3 == 0);
        eprintln!("==== seed {seed}");
        let (mut clicked, mut theirs) = (0, false);
        for _ in 0..30 {
            let (what, ms) = {
                let mut w = s.w.borrow_mut();
                (w.random(20), 50 + w.random(12_000) as Millis)
            };
            match what {
                0..=2 => s.play(),
                3 | 4 => s.stop(),
                5 => {
                    s.click(Connect);
                    clicked = s.now();
                }
                6 | 7 => s.click(Disconnect),
                8 | 9 => s.iphone([Iphone::Quiet, Iphone::Music, Iphone::Call][ms as usize % 3]),
                10..=13 => {
                    s.stop();
                    // Shorter than that and without a word from Windows, nobody knows of it.
                    s.w.borrow_mut().was_off = false;
                    s.sleep(MINUTE + ms * 20);
                    theirs = s.whose() == Has::Iphone;
                }
                14 => {
                    s.put(Side::Right, Hand);
                    s.wait(ms % 3_000);
                    s.put(Side::Right, Ear);
                }
                15 => {
                    s.w.borrow_mut().dictates = true;
                    s.wait(ms);
                    s.w.borrow_mut().dictates = false;
                }
                16 => {
                    s.call_here(true);
                    s.wait(ms);
                    s.call_here(false);
                }
                17 => {
                    s.puts_them_away();
                    s.wait(ms);
                    s.lid(true);
                    s.put(Side::Right, Ear);
                    s.put(Side::Left, Ear);
                    s.wait(1_000);
                    s.lid(false);
                }
                _ => s.wait(ms * 5),
            }
            let (calls, music) = (s.w.borrow().taken_from_call.len(), s.w.borrow().taken_from_music.len());
            s.wait(ms);
            {
                let w = s.w.borrow();
                // Until they have said so, nobody can know: up to 4 s without a word, and 1 s to connect.
                let excused = |at: &Millis| *at < clicked + 35_000 || *at < w.iphone_since + 5_000;
                assert!(w.taken_from_call[calls..].iter().all(excused), "seed {seed}: from a call at {:?}", w.taken_from_call);
                assert!(w.taken_from_music[music..].iter().all(excused), "seed {seed}: from music at {:?}", w.taken_from_music);
            }
            if (10..=13).contains(&what) && !wakes && theirs {
                let t = s.now();
                s.wait(MINUTE);
                let brought = s.w.borrow().was_off || seed % 8 == 6;
                assert!(brought || s.whose() != Has::Laptop, "seed {seed}: here after a sleep");
                assert_eq!(s.hand_backs(t), 0, "seed {seed}: here and back again");
            }
        }
        s.stop();
        s.iphone(Iphone::Quiet);
        s.wait(5 * MINUTE);
        assert!(matches!(s.phase(), Phase::Idle | Phase::HandedBack), "seed {seed}: stuck in {:?}", s.phase());
    }
}

// ------------------------------------------------------------------ what the window says after a hand back

/// "that longer messege should come up later if it detects that the airpods are on limbo". While they are
/// on their way it says only that they are being handed back.
#[test]
fn text_01_no_advice_while_they_are_on_their_way() {
    for takes in [1_000, 5_000, 12_000, 19_000] {
        for misses_before in [0, 1, 2] {
            let mut s = Sim::with_turns(false, Faults { iphone_misses: misses_before, ..Faults::default() });
            for _ in 0..misses_before {
                s.connect_and_wait();
                s.wait(20_000);
                s.press();
                s.wait(40_000);
            }
            s.w.borrow_mut().faults.iphone_takes = Some(takes);
            s.connect_and_wait();
            s.wait(20_000);
            s.press();
            while s.whose() != Has::Iphone || s.phase() == Phase::HandingBack {
                s.wait(100);
                let v = s.view();
                assert!(!v.waits && !(v.stuck && v.phase == Phase::HandingBack), "{takes} ms, {misses_before} misses before");
            }
        }
    }
}

/// Nobody comes: then it does say so, and the second time in a row what ended it.
#[test]
fn text_02_and_then_it_helps() {
    let mut s = Sim::with_turns(false, Faults { stuck: true, ..Faults::default() });
    for round in 0..2 {
        s.connect_and_wait();
        s.wait(20_000);
        s.press();
        s.wait(7_000);
        assert!(!s.view().lingers);
        s.wait(15_000);
        assert!(s.view().lingers && !s.view().waits && !s.view().stuck, "too soon");
        s.wait(3_000);
        assert_eq!((s.view().waits, s.view().stuck), (true, round == 1));
        s.wait(12_000);
        assert_eq!((s.phase(), s.view().stuck), (Phase::Released, round == 1));
    }
}
