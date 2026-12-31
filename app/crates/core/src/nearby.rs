//! What an iPhone says about itself to everyone around: a few bits, no name, a changing address.
//! Meaning of the numbers: https://github.com/furiousMAC/continuity/blob/master/messages/nearby_info.md

use crate::Millis;

const NEARBY_INFO: u8 = 0x10;

/// Closer than this it lies next to the PC or in the user's hand. The neighbour's does not (assumed:
/// AirPods in the ears are heard at -50 to -70 dBm here).
const NEAR: f32 = -65.0;
/// An address that is silent for so long is gone. They change every quarter of an hour.
const GONE: Millis = 10_000;
/// The app hears of a phone in use this often.
const TELL_EVERY: Millis = 1_000;
/// And the log what was heard at all. In the test of 0.5.2 the iPhone was heard near and in use once
/// in 2 hours, and nothing told why.
const SUM_UP_EVERY: Millis = 60_000;

/// Somebody uses it: the screen is on, it was touched, it plays, it is in a call.
fn in_use(action: u8) -> bool {
    plays(action) || matches!(action, 0x07 | 0x0B)
}

/// It says itself that it plays, or that it is in a call. Music with the screen on is not among
/// them: then it only says that the screen is on.
pub fn plays(action: u8) -> bool {
    matches!(action, 0x05 | 0x09 | 0x0E)
}

/// The phones around, and whether one that is near is in use.
#[derive(Debug, Default)]
pub struct Phones {
    heard: Vec<(u64, f32, Millis)>,
    told: Option<Millis>,
}

impl Phones {
    /// Returns what a near phone in use says of itself, at most once a second.
    pub fn observe(&mut self, now: Millis, address: u64, rssi: i16, data: &[u8]) -> Option<u8> {
        let action = action(data)?;
        self.heard.retain(|(_, _, t)| now < t + GONE);
        let level = match self.heard.iter_mut().find(|(a, ..)| *a == address) {
            Some((_, level, last)) => {
                *level += (rssi as f32 - *level) * 0.3;
                *last = now;
                *level
            }
            None => {
                // One strong broadcast can be an echo.
                let level = (rssi as f32).min(NEAR - 1.0);
                self.heard.push((address, level, now));
                level
            }
        };
        let tells = in_use(action) && level >= NEAR && self.told.is_none_or(|t| now >= t + TELL_EVERY);
        if tells {
            self.told = Some(now);
        }
        tells.then_some(action)
    }
}

/// Every broadcast from Apple devices around, summed up for the log. No addresses.
#[derive(Debug, Default)]
pub struct Heard {
    since: Option<Millis>,
    all: u32,
    strongest: Option<i16>,
    said: [u32; 16],
}

impl Heard {
    /// Returns a line once a minute.
    pub fn count(&mut self, now: Millis, rssi: i16, data: &[u8]) -> Option<String> {
        let since = *self.since.get_or_insert(now);
        self.all += 1;
        if let Some(a) = action(data) {
            self.said[a as usize] += 1;
            self.strongest = self.strongest.max(Some(rssi));
        }
        if now < since + SUM_UP_EVERY {
            return None;
        }
        let h = std::mem::take(self);
        let said: Vec<_> = (0u8..).zip(h.said).filter(|(_, n)| *n > 0).map(|(a, n)| format!("{n} times {a:#04x} {}", meaning(a))).collect();
        let what = match h.strongest {
            None => "none of them with a status".into(),
            Some(dbm) => format!("with a status, the strongest at {dbm} dBm (near is {NEAR} and more): {}", said.join(", ")),
        };
        Some(format!("phones: {} broadcasts from Apple devices in {} s, {what}", h.all, (now - since) / 1_000))
    }
}

/// Finds the status in the manufacturer data, a list of (type, length, content).
pub fn action(mut data: &[u8]) -> Option<u8> {
    while let [kind, len, rest @ ..] = data {
        let content = rest.get(..*len as usize)?;
        if *kind == NEARBY_INFO {
            return content.first().map(|b| b & 0x0F);
        }
        data = &rest[*len as usize..];
    }
    None
}

pub fn meaning(action: u8) -> &'static str {
    match action {
        0x03 => "idle",
        0x05 => "AUDIO PLAYING, screen locked",
        0x07 => "screen on",
        0x09 => "VIDEO PLAYING, screen on",
        0x0A => "watch on the wrist",
        0x0B => "used a moment ago",
        0x0D => "driving",
        0x0E => "PHONE CALL",
        _ => "not known",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Near and in use counts, once a second. Far away, idle or heard once does not.
    #[test]
    fn a_near_phone_in_use() {
        let (used, idle) = ([0x10, 5, 0x47, 0x1c, 1, 2, 3], [0x10, 5, 0x43, 0x1c, 1, 2, 3]);
        let mut p = Phones::default();
        let told = |p: &mut Phones, from: Millis, a: u64, rssi: i16, data: &[u8]| (0..30).filter(|i| p.observe(from + i * 300, a, rssi, data).is_some()).count();
        assert_eq!(p.observe(0, 9, -40, &used), None, "heard once");
        assert_eq!(told(&mut p, 1_000, 1, -78, &used), 0, "the neighbour's");
        assert_eq!(told(&mut p, 20_000, 2, -45, &idle), 0, "not in use");
        assert_eq!(told(&mut p, 40_000, 3, -52, &used), 8);
    }

    #[test]
    fn sums_up_once_a_minute() {
        let mut h = Heard::default();
        let mut lines = vec![];
        for i in 0..=120u64 {
            let (rssi, data) = match i {
                0..30 => (-71, vec![0x10, 5, 0x47, 0x1c, 1, 2, 3]),
                30..60 => (-80, vec![0x10, 5, 0x43, 0x1c, 1, 2, 3]),
                _ => (-40, vec![0x07, 1, 1]),
            };
            lines.extend(h.count(i * 1_000, rssi, &data));
        }
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0], "phones: 61 broadcasts from Apple devices in 60 s, with a status, the strongest at -71 dBm (near is -65 and more): 30 times 0x03 idle, 30 times 0x07 screen on");
        assert_eq!(h.count(121_000, -40, &[7, 1, 1]).unwrap(), "phones: 61 broadcasts from Apple devices in 60 s, none of them with a status");
    }

    #[test]
    fn finds_the_status_behind_other_messages() {
        assert_eq!(action(&[0x10, 5, 0x47, 0x1c, 1, 2, 3]), Some(7));
        assert_eq!(action(&[0x0c, 2, 0xaa, 0xbb, 0x10, 2, 0x0e, 0x18]), Some(0x0e));
        for broken in [&[][..], &[0x10], &[0x10, 5, 0x47], &[0x10, 0], &[0x07, 25, 1, 0x27]] {
            assert_eq!(action(broken), None);
        }
    }
}
