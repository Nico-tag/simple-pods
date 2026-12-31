//! The second test on the laptop, with app 0.2.0, replayed through today's engine. That log has
//! the clicks, the sound and what the app said, but no broadcasts; where one matters, the test
//! makes it and says so.

use bud_core::Millis;
use bud_core::advert::Advert;
use bud_core::engine::{Audio, Command, Effect, Engine, Input, Phase, Prefs};
use bud_core::sim::Frame;
use bud_core::tracker::Rules;

const LOG: &str = include_str!("laptop-3.log");

/// Milliseconds since the start, and the text.
fn log() -> Vec<(Millis, &'static str)> {
    let lines: Vec<(Millis, &str)> = LOG
        .lines()
        .filter_map(|l| l.trim().split_once(' '))
        .filter_map(|(t, text)| Some((t.parse().ok()?, text)))
        .collect();
    let start = lines[0].0;
    lines.into_iter().map(|(t, text)| (t - start, text)).collect()
}

struct Replay {
    engine: Engine,
    now: Millis,
    effects: Vec<(Millis, Effect)>,
    phases: Vec<(Millis, Phase)>,
}

impl Replay {
    fn new() -> Self {
        let rules = Rules { model: Some(0x2027), ..Rules::default() };
        Replay { engine: Engine::new(Prefs::default(), rules), now: 0, effects: vec![], phases: vec![(0, Phase::Idle)] }
    }

    fn put(&mut self, at: Millis, input: Input) {
        while let Some(t) = self.engine.wake_at().filter(|t| *t < at) {
            self.one(t.max(self.now), Input::Tick);
        }
        self.one(at, input);
    }

    fn one(&mut self, at: Millis, input: Input) {
        self.now = at;
        self.effects.extend(self.engine.handle(at, input).0.into_iter().map(|e| (at, e)));
        let phase = self.engine.snapshot().phase;
        if self.phases.last().unwrap().1 != phase {
            self.phases.push((at, phase));
        }
    }

    fn frame(&mut self, at: Millis, address: u64, rssi: i16, f: &Frame) {
        self.put(at, Input::Frame { address, rssi, advert: Advert::parse(&f.bytes()).unwrap() });
    }

    fn times(&self, e: Effect) -> Vec<Millis> {
        self.effects.iter().filter(|x| x.1 == e).map(|x| x.0).collect()
    }
}

fn clicks_and_sound(until: Millis) -> Replay {
    let mut r = Replay::new();
    for (at, text) in log().into_iter().filter(|(t, _)| *t < until) {
        match text {
            "sound: Connected" => r.put(at, Input::Audio(Audio::Connected)),
            "sound: Disconnected" => r.put(at, Input::Audio(Audio::Disconnected)),
            "user: Connect" => r.put(at, Input::User(Command::Connect)),
            "user: Disconnect" => r.put(at, Input::User(Command::Disconnect)),
            _ => {}
        }
    }
    r
}

fn first_after(log: &[(Millis, &str)], from: Millis, what: &str) -> Millis {
    log.iter().find(|(t, text)| *t >= from && text.starts_with(what)).unwrap_or_else(|| panic!("no {what}")).0
}

#[test]
fn connected_is_said_with_the_sound() {
    let log = log();
    let r = clicks_and_sound(700_000);
    let clicks: Vec<_> = log.iter().filter(|l| l.1 == "user: Connect").map(|l| l.0).collect();
    assert_eq!(clicks.len(), 5);
    // One request each, at the click.
    assert_eq!(r.times(Effect::ConnectAudio), clicks);
    for click in clicks {
        let sound = first_after(&log, click, "sound: Connected");
        let said_then = first_after(&log, click, "Connecting -> Idle");
        let says_now = r.phases.iter().find(|p| p.0 > click && p.1 == Phase::Idle).unwrap().0;
        assert_eq!(says_now, sound);
        assert!((690..=720).contains(&(said_then - says_now)), "{}", said_then - says_now);
    }
}

#[test]
fn letting_go_no_longer_waits_for_itself() {
    let log = log();
    let r = clicks_and_sound(700_000);
    let clicks: Vec<_> = log.iter().filter(|l| l.1 == "user: Disconnect").map(|l| l.0).collect();
    assert_eq!(clicks.len(), 4);
    // The last two times they had come 16 and 12 s before: now the app waits a moment more.
    assert_eq!(r.times(Effect::HandBack), clicks[..2]);
    // 0.2.0 cut the link this long after the click. Now it is part of the first request.
    let waited: Vec<_> = clicks.iter().map(|c| first_after(&log, *c, "do DropLink") - c).collect();
    assert_eq!(waited, [267, 164, 222, 317]);
}

/// The four times the right bud came out and went back. The broadcasts are made: the left bud
/// tells it, as in the first test's log.
#[test]
fn the_right_bud_still_pauses_and_resumes() {
    let log = log();
    let pauses: Vec<_> = log.iter().filter(|l| l.1 == "do PauseMedia" && (700_000..800_000).contains(&l.0)).map(|l| l.0).collect();
    let resumes: Vec<_> = log.iter().filter(|l| l.1 == "do ResumeMedia").map(|l| l.0).collect();
    assert_eq!((pauses.len(), resumes.len()), (4, 4));
    let mut r = Replay::new();
    r.put(690_000, Input::Audio(Audio::Connected));
    let both = Frame::worn(100, 100, true, true);
    r.frame(690_100, 1, -55, &Frame { left_primary: false, ..both.clone() });
    for (out, back) in pauses.iter().zip(&resumes) {
        r.frame(*out, 2, -53, &Frame::worn(100, 100, true, false));
        r.frame(*back, 2, -53, &both);
    }
    assert_eq!((r.times(Effect::PauseMedia), r.times(Effect::ResumeMedia)), (pauses, resumes));
}
