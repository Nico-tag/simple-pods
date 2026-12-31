//! A log from the laptop, replayed through today's engine. The app wrote a broadcast down when it
//! changed; in between, each bud repeats itself once a second here.
//!
//! What the engine asks for has no effect in a replay: the log goes on as it went. So each test
//! looks at the first thing the engine does in a situation.

use bud_core::Millis;
use bud_core::advert::Advert;
use bud_core::engine::{Audio, Command, Effect, Engine, Input, Phase, Prefs};
use bud_core::tracker::Rules;
use bud_core::turns::Usage;

pub struct Replay {
    engine: Engine,
    pub did: Vec<(Millis, Effect)>,
    /// Every phase the engine was in, and since when.
    pub phases: Vec<(Millis, Phase)>,
}

impl Replay {
    fn put(&mut self, at: Millis, input: Input) {
        while let Some(t) = self.engine.wake_at().filter(|t| *t < at) {
            self.one(t, Input::Tick);
        }
        self.one(at, input);
    }
    fn one(&mut self, t: Millis, input: Input) {
        if self.engine.asks_for_hands(t) {
            // No log tells of the mouse. As if he had not touched the PC for a minute.
            self.one_more(t, Input::Hands(Some(t.saturating_sub(60_000))));
        }
        self.one_more(t, input);
    }
    fn one_more(&mut self, t: Millis, input: Input) {
        let fx = self.engine.handle(t, input).0;
        self.did.extend(fx.into_iter().map(|e| (t, e)));
        let phase = self.engine.snapshot().phase;
        if self.phases.last().is_none_or(|(_, p)| *p != phase) {
            self.phases.push((t, phase));
        }
    }
    /// When the engine first asked for this in that time, in seconds.
    pub fn first(&self, e: Effect, from: f64, to: f64) -> Option<f64> {
        self.did.iter().find(|(t, x)| *x == e && (from..to).contains(&(*t as f64 / 1e3))).map(|(t, _)| *t as f64 / 1e3)
    }
    fn said(&mut self, at: Millis, left: bool, bytes: &[u8], rssi: i16) {
        let mut data = vec![7, 25, 1, 0x27, 0x20];
        data.extend(bytes);
        data.resize(27, 0);
        self.put(at, Input::Frame { address: left as u64, rssi, advert: Advert::parse(&data).unwrap() });
    }
}

/// `turns_from`: automatic switching is on from then. Without, the engine keeps them until they are
/// put away or he clicks, so that each of those can be looked at.
pub fn replay(log: &str, turns_from: Option<Millis>) -> Replay {
    let mut r = Replay { engine: Engine::new(Prefs::default(), Rules { model: Some(0x2027), ..Rules::default() }), did: vec![], phases: vec![] };
    r.put(0, Input::Audio(Audio::Disconnected));
    let mut last: [Option<(Millis, Vec<u8>, i16)>; 2] = [None, None];
    let mut usage = None;
    for line in log.lines().filter(|l| !l.starts_with('#')) {
        let w: Vec<&str> = line.split(' ').collect();
        let at: Millis = w[0].parse::<Millis>().unwrap() + 1;
        // Repeats until now. Shut in the case both fall silent, and one that lies in a hand can.
        loop {
            let due = |i: usize| last[i].as_ref().map(|(t, b, _)| (*t + 1_000, b)).filter(|(t, b)| *t < at && b[3] & 8 == 0).map(|x| (x.0, i));
            let Some((t, i)) = [due(0), due(1)].into_iter().flatten().min() else { break };
            let (since, bytes, rssi) = last[i].clone().unwrap();
            // Not for ever: the log would have a word of it every minute.
            if t > since + 60_000 {
                last[i] = None;
                continue;
            }
            last[i] = Some((t, bytes.clone(), rssi));
            r.said(t, i == 0, &bytes, rssi);
        }
        if turns_from.is_some_and(|t| at >= t) {
            r.engine.prefs.take_turns = true;
        }
        match w[1] {
            "left" | "right" => {
                let bytes: Vec<u8> = w[2..8].iter().map(|b| u8::from_str_radix(b, 16).unwrap()).collect();
                let rssi = w[8].parse().unwrap();
                last[(w[1] == "right") as usize] = Some((at, bytes.clone(), rssi));
                if bytes[0] & 0x54 == 0 {
                    // None is in the case: then only one of them speaks.
                    last[(w[1] == "left") as usize] = None;
                }
                r.said(at, w[1] == "left", &bytes, rssi);
            }
            "plays" => r.put(at, Input::Playing(w[2] == "on")),
            "sound" => r.put(at, Input::Audio(if w[2] == "Connected" { Audio::Connected } else { Audio::Disconnected })),
            "link" => r.put(at, Input::Link(w[2] == "up")),
            "usage" => {
                usage = Some(Usage { sound: w[2] == "true", microphone: w[3] == "true", call: w[4] == "true", voice: w[2] == "true" && w[4] == "true", listens: w[4] == "true" });
                r.put(at, Input::Usage(usage));
            }
            "click" => r.put(at, Input::User(if w[2] == "connect" { Command::Connect } else { Command::Disconnect })),
            "take_turns" => {
                r.engine.prefs.take_turns = w[2] == "on";
                // The app stops asking then, or asks anew.
                r.put(at, Input::Usage(None));
                r.put(at, Input::Usage(usage.filter(|_| w[2] == "on")));
            }
            "back_to_last" => r.engine.prefs.back_to_last = w[2] == "on",
            "sleeps" => r.put(at, Input::Sleeping),
            "wakes" => {
                r.put(at, Input::RadioReset);
                r.put(at, Input::Awake);
            }
            _ => {}
        }
    }
    r
}
