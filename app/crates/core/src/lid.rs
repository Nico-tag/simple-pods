//! Is the lid open? Two buds answer, each under its own address and with its own counter, and
//! the second one is up to a second late. This turns their reports into single events.
//!
//! What one bud says comes in order, so a change reported by the bud that is leading counts at
//! once. What the other one says counts when it is news, not when it is an echo. The cases in
//! the tests come from a real pair (`tests/laptop.rs`).

use crate::Millis;

/// The second bud was up to 0.9 s late on the laptop.
const ECHO: Millis = 1_000;
/// The second bud can say "open" for the first time after the first one said "closed". Later than
/// this it means the next opening. The counter does not tell: after a sleep in the case it starts
/// again, so an opening can have the number of the last one (1819 s in the log of 0.5.0).
const LATE: Millis = 4_000;
/// After this much silence, an unknown address that says "open" is a new opening.
const SILENCE: Millis = 8_000;
/// Addresses change about every 15 minutes.
const MEMORY: Millis = 15 * 60_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    Opened,
    Closed,
}

#[derive(Clone, Copy, Debug)]
struct Report {
    address: u64,
    open: bool,
    counter: u8,
    /// Since when this bud says so.
    since: Millis,
    last: Millis,
}

#[derive(Clone, Copy, Debug)]
struct Known {
    open: bool,
    by: u64,
    counter: u8,
    since: Millis,
}

#[derive(Debug, Default)]
pub struct Lid {
    reports: Vec<Report>,
    known: Option<Known>,
    last: Millis,
}

impl Lid {
    pub fn is_open(&self) -> Option<bool> {
        self.known.map(|k| k.open)
    }

    pub fn observe(&mut self, now: Millis, address: u64, open: bool, counter: u8) -> Option<Change> {
        self.reports.retain(|r| now.saturating_sub(r.last) < MEMORY);
        let silent = now.saturating_sub(self.last) >= SILENCE;
        self.last = now;

        let before = self.reports.iter().find(|r| r.address == address).copied();
        let news = before.is_none_or(|r| (r.open, r.counter) != (open, counter));
        let since = before.filter(|_| !news).map_or(now, |r| r.since);
        self.reports.retain(|r| r.address != address);
        self.reports.push(Report { address, open, counter, since, last: now });

        let counts = match self.known {
            None => true,
            Some(k) if k.open == open => {
                // Open twice in a row: the closing between them was not heard.
                let skipped = k.by == address && before.is_some_and(|r| r.open && r.counter != counter);
                open && (skipped || (silent && before.is_none()))
            }
            Some(k) if k.by == address => true,
            Some(k) => {
                let echo_of_the_last_opening = open && k.counter == counter && now < k.since + LATE;
                // Silent since then, this is its first word on it, even if it is the same word.
                let older_than_what_is_known = since < k.since && before.is_some_and(|r| r.last > k.since || now < k.since + LATE);
                !echo_of_the_last_opening && !older_than_what_is_known && now.saturating_sub(k.since) >= ECHO
            }
        };
        if !counts {
            return None;
        }
        self.known = Some(Known { open, by: address, counter, since: now });
        Some(if open { Change::Opened } else { Change::Closed })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Change::*;

    const A: u64 = 1;
    const B: u64 = 2;

    fn run(steps: &[(Millis, u64, bool, u8)]) -> Vec<(Millis, Change)> {
        let mut lid = Lid::default();
        steps.iter().filter_map(|&(t, a, open, n)| lid.observe(t, a, open, n).map(|c| (t, c))).collect()
    }

    #[test]
    fn two_buds_make_one_event() {
        let seen = run(&[
            (0, A, true, 1),
            (100, B, true, 1),
            (2_000, B, false, 1),
            (2_100, A, false, 1),
            (4_000, A, true, 2),
            (4_900, B, true, 2),
        ]);
        assert_eq!(seen, [(0, Opened), (2_000, Closed), (4_000, Opened)]);
    }

    #[test]
    fn a_late_open_after_the_closing_is_an_echo() {
        let seen = run(&[(0, A, true, 1), (700, A, false, 1), (900, B, true, 1), (1_700, B, true, 1), (1_900, B, false, 1)]);
        assert_eq!(seen, [(0, Opened), (700, Closed)]);
    }

    #[test]
    fn buds_with_different_counters_do_not_fight() {
        // After one bud was out, their counters differ (156.9 s in the log).
        let mut steps = vec![(0, A, true, 1), (200, B, true, 2)];
        for i in 0..20 {
            steps.push((3_000 + i * 200, A, false, 1));
            steps.push((3_090 + i * 200, B, i > 3, 2));
        }
        steps.retain(|s| s.1 == A || s.0 < 3_000 || !s.2);
        assert_eq!(run(&steps), [(0, Opened), (3_000, Closed)]);
    }

    #[test]
    fn a_missed_closing_does_not_hide_the_next_opening() {
        assert_eq!(run(&[(0, A, true, 1), (5_000, A, true, 2)]).len(), 2);
        // Same bud, same number, after a pause: the lid simply stayed open.
        assert_eq!(run(&[(0, A, true, 1), (60_000, A, true, 1)]).len(), 1);
        // New address after a pause: another day, another opening.
        assert_eq!(run(&[(0, A, true, 1), (60_000, B, true, 1)]).len(), 2);
    }

    /// 1807.47 to 1819.39 s: closed with number 1, and after eleven seconds opened with number 1.
    #[test]
    fn after_a_sleep_the_counter_starts_again() {
        let seen = run(&[
            (0, A, true, 1),
            (10, B, true, 1),
            (3_290, B, false, 1),
            (3_640, A, false, 1),
            (14_490, A, true, 1),
            (15_210, B, true, 1),
        ]);
        assert_eq!(seen, [(0, Opened), (3_290, Closed), (14_490, Opened)]);
        // The first one's closing was not heard. And 1063.74 s: a new address, ten minutes later.
        assert_eq!(run(&[(0, A, true, 1), (10, B, true, 1), (3_290, B, false, 1), (14_490, A, true, 1)]).len(), 3);
        assert_eq!(run(&[(0, A, true, 1), (3_290, A, false, 1), (648_000, B, true, 1)]).len(), 3);
    }

    #[test]
    fn follows_the_other_bud_when_the_leader_goes_quiet() {
        assert_eq!(run(&[(0, A, true, 1), (5_000, B, true, 1), (9_000, B, false, 1)]), [(0, Opened), (9_000, Closed)]);
        // Even inside the echo time, as soon as it is over.
        assert_eq!(run(&[(0, A, true, 1), (500, B, false, 1), (1_100, B, false, 1)]), [(0, Opened), (1_100, Closed)]);
    }
}
