//! What a real pair sent, replayed through the engine. The numbers are from the first test on
//! the laptop; `laptop-1.log` says how it was written.

use bud_core::Millis;
use bud_core::advert::{Advert, Reject};
use bud_core::engine::{Audio, Command, Effect, Engine, Input, Phase, Prefs};
use bud_core::tracker::Rules;

const LOG: &str = include_str!("laptop-1.log");

#[derive(Clone, Debug)]
enum Line {
    Frame { address: u64, rssi: i16, data: Vec<u8> },
    Event(&'static str),
}

fn log() -> Vec<(Millis, Line)> {
    LOG.lines()
        .filter(|l| !l.starts_with('#'))
        .map(|l| {
            let w: Vec<&'static str> = l.split(' ').collect();
            let at = (w[1].parse::<f64>().unwrap() * 1000.0).round() as Millis;
            if w[0] == "event" {
                return (at, Line::Event(w[2]));
            }
            let mut data: Vec<u8> =
                (0..w[4].len()).step_by(2).map(|i| u8::from_str_radix(&w[4][i..i + 2], 16).unwrap()).collect();
            // The log leaves out the encrypted rest.
            data.resize(2 + data[1] as usize, 0);
            (at, Line::Frame { address: u64::from_str_radix(w[2], 16).unwrap(), rssi: w[3].parse().unwrap(), data })
        })
        .collect()
}

/// The buds repeat themselves about every 200 ms; the log only has the changes. This puts the
/// repeats back, for as long as the longest silences in the log leave plausible.
fn with_repeats(log: Vec<(Millis, Line)>) -> Vec<(Millis, Line)> {
    let mut out = log.clone();
    for (i, (at, line)) in log.iter().enumerate() {
        let Line::Frame { address, .. } = line else { continue };
        let next = log[i + 1..]
            .iter()
            .find(|(_, l)| matches!(l, Line::Frame { address: a, .. } if a == address))
            .map_or(at + 2_500, |(t, _)| *t);
        out.extend((1..).map(|n| at + n * 210).take_while(|t| *t < next.min(at + 2_500)).map(|t| (t, line.clone())));
    }
    out.sort_by_key(|(t, _)| *t);
    out
}

struct Replay {
    engine: Engine,
    now: Millis,
    effects: Vec<(Millis, Effect)>,
    phases: Vec<(Millis, Phase)>,
}

impl Replay {
    fn new(audio: Audio) -> Self {
        let rules = Rules { model: Some(0x2027), ..Rules::default() };
        let mut r = Replay { engine: Engine::new(Prefs::default(), rules), now: 0, effects: vec![], phases: vec![] };
        r.put(0, Input::Audio(audio));
        r
    }

    fn put(&mut self, at: Millis, input: Input) {
        while let Some(t) = self.engine.wake_at().filter(|t| *t < at) {
            self.handle(t.max(self.now), Input::Tick);
        }
        self.handle(at, input);
    }

    fn handle(&mut self, at: Millis, input: Input) {
        self.now = at;
        let (fx, _) = self.engine.handle(at, input);
        self.effects.extend(fx.into_iter().map(|e| (at, e)));
        let phase = self.engine.snapshot().phase;
        if self.phases.last().is_none_or(|p| p.1 != phase) {
            self.phases.push((at, phase));
        }
    }

    fn play(&mut self, log: &[(Millis, Line)], from: Millis, to: Millis) {
        for (at, line) in log.iter().filter(|(t, _)| (from..to).contains(t)) {
            match line {
                Line::Frame { address, rssi, data } => {
                    if let Ok(advert) = Advert::parse(data) {
                        self.put(*at, Input::Frame { address: *address, rssi: *rssi, advert });
                    }
                }
                Line::Event("ask_connect") => self.put(*at, Input::User(Command::Connect)),
                Line::Event("ask_disconnect") => self.put(*at, Input::User(Command::Disconnect)),
                Line::Event("connected") => self.put(*at, Input::Audio(Audio::Connected)),
                Line::Event("disconnected") => self.put(*at, Input::Audio(Audio::Disconnected)),
                Line::Event(_) => {}
            }
        }
        self.put(to, Input::Tick);
    }

    fn times(&self, e: Effect) -> Vec<Millis> {
        self.effects.iter().filter(|x| x.1 == e).map(|x| x.0).collect()
    }
}

/// Every check runs on the log as written and with the repeats.
fn both(check: impl Fn(&[(Millis, Line)])) {
    check(&log());
    check(&with_repeats(log()));
}

#[test]
fn ten_openings_make_ten_cards() {
    both(|log| {
        let mut r = Replay::new(Audio::Disconnected);
        r.play(log, 0, 64_000);
        let (shown, hidden) = (r.times(Effect::ShowPopup), r.times(Effect::HidePopup));
        // The first "open" of each round and the first "closed", from either bud. Only the very first
        // "closed" (31.030) waits 0.1 s: a bud never heard before has to be confirmed by the other.
        let opened = [30_085, 33_061, 36_481, 39_931, 43_364, 46_461, 49_553, 52_629, 55_485, 58_684];
        let closed = [31_144, 34_578, 38_265, 41_475, 44_909, 48_131, 51_208, 54_286, 57_243, 60_563];
        assert_eq!(shown, opened);
        assert_eq!(hidden, closed.map(|t| t + 900));
    });
}

#[test]
fn taking_them_out_and_putting_them_away() {
    both(|log| {
        let mut r = Replay::new(Audio::Disconnected);
        r.play(log, 64_000, 200_000);
        // One card, when the case opens at 73 s. It goes 10 s after the first one is worn. None at 131 s, one
        // bud back in the case, and none at 157 s, both put away.
        assert_eq!(r.times(Effect::ShowPopup), [73_160]);
        assert_eq!(r.times(Effect::HidePopup), [74_687 + 10_000]);
    });
    both(|log| {
        // Opened at 212.8 s, both out at 219.7 s, both back at 221.5 s: one card, no second one.
        let mut r = Replay::new(Audio::Disconnected);
        r.play(log, 200_000, 238_000);
        assert_eq!(r.times(Effect::ShowPopup), [212_840]);
        assert_eq!(r.times(Effect::HidePopup).len(), 1);
    });
}

#[test]
fn the_failed_connection_is_tried_again() {
    both(|log| {
        let mut r = Replay::new(Audio::Disconnected);
        // Up to the moment the test kit gave up, 15 s after asking. It asked only once.
        r.play(log, 283_000, 311_900);
        let asked = r.times(Effect::ConnectAudio);
        assert_eq!(asked, [283_752, 296_924, 302_924, 308_924]);
        assert_eq!((r.engine.snapshot().phase, r.engine.snapshot().attempt), (Phase::Connecting, 3));
        // And if nothing ever answers, it ends with a clear failure.
        r.put(323_000, Input::Tick);
        assert_eq!(r.engine.snapshot().phase, Phase::ConnectFailed);
    });
}

#[test]
fn every_real_connection_needs_one_request() {
    both(|log| {
        // 5.8 s was the slowest. Retrying earlier would have disturbed it.
        for (from, to) in [(283_000, 292_000), (319_000, 322_000), (326_000, 330_000), (334_000, 338_500), (496_853, 536_000)] {
            let mut r = Replay::new(Audio::Disconnected);
            r.play(log, from, to);
            assert_eq!(r.times(Effect::ConnectAudio).len(), 1, "from {from}");
            assert_eq!((r.engine.snapshot().phase, r.engine.snapshot().audio), (Phase::Idle, Audio::Connected));
        }
    });
}

#[test]
fn sees_the_iphone_take_them() {
    both(|log| {
        // The three tries with "audio and link": unlocked, playing, locked.
        for (from, to, taken) in [(496_853, 550_000, 543_026), (550_255, 579_500, 571_190), (579_520, 615_000, 602_997)] {
            let mut r = Replay::new(Audio::Disconnected);
            r.play(log, from, to);
            let seen = r.phases.iter().find(|p| p.1 == Phase::HandedBack).map(|p| p.0);
            // The window says it when it is sure that it is not this PC.
            assert_eq!(seen, Some(taken + 1_500), "{:?}", r.phases);
            assert_eq!(r.times(Effect::DropLink).len(), 1);
            // One of them was here for 14.5 s. Now the app waits for 16, and the log goes on before that.
            assert_eq!(r.times(Effect::HandBack).len(), (taken != 571_190) as usize);
        }
    });
}

#[test]
fn only_his_pair_counts() {
    let mut ignored = 0;
    let mut r = Replay::new(Audio::Disconnected);
    for (at, line) in log() {
        let Line::Frame { address, rssi, data } = line else { continue };
        let his = data[1] == 0x19 && data[3..5] == [0x27, 0x20];
        match Advert::parse(&data) {
            Err(e) => {
                assert_eq!((e, data[1]), (Reject::OtherLayout, 0x11));
                ignored += 1;
            }
            Ok(advert) => {
                let (_, refused) = r.engine.handle(at, Input::Frame { address, rssi, advert });
                assert_eq!(refused.is_none(), his, "{at}");
            }
        }
    }
    assert!(ignored > 30);
}

#[test]
fn battery_reads_as_on_the_iphone() {
    // The iPhone said 100, 100 and 33.
    let mut r = Replay::new(Audio::Disconnected);
    r.play(&log(), 200_000, 224_000);
    let p = r.engine.snapshot().pair.unwrap();
    assert_eq!((p.left.battery, p.right.battery, p.case.battery), (Some(100), Some(100), Some(30)));
}

#[test]
fn no_pause_while_the_iphone_plays() {
    let mut r = Replay::new(Audio::Disconnected);
    r.play(&log(), 64_000, 130_000);
    assert!(r.times(Effect::PauseMedia).is_empty());
}

/// Taking turns, on what the pair really said while the iPhone had it: idle from 571.2 s, music
/// from 572.5 s, when he pressed play there. **There is no call in this log.**
#[test]
fn takes_turns_by_what_the_pair_really_says() {
    let started = |at: Millis, take_from_music: bool| {
        let mut r = Replay::new(Audio::Disconnected);
        let prefs = Prefs { take_turns: true, take_from_music, ..Prefs::default() };
        r.engine.prefs = prefs;
        // Windows says first how things are.
        r.put(566_300, Input::Playing(false));
        r.play(&with_repeats(log()), 566_300, at);
        r.put(at, Input::Playing(true));
        r.play(&with_repeats(log()), at + 1, 579_500);
        (r.times(Effect::ConnectAudio).first().copied(), r.times(Effect::DropLink).first().copied())
    };
    // He starts a video while the iPhone plays: it keeps them, unless he allowed it.
    assert_eq!(started(573_000, false), (None, None));
    assert_eq!(started(573_000, true), (Some(573_000), None));
    // While the iPhone has them and is quiet. Then he presses play there: the last one wins.
    assert_eq!(started(571_500, false), (Some(571_500), Some(572_477)));
}

/// The same log, but the laptop misses many of the broadcasts: 35 different ways to lose a third
/// or two thirds of them.
fn with_losses(check: impl Fn(&[(Millis, Line)], u32)) {
    for seed in 1..=35u32 {
        let percent = if seed % 2 == 0 { 33 } else { 66 };
        let mut x = seed.wrapping_mul(0x9E37_79B9) | 1;
        let mut lost = || {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            x % 100 < percent
        };
        let log: Vec<_> = with_repeats(log()).into_iter().filter(|(_, l)| matches!(l, Line::Event(_)) || !lost()).collect();
        check(&log, seed);
    }
}

#[test]
fn missed_broadcasts_make_no_extra_cards() {
    with_losses(|log, seed| {
        // The ten openings, 3 s apart. A missed one may cost its card, never add one.
        let mut r = Replay::new(Audio::Disconnected);
        r.play(log, 0, 64_000);
        let shown = r.times(Effect::ShowPopup);
        assert!((8..=10).contains(&shown.len()), "seed {seed}: {shown:?}");
        assert_eq!(shown.len(), r.times(Effect::HidePopup).len(), "seed {seed}");
        // Taken out and put away: one card, for the opening at 73 s.
        let mut r = Replay::new(Audio::Disconnected);
        r.play(log, 64_000, 200_000);
        assert!(r.times(Effect::ShowPopup).len() <= 1, "seed {seed}: {:?}", r.times(Effect::ShowPopup));
    });
}

#[test]
fn missed_broadcasts_do_not_disturb_connecting() {
    with_losses(|log, seed| {
        for (from, to) in [(319_000, 322_000), (326_000, 330_000), (334_000, 338_500), (496_853, 536_000)] {
            let mut r = Replay::new(Audio::Disconnected);
            r.play(log, from, to);
            assert_eq!(r.times(Effect::ConnectAudio).len(), 1, "seed {seed}, from {from}");
            assert_eq!(r.engine.snapshot().phase, Phase::Idle, "seed {seed}");
        }
    });
}

/// The ear test of the first log, as if the pair had been connected here. He took the left one
/// out and back three times, then the right one.
#[test]
fn the_left_bud_is_not_in_the_log() {
    let ears = |log: &[(Millis, Line)]| {
        let mut r = Replay::new(Audio::Disconnected);
        r.put(82_000, Input::Audio(Audio::Connected));
        r.play(log, 82_000, 120_000);
        (r.times(Effect::PauseMedia), r.times(Effect::ResumeMedia))
    };
    both(|log| assert_eq!(ears(log), (vec![103_785, 108_051], vec![105_788])));
    // Between 83.1 s and 103.7 s no broadcast says that the left one is out: neither its own nor
    // the right one's. There is nothing here that the app could read better.
    let says_out = |l: &Line| match l {
        Line::Frame { data, .. } => Advert::parse(data).is_ok_and(|a| a.model == 0x2027 && !a.left.in_ear),
        Line::Event(_) => false,
    };
    assert!(!log().iter().any(|(t, l)| (83_121..131_000).contains(t) && says_out(l)));
}

/// Everything in the log in one go, 11 minutes: it ends at rest, and music is never started
/// without having been paused.
#[test]
fn the_whole_log_in_one_go() {
    both(|log| {
        let mut r = Replay::new(Audio::Disconnected);
        r.play(log, 0, 700_000);
        r.put(800_000, Input::Tick);
        assert_eq!(r.engine.snapshot().phase, Phase::Idle);
        assert_eq!(r.engine.wake_at(), None);
        assert!(!r.engine.snapshot().popup);
        let plays = r.effects.iter().filter(|e| e.1 == Effect::ResumeMedia).count();
        let pauses = r.effects.iter().filter(|e| matches!(e.1, Effect::PauseMedia | Effect::HandBack | Effect::PauseLost)).count();
        assert!(plays <= pauses);
    });
}
