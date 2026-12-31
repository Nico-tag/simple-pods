//! Everything that happens to the pair, with the moment it happened. Watchers write, the tests
//! read. All numbers in the results come from here.

use bud_core::advert::{Advert, Link};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sign {
    /// The Bluetooth link to this PC.
    Link(bool),
    /// The PC can play on the pair.
    Sound(bool),
    /// A broadcast of the pair.
    Said(Advert),
}

type History = Vec<(Instant, Sign)>;

#[derive(Clone, Default)]
pub struct Trace(Arc<(Mutex<History>, Condvar)>);

/// What the pair said after it was let go.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Taken {
    /// "Nobody has me."
    pub free: Option<Duration>,
    /// "A device has me."
    pub held: Option<Duration>,
}

impl Trace {
    pub fn add(&self, sign: Sign) {
        self.add_at(Instant::now(), sign);
    }

    fn add_at(&self, at: Instant, sign: Sign) {
        self.0.0.lock().unwrap().push((at, sign));
        self.0.1.notify_all();
    }

    /// Waits until `find` finds something in what happened since `since`.
    fn wait<T>(&self, since: Instant, limit: Duration, mut find: impl FnMut(&[(Instant, Sign)]) -> Option<T>) -> Option<T> {
        let mut history = self.0.0.lock().unwrap();
        loop {
            let first = history.partition_point(|h| h.0 < since);
            if let Some(found) = find(&history[first..]) {
                return Some(found);
            }
            let left = (since + limit).checked_duration_since(Instant::now())?;
            history = self.0.1.wait_timeout(history, left).unwrap().0;
        }
    }

    /// How long after `since` the first such sign came.
    pub fn first(&self, since: Instant, limit: Duration, is: impl Fn(&Sign) -> bool) -> Option<Duration> {
        self.wait(since, limit, |h| h.iter().find(|h| is(&h.1)).map(|h| h.0 - since))
    }

    /// Until another device has the pair. Right after letting go it may still say that it is held:
    /// by this PC. So it has to say "free" first, or 3 s have to pass.
    pub fn taken(&self, since: Instant, limit: Duration) -> Taken {
        let read = |h: &[(Instant, Sign)]| {
            let mut t = Taken::default();
            for (at, sign) in h {
                let Sign::Said(ad) = sign else { continue };
                let after = *at - since;
                if ad.link == Link::Disconnected {
                    t.free.get_or_insert(after);
                } else if ad.link.held_by_a_device() && (t.free.is_some() || after > Duration::from_secs(3)) {
                    t.held = Some(after);
                    break;
                }
            }
            t
        };
        self.wait(since, limit, |h| Some(read(h)).filter(|t| t.held.is_some())).unwrap_or_else(|| {
            let history = self.0.0.lock().unwrap();
            read(&history[history.partition_point(|h| h.0 < since)..])
        })
    }

    /// The pauses between broadcasts since then, sorted.
    pub fn pauses(&self, since: Instant) -> Vec<Duration> {
        let history = self.0.0.lock().unwrap();
        let said: Vec<_> = history.iter().filter(|h| h.0 >= since && matches!(h.1, Sign::Said(_))).map(|h| h.0).collect();
        let mut pauses: Vec<_> = said.windows(2).map(|w| w[1] - w[0]).collect();
        pauses.sort();
        pauses
    }

    /// The last thing that `pick` picks.
    pub fn last<T>(&self, pick: impl Fn(&Sign) -> Option<T>) -> Option<T> {
        self.0.0.lock().unwrap().iter().rev().find_map(|h| pick(&h.1))
    }

    pub fn count(&self, since: Instant, is: impl Fn(&Sign) -> bool) -> usize {
        self.0.0.lock().unwrap().iter().filter(|h| h.0 >= since && is(&h.1)).count()
    }
}

/// The value that this share of all values does not exceed.
pub fn share<T: Copy>(sorted: &[T], part: f32) -> Option<T> {
    sorted.get(((sorted.len() as f32 * part).ceil() as usize).max(1) - 1).copied()
}

/// "median 1234 ms of 4 (980 to 2300)", and how many never happened.
pub fn sum_up(all: &[Option<Duration>]) -> String {
    let mut there: Vec<_> = all.iter().flatten().map(|d| d.as_millis()).collect();
    there.sort();
    let failed = all.len() - there.len();
    let failed = if failed > 0 { format!(", {failed} NEVER") } else { String::new() };
    match (share(&there, 0.5), there.first(), there.last()) {
        (Some(m), Some(a), Some(b)) => format!("median {m} ms of {} ({a} to {b}){failed}", there.len()),
        _ => format!("no value{failed}"),
    }
}

/// When the tone came or went. `heard` is its loudness over time, `loud` and `quiet` what it is
/// with and without the tone. A single value on the other side is a click, not the tone.
pub fn edge(heard: &[(Instant, f32)], since: Instant, quiet: f32, loud: f32, comes: bool) -> Option<Duration> {
    let line = quiet + (loud - quiet) * if comes { 0.5 } else { 0.25 };
    let there = |h: &(Instant, f32)| (h.1 > line) == comes;
    let after: Vec<_> = heard.iter().filter(|h| h.0 >= since).collect();
    after.windows(3).find(|w| w.iter().all(|h| there(h))).map(|w| w[0].0 - since)
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: Duration = Duration::from_secs(1);

    fn said(link: Link) -> Sign {
        let mut ad = Advert::parse(&bud_core::sim::Frame::worn(80, 70, true, true).bytes()).unwrap();
        ad.link = link;
        Sign::Said(ad)
    }

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[test]
    fn the_pc_itself_is_not_the_other_device() {
        let (t, trace) = (Instant::now() - 10 * S, Trace::default());
        for (at, link) in [(20, Link::Music), (150, Link::Music), (400, Link::Disconnected), (900, Link::Disconnected), (2_100, Link::Idle)] {
            trace.add_at(t + ms(at), said(link));
        }
        assert_eq!(trace.taken(t, 5 * S), Taken { free: Some(ms(400)), held: Some(ms(2_100)) });
    }

    #[test]
    fn a_missed_free_only_counts_after_three_seconds() {
        let (t, trace) = (Instant::now() - 10 * S, Trace::default());
        trace.add_at(t + ms(2_000), said(Link::Idle));
        assert_eq!(trace.taken(t, 5 * S), Taken::default());
        trace.add_at(t + ms(3_100), said(Link::Idle));
        assert_eq!(trace.taken(t, 5 * S), Taken { free: None, held: Some(ms(3_100)) });
    }

    #[test]
    fn waits_for_what_comes_later_and_gives_up_in_time() {
        let (t, trace) = (Instant::now(), Trace::default());
        let later = trace.clone();
        let other = std::thread::spawn(move || {
            std::thread::sleep(ms(30));
            later.add(Sign::Link(true));
        });
        assert!(trace.first(t, S, |s| *s == Sign::Link(true)).unwrap() >= ms(30));
        other.join().unwrap();
        let t = Instant::now();
        assert_eq!(trace.first(t, ms(40), |s| *s == Sign::Link(true)), None);
        assert!(t.elapsed() < ms(400));
    }

    #[test]
    fn finds_the_edges_of_a_tone() {
        let t = Instant::now();
        let tone = |i: u64| if (20..60).contains(&i) { 0.3 } else if i == 5 || i == 40 { 0.15 } else { 0.01 };
        let heard: Vec<_> = (0..100).map(|i| (t + ms(5 * i), tone(i))).collect();
        assert_eq!(edge(&heard, t, 0.01, 0.3, true), Some(ms(100)));
        assert_eq!(edge(&heard, t + ms(150), 0.01, 0.3, false), Some(ms(150)));
        assert_eq!(edge(&heard, t + ms(350), 0.01, 0.3, true), None);
    }

    #[test]
    fn sums_up() {
        assert_eq!(sum_up(&[Some(ms(30)), None, Some(ms(10)), Some(ms(20))]), "median 20 ms of 3 (10 to 30), 1 NEVER");
        assert_eq!(sum_up(&[]), "no value");
        assert_eq!(share(&[1, 2, 3, 4, 5, 6, 7, 8, 9, 10], 0.9), Some(9));
    }
}
