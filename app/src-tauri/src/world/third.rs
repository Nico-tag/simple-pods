//! What the third test on the laptop showed (0.5.0, laptop test 3), told again with
//! the pair of `world.rs`. Each story failed before its fix.

use super::*;
use Command::{Connect, Disconnect};
use Side::{Left, Right};

const MINUTE: Millis = 60_000;

impl Sim {
    fn holder(&self) -> Has {
        self.w.borrow().holder
    }
    /// Both out of the ears and into the case, and the lid shut, as fast as in his log: 1.3 to
    /// 3.5 s from the first one to the lid.
    fn put_away(&mut self) {
        self.lid(true);
        self.put(Right, Case);
        self.wait(1_600);
        self.put(Left, Hand);
        self.wait(300);
        self.put(Left, Case);
        self.wait(300);
        self.lid(false);
    }
    fn hand_backs_since(&self, t: Millis) -> usize {
        self.count(t, |d| matches!(d, Do::HandBack(_)))
    }
    fn warmed(&self) -> usize {
        self.count(0, |d| matches!(d, Do::Warm(_)))
    }
}

// ------------------------------------------------------------------ 1: the case

/// Used on the laptop, put away, opened again: the iPhone has them, without a touch. With and
/// without automatic switching, with music on and off, soon and much later. Shut for 4 to 20 s is a
/// matter of its own: `case_04` in fourth.rs.
#[test]
fn case_01_after_the_case_the_iphone_has_them() {
    for turns in [false, true] {
        for playing in [false, true] {
            for (takes, closed_for) in [(1_200, 3_000), (2_400, 25_000), (3_000, 30_000), (2_400, 10 * MINUTE)] {
                let mut s = Sim::listening_here(Faults { iphone_takes: Some(takes), door_stuck: false, ..Faults::default() });
                s.set("take_turns", turns);
                if !playing {
                    s.stop();
                    s.wait(3_000);
                }
                s.put_away();
                s.wait(closed_for);
                let t = s.now();
                s.lid(true);
                // Too late for the lid, they come here first and are sent on.
                s.wait(7_000);
                assert_eq!(s.holder(), Has::Iphone, "turns {turns}, playing {playing}, taken after {takes}, closed for {closed_for}");
                s.put(Left, Ear);
                s.put(Right, Ear);
                s.wait(1_000);
                s.lid(false);
                s.wait(MINUTE);
                assert_eq!(s.holder(), Has::Iphone);
                assert_eq!(s.requests(t), 0);
            }
        }
    }
}

/// The iPhone was too slow, or the lid too fast. Opened again, the pair calls the laptop, which
/// had it last. Nobody here asked for it: on to the iPhone.
#[test]
fn case_02_a_pair_that_comes_by_itself_is_sent_on() {
    for turns in [false, true] {
        let mut s = Sim::listening_here(Faults { iphone_takes: Some(9_000), door_stuck: false, ..Faults::default() });
        s.set("take_turns", turns);
        s.put_away();
        s.wait(20_000);
        assert_eq!(s.holder(), Has::Nobody);
        s.w.borrow_mut().faults.iphone_takes = Some(2_000);
        s.lid(true);
        s.wait(9_000);
        assert_eq!(s.holder(), Has::Iphone, "turns {turns}");
        s.put(Left, Ear);
        s.put(Right, Ear);
        s.wait(2 * MINUTE);
        assert_eq!(s.holder(), Has::Iphone);
        assert!(s.w.borrow().resumes.is_empty());
    }
}

/// He looks at the battery. That must not pull the pair out of its case (1493 and 1545 s), nor end
/// the iPhone's music (1657 s).
#[test]
fn case_03_looking_at_the_window_changes_nothing() {
    let mut s = Sim::listening_here(Faults { iphone_takes: Some(9_000), ..Faults::default() });
    s.put_away();
    s.wait(5_500);
    s.open_window();
    s.wait(4_000);
    assert_eq!(s.holder(), Has::Nobody, "pulled out of the case");
    assert_eq!(s.warmed(), 0);

    let mut s = Sim::worn_with_iphone(Faults::default());
    s.iphone(Iphone::Music);
    s.wait(5_000);
    s.open_window();
    s.wait(20_000);
    assert_eq!((s.holder(), s.w.borrow().iphone), (Has::Iphone, Iphone::Music));
}

/// Connected from the card, taken out, put in the ears: they stay here, in whatever order the two
/// tell it. The one still in the case goes on saying "both in the case" for a moment.
#[test]
fn case_04_connected_from_the_case_they_stay() {
    for seed in 0..60 {
        let mut s = Sim::new(Faults::default());
        s.w.borrow_mut().rnd = 31 + seed * 7919;
        s.lid(true);
        s.wait(1_500);
        s.click(Connect);
        s.wait(3_000);
        assert!(s.sound());
        let t = s.now();
        for (side, pause) in [(Left, 150 + seed as Millis * 40), (Right, 2_500 - seed as Millis * 40)] {
            s.put(side, Hand);
            s.wait(pause);
            s.put(side, Ear);
            s.wait(pause);
        }
        s.lid(false);
        s.wait(15_000);
        assert!(s.sound(), "seed {seed}");
        assert_eq!(s.hand_backs_since(t), 0, "seed {seed}");
    }
}

/// One goes into the case to charge, and he listens on with the other.
#[test]
fn case_05_one_in_the_case_is_not_put_away() {
    for side in [Left, Right] {
        let other = if side == Left { Right } else { Left };
        let mut s = Sim::listening_here(Faults::default());
        s.lid(true);
        s.put(side, Hand);
        s.wait(500);
        s.put(side, Case);
        s.wait(1_000);
        s.lid(false);
        s.wait(2_000);
        if !s.w.borrow().playing {
            s.play();
        }
        s.wait(MINUTE);
        assert!(s.sound(), "{side:?}");
        // Out of the ear for a moment, much later: a pause, not the end.
        s.put(other, Hand);
        s.wait(5_000);
        assert!(s.sound() && !s.w.borrow().playing, "{side:?}");
        s.put(other, Ear);
        s.wait(3_000);
        assert!(s.sound() && s.w.borrow().playing, "{side:?}");
    }
}

/// A video plays on the laptop's speakers when the pair comes by itself. It has nothing to do with
/// that, and goes on.
#[test]
fn case_06_what_plays_here_goes_on() {
    let mut s = Sim::listening_here(Faults { iphone_takes: Some(9_000), door_stuck: false, ..Faults::default() });
    s.stop();
    s.put_away();
    s.wait(20_000);
    s.play();
    s.wait(5_000);
    s.w.borrow_mut().faults.iphone_takes = Some(2_000);
    s.lid(true);
    s.wait(9_000);
    assert_eq!(s.holder(), Has::Iphone);
    assert!(s.w.borrow().playing, "his video was stopped");
}

/// He connects them in Windows' own settings a while after opening: that is somebody's wish.
#[test]
fn case_07_a_connection_made_in_windows_stays() {
    let mut s = Sim::new(Faults::default());
    s.lid(true);
    s.wait(1_000);
    s.put(Left, Ear);
    s.put(Right, Ear);
    s.wait(10_000);
    s.types(5_000);
    s.w.borrow_mut().event(Ev::WindowsTakesBack);
    s.wait(2 * MINUTE);
    assert!(s.sound());
}

/// The card comes with every opening, also when the lid counter started again (1063 and 1818 s).
#[test]
fn case_08_a_card_for_every_opening() {
    for seed in 0..40 {
        let mut s = Sim::new(Faults::default());
        s.w.borrow_mut().rnd = 5 + seed * 104_729;
        s.lid(true);
        s.wait(1_500);
        s.lid(false);
        for closed_for in [7_500, 30_000, 10 * MINUTE, 2_500] {
            s.wait(closed_for);
            let cards = s.cards();
            s.lid(true);
            s.wait(2_000);
            assert_eq!(s.cards(), cards + 1, "seed {seed}, closed for {closed_for}");
            s.lid(false);
        }
    }
}

// ------------------------------------------------------------------ 6: a hand back nobody takes

/// Connected here when nobody had them, and handed back: nobody comes for them (1622, 1700 and
/// 1733 s). The window says so. The case cures it, without touching the iPhone, as at 1807 s.
#[test]
fn hand_01_nobody_takes_them() {
    let mut s = Sim::worn_with_iphone(Faults { door_stuck: false, ..Faults::default() });
    {
        let mut w = s.w.borrow_mut();
        (w.holder, w.last) = (Has::Nobody, Has::Laptop);
    }
    s.wait(5_000);
    s.click(Connect);
    s.wait(5_000);
    assert!(s.sound());
    // The iPhone is out of reach.
    s.w.borrow_mut().faults.iphone_takes = None;
    s.click(Disconnect);
    s.wait(55_000);
    assert_eq!((s.holder(), s.phase()), (Has::Nobody, Phase::Released));
    s.w.borrow_mut().faults.iphone_takes = Some(2_400);
    s.put_away();
    s.wait(30_000);
    s.lid(true);
    s.wait(9_000);
    assert_eq!(s.holder(), Has::Iphone);
}

/// If a device had them before, it gets them back: slow or fast to reach, badly heard, with music or
/// without, after a short or a long time, with taking turns or not, twice in a row.
#[test]
fn hand_02_who_had_them_gets_them_back() {
    for seed in 0..120u32 {
        let mut s = Sim::worn_with_iphone(Faults {
            paging: 300 + seed as Millis % 7 * 500,
            lost: seed % 5 * 15,
            iphone_takes: Some(1_000 + seed as Millis % 11 * 500),
            comes_back: (seed % 9 == 4) as u8,
            ..Faults::default()
        });
        s.w.borrow_mut().rnd = seed.wrapping_mul(15_485_863) | 3;
        s.set("take_turns", seed % 2 == 0);
        for round in 1..=2 {
            s.click(Connect);
            s.wait(8_000);
            assert!(s.sound(), "seed {seed}, round {round}: not here");
            if seed % 3 > 0 {
                s.play();
            }
            s.wait([500, 12_000, 10 * MINUTE][seed as usize % 3]);
            s.click(Disconnect);
            s.wait(20_000);
            if seed % 9 == 4 && round == 1 {
                // Windows brings them back once, and they are let go of again. That was too short a stay
                // for the iPhone, so he picks them there.
                assert_eq!(s.holder(), Has::Nobody, "seed {seed}, round {round}");
                s.picks_on_the_iphone();
                s.wait(2_000);
            }
            assert_eq!(s.holder(), Has::Iphone, "seed {seed}, round {round}");
            s.stop();
            s.wait(3_000);
        }
    }
}

// ------------------------------------------------------------------ 2: taking turns lets go

/// He connects by hand, listens, pauses: after 20 seconds the iPhone has them. Then a video here
/// takes them again, and so on. "It never lets go."
#[test]
fn turns_01_his_own_connect_goes_back_too() {
    let mut s = Sim::worn_with_iphone(Faults::default());
    s.set("take_turns", true);
    s.click(Connect);
    s.wait(5_000);
    s.play();
    for round in 1..=4 {
        s.wait(MINUTE);
        assert!(s.sound(), "round {round}: gone in the middle");
        s.stop();
        s.wait(19_000);
        assert!(s.sound(), "round {round}: too early");
        s.wait(8_000);
        assert_eq!(s.holder(), Has::Iphone, "round {round}");
        s.iphone(Iphone::Music);
        s.wait(MINUTE);
        s.iphone(Iphone::Quiet);
        s.wait(5_000);
        s.play();
        s.wait(8_000);
        assert!(s.sound() && s.w.borrow().playing, "round {round}: not taken again");
    }
}

/// Handed back with the button, and the next video takes them again. "If I press
/// Disconnect they go back, but the laptop never takes them again."
#[test]
fn turns_02_after_his_hand_back_the_next_start_counts() {
    for by_hand in [true, false] {
        let mut s = Sim::worn_with_iphone(Faults::default());
        s.set("take_turns", true);
        if by_hand {
            s.click(Connect);
            s.wait(5_000);
        }
        s.play();
        s.wait(20_000);
        for round in 1..=3 {
            s.click(Disconnect);
            s.wait(14_000);
            assert_eq!(s.holder(), Has::Iphone, "round {round}");
            // It does not come back by itself.
            let t = s.now();
            s.wait(5 * MINUTE);
            assert_eq!(s.requests(t), 0, "round {round}");
            s.play();
            s.wait(8_000);
            assert!(s.sound() && s.w.borrow().playing, "by hand {by_hand}, round {round}: not taken again");
        }
    }
}

/// What the iPhone does still comes first: no call and no music is taken after his hand back.
#[test]
fn turns_03_but_not_from_the_iphone_s_call_or_music() {
    for does in [Iphone::Call, Iphone::Ringing, Iphone::Music] {
        let mut s = Sim::worn_with_iphone(Faults::default());
        s.set("take_turns", true);
        s.click(Connect);
        s.wait(5_000);
        s.play();
        s.wait(20_000);
        s.click(Disconnect);
        s.wait(6_000);
        s.iphone(does);
        s.wait(5_000);
        let t = s.now();
        s.play();
        s.wait(20_000);
        assert_eq!(s.requests(t), 0, "{does:?}");
        assert!(s.w.borrow().playing);
    }
}

/// He connected them and lets Windows play on other speakers. 20 seconds, as with any silence.
#[test]
fn turns_04_other_speakers_count_as_silence() {
    let mut s = Sim::worn_with_iphone(Faults::default());
    s.set("take_turns", true);
    s.click(Connect);
    s.wait(5_000);
    s.play();
    s.wait(10_000);
    s.choose_output(Output::Other);
    s.wait(10_000);
    assert!(s.sound(), "his connection was cut at once");
    s.wait(20_000);
    assert_eq!(s.holder(), Has::Iphone);
    assert!(s.w.borrow().playing, "his music was stopped");
}

/// Switched off, Connect and Disconnect do what they always did.
#[test]
fn turns_05_switched_off_all_is_as_before() {
    let mut s = Sim::worn_with_iphone(Faults::default());
    s.click(Connect);
    s.wait(30 * MINUTE);
    assert!(s.sound());
    s.play();
    s.wait(MINUTE);
    s.stop();
    s.wait(10 * MINUTE);
    assert!(s.sound());
    s.click(Disconnect);
    s.wait(8_000);
    let t = s.now();
    s.play();
    s.wait(MINUTE);
    assert_eq!(s.requests(t), 0);
}

// ------------------------------------------------------------------ 4: both buds pause

/// The bud that speaks for the pair comes out: paused, every time, whichever side it is. As in the
/// log at 1203 s (right) and 1262, 1279, 1295, 1392 and 1401 s (left).
#[test]
fn ear_01_the_one_that_speaks_always_pauses() {
    for side in [Left, Right] {
        let mut s = Sim::listening_here(Faults::default());
        s.w.borrow_mut().speaker = side as usize;
        for round in 1..=8 {
            s.wait(5_000);
            s.put(side, Hand);
            s.wait(2_500);
            assert!(!s.w.borrow().playing, "{side:?}, round {round}: plays on");
            s.put(side, Ear);
            s.wait(2_500);
            assert!(s.w.borrow().playing, "{side:?}, round {round}: did not go on");
        }
    }
}

/// Out for longer, it leaves the word to the other one. From then on that one pauses. That is how
/// "the right one never does, except maybe the very first time" came about (1203 to 1215 s).
#[test]
fn ear_02_after_ten_seconds_the_other_one_speaks() {
    for side in [Left, Right] {
        let other = if side == Left { Right } else { Left };
        let mut s = Sim::listening_here(Faults::default());
        s.w.borrow_mut().speaker = side as usize;
        s.wait(5_000);
        for (one, two) in [(side, other), (other, side), (side, other)] {
            s.put(one, Hand);
            s.wait(2_500);
            assert!(!s.w.borrow().playing, "{one:?} plays on");
            s.wait(12_000);
            s.put(one, Ear);
            s.wait(3_500);
            assert!(s.w.borrow().playing, "{one:?} back: did not go on");
            assert_eq!(s.w.borrow().speaker, two as usize);
        }
    }
}

/// The limit. The other one comes out while music plays, and the pair says nothing about it. The
/// app cannot know. When the word comes, it counts.
#[test]
fn ear_03_the_silent_one_pauses_when_the_word_comes() {
    for side in [Left, Right] {
        let mut s = Sim::listening_here(Faults::default());
        s.w.borrow_mut().speaker = 1 - side as usize;
        s.wait(5_000);
        s.put(side, Hand);
        s.wait(10_000);
        assert!(s.w.borrow().playing, "how could it know?");
        s.w.borrow_mut().refresh();
        s.wait(1_500);
        assert!(!s.w.borrow().playing, "{side:?}: the word came and it plays on");
    }
}

/// Without music the pair tells about both, so what starts then is right.
#[test]
fn ear_04_told_in_silence_whichever_side() {
    let worn = |s: &Sim, side: Side| {
        let pair = s.view().pair.unwrap();
        if side == Left { pair.left.in_ear } else { pair.right.in_ear }
    };
    for side in [Left, Right] {
        let mut s = Sim::listening_here(Faults::default());
        s.w.borrow_mut().speaker = 1 - side as usize;
        s.stop();
        s.wait(2_000);
        s.put(side, Hand);
        s.wait(5_000);
        assert!(!worn(&s, side));
        s.put(side, Ear);
        s.wait(5_000);
        assert!(worn(&s, side));
        assert!(!s.w.borrow().playing, "started what he had stopped");
    }
}

/// The player says yes to the pause and plays on, as Chrome did when the right one came out at
/// 1436 s. It stopped at the second request, which came by chance 2.4 s later.
#[test]
fn ear_05_a_player_that_says_yes_and_plays_on() {
    // One more, and it is told to stop: `fifth.rs`.
    for times in 1..=2 {
        for side in [Left, Right] {
            let mut s = Sim::listening_here(Faults::default());
            s.w.borrow_mut().speaker = side as usize;
            s.wait(5_000);
            s.w.borrow_mut().faults.plays_on = times;
            s.put(side, Hand);
            s.wait(3_500);
            assert!(!s.w.borrow().playing, "{side:?}, {times} times: plays on");
            s.put(side, Ear);
            s.wait(2_500);
            assert!(s.w.borrow().playing, "{side:?}, {times} times: did not go on");
        }
    }
}

/// Back in the ear before the player has stopped: nothing is left that could still pause it. Out for
/// longer than 0.9 s it was told to stop, and he starts it again himself.
#[test]
fn ear_06_back_in_the_ear_ends_the_asking() {
    for out in (500..4_000).step_by(250) {
        let mut s = Sim::listening_here(Faults::default());
        s.w.borrow_mut().speaker = Left as usize;
        s.wait(5_000);
        s.w.borrow_mut().faults.plays_on = 9;
        s.put(Left, Hand);
        s.wait(out);
        s.put(Left, Ear);
        s.wait(3_000);
        s.w.borrow_mut().faults.plays_on = 0;
        s.wait(5_000);
        assert_eq!(s.w.borrow().playing, out < 900, "out for {out} ms");
        s.play();
        s.wait(5_000);
        assert!(s.w.borrow().playing, "stopped again, out for {out} ms");
    }
}

/// The same in a hand back (1700, 1733 and 1841 s): the video ran on without him, and because it
/// never stopped, it could not start either, so taking turns never took them again.
#[test]
fn hand_03_the_video_stops_with_the_hand_back() {
    let mut s = Sim::listening_here(Faults::default());
    s.set("take_turns", true);
    s.wait(5_000);
    s.w.borrow_mut().faults.plays_on = 1;
    s.click(Disconnect);
    s.wait(4_000);
    assert!(!s.sound());
    assert!(!s.w.borrow().playing, "plays on, aloud");
    s.wait(10_000);
    s.play();
    s.wait(10_000);
    assert!(s.sound() && s.w.borrow().playing, "not taken again");
}

// ------------------------------------------------------------------ 5: always awake

/// Eleven quiet minutes, then the case opens, shuts and opens again. 0.5.0 began to listen faster
/// at the first word, took the end of its own old search for a failure, began once more a second
/// later, and paid no attention to the lid while that settled (1063.75 to 1067.2 s in the log).
#[test]
fn awake_01_no_opening_is_missed_after_a_long_time() {
    for quiet in [2 * MINUTE, 11 * MINUTE, 3 * 60 * MINUTE] {
        let mut s = Sim::worn_with_iphone(Faults::default());
        s.put_away();
        s.wait(quiet);
        s.w.borrow_mut().tells_old_end = true;
        s.lid(true);
        s.wait(1_200);
        assert!(s.card(), "the first one after {} minutes", quiet / MINUTE);
        s.lid(false);
        s.wait(500);
        s.host.on(Msg::Close(Kind::Popup));
        s.wait(500);
        assert!(!s.card());
        s.lid(true);
        s.wait(1_200);
        assert!(s.card(), "the second one after {} minutes", quiet / MINUTE);
    }
}

/// Nothing that happens to the pair makes the app stop listening, not even for a moment.
#[test]
fn awake_02_listening_never_starts_again_by_itself() {
    let mut s = Sim::worn_with_iphone(Faults::default());
    s.set("take_turns", true);
    s.wait(10_000);
    let before = s.w.borrow().scans.len();
    for _ in 0..3 {
        s.click(Connect);
        s.wait(5_000);
        s.play();
        s.wait(5 * MINUTE);
        s.put(Right, Hand);
        s.wait(3_000);
        s.put(Right, Ear);
        s.wait(5_000);
        s.click(Disconnect);
        s.wait(8_000);
        s.stop();
        s.put_away();
        s.wait(12 * MINUTE);
        s.lid(true);
        s.wait(2_000);
        s.put(Left, Ear);
        s.put(Right, Ear);
        s.wait(5_000);
        s.lid(false);
        s.wait(5_000);
    }
    assert_eq!(s.w.borrow().scans.len(), before, "started again at {:?}", &s.w.borrow().scans[before..]);
}

/// After a real end it does start again, once, and the end of the old one is not one more failure.
#[test]
fn awake_03_after_bluetooth_was_off_once_is_enough() {
    let mut s = Sim::worn_with_iphone(Faults::default());
    s.wait(10_000);
    s.w.borrow_mut().tells_old_end = true;
    let before = s.w.borrow().scans.len();
    s.bluetooth(false);
    s.wait(3_000);
    s.bluetooth(true);
    s.wait(5 * MINUTE);
    s.sleep(10 * MINUTE);
    s.wait(5 * MINUTE);
    let again = s.w.borrow().scans.len() - before;
    assert!((2..=3).contains(&again), "{again} times");
}
