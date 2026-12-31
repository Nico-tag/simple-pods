//! Listens for Bluetooth LE broadcasts. Passive: the PC sends nothing.

use windows::Devices::Bluetooth::Advertisement::*;
use windows::Devices::Bluetooth::{BluetoothError, BluetoothLEDevice};
use windows::Devices::Enumeration::{DeviceInformation, DeviceInformationKind, DeviceWatcher};
use windows_collections::IIterable;
use windows::Foundation::{IReference, PropertyValue, TimeSpan, TypedEventHandler};
use windows::Storage::Streams::{DataReader, DataWriter};
use windows::core::{HSTRING, Interface, Result};

const APPLE_COMPANY_ID: u16 = 0x004C;
const PROXIMITY_PAIRING: u8 = 0x07;

/// AD type "manufacturer specific data".
const MANUFACTURER_DATA: u8 = 0xFF;

#[derive(Clone, Debug)]
pub struct Heard {
    pub address: u64,
    pub rssi: i16,
    /// So long Windows kept it after the radio had it, in ms.
    pub held: u64,
    /// Manufacturer data without the company id.
    pub data: Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Filter {
    /// Windows wakes us only for AirPods-type broadcasts. What the app uses.
    AirPodsOnly,
    /// Every Apple broadcast. For diagnosis: tells "the filter failed" from "nothing is sent".
    AllApple,
}

/// How the radio listens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pace {
    /// What Windows does by default: 18 of every 118 ms. Two thirds of short bursts are missed.
    Easy,
    /// What Windows calls "low latency", from Windows 11 24H2 on. On the one laptop that said, it is
    /// 29 of 189 slots, the same share as the easy pace.
    Fast,
    /// As easy, and every sender is asked for more. Only for a comparison.
    Asking,
}

/// Windows can leave the choice of broadcasts to the Bluetooth chip, and the chip may then pass on
/// only one in so many. Zero means every one of them, at once
/// (learn.microsoft.com, BluetoothSignalStrengthFilter.SamplingInterval).
fn pass_on_every_one(watcher: &BluetoothLEAdvertisementWatcher) -> Result<()> {
    let none: IReference<TimeSpan> = PropertyValue::CreateTimeSpan(TimeSpan { Duration: 0 })?.cast()?;
    watcher.SignalStrengthFilter()?.SetSamplingInterval(&none)
}

/// How long ago this was, in ms. Windows counts in 100 ns since the year 1601.
fn age(windows_time: i64) -> u64 {
    let since_1970 = std::time::UNIX_EPOCH.elapsed().map_or(0, |d| d.as_millis() as i64);
    (since_1970 + 11_644_473_600_000 - windows_time / 10_000).max(0) as u64
}

pub struct Watcher {
    inner: BluetoothLEAdvertisementWatcher,
    /// What was asked of Windows, for the log.
    pub how: String,
}

/// Returns (window, interval) in units of 0.625 ms, as the Bluetooth specification counts.
fn listen_fast(watcher: &BluetoothLEAdvertisementWatcher) -> Result<(u16, u16)> {
    let fast = BluetoothLEAdvertisementScanParameters::LowLatency()?;
    watcher.SetScanParameters(&fast)?;
    Ok((fast.ScanWindow()?, fast.ScanInterval()?))
}

impl Watcher {
    /// `on_stop` is called when Windows ends the scan by itself, e.g. Bluetooth was switched off.
    pub fn start(
        filter: Filter,
        pace: Pace,
        every_one: bool,
        on_heard: impl Fn(Heard) + Send + Sync + 'static,
        on_stop: impl Fn(BluetoothError) + Send + Sync + 'static,
    ) -> Result<Self> {
        let inner = BluetoothLEAdvertisementWatcher::new()?;
        let asking = pace == Pace::Asking;
        inner.SetScanningMode(if asking { BluetoothLEScanningMode::Active } else { BluetoothLEScanningMode::Passive })?;
        let mut how = match pace {
            Pace::Asking => "and asking".into(),
            Pace::Easy => "at the easy pace".into(),
            Pace::Fast => match listen_fast(&inner) {
                Ok((window, interval)) => format!("fast, window {window} of {interval}"),
                Err(e) => format!("at the easy pace, this Windows has no fast one ({})", e.code()),
            },
        };

        if filter == Filter::AirPodsOnly {
            let [lo, hi] = APPLE_COMPANY_ID.to_le_bytes();
            let writer = DataWriter::new()?;
            writer.WriteBytes(&[lo, hi, PROXIMITY_PAIRING])?;
            let pattern = BluetoothLEAdvertisementBytePattern::Create(MANUFACTURER_DATA, 0, &writer.DetachBuffer()?)?;
            let only = BluetoothLEAdvertisementFilter::new()?;
            only.BytePatterns()?.Append(&pattern)?;
            inner.SetAdvertisementFilter(&only)?;
        }
        if every_one {
            how += &pass_on_every_one(&inner).map_or_else(|e| format!(", sampling {}", e.code()), |()| ", every one".into());
        }

        inner.Received(&TypedEventHandler::new(
            move |_, args: windows::core::Ref<BluetoothLEAdvertisementReceivedEventArgs>| {
                let args = args.ok()?;
                let held = args.Timestamp().map_or(0, |t| age(t.UniversalTime));
                for section in args.Advertisement()?.GetManufacturerDataByCompanyId(APPLE_COMPANY_ID)? {
                    let reader = DataReader::FromBuffer(&section.Data()?)?;
                    let mut data = vec![0u8; reader.UnconsumedBufferLength()? as usize];
                    reader.ReadBytes(&mut data)?;
                    on_heard(Heard { address: args.BluetoothAddress()?, rssi: args.RawSignalStrengthInDBm()?, held, data });
                }
                Ok(())
            },
        ))?;
        inner.Stopped(&TypedEventHandler::new(
            move |_, args: windows::core::Ref<BluetoothLEAdvertisementWatcherStoppedEventArgs>| {
                on_stop(args.ok()?.Error()?);
                Ok(())
            },
        ))?;
        inner.Start()?;
        Ok(Watcher { inner, how })
    }

    pub fn running(&self) -> bool {
        self.inner.Status().is_ok_and(|s| s == BluetoothLEAdvertisementWatcherStatus::Started)
    }
}

/// Windows' own search for new devices, as on the page "Add a device". While it runs the radio
/// listens more, also for others: 29 broadcasts in 10 s instead of 5 or 6, twice, without a stutter
/// that could be heard (laptop test 4, the ear tones).
pub struct Search(DeviceWatcher);

impl Search {
    pub fn start() -> Result<Self> {
        let new_ones = BluetoothLEDevice::GetDeviceSelectorFromPairingState(false)?;
        let nothing_more: IIterable<HSTRING> = Vec::new().into();
        let watcher = DeviceInformation::CreateWatcherWithKindAqsFilterAndAdditionalProperties(
            &new_ones,
            &nothing_more,
            DeviceInformationKind::AssociationEndpoint,
        )?;
        // Without someone who listens for them, Windows does not start.
        watcher.Added(&TypedEventHandler::new(|_, _| Ok(())))?;
        watcher.Updated(&TypedEventHandler::new(|_, _| Ok(())))?;
        watcher.Removed(&TypedEventHandler::new(|_, _| Ok(())))?;
        watcher.Start()?;
        Ok(Search(watcher))
    }
}

impl Drop for Search {
    fn drop(&mut self) {
        let _ = self.0.Stop();
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        let _ = self.inner.Stop();
    }
}
