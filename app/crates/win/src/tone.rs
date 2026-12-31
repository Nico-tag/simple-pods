//! Only for the test tool: a tone on the AirPods and an ear at the microphone, to time what
//! really reaches the ear. Nothing is recorded: of the microphone only the loudness of that one
//! tone is kept, in memory.

use crate::audio::{container_of, enumerator};
use std::f32::consts::TAU;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{CloseHandle, E_FAIL, HANDLE, WAIT_OBJECT_0};
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::CLSCTX_ALL;
use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
use windows::core::{Error, GUID, Interface, Result};

const RATE: u32 = 48_000;
const PITCH: f32 = 1_000.0;
/// 5 ms: five waves of the tone.
const BLOCK: usize = 240;
const WAVE_FORMAT_IEEE_FLOAT: u16 = 3;

fn format(channels: u16) -> WAVEFORMATEX {
    WAVEFORMATEX {
        wFormatTag: WAVE_FORMAT_IEEE_FLOAT,
        nChannels: channels,
        nSamplesPerSec: RATE,
        nAvgBytesPerSec: RATE * 4 * channels as u32,
        nBlockAlign: 4 * channels,
        wBitsPerSample: 32,
        cbSize: 0,
    }
}

struct Event(HANDLE);

impl Event {
    fn new() -> Result<Self> {
        Ok(Event(unsafe { CreateEventW(None, false, false, None)? }))
    }
    fn wait(&self) -> bool {
        unsafe { WaitForSingleObject(self.0, 200) == WAIT_OBJECT_0 }
    }
}

impl Drop for Event {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

fn open(client: &IAudioClient, channels: u16) -> Result<Event> {
    let event = Event::new()?;
    let how = AUDCLNT_STREAMFLAGS_EVENTCALLBACK | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
    unsafe {
        client.Initialize(AUDCLNT_SHAREMODE_SHARED, how, 200_000, 0, &format(channels), None)?;
        client.SetEventHandle(event.0)?;
    }
    Ok(event)
}

/// The active music output of the device.
fn speaker(container: GUID) -> Result<IMMDevice> {
    unsafe {
        let list = enumerator()?.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
        for i in 0..list.GetCount()? {
            let dev = list.Item(i)?;
            if container_of(&dev) == Some(container) {
                return Ok(dev);
            }
        }
    }
    Err(Error::new(E_FAIL, "no active output"))
}

/// A thread that says whether it got going, and stops when dropped.
struct Worker {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Worker {
    fn start(work: impl FnOnce(&AtomicBool, &Sender<Result<String>>) -> Result<()> + Send + 'static) -> Result<(Self, String)> {
        let stop = Arc::new(AtomicBool::new(false));
        let (tx, rx) = channel();
        let theirs = stop.clone();
        let thread = std::thread::spawn(move || {
            crate::init_thread();
            if let Err(e) = work(&theirs, &tx) {
                let _ = tx.send(Err(e));
            }
        });
        let name = rx.recv_timeout(Duration::from_secs(5)).unwrap_or_else(|_| Err(crate::timed_out()))?;
        Ok((Worker { stop, thread: Some(thread) }, name))
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// Plays for as long as it lives, silence included: that keeps the sound channel busy, as a
/// player does.
pub struct Tone {
    level: Arc<AtomicU32>,
    _worker: Worker,
}

impl Tone {
    /// `None`: wherever Windows plays sound.
    pub fn start(on: Option<GUID>, level: f32) -> Result<Self> {
        let shared = Arc::new(AtomicU32::new(level.to_bits()));
        let wanted = shared.clone();
        let (worker, _) = Worker::start(move |stop, ready| unsafe {
            let client: IAudioClient = output(on)?.Activate(CLSCTX_ALL, None)?;
            let event = open(&client, 2)?;
            let size = client.GetBufferSize()?;
            let out: IAudioRenderClient = client.GetService()?;
            let (mut phase, mut now) = (0f32, 0f32);
            client.Start()?;
            let _ = ready.send(Ok(String::new()));
            while !stop.load(Ordering::Relaxed) {
                event.wait();
                let free = size - client.GetCurrentPadding()?;
                if free == 0 {
                    continue;
                }
                let data = std::slice::from_raw_parts_mut(out.GetBuffer(free)?.cast::<f32>(), free as usize * 2);
                let to = f32::from_bits(wanted.load(Ordering::Relaxed));
                for both in data.chunks_exact_mut(2) {
                    // Over 2 ms, or it would click.
                    now += (to - now).clamp(-0.01, 0.01);
                    phase = (phase + PITCH / RATE as f32) % 1.0;
                    both.fill((phase * TAU).sin() * now);
                }
                out.ReleaseBuffer(free, 0)?;
            }
            client.Stop()
        })?;
        Ok(Tone { level: shared, _worker: worker })
    }

    pub fn set(&self, level: f32) {
        self.level.store(level.to_bits(), Ordering::Relaxed);
    }
}

/// How loud the tone is in these samples, from 0 to 1 (Goertzel's method).
fn loudness(samples: &[f32]) -> f32 {
    let turn = 2.0 * (TAU * PITCH / RATE as f32).cos();
    let (mut a, mut b) = (0f32, 0f32);
    for s in samples {
        (a, b) = (s + turn * a - b, a);
    }
    (a * a + b * b - turn * a * b).max(0.0).sqrt() * 2.0 / samples.len() as f32
}

/// Windows stamps recorded sound with its own clock, in 100 ns.
struct Clock {
    zero: Instant,
    at_zero: i64,
}

impl Clock {
    fn new() -> Self {
        let (mut count, mut per_second) = (0i64, 1i64);
        let zero = Instant::now();
        unsafe {
            let _ = QueryPerformanceCounter(&mut count);
            let _ = QueryPerformanceFrequency(&mut per_second);
        }
        Clock { zero, at_zero: (count as i128 * 10_000_000 / per_second.max(1) as i128) as i64 }
    }
    fn instant(&self, stamp: u64) -> Instant {
        let since = stamp as i64 - self.at_zero;
        let d = Duration::from_nanos(since.unsigned_abs() * 100);
        if since < 0 { self.zero.checked_sub(d).unwrap_or(self.zero) } else { self.zero + d }
    }
}

type Heard = Arc<Mutex<Vec<(Instant, f32)>>>;

pub struct Mic {
    pub name: String,
    heard: Heard,
    _worker: Worker,
}

impl Mic {
    /// The PC's microphone, not the one in the AirPods (`not`), whose use would change their sound.
    pub fn start(not: Option<GUID>) -> Result<Self> {
        let heard = Heard::default();
        let into = heard.clone();
        let (worker, name) = Worker::start(move |stop, ready| unsafe {
            let en = enumerator()?;
            let other = |d: &IMMDevice| not.is_none() || container_of(d) != not;
            let usual = en.GetDefaultAudioEndpoint(eCapture, eConsole).ok().filter(other);
            let dev = match usual {
                Some(d) => d,
                None => {
                    let list = en.EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE)?;
                    let all = (0..list.GetCount()?).filter_map(|i| list.Item(i).ok());
                    all.into_iter().find(other).ok_or_else(|| Error::new(E_FAIL, "this PC has no microphone of its own"))?
                }
            };
            let client: IAudioClient = dev.Activate(CLSCTX_ALL, None)?;
            // Without the cleaning up for calls, which would take a steady tone for noise.
            let raw = client.cast::<IAudioClient2>().and_then(|c| {
                c.SetClientProperties(&AudioClientProperties {
                    cbSize: size_of::<AudioClientProperties>() as u32,
                    Options: AUDCLNT_STREAMOPTIONS_RAW,
                    ..Default::default()
                })
            });
            let event = open(&client, 1)?;
            let input: IAudioCaptureClient = client.GetService()?;
            let clock = Clock::new();
            client.Start()?;
            let _ = ready.send(Ok(format!("{}{}", crate::audio::name(&dev), if raw.is_ok() { "" } else { ", processed by Windows" })));
            let mut block = Vec::with_capacity(BLOCK);
            while !stop.load(Ordering::Relaxed) {
                event.wait();
                while input.GetNextPacketSize()? > 0 {
                    let (mut data, mut frames, mut flags, mut stamp) = (std::ptr::null_mut(), 0u32, 0u32, 0u64);
                    input.GetBuffer(&mut data, &mut frames, &mut flags, None, Some(&mut stamp))?;
                    let quiet = flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0;
                    let first = if stamp == 0 { Instant::now() } else { clock.instant(stamp) };
                    for i in 0..frames as usize {
                        block.push(if quiet { 0.0 } else { *data.cast::<f32>().add(i) });
                        if block.len() == BLOCK {
                            let at = first + Duration::from_secs_f64((i + 1) as f64 / RATE as f64);
                            into.lock().unwrap().push((at, loudness(&block)));
                            block.clear();
                        }
                    }
                    input.ReleaseBuffer(frames)?;
                }
            }
            client.Stop()
        })?;
        Ok(Mic { name, heard, _worker: worker })
    }

    /// When, and how loud the tone was then. One value every 5 ms.
    pub fn heard(&self, since: Instant) -> Vec<(Instant, f32)> {
        self.heard.lock().unwrap().iter().filter(|h| h.0 >= since).copied().collect()
    }
}

/// The volume and mute as they were, while a `Hush` lives.
static BEFORE: Mutex<Option<(Option<GUID>, bool, f32)>> = Mutex::new(None);

/// Puts volume and mute back if the program is closed in the middle.
pub fn put_back() {
    let before = BEFORE.lock().ok().and_then(|mut b| b.take());
    if let Some((on, muted, level)) = before
        && let Ok(volume) = volume_of(on)
    {
        let _ = unsafe { volume.SetMasterVolumeLevelScalar(level, std::ptr::null()) };
        let _ = unsafe { volume.SetMute(muted, std::ptr::null()) };
    }
}

/// `None`: wherever Windows plays sound.
fn output(on: Option<GUID>) -> Result<IMMDevice> {
    match on {
        Some(c) => speaker(c),
        None => unsafe { enumerator()?.GetDefaultAudioEndpoint(eRender, eMultimedia) },
    }
}

fn volume_of(on: Option<GUID>) -> Result<IAudioEndpointVolume> {
    unsafe { output(on)?.Activate(CLSCTX_ALL, None) }
}

/// Silences the device itself, and puts everything back as it was when dropped.
pub struct Hush {
    volume: IAudioEndpointVolume,
    level: f32,
}

impl Hush {
    pub fn new(on: Option<GUID>) -> Result<Self> {
        let volume = volume_of(on)?;
        let (muted, level) = unsafe { (volume.GetMute()?.as_bool(), volume.GetMasterVolumeLevelScalar()?) };
        *BEFORE.lock().unwrap() = Some((on, muted, level));
        Ok(Hush { volume, level })
    }
    pub fn mute(&self, on: bool) -> Result<()> {
        unsafe { self.volume.SetMute(on, std::ptr::null()) }
    }
    pub fn volume_zero(&self, on: bool) -> Result<()> {
        unsafe { self.volume.SetMasterVolumeLevelScalar(if on { 0.0 } else { self.level }, std::ptr::null()) }
    }
    /// Is the volume set in the AirPods themselves, rather than in the sound sent to them?
    pub fn in_the_device(&self) -> bool {
        unsafe { self.volume.QueryHardwareSupport() }.is_ok_and(|s| s & 1 != 0)
    }
}

impl Drop for Hush {
    fn drop(&mut self) {
        put_back();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hears_its_own_tone_and_nothing_else() {
        let wave = |pitch: f32, level: f32| -> Vec<f32> {
            (0..BLOCK).map(|i| (TAU * pitch * i as f32 / RATE as f32).sin() * level).collect()
        };
        assert!((loudness(&wave(PITCH, 0.5)) - 0.5).abs() < 0.01);
        assert!(loudness(&wave(400.0, 0.5)) < 0.02);
        assert!(loudness(&[0.0; BLOCK]) < 0.001);
    }

    /// Run by hand, on a PC whose microphone hears its loudspeaker (or Wine with a PulseAudio
    /// null sink and its monitor).
    #[test]
    #[ignore]
    fn times_a_tone() {
        crate::init_thread();
        let mic = Mic::start(None).unwrap();
        let tone = Tone::start(None, 0.0).unwrap();
        std::thread::sleep(Duration::from_millis(800));
        for _ in 0..5 {
            for (level, what) in [(0.3, "start"), (0.0, "stop")] {
                let t = Instant::now();
                tone.set(level);
                std::thread::sleep(Duration::from_millis(700));
                let all = mic.heard(t);
                let loud = all.iter().map(|h| h.1).fold(0.0, f32::max);
                let hit = all.iter().find(|h| if level > 0.0 { h.1 > loud / 2.0 } else { h.1 < loud / 3.0 });
                println!("{what}: {:?} ms, loudest {loud:.3}, {} values, {}", hit.map(|h| (h.0 - t).as_millis()), all.len(), mic.name);
            }
        }
    }
}
