//! The "proximity pairing" message that AirPods broadcast over Bluetooth LE.
//!
//! Layout of the manufacturer data after the company id (0x004C):
//!
//! | Byte | Meaning |
//! |---|---|
//! | 0 | Message type, 0x07 |
//! | 1 | Length of the rest, 0x19. The same type with length 0x11 is another, encrypted message |
//! | 2 | 0x01 = paired pair, 0x00 = pairing mode (different layout, ignored) |
//! | 3-4 | Model, little-endian. Equals the USB product id (0x2027 = AirPods Pro 3) |
//! | 5 | Status bits, see [`status`] |
//! | 6 | Pod batteries, one nibble each, 0-10, 15 = unknown |
//! | 7 | High nibble: charging bits. Low nibble: case battery |
//! | 8 | Bits 0-2: lid counter. Bit 3: lid closed |
//! | 9 | Colour |
//! | 10 | What the pair is doing: 0 not connected, 4 idle, 5 music, 6 call... |
//! | 11-26 | Encrypted block |
//!
//! Headphones in one piece use the same bytes for one battery, and other bits for being worn: see
//! [`crate::models`].
//!
//! Sources for the facts: public write-ups and the open-source projects listed in
//! `NOTICE.md` at the top of the repository. The code is our own.

use crate::models::{self, Form, Wear};
use serde::Serialize;

pub const APPLE_COMPANY_ID: u16 = 0x004C;
pub const PROXIMITY_PAIRING: u8 = 0x07;
const LEN: u8 = 0x19;

mod status {
    pub const IN_EAR_A: u8 = 1 << 1;
    pub const BOTH_IN_CASE: u8 = 1 << 2;
    pub const IN_EAR_B: u8 = 1 << 3;
    pub const ONE_IN_CASE: u8 = 1 << 4;
    pub const LEFT_IS_PRIMARY: u8 = 1 << 5;
    pub const THIS_POD_IN_CASE: u8 = 1 << 6;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Lid {
    Open,
    Closed,
    /// No pod is in the case, so nothing reports the lid.
    NotInCase,
    /// The broadcast came from a pod outside the case: its lid bit is stale.
    #[default]
    Unknown,
}

/// What the pair says it is doing. Anything but `Disconnected` means some device has it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Link {
    Disconnected,
    Idle,
    Music,
    Call,
    Ringing,
    HangingUp,
    #[default]
    Unknown,
}

impl Link {
    fn from_raw(raw: u8) -> Self {
        match raw {
            0x00 => Link::Disconnected,
            0x04 => Link::Idle,
            0x05 => Link::Music,
            0x06 => Link::Call,
            0x07 => Link::Ringing,
            0x09 => Link::HangingUp,
            _ => Link::Unknown,
        }
    }

    pub fn held_by_a_device(self) -> bool {
        !matches!(self, Link::Disconnected | Link::Unknown)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Pod {
    /// Percent. The public message carries 10% steps; the encrypted block 1% steps.
    pub battery: Option<u8>,
    pub charging: bool,
    pub in_ear: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Case {
    pub battery: Option<u8>,
    pub charging: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Advert {
    pub model: u16,
    pub color: Option<u8>,
    pub primary: Side,
    pub left: Pod,
    pub right: Pod,
    pub case: Case,
    pub lid: Lid,
    pub lid_counter: u8,
    pub both_in_case: bool,
    pub any_in_case: bool,
    pub link: Link,
    #[serde(skip)]
    pub encrypted: Option<[u8; 16]>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reject {
    /// Apple data, but not this message.
    OtherMessage,
    TooShort,
    /// Same type, another layout: encrypted from the first byte. Reading it gives noise.
    OtherLayout,
    /// The pair is in pairing mode; the fields mean something else.
    PairingMode,
}

fn nibble_percent(n: u8) -> Option<u8> {
    match n & 0x0F {
        0x0F => None,
        n => Some(n.min(10) * 10),
    }
}

impl Advert {
    /// `data` is the manufacturer data without the company id.
    pub fn parse(data: &[u8]) -> Result<Self, Reject> {
        let body = find_message(data)?;
        if body[1] != LEN {
            return Err(Reject::OtherLayout);
        }
        if body[2] == 0x00 {
            return Err(Reject::PairingMode);
        }

        let model = u16::from_le_bytes([body[3], body[4]]);
        let st = body[5];
        let has = |bit: u8| st & bit != 0;
        let color = body.get(9).copied();
        let link = body.get(10).map_or(Link::Unknown, |&b| Link::from_raw(b));
        let encrypted = body.get(11..27).and_then(|s| s.try_into().ok());

        let kind = models::of(model);
        if kind.form != Form::Buds {
            let worn = match kind.wear {
                Wear::Five => has(status::LEFT_IS_PRIMARY),
                Wear::Each | Wear::Either => has(status::IN_EAR_A) || has(status::IN_EAR_B),
                Wear::Unknown => false,
            };
            // Both sides are the one piece, so everything else can treat it as a pair.
            let all = Pod { battery: nibble_percent(body[6]), charging: body[7] & 0x10 != 0, in_ear: worn };
            return Ok(Advert {
                model,
                color,
                primary: Side::Left,
                left: all,
                right: all,
                case: Case::default(),
                lid: Lid::NotInCase,
                lid_counter: 0,
                both_in_case: false,
                any_in_case: false,
                link,
                encrypted,
            });
        }

        let left_primary = has(status::LEFT_IS_PRIMARY);
        let this_in_case = has(status::THIS_POD_IN_CASE);
        let both_in_case = has(status::BOTH_IN_CASE);
        let any_in_case = this_in_case || both_in_case || has(status::ONE_IN_CASE);

        let (lo, hi) = (body[6] & 0x0F, body[6] >> 4);
        let (left_n, right_n) = if left_primary { (lo, hi) } else { (hi, lo) };

        let flags = body[7] >> 4;
        let (c0, c1) = (flags & 1 != 0, flags & 2 != 0);
        let (left_chg, right_chg) = if left_primary { (c0, c1) } else { (c1, c0) };

        // The in-ear bits follow the broadcasting pod, and swap once more when it is in the case.
        let swap = !left_primary ^ this_in_case;
        let (a, b) = (has(status::IN_EAR_A), has(status::IN_EAR_B));
        let (left_ear, right_ear) = if kind.wear == Wear::Unknown {
            (false, false)
        } else if swap {
            (b, a)
        } else {
            (a, b)
        };

        let lid = if !any_in_case {
            Lid::NotInCase
        } else if !(this_in_case || both_in_case) {
            Lid::Unknown
        } else if body[8] & 0x08 != 0 {
            Lid::Closed
        } else {
            Lid::Open
        };

        Ok(Advert {
            model,
            color,
            primary: if left_primary { Side::Left } else { Side::Right },
            left: Pod { battery: nibble_percent(left_n), charging: left_chg, in_ear: left_ear },
            right: Pod { battery: nibble_percent(right_n), charging: right_chg, in_ear: right_ear },
            case: Case { battery: nibble_percent(body[7]), charging: flags & 4 != 0 },
            lid,
            lid_counter: body[8] & 0x07,
            both_in_case,
            any_in_case,
            link,
            encrypted,
        })
    }

    /// Replaces the 10% steps with the exact values from a decrypted block.
    pub fn refine(&mut self, clear: &[u8; 16]) {
        let read = |raw: u8| {
            let pct = raw & 0x7F;
            (pct <= 100).then_some((pct, raw & 0x80 != 0))
        };
        let one_piece = models::of(self.model).form != Form::Buds;
        let (l, r) = match self.primary {
            _ if one_piece => (1, 1),
            Side::Left => (1, 2),
            Side::Right => (2, 1),
        };
        // A wrong key gives noise. Accept the block only when it agrees with the public part.
        let agrees = |exact: Option<(u8, bool)>, coarse: Option<u8>| match (exact, coarse) {
            (Some((e, _)), Some(c)) => e.abs_diff(c) <= 10,
            (None, None) => true,
            (Some(_), None) | (None, Some(_)) => false,
        };
        let (le, re) = (read(clear[l]), read(clear[r]));
        if !agrees(le, self.left.battery) || !agrees(re, self.right.battery) {
            return;
        }
        if let Some((p, c)) = le {
            self.left.battery = Some(p);
            self.left.charging = c;
        }
        if let Some((p, c)) = re {
            self.right.battery = Some(p);
            self.right.charging = c;
        }
        if let Some((p, c)) = read(clear[3])
            && self.case.battery.is_some_and(|b| b.abs_diff(p) <= 10)
        {
            self.case.battery = Some(p);
            self.case.charging = c;
        }
    }
}

/// Apple packs several messages one after another, each with a type and a length.
fn find_message(mut data: &[u8]) -> Result<&[u8], Reject> {
    while data.len() >= 2 {
        let len = 2 + data[1] as usize;
        if data[0] == PROXIMITY_PAIRING {
            return data.get(..len).ok_or(Reject::TooShort);
        }
        data = data.get(len..).unwrap_or(&[]);
    }
    Err(Reject::OtherMessage)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::Frame;

    #[test]
    fn reads_every_public_field() {
        let a = Advert::parse(&Frame::in_case(80, 90, 60).bytes()).unwrap();
        assert_eq!((a.left.battery, a.right.battery, a.case.battery), (Some(80), Some(90), Some(60)));
        assert!(a.left.charging && a.right.charging && a.both_in_case);
        assert_eq!((a.lid, a.model), (Lid::Open, 0x2027));
    }

    /// Every field must come out the same whichever pod is broadcasting, and wherever it is.
    #[test]
    fn sides_survive_the_primary_swap() {
        for primary_left in [true, false] {
            for (l_ear, r_ear) in [(true, false), (false, true), (true, true), (false, false)] {
                let mut f = Frame::worn(30, 70, l_ear, r_ear);
                f.left_primary = primary_left;
                let a = Advert::parse(&f.bytes()).unwrap();
                assert_eq!((a.left.battery, a.right.battery), (Some(30), Some(70)));
                assert_eq!((a.left.in_ear, a.right.in_ear), (l_ear, r_ear), "primary_left={primary_left}");
            }
        }
    }

    #[test]
    fn lid_is_unknown_from_a_pod_outside_the_case() {
        let mut f = Frame::worn(50, 50, true, false);
        f.one_in_case = true;
        assert_eq!(Advert::parse(&f.bytes()).unwrap().lid, Lid::Unknown);
    }

    #[test]
    fn unknown_batteries_are_none() {
        let mut f = Frame::in_case(10, 10, 10);
        (f.left, f.right, f.case) = (None, None, None);
        let a = Advert::parse(&f.bytes()).unwrap();
        assert_eq!((a.left.battery, a.right.battery, a.case.battery), (None, None, None));
    }

    #[test]
    fn finds_the_message_behind_another_one() {
        let mut data = vec![0x10, 0x02, 0xAA, 0xBB];
        data.extend(Frame::in_case(100, 100, 100).bytes());
        assert!(Advert::parse(&data).is_ok());
    }

    /// From the laptop's log: the owner's own devices send this next to the readable message.
    #[test]
    fn ignores_the_encrypted_layout() {
        let mut data = vec![0x07, 0x11, 0x06, 0xC9, 0x3E, 0x9C, 0x47, 0x26, 0x5E, 0x88, 0xB4];
        data.resize(19, 0x5A);
        assert_eq!(Advert::parse(&data).unwrap_err(), Reject::OtherLayout);
    }

    #[test]
    fn never_panics_on_garbage() {
        let good = Frame::in_case(80, 90, 60).bytes();
        for n in 0..good.len() {
            let _ = Advert::parse(&good[..n]);
        }
        let mut x: u32 = 0x1234_5678;
        for _ in 0..50_000 {
            let bytes: Vec<u8> = (0..(x % 40))
                .map(|_| {
                    x ^= x << 13;
                    x ^= x >> 17;
                    x ^= x << 5;
                    x as u8
                })
                .collect();
            let _ = Advert::parse(&bytes);
            x = x.wrapping_add(0x9E37_79B9) | 1;
        }
    }

    #[test]
    fn a_wrong_key_does_not_change_the_batteries() {
        let mut a = Advert::parse(&Frame::in_case(80, 90, 60).bytes()).unwrap();
        let before = a;
        a.refine(&[0x07; 16]);
        assert_eq!(a, before);
        let mut clear = [0u8; 16];
        (clear[1], clear[2], clear[3]) = (0x80 | 83, 0x80 | 94, 61);
        a.refine(&clear);
        assert_eq!((a.left.battery, a.right.battery, a.case.battery), (Some(83), Some(94), Some(61)));
    }
}
