//! Builds broadcasts byte by byte, for tests and the demo mode.

use crate::models::{self, Form, Wear};

#[derive(Clone, Debug)]
pub struct Frame {
    pub model: u16,
    pub color: u8,
    pub left_primary: bool,
    pub this_in_case: bool,
    pub both_in_case: bool,
    pub one_in_case: bool,
    pub left: Option<u8>,
    pub right: Option<u8>,
    pub case: Option<u8>,
    pub left_charging: bool,
    pub right_charging: bool,
    pub case_charging: bool,
    pub left_ear: bool,
    pub right_ear: bool,
    pub lid_closed: bool,
    pub lid_counter: u8,
    pub link: u8,
}

impl Frame {
    /// Both pods in the case, lid open.
    pub fn in_case(left: u8, right: u8, case: u8) -> Self {
        Frame {
            model: 0x2027,
            color: 0,
            left_primary: true,
            this_in_case: true,
            both_in_case: true,
            one_in_case: false,
            left: Some(left),
            right: Some(right),
            case: Some(case),
            left_charging: true,
            right_charging: true,
            case_charging: false,
            left_ear: false,
            right_ear: false,
            lid_closed: false,
            lid_counter: 1,
            link: 0,
        }
    }

    /// Both pods out of the case.
    pub fn worn(left: u8, right: u8, left_ear: bool, right_ear: bool) -> Self {
        Frame {
            this_in_case: false,
            both_in_case: false,
            case: None,
            left_charging: false,
            right_charging: false,
            left_ear,
            right_ear,
            link: 4,
            ..Frame::in_case(left, right, 0)
        }
    }

    pub fn bytes(&self) -> Vec<u8> {
        let nib = |v: Option<u8>| v.map_or(0x0F, |p| p / 10);
        let bit = |on: bool, n: u8| (on as u8) << n;
        let kind = models::of(self.model);
        if kind.form != Form::Buds {
            let worn = self.left_ear || self.right_ear;
            let status = match kind.wear {
                Wear::Five => bit(worn, 5),
                // Bit 5 is always set there.
                Wear::Either => bit(true, 5) | bit(worn, 1),
                Wear::Each | Wear::Unknown => 0,
            };
            let [m0, m1] = self.model.to_le_bytes();
            let mut v = vec![0x07, 0x19, 0x01, m0, m1, status, 0xF0 | nib(self.left), bit(self.left_charging, 4) | 0x0F, 0, self.color, self.link];
            v.extend([0u8; 16]);
            return v;
        }
        let (lo, hi) = if self.left_primary { (self.left, self.right) } else { (self.right, self.left) };
        let (c0, c1) = if self.left_primary {
            (self.left_charging, self.right_charging)
        } else {
            (self.right_charging, self.left_charging)
        };
        let swap = !self.left_primary ^ self.this_in_case;
        let (a, b) = if swap { (self.right_ear, self.left_ear) } else { (self.left_ear, self.right_ear) };
        let status = bit(a, 1)
            | bit(self.both_in_case, 2)
            | bit(b, 3)
            | bit(self.one_in_case, 4)
            | bit(self.left_primary, 5)
            | bit(self.this_in_case, 6);
        let flags = bit(c0, 0) | bit(c1, 1) | bit(self.case_charging, 2);
        let [m0, m1] = self.model.to_le_bytes();
        let mut v = vec![
            0x07,
            0x19,
            0x01,
            m0,
            m1,
            status,
            nib(hi) << 4 | nib(lo),
            flags << 4 | nib(self.case),
            (self.lid_counter & 7) | bit(self.lid_closed, 3),
            self.color,
            self.link,
        ];
        v.extend([0u8; 16]);
        v
    }
}
