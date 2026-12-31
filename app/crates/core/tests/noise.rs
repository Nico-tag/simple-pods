//! Anyone nearby can send any broadcast. Whatever comes, the app must not fall over, and must not
//! take the noise for the owner's pair doing things.

use bud_core::advert::Advert;
use bud_core::engine::{Audio, Command, Engine, Input, Prefs};
use bud_core::identity::Key;
use bud_core::tracker::Rules;
use bud_core::turns::{Says, Usage};

struct Dice(u64);

impl Dice {
    fn roll(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % n
    }
}

#[test]
fn any_bytes_can_be_read() {
    let mut d = Dice(0x1234_5678_9abc_def1);
    for n in 0..400_000 {
        let len = d.roll(40) as usize;
        let mut data: Vec<u8> = (0..len).map(|_| d.roll(256) as u8).collect();
        // Half of them begin like the real thing, also when they are cut off after that.
        if n % 2 == 0 {
            for (i, b) in [7, 25, 1].into_iter().enumerate().take(len) {
                data[i] = b;
            }
        }
        let _ = Advert::parse(&data);
    }
}

/// Everything at once and in any order, also with times that stand still or jump. The app must
/// stay awake only as long as something is due.
#[test]
fn any_order_of_events() {
    for seed in 1..=600_u64 {
        let mut d = Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let prefs = Prefs { take_turns: d.roll(2) == 0, take_from_music: d.roll(2) == 0, popup: d.roll(4) > 0, ..Prefs::default() };
        let key = (d.roll(3) == 0).then_some(Key::from_text("00112233445566778899aabbccddeeff")).flatten();
        let mut e = Engine::new(prefs, Rules { encryption_key: key, ..Rules::default() });
        let mut now = 1;
        for _ in 0..1_500 {
            now += [0, 0, 1, 40, 300, 2_000, 30_000][d.roll(7) as usize];
            let input = match d.roll(16) {
                0..=6 => {
                    let mut data = vec![7, 25, 1, 0x27, 0x20];
                    data.extend((0..22).map(|_| d.roll(256) as u8));
                    data[10] = [0, 4, 5, 6, 7, 9, 13][d.roll(7) as usize];
                    let Ok(advert) = Advert::parse(&data) else { continue };
                    Input::Frame { address: d.roll(3), rssi: -(d.roll(128) as i16), advert }
                }
                7 => Input::Audio([Audio::NotPaired, Audio::Disconnected, Audio::Connected][d.roll(3) as usize]),
                8 => Input::User([Command::Connect, Command::Disconnect, Command::DismissPopup][d.roll(3) as usize]),
                9 | 10 => Input::Link(d.roll(2) == 0),
                11 => Input::Playing(d.roll(2) == 0),
                12 => Input::Usage((d.roll(4) > 0).then(|| Usage { sound: d.roll(2) == 0, microphone: d.roll(2) == 0, call: d.roll(2) == 0, voice: d.roll(3) == 0, listens: d.roll(3) == 0 })),
                13 => Input::Iphone([Says::Quiet, Says::Plays, Says::Calls][d.roll(3) as usize]),
                14 => Input::Repairing,
                _ => [Input::Listening, Input::PhoneInUse { plays: true }, Input::PhoneInUse { plays: false }, Input::RadioReset, Input::RadioOn][d.roll(5) as usize],
            };
            e.handle(now, input);
            let mut rounds = 0;
            while let Some(t) = e.wake_at().filter(|t| *t <= now) {
                e.handle(now, Input::Tick);
                rounds += 1;
                assert!(rounds < 50, "seed {seed}: always due at {t}, now {now}, {:?}", e.snapshot());
            }
        }
    }
}
