//! The line between the app and the machine. `real` is Windows; `demo` is an imaginary pair,
//! so the whole app can run and be tested on any computer.

use crate::host::Msg;
use bud_core::Millis;
use bud_core::engine::Audio;
use serde::Serialize;
use std::path::Path;
use std::sync::mpsc::Sender;

pub mod demo;
#[cfg(windows)]
mod door;
#[cfg(any(windows, test))]
mod drivers;
#[cfg(windows)]
pub mod real;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Bluetooth {
    On,
    Off,
    Missing,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub model: Option<u16>,
    pub audio: Audio,
}

/// Slow requests. They run elsewhere; results arrive as messages, when the machine changes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Do {
    Connect(String),
    /// Pause, let the sound go, cut the link.
    HandBack(String),
    /// The same without the pause.
    PassOn(String),
    DropLink(String),
    /// Bring the link up without the sound.
    Warm(String),
    /// Take calls from Bluetooth devices, or take none.
    Door { open: bool },
    /// Bluetooth off until the door is opened again.
    RadioOff,
    Pause,
    /// The buds are gone: pause what they were playing.
    PauseLost,
    Resume,
}

/// Lives on the host thread, where it was made.
pub trait System {
    fn bluetooth(&mut self) -> Bluetooth;
    /// Every paired set of AirPods.
    fn devices(&mut self) -> Result<Vec<Device>, String>;
    /// Quick check of one device. `None`: ask for the whole list again.
    fn audio(&mut self, id: &str) -> Option<Audio>;
    /// Reports the Bluetooth link to this device from now on, as messages.
    fn follow(&mut self, id: &str);
    /// Look at that link often from now on, or no longer: Windows' own messages about it can stay away.
    fn watch_link(&mut self, on: bool);
    /// Windows plays sound somewhere else from now on.
    fn output_changed(&mut self);
    /// Report what the sound of this PC is used for, now and at every change, until told to stop.
    fn watch_usage(&mut self, on: bool);
    /// Report when a phone next to this PC is in use, about once a second, until told to stop.
    fn watch_phone(&mut self, on: bool);
    /// Starts listening for broadcasts, or starts again. Its end is reported with this number.
    /// Returns how, for the log.
    fn listen(&mut self, number: u32) -> Result<String, String>;
    fn stop_listening(&mut self);
    /// Hear more of the pair, which costs power: only while a pause may depend on it.
    fn listen_closely(&mut self, on: bool);
    fn start(&mut self, what: Do);
    /// The PC falls asleep as soon as the app is done with what it was asked for.
    fn before_sleep(&mut self) {}
    /// The PC shuts down as soon as this is answered: when a hand back under way is done.
    fn when_let_go(&mut self, done: Sender<()>) {
        let _ = done.send(());
    }
    /// It has a lid, or a battery to run on. Otherwise it is a desktop.
    fn is_laptop(&mut self) -> bool {
        true
    }
    /// For so long nobody has touched the mouse or the keyboard, in ms. Only asked when it matters.
    fn hands_rest_for(&mut self) -> Option<Millis> {
        None
    }
    fn starts_with_windows(&mut self) -> bool;
    fn set_start_with_windows(&mut self, on: bool) -> Result<(), String>;
    fn taskbar_is_light(&mut self) -> bool;
    fn do_not_interrupt(&mut self) -> bool;
    fn open_bluetooth_settings(&mut self);
}

/// The app ends, also in the middle of a hand back: this PC must not stay deaf to other devices.
pub fn leave(dir: &Path) {
    #[cfg(windows)]
    let _ = door::open_if_left_shut(dir);
    let _ = dir;
}

/// `dir`: where the app may leave a note for its next start.
pub fn create(demo: bool, dir: &Path, to: Sender<Msg>) -> Box<dyn System> {
    #[cfg(windows)]
    if !demo {
        return Box::new(real::Windows::new(dir, to));
    }
    let _ = (demo, dir);
    Box::new(demo::Demo::new(to))
}
