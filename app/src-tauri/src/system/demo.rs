//! An imaginary pair of AirPods, driven by a short story that repeats: the case opens near the
//! PC; connect, and the buds go into the ears; disconnect, and "another device" takes them.

use super::{Bluetooth, Device, Do, System};
use crate::host::Msg;
use bud_core::engine::Audio;
use bud_core::sim::Frame;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const ID: &str = "demo";

struct World {
    connected: bool,
    /// Since the last change of `connected`.
    since: Instant,
    ever_connected: bool,
    opened: u8,
}

pub struct Demo {
    to: Sender<Msg>,
    world: Arc<Mutex<World>>,
    start_with_windows: bool,
    listening: bool,
}

impl Demo {
    pub fn new(to: Sender<Msg>) -> Self {
        let world = World { connected: false, since: Instant::now(), ever_connected: false, opened: 1 };
        Demo { to, world: Arc::new(Mutex::new(world)), start_with_windows: false, listening: false }
    }

    fn later(&self, after: u64, f: impl FnOnce(&mut World) + Send + 'static) {
        let (to, world) = (self.to.clone(), self.world.clone());
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(after));
            f(&mut world.lock().unwrap());
            let _ = to.send(Msg::SoundChanged);
        });
    }
}

/// What the pair broadcasts now, or nothing.
fn frame(w: &mut World) -> Option<Frame> {
    let t = w.since.elapsed().as_secs_f32();
    if w.connected {
        return Some(match t {
            t if t < 3.0 => Frame { link: 4, ..Frame::in_case(80, 80, 60) },
            t if t < 12.0 => Frame { link: 5, ..Frame::worn(80, 80, true, true) },
            t if t < 15.0 => Frame { link: 4, ..Frame::worn(80, 80, true, false) },
            _ => Frame { link: 5, ..Frame::worn(70, 90, true, true) },
        });
    }
    if w.ever_connected && t < 14.0 {
        return Some(Frame { link: if t < 3.0 { 0 } else { 5 }, ..Frame::worn(70, 90, true, true) });
    }
    // Open for 14 s, closed for 2, silent for 9.
    let t = t % 25.0;
    match t {
        t if t < 1.0 => None,
        t if t < 15.0 => Some(Frame { lid_counter: w.opened, ..Frame::in_case(80, 80, 60) }),
        t if t < 17.0 => Some(Frame { lid_counter: w.opened, lid_closed: true, ..Frame::in_case(80, 80, 60) }),
        _ => {
            w.opened = (w.opened + 1) & 7;
            None
        }
    }
}

impl System for Demo {
    fn bluetooth(&mut self) -> Bluetooth {
        Bluetooth::On
    }

    fn devices(&mut self) -> Result<Vec<Device>, String> {
        let audio = self.audio(ID).unwrap_or_default();
        Ok(vec![Device { id: ID.into(), name: "Demo AirPods Pro".into(), model: Some(0x2027), audio }])
    }

    fn audio(&mut self, _: &str) -> Option<Audio> {
        Some(if self.world.lock().unwrap().connected { Audio::Connected } else { Audio::Disconnected })
    }

    fn follow(&mut self, _: &str) {}

    fn output_changed(&mut self) {}

    fn watch_link(&mut self, _: bool) {}
    fn watch_usage(&mut self, _: bool) {}
    fn watch_phone(&mut self, _: bool) {}
    fn listen_closely(&mut self, _: bool) {}

    fn listen(&mut self, _: u32) -> Result<String, String> {
        let how = Ok("to an imaginary pair".into());
        if std::mem::replace(&mut self.listening, true) {
            return how;
        }
        let (to, world) = (self.to.clone(), Arc::downgrade(&self.world));
        std::thread::spawn(move || {
            while let Some(w) = world.upgrade() {
                let heard = frame(&mut w.lock().unwrap());
                if let Some(f) = heard
                    && to.send(Msg::Heard { at: Instant::now(), held: 0, address: 0x4A00_0000_0001, rssi: -45, data: f.bytes() }).is_err()
                {
                    return;
                }
                std::thread::sleep(Duration::from_millis(250));
            }
        });
        how
    }

    fn stop_listening(&mut self) {}

    fn start(&mut self, what: Do) {
        let set = |on: bool| {
            move |w: &mut World| {
                w.connected = on;
                w.ever_connected |= on;
                w.since = Instant::now();
            }
        };
        match what {
            Do::Connect(_) => self.later(1200, set(true)),
            Do::HandBack(_) | Do::PassOn(_) => self.later(700, set(false)),
            _ => {}
        }
    }

    fn starts_with_windows(&mut self) -> bool {
        self.start_with_windows
    }

    fn set_start_with_windows(&mut self, on: bool) -> Result<(), String> {
        self.start_with_windows = on;
        Ok(())
    }

    fn taskbar_is_light(&mut self) -> bool {
        false
    }

    fn do_not_interrupt(&mut self) -> bool {
        false
    }

    fn open_bluetooth_settings(&mut self) {}
}
