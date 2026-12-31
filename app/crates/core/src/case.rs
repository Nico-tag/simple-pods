//! The charging case speaks for itself, also when it is empty: message 07 with length 0x11, all of it
//! encrypted. In the first test on the laptop it changed at every movement of the lid, and also
//! 3.5 and 0.6 s before the first bud went in (the first laptop log, 127.8 and
//! 130.7 s).
//!
//! That could be the earliest sign that he is putting them away. It is only written to the log for
//! now: opening and closing look the same, it was seen just once with both in the ears, and the cases
//! of other people send the same.

use crate::Millis;
use crate::advert::PROXIMITY_PAIRING;

const CASE_LEN: u8 = 0x11;
/// Next to the PC. His own was heard at -44 to -64 dBm.
const NEAR: i16 = -66;
/// Silent for longer, a new word is no news.
const SAME_CASE: Millis = 20 * 60_000;

#[derive(Debug, Default)]
pub struct Cases {
    heard: Vec<(u64, Vec<u8>, Millis)>,
}

impl Cases {
    /// Returns whether a case next to the PC says something else than before.
    pub fn changed(&mut self, now: Millis, address: u64, rssi: i16, data: &[u8]) -> bool {
        if data.len() < 3 || data[0] != PROXIMITY_PAIRING || data[1] != CASE_LEN || rssi < NEAR {
            return false;
        }
        self.heard.retain(|(_, _, t)| now < t + SAME_CASE);
        match self.heard.iter_mut().find(|(a, ..)| *a == address) {
            Some((_, said, t)) => {
                *t = now;
                let new = said != data;
                if new {
                    *said = data.to_vec();
                }
                new
            }
            None => {
                self.heard.push((address, data.to_vec(), now));
                true
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tells_a_new_word_once() {
        let mut c = Cases::default();
        // The first 11 bytes, as in the log of the first test. The rest is not known.
        let (one, two) = ([7, 0x11, 6, 0xc9, 0x3e, 0x9c, 0x47], [7, 0x11, 6, 0x0f, 0x42, 0xc4, 0xfd]);
        assert!(c.changed(0, 1, -44, &one));
        assert!(!c.changed(200, 1, -50, &one));
        assert!(c.changed(400, 1, -60, &two));
        assert!(!c.changed(600, 1, -60, &two));
        // Another one is another one, and one next door is not his.
        assert!(c.changed(800, 2, -60, &one));
        assert!(!c.changed(900, 3, -80, &one));
        // The buds' own message is not the case's.
        assert!(!c.changed(1_000, 1, -40, &[7, 0x19, 1, 0x27, 0x20]));
    }
}
