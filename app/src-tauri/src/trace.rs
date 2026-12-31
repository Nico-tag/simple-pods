//! What the log needs to measure an action or an ear, worked out from the messages that pass by.

use bud_core::Millis;
use bud_core::advert::{Advert, Side};
use bud_core::tracker::Pair;

/// An action the user waits for. Every stage is logged with the time since the click.
#[derive(Clone, Copy, Debug)]
pub struct Action {
    pub name: &'static str,
    from: Millis,
}

impl Action {
    pub fn new(name: &'static str, now: Millis) -> Self {
        Action { name, from: now }
    }

    pub fn since(&self, now: Millis) -> Millis {
        now - self.from
    }

    pub fn stage(&self, now: Millis, what: &str) -> String {
        format!("{} +{} ms: {what}", self.name, self.since(now))
    }
}

/// What the pair sent, in the bytes that say something about ears, case and lid.
fn essence(data: &[u8]) -> &[u8] {
    data.get(5..11).unwrap_or(&[])
}

/// With spaces: the log hides anything that could be an address, such as 12 digits in a row.
pub fn hex(data: &[u8]) -> String {
    data.iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(" ")
}

#[derive(Debug, Default)]
struct Bud {
    last: Option<Millis>,
    said: Vec<u8>,
    count: u32,
}

/// Listens in on the accepted broadcasts.
#[derive(Debug, Default)]
pub struct Air {
    buds: [Bud; 2],
    since: Millis,
    last: Option<Millis>,
    silence: Millis,
    /// Next to the PC, of the same family, and in a layout that nobody has made public: type and
    /// length, and how often. Is a silent bud silent, or does it say something else?
    unread: Vec<([u8; 2], u32)>,
}

/// As far as his own were heard on a desk.
const NEAR: i16 = -66;

fn name(side: Side) -> &'static str {
    match side {
        Side::Left => "left",
        Side::Right => "right",
    }
}

impl Air {
    /// Lines for the log: what a bud says, when that is new, and who came out or went in.
    pub fn heard(&mut self, now: Millis, rssi: i16, data: &[u8], ad: &Advert, before: Option<Pair>, after: Option<Pair>) -> Vec<String> {
        let mut lines = Vec::new();
        let by = name(ad.primary);
        let bud = &mut self.buds[(ad.primary == Side::Right) as usize];
        let gap = bud.last.map_or("first time".into(), |t| format!("{} ms after its last", now - t));
        if bud.said != essence(data) {
            bud.said = essence(data).to_vec();
            lines.push(format!("air: {by} says {} at {rssi} dBm, {gap}", hex(&bud.said)));
        }
        bud.last = Some(now);
        bud.count += 1;
        self.silence = self.silence.max(self.last.map_or(0, |t| now - t));
        self.last = Some(now);
        if let Some(after) = after {
            let was = before.map_or((after.left.in_ear, after.right.in_ear), |p| (p.left.in_ear, p.right.in_ear));
            for (side, was, is) in [(Side::Left, was.0, after.left.in_ear), (Side::Right, was.1, after.right.in_ear)] {
                if was != is {
                    lines.push(format!("ear: {} {}, told by the {by} one, {gap}", name(side), if is { "in" } else { "OUT" }));
                }
            }
        }
        lines
    }

    pub fn unread(&mut self, rssi: i16, data: &[u8]) {
        let (Some(&[kind, len]), true) = (data.first_chunk(), rssi >= NEAR) else { return };
        match self.unread.iter_mut().find(|u| u.0 == [kind, len]) {
            Some(u) => u.1 += 1,
            None => self.unread.push(([kind, len], 1)),
        }
    }

    /// How well the pair was heard since the last summary.
    pub fn summary(&mut self, now: Millis) -> Option<String> {
        let (left, right) = (self.buds[0].count, self.buds[1].count);
        let silence = self.silence.max(self.last.map_or(0, |t| now - t.max(self.since)));
        let mut text = format!(
            "air: {left} broadcasts from the left and {right} from the right one in {} s, longest silence {silence} ms",
            (now - self.since) / 1_000
        );
        let unread: Vec<_> = self.unread.drain(..).map(|([kind, len], n)| format!("{n} times {kind:02x} {len:02x}")).collect();
        if !unread.is_empty() {
            text += &format!("; near and not readable: {}", unread.join(", "));
        }
        self.since = now;
        self.silence = 0;
        for b in &mut self.buds {
            b.count = 0;
        }
        (left + right > 0).then_some(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bud_core::sim::Frame;
    use bud_core::tracker::{Rules, Tracker};

    #[test]
    fn says_which_bud_and_who_told_it() {
        let mut air = Air::default();
        let mut tracker = Tracker::new(Rules::default());
        let mut hear = |now: Millis, f: Frame| {
            let data = f.bytes();
            let ad = Advert::parse(&data).unwrap();
            let before = tracker.pair().copied();
            let after = tracker.observe(now, f.left_primary as u64, -50, ad).unwrap().pair;
            air.heard(now, -50, &data, &ad, before, Some(after))
        };
        let by_right = |l: bool| Frame { left_primary: false, ..Frame::worn(100, 100, l, true) };
        assert_eq!(hear(1_000, by_right(true)), ["air: right says 0a aa 0f 01 00 04 at -50 dBm, first time"]);
        assert!(hear(1_400, by_right(true)).is_empty());
        let out = hear(2_000, by_right(false));
        assert_eq!(out[1], "ear: left OUT, told by the right one, 600 ms after its last");
        assert_eq!(
            air.summary(9_000).unwrap(),
            "air: 0 broadcasts from the left and 3 from the right one in 9 s, longest silence 7000 ms"
        );
        assert_eq!(air.summary(10_000), None);
    }

    /// Without what they say, and not those of the neighbours.
    #[test]
    fn counts_what_it_cannot_read() {
        let mut air = Air::default();
        for (rssi, len) in [(-50, 0x11), (-50, 0x11), (-80, 0x11), (-60, 0x19)] {
            air.unread(rssi, &[7, len, 6, 1]);
        }
        air.unread(-40, &[7]);
        let data = Frame::worn(100, 100, true, true).bytes();
        air.heard(1_000, -50, &data, &Advert::parse(&data).unwrap(), None, None);
        assert!(air.summary(2_000).unwrap().ends_with("; near and not readable: 2 times 07 11, 1 times 07 19"));
        air.heard(3_000, -50, &data, &Advert::parse(&data).unwrap(), None, None);
        assert!(!air.summary(4_000).unwrap().contains("readable"));
    }
}
