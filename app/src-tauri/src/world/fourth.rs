//! What the fourth test on the laptop showed (0.5.1, laptop test 4), told again with
//! the pair of `world.rs`. Each story failed before its fix.

use super::*;
use Command::{Connect, Disconnect};
use Side::{Left, Right};

const MINUTE: Millis = 60_000;

impl Sim {
    fn turns_on(faults: Faults) -> Self {
        let mut s = Sim::worn_with_iphone(faults);
        s.set("take_turns", true);
        s.wait(2_000);
        s
    }
    /// The microphone opens with a short sound, as such programs do.
    fn dictate(&mut self, on: bool) {
        self.note(if on { "he dictates" } else { "he stops dictating" });
        let mut w = self.w.borrow_mut();
        w.dictates = on;
        w.beeps_until = w.now + 700;
    }
    fn they_talk(&mut self, on: bool) {
        self.note(if on { "the other side talks" } else { "the other side is silent" });
        self.w.borrow_mut().they_talk = on;
    }
    fn plays(&self) -> bool {
        self.w.borrow().playing
    }
    fn has(&self) -> Has {
        self.w.borrow().holder
    }
    fn gone_back(&self, since: Millis) -> usize {
        self.count(since, |d| matches!(d, Do::HandBack(_)))
    }
}

// ------------------------------------------------------------------ 1: the microphone

/// The video is paused and the iPhone has them. He dictates, short and long, again and again.
/// Up to 0.5.1 that took them at once and gave them back 20 s later, while he still spoke.
#[test]
fn mic_01_dictation_takes_nothing() {
    let mut s = Sim::turns_on(Faults::default());
    s.play();
    s.wait(20_000);
    s.stop();
    s.wait(30_000);
    assert_eq!(s.has(), Has::Iphone);
    let t = s.now();
    for speaks in [3_000, 20_000, 2 * MINUTE, 900, 45_000] {
        s.dictate(true);
        s.wait(speaks);
        s.dictate(false);
        s.wait(7_000);
    }
    assert_eq!(s.count(t, |_| true), 0, "asked for {:?}", s.w.borrow().asked);
    // The next video takes them, as always.
    s.play();
    s.wait(8_000);
    assert!(s.sound() && s.plays());
}

/// They are here, the video is paused, and he dictates. They stay as long as he speaks, without a
/// chime, and go back once he is done.
#[test]
fn mic_02_dictation_gives_nothing_back() {
    for wait in [1_000, 10_000, 19_000] {
        let mut s = Sim::turns_on(Faults::default());
        s.play();
        s.wait(20_000);
        s.stop();
        s.wait(wait);
        let t = s.now();
        s.dictate(true);
        s.wait(3 * MINUTE);
        assert!(s.sound(), "gone while he spoke, {wait} ms after the video");
        assert_eq!(s.count(t, |_| true), 0);
        s.dictate(false);
        s.wait(30_000);
        assert_eq!(s.has(), Has::Iphone);
        assert_eq!((s.gone_back(t), s.requests(t)), (1, 0));
    }
}

/// A real call: they come once somebody is heard, and stay until it is over, whoever is silent.
#[test]
fn mic_03_a_call_takes_them_once_and_keeps_them() {
    let mut s = Sim::turns_on(Faults::default());
    let t = s.now();
    s.they_talk(false);
    s.call_here(true);
    s.wait(15_000);
    assert_eq!(s.requests(t), 0, "taken before anybody was heard");
    for _ in 0..6 {
        s.they_talk(true);
        s.wait(20_000);
        assert!(s.sound());
        s.they_talk(false);
        s.wait(2 * MINUTE);
        assert!(s.sound(), "gone in the middle of the call");
    }
    s.call_here(false);
    s.wait(30_000);
    assert_eq!(s.has(), Has::Iphone);
    assert_eq!((s.requests(t), s.gone_back(t)), (1, 1), "back and forth");
}

/// 13:17 in the log: connected by his click during a voice call in which nobody spoke. They went
/// back and came again three times.
#[test]
fn mic_04_a_call_does_not_bounce() {
    let mut s = Sim::turns_on(Faults::default());
    s.they_talk(false);
    s.call_here(true);
    s.wait(10_000);
    s.click(Connect);
    s.wait(4_000);
    let t = s.now();
    s.they_talk(true);
    s.wait(4_000);
    s.they_talk(false);
    s.wait(4 * MINUTE);
    assert!(s.sound());
    assert_eq!(s.count(t, |_| true), 0, "asked for {:?}", s.w.borrow().asked);
}

/// His own hand back in a call: they stay with the iPhone until something new starts.
#[test]
fn mic_05_his_hand_back_ends_it_for_this_call() {
    let mut s = Sim::turns_on(Faults::default());
    s.call_here(true);
    s.wait(15_000);
    assert!(s.sound());
    s.click(Disconnect);
    s.wait(5_000);
    let t = s.now();
    for _ in 0..5 {
        s.they_talk(false);
        s.wait(20_000);
        s.they_talk(true);
        s.wait(40_000);
    }
    assert_eq!(s.requests(t), 0, "taken again in the same call");
    assert_eq!(s.has(), Has::Iphone);
    // Another call is something new.
    s.call_here(false);
    s.wait(20_000);
    s.call_here(true);
    s.wait(15_000);
    assert!(s.sound());
}

/// A program that keeps the microphone open all day must not keep the AirPods all day.
#[test]
fn mic_06_an_open_microphone_does_not_hold_them_for_ever() {
    let mut s = Sim::turns_on(Faults::default());
    s.w.borrow_mut().dictates = true;
    s.play();
    s.wait(20_000);
    assert!(s.sound());
    s.stop();
    s.wait(4 * MINUTE);
    assert!(s.sound());
    s.wait(2 * MINUTE);
    assert_eq!(s.has(), Has::Iphone);
    let t = s.now();
    s.wait(10 * MINUTE);
    assert_eq!(s.count(t, |_| true), 0);
}

/// One short text after the other, each with its sound at the start. Together they are not a call.
#[test]
fn mic_07_many_short_texts() {
    for pause in [600, 1_500, 3_000, 4_900] {
        let mut s = Sim::turns_on(Faults::default());
        let t = s.now();
        for _ in 0..12 {
            s.dictate(true);
            s.wait(2_500);
            s.dictate(false);
            s.wait(pause);
        }
        assert_eq!(s.requests(t), 0, "taken, {pause} ms between them");
    }
}

// ------------------------------------------------------------------ 2: after the case

/// One way of putting them away: from the first one in the case, when the second one leaves the
/// ear, when it is in the case, when the lid is shut. In milliseconds, from the log of 0.5.1.
const PUT_AWAY: [(Side, [Millis; 3]); 4] = [
    (Right, [900, 6_240, 6_530]),
    (Left, [1_760, 2_940, 4_370]),
    (Right, [340, 1_240, 2_720]),
    (Right, [2_120, 2_360, 2_600]),
];

impl Sim {
    fn put_away_as_he_does(&mut self, how: usize) {
        let (first, [ear, both, lid]) = PUT_AWAY[how];
        let second = if first == Left { Right } else { Left };
        self.put(first, Hand);
        self.wait(2_000);
        self.lid(true);
        self.put(first, Case);
        self.wait(ear);
        self.put(second, Hand);
        self.wait(both - ear);
        self.put(second, Case);
        self.wait(lid - both);
        self.lid(false);
    }
    fn wears_both(&mut self) {
        self.put(Left, Ear);
        self.wait(400);
        self.put(Right, Ear);
        self.wait(400);
        self.lid(false);
    }
}

/// A video plays here, into the case, a minute's walk, and out again: they work with the iPhone.
/// Not with the laptop's help, for the laptop is not there any more.
#[test]
fn case_01_they_are_with_the_iphone_before_the_lid_is_shut() {
    for turns in [false, true] {
        for how in 0..PUT_AWAY.len() {
            // Worn, it took the iPhone 1.4 to 4.2 s. Without automatic switching the app waits for
            // the second one to leave the ear. The last way leaves half a second then: not enough
            // for a slow iPhone, and nothing can be done about that.
            for takes in [1_400, 2_200, if turns || how != 3 { 4_200 } else { 2_200 }] {
                let mut s = Sim::listening_here(Faults { iphone_takes: Some(takes), ..Faults::default() });
                s.set("take_turns", turns);
                s.put_away_as_he_does(how);
                s.wait(6_000);
                s.walk_away();
                s.wait(MINUTE);
                s.lid(true);
                s.wait(1_500);
                s.wears_both();
                s.wait(5_000);
                assert_eq!(s.has(), Has::Iphone, "turns {turns}, way {how}, taken after {takes}");
            }
        }
    }
}

/// One goes into the case to charge. He goes on with the other one: with a press on play they are
/// back, and stay. Without automatic switching they never left.
#[test]
fn case_02_one_to_charge() {
    for turns in [false, true] {
        for side in [Left, Right] {
            let mut s = Sim::listening_here(Faults::default());
            s.set("take_turns", turns);
            let t = s.now();
            s.put(side, Hand);
            s.wait(1_500);
            s.lid(true);
            s.put(side, Case);
            s.wait(1_000);
            s.lid(false);
            s.wait(6_000);
            s.play();
            s.wait(5_000);
            assert!(s.sound() && s.plays(), "{side:?}, turns {turns}");
            let t = if turns { s.now() } else { t };
            s.wait(5 * MINUTE);
            assert!(s.sound() && s.plays(), "{side:?}, turns {turns}");
            assert_eq!(s.gone_back(t), 0, "{side:?}, turns {turns}");
        }
    }
}

/// The same in a call: it stays, whoever is silent just then.
#[test]
fn case_03_one_to_charge_in_a_call() {
    for turns in [false, true] {
        let mut s = Sim::turns_on(Faults::default());
        s.click(Connect);
        s.wait(4_000);
        s.call_here(true);
        s.wait(20_000);
        s.set("take_turns", turns);
        s.they_talk(false);
        s.wait(3_000);
        let t = s.now();
        s.put(Right, Hand);
        s.wait(1_000);
        s.lid(true);
        s.put(Right, Case);
        s.wait(1_000);
        s.lid(false);
        s.wait(MINUTE);
        assert!(s.sound(), "turns {turns}");
        assert_eq!(s.count(t, |d| !matches!(d, Do::Pause)), 0, "turns {turns}");
    }
}

/// Open again after a few seconds: nobody has them. The iPhone had them last, so the laptop does nothing
/// about that. If they call it late, it sends them on, or hands them back a second time after 25 s.
#[test]
fn case_04_open_again_after_a_few_seconds() {
    for calls_late in [None, Some(4_100), Some(26_000)] {
        for turns in [false, true] {
            let mut s = Sim::listening_here(Faults { calls_late, ..Faults::default() });
            s.set("take_turns", turns);
            s.put_away_as_he_does(0);
            s.wait(13_000);
            let t = s.now();
            s.lid(true);
            s.wait(1_500);
            s.wears_both();
            s.wait(MINUTE);
            assert_eq!(s.requests(t), 0);
            // Sent on after 2 s here. The simulated iPhone never takes them after such a short stay; the
            // real one did once and did not once. What counts: the laptop does not keep them.
            assert_eq!(s.has(), Has::Nobody, "called after {calls_late:?}, turns {turns}");
            // The laptop can always have them.
            s.click(Connect);
            s.wait(5_000);
            assert!(s.sound());
        }
    }
}

/// With "back to the last one that played": the video was here, so they come back here, however
/// short they were in the case, and without a click.
#[test]
fn case_05_back_to_the_last_one() {
    for turns in [false, true] {
        for how in 0..PUT_AWAY.len() {
            for closed_for in [2_000, 13_000, 3 * MINUTE] {
                let mut s = Sim::listening_here(Faults::default());
                s.set("take_turns", turns);
                s.set("back_to_last", true);
                s.put_away_as_he_does(how);
                s.wait(closed_for);
                s.lid(true);
                s.wait(1_500);
                s.wears_both();
                s.wait(8_000);
                assert!(s.sound(), "turns {turns}, way {how}, closed for {closed_for}");
                // It does not start anything by itself.
                assert!(!s.plays());
                s.play();
                s.wait(MINUTE);
                assert!(s.sound() && s.plays());
            }
        }
    }
}

/// The same choice, but the iPhone played last: nothing here takes them.
#[test]
fn case_06_back_to_the_iphone_when_that_was_the_last_one() {
    for closed_for in [13_000, 3 * MINUTE] {
        let mut s = Sim::listening_here(Faults::default());
        s.set("back_to_last", true);
        s.stop();
        s.click(Disconnect);
        s.wait(8_000);
        s.iphone(Iphone::Music);
        s.wait(20_000);
        s.iphone(Iphone::Quiet);
        s.put_away_as_he_does(1);
        s.wait(closed_for);
        let t = s.now();
        s.lid(true);
        s.wait(1_500);
        s.wears_both();
        s.wait(MINUTE);
        assert_eq!(s.count(t, |_| true), 0, "closed for {closed_for}");
    }
}

/// While he puts them away, the second one slips and seems to be in an ear again for a moment. The
/// video went on for a third of a second (14:07:24 and 14:11:23).
#[test]
fn case_07_the_video_does_not_start_again() {
    for slips_after in [300, 700, 1_300] {
        let mut s = Sim::listening_here(Faults::default());
        s.put(Right, Hand);
        s.wait(3_000);
        s.lid(true);
        s.put(Right, Case);
        s.wait(200);
        s.put(Left, Hand);
        s.wait(slips_after);
        s.put(Left, Ear);
        s.wait(600);
        s.put(Left, Hand);
        s.wait(500);
        s.put(Left, Case);
        s.wait(500);
        s.lid(false);
        s.wait(5_000);
        assert_eq!(s.w.borrow().resumes.len(), 0, "after {slips_after}");
    }
}

// ------------------------------------------------------------------ 3: hand back while the iPhone plays

/// However long the driver takes, in the range of his log: the iPhone has them as soon as it can.
#[test]
fn hand_01_the_driver_gets_its_time() {
    for driver in [30, 45, 60, 90, 130, 210, 350] {
        for how in 0..3 {
            let mut s = Sim::listening_here(Faults { driver, ..Faults::default() });
            s.set("take_turns", how > 0);
            if how == 2 {
                s.stop();
                s.wait(20_000);
            } else {
                s.click(Disconnect);
            }
            s.wait(4_500);
            assert_eq!(s.has(), Has::Iphone, "driver {driver}, way {how}");
        }
    }
}

/// 13:21:33: he pressed play just after they were let go, and waited 10.5 s, because the driver of
/// the hand back kept the next request waiting.
#[test]
fn hand_02_play_right_after_a_hand_back() {
    for driver in [35, 90, 10_000] {
        for after in [100, 200, 600, 1_500] {
            let mut s = Sim::listening_here(Faults { driver, ..Faults::default() });
            s.set("take_turns", true);
            s.stop();
            while !s.w.borrow().asked.iter().any(|(_, d)| matches!(d, Do::HandBack(_))) {
                s.wait(10);
            }
            s.wait(after);
            s.play();
            s.wait(6_500);
            assert!(s.sound() && s.plays(), "driver {driver}, play after {after}");
        }
    }
}

/// 13:30: he pauses the video, takes the iPhone and starts music there. He should not hear 20 s of
/// it from the iPhone's speaker.
#[test]
fn hand_03_the_iphone_is_in_use() {
    // With the screen on it does not say that it plays, and 10 s have to pass.
    for (locked, picked_up, plays_after, gone_after) in [(true, 500, 2_000, 6_500), (true, 4_000, 7_000, 10_500), (false, 500, 2_000, 13_500), (false, 4_000, 7_000, 13_500)] {
        let mut s = Sim::listening_here(Faults::default());
        s.set("take_turns", true);
        s.stop();
        s.wait(picked_up);
        s.w.borrow_mut().phone_in_hand = true;
        s.w.borrow_mut().phone_locked = locked;
        s.wait(plays_after - picked_up);
        s.iphone(Iphone::Music);
        s.wait(gone_after - plays_after);
        assert_eq!(s.has(), Has::Iphone, "locked {locked}, plays after {plays_after}");
        let t = s.now();
        s.wait(MINUTE);
        assert_eq!((s.has(), s.w.borrow().iphone, s.requests(t)), (Has::Iphone, Iphone::Music, 0));
    }
}

/// The iPhone is in his hand while he watches, talks or dictates here, or for a short pause: that is
/// no reason.
#[test]
fn hand_04_the_iphone_in_the_hand_is_no_reason_by_itself() {
    let mut s = Sim::listening_here(Faults::default());
    s.set("take_turns", true);
    s.w.borrow_mut().phone_in_hand = true;
    let t = s.now();
    s.wait(3 * MINUTE);
    for _ in 0..4 {
        s.stop();
        // A look at a message.
        s.wait(8_500);
        s.play();
        s.wait(8_000);
    }
    s.stop();
    s.wait(1_000);
    s.dictate(true);
    s.wait(MINUTE);
    s.dictate(false);
    s.wait(1_000);
    s.play();
    s.wait(5_000);
    // A bud out of the ear: he is about to go on.
    s.put(Right, Hand);
    s.wait(MINUTE);
    s.put(Right, Ear);
    s.wait(5_000);
    assert!(s.sound() && s.plays());
    assert_eq!(s.gone_back(t), 0);
}

// ------------------------------------------------------------------ 4: ear pause

/// The right one tells its own exit with its next broadcast. In his log 43 to 50 of them were heard
/// in a minute, and the longest silence was 5 s: 2 to 3 s until the pause.
#[test]
fn ear_01_a_pause_within_a_second() {
    for seed in 0..40 {
        let mut s = Sim::listening_here(Faults { worn_gap: 1_300, lost: 20, ..Faults::default() });
        s.w.borrow_mut().rnd = 77 + seed * 15_485_863;
        for _ in 0..4 {
            // At any moment between two broadcasts. The bud's own change comes with the next one.
            s.wait(5_000 + seed as Millis * 37);
            let told = s.w.borrow().next_frame[1];
            s.put(Right, Hand);
            s.w.borrow_mut().next_frame[1] = told;
            s.wait(1_000);
            assert!(!s.plays(), "seed {seed}: still plays after a second");
            let told = s.w.borrow().next_frame[1];
            s.put(Right, Ear);
            s.w.borrow_mut().next_frame[1] = told;
            s.wait(1_700);
            assert!(s.plays(), "seed {seed}: does not go on");
        }
    }
}

// ------------------------------------------------------------------ 5: the picture stays fluid

/// He starts a video, and the pair comes. Up to 0.5.1 the app stopped the video until then, on
/// purpose: 0.7 to 2.3 s of a frozen picture.
#[test]
fn video_01_never_stops_while_the_pair_comes() {
    for paging in [300, 1_000, 3_000, 10_500] {
        let mut s = Sim::turns_on(Faults { paging, ..Faults::default() });
        s.play();
        let t = s.now();
        while s.now() < t + paging + 2_000 {
            s.wait(100);
            assert!(s.plays(), "paging {paging}: the picture froze after {} ms", s.now() - t);
        }
        assert!(s.sound());
        let w = s.w.borrow();
        assert_eq!((w.pauses.len(), w.resumes.len()), (0, 0));
        // The price: until the pair is here it is heard from the laptop.
        assert!(w.aloud <= paging + 1_000, "paging {paging}: {} ms aloud", w.aloud);
    }
}

// ------------------------------------------------------------------ 6: Connect, and then nothing yet

/// 13:21:12 he pressed Connect, looked for a video, and at 13:21:33 they went back, 184 ms before
/// it started.
#[test]
fn connect_01_time_to_find_a_video() {
    for looks_for in [15_000, 19_900, 20_200, 25_000, 54_000] {
        let mut s = Sim::turns_on(Faults::default());
        s.click(Connect);
        s.wait(4_000);
        let t = s.now();
        s.wait(looks_for);
        assert_eq!(s.gone_back(t), 0, "gone while he looked, {looks_for}");
        s.play();
        s.wait(3_000);
        assert!(s.sound() && s.plays());
        // From here on the rule is the usual one.
        s.wait(30_000);
        s.stop();
        s.wait(18_000);
        assert!(s.sound());
        s.wait(8_000);
        assert_eq!(s.has(), Has::Iphone);
    }
}

/// He pressed Connect and forgot about it. They do not stay for good.
#[test]
fn connect_02_not_for_ever() {
    let mut s = Sim::turns_on(Faults::default());
    s.click(Connect);
    s.wait(55_000);
    assert!(s.sound());
    s.wait(15_000);
    assert_eq!(s.has(), Has::Iphone);
}

// ------------------------------------------------------------------ the test sheet

/// The test on the laptop, step by step, with every number it promises.
#[test]
fn sheet_01_the_test_sheet() {
    for (paging, driver) in [(600, 35), (2_500, 90), (4_000, 10_000)] {
        let mut s = Sim::turns_on(Faults { paging, driver, ..Faults::default() });
        // 3: dictation. Nothing moves.
        let t = s.now();
        s.dictate(true);
        s.wait(15_000);
        s.dictate(false);
        s.wait(3_000);
        assert_eq!(s.requests(t), 0, "3");
        // 4: a video. The picture never stops.
        s.play();
        for _ in 0..80 {
            s.wait(100);
            assert!(s.plays(), "4, paging {paging}: it froze");
        }
        assert!(s.sound(), "4, paging {paging}");
        s.wait(4_000);
        // 5: pause it, and music on the iPhone at once.
        s.stop();
        s.wait(2_000);
        s.iphone(Iphone::Music);
        s.wait(28_000);
        assert_eq!(s.has(), Has::Iphone, "5, driver {driver}");
        // 6: Connect, and time to find a video.
        s.iphone(Iphone::Quiet);
        s.wait(3_000);
        let t = s.now();
        s.click(Connect);
        s.wait(30_000);
        s.play();
        s.wait(3_000);
        assert!(s.sound() && s.plays() && s.gone_back(t) == 0, "6, paging {paging}");
        // 8: a minute in the case, away from the laptop.
        s.put_away_as_he_does(0);
        s.wait(3_000);
        s.walk_away();
        s.wait(MINUTE);
        s.lid(true);
        s.wait(1_500);
        s.wears_both();
        s.wait(5_000);
        assert_eq!(s.has(), Has::Iphone, "8, driver {driver}");
    }
}
