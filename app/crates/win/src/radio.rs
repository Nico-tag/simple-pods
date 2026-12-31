//! The PC's Bluetooth switch.

use crate::wait_op;
use std::time::{Duration, Instant};
use windows::Devices::Radios::{Radio, RadioAccessStatus, RadioKind, RadioState};
use windows::Foundation::TypedEventHandler;
use windows::Win32::Foundation::{ERROR_ACCESS_DENIED, ERROR_NOT_FOUND, ERROR_TIMEOUT};
use windows::core::{Error, Result};

const LIMIT: Duration = Duration::from_secs(5);

fn bluetooth() -> Result<Option<Radio>> {
    for r in wait_op(Radio::GetRadiosAsync()?, LIMIT)? {
        if r.Kind()? == RadioKind::Bluetooth {
            return Ok(Some(r));
        }
    }
    Ok(None)
}

/// `None`: this PC has no Bluetooth.
pub fn is_on() -> Result<Option<bool>> {
    Ok(match bluetooth()? {
        Some(r) => Some(r.State()? == RadioState::On),
        None => None,
    })
}

/// Asks Windows once whether this app may switch it. Microsoft: "Call RequestAccessAsync early (once
/// per session)", for it may ask the user
/// (<https://learn.microsoft.com/en-us/uwp/api/windows.devices.radios.radio.requestaccessasync>).
pub fn may_switch() -> Result<()> {
    allowed(wait_op(Radio::RequestAccessAsync()?, LIMIT)?)
}

fn allowed(said: RadioAccessStatus) -> Result<()> {
    match said {
        RadioAccessStatus::Allowed => Ok(()),
        no => Err(Error::new(ERROR_ACCESS_DENIED.to_hresult(), format!("{no:?}"))),
    }
}

/// Switches Bluetooth, and waits until Windows says that it is so: "Allowed" is only the request.
/// It stays that way for every program, also after a restart, until somebody switches it back.
pub fn switch(on: bool, limit: Duration) -> Result<()> {
    let until = Instant::now() + limit;
    let left = || until.saturating_duration_since(Instant::now());
    let Some(radio) = bluetooth()? else { return Err(ERROR_NOT_FOUND.to_hresult().into()) };
    let wanted = if on { RadioState::On } else { RadioState::Off };
    if radio.State()? == wanted {
        return Ok(());
    }
    allowed(wait_op(radio.SetStateAsync(wanted)?, left())?)?;
    while radio.State()? != wanted {
        if left().is_zero() {
            return Err(ERROR_TIMEOUT.to_hresult().into());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    Ok(())
}

pub struct Watch {
    radio: Radio,
    token: i64,
}

impl Watch {
    pub fn start(changed: impl Fn(bool) + Send + Sync + 'static) -> Result<Option<Self>> {
        let Some(radio) = bluetooth()? else { return Ok(None) };
        let token = radio.StateChanged(&TypedEventHandler::new(move |r: windows::core::Ref<Radio>, _| {
            changed(r.ok()?.State()? == RadioState::On);
            Ok(())
        }))?;
        Ok(Some(Watch { radio, token }))
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        let _ = self.radio.RemoveStateChanged(self.token);
    }
}
