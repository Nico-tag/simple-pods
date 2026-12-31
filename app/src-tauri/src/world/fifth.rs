//! What the fifth test on the laptop showed (0.5.2, laptop test 5), told again with the
//! pair of `world.rs`. Each story failed before its fix.

use super::*;
use Command::Connect;
use Side::{Left, Right};

const MINUTE: Millis = 60_000;

impl Sim {
    pub(super) fn with_turns(on: bool, faults: Faults) -> Self {
        let mut s = Sim::worn_with_iphone(faults);
        s.set("take_turns", on);
        s.wait(2_000);
        s
    }
    pub(super) fn whose(&self) -> Has {
        self.w.borrow().holder
    }
    pub(super) fn is_playing(&self) -> bool {
        self.w.borrow().playing
    }
    pub(super) fn answers(&self) -> bool {
        self.w.borrow().answers
    }
    pub(super) fn hand_backs(&self, since: Millis) -> usize {
        self.count(since, |d| matches!(d, Do::HandBack(_)))
    }
    /// Until the iPhone has them, or for so long. Returns how long it took.
    pub(super) fn until_the_iphone_has_them(&mut self, limit: Millis) -> Option<Millis> {
        let t = self.now();
        while self.now() < t + limit {
            if self.whose() == Has::Iphone {
                return Some(self.now() - t);
            }
            self.wait(100);
        }
        None
    }
    pub(super) fn connect_and_wait(&mut self) {
        self.press();
        while !self.sound() {
            self.wait(100);
        }
    }
    /// One after the other, as his hands do it, and the lid 1.5 s later.
    pub(super) fn puts_them_away(&mut self) {
        self.lid(true);
        self.wait(600);
        self.put(Right, Hand);
        self.wait(1_700);
        self.put(Right, Case);
        self.put(Left, Hand);
        self.wait(1_200);
        self.put(Left, Case);
        self.wait(700);
        self.lid(false);
    }
}

// ------------------------------------------------------------------ 1: the button

/// The test sheet's first step: ten times Connect and Hand Back, the click 1 to 12 s after they
/// came. In 0.5.2 his three clicks came after 1.8, 3.5 and 8.2 s, and all three failed.
#[test]
fn hand_01_ten_in_a_row() {
    for turns in [true, false] {
        let mut s = Sim::with_turns(turns, Faults::default());
        for (i, after) in [1_800, 3_500, 8_200, 1_000, 12_000, 6_300, 2_500, 9_900, 11_600, 5_000].into_iter().enumerate() {
            s.connect_and_wait();
            s.wait(after);
            s.press();
            let took = s.until_the_iphone_has_them(20_000);
            println!("no. {}, clicked {after} ms after they came: the iPhone has them {took:?} ms later", i + 1);
            assert!(took.is_some(), "no. {} with take turns {turns}", i + 1);
            s.wait(3_000);
        }
    }
}

/// He clicks, and the video stops at once. The window says that they go in a few seconds.
#[test]
fn hand_02_the_click_is_seen_at_once() {
    let mut s = Sim::with_turns(true, Faults::default());
    s.connect_and_wait();
    s.play();
    s.wait(3_000);
    s.press();
    s.wait(200);
    assert!(!s.is_playing(), "it plays on");
    assert_eq!((s.phase(), s.view().holding), (Phase::Disconnecting, true));
    assert!(s.until_the_iphone_has_them(18_000).is_some());
    assert!(!s.view().holding);
}

/// Here for longer, they go at the click, as before.
#[test]
fn hand_03_at_once_after_a_while() {
    let mut s = Sim::with_turns(true, Faults::default());
    s.connect_and_wait();
    s.wait(17_000);
    let t = s.now();
    s.press();
    s.wait(100);
    assert_eq!(s.hand_backs(t - 1), 1);
    assert!(s.until_the_iphone_has_them(4_000).is_some());
}

/// The iPhone misses it. After 24 s the window says that he can pick them there, and the app keeps its
/// hands off them: see `button_01` in `sixth.rs`.
#[test]
fn hand_04_the_iphone_misses_it() {
    let mut s = Sim::with_turns(true, Faults { iphone_misses: 1, ..Faults::default() });
    s.connect_and_wait();
    s.play();
    s.wait(30_000);
    let t = s.now();
    s.press();
    s.wait(25_000);
    assert!(s.view().waits, "{:?}", s.phase());
    s.wait(5 * MINUTE);
    assert_eq!((s.whose(), s.requests(t), s.is_playing()), (Has::Nobody, 0, false));
    s.picks_on_the_iphone();
    s.wait(2_000);
    s.connect_and_wait();
    s.wait(20_000);
    s.press();
    assert!(s.until_the_iphone_has_them(5_000).is_some());
}

/// "Your other device has them" is only said when it has. In 0.5.2 the window said it at 16:21:57,
/// and 10 ms later the laptop had them.
#[test]
fn hand_12_done_only_when_it_is() {
    let plain = Faults::default;
    for (n, faults) in [
        plain(),
        Faults { iphone_misses: 1, ..plain() },
        Faults { iphone_takes: Some(9_000), calls_from_case: true, door_stuck: true, ..plain() },
        Faults { iphone_takes: None, calls_from_case: true, door_stuck: true, ..plain() },
        Faults { iphone_takes: None, calls_from_case: true, door_stuck: true, link_told_after: 700, ..plain() },
    ]
    .into_iter()
    .enumerate()
    {
        for (stay, case) in [(2_000, false), (20_000, false), (30_000, true)] {
            let mut s = Sim::with_turns(false, faults.clone());
            s.connect_and_wait();
            s.wait(stay);
            if case { s.puts_them_away() } else { s.press() }
            for _ in 0..900 {
                s.wait(50);
                // Shut in the case they fall asleep with the iPhone as their last one.
                let true_now = s.whose() == Has::Iphone || s.whose() == Has::Nobody && s.w.borrow().last == Has::Iphone;
                assert!(s.phase() != Phase::HandedBack || true_now, "faults {n}, stay {stay}, case {case}: {:?} has them", s.whose());
            }
        }
    }
}

/// Each one leaves a line in the log that says all that could decide how it went.
#[test]
fn hand_13_a_line_for_each() {
    let mut s = Sim::with_turns(false, Faults { calls_from_case: true, ..Faults::default() });
    s.connect_and_wait();
    s.wait(4_000);
    s.press();
    s.wait(2 * MINUTE);
    s.connect_and_wait();
    s.wait(30_000);
    s.puts_them_away();
    s.wait(MINUTE);
    let log = std::fs::read_to_string(s.dir.join("simple-pods.log")).unwrap();
    let lines: Vec<_> = log.lines().filter_map(|l| l.split_once("HAND BACK ").map(|p| p.1)).collect();
    println!("{lines:#?}");
    assert_eq!(lines.len(), 2, "one line each");
    assert!(lines[0].starts_with("1, the button: came by Connect from the other device 4."), "{}", lines[0]);
    for part in ["let go after 11.", "driver: music ok", "link down after 1", "the other device had them after"] {
        assert!(lines[0].contains(part), "{part} is missing: {}", lines[0]);
    }
    assert!(lines[1].starts_with("2, the case or by itself: came by Connect from the other device 3"), "{}", lines[1]);
}

/// He picks them on the iPhone himself while the app still waits: then it leaves them there.
#[test]
fn hand_06_his_own_choice_on_the_iphone() {
    let mut s = Sim::with_turns(true, Faults { iphone_misses: 1, ..Faults::default() });
    s.connect_and_wait();
    s.wait(20_000);
    let t = s.now();
    s.press();
    s.wait(12_000);
    s.w.borrow_mut().iphone_has_them();
    s.wait(3 * MINUTE);
    assert_eq!((s.whose(), s.requests(t)), (Has::Iphone, 0));
}

/// In the seconds before they go he starts a video. With automatic switching that keeps them, as it
/// would have taken them again; without it his click counts.
#[test]
fn hand_07_a_video_in_the_last_moment() {
    for turns in [true, false] {
        let mut s = Sim::with_turns(turns, Faults::default());
        s.connect_and_wait();
        s.wait(2_000);
        s.press();
        s.wait(4_000);
        s.play();
        s.wait(30_000);
        assert_eq!(s.sound(), turns);
        assert_eq!(s.is_playing(), turns);
    }
}

/// He starts something in those seconds, and they are gone before their time: out of range, Bluetooth
/// off, or taken by the iPhone. What they played must not go on aloud. Found by `chaos_nothing_gets_stuck`.
#[test]
fn hand_10_gone_before_their_time() {
    for how in 0..3 {
        let mut s = Sim::with_turns(false, Faults::default());
        s.connect_and_wait();
        s.wait(2_000);
        s.press();
        s.wait(4_000);
        s.play();
        s.wait(2_000);
        match how {
            0 => s.walk_away(),
            1 => s.bluetooth(false),
            _ => s.picks_on_the_iphone(),
        }
        s.wait(20_000);
        assert!(!s.is_playing(), "way {how}");
        let leaked = s.w.borrow().leaked;
        assert!(leaked <= 200, "way {how}: {leaked} ms aloud");
    }
}

/// The case does not wait: they go with the first one in it, also in those seconds.
#[test]
fn hand_08_puts_them_away_meanwhile() {
    let mut s = Sim::with_turns(true, Faults { calls_from_case: true, door_stuck: false, ..Faults::default() });
    s.connect_and_wait();
    s.wait(2_000);
    s.press();
    s.wait(1_000);
    let t = s.now();
    s.puts_them_away();
    assert_eq!(s.hand_backs(t), 1);
    s.wait(10_000);
    assert_eq!(s.whose(), Has::Nobody, "asleep");
    assert_eq!(s.w.borrow().last, Has::Iphone);
}

// ------------------------------------------------------------------ 2: the case and the lid

/// 16:21:52 and 16:25:11: let go in time, and 3 s after the lid was shut the pair called the laptop.
/// It answered, and held them until they slept.
#[test]
fn case_01_the_laptop_does_not_answer() {
    let mut s = Sim::with_turns(true, Faults { calls_from_case: true, door_stuck: false, iphone_takes: Some(9_000), ..Faults::default() });
    s.connect_and_wait();
    s.play();
    s.wait(30_000);
    s.puts_them_away();
    s.wait(3_900);
    assert_eq!(s.whose(), Has::Iphone);
    s.wait(MINUTE);
    assert!(s.answers(), "deaf for ever");
    s.lid(true);
    s.wait(3_000);
    assert_eq!(s.whose(), Has::Iphone);
}

/// His main use: into the case, the laptop's lid shut, and on again some time later. With automatic
/// switching and without, and with the laptop's lid shut at once or after 10 s.
#[test]
fn case_02_and_the_laptop_asleep() {
    for turns in [true, false] {
        for then in [1_500, 10_000] {
            let faults = Faults { calls_from_case: true, iphone_takes: Some(9_000), says_asleep: true, stays_connected_asleep: true, ..Faults::default() };
            let mut s = Sim::with_turns(turns, faults);
            s.connect_and_wait();
            s.play();
            s.wait(30_000);
            s.puts_them_away();
            s.wait(then);
            s.sleep_and_wear(25_000);
            s.wait(500);
            assert_eq!(s.whose(), Has::Iphone, "take turns {turns}, laptop shut after {then} ms");
            s.wait(MINUTE);
            assert!(!s.sound() && s.answers());
        }
    }
}

/// Windows refuses, so the laptop does answer. Then it cuts at once, and the window never says that
/// the other device has them while the laptop does (16:21:57.012).
#[test]
fn case_03_if_windows_refuses() {
    let mut s = Sim::with_turns(true, Faults { calls_from_case: true, iphone_takes: None, door_stuck: true, ..Faults::default() });
    s.connect_and_wait();
    s.wait(30_000);
    s.puts_them_away();
    let t = s.now();
    let mut held = 0;
    for _ in 0..80 {
        s.wait(100);
        held += u64::from(s.w.borrow().link) * 100;
    }
    println!("the laptop had the link for {held} ms");
    assert!(held <= 200 && s.count(t, |d| matches!(d, Do::DropLink(_))) > 0);
    assert_ne!(s.phase(), Phase::HandedBack);
}

/// The laptop slept, and they are in his ears with nobody (16:35:52). Awake again, it leaves them alone.
#[test]
fn case_04_nobody_has_them_after_the_sleep() {
    let mut s = Sim::with_turns(false, Faults { says_asleep: true, ..Faults::default() });
    s.connect_and_wait();
    s.wait(8_000);
    s.puts_them_away();
    s.wait(3_000);
    // Then the iPhone does not come for them either.
    s.w.borrow_mut().faults.iphone_takes = None;
    let t = s.now();
    s.sleep_and_wear(23_000);
    s.wait(MINUTE);
    assert_eq!((s.whose(), s.requests(t)), (Has::Nobody, 0));
}

/// Opened, they are the iPhone's: the laptop does not answer in the first seconds. It answers again
/// after that, and at once if he presses Connect.
#[test]
fn case_05_the_door_opens_again() {
    let mut s = Sim::with_turns(true, Faults { door_stuck: false, ..Faults::default() });
    s.connect_and_wait();
    s.wait(30_000);
    s.puts_them_away();
    s.wait(MINUTE);
    s.w.borrow_mut().last = Has::Laptop;
    s.lid(true);
    s.wait(300);
    assert!(!s.answers());
    s.wait(3_500);
    assert_eq!(s.whose(), Has::Iphone);
    s.wait(8_000);
    assert!(s.answers());
    s.lid(false);
    s.wait(MINUTE);
    s.lid(true);
    s.wait(300);
    assert!(!s.answers());
    s.click(Connect);
    s.wait(50);
    assert!(s.answers());
}

/// Windows says that it goes to sleep and then does not, or never says that it is awake again.
#[test]
fn case_06_never_deaf_for_long() {
    for says in [Some(300), None] {
        let mut s = Sim::with_turns(true, Faults { door_stuck: false, says_asleep: true, says_awake_after: says, ..Faults::default() });
        s.sleep(20 * MINUTE);
        // Without a word from Windows it could still be asleep.
        s.wait(if says.is_some() { 2_000 } else { 7_000 });
        assert!(s.answers());
    }
    let mut s = Sim::with_turns(true, Faults { door_stuck: false, ..Faults::default() });
    s.w.borrow_mut().scanning = false;
    s.deliver(Msg::Sleeping);
    assert!(!s.answers());
    s.wait(MINUTE + 6_000);
    assert!(s.answers());
}

// ------------------------------------------------------------------ 3: the video in the case
// The other half of it, an old word from the left one, is in crates/core/tests/laptop_052.rs.

/// 16:43:00: Chrome said yes to eleven requests to pause and played on.
#[test]
fn video_01_a_player_that_does_not_listen() {
    let mut s = Sim::with_turns(true, Faults { deaf_to_pause: true, ..Faults::default() });
    s.connect_and_wait();
    s.play();
    s.wait(30_000);
    s.put(Right, Hand);
    s.wait(2_500);
    assert!(!s.is_playing(), "it plays on, 2.5 s after the bud came out");
    s.play();
    s.wait(5_000);
    s.puts_them_away();
    assert!(!s.is_playing(), "it plays on, and both are in the case");
}

// ------------------------------------------------------------------ 5: after Connect

/// 16:02:32: connected, and nothing played. He waited for two minutes and thought it was broken.
#[test]
fn connect_01_a_minute_and_no_more() {
    let mut s = Sim::with_turns(true, Faults::default());
    s.connect_and_wait();
    s.wait(55_000);
    assert!(s.sound());
    s.wait(10_000);
    assert_eq!(s.whose(), Has::Iphone);
}

// ------------------------------------------------------------------ the test sheet

/// The test on the laptop, step by step, with a pair that does what it did on the laptop.
#[test]
fn sheet_01_the_test_sheet() {
    let as_seen = Faults { calls_from_case: true, says_asleep: true, stays_connected_asleep: true, iphone_takes: Some(4_500), ..Faults::default() };
    let mut s = Sim::worn_with_iphone(as_seen);
    // 1. Ten times: Connect, "Connected", Hand Back, "Your other device has them". Five times at once,
    // five times after a video of 20 s.
    for round in 1..=10 {
        s.connect_and_wait();
        s.wait(1_500);
        if round > 5 {
            s.play();
            s.wait(20_000);
        }
        s.press();
        s.wait(300);
        assert!(!s.is_playing(), "round {round}: the video plays on");
        let took = s.until_the_iphone_has_them(25_000);
        println!("1, round {round}: {took:?}");
        while s.phase() != Phase::HandedBack {
            assert_ne!(s.phase(), Phase::Released, "round {round}");
            s.wait(100);
        }
        s.wait(1_500);
    }
    // 2. A video for 30 s, into the case, the laptop's lid at once; 30 s later in the ears. Twice.
    for _ in 0..2 {
        s.connect_and_wait();
        s.play();
        s.wait(30_000);
        s.puts_them_away();
        assert!(!s.is_playing(), "the video plays on");
        s.wait(2_000);
        s.sleep_and_wear(30_000);
        s.wait(1_000);
        assert_eq!(s.whose(), Has::Iphone);
        s.wait(20_000);
        assert!(!s.sound());
    }
    // 3. Connected, and a video that ends: they stay until he hands them back.
    s.connect_and_wait();
    s.play();
    s.wait(20_000);
    s.stop();
    s.wait(3 * MINUTE);
    assert!(s.sound(), "let go without being asked");
    // 4. Each one out and in, three times, while the video plays. The one that speaks pauses it.
    s.play();
    s.wait(10_000);
    for side in [Right, Left, Right, Left, Right, Left] {
        s.put(side, Hand);
        s.wait(5_000);
        println!("4, {side:?} out: {}", if s.is_playing() { "plays on" } else { "paused" });
        s.put(side, Ear);
        s.wait(5_000);
        assert!(s.is_playing(), "{side:?} is back, and it does not play");
    }
}
