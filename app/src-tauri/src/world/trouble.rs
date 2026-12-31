//! Trying to break it. Every test is a small story with the pair of `world.rs`; what it expects is
//! what a person would.

use super::*;
use crate::system::Do;
use Command::{Connect, Disconnect};
use Side::{Left, Right};

const HOUR: Millis = 3_600_000;

/// `PODS_RUNS=3000` for a long night of random stories.
fn runs(usual: u32) -> u32 {
    std::env::var("PODS_RUNS").ok().and_then(|n| n.parse().ok()).unwrap_or(usual)
}

/// What must be true whatever happened, once things have calmed down.
fn at_rest(s: &mut Sim) {
    // Two hand backs, and that nobody has them is shown for a minute.
    s.wait(190_000);
    assert_eq!(s.phase(), Phase::Idle, "stuck");
    assert_eq!(s.audio() == Audio::Connected, s.sound(), "the window says something else than Windows");
    let since = s.now();
    s.wait(60_000);
    assert_eq!(s.count(since, |d| !matches!(d, Do::Pause)), 0, "it goes on doing things by itself");
    s.trace(std::thread::current().name().unwrap_or_default());
}

// ------------------------------------------------------------------ sleep and wake

/// Asked to connect, closed the laptop at once. In the morning the iPhone plays.
#[test]
fn sleep_01_a_connect_from_last_night_is_not_repeated_in_the_morning() {
    for clock_stops_in_sleep in [false, true] {
        let mut s = Sim::worn_with_iphone(Faults { refused: 1, clock_stops_in_sleep, ..Faults::default() });
        s.click(Connect);
        s.wait(2_000);
        s.sleep(8 * HOUR);
        s.iphone(Iphone::Music);
        let morning = s.now() - 1;
        s.wait(30_000);
        assert_eq!(s.requests(morning), 0, "clock stops: {clock_stops_in_sleep}");
        assert!(!s.sound());
        at_rest(&mut s);
    }
}

/// The same when Windows does not tell that the laptop woke up: the clock gives it away, or that
/// it said before that it would sleep.
#[test]
fn sleep_02_nor_when_windows_does_not_say_that_it_woke_up() {
    for stops in [false, true] {
        let faults = Faults { refused: 1, says_awake_after: None, clock_stops_in_sleep: stops, says_asleep: stops, ..Faults::default() };
        let mut s = Sim::worn_with_iphone(faults);
        s.click(Connect);
        s.wait(2_000);
        s.sleep(8 * HOUR);
        s.iphone(Iphone::Music);
        let morning = s.now() - 1;
        s.wait(30_000);
        assert_eq!(s.requests(morning), 0);
        at_rest(&mut s);
    }
}

/// Fell asleep playing to the buds, which the iPhone has by now: the laptop must not play aloud.
#[test]
fn sleep_03_waking_up_does_not_play_aloud() {
    for says_asleep in [false, true] {
        let mut s = Sim::listening_here(Faults { says_asleep, ..Faults::default() });
        s.sleep(8 * HOUR);
        s.wait(20_000);
        assert!(s.w.borrow().leaked <= 1_000, "{} ms from the speakers", s.w.borrow().leaked);
        at_rest(&mut s);
    }
}

/// What was playing at the hand back does not start again the next day.
#[test]
fn sleep_04_music_from_yesterday_does_not_start_with_a_connect_today() {
    let mut s = Sim::listening_here(Faults { clock_stops_in_sleep: true, ..Faults::default() });
    s.click(Disconnect);
    s.wait(5_000);
    s.sleep(8 * HOUR);
    s.wait(10_000);
    s.click(Connect);
    s.wait(10_000);
    assert!(s.sound());
    assert!(s.w.borrow().resumes.is_empty());
    at_rest(&mut s);
}

/// The card was up when the lid of the laptop closed.
#[test]
fn sleep_05_the_card_is_gone_and_the_next_opening_shows_it() {
    let mut s = Sim::new(Faults::default());
    s.lid(true);
    s.wait(1_000);
    assert!(s.card());
    s.sleep(HOUR);
    s.wait(1_000);
    assert!(!s.card());
    s.lid(false);
    s.wait(5_000);
    s.lid(true);
    s.wait(1_000);
    assert!(s.card());
    s.click(Connect);
    s.wait(4_000);
    assert!(s.sound());
    at_rest(&mut s);
}

#[test]
fn sleep_06_connect_works_right_after_waking_up() {
    for after in [0, 200, 1_000, 5_000] {
        let mut s = Sim::worn_with_iphone(Faults::default());
        s.sleep(HOUR);
        s.wait(after);
        s.click(Connect);
        s.wait(15_000);
        assert!(s.sound(), "clicked {after} ms after waking up");
        at_rest(&mut s);
    }
}

// ------------------------------------------------------------------ ears, one bud, the left one

/// As on the laptop, and faster than it would be done by hand.
#[test]
fn ears_01_the_right_one_out_and_back() {
    for pause in [600, 1_200, 3_000] {
        let mut s = Sim::listening_here(Faults { worn_gap: 300, ..Faults::default() });
        for i in 1..=5 {
            s.put(Right, Hand);
            s.wait(pause);
            assert!(!s.w.borrow().playing, "round {i}");
            s.put(Right, Ear);
            s.wait(pause);
            assert!(s.w.borrow().playing, "round {i}");
        }
    }
}

/// The left one says so itself, once it is out; the right one goes on saying "both in". Out for
/// longer than a moment, and back.
#[test]
fn left_01_out_for_a_while_and_back() {
    for out in [3_000, 15_000, 40_000, 65_000] {
        let mut s = Sim::listening_here(Faults { stale_for: 10 * HOUR, ..Faults::default() });
        s.put(Left, Hand);
        s.hear_from(Left);
        s.wait(1_500);
        assert!(!s.w.borrow().playing, "not paused");
        s.wait(out);
        assert!(!s.w.borrow().playing, "started in the hand");
        // Back in the ear it says that as well.
        s.put(Left, Ear);
        s.hear_from(Left);
        s.wait(3_000);
        assert!(s.w.borrow().playing, "out for {out} ms, did not go on");
    }
}

/// In the hand it broadcasts all the time, and is wrong about the right one.
#[test]
fn left_02_talkative_in_the_hand() {
    let mut s = Sim::listening_here(Faults { speaks_in_hand: true, stale_for: 10 * HOUR, ..Faults::default() });
    for i in 1..=4 {
        s.put(Left, Hand);
        s.wait(8_000);
        assert!(!s.w.borrow().playing, "round {i}: not paused");
        s.put(Left, Ear);
        s.hear_from(Left);
        s.wait(3_000);
        assert!(s.w.borrow().playing, "round {i}: did not go on");
    }
    assert_eq!((s.w.borrow().pauses.len(), s.w.borrow().resumes.len()), (4, 4));
}

/// The left one says nothing and the right one is behind the times, as in both laptop logs:
/// nobody can know. But what is heard late must not do harm.
#[test]
fn left_03_late_news_does_not_stop_what_he_has_just_started() {
    let mut s = Sim::listening_here(Faults::default());
    s.put(Left, Hand);
    s.wait(5_000);
    assert!(s.w.borrow().playing, "this one cannot be heard");
    // He pauses by hand, talks, and goes on with one bud. That makes the pair look again.
    s.stop();
    s.w.borrow_mut().old_since = Some(s.now());
    s.wait(200);
    s.play();
    s.wait(5_000);
    assert!(s.w.borrow().playing, "the app stopped what he had just started");
}

/// The same after a bud went out and back while nothing played: the app had nothing to start then,
/// and must not take his next play for its own.
#[test]
fn left_05_nor_after_a_return_in_silence() {
    let mut s = Sim::listening_here(Faults::default());
    s.stop();
    s.wait(1_000);
    // This once the left one is heard, so that the right one goes on being the one that speaks.
    s.w.borrow_mut().faults.untold = [false, false];
    s.put(Left, Hand);
    s.wait(3_000);
    s.put(Left, Ear);
    s.wait(10_000);
    s.w.borrow_mut().faults.untold = [true, false];
    assert!(!s.w.borrow().playing);
    s.put(Left, Hand);
    // Unheard, until pressing play makes the pair look again.
    s.wait(5_000);
    s.play();
    s.wait(5_000);
    assert!(s.w.borrow().playing, "the app stopped what he had just started");
}

/// The app paused for the right one; the left one goes out too and comes back unheard.
#[test]
fn left_04_untold_moves_in_between_do_not_block_the_right_one() {
    let mut s = Sim::listening_here(Faults::default());
    s.put(Right, Hand);
    s.wait(2_000);
    s.put(Left, Hand);
    s.wait(1_500);
    s.put(Left, Ear);
    s.hear_from(Left);
    s.wait(1_500);
    s.put(Right, Ear);
    s.hear_from(Right);
    s.wait(3_000);
    assert!(s.w.borrow().playing);
}

/// One out, and he goes on with the other: that one is what counts from now on.
#[test]
fn ears_02_listening_with_one_after_taking_the_other_out() {
    let mut s = Sim::listening_here(Faults { untold: [false; 2], ..Faults::default() });
    s.put(Right, Hand);
    s.wait(2_000);
    assert!(!s.w.borrow().playing);
    s.play();
    s.wait(30_000);
    s.put(Left, Hand);
    s.hear_from(Left);
    s.wait(2_500);
    assert!(!s.w.borrow().playing, "the last one came out and the music went on");
    s.put(Left, Ear);
    s.hear_from(Left);
    s.wait(3_000);
    assert!(s.w.borrow().playing, "and did not come back with it");
}

/// One lies in the hand and broadcasts. The other one, the last in an ear, comes out without a
/// word of its own. What a bud in the hand says about the other can be wrong, so this may take a
/// while, but not for ever.
#[test]
fn ears_06_the_last_one_comes_out_without_a_word() {
    let mut s = Sim::listening_here(Faults::default());
    s.put(Left, Hand);
    s.hear_from(Left);
    s.wait(2_000);
    s.put(Right, Hand);
    s.wait(2_000);
    s.put(Right, Ear);
    s.hear_from(Right);
    s.wait(3_000);
    if !s.w.borrow().playing {
        s.play();
    }
    s.wait(5_000);
    s.put(Right, Hand);
    s.wait(12_000);
    assert!(!s.w.borrow().playing, "both in the hand, and it plays on");
}

/// One, then the other, a while apart; both back: it goes on.
#[test]
fn ears_03_both_out_one_after_the_other_and_back() {
    for apart in [1_000, 5_000, 20_000] {
        let mut s = Sim::listening_here(Faults { untold: [false; 2], ..Faults::default() });
        s.put(Right, Hand);
        s.wait(apart);
        s.put(Left, Hand);
        s.hear_from(Left);
        s.wait(8_000);
        assert!(!s.w.borrow().playing);
        s.put(Left, Ear);
        s.hear_from(Left);
        s.wait(1_500);
        s.put(Right, Ear);
        s.hear_from(Right);
        s.wait(3_000);
        assert!(s.w.borrow().playing, "{apart} ms apart");
    }
}

/// Only one in use, the other one stays in the case. Either side, connected and handed back.
#[test]
fn ears_04_one_bud_alone() {
    for who in [Left, Right] {
        let mut s = Sim::new(Faults::default());
        s.lid(true);
        s.wait(1_000);
        s.click(Connect);
        s.wait(4_000);
        s.put(who, Ear);
        s.wait(500);
        s.lid(false);
        s.play();
        s.wait(20_000);
        for i in 1..=3 {
            s.put(who, Hand);
            s.wait(2_500);
            assert!(!s.w.borrow().playing, "{who:?}, round {i}");
            s.put(who, Ear);
            s.wait(2_500);
            assert!(s.w.borrow().playing, "{who:?}, round {i}");
            s.wait(2_000);
        }
        s.click(Disconnect);
        s.wait(6_000);
        assert_eq!(s.w.borrow().holder, Has::Iphone);
        s.click(Connect);
        s.wait(6_000);
        assert!(s.w.borrow().playing, "did not go on after the return, {who:?}");
        at_rest(&mut s);
    }
}

/// Both into the case, lid shut, with music on: paused, and quiet. The bud that is put away first
/// can be the last one that is heard.
#[test]
fn ears_05_put_away_while_playing() {
    for lost in [0, 40, 90] {
        let mut s = Sim::listening_here(Faults { lost, ..Faults::default() });
        s.lid(true);
        s.wait(300);
        s.put(Left, Case);
        s.wait(400);
        s.put(Right, Case);
        s.wait(500);
        s.lid(false);
        s.wait(10_000);
        assert!(!s.w.borrow().playing, "still playing, {lost}% lost");
        assert!(s.w.borrow().leaked <= 500, "{} ms aloud, {lost}% lost", s.w.borrow().leaked);
        assert_eq!(s.cards(), 1, "a card for putting them away");
        at_rest(&mut s);
    }
}

// ------------------------------------------------------------------ low battery

#[test]
fn battery_01_down_to_nothing() {
    let mut s = Sim::listening_here(Faults::default());
    for level in [50, 40, 30, 20, 10, 0] {
        s.w.borrow_mut().battery = [Some(level); 2];
        s.wait(20_000);
        assert_eq!(s.view().pair.unwrap().left.battery, Some(level));
    }
    assert!(s.w.borrow().playing);
    assert!(s.w.borrow().pauses.is_empty());
}

/// One runs empty in the ear: one pause at most, and then the other one works as a single bud.
#[test]
fn battery_02_one_runs_empty() {
    for dead in [Left, Right] {
        let alive = if dead == Left { Right } else { Left };
        let mut s = Sim::listening_here(Faults::default());
        s.w.borrow_mut().battery[dead as usize] = Some(0);
        s.wait(5_000);
        s.w.borrow_mut().battery[dead as usize] = None;
        s.put(dead, Hand);
        s.w.borrow_mut().refresh();
        s.wait(3_000);
        if !s.w.borrow().playing {
            s.play();
        }
        s.wait(10_000);
        assert!(s.w.borrow().playing);
        s.put(alive, Hand);
        s.hear_from(alive);
        s.wait(3_000);
        assert!(!s.w.borrow().playing, "{dead:?} empty: the other one no longer pauses");
        s.put(alive, Ear);
        s.hear_from(alive);
        s.wait(3_000);
        assert!(s.w.borrow().playing, "{dead:?} empty: the other one no longer resumes");
    }
}

/// Levels far apart, and a jump after charging.
#[test]
fn battery_03_charged_while_away() {
    let mut s = Sim::worn_with_iphone(Faults::default());
    s.w.borrow_mut().battery = [Some(10), Some(90)];
    s.wait(40_000);
    let p = s.view().pair.expect("followed");
    assert_eq!((p.left.battery, p.right.battery), (Some(10), Some(90)));
}

// ------------------------------------------------------------------ calls on the iPhone

/// The first request got lost, then the iPhone rings: the retries must not take the pair.
#[test]
fn call_01_the_iphone_rings_halfway_through_a_connect() {
    for (refused, after) in [(1, 1_000), (1, 4_000), (2, 8_000)] {
        let mut s = Sim::worn_with_iphone(Faults { refused, ..Faults::default() });
        s.click(Connect);
        s.wait(after);
        s.iphone(Iphone::Ringing);
        s.wait(3_000);
        s.iphone(Iphone::Call);
        s.wait(60_000);
        assert_eq!(s.w.borrow().taken_from_call.len(), 0, "taken out of the call, rang after {after} ms");
        s.iphone(Iphone::Quiet);
        let since = s.now();
        s.wait(30_000);
        assert_eq!(s.requests(since), 0, "a retry long after the call");
        s.click(Connect);
        s.wait(5_000);
        assert!(s.sound());
        at_rest(&mut s);
    }
}

/// The same while the laptop is still calling the pair: Windows goes on with it by itself, and the
/// sound would come seconds after the window said "Stopped".
#[test]
fn call_05_it_rings_while_windows_is_still_calling_the_pair() {
    for after in [500, 1_500, 2_500, 3_500] {
        let mut s = Sim::worn_with_iphone(Faults { paging: 4_000, worn_gap: 400, ..Faults::default() });
        s.click(Connect);
        s.wait(after);
        s.iphone(Iphone::Ringing);
        s.wait(20_000);
        assert_eq!(s.w.borrow().taken_from_call.len(), 0, "taken out of the call, rang after {after} ms");
        assert!(!s.sound());
        s.iphone(Iphone::Quiet);
        s.wait(10_000);
        s.click(Connect);
        s.wait(8_000);
        assert!(s.sound());
    }
}

/// He calls someone on the iPhone: no ringing before, and the laptop's link is up already.
#[test]
fn call_06_he_calls_someone_while_the_laptop_tries_again() {
    for after in [3_600, 3_800, 5_100] {
        let mut s = Sim::worn_with_iphone(Faults { refused: 2, worn_gap: 300, ..Faults::default() });
        s.click(Connect);
        s.wait(after);
        s.iphone(Iphone::Call);
        s.wait(20_000);
        assert_eq!(s.w.borrow().taken_from_call.len(), 0, "taken out of the call, made after {after} ms");
    }
}

/// He presses Connect during a call: that is his decision.
#[test]
fn call_02_his_click_during_a_call_counts() {
    let mut s = Sim::worn_with_iphone(Faults::default());
    s.iphone(Iphone::Call);
    s.wait(5_000);
    s.click(Connect);
    s.wait(5_000);
    assert!(s.sound());
}

#[test]
fn call_03_the_iphone_rings_halfway_through_a_hand_back() {
    for (after, comes_back) in [(50, 0), (500, 0), (2_000, 0), (300, 1), (900, 2)] {
        let mut s = Sim::listening_here(Faults { comes_back, ..Faults::default() });
        s.click(Disconnect);
        s.wait(after);
        s.iphone(Iphone::Ringing);
        s.wait(2_500);
        s.iphone(Iphone::Call);
        s.wait(20_000);
        // Back once more by itself was too short a stay for the simulated iPhone. The laptop is out of
        // the way all the same, and stays so.
        let right = if comes_back > 0 { Has::Nobody } else { Has::Iphone };
        assert_eq!(s.w.borrow().holder, right, "after {after}, Windows came back {comes_back} times");
        assert!(!s.w.borrow().playing);
        at_rest(&mut s);
        assert_eq!(s.w.borrow().holder, right);
    }
}

/// The window is open to look at the battery. A call comes in: no second link into it.
#[test]
fn call_04_an_open_window_does_not_disturb_a_call() {
    let mut s = Sim::worn_with_iphone(Faults::default());
    s.open_window();
    s.wait(1_000);
    s.iphone(Iphone::Ringing);
    s.wait(1_500);
    let since = s.now();
    s.wait(30_000);
    assert_eq!(s.count(since, |d| matches!(d, Do::Warm(_))), 0);
}

// ------------------------------------------------------------------ Bluetooth off and on

#[test]
fn radio_01_off_while_playing() {
    let mut s = Sim::listening_here(Faults::default());
    s.bluetooth(false);
    s.wait(3_000);
    assert_eq!((s.view().bluetooth, s.audio()), (Bluetooth::Off, Audio::Disconnected));
    assert!(s.w.borrow().leaked <= 500, "{} ms aloud", s.w.borrow().leaked);
    s.bluetooth(true);
    s.wait(5_000);
    s.click(Connect);
    s.wait(5_000);
    assert!(s.sound());
    at_rest(&mut s);
}

#[test]
fn radio_02_off_and_on_in_the_middle_of_everything() {
    for (from_connected, after, off_for) in
        [(false, 100, 200), (false, 900, 200), (false, 900, 3_000), (true, 40, 200), (true, 120, 1_000), (true, 2_000, 200)]
    {
        let mut s = if from_connected { Sim::listening_here(Faults::default()) } else { Sim::worn_with_iphone(Faults::default()) };
        s.press();
        s.wait(after);
        s.bluetooth(false);
        s.wait(off_for);
        s.bluetooth(true);
        s.wait(1_000);
        assert_eq!(s.view().bluetooth, Bluetooth::On);
        at_rest(&mut s);
        if !s.sound() {
            s.click(Connect);
            s.wait(8_000);
        }
        assert!(s.sound(), "{from_connected} {after} {off_for}");
    }
}

/// Removed from Windows while it connects, or while connected: it says so and leaves it.
#[test]
fn radio_03_unpaired_in_the_middle() {
    for from_connected in [false, true] {
        let mut s = if from_connected { Sim::listening_here(Faults::default()) } else { Sim::worn_with_iphone(Faults::default()) };
        if !from_connected {
            s.w.borrow_mut().faults.refused = 1;
            s.click(Connect);
            s.wait(2_000);
        }
        s.unpair();
        s.wait(1_000);
        assert_eq!((s.audio(), s.phase()), (Audio::NotPaired, Phase::Idle), "connected before: {from_connected}");
        let since = s.now();
        s.wait(40_000);
        assert_eq!(s.count(since, |_| true), 0, "it goes on trying");
    }
}

// ------------------------------------------------------------------ the case, quickly

#[test]
fn case_01_flapping_ends_in_the_right_state() {
    for lost in [0, 30] {
        for seed in 0..60 {
            let mut s = Sim::new(Faults { lost, ..Faults::default() });
            s.w.borrow_mut().rnd = 77 + seed * 7919;
            let mut open = false;
            for _ in 0..3 + seed % 7 {
                open = !open;
                s.lid(open);
                let t = 80 + s.w.borrow_mut().random(1_200) as Millis;
                s.wait(t);
            }
            s.wait(4_000);
            assert_eq!(s.card(), open, "seed {seed}, {lost}% lost");
        }
    }
}

/// Opened, both out and in the ears within a second, then connect from the card or the window.
#[test]
fn case_02_grabbed_in_a_hurry() {
    let mut s = Sim::new(Faults::default());
    s.lid(true);
    s.wait(250);
    s.put(Left, Hand);
    s.put(Right, Hand);
    s.wait(150);
    s.lid(false);
    s.wait(300);
    s.put(Left, Ear);
    s.put(Right, Ear);
    s.wait(3_000);
    // Up to 0.5.7 it was gone before he could press the button.
    assert!(s.card());
    s.click(Connect);
    s.wait(4_000);
    assert!(s.sound() && !s.card());
    at_rest(&mut s);
}

/// Connect on the card, then shut the case at once.
#[test]
fn case_03_shut_right_after_connect() {
    for after in [50, 500, 1_100, 1_400, 3_000] {
        let mut s = Sim::new(Faults::default());
        s.lid(true);
        s.wait(1_000);
        s.click(Connect);
        s.wait(after);
        s.lid(false);
        s.wait(10_000);
        assert!(!s.card(), "shut after {after} ms");
        at_rest(&mut s);
        assert!(!s.sound());
    }
}

// ------------------------------------------------------------------ clicks

/// A double click on Disconnect, slow or fast, is one Disconnect.
#[test]
fn clicks_01_a_double_click_on_disconnect() {
    for gap in [40, 90, 180, 250, 350, 500] {
        let mut s = Sim::listening_here(Faults::default());
        s.press();
        s.wait(gap);
        s.press();
        s.wait(15_000);
        assert!(!s.sound(), "a second click {gap} ms later took them back");
        at_rest(&mut s);
    }
}

/// He clicks until it works. The last click must not undo it.
#[test]
fn clicks_02_impatient_clicks_on_connect() {
    for every in [150, 250, 400] {
        let mut s = Sim::worn_with_iphone(Faults::default());
        let mut connected = None;
        while connected.is_none_or(|t| s.now() < t + 400) {
            s.press();
            s.wait(every);
            if connected.is_none() && s.sound() {
                connected = Some(s.now());
            }
        }
        s.wait(15_000);
        assert!(s.sound(), "clicks every {every} ms ended without the pair");
        at_rest(&mut s);
    }
}

/// Connect again while the hand back is still running.
#[test]
fn clicks_03_changing_his_mind() {
    // Sooner than 0.6 s after the sound changed it counts as the same click.
    for after in [800, 1_000, 2_000, 5_000] {
        let mut s = Sim::listening_here(Faults::default());
        s.press();
        s.wait(after);
        s.press();
        s.wait(10_000);
        assert!(s.sound(), "after {after}");
        assert!(s.w.borrow().playing, "the music did not go on, after {after}");
        at_rest(&mut s);
    }
}

/// Clicks as fast as a person can read the button: the last one that was not on a busy button wins.
#[test]
fn clicks_05_the_last_click_wins() {
    for seed in 0..runs(80) {
        let mut s = Sim::worn_with_iphone(Faults { paging: 300 + seed as Millis % 80 * 30, ..Faults::default() });
        s.w.borrow_mut().rnd = 9 + seed.wrapping_mul(7_919);
        let mut wants = false;
        for _ in 0..12 {
            let t = 650 + s.w.borrow_mut().random(2_500) as Millis;
            s.wait(t);
            if !matches!(s.phase(), Phase::Connecting | Phase::Disconnecting) {
                wants = s.audio() != Audio::Connected;
                // Not within a blink of the button changing: that click is for the old one.
                let turned = s.turned;
                if s.now() < turned + 620 {
                    s.wait(620);
                    wants = s.audio() != Audio::Connected;
                }
            }
            s.press();
        }
        s.wait(20_000);
        assert_eq!(s.sound(), wants, "seed {seed}");
        at_rest(&mut s);
    }
}

/// Commands in any order and at any speed: it always comes to rest and tells the truth.
#[test]
fn clicks_04_hammering() {
    for seed in 0..runs(80) {
        let mut s = Sim::worn_with_iphone(Faults { refused: (seed % 3) as u8, comes_back: (seed % 2) as u8, ..Faults::default() });
        s.w.borrow_mut().rnd = seed.wrapping_mul(104_729) | 1;
        for _ in 0..25 {
            let c = if s.w.borrow_mut().random(2) == 0 { Connect } else { Disconnect };
            s.click(c);
            let t = 10 + s.w.borrow_mut().random(900) as Millis;
            s.wait(t);
        }
        at_rest(&mut s);
    }
}

// ------------------------------------------------------------------ out of range

#[test]
fn range_01_walks_away_with_the_music_on() {
    let mut s = Sim::listening_here(Faults::default());
    s.walk_away();
    s.wait(15_000);
    assert_eq!(s.audio(), Audio::Disconnected);
    assert!(s.w.borrow().leaked <= 500, "{} ms aloud", s.w.borrow().leaked);
    s.come_back();
    s.wait(20_000);
    assert!(!s.w.borrow().playing);
    s.click(Connect);
    s.wait(5_000);
    assert!(s.sound());
    at_rest(&mut s);
}

#[test]
fn range_02_connect_with_the_pair_out_of_reach() {
    let mut s = Sim::worn_with_iphone(Faults::default());
    s.walk_away();
    s.wait(20_000);
    s.click(Connect);
    s.wait(12_500);
    assert_eq!(s.phase(), Phase::ConnectFailed);
    // Coming back later must not connect by itself.
    let since = s.now();
    s.come_back();
    s.wait(60_000);
    assert_eq!(s.requests(since), 0);
    assert!(!s.sound());
    at_rest(&mut s);
}

// ------------------------------------------------------------------ another output

#[test]
fn output_01_the_sound_goes_elsewhere() {
    let mut s = Sim::listening_here(Faults::default());
    s.choose_output(Output::Other);
    s.wait(2_000);
    s.put(Right, Hand);
    s.wait(3_000);
    assert!(s.w.borrow().playing, "stopped the music on other speakers");
    s.put(Right, Ear);
    s.wait(3_000);
    s.click(Disconnect);
    s.wait(5_000);
    assert!(s.w.borrow().playing, "stopped the music on other speakers");
    at_rest(&mut s);
}

/// The app paused it, he played it elsewhere and paused it himself: it is no longer the app's.
#[test]
fn output_02_what_he_paused_himself_stays_paused() {
    let mut s = Sim::listening_here(Faults::default());
    s.click(Disconnect);
    s.wait(10_000);
    s.play();
    s.wait(20_000);
    s.stop();
    s.wait(5_000);
    s.click(Connect);
    s.wait(8_000);
    assert!(s.sound());
    assert!(!s.w.borrow().playing, "started what he had paused himself");
}

/// The iPhone, or Windows, takes the pair away while music plays here.
#[test]
fn output_03_the_pair_is_taken_away() {
    let mut s = Sim::listening_here(Faults::default());
    s.w.borrow_mut().link_down();
    s.wait(10_000);
    assert!(s.w.borrow().leaked <= 500, "{} ms aloud", s.w.borrow().leaked);
    at_rest(&mut s);
}

/// Minutes after a hand back Windows connects by itself. Nobody asked for music.
#[test]
fn output_04_a_connection_nobody_asked_for_starts_nothing() {
    let mut s = Sim::listening_here(Faults::default());
    s.click(Disconnect);
    s.wait(120_000);
    s.w.borrow_mut().event(Ev::WindowsTakesBack);
    s.wait(5_000);
    assert!(s.sound());
    assert!(s.w.borrow().resumes.is_empty());
}

/// Connected, but Windows keeps the sound on the speakers he chose meanwhile.
#[test]
fn output_05_nothing_is_started_on_other_speakers() {
    let mut s = Sim::listening_here(Faults::default());
    s.click(Disconnect);
    s.wait(8_000);
    s.choose_output(Output::Other);
    s.click(Connect);
    s.wait(8_000);
    assert!(s.sound());
    assert!(!s.w.borrow().playing, "started aloud");
}

// ------------------------------------------------------------------ everything at once

#[test]
fn chaos_nothing_gets_stuck() {
    for seed in 0..runs(150) {
        let mut s = Sim::worn_with_iphone(Faults {
            refused: (seed % 3) as u8,
            plays_on: if seed % 5 == 2 { 2 } else { 0 },
            comes_back: (seed % 4 == 1) as u8,
            lost: seed % 5 * 15,
            speaks_in_hand: seed % 2 == 0,
            clock_stops_in_sleep: seed % 7 == 0,
            says_asleep: seed % 3 != 1,
            says_awake_after: (seed % 11 != 0).then_some(300),
            stays_connected_asleep: seed % 8 < 4,
            desktop: seed % 5 == 4,
            // The Windows of the test of 0.5.7.
            no_link_news: seed % 4 == 2,
            wakes_to_a_message: seed % 2 == 1,
            sound_after_link: if seed % 9 == 3 { 20_800 } else { 300 },
            calls_on_waking: (seed % 3 == 0).then_some(500 + seed as Millis % 40 * 250),
            iphone_takes: (seed % 6 != 5).then_some(1_000 + seed as Millis % 150 * 40),
            ..Faults::default()
        });
        s.w.borrow_mut().rnd = seed.wrapping_mul(15_485_863) | 3;
        s.set("hand_back_on_sleep", seed % 4 != 3);
        s.set("back_on_wake", seed / 4 % 2 == 1);
        s.set("take_for_media", seed / 8 % 2 == 1);
        eprintln!("==== seed {seed}");
        for _ in 0..30 {
            let what = s.w.borrow_mut().random(18);
            match what {
                0..=2 => s.press(),
                3 => s.click(Connect),
                4 => s.click(Disconnect),
                5 => s.put(Left, Hand),
                6 => s.put(Right, Hand),
                7 | 8 => s.put(Left, Ear),
                9 => s.put(Right, Ear),
                10 => {
                    s.lid(true);
                    s.put(Left, Case);
                    s.put(Right, Case);
                }
                11 => s.lid(false),
                12 => s.iphone([Iphone::Quiet, Iphone::Music, Iphone::Ringing, Iphone::Call][seed as usize % 4]),
                13 => {
                    s.bluetooth(false);
                    s.wait(700);
                    s.bluetooth(true);
                }
                14 => s.sleep(HOUR),
                15 => s.play(),
                16 => {
                    s.walk_away();
                    s.wait(6_000);
                    s.come_back();
                }
                _ => s.open_window(),
            }
            let t = 50 + s.w.borrow_mut().random(4_000) as Millis;
            s.wait(t);
        }
        s.host.on(Msg::Close(Kind::Flyout));
        at_rest(&mut s);
        s.trace(&format!("chaos {seed}"));
        let w = s.w.borrow();
        assert!(!s.card() || w.lid_open, "seed {seed}: a card over a closed case");
        assert!(w.unasked.is_empty(), "seed {seed}: music for nobody at {:?}", w.unasked);
        // A player that ignores the first two requests needs the third.
        let stubborn = if seed % 5 == 2 { 450 } else { 0 };
        assert!(w.leaked <= 200 * w.losses as Millis + stubborn, "seed {seed}: {} ms aloud, fell out {} times", w.leaked, w.losses);
    }
}
