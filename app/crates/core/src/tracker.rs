//! Which broadcasts are the owner's pair?
//!
//! The broadcast carries no fixed id, so without keys this is a judgement, in this order:
//! 1. The model must be the one paired with this PC.
//! 2. An address already accepted stays accepted while it is fresh.
//! 3. A new address during a live track must fit it: same colour, batteries within one step,
//!    similar signal. (Two addresses at once are normal: each pod can broadcast.)
//! 4. With no live track, it must be close by, and match the learned colour.
//!
//! What this cannot do: tell apart two pairs of the same model and colour, both close by, when
//! neither has been seen before. The keys in [`crate::identity`] can.

use crate::advert::{Advert, Case, Lid, Link, Pod, Side};
use crate::ears::{Ears, Reading};
use crate::lid::{self, Change};
use crate::identity::{self, Key};
use crate::Millis;
use crate::models::{self, Form};
use crate::stowed::Stowed;
use serde::Serialize;

#[derive(Clone, Debug)]
pub struct Rules {
    /// Model of the pair that is paired with this PC. `None` accepts any known model.
    pub model: Option<u16>,
    /// Learned from a confirmed connection.
    pub color: Option<u8>,
    /// Signal a new pair needs, in dBm. The owner's, half a metre away, was heard at -39 to -69;
    /// strangers' in the same room at -97 and below.
    pub near_rssi: i16,
    pub identity_key: Option<Key>,
    pub encryption_key: Option<Key>,
    /// Silence after which the pair counts as gone.
    pub lost_after: Millis,
}

impl Default for Rules {
    fn default() -> Self {
        Rules {
            model: None,
            color: None,
            near_rssi: -72,
            identity_key: None,
            encryption_key: None,
            lost_after: 15_000,
        }
    }
}

const ADDRESS_FRESH: Millis = 60_000;
/// A frame that fits in every other way may be this much weaker than the pair's others. It may be
/// stronger by any amount: a bud taken out of the ear is suddenly in the hand, next to the PC.
const MAX_RSSI_DROP: f32 = 25.0;
const TAKEOVER_MARGIN: f32 = 12.0;
const TAKEOVER_FRAMES: u8 = 4;
const NO_RSSI: i16 = -127;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Refusal {
    OtherModel,
    KeyMismatch,
    OtherColor,
    TooFar,
    /// It does not fit the pair being followed.
    AnotherPair,
}

#[derive(Clone, Copy, Debug)]
struct Sender {
    address: u64,
    last: Millis,
    rssi: f32,
}

/// The owner's pair, merged from all its broadcasts.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Pair {
    pub model: u16,
    pub color: Option<u8>,
    pub left: Pod,
    pub right: Pod,
    pub case: Case,
    pub lid: Lid,
    pub any_in_case: bool,
    pub both_in_case: bool,
    pub link: Link,
    #[serde(skip)]
    pub last_seen: Millis,
}

impl Pair {
    /// How many buds are in the case, as far as the pair says.
    pub fn cased(&self) -> u8 {
        if self.both_in_case { 2 } else { self.any_in_case as u8 }
    }

    pub fn worn(&self) -> u8 {
        self.left.in_ear as u8 + self.right.in_ear as u8
    }
}

#[derive(Debug, Default)]
pub struct Tracker {
    pub rules: Rules,
    senders: Vec<Sender>,
    pair: Option<Pair>,
    lid: lid::Lid,
    ears: Ears,
    stowed: Stowed,
    /// A closer pair that does not fit the current track, and how many frames it has sent.
    rival: Option<(u64, u8)>,
}

/// What one broadcast of the pair says.
#[derive(Clone, Copy, Debug)]
pub struct News {
    pub pair: Pair,
    /// The lid just moved.
    pub lid: Option<Change>,
    /// Who is worn, and how certain that is.
    pub ears: Reading,
    /// Both lie in the case, and that is certain.
    pub stowed: bool,
}

impl Tracker {
    pub fn new(rules: Rules) -> Self {
        Tracker { rules, ..Default::default() }
    }

    pub fn pair(&self) -> Option<&Pair> {
        self.pair.as_ref()
    }

    pub fn forget(&mut self) {
        self.senders.clear();
        self.pair = None;
        self.lid = lid::Lid::default();
        self.ears = Ears::default();
        self.stowed = Stowed::default();
        self.rival = None;
    }

    /// Drops the pair after a long silence. Returns true when that happened.
    pub fn expire(&mut self, now: Millis) -> bool {
        self.senders.retain(|s| now.saturating_sub(s.last) < ADDRESS_FRESH);
        match self.pair {
            Some(p) if now.saturating_sub(p.last_seen) >= self.rules.lost_after => {
                self.pair = None;
                self.ears = Ears::default();
                self.stowed = Stowed::default();
                true
            }
            _ => false,
        }
    }

    pub fn observe(&mut self, now: Millis, address: u64, rssi: i16, mut ad: Advert) -> Result<News, Refusal> {
        self.expire(now);
        self.admit(now, address, rssi, &ad)?;

        if let (Some(key), Some(block)) = (self.rules.encryption_key, ad.encrypted) {
            ad.refine(&identity::decrypt(key, block));
        }

        let level = rssi as f32;
        match self.senders.iter_mut().find(|s| s.address == address) {
            Some(s) => {
                s.last = now;
                if rssi != NO_RSSI {
                    s.rssi += (level - s.rssi) * 0.3;
                }
            }
            None => self.senders.push(Sender { address, last: now, rssi: level }),
        }
        let moved = match ad.lid {
            Lid::Open => self.lid.observe(now, address, true, ad.lid_counter),
            Lid::Closed => self.lid.observe(now, address, false, ad.lid_counter),
            Lid::NotInCase | Lid::Unknown => None,
        };
        let lid = match (ad.any_in_case, self.lid.is_open()) {
            (false, _) => Lid::NotInCase,
            (true, None) => Lid::Unknown,
            (true, Some(true)) => Lid::Open,
            (true, Some(false)) => Lid::Closed,
        };
        let stowed = self.stowed.observe(now, &ad);
        let ears = if models::of(ad.model).form == Form::Buds {
            let other = if ad.primary == Side::Left { ad.right } else { ad.left };
            self.ears.observe(now, ad.primary, ad.left.in_ear, ad.right.in_ear, other.battery.is_some() || ad.any_in_case)
        } else {
            // In one piece, there is no other bud that could be behind the times.
            Reading { left: ad.left.in_ear, right: ad.right.in_ear, sure: true, hearsay: false, back: false }
        };
        (ad.left.in_ear, ad.right.in_ear) = (ears.left, ears.right);
        let pair = merge(self.pair, now, &ad, lid);
        self.pair = Some(pair);
        Ok(News { pair, lid: moved, ears, stowed })
    }

    fn admit(&mut self, now: Millis, address: u64, rssi: i16, ad: &Advert) -> Result<(), Refusal> {
        if self.rules.model.is_some_and(|m| m != ad.model) {
            return Err(Refusal::OtherModel);
        }
        if let Some(key) = self.rules.identity_key {
            return identity::owns_address(key, address).then_some(()).ok_or(Refusal::KeyMismatch);
        }
        if self.senders.iter().any(|s| s.address == address) {
            return Ok(());
        }
        if let (Some(mine), Some(theirs)) = (self.rules.color, ad.color)
            && mine != theirs
        {
            return Err(Refusal::OtherColor);
        }
        let Some(pair) = self.pair else {
            return if rssi >= self.rules.near_rssi { Ok(()) } else { Err(Refusal::TooFar) };
        };

        let followed = self
            .senders
            .iter()
            .filter(|s| now.saturating_sub(s.last) < self.rules.lost_after)
            .map(|s| s.rssi)
            .fold(f32::MIN, f32::max);
        let level = rssi as f32;
        if fits(&pair, ad) && (rssi == NO_RSSI || level >= followed - MAX_RSSI_DROP) {
            return Ok(());
        }

        // The first pair heard may have been a stranger's. A pair that is clearly closer, and
        // keeps being so, replaces it.
        if rssi >= self.rules.near_rssi && level >= followed + TAKEOVER_MARGIN {
            let count = match self.rival {
                Some((a, n)) if a == address => n + 1,
                _ => 1,
            };
            self.rival = Some((address, count));
            if count >= TAKEOVER_FRAMES {
                self.forget();
                return Ok(());
            }
        }
        Err(Refusal::AnotherPair)
    }
}

fn fits(pair: &Pair, ad: &Advert) -> bool {
    let close = |a: Option<u8>, b: Option<u8>| match (a, b) {
        (Some(a), Some(b)) => a.abs_diff(b) <= 10,
        _ => true,
    };
    pair.color == ad.color
        && close(pair.left.battery, ad.left.battery)
        && close(pair.right.battery, ad.right.battery)
        && close(pair.case.battery, ad.case.battery)
}

/// Newest frame wins, except where it does not know: a pod outside the case cannot report the
/// case, and a pod inside it may not know the other one.
fn merge(old: Option<Pair>, now: Millis, ad: &Advert, lid: Lid) -> Pair {
    let keep_pod = |new: Pod, old: Option<Pod>| match (new.battery, old) {
        (None, Some(o)) => Pod { battery: o.battery, charging: o.charging, in_ear: new.in_ear },
        _ => new,
    };
    Pair {
        model: ad.model,
        color: ad.color,
        left: keep_pod(ad.left, old.map(|o| o.left)),
        right: keep_pod(ad.right, old.map(|o| o.right)),
        case: match (ad.case.battery, old) {
            (None, Some(o)) => o.case,
            _ => ad.case,
        },
        lid,
        any_in_case: ad.any_in_case,
        both_in_case: ad.both_in_case,
        link: ad.link,
        last_seen: now,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::Frame;

    fn ad(f: &Frame) -> Advert {
        Advert::parse(&f.bytes()).unwrap()
    }

    fn tracker() -> Tracker {
        Tracker::new(Rules { model: Some(0x2027), ..Default::default() })
    }

    /// 13:26:11 on the laptop, 1.7 s after a hand back: "02 fa", the left one's battery unknown and it
    /// in no ear, and 1.8 s later "0b aa" again. He wore both all the time. 15 hand backs had that.
    #[test]
    fn no_word_of_the_other_bud_is_not_out_of_the_ear() {
        let said = |st: u8, battery: u8, link: u8| Advert::parse(&[7, 0x19, 1, 0x27, 0x20, st, battery, 0x8f, 0x11, 0, link, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]).unwrap();
        let mut t = Tracker::new(Rules::default());
        let mut worn = |now: Millis, ad: Advert| {
            let n = t.observe(now, 1, -60, ad).unwrap();
            (n.pair.left.in_ear, n.pair.right.in_ear, n.ears.sure)
        };
        assert_eq!(worn(1_000, said(0x0b, 0xaa, 5)), (true, true, true));
        assert_eq!(worn(3_600, said(0x02, 0xfa, 0)), (true, true, true));
        assert_eq!(worn(4_800, said(0x02, 0xfa, 4)), (true, true, true));
        assert_eq!(worn(5_400, said(0x0b, 0xaa, 4)), (true, true, true));
        // It says so for good: then the other one is not there. Known, and no reason to pause.
        assert_eq!(worn(9_000, said(0x02, 0xfa, 4)), (true, true, true));
        assert_eq!(worn(14_100, said(0x02, 0xfa, 4)), (false, true, false));
        // With the battery known it is out, at once.
        assert_eq!(worn(20_000, said(0x0b, 0xaa, 4)), (true, true, true));
        assert_eq!(worn(20_300, said(0x03, 0xaa, 5)), (false, true, true));
    }

    #[test]
    fn ignores_other_models_and_far_pairs() {
        let mut t = tracker();
        let mut other = Frame::in_case(80, 80, 80);
        other.model = 0x2024;
        assert_eq!(t.observe(0, 1, -40, ad(&other)).unwrap_err(), Refusal::OtherModel);
        assert_eq!(t.observe(0, 1, -80, ad(&Frame::in_case(80, 80, 80))).unwrap_err(), Refusal::TooFar);
        assert!(t.pair().is_none());
    }

    #[test]
    fn follows_the_pair_when_it_moves_away() {
        let mut t = tracker();
        let f = ad(&Frame::worn(80, 80, true, true));
        t.observe(0, 1, -50, f).unwrap();
        assert!(t.observe(1000, 1, -88, f).is_ok());
    }

    #[test]
    fn a_strangers_pair_does_not_replace_a_live_one() {
        let mut t = tracker();
        t.observe(0, 1, -50, ad(&Frame::in_case(80, 80, 80))).unwrap();
        for i in 0..10 {
            let r = t.observe(i * 100, 2, -48, ad(&Frame::in_case(20, 30, 80)));
            assert_eq!(r.unwrap_err(), Refusal::AnotherPair);
        }
        assert_eq!(t.pair().unwrap().left.battery, Some(80));
    }

    #[test]
    fn recovers_when_the_first_pair_heard_was_a_strangers() {
        let mut t = tracker();
        t.observe(0, 1, -61, ad(&Frame::in_case(20, 30, 80))).unwrap();
        let mine = ad(&Frame::in_case(80, 80, 40));
        let taken = (0..6).filter(|i| t.observe(100 * i, 2, -40, mine).is_ok()).count();
        assert!(taken >= 1);
        assert_eq!(t.pair().unwrap().left.battery, Some(80));
    }

    #[test]
    fn accepts_the_new_address_after_a_rotation() {
        let mut t = tracker();
        let f = ad(&Frame::worn(80, 70, true, true));
        t.observe(0, 1, -50, f).unwrap();
        assert!(t.observe(500, 99, -58, f).is_ok());
    }

    #[test]
    fn a_bud_in_the_hand_is_suddenly_much_closer() {
        let mut t = tracker();
        t.observe(0, 1, -71, ad(&Frame::worn(80, 70, true, true))).unwrap();
        let out = Frame { left_primary: true, ..Frame::worn(80, 70, false, true) };
        let p = t.observe(500, 99, -38, ad(&out)).unwrap().pair;
        assert_eq!((p.left.in_ear, p.right.in_ear), (false, true));
        // The same content from far away is somebody else's.
        assert_eq!(t.observe(900, 98, -97, ad(&out)).unwrap_err(), Refusal::AnotherPair);
    }

    #[test]
    fn learned_colour_blocks_another_colour() {
        let mut t = tracker();
        t.rules.color = Some(0);
        let mut f = Frame::in_case(80, 80, 80);
        f.color = 9;
        assert_eq!(t.observe(0, 1, -40, ad(&f)).unwrap_err(), Refusal::OtherColor);
    }

    #[test]
    fn keeps_the_case_battery_when_a_worn_pod_reports() {
        let mut t = tracker();
        t.observe(0, 1, -50, ad(&Frame::in_case(80, 80, 60))).unwrap();
        let p = t.observe(500, 1, -50, ad(&Frame::worn(80, 80, true, true))).unwrap().pair;
        assert_eq!((p.case.battery, p.lid, p.worn()), (Some(60), Lid::NotInCase, 2));
    }

    #[test]
    fn expires_after_silence() {
        let mut t = tracker();
        t.observe(0, 1, -50, ad(&Frame::in_case(80, 80, 60))).unwrap();
        assert!(!t.expire(14_999));
        assert!(t.expire(15_000));
        assert!(t.pair().is_none());
    }

    #[test]
    fn with_a_key_only_the_key_decides() {
        let mut t = tracker();
        t.rules.identity_key = Key::from_text("ec0234a357c8ad05341010a60a397d9b");
        let f = ad(&Frame::in_case(80, 80, 60));
        assert_eq!(t.observe(0, 0x4000_0000_0001, -30, f).unwrap_err(), Refusal::KeyMismatch);
        assert!(t.observe(0, 0x7081_940d_fbaa, -90, f).is_ok());
    }
}
