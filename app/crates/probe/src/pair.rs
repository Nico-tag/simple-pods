//! The pair of AirPods and what can be done with it. `Real` asks Windows. `Imaginary` behaves the
//! same way with made-up times, so the whole run can be rehearsed on any PC: `--demo`.

use crate::log::Log;
use crate::trace::{Sign, Trace};
use bud_core::advert::{Advert, Side};
use bud_core::models;
use bud_core::privacy::mask;
use bud_core::sim::Frame;
use bud_win::audio::{self, Request};
use bud_win::ble::{Filter, Heard, Pace, Search, Watcher};
use bud_win::link::{self, Link};
use bud_win::paired::{self, Paired};
use bud_win::{private, radio};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows_core::GUID;

pub type Problem = Box<dyn std::error::Error>;

/// One way to listen for broadcasts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hearing {
    pub pace: Pace,
    pub every_one: bool,
    pub filter: Filter,
    /// While Windows looks for new devices.
    pub search: bool,
}

impl Hearing {
    /// What the app does.
    pub const APP: Hearing = Hearing { pace: Pace::Fast, every_one: true, filter: Filter::AirPodsOnly, search: false };
    /// What the app did up to 0.5.0 while it connected.
    pub const CALLING: Hearing = Hearing { pace: Pace::Easy, ..Hearing::APP };
}

pub trait Pair: Sync {
    fn trace(&self) -> &Trace;
    /// Its sound device; `None` in the rehearsal, which plays on the usual one.
    fn container(&self) -> Option<GUID>;
    /// Sends the request to the driver, only for music or also for calls.
    fn ask(&self, what: Request, calls: Calls);
    /// Cuts the Bluetooth link.
    fn cut(&self);
    /// Brings the link up without sound. Returns when the pair has answered.
    fn warm(&self);
    /// Whether other devices may call this PC.
    fn reachable(&self, on: bool) -> Result<(), Problem>;
    fn listen(&mut self, how: Hearing) -> Result<(), Problem>;
    fn try_private_channel(&self) -> String;
    /// Only for the rehearsal: the user takes this one out, or puts it back.
    fn pretend(&self, _side: Side, _in_ear: bool) {}
    /// Only for the rehearsal: the user presses play on the iPhone.
    fn pretend_play(&self) {}
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Calls {
    With,
    Without,
    Only,
}

// ---------------------------------------------------------------- the real one

pub struct Real {
    paired: Paired,
    container: GUID,
    drivers: Vec<String>,
    line: Link,
    trace: Trace,
    log: Log,
    watcher: Option<Watcher>,
    search: Option<Search>,
}

pub fn find() -> Result<Paired, Problem> {
    let mut found: Vec<_> = paired::list()?.into_iter().filter(Paired::is_airpods).collect();
    found.sort_by_key(|p| !p.connected);
    found.into_iter().next().ok_or_else(|| {
        "No AirPods are paired with this PC. Pair them in Settings > Bluetooth & devices, then run this again.".into()
    })
}

impl Real {
    pub fn new(log: &Log) -> Result<Self, Problem> {
        let paired = find()?;
        report(log, &paired)?;
        let container = paired.container.ok_or("Windows gives no container id for this pair.")?;
        let drivers = audio::drivers(container)?;
        if drivers.is_empty() {
            return Err("Windows has no \"Headphones\" output for them. Run this again and type r.".into());
        }
        let trace = Trace::default();

        let (to, out) = (trace.clone(), log.clone());
        let line = Link::watch(paired.address, move |up| {
            to.add(Sign::Link(up));
            out.quiet(&format!("link {}", if up { "UP" } else { "down" }));
        })?;

        // The signal comes on a system thread that must not wait, so the looking happens here.
        let (tx, rx) = channel::<()>();
        let (ready, going) = channel();
        let (to, out) = (trace.clone(), log.clone());
        std::thread::spawn(move || {
            bud_win::init_thread();
            let _ = tx.send(());
            let watch = audio::Watch::start(
                move || {
                    let _ = tx.send(());
                },
                || {},
            );
            let _ = ready.send(watch.as_ref().map(|_| ()).map_err(Clone::clone));
            let mut before = None;
            for () in rx {
                let on = audio::output(container).is_ok_and(|o| o == audio::Output::Active);
                if before.replace(on) != Some(on) {
                    to.add(Sign::Sound(on));
                    out.quiet(&format!("sound output {}", if on { "ON" } else { "off" }));
                }
            }
        });
        going.recv()??;
        Ok(Real { paired, container, drivers, line, trace, log: log.clone(), watcher: None, search: None })
    }
}

/// This PC was made unreachable and is not reachable again yet.
static UNREACHABLE: AtomicBool = AtomicBool::new(false);

/// For the moment the window is closed half-way.
pub fn undo() {
    if UNREACHABLE.swap(false, Ordering::Relaxed) {
        let _ = link::set_reachable(true, false);
    }
    bud_win::tone::put_back();
}

fn report(log: &Log, p: &Paired) -> Result<(), Problem> {
    log.keep_out(&p.name);
    log.quiet(&format!("radio on: {:?}, reachable: {:?}", radio::is_on(), link::is_reachable()));
    let product = p.product.map(|(v, d)| format!("{v:04x}:{d:04x}"));
    log.say(&format!(
        "Found: {} ({}), product {}, connected here: {}",
        p.name,
        p.product.and_then(|(_, d)| models::find(d)).map_or("model unknown", |m| m.name),
        product.as_deref().unwrap_or("not stored"),
        if p.connected { "yes" } else { "no" }
    ));
    for e in audio::endpoints()?.iter().filter(|e| e.container.is_some() && e.container == p.container) {
        let filter = e.filter.as_deref().map_or("none".into(), mask);
        log.quiet(&format!("  endpoint '{}' state={} filter={filter}", e.name, e.state));
    }
    Ok(())
}

impl Pair for Real {
    fn trace(&self) -> &Trace {
        &self.trace
    }

    fn container(&self) -> Option<GUID> {
        Some(self.container)
    }

    fn ask(&self, what: Request, calls: Calls) {
        let wanted: Vec<_> = self
            .drivers
            .iter()
            .filter(|d| match calls {
                Calls::With => true,
                Calls::Without => audio::is_music(d),
                Calls::Only => !audio::is_music(d),
            })
            .cloned()
            .collect();
        match audio::request_to(&wanted, what) {
            Ok(answers) => {
                for a in &answers {
                    let said = a.result.as_ref().map_or_else(|e| format!("{:08x}", e.code().0), |()| "accepted".into());
                    let who = if a.is_music() { "music" } else { "calls" };
                    self.log.quiet(&format!("{what:?}, {who}: {said} in {} ms", a.took.as_millis()));
                }
            }
            Err(e) => self.log.say(&format!("{what:?} failed: {e}")),
        }
    }

    fn cut(&self) {
        let r = link::drop_link(self.paired.address);
        self.log.quiet(&format!("link cut: {}", r.map_or_else(|e| e.to_string(), |()| "ok".into())));
    }

    fn warm(&self) {
        let r = self.line.warm();
        self.log.quiet(&format!("asked over the link: {}", r.map_or_else(|e| e.to_string(), |()| "answered".into())));
    }

    fn reachable(&self, on: bool) -> Result<(), Problem> {
        if !on && !link::is_reachable()? {
            return Err("nothing can call this PC as it is".into());
        }
        let visible = link::is_visible();
        let r = link::set_reachable(on, !on && visible.as_ref().is_ok_and(|v| *v));
        UNREACHABLE.store(!on && r.is_ok(), Ordering::Relaxed);
        self.log.quiet(&format!("visible {visible:?}, reachable {on}: {:?}, is now {:?}", r.as_ref().map_err(|e| e.code()), link::is_reachable()));
        Ok(r?)
    }

    fn listen(&mut self, how: Hearing) -> Result<(), Problem> {
        let model = self.paired.product.map(|(_, m)| m);
        let (trace, out, out2) = (self.trace.clone(), self.log.clone(), self.log.clone());
        let known: Mutex<HashMap<u64, Vec<u8>>> = Mutex::default();
        let hear = move |h: Heard| {
            let Ok(ad) = Advert::parse(&h.data) else { return };
            let mine = model.is_none_or(|m| m == ad.model);
            if mine {
                trace.add(Sign::Said(ad));
            }
            // The encrypted end changes all the time and says nothing here.
            let public: Vec<u8> = h.data.iter().take(11).copied().collect();
            let mut known = known.lock().unwrap();
            if known.get(&h.address) != Some(&public) {
                let hex: String = public.iter().map(|b| format!("{b:02x}")).collect();
                let whose = if mine { "" } else { "(other pair) " };
                out.quiet(&format!("{whose}..{:04x} {:4} dBm {hex} {}", h.address & 0xFFFF, h.rssi, describe(&ad)));
                known.insert(h.address, public);
            }
        };
        let stopped = move |why| out2.say(&format!("Windows stopped listening: {why:?}"));
        // The new one starts before the old one stops: no gap.
        let watcher = Watcher::start(how.filter, how.pace, how.every_one, hear, stopped)?;
        self.log.quiet(&format!("listening {}", watcher.how));
        self.watcher = Some(watcher);
        self.search = None;
        if how.search {
            self.search = Some(Search::start()?);
            self.log.quiet("Windows looks for new devices as well");
        }
        Ok(())
    }

    fn try_private_channel(&self) -> String {
        private::try_private_channel(self.paired.address)
    }

}

fn describe(a: &Advert) -> String {
    let pct = |b: Option<u8>| b.map_or("--".into(), |v| format!("{v}%"));
    let pod = |p: &bud_core::advert::Pod| {
        format!("{}{}{}", pct(p.battery), if p.charging { "+" } else { "" }, if p.in_ear { " in ear" } else { "" })
    };
    let case = format!("{}{}", pct(a.case.battery), if a.case.charging { "+" } else { "" });
    format!("L {} | R {} | case {case} | lid {:?} #{} | {:?}", pod(&a.left), pod(&a.right), a.lid, a.lid_counter, a.link)
}

// ---------------------------------------------------------------- the imaginary one

struct State {
    frame: Frame,
    link: bool,
    every: Duration,
    /// Counts the cuts and requests, so that a later one makes an earlier one's effects void.
    step: u32,
    left_out: Option<Instant>,
}

pub struct Imaginary {
    state: Arc<Mutex<State>>,
    trace: Trace,
    log: Log,
}

impl Imaginary {
    pub fn new(log: &Log) -> Self {
        let mut frame = Frame::worn(80, 70, true, true);
        frame.link = 5;
        let state = Arc::new(Mutex::new(State { frame, link: false, every: Duration::from_millis(120), step: 0, left_out: None }));
        let trace = Trace::default();
        trace.add(Sign::Link(false));
        trace.add(Sign::Sound(false));
        let (mine, to) = (state.clone(), trace.clone());
        std::thread::spawn(move || {
            loop {
                let (bytes, every) = {
                    let mut s = mine.lock().unwrap();
                    if s.left_out.is_some_and(|t| t.elapsed() > Duration::from_secs(16)) {
                        s.frame.left_ear = false;
                    }
                    (s.frame.bytes(), s.every)
                };
                if let Ok(ad) = Advert::parse(&bytes) {
                    to.add(Sign::Said(ad));
                }
                std::thread::sleep(every);
            }
        });
        log.say("REHEARSAL with an imaginary pair: none of these numbers mean anything.");
        Imaginary { state, trace, log: log.clone() }
    }

    /// Does all of this one after the other, unless something else is started meanwhile.
    fn then(&self, steps: Vec<(u64, Change)>) {
        let (state, trace, log) = (self.state.clone(), self.trace.clone(), self.log.clone());
        let step = {
            let mut s = state.lock().unwrap();
            s.step += 1;
            s.step
        };
        std::thread::spawn(move || {
            for (after, change) in steps {
                std::thread::sleep(Duration::from_millis(after));
                let mut s = state.lock().unwrap();
                if s.step != step {
                    return;
                }
                match change {
                    Change::Link(up) if s.link != up => {
                        s.link = up;
                        trace.add(Sign::Link(up));
                        log.quiet(&format!("link {}", if up { "UP" } else { "down" }));
                    }
                    Change::Link(_) => {}
                    Change::Sound(on) => {
                        trace.add(Sign::Sound(on));
                        log.quiet(&format!("sound output {}", if on { "ON" } else { "off" }));
                    }
                    Change::Says(link) => s.frame.link = link,
                }
            }
        });
    }
}

enum Change {
    Link(bool),
    Sound(bool),
    Says(u8),
}

impl Pair for Imaginary {
    fn trace(&self) -> &Trace {
        &self.trace
    }
    fn container(&self) -> Option<GUID> {
        None
    }
    fn ask(&self, what: Request, calls: Calls) {
        self.log.quiet(&format!("{what:?}, calls {calls:?}"));
        if calls == Calls::Only {
            return;
        }
        let up = self.state.lock().unwrap().link;
        match what {
            Request::Connect => {
                let call = if up { 0 } else { 900 };
                self.then(vec![(call, Change::Link(true)), (250, Change::Sound(true)), (100, Change::Says(5))]);
            }
            Request::Disconnect => self.then(vec![
                (120, Change::Sound(false)),
                (2_900, Change::Link(false)),
                (300, Change::Says(0)),
                (2_000, Change::Says(4)),
            ]),
        }
    }
    fn cut(&self) {
        self.log.quiet("link cut");
        self.then(vec![(30, Change::Link(false)), (20, Change::Sound(false)), (300, Change::Says(0)), (1_900, Change::Says(4))]);
    }
    fn warm(&self) {
        self.then(vec![(900, Change::Link(true))]);
        std::thread::sleep(Duration::from_millis(1_100));
    }
    fn reachable(&self, _: bool) -> Result<(), Problem> {
        Ok(())
    }
    fn listen(&mut self, how: Hearing) -> Result<(), Problem> {
        self.log.quiet(&format!("listening {how:?}"));
        self.state.lock().unwrap().every = Duration::from_millis(if how.search { 60 } else if how.pace == Pace::Fast { 120 } else { 500 });
        Ok(())
    }
    fn try_private_channel(&self) -> String {
        "imaginary".into()
    }
    fn pretend(&self, side: Side, in_ear: bool) {
        let mut s = self.state.lock().unwrap();
        match side {
            // Like the real one that does not speak: nothing for a while, then all at once.
            Side::Left if !in_ear => s.left_out = Some(Instant::now()),
            Side::Left => (s.left_out, s.frame.left_ear) = (None, true),
            Side::Right => s.frame.right_ear = in_ear,
        }
    }
    fn pretend_play(&self) {
        self.state.lock().unwrap().frame.link = 5;
    }
}
