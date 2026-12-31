//! What is known about each model: what it is called, how it is built, and what it says about
//! being worn. Everything that differs between models is in this table.
//!
//! Only one of them was tried with a real pair and this app. The rest is taken from other
//! projects; `MODELS.md` at the top of the repository says which number and which bit comes from where.

use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Form {
    /// Two earbuds and a case.
    Buds,
    /// In one piece, with one battery and no case that says anything.
    Headphones,
    /// The same, as two earbuds on a cable or a band.
    Neckband,
}

/// Which of the app's own 3D pictures stands for a pair of earbuds and its case.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Shape {
    /// A silicone tip, a short stem, a wide case.
    Pro,
    /// No tip, a short stem.
    Short,
    /// No tip, a long stem, a case that stands upright.
    Tall,
    /// No stem.
    Round,
}

/// Where the broadcast says that they are worn. Bit numbers of the status byte.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wear {
    /// Bits 1 and 3, one for each bud.
    Each,
    /// Bit 1 or 3: one piece, and either will do.
    Either,
    /// Bit 5, which on earbuds says which one is speaking.
    Five,
    /// They do not notice, or no source says how they tell. The app then does without.
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Model {
    /// In the broadcast, and the product number in Windows.
    pub id: u16,
    pub name: &'static str,
    pub form: Form,
    pub wear: Wear,
    /// With a real pair and this app.
    pub tested: bool,
}

const fn m(id: u16, name: &'static str, form: Form, wear: Wear) -> Model {
    Model { id, name, form, wear, tested: false }
}

use Form::*;
use Wear::*;

pub const ALL: &[Model] = &[
    Model { tested: true, ..m(0x2027, "AirPods Pro 3", Buds, Each) },
    m(0x2002, "AirPods", Buds, Each),
    m(0x200F, "AirPods 2", Buds, Each),
    m(0x2013, "AirPods 3", Buds, Each),
    m(0x2019, "AirPods 4", Buds, Each),
    m(0x201B, "AirPods 4 (ANC)", Buds, Each),
    m(0x2030, "AirPods 5", Buds, Each),
    m(0x2036, "AirPods 5", Buds, Each),
    m(0x200E, "AirPods Pro", Buds, Each),
    m(0x2014, "AirPods Pro 2", Buds, Each),
    m(0x2024, "AirPods Pro 2 (USB-C)", Buds, Each),
    m(0x200A, "AirPods Max", Headphones, Five),
    m(0x201F, "AirPods Max (USB-C)", Headphones, Five),
    m(0x202D, "AirPods Max 2", Headphones, Either),
    m(0x200B, "Powerbeats Pro", Buds, Each),
    m(0x201D, "Powerbeats Pro 2", Buds, Each),
    m(0x2012, "Beats Fit Pro", Buds, Each),
    m(0x2011, "Beats Studio Buds", Buds, Unknown),
    m(0x2016, "Beats Studio Buds +", Buds, Unknown),
    m(0x2026, "Beats Solo Buds", Buds, Unknown),
    m(0x2006, "Beats Solo3", Headphones, Unknown),
    m(0x200C, "Beats Solo Pro", Headphones, Unknown),
    m(0x2025, "Beats Solo 4", Headphones, Unknown),
    m(0x2009, "Beats Studio3", Headphones, Unknown),
    m(0x2017, "Beats Studio Pro", Headphones, Unknown),
    m(0x2038, "Beats 360", Headphones, Unknown),
    m(0x2005, "BeatsX", Neckband, Unknown),
    m(0x2010, "Beats Flex", Neckband, Unknown),
    m(0x2003, "Powerbeats3", Neckband, Unknown),
    m(0x200D, "Powerbeats", Neckband, Unknown),
];

pub fn find(id: u16) -> Option<&'static Model> {
    ALL.iter().find(|m| m.id == id)
}

/// The model with this number. One that is newer than this list is most likely a pair of earbuds.
pub fn of(id: u16) -> Model {
    find(id).copied().unwrap_or(m(id, "", Buds, Each))
}

/// What the windows need to know to show a model.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Kind {
    pub form: Form,
    /// Of earbuds. Nothing shows it for the others.
    pub shape: Shape,
    /// It says whether it is worn.
    pub wear: bool,
    pub tested: bool,
    /// Called AirPods, and not Beats.
    pub airpods: bool,
}

impl From<Model> for Kind {
    fn from(m: Model) -> Self {
        let shape = match m.id {
            0x2002 | 0x200F => Shape::Tall,
            0x2013 | 0x2019 | 0x201B | 0x2030 | 0x2036 => Shape::Short,
            // What is not in the table is an AirPods of tomorrow.
            _ if m.name.is_empty() || m.name.starts_with("AirPods") => Shape::Pro,
            _ => Shape::Round,
        };
        Kind { form: m.form, shape, wear: m.wear != Unknown, tested: m.tested, airpods: m.name.is_empty() || m.name.starts_with("AirPods") }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::advert::{Advert, Lid};
    use crate::sim::Frame;

    #[test]
    fn every_number_is_there_once_and_one_model_is_tested() {
        for (i, a) in ALL.iter().enumerate() {
            assert!((0x2002..=0x20FF).contains(&a.id));
            assert!(ALL[i + 1..].iter().all(|b| b.id != a.id), "{:04x} twice", a.id);
        }
        assert_eq!(ALL.iter().filter(|m| m.tested).map(|m| m.id).collect::<Vec<_>>(), [0x2027]);
    }

    #[test]
    fn every_pair_of_earbuds_gets_a_picture_of_its_kind() {
        let of = |shape| ALL.iter().filter(|m| m.form == Buds && Kind::from(**m).shape == shape).map(|m| m.name).collect::<Vec<_>>();
        assert_eq!(of(Shape::Pro), ["AirPods Pro 3", "AirPods Pro", "AirPods Pro 2", "AirPods Pro 2 (USB-C)"]);
        assert_eq!(of(Shape::Short), ["AirPods 3", "AirPods 4", "AirPods 4 (ANC)", "AirPods 5", "AirPods 5"]);
        assert_eq!(of(Shape::Tall), ["AirPods", "AirPods 2"]);
        let round = of(Shape::Round);
        assert!(round.len() == 6 && round.iter().all(|n| n.contains("eats")), "{round:?}");
        assert_eq!(Kind::from(super::of(0x20FE)).shape, Shape::Pro);
    }

    /// The bytes as capod and OpenPods read them: one battery in the low half of byte 6, charging
    /// in bit 4 of byte 7. The other halves are filled with something that must not show.
    #[test]
    fn one_piece_has_one_battery_and_no_case() {
        for m in ALL.iter().filter(|m| m.form != Buds) {
            let [lo, hi] = m.id.to_le_bytes();
            let mut bytes = vec![7, 25, 1, lo, hi, 0b0101_0100, 0x37, 0x14, 0x0B, 9, 4];
            bytes.resize(27, 0);
            let a = Advert::parse(&bytes).unwrap();
            assert_eq!((a.left.battery, a.right.battery, a.case.battery), (Some(70), Some(70), None), "{}", m.name);
            assert!(a.left.charging && a.right.charging && !a.case.charging);
            assert_eq!((a.lid, a.any_in_case, a.both_in_case), (Lid::NotInCase, false, false));
            assert!(!a.left.in_ear && !a.right.in_ear, "{} is not worn", m.name);
        }
    }

    #[test]
    fn worn_is_read_where_each_model_says_it() {
        let worn = |id: u16, status: u8| {
            let [lo, hi] = id.to_le_bytes();
            let mut bytes = vec![7, 25, 1, lo, hi, status, 0x77, 0x0F, 0, 9, 4];
            bytes.resize(27, 0);
            let a = Advert::parse(&bytes).unwrap();
            (a.left.in_ear, a.right.in_ear)
        };
        assert_eq!(worn(0x200A, 1 << 5), (true, true));
        assert_eq!(worn(0x200A, 1 << 1 | 1 << 3), (false, false));
        assert_eq!(worn(0x202D, 1 << 5 | 1 << 1), (true, true));
        // On the Max 2, bit 5 is always set.
        assert_eq!(worn(0x202D, 1 << 5), (false, false));
        assert_eq!(worn(0x2012, 1 << 5 | 1 << 1), (true, false));
        // Studio Buds do not notice. Whatever stands there means something else.
        assert_eq!(worn(0x2011, 0b0010_1010), (false, false));
        assert_eq!(worn(0x2006, 0b0010_1010), (false, false));
    }

    #[test]
    fn the_simulated_headset_speaks_the_same_language() {
        for m in ALL {
            let f = Frame { model: m.id, ..Frame::worn(80, 80, true, true) };
            let a = Advert::parse(&f.bytes()).unwrap();
            let seen = m.wear != Unknown;
            assert_eq!((a.left.in_ear, a.right.in_ear, a.left.battery), (seen, seen, Some(80)), "{}", m.name);
            let a = Advert::parse(&Frame { model: m.id, ..Frame::worn(80, 80, false, false) }.bytes()).unwrap();
            assert!(!a.left.in_ear && !a.right.in_ear, "{}", m.name);
        }
    }
}
