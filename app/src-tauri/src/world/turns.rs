//! Taking turns with the iPhone, tried with the pair of `world.rs`. The rules are in
//! `bud_core::turns` and, for the user, in the settings.

use super::*;
use Command::{Connect, Disconnect};
use Side::{Left, Right};

const MINUTE: Millis = 60_000;

fn runs(usual: u32) -> u32 {
    std::env::var("PODS_RUNS").ok().and_then(|n| n.parse().ok()).unwrap_or(usual)
}

/// Worn, the iPhone has them, and the switch is on.
fn turns(faults: Faults) -> Sim {
    let mut s = Sim::worn_with_iphone(faults);
    s.set("take_turns", true);
    s.wait(2_000);
    s
}

/// The app has taken them for a video, which plays on.
fn borrowed(faults: Faults) -> Sim {
    let mut s = turns(faults);
    s.play();
    s.wait(8_000);
    assert!(s.sound() && s.playing() && s.view().goes_back, "not taken");
    s
}

fn hand_backs(s: &Sim, since: Millis) -> usize {
    s.count(since, |d| matches!(d, Do::HandBack(_)))
}

impl Sim {
    fn playing(&self) -> bool {
        self.w.borrow().playing
    }
    fn never_from_a_call(&self) {
        let w = self.w.borrow();
        assert!(w.taken_from_call.is_empty(), "taken out of a call at {:?}", w.taken_from_call);
    }
    fn never_from_music(&self) {
        let w = self.w.borrow();
        assert!(w.taken_from_music.is_empty(), "taken from the iPhone's music at {:?}", w.taken_from_music);
    }
}

// ------------------------------------------------------------------ the switch

/// Off, as it comes: nothing happens by itself, whatever starts, sounds or falls silent.
#[test]
fn off_01_nothing_happens_by_itself() {
    let mut s = Sim::worn_with_iphone(Faults::default());
    s.w.borrow_mut().hears_iphone = true;
    assert!(s.w.borrow().watched.is_none(), "it looks at the sound");
    s.play();
    s.wait(20_000);
    s.call_here(true);
    s.wait(20_000);
    s.call_here(false);
    s.stop();
    assert_eq!(s.w.borrow().asked.len(), 0);
    // Connected by hand and silent for long.
    s.click(Connect);
    s.wait(10 * MINUTE);
    s.iphone(Iphone::Call);
    s.wait(MINUTE);
    assert!(s.sound());
    assert_eq!(s.w.borrow().asked.len(), 1);
    assert!(s.w.borrow().watched.is_none(), "it looks at the sound");
}

/// Switched off while the pair is borrowed: it stays, and nothing happens by itself any more.
#[test]
fn off_02_switched_off_in_between() {
    let mut s = borrowed(Faults::default());
    s.set("take_turns", false);
    s.stop();
    let t = s.now();
    s.wait(5 * MINUTE);
    assert!(s.sound() && !s.view().goes_back);
    assert_eq!(s.count(t, |_| true), 0);
    s.click(Disconnect);
    s.wait(10_000);
    s.play();
    s.wait(10_000);
    assert_eq!(s.requests(t), 0);
}

// ------------------------------------------------------------------ taking them

#[test]
fn take_01_a_video_starts() {
    for paging in [300, 1_000, 3_000] {
        let mut s = turns(Faults { paging, ..Faults::default() });
        s.play();
        s.wait(8_000);
        let w = s.w.borrow();
        assert!(w.sound && w.playing && w.output == Output::Buds);
        // The video plays on, from the laptop until they are here.
        assert!(w.aloud <= paging + 1_000, "{} ms aloud", w.aloud);
        assert_eq!((w.pauses.len(), w.resumes.len()), (0, 0));
        drop(w);
        assert!(s.view().goes_back);
        assert_eq!(s.cards(), 1, "a card for something this quick");
    }
}

/// Nobody wears them: the laptop plays as always.
#[test]
fn take_02_only_when_worn() {
    let mut s = turns(Faults::default());
    s.put(Left, Hand);
    s.hear_from(Left);
    s.put(Right, Hand);
    s.hear_from(Right);
    s.wait(15_000);
    s.play();
    s.wait(10_000);
    assert!(s.playing());
    assert_eq!(s.w.borrow().asked.len(), 0);
    // One is enough.
    s.stop();
    s.put(Right, Ear);
    s.hear_from(Right);
    s.wait(5_000);
    s.play();
    s.wait(8_000);
    assert!(s.sound() && s.playing());
}

/// The pair has not been heard for a while: the iPhone may be doing anything.
#[test]
fn take_03_not_without_knowing() {
    let mut s = turns(Faults::default());
    s.w.borrow_mut().faults.lost = 100;
    s.wait(10_000);
    s.play();
    s.wait(20_000);
    assert!(s.playing());
    assert_eq!(s.w.borrow().asked.len(), 0);
    // Heard again 20 s later: too late for that video.
    s.w.borrow_mut().faults.lost = 0;
    s.wait(20_000);
    assert_eq!(s.w.borrow().asked.len(), 0);
}

/// Pressed play and thought better of it before anything was heard of the pair.
#[test]
fn take_04_stopped_at_once() {
    let mut s = turns(Faults::default());
    s.w.borrow_mut().faults.lost = 100;
    s.wait(5_000);
    s.play();
    s.wait(1_000);
    s.stop();
    s.wait(100);
    s.w.borrow_mut().faults.lost = 0;
    s.wait(10_000);
    assert_eq!(s.w.borrow().asked.len(), 0);
}

/// The pair cannot be reached. The card says so, his video is his again, and the next one is not
/// held up as well.
#[test]
fn take_05_it_does_not_work() {
    let mut s = turns(Faults { refused: 9, paging: 60_000, ..Faults::default() });
    s.play();
    s.wait(3_500);
    assert!(s.playing() && !s.card());
    s.wait(1_500);
    assert!(s.card(), "aloud for no visible reason");
    s.wait(12_000);
    assert_eq!(s.phase(), Phase::ConnectFailed);
    let asked = s.requests(0);
    assert!(asked <= 2, "{asked} requests");
    assert!(s.playing(), "stopped");
    s.stop();
    s.wait(MINUTE);
    s.play();
    s.wait(5_000);
    assert!(s.playing(), "the next one was held up too");
    assert_eq!(s.requests(0), asked);
}

/// He stops the video again while it connects. It stays stopped.
#[test]
fn take_06_stopped_meanwhile() {
    let mut s = turns(Faults { paging: 3_000, ..Faults::default() });
    s.play();
    s.wait(1_000);
    s.stop();
    s.wait(8_000);
    assert!(!s.playing(), "started by itself");
    assert!(s.w.borrow().resumes.is_empty());
}

// ------------------------------------------------------------------ never from a call, and music

#[test]
fn iphone_01_never_from_a_call() {
    for music_too in [false, true] {
        for state in [Iphone::Call, Iphone::Ringing] {
            let mut s = turns(Faults::default());
            s.set("take_from_music", music_too);
            s.iphone(state);
            s.wait(3_000);
            s.play();
            s.wait(10_000);
            s.call_here(true);
            s.wait(10_000);
            assert!(s.playing(), "his video was stopped for nothing");
            assert_eq!(s.w.borrow().asked.len(), 0);
            s.never_from_a_call();
        }
    }
}

/// It rings at any moment around the start of the video. In the last moments before the sound is
/// here nobody can have heard of it; everything earlier must count.
#[test]
fn iphone_02_it_rings_in_the_middle() {
    for ring in (0..40).map(|n| n * 100) {
        let mut s = turns(Faults { paging: 3_000, worn_gap: 400, ..Faults::default() });
        s.play();
        s.wait(ring);
        s.iphone(Iphone::Ringing);
        s.wait(2_000);
        s.iphone(Iphone::Call);
        s.wait(10_000);
        if ring <= 3_000 {
            s.never_from_a_call();
            assert_eq!(s.phase(), Phase::CallElsewhere, "rang after {ring} ms");
        }
    }
}

#[test]
fn iphone_03_music_only_with_the_second_switch() {
    let mut s = turns(Faults::default());
    s.iphone(Iphone::Music);
    s.wait(5_000);
    s.play();
    s.wait(10_000);
    assert!(s.playing());
    assert_eq!(s.w.borrow().asked.len(), 0);
    s.never_from_music();
    s.stop();
    s.set("take_from_music", true);
    s.wait(1_000);
    s.play();
    s.wait(8_000);
    assert!(s.sound() && s.playing());
    assert_eq!(s.w.borrow().taken_from_music.len(), 1);
}

/// Music starts on the iPhone while the laptop is still connecting: the last one started wins.
#[test]
fn iphone_04_music_starts_there_in_the_middle() {
    let mut s = turns(Faults { paging: 4_000, ..Faults::default() });
    s.play();
    s.wait(1_000);
    s.iphone(Iphone::Music);
    s.wait(15_000);
    s.never_from_music();
    assert!(!s.sound());
    assert_eq!(s.phase(), Phase::Idle);
}

/// A call that he makes on the iPhone does not ring first, and the laptop's link may be up already.
#[test]
fn iphone_06_he_calls_someone_in_the_middle() {
    for after in [500, 3_000, 4_500] {
        let mut s = turns(Faults { refused: 1, worn_gap: 400, ..Faults::default() });
        s.play();
        s.wait(after);
        s.iphone(Iphone::Call);
        s.wait(20_000);
        s.never_from_a_call();
        assert!(!s.sound(), "called after {after} ms");
    }
}

/// The iPhone's music is paused for a moment, between two songs: that does not make them free.
#[test]
fn iphone_05_between_two_songs() {
    let mut s = turns(Faults::default());
    s.iphone(Iphone::Music);
    s.wait(20_000);
    s.play();
    s.wait(8_000);
    // The video plays on the laptop's speakers. Now a gap on the iPhone.
    s.iphone(Iphone::Quiet);
    s.wait(2_000);
    s.iphone(Iphone::Music);
    s.wait(10_000);
    assert_eq!(s.w.borrow().asked.len(), 0);
}

// ------------------------------------------------------------------ giving them back

#[test]
fn back_01_after_twenty_quiet_seconds() {
    let mut s = borrowed(Faults::default());
    s.wait(5 * MINUTE);
    assert!(s.sound());
    s.stop();
    let t = s.now();
    s.wait(19_000);
    assert_eq!(hand_backs(&s, t), 0);
    s.wait(6_000);
    assert!(!s.sound());
    assert_eq!(s.w.borrow().holder, Has::Iphone);
    // And the next video brings them again.
    s.wait(10_000);
    s.play();
    s.wait(8_000);
    assert!(s.sound() && s.playing() && s.view().goes_back);
}

/// A pause shorter than that, or the gap between two videos.
#[test]
fn back_02_a_short_pause_is_no_end() {
    let mut s = borrowed(Faults::default());
    let t = s.now();
    for gap in [2_000, 10_000, 18_000] {
        s.stop();
        s.wait(gap);
        s.play();
        s.wait(5_000);
    }
    assert!(s.sound() && s.playing());
    assert_eq!(s.count(t, |_| true), 0);
}

/// He presses play in the very moment they go back.
#[test]
fn back_03_play_again_while_they_go_back() {
    for late in (0..60).map(|n| n * 100) {
        let mut s = borrowed(Faults::default());
        s.stop();
        s.wait(19_500 + late);
        s.play();
        s.wait(15_000);
        assert!(s.sound(), "{late}");
        assert!(s.playing(), "{late}: it stands still");
    }
}

/// A bud is out: he is about to go on. After five minutes he is not.
#[test]
fn back_04_not_while_a_bud_is_out() {
    let mut s = borrowed(Faults { untold: [false; 2], ..Faults::default() });
    s.put(Right, Hand);
    s.wait(4 * MINUTE);
    assert!(s.sound() && !s.playing());
    s.put(Right, Ear);
    s.hear_from(Right);
    s.wait(3_000);
    assert!(s.playing());
    s.put(Right, Hand);
    s.wait(5 * MINUTE + 5_000);
    assert!(!s.sound());
}

/// A player that Windows' media control does not know, or a game: it can be heard, so they stay.
#[test]
fn back_05_any_sound_keeps_them() {
    let mut s = borrowed(Faults::default());
    s.w.borrow_mut().other_player = true;
    s.wait(1_000);
    s.stop();
    s.wait(5 * MINUTE);
    assert!(s.sound());
    s.w.borrow_mut().other_player = false;
    s.wait(25_000);
    assert!(!s.sound());
}

/// Windows does not say what can be heard: then they stay until he decides.
#[test]
fn back_06_unknown_is_not_quiet() {
    let mut s = borrowed(Faults::default());
    s.w.borrow_mut().watched = None;
    s.w.borrow_mut().say(Msg::Usage(None));
    s.stop();
    s.wait(5 * MINUTE);
    assert!(s.sound());
}

// ------------------------------------------------------------------ his own clicks

/// After the case nothing is held against them: a start here takes them again.
#[test]
fn click_02_after_the_case_too() {
    let mut s = borrowed(Faults::default());
    s.click(Disconnect);
    s.wait(8_000);
    s.lid(true);
    s.put(Left, Case);
    s.put(Right, Case);
    s.wait(1_000);
    s.lid(false);
    s.wait(2 * MINUTE);
    s.lid(true);
    s.wait(1_000);
    s.put(Right, Ear);
    s.put(Left, Ear);
    s.wait(1_000);
    s.lid(false);
    s.wait(10_000);
    assert_eq!(s.w.borrow().holder, Has::Iphone);
    s.stop();
    s.wait(2_000);
    s.play();
    s.wait(8_000);
    assert!(s.sound());
}

/// Connect and Disconnect do the same as without the switch, at any point.
#[test]
fn click_03_his_clicks_come_first() {
    // Disconnect right after it was taken.
    let mut s = turns(Faults::default());
    s.play();
    s.wait(3_000);
    assert!(s.sound());
    s.click(Disconnect);
    s.wait(200);
    assert!(!s.playing());
    // They have to have been here for 16 s: `fifth.rs`.
    s.wait(18_000);
    assert!(!s.sound() && !s.playing());
    assert_eq!(s.w.borrow().holder, Has::Iphone);
    // Connect during a call on the iPhone: he knows what he does.
    s.iphone(Iphone::Call);
    s.wait(5_000);
    s.click(Connect);
    s.wait(5_000);
    assert!(s.sound());
}

// ------------------------------------------------------------------ a call on the laptop

#[test]
fn call_01_a_call_here_takes_them_and_keeps_them() {
    let mut s = turns(Faults::default());
    s.call_here(true);
    s.wait(8_000);
    assert!(s.sound(), "not taken for the call");
    assert!(s.w.borrow().pauses.is_empty());
    let t = s.now();
    // Whatever the iPhone does, and even if the laptop hears of it.
    s.w.borrow_mut().hears_iphone = true;
    s.iphone(Iphone::Ringing);
    s.wait(20 * MINUTE);
    assert_eq!(s.count(t, |_| true), 0);
    s.iphone(Iphone::Quiet);
    s.call_here(false);
    s.wait(25_000);
    assert!(!s.sound());
}

/// Speaking a text into the laptop is no call. But they are not taken away from it either.
#[test]
fn call_02_dictation() {
    let mut s = turns(Faults::default());
    s.w.borrow_mut().dictates = true;
    s.wait(MINUTE);
    assert_eq!(s.w.borrow().asked.len(), 0);
    s.w.borrow_mut().dictates = false;
    let mut s = borrowed(Faults::default());
    s.stop();
    s.w.borrow_mut().dictates = true;
    s.wait(3 * MINUTE);
    assert!(s.sound());
}

/// He was in a call here before he put them in. Nothing started, so nothing is taken.
#[test]
fn call_03_it_was_going_on_already() {
    let mut s = turns(Faults::default());
    s.set("take_turns", false);
    s.call_here(true);
    s.wait(5_000);
    s.set("take_turns", true);
    s.wait(20_000);
    assert_eq!(s.w.borrow().asked.len(), 0);
}

// ------------------------------------------------------------------ with the results of the Lab

/// Route D: the laptop hears that the iPhone rings. The pair goes there at once, and comes back.
#[test]
fn lab_01_the_iphone_rings() {
    let mut s = borrowed(Faults::default());
    s.w.borrow_mut().hears_iphone = true;
    s.wait(10_000);
    let t = s.now();
    s.iphone(Iphone::Ringing);
    s.wait(500);
    assert_eq!(hand_backs(&s, t), 1);
    s.wait(5_000);
    assert_eq!(s.w.borrow().holder, Has::Iphone);
    s.iphone(Iphone::Call);
    s.wait(8 * MINUTE);
    assert_eq!(s.requests(t), 0);
    s.never_from_a_call();
    s.iphone(Iphone::Quiet);
    s.wait(8_000);
    assert!(s.sound() && s.playing(), "it did not go on after the call");
}

/// Route D: given back for a call, and he starts a video before the iPhone has picked them up.
#[test]
fn lab_04_a_video_while_the_iphone_picks_them_up() {
    let mut s = borrowed(Faults::default());
    s.w.borrow_mut().hears_iphone = true;
    s.iphone(Iphone::Ringing);
    s.wait(600);
    let t = s.now();
    s.play();
    s.wait(10_000);
    assert_eq!(s.requests(t), 0);
    assert!(s.playing());
}

/// Route D: music starts on the iPhone. That is what he wants to hear now.
#[test]
fn lab_02_music_starts_on_the_iphone() {
    let mut s = borrowed(Faults::default());
    s.w.borrow_mut().hears_iphone = true;
    s.iphone(Iphone::Quiet);
    s.wait(12_000);
    let t = s.now();
    s.iphone(Iphone::Music);
    s.wait(5_000);
    assert_eq!(hand_backs(&s, t), 1);
    assert!(!s.playing());
    assert_eq!(s.w.borrow().holder, Has::Iphone);
    s.wait(2 * MINUTE);
    assert_eq!(s.requests(t), 0);
}

// ------------------------------------------------------------------ and all the rest

/// Falls asleep and wakes up: nothing is taken for what started before.
#[test]
fn rest_01_sleep() {
    for says_asleep in [false, true] {
        let mut s = turns(Faults { paging: 3_000, says_asleep, ..Faults::default() });
        s.play();
        s.wait(500);
        s.sleep(60 * MINUTE);
        let t = s.now() - 1;
        s.iphone(Iphone::Music);
        s.wait(2 * MINUTE);
        assert_eq!(s.requests(t), 0);
        s.never_from_music();
    }
}

/// Everything at once, with the switch on. Nothing is ever taken from a call or from music, except
/// by his own click, and it comes to rest.
#[test]
fn chaos_the_rules_hold() {
    for seed in 0..runs(150) {
        let mut s = turns(Faults {
            refused: (seed % 3) as u8,
            plays_on: if seed % 5 == 2 { 2 } else { 0 },
            comes_back: (seed % 4 == 1) as u8,
            lost: seed % 5 * 12,
            speaks_in_hand: seed % 2 == 0,
            paging: 300 + seed as Millis % 9 * 400,
            clock_stops_in_sleep: seed % 7 == 0,
            says_asleep: seed % 3 != 1,
            iphone_takes: (seed % 6 != 5).then_some(1_000 + seed as Millis % 150 * 40),
            ..Faults::default()
        });
        s.w.borrow_mut().rnd = seed.wrapping_mul(32_452_843) | 5;
        s.w.borrow_mut().hears_iphone = seed % 4 == 3;
        let mut clicked = 0;
        eprintln!("==== seed {seed}");
        for _ in 0..30 {
            let what = s.w.borrow_mut().random(20);
            match what {
                0..=4 => s.play(),
                5 | 6 => s.stop(),
                7 => {
                    s.press();
                    clicked = s.now();
                }
                8 => s.put(Left, Hand),
                9 => s.put(Right, Hand),
                10 => s.put(Left, Ear),
                11 | 12 => s.put(Right, Ear),
                13 => {
                    s.lid(true);
                    s.put(Left, Case);
                    s.put(Right, Case);
                }
                14 => s.lid(false),
                15 | 16 => {
                    let n = s.w.borrow_mut().random(4) as usize;
                    s.iphone([Iphone::Quiet, Iphone::Music, Iphone::Ringing, Iphone::Call][n]);
                }
                17 => {
                    let on = !s.w.borrow().call_here;
                    s.call_here(on);
                }
                18 => s.sleep(60 * MINUTE),
                _ => {
                    s.walk_away();
                    s.wait(6_000);
                    s.come_back();
                }
            }
            let (calls, music) = (s.w.borrow().taken_from_call.len(), s.w.borrow().taken_from_music.len());
            let t = 50 + s.w.borrow_mut().random(12_000) as Millis;
            s.wait(t);
            let w = s.w.borrow();
            // By his click, or in the last moments before the sound came, when nobody knew.
            let excused = |at: &Millis| *at < clicked + 25_000 || *at < w.iphone_since + 2_500;
            assert!(w.taken_from_call[calls..].iter().all(excused), "seed {seed}: from a call at {:?}", w.taken_from_call);
            assert!(w.taken_from_music[music..].iter().all(excused), "seed {seed}: from music at {:?}", w.taken_from_music);
        }
        s.call_here(false);
        // Whatever is still on its way arrives first, also the word of a bud that is back in the ear:
        // it starts again what its exit had paused.
        s.w.borrow_mut().refresh();
        s.wait(30_000);
        s.stop();
        // As in `chaos_with_everything_new`.
        s.wait(10 * MINUTE);
        assert_eq!(s.phase(), Phase::Idle, "seed {seed}: stuck");
        assert_eq!(s.audio() == Audio::Connected, s.sound(), "seed {seed}");
        assert!(!s.view().goes_back, "seed {seed}: kept what was borrowed");
        let t = s.now();
        s.wait(2 * MINUTE);
        assert_eq!(s.count(t, |_| true), 0, "seed {seed}: it goes on doing things by itself");
        let w = s.w.borrow();
        assert!(w.unasked.is_empty(), "seed {seed}: music for nobody at {:?}", w.unasked);
        // A player that ignores the first two requests needs the third.
        let stubborn = if seed % 5 == 2 { 450 } else { 0 };
        assert!(w.leaked <= 200 * w.losses as Millis + stubborn, "seed {seed}: {} ms aloud, fell out {} times", w.leaked, w.losses);
    }
}
