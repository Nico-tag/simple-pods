//! One line in the log for every hand back, with all that could decide how it went. The fifth test
//! on the laptop had 51 of them in five logs, and comparing them took a script.

use bud_core::Millis;
use bud_core::engine::{Audio, Phase, Snapshot};
use bud_core::advert::Link;

/// What the sound driver said begins like this in the log.
pub const DRIVER: &str = "the sound driver answered: ";

#[derive(Default)]
pub struct Tally {
    came: Option<Came>,
    /// Who had them when this PC asked for them.
    from: &'static str,
    count: u32,
    now: Option<HandBack>,
}

/// How they came here, when, and from whom.
#[derive(Clone, Copy)]
struct Came {
    by: &'static str,
    at: Millis,
    from: &'static str,
}

struct HandBack {
    clicked: bool,
    from: Millis,
    came: Option<Came>,
    /// The first request to the sound driver, and its answer.
    asked: Option<Millis>,
    driver: Option<String>,
    link_down: Option<Millis>,
    link_back: u32,
    released: bool,
}

fn seconds(t: Millis) -> String {
    format!("{:.1} s", t as f64 / 1_000.0)
}

impl Tally {
    /// This PC asks for them now, and this is what they said last.
    pub fn fetches(&mut self, link: Option<Link>) {
        self.from = match link {
            Some(Link::Disconnected) => "nobody",
            Some(l) if l.held_by_a_device() => "the other device",
            _ => "",
        };
    }

    pub fn arrived(&mut self, now: Millis, how: &'static str) {
        self.came = Some(Came { by: how, at: now, from: std::mem::take(&mut self.from) });
        // Brought by Windows on waking, they are on their way back in the same moment.
        if let Some(h) = self.now.as_mut().filter(|h| h.asked.is_none()) {
            h.came = self.came;
        }
    }

    pub fn asked(&mut self, now: Millis) {
        if let Some(h) = &mut self.now {
            h.asked.get_or_insert(now);
        }
    }

    pub fn note(&mut self, text: &str) {
        if let (Some(h), Some(said)) = (&mut self.now, text.strip_prefix(DRIVER))
            && h.asked.is_some()
        {
            h.driver.get_or_insert(said.into());
        }
    }

    pub fn link(&mut self, now: Millis, up: bool) {
        let Some(h) = self.now.as_mut().filter(|h| h.asked.is_some()) else { return };
        if !up {
            h.link_down.get_or_insert(now);
        } else if h.link_down.is_some() {
            h.link_back += 1;
        }
    }

    /// After every change of the phase. Returns the line when there is nothing more to come.
    /// `clicked`: with the button, and not by the case.
    pub fn phase(&mut self, now: Millis, s: &Snapshot, clicked: bool) -> Option<String> {
        if s.phase == Phase::Disconnecting && self.now.is_none() {
            self.now = Some(HandBack {
                clicked,
                from: now,
                came: self.came,
                asked: None,
                driver: None,
                link_down: None,
                link_back: 0,
                released: false,
            });
        }
        let h = self.now.as_mut()?;
        h.released |= s.phase == Phase::Released;
        let how = match s.phase {
            Phase::Disconnecting | Phase::HandingBack | Phase::Released => return None,
            Phase::HandedBack => format!("the other device had them after {}", seconds(s.taken_at.unwrap_or(now) - h.from)),
            Phase::DisconnectFailed => "Windows did not let go".into(),
            _ if s.audio == Audio::Connected => format!("they stayed or came back, {} later", seconds(now - h.from)),
            Phase::Connecting => format!("connected again after {}", seconds(now - h.from)),
            _ if h.released => "nobody took them".into(),
            _ => "nobody said who has them".into(),
        };
        let h = self.now.take()?;
        self.count += 1;
        let mut line = format!("HAND BACK {}, {}: ", self.count, if h.clicked { "the button" } else { "the case or by itself" });
        line += &match h.came {
            Some(c) if c.from.is_empty() => format!("came by {} {} before", c.by, seconds(h.from - c.at)),
            Some(c) => format!("came by {} from {} {} before", c.by, c.from, seconds(h.from - c.at)),
            None => "here since before the app".into(),
        };
        let after = |t: Option<Millis>| t.map_or("never".into(), |t| format!("after {}", seconds(t - h.from)));
        line += &format!("; let go {}; driver: {}; link down {}", after(h.asked), h.driver.as_deref().unwrap_or("no answer"), after(h.link_down));
        if h.link_back > 0 {
            line += &format!("; link back here {} times", h.link_back);
        }
        Some(format!("{line}; {how}"))
    }
}
