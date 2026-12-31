//! The second bug hunt, on 0.4.0: what the first one did not try.

use super::*;
use Command::{Connect, Disconnect};
use Side::{Left, Right};
use std::time::Duration;

const MINUTE: Millis = 60_000;

fn runs(usual: u32) -> u32 {
    std::env::var("PODS_RUNS").ok().and_then(|n| n.parse().ok()).unwrap_or(usual)
}

fn turns(faults: Faults) -> Sim {
    let mut s = Sim::worn_with_iphone(faults);
    s.set("take_turns", true);
    s.wait(2_000);
    s
}

fn borrowed(faults: Faults) -> Sim {
    let mut s = turns(faults);
    s.play();
    s.wait(8_000);
    assert!(s.sound() && s.playing_now() && s.view().goes_back, "not taken");
    s
}

fn hand_backs(s: &Sim, since: Millis) -> usize {
    s.count(since, |d| matches!(d, Do::HandBack(_)))
}

impl Sim {
    fn playing_now(&self) -> bool {
        self.w.borrow().playing
    }
}

// ------------------------------------------------------------------ messages that come late

/// A broadcast from before the laptop slept is still in the queue when it wakes up. What it says
/// was true then: meanwhile the iPhone is in a call.
#[test]
fn late_01_a_broadcast_from_before_the_sleep() {
    let Some(before) = Instant::now().checked_sub(Duration::from_secs(40)) else { return };
    let mut s = turns(Faults { lost: 100, ..Faults::default() });
    s.w.borrow_mut().iphone = Iphone::Call;
    let f = Frame { left_ear: true, right_ear: true, link: 4, lid_closed: true, ..Frame::in_case(80, 80, 60) };
    let f = Frame { this_in_case: false, both_in_case: false, left_charging: false, right_charging: false, ..f };
    s.wait(20_000);
    assert!(s.view().pair.is_none());
    s.deliver(Msg::Heard { at: before, held: 0, address: 0x4000_0000_0002, rssi: -50, data: f.bytes() });
    assert!(s.view().pair.is_none(), "an old broadcast counts as news");
    s.play();
    s.wait(5_000);
    assert!(s.w.borrow().taken_from_call.is_empty());
}

/// The app stopped asking what the sound is used for. One answer is still on its way.
#[test]
fn late_02_an_answer_nobody_asked_for() {
    let mut s = turns(Faults::default());
    s.put(Left, Hand);
    s.put(Right, Hand);
    s.w.borrow_mut().faults.untold = [false; 2];
    s.wait(75_000);
    assert!(s.w.borrow().watched.is_none(), "it still looks");
    s.deliver(Msg::Usage(Some(Usage::default())));
    // He joins a call without them, and puts them in later.
    s.call_here(true);
    s.wait(MINUTE);
    let t = s.now();
    s.put(Right, Ear);
    s.put(Left, Ear);
    s.wait(20_000);
    assert_eq!(s.requests(t), 0, "a call that was going on counted as a start");
}

// ------------------------------------------------------------------ what was there before

/// The app starts (with Windows, or after an update) while a video plays: nothing has started.
#[test]
fn before_01_a_video_was_playing_when_the_app_started() {
    let mut s = Sim::worn_with_iphone(Faults::default());
    s.set("take_turns", true);
    s.w.borrow_mut().playing = true;
    s.start_the_app_again();
    s.wait(20_000);
    assert_eq!(s.w.borrow().asked.len(), 0);
}

/// Music on the laptop's speakers while the iPhone played. Now the iPhone is quiet, and here the
/// next track begins: Windows reports a stop and a start, but nobody started anything.
#[test]
fn before_02_the_next_track_is_no_start() {
    let mut s = turns(Faults::default());
    s.iphone(Iphone::Music);
    s.wait(20_000);
    s.play();
    s.wait(20_000);
    s.iphone(Iphone::Quiet);
    s.wait(20_000);
    let t = s.now();
    s.stop();
    s.wait(300);
    s.play();
    s.wait(20_000);
    assert_eq!(s.requests(t), 0, "the next track took them");
}

// ------------------------------------------------------------------ other speakers

/// He chose other speakers for the laptop, and wears the AirPods with the iPhone. A video pauses,
/// the AirPods come, and Windows keeps the sound where he wants it.
#[test]
fn elsewhere_01_the_sound_stays_on_the_speakers_he_chose() {
    let mut s = turns(Faults::default());
    s.choose_output(Output::Other);
    s.play();
    // 16 s, or the iPhone does not take them back.
    s.wait(22_000);
    assert!(s.playing_now(), "his video was stopped for nothing");
    assert!(!s.sound(), "they are here without any use");
    assert_eq!(s.w.borrow().holder, Has::Iphone);
    // And it does not happen again with every video.
    s.stop();
    s.wait(5_000);
    let t = s.now();
    s.play();
    s.wait(10_000);
    assert_eq!(s.requests(t), 0);
    assert!(s.playing_now());
}

/// He sends the sound to other speakers while the app has borrowed them. They are of no use here.
#[test]
fn elsewhere_02_he_changes_the_output_later() {
    let mut s = borrowed(Faults::default());
    s.choose_output(Output::Other);
    s.wait(MINUTE);
    assert!(s.playing_now(), "his music was stopped");
    assert!(!s.sound(), "they stay without any use");
}

// ------------------------------------------------------------------ pairs that come and go

/// Paired again, Windows knows them by another number. The app must look at the new one.
#[test]
fn pairs_01_paired_again() {
    let mut s = turns(Faults::default());
    s.unpair();
    s.wait(5_000);
    s.pair_again();
    s.wait(5_000);
    s.play();
    s.wait(8_000);
    assert!(s.sound());
    // A game: Windows' media control does not know it.
    s.w.borrow_mut().other_player = true;
    s.stop();
    s.wait(2 * MINUTE);
    assert!(s.sound(), "taken away in the middle of a game");
}

/// Two pairs. He plays on one and picks the other in the settings: the music has nothing to do
/// with that.
#[test]
fn pairs_02_the_other_pair_is_chosen_while_music_plays() {
    let mut s = Sim::listening_here(Faults::default());
    s.w.borrow_mut().second_pair = true;
    s.w.borrow_mut().say(Msg::Bluetooth(Bluetooth::On));
    s.wait(5_000);
    s.choose_pair(SECOND);
    s.wait(5_000);
    assert!(s.playing_now(), "the music was stopped");
    assert_eq!(s.audio(), Audio::Disconnected);
    s.choose_pair(ID);
    s.wait(5_000);
    assert_eq!(s.audio(), Audio::Connected);
    assert!(s.playing_now());
}

// ------------------------------------------------------------------ a laptop that only rests

/// Borrowed, then the laptop rests for a moment without losing them. The rule still holds: quiet
/// for 20 seconds, and they go back.
#[test]
fn rest_01_borrowed_is_still_borrowed_afterwards() {
    for says_asleep in [false, true] {
        let mut s = borrowed(Faults { stays_connected_asleep: true, says_asleep, ..Faults::default() });
        s.set("hand_back_on_sleep", false);
        s.stop();
        s.wait(5_000);
        s.sleep(30_000);
        s.wait(2_000);
        assert!(s.sound());
        s.wait(MINUTE);
        assert!(!s.sound(), "they stay for good (told of the sleep: {says_asleep})");
    }
}

/// Connected by hand, and the same rest: they go back as well.
#[test]
fn rest_02_and_so_is_his_own_connection() {
    let mut s = Sim::listening_here(Faults { stays_connected_asleep: true, says_asleep: true, ..Faults::default() });
    s.set("take_turns", true);
    s.set("hand_back_on_sleep", false);
    s.stop();
    s.wait(5_000);
    s.sleep(30_000);
    let t = s.now();
    s.wait(MINUTE);
    assert!(!s.sound());
    assert_eq!(hand_backs(&s, t), 1);
}

// ------------------------------------------------------------------ switches in the middle

/// Switched off while the app is just taking them: then not.
#[test]
fn switch_01_off_while_they_are_on_their_way() {
    for after in [100, 500, 900, 1_250] {
        let mut s = turns(Faults::default());
        s.play();
        s.wait(after);
        s.set("take_turns", false);
        s.wait(15_000);
        // Either way is fine, but one of them, and his video must not be left standing.
        assert!(s.playing_now(), "{after} ms: his video was left paused");
        assert_eq!(s.phase(), Phase::Idle, "{after} ms");
    }
}

/// Every order of a few clicks, plays and switches within seconds, with a bad radio. In the end he
/// presses play once more, and it plays.
#[test]
fn switch_02_nothing_stays_paused_for_good() {
    for seed in 0..runs(150) {
        let mut s = turns(Faults { lost: seed % 4 * 15, refused: (seed % 3) as u8, ..Faults::default() });
        s.w.borrow_mut().rnd = 77 + seed * 7919;
        let t = s.now();
        for _ in 0..8 {
            let (what, wait) = {
                let mut w = s.w.borrow_mut();
                (w.random(8), w.random(2_500) as Millis)
            };
            match what {
                0 | 1 => s.play(),
                2 => s.stop(),
                3 => s.click(Connect),
                4 => s.click(Disconnect),
                5 => s.set("take_turns", false),
                6 => s.set("take_turns", true),
                _ => s.set("take_from_music", wait % 2 == 0),
            }
            s.wait(wait);
        }
        s.wait(90_000);
        s.play();
        s.wait(25_000);
        assert!(s.playing_now(), "seed {seed}: his video does not play");
        assert!(s.requests(t) < 40, "seed {seed}");
    }
}

/// He handed them back, then the laptop slept. Waking up takes nothing. The next video does.
#[test]
fn rest_03_waking_up_takes_nothing() {
    let mut s = borrowed(Faults::default());
    s.click(Disconnect);
    s.wait(20_000);
    s.sleep(10 * MINUTE);
    let t = s.now();
    s.wait(MINUTE);
    assert_eq!(s.requests(t), 0);
    s.play();
    s.wait(10_000);
    assert!(s.sound());
}

/// Windows says that it goes to sleep, but not that it woke up; or neither. It was quiet before
/// already, and stays quiet: they go back.
#[test]
fn rest_04_windows_does_not_say_that_it_woke_up() {
    for says_asleep in [false, true] {
        for says_awake_after in [None, Some(300), Some(9_000)] {
            let mut s = borrowed(Faults { stays_connected_asleep: true, says_asleep, says_awake_after, ..Faults::default() });
            s.stop();
            s.wait(5_000);
            s.sleep(30_000);
            s.wait(MINUTE);
            assert!(!s.sound(), "told of the sleep: {says_asleep}, of waking: {says_awake_after:?}");
        }
    }
}

/// All of it together, at random, with everything the first round had as well.
#[test]
fn chaos_with_everything_new() {
    for seed in 0..runs(200) {
        let mut s = turns(Faults {
            refused: (seed % 3) as u8,
            plays_on: if seed % 5 == 2 { 2 } else { 0 },
            lost: seed % 5 * 12,
            paging: 300 + seed as Millis % 9 * 400,
            stays_connected_asleep: seed % 2 == 0,
            says_asleep: seed % 3 != 1,
            says_awake_after: (seed % 5 != 4).then_some(300),
            iphone_takes: (seed % 6 != 5).then_some(1_000 + seed as Millis % 150 * 40),
            ..Faults::default()
        });
        s.w.borrow_mut().rnd = seed.wrapping_mul(15_485_863) | 3;
        s.w.borrow_mut().second_pair = seed % 4 == 2;
        let mut clicked = 0;
        eprintln!("==== seed {seed}");
        for _ in 0..30 {
            let (what, ms) = {
                let mut w = s.w.borrow_mut();
                (w.random(24), 50 + w.random(12_000) as Millis)
            };
            match what {
                0..=3 => s.play(),
                4 => s.stop(),
                5 | 6 => {
                    s.stop();
                    s.wait(ms % 1_400);
                    s.play();
                }
                7 | 8 => {
                    s.press();
                    clicked = s.now();
                }
                9 => s.put(Right, Hand),
                10 | 11 => s.put(Right, Ear),
                12 => s.put(Left, if ms % 2 == 0 { Hand } else { Ear }),
                13 | 14 => s.iphone([Iphone::Quiet, Iphone::Music, Iphone::Ringing, Iphone::Call][ms as usize % 4]),
                15 | 16 => {
                    let on_buds = s.sound() && ms % 2 == 0;
                    s.choose_output(if on_buds { Output::Buds } else { [Output::Other, Output::Speakers][ms as usize / 2 % 2] });
                }
                17 | 18 => s.sleep(ms * 5),
                19 => s.start_the_app_again(),
                20 => {
                    s.unpair();
                    s.wait(ms % 4_000);
                    s.pair_again();
                }
                21 => s.set("take_turns", ms % 3 > 0),
                22 => {
                    let on = !s.w.borrow().call_here;
                    s.call_here(on);
                }
                _ if s.w.borrow().second_pair => {
                    s.choose_pair(SECOND);
                    s.wait(ms % 3_000);
                    s.choose_pair(ID);
                }
                _ => {}
            }
            let (calls, music) = (s.w.borrow().taken_from_call.len(), s.w.borrow().taken_from_music.len());
            s.wait(ms);
            let w = s.w.borrow();
            let excused = |at: &Millis| *at < clicked + 25_000 || *at < w.iphone_since + 2_500;
            assert!(w.taken_from_call[calls..].iter().all(excused), "seed {seed}: from a call at {:?}", w.taken_from_call);
            assert!(w.taken_from_music[music..].iter().all(excused), "seed {seed}: from music at {:?}", w.taken_from_music);
        }
        s.call_here(false);
        s.set("take_turns", true);
        s.wait(30_000);
        s.stop();
        // With one out they stay 5 minutes. Then up to two hand backs, and that nobody has them is
        // shown for another minute.
        s.wait(10 * MINUTE);
        assert_eq!(s.phase(), Phase::Idle, "seed {seed}: stuck");
        assert_eq!(s.audio() == Audio::Connected, s.sound(), "seed {seed}");
        assert!(!s.view().goes_back, "seed {seed}: kept what was borrowed");
        let t = s.now();
        s.wait(2 * MINUTE);
        assert_eq!(s.count(t, |_| true), 0, "seed {seed}: it goes on doing things by itself");
        assert!(s.w.borrow().unasked.is_empty(), "seed {seed}: music for nobody at {:?}", s.w.borrow().unasked);
        // The one thing that must always work.
        s.iphone(Iphone::Quiet);
        s.play();
        s.wait(25_000);
        if s.phase() == Phase::ConnectFailed {
            // The card says so, and what he starts now is left alone: `take_05`.
            s.play();
            s.wait(5_000);
        }
        assert!(s.playing_now(), "seed {seed}: his video does not play");
    }
}
