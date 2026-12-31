//! What the windows are told. Mirrors ui/src/state.ts.

use crate::settings::{Look, Settings};
use crate::system::{Bluetooth, Device};
use bud_core::engine::{Audio, Phase, Snapshot};
use bud_core::models::{self, Form, Kind};
use bud_core::tracker::Pair;
use serde::Serialize;

#[derive(Clone, Debug, Serialize)]
pub struct View {
    pub app: &'static str,
    pub version: &'static str,
    pub name: String,
    pub bluetooth: Bluetooth,
    pub audio: Audio,
    pub phase: Phase,
    /// Which try to connect this is, from 1; 0 when not connecting.
    pub attempt: u8,
    pub repairing: bool,
    /// Goes back when it is quiet here. No window says so while automatic switching is out.
    #[cfg(test)]
    #[serde(skip)]
    pub goes_back: bool,
    /// Letting go in some seconds: the pair has not been here for long enough.
    pub holding: bool,
    /// Let go for a while, and nobody has taken the pair yet.
    pub waits: bool,
    pub lingers: bool,
    /// Not taken twice in a row, and they were not in the closed case since.
    pub stuck: bool,
    pub slow_again: bool,
    pub pair: Option<Pair>,
    pub kind: Kind,
    /// The window was asked for with its settings.
    pub at_settings: bool,
    pub settings: Shown,
    pub devices: Vec<Listed>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Shown {
    popup: bool,
    pause_on_remove: bool,
    hand_back_on_sleep: bool,
    back_on_wake: bool,
    take_for_media: bool,
    auto_hand_back: bool,
    unused_minutes: u8,
    silent_minutes: u8,
    resume_on_return: bool,
    start_with_windows: bool,
    pub look: Look,
    device: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Listed {
    id: String,
    pub name: String,
}

pub struct Facts<'a> {
    pub snapshot: Snapshot,
    pub settings: &'a Settings,
    pub devices: &'a [Device],
    pub chosen: Option<&'a Device>,
    pub bluetooth: Bluetooth,
    pub starts_with_windows: bool,
    pub at_settings: bool,
}

impl View {
    pub fn new(f: Facts) -> Self {
        let p = &f.settings.prefs;
        let case = f.settings.case.filter(|_| f.chosen.is_some_and(|d| f.settings.case_of.as_ref() == Some(&d.id)));
        let pair = f.snapshot.pair.map(|mut p| {
            p.case.battery = p.case.battery.or(case);
            p
        });
        let model = f.chosen.and_then(|d| d.model).or(f.snapshot.pair.map(|p| p.model));
        View {
            app: crate::NAME,
            version: env!("CARGO_PKG_VERSION"),
            name: f.chosen.map(|d| d.name.clone()).unwrap_or_default(),
            bluetooth: f.bluetooth,
            audio: f.snapshot.audio,
            phase: f.snapshot.phase,
            attempt: f.snapshot.attempt,
            repairing: f.snapshot.repairing,
            #[cfg(test)]
            goes_back: f.snapshot.goes_back,
            holding: f.snapshot.holding,
            waits: f.snapshot.waits,
            lingers: f.snapshot.lingers,
            stuck: f.snapshot.stuck,
            slow_again: f.snapshot.slow_again,
            pair,
            kind: models::of(model.unwrap_or_default()).into(),
            at_settings: f.at_settings,
            settings: Shown {
                popup: p.popup,
                pause_on_remove: p.pause_on_remove,
                hand_back_on_sleep: p.hand_back_on_sleep,
                back_on_wake: p.back_on_wake,
                take_for_media: p.take_for_media,
                auto_hand_back: p.auto_hand_back,
                unused_minutes: p.unused_minutes,
                silent_minutes: p.silent_minutes,
                resume_on_return: p.resume_on_return,
                start_with_windows: f.starts_with_windows,
                look: f.settings.look,
                device: f.chosen.map(|d| d.id.clone()),
            },
            devices: f.devices.iter().map(|d| Listed { id: d.id.clone(), name: d.name.clone() }).collect(),
        }
    }

    /// The tray tooltip: Windows cuts it at 127 characters.
    pub fn tooltip(&self) -> String {
        let name: String = if self.name.is_empty() { self.app.into() } else { self.name.chars().take(60).collect() };
        let name = format!("{name}\n{}", if self.audio == Audio::Connected { "Connected" } else { "Not connected" });
        let Some(p) = &self.pair else { return name };
        let mut levels = Vec::new();
        let each = [("L", p.left.battery), ("R", p.right.battery), ("Case", p.case.battery)];
        let one = [("Battery", p.left.battery)];
        for &(label, level) in if self.kind.form == Form::Buds { &each[..] } else { &one[..] } {
            if let Some(b) = level {
                levels.push(format!("{label} {b}%"));
            }
        }
        if levels.is_empty() { name } else { format!("{name}\n{}", levels.join(", ")) }
    }
}
