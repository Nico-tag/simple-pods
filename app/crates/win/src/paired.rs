//! The Bluetooth devices paired with this PC.

use crate::wait_op;
use bud_core::names::clean_name;
use std::time::Duration;
use windows::Devices::Bluetooth::BluetoothDevice;
use windows::Devices::Enumeration::DeviceInformation;
use windows::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RegGetValueW};
use windows::core::{GUID, HSTRING, IInspectable, Interface, PCWSTR, Result, w};

const CONTAINER: &str = "System.Devices.Aep.ContainerId";
const ADDRESS: &str = "System.Devices.Aep.DeviceAddress";
const CONNECTED: &str = "System.Devices.Aep.IsConnected";

#[derive(Clone, Debug)]
pub struct Paired {
    pub name: String,
    pub address: u64,
    /// Ties the Bluetooth device to its sound endpoints.
    pub container: Option<GUID>,
    pub connected: bool,
    /// (vendor, product). Apple is 0x004C, and the product is the model in the broadcast.
    pub product: Option<(u16, u16)>,
}

impl Paired {
    pub fn is_apple(&self) -> bool {
        matches!(self.product, Some((0x004C, _) | (0x05AC, _)))
    }

    /// AirPods and Beats this app understands. Newer ones have numbers in the same range. The name
    /// is the fallback: some PCs do not store the product number.
    pub fn is_airpods(&self) -> bool {
        let known = self.product.is_some_and(|(_, p)| (0x2002..=0x20FF).contains(&p));
        (self.is_apple() && known) || self.name.to_lowercase().contains("airpods")
    }
}

pub fn list() -> Result<Vec<Paired>> {
    let props: windows_collections::IIterable<HSTRING> =
        vec![HSTRING::from(CONTAINER), HSTRING::from(ADDRESS), HSTRING::from(CONNECTED)].into();
    let selector = BluetoothDevice::GetDeviceSelectorFromPairingState(true)?;
    let found = wait_op(
        DeviceInformation::FindAllAsyncAqsFilterAndAdditionalProperties(&selector, &props)?,
        Duration::from_secs(10),
    )?;
    let mut out = Vec::new();
    for info in found {
        let get = |name: &str| -> Option<IInspectable> { info.Properties().ok()?.Lookup(&HSTRING::from(name)).ok() };
        let text = |name: &str| -> Option<String> {
            Some(get(name)?.cast::<windows::Foundation::IPropertyValue>().ok()?.GetString().ok()?.to_string())
        };
        let Some(address) = text(ADDRESS).and_then(|a| u64::from_str_radix(&a.replace(':', ""), 16).ok()) else {
            continue;
        };
        out.push(Paired {
            name: clean_name(&info.Name()?.to_string()),
            address,
            container: get(CONTAINER)
                .and_then(|v| v.cast::<windows::Foundation::IPropertyValue>().ok())
                .and_then(|v| v.GetGuid().ok()),
            connected: get(CONNECTED)
                .and_then(|v| v.cast::<windows::Foundation::IPropertyValue>().ok())
                .and_then(|v| v.GetBoolean().ok())
                .unwrap_or(false),
            product: product_id(address),
        });
    }
    Ok(out)
}

/// Windows stores the ids it read at pairing time here. Readable without admin rights.
fn product_id(address: u64) -> Option<(u16, u16)> {
    let key = HSTRING::from(format!(r"SYSTEM\CurrentControlSet\Services\BTHPORT\Parameters\Devices\{address:012x}"));
    let read = |value: PCWSTR| -> Option<u16> {
        let mut data = 0u32;
        let mut size = 4u32;
        let r = unsafe {
            RegGetValueW(
                HKEY_LOCAL_MACHINE,
                &key,
                value,
                RRF_RT_REG_DWORD,
                None,
                Some((&raw mut data).cast()),
                Some(&mut size),
            )
        };
        r.is_ok().then_some(data as u16)
    };
    Some((read(w!("VID"))?, read(w!("PID"))?))
}
