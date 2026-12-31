//! The Bluetooth link itself: dropping it, and repairing the sound services behind it.

use crate::wait_op;
use std::time::Duration;
use windows::Devices::Bluetooth::{BluetoothCacheMode, BluetoothConnectionStatus, BluetoothDevice, BluetoothError};
use windows::Foundation::TypedEventHandler;
use windows::Win32::Devices::Bluetooth::*;
use windows::Win32::Foundation::{CloseHandle, E_FAIL, HANDLE};
use windows::Win32::System::IO::DeviceIoControl;
use windows::core::{Error, GUID, Result};

/// `CTL_CODE(FILE_DEVICE_BLUETOOTH, 0x03, METHOD_BUFFERED, FILE_ANY_ACCESS)`, from bthioctl.h.
const IOCTL_BTH_DISCONNECT_DEVICE: u32 = 0x0041_000C;

struct Radio(HANDLE);

impl Radio {
    fn first() -> Result<Self> {
        let params = BLUETOOTH_FIND_RADIO_PARAMS { dwSize: size_of::<BLUETOOTH_FIND_RADIO_PARAMS>() as u32 };
        let mut radio = HANDLE::default();
        unsafe {
            let find = BluetoothFindFirstRadio(&params, &mut radio)?;
            let _ = BluetoothFindRadioClose(find);
        }
        Ok(Radio(radio))
    }
}

impl Drop for Radio {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// Drops the whole Bluetooth link to the device. The pairing stays.
pub fn drop_link(address: u64) -> Result<()> {
    let radio = Radio::first()?;
    let mut returned = 0u32;
    unsafe {
        DeviceIoControl(
            radio.0,
            IOCTL_BTH_DISCONNECT_DEVICE,
            Some((&raw const address).cast()),
            size_of::<u64>() as u32,
            None,
            0,
            Some(&mut returned),
            None,
        )
    }
}

/// Is there a link to this device now? The radio's driver says it, and not the part of Windows that sends
/// [`Link::watch`] its events. Without a radio, or with Bluetooth off, there is no link.
pub fn is_linked(address: u64) -> Result<bool> {
    let Ok(radio) = Radio::first() else { return Ok(false) };
    Ok(device_info(&radio, address)?.fConnected.as_bool())
}

fn device_info(radio: &Radio, address: u64) -> Result<BLUETOOTH_DEVICE_INFO> {
    let mut info = BLUETOOTH_DEVICE_INFO {
        dwSize: size_of::<BLUETOOTH_DEVICE_INFO>() as u32,
        Address: BLUETOOTH_ADDRESS { Anonymous: BLUETOOTH_ADDRESS_0 { ullLong: address } },
        ..Default::default()
    };
    match unsafe { BluetoothGetDeviceInfo(Some(radio.0), &mut info) } {
        0 => Ok(info),
        code => Err(windows::Win32::Foundation::WIN32_ERROR(code).to_hresult().into()),
    }
}

/// Do devices that know this PC reach it?
pub fn is_reachable() -> Result<bool> {
    let radio = Radio::first()?;
    Ok(unsafe { BluetoothIsConnectable(Some(radio.0)) }.as_bool())
}

/// Can devices that do not know this PC find it?
pub fn is_visible() -> Result<bool> {
    let radio = Radio::first()?;
    Ok(unsafe { BluetoothIsDiscoverable(Some(radio.0)) }.as_bool())
}

/// While off, no device can call this PC; those that are connected stay. Whoever switches it off has to
/// switch it on again: the app does both in src-tauri/src/system/door.rs, the test tool for a few
/// seconds.
///
/// Microsoft's page: "The radio must be made non-discoverable prior to making a radio non-connectable."
/// Without that step the laptop refused, 29 times of 29, with 0x80070057. Whether that is the reason
/// is not known: the caller logs [`is_visible`]. The PC can be found again when the app ends, or when
/// `visible` says so here.
pub fn set_reachable(on: bool, visible: bool) -> Result<()> {
    let radio = Radio::first()?;
    let done = |ok: windows::core::BOOL| if ok.as_bool() { Ok(()) } else { Err(Error::from_thread()) };
    unsafe {
        if !on {
            if visible {
                done(BluetoothEnableDiscovery(Some(radio.0), false))?;
            }
            return done(BluetoothEnableIncomingConnections(Some(radio.0), false));
        }
        // "No change" counts as a failure there.
        if !BluetoothIsConnectable(Some(radio.0)).as_bool() {
            done(BluetoothEnableIncomingConnections(Some(radio.0), true))?;
        }
        if visible && !BluetoothIsDiscoverable(Some(radio.0)).as_bool() {
            // Windows does it itself when the app ends.
            let _ = BluetoothEnableDiscovery(Some(radio.0), true);
        }
    }
    Ok(())
}

/// Music, its remote control in both directions, and calls.
const SOUND_SERVICES: [(&str, u16); 4] = [("A2DP", 0x110B), ("AVRCP-T", 0x110C), ("AVRCP-C", 0x110E), ("HFP", 0x111E)];

/// Switches the device's sound services on. Only for a device whose output is missing. Returns
/// Windows' code per service: 0 means switched on, 87 means it was on already.
pub fn switch_sound_on(address: u64) -> Result<Vec<(&'static str, u32)>> {
    let radio = Radio::first()?;
    let info = device_info(&radio, address)?;
    Ok(SOUND_SERVICES
        .iter()
        .map(|&(name, short)| {
            let guid = GUID::from_u128(((short as u128) << 96) | 0x0000_1000_8000_0080_5F9B_34FB);
            (name, unsafe { BluetoothSetServiceState(Some(radio.0), &info, &guid, BLUETOOTH_SERVICE_ENABLE) })
        })
        .collect())
}

/// Watches the link between this PC and one device, and can bring it up without the sound.
pub struct Link {
    device: BluetoothDevice,
    token: i64,
}

impl Link {
    /// `changed` gets the state now, and every change.
    pub fn watch(address: u64, changed: impl Fn(bool) + Send + Sync + 'static) -> Result<Self> {
        let device = wait_op(BluetoothDevice::FromBluetoothAddressAsync(address)?, Duration::from_secs(5))?;
        let mut link = Link { device, token: 0 };
        changed(link.is_up());
        link.token = link.device.ConnectionStatusChanged(&TypedEventHandler::new(move |d: windows::core::Ref<BluetoothDevice>, _| {
            changed(d.ok()?.ConnectionStatus()? == BluetoothConnectionStatus::Connected);
            Ok(())
        }))?;
        Ok(link)
    }

    pub fn is_up(&self) -> bool {
        self.device.ConnectionStatus().is_ok_and(|s| s == BluetoothConnectionStatus::Connected)
    }

    /// Asks the device which services it has. The answer does not matter: to ask, Windows has to
    /// call the device, and the link stays up for a few seconds after. Takes as long as the call.
    pub fn warm(&self) -> Result<()> {
        let asked = self.device.GetRfcommServicesWithCacheModeAsync(BluetoothCacheMode::Uncached)?;
        match wait_op(asked, Duration::from_secs(8))?.Error()? {
            BluetoothError::Success => Ok(()),
            other => Err(windows::core::Error::new(E_FAIL, format!("Bluetooth error {}", other.0))),
        }
    }
}

impl Drop for Link {
    fn drop(&mut self) {
        let _ = self.device.RemoveConnectionStatusChanged(self.token);
    }
}
