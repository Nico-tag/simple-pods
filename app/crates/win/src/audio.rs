//! Connects and disconnects a paired Bluetooth sound device, and watches its state.
//!
//! Windows has no public "connect" call. The Settings app sends a one-shot request to the audio
//! driver behind the device's sound endpoint, and any program may do the same. On PCs whose
//! Bluetooth audio runs on a separate processor (Intel, and probably Qualcomm), the driver is
//! not Microsoft's, and only some of its endpoints accept the request. So we send it to all
//! endpoints of the device and report each answer.

use bud_core::turns::Usage;
use std::collections::HashSet;
use std::time::{Duration, Instant};
use windows::Win32::Devices::DeviceAndDriverInstallation::{
    CM_GET_DEVICE_INTERFACE_LIST_ALL_DEVICES, CM_Get_Device_Interface_List_SizeW, CM_Get_Device_Interface_ListW,
    CR_SUCCESS,
};
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Foundation::{PROPERTYKEY, S_OK};
use windows::Win32::Media::Audio::Endpoints::{IAudioEndpointVolume, IAudioMeterInformation};
use windows::Win32::Media::Audio::*;
use windows::Win32::Media::KernelStreaming::*;
use windows::Win32::System::Com::StructuredStorage::{PROPVARIANT, PropVariantToGUID, PropVariantToStringAlloc};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, CoTaskMemFree, STGM_READ};
use windows::core::{Error, GUID, HSTRING, Interface, PCWSTR, PWSTR, Result, implement};

const CONTAINER_ID: PROPERTYKEY =
    PROPERTYKEY { fmtid: GUID::from_u128(0x8c7ed206_3f8a_4827_b3ab_ae9e1faefc6c), pid: 2 };

#[derive(Clone, Debug)]
pub struct Endpoint {
    pub id: String,
    pub name: String,
    pub container: Option<GUID>,
    /// Plays sound, as opposed to a microphone.
    pub plays: bool,
    pub active: bool,
    /// Off: the service behind it is switched off or was never set up. A device that is only
    /// away is "unplugged", which is another state.
    pub missing: bool,
    pub state: u32,
    /// The driver object behind it. Requests go there.
    pub filter: Option<String>,
}

pub(crate) fn enumerator() -> Result<IMMDeviceEnumerator> {
    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
}

/// All sound endpoints, including those of devices that are away.
pub fn endpoints() -> Result<Vec<Endpoint>> {
    let list = unsafe { enumerator()?.EnumAudioEndpoints(eAll, DEVICE_STATE(DEVICE_STATEMASK_ALL))? };
    let mut out = Vec::new();
    for i in 0..unsafe { list.GetCount()? } {
        let Ok(dev) = (unsafe { list.Item(i) }) else { continue };
        let Some(id) = (unsafe { dev.GetId() }).ok().and_then(take) else { continue };
        let store = unsafe { dev.OpenPropertyStore(STGM_READ) }.ok();
        let prop = |key: &PROPERTYKEY| -> Option<PROPVARIANT> { unsafe { store.as_ref()?.GetValue(key) }.ok() };
        let state = unsafe { dev.GetState() }.unwrap_or(DEVICE_STATE_NOTPRESENT);
        out.push(Endpoint {
            id,
            name: prop(&PKEY_Device_FriendlyName).and_then(|v| text(&v)).unwrap_or_default(),
            container: prop(&CONTAINER_ID).and_then(|v| unsafe { PropVariantToGUID(&v) }.ok()),
            plays: dev.cast::<IMMEndpoint>().and_then(|e| unsafe { e.GetDataFlow() }).is_ok_and(|f| f == eRender),
            active: state == DEVICE_STATE_ACTIVE,
            missing: state == DEVICE_STATE_NOTPRESENT,
            state: state.0,
            filter: filter_behind(&dev).ok(),
        });
    }
    Ok(out)
}

fn filter_behind(dev: &IMMDevice) -> Result<String> {
    unsafe {
        let topology: IDeviceTopology = dev.Activate(CLSCTX_ALL, None)?;
        let peer = topology.GetConnector(0)?.GetConnectedTo()?;
        let id = peer.cast::<IPart>()?.GetTopologyObject()?.GetDeviceId()?;
        take(id).ok_or_else(Error::empty)
    }
}

fn take(p: PWSTR) -> Option<String> {
    if p.is_null() {
        return None;
    }
    let s = unsafe { p.to_string() }.ok();
    unsafe { CoTaskMemFree(Some(p.0.cast())) };
    s
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Output {
    /// Music can play on it now.
    Active,
    Away,
    /// Windows has no output for it: its sound service is off.
    Missing,
}

pub(crate) fn name(dev: &IMMDevice) -> String {
    let value = unsafe { dev.OpenPropertyStore(STGM_READ).and_then(|s| s.GetValue(&PKEY_Device_FriendlyName)) };
    value.ok().and_then(|v| text(&v)).unwrap_or_default()
}

fn text(value: &PROPVARIANT) -> Option<String> {
    unsafe { PropVariantToStringAlloc(value) }.ok().and_then(take)
}

pub(crate) fn container_of(dev: &IMMDevice) -> Option<GUID> {
    let value = unsafe { dev.OpenPropertyStore(STGM_READ).ok()?.GetValue(&CONTAINER_ID) }.ok()?;
    unsafe { PropVariantToGUID(&value) }.ok()
}

/// The device's music output. Its microphone does not count: that one can stay active or away
/// on its own. Reads only what it needs: this is asked at every change of any sound device.
pub fn output(container: GUID) -> Result<Output> {
    side(container, eRender)
}

/// Its microphone: the part for calls, which Windows connects apart from the music.
pub fn microphone(container: GUID) -> Result<Output> {
    side(container, eCapture)
}

fn side(container: GUID, flow: EDataFlow) -> Result<Output> {
    let present = DEVICE_STATE(DEVICE_STATEMASK_ALL & !DEVICE_STATE_NOTPRESENT.0);
    let list = unsafe { enumerator()?.EnumAudioEndpoints(flow, present)? };
    let mut found = Output::Missing;
    for i in 0..unsafe { list.GetCount()? } {
        let Ok(dev) = (unsafe { list.Item(i) }) else { continue };
        if container_of(&dev) != Some(container) {
            continue;
        }
        if unsafe { dev.GetState() }.is_ok_and(|s| s == DEVICE_STATE_ACTIVE) {
            return Ok(Output::Active);
        }
        found = Output::Away;
    }
    Ok(found)
}

/// Is this device where Windows plays sound right now? It can be connected while the sound goes
/// to other speakers.
pub fn is_output(container: GUID) -> Result<bool> {
    let default = unsafe { enumerator()?.GetDefaultAudioEndpoint(eRender, eMultimedia)? };
    Ok(container_of(&default) == Some(container))
}

/// What the sound of this PC is used for. `buds`: the pair, or the pairs. Takes some calls to every
/// active sound device, so it is only asked while automatic switching is on.
pub fn usage(buds: &[GUID]) -> Result<Usage> {
    usage_of(|dev| container_of(dev).is_some_and(|c| buds.contains(&c)))
}

fn usage_of(is_buds: impl Fn(&IMMDevice) -> bool) -> Result<Usage> {
    let en = enumerator()?;
    let (mut found, mut heard) = (Usage::default(), HashSet::new());
    let (mut speak, mut listen) = (HashSet::new(), HashSet::new());
    for (flow, who) in [(eRender, &mut speak), (eCapture, &mut listen)] {
        let list = unsafe { en.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE)? };
        for i in 0..unsafe { list.GetCount()? } {
            // It can go away between two calls. The others still count.
            let Ok(dev) = (unsafe { list.Item(i) }) else { continue };
            let programs = programs_on(&dev).unwrap_or_default();
            if is_buds(&dev) {
                if flow == eRender {
                    // Without a meter, a stream that is open counts: better kept than given away.
                    found.sound |= is_loud(&dev).unwrap_or(!programs.is_empty());
                } else {
                    found.microphone |= !programs.is_empty();
                }
            }
            if flow == eRender {
                heard.extend(programs.iter().filter(|p| p.loud).map(|p| p.id));
            }
            who.extend(programs.iter().map(|p| p.id));
        }
    }
    found.call = speak.intersection(&listen).next().is_some();
    found.voice = heard.intersection(&listen).next().is_some();
    found.listens = !listen.is_empty();
    Ok(found)
}

/// The volume of what Windows plays on now, in percent.
pub fn volume() -> Result<u8> {
    let dev = unsafe { enumerator()?.GetDefaultAudioEndpoint(eRender, eMultimedia)? };
    let knob: IAudioEndpointVolume = unsafe { dev.Activate(CLSCTX_ALL, None)? };
    Ok((unsafe { knob.GetMasterVolumeLevelScalar()? } * 100.0).round() as u8)
}

/// -80 dB: nobody hears that.
const SILENCE: f32 = 0.0001;

/// Is anything to be heard on it right now, whatever plays it?
fn is_loud(dev: &IMMDevice) -> Result<bool> {
    let meter: IAudioMeterInformation = unsafe { dev.Activate(CLSCTX_ALL, None)? };
    Ok(unsafe { meter.GetPeakValue()? } > SILENCE)
}

struct Program {
    id: u32,
    /// It can be heard right now.
    loud: bool,
}

/// The programs that have a stream running on it. One that is paused has none.
fn programs_on(dev: &IMMDevice) -> Result<Vec<Program>> {
    let mut found = Vec::new();
    unsafe {
        let sessions = dev.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None)?.GetSessionEnumerator()?;
        for i in 0..sessions.GetCount()? {
            let Ok(session) = sessions.GetSession(i).and_then(|s| s.cast::<IAudioSessionControl2>()) else { continue };
            let system = session.IsSystemSoundsSession() == S_OK;
            if !system && session.GetState().is_ok_and(|s| s == AudioSessionStateActive) {
                let Some(id) = session.GetProcessId().ok().filter(|id| *id != 0) else { continue };
                // Every session has its own meter. The docs only speak of the one of the device,
                // which stands in for it.
                let own = session.cast::<IAudioMeterInformation>().and_then(|m| m.GetPeakValue()).map(|p| p > SILENCE);
                found.push(Program { id, loud: own.or_else(|_| is_loud(dev)).unwrap_or(true) });
            }
        }
    }
    Ok(found)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request {
    Connect,
    Disconnect,
}

/// What one driver object answered.
#[derive(Clone, Debug)]
pub struct Answer {
    pub filter: String,
    pub result: Result<()>,
    pub took: Duration,
}

impl Answer {
    pub fn is_music(&self) -> bool {
        is_music(&self.filter)
    }
}

/// The driver object for music carries the short number of the A2DP service in its name. The
/// other one is for calls.
pub fn is_music(filter: &str) -> bool {
    filter.to_ascii_lowercase().contains("{0000110b-")
}

/// The driver objects of the device, the one for music first. Finding them means asking every
/// sound device of the PC, so it is done ahead of the request.
pub fn drivers(container: GUID) -> Result<Vec<String>> {
    let mut seen = HashSet::new();
    let mine = endpoints()?.into_iter().filter(|e| e.container == Some(container)).filter_map(|e| e.filter);
    let mut found: Vec<_> = mine.filter(|f| seen.insert(f.clone())).collect();
    found.sort_by_key(|f| !is_music(f));
    Ok(found)
}

/// Sends the request to these driver objects. An accepted request is not yet a connection: watch
/// the endpoint for that.
pub fn request_to(drivers: &[String], what: Request) -> Result<Vec<Answer>> {
    let en = enumerator()?;
    let ask = |filter: &String| {
        let t = Instant::now();
        let result = send(&en, filter, what);
        Answer { filter: filter.clone(), result, took: t.elapsed() }
    };
    Ok(drivers.iter().map(ask).collect())
}

fn send(en: &IMMDeviceEnumerator, filter: &str, what: Request) -> Result<()> {
    let property = KSIDENTIFIER {
        Anonymous: KSIDENTIFIER_0 {
            Anonymous: KSIDENTIFIER_0_0 {
                Set: KSPROPSETID_BtAudio,
                Id: match what {
                    Request::Connect => KSPROPERTY_ONESHOT_RECONNECT.0 as u32,
                    Request::Disconnect => KSPROPERTY_ONESHOT_DISCONNECT.0 as u32,
                },
                Flags: KSPROPERTY_TYPE_GET,
            },
        },
    };
    let mut returned = 0u32;
    unsafe {
        let dev = en.GetDevice(&HSTRING::from(filter))?;
        let ks: IKsControl = dev.Activate(CLSCTX_ALL, None)?;
        ks.KsProperty(&property, size_of::<KSIDENTIFIER>() as u32, std::ptr::null_mut(), 0, &mut returned)
    }
}

/// Every audio driver object on the PC. Diagnosis only: shows drivers without an endpoint.
pub fn driver_objects() -> Vec<String> {
    let mut len = 0u32;
    let none = PCWSTR::null();
    let flags = CM_GET_DEVICE_INTERFACE_LIST_ALL_DEVICES;
    if unsafe { CM_Get_Device_Interface_List_SizeW(&mut len, &KSCATEGORY_AUDIO, none, flags) } != CR_SUCCESS {
        return Vec::new();
    }
    let mut buf = vec![0u16; len as usize];
    if buf.is_empty()
        || unsafe { CM_Get_Device_Interface_ListW(&KSCATEGORY_AUDIO, none, &mut buf, flags) } != CR_SUCCESS
    {
        return Vec::new();
    }
    buf.split(|&c| c == 0).filter(|s| !s.is_empty()).map(String::from_utf16_lossy).collect()
}

#[implement(IMMNotificationClient)]
struct Listener {
    changed: Box<dyn Fn() + Send + Sync>,
    default_changed: Box<dyn Fn() + Send + Sync>,
}

// These run on a system thread and must return at once: they only signal.
impl IMMNotificationClient_Impl for Listener_Impl {
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> {
        (self.changed)();
        Ok(())
    }
    fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> {
        (self.changed)();
        Ok(())
    }
    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> {
        (self.changed)();
        Ok(())
    }
    fn OnDefaultDeviceChanged(&self, flow: EDataFlow, role: ERole, _: &PCWSTR) -> Result<()> {
        if flow == eRender && role == eMultimedia {
            (self.default_changed)();
        }
        Ok(())
    }
    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> Result<()> {
        Ok(())
    }
}

/// Calls `changed` when any sound endpoint appears, goes or changes state, and `default_changed`
/// when Windows plays sound somewhere else from now on.
pub struct Watch {
    en: IMMDeviceEnumerator,
    client: IMMNotificationClient,
}

impl Watch {
    pub fn start(
        changed: impl Fn() + Send + Sync + 'static,
        default_changed: impl Fn() + Send + Sync + 'static,
    ) -> Result<Self> {
        let en = enumerator()?;
        let client: IMMNotificationClient =
            Listener { changed: Box::new(changed), default_changed: Box::new(default_changed) }.into();
        unsafe { en.RegisterEndpointNotificationCallback(&client)? };
        Ok(Watch { en, client })
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        let _ = unsafe { self.en.UnregisterEndpointNotificationCallback(&self.client) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tone::{Mic, Tone};

    /// Run by hand, on a PC with a loudspeaker and a microphone that nothing else uses (or Wine
    /// with a PulseAudio null sink and its monitor, but Wine has no meter). This program is the
    /// one that calls.
    #[test]
    #[ignore]
    fn sees_a_tone_a_microphone_and_a_call() {
        crate::init_thread();
        let look = |what: &str| {
            std::thread::sleep(Duration::from_millis(600));
            let t = Instant::now();
            let found = usage_of(|_| true).unwrap();
            println!("{what}: {found:?}, took {:?}", t.elapsed());
            (found.sound, found.microphone, found.call)
        };
        let default = || unsafe { enumerator()?.GetDefaultAudioEndpoint(eRender, eMultimedia) };
        let meter = default().and_then(|d| is_loud(&d)).is_ok();
        println!("a meter: {meter}");
        assert_eq!(look("nothing"), (false, false, false));
        let tone = Tone::start(None, 0.3).unwrap();
        assert_eq!(look("a tone"), (true, false, false));
        tone.set(0.0);
        assert_eq!(look("a player that is silent"), (!meter, false, false));
        let mic = Mic::start(None).unwrap();
        assert_eq!(look("listens and speaks"), (!meter, true, true));
        drop(tone);
        assert_eq!(look("only listens"), (false, true, false));
        drop(mic);
        assert_eq!(look("nothing again"), (false, false, false));
        assert_eq!(usage(&[GUID::zeroed()]).unwrap(), Usage::default());
    }
}
