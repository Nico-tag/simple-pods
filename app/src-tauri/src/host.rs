//! The app's one loop. Everything that happens arrives here as a message; the engine decides;
//! this carries it out. It sleeps until a message comes or something is due.

use crate::log::Log;
use crate::settings::Store;
use crate::system::{self, Bluetooth, Device, Do, System};
use crate::tally::Tally;
use crate::trace::{Action, Air, hex};
use crate::view::{Facts, View};
use crate::windows::{Kind, Pane, Said};
use bud_core::Millis;
use bud_core::advert::Advert;
use bud_core::case::Cases;
use bud_core::engine::{Audio, Command, Effect, Engine, Input, Phase};
use bud_core::identity::Key;
use bud_core::nearby;
use bud_core::tracker::{Refusal, Rules};
use bud_core::turns::{Says, Usage};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};
use tauri::PhysicalPosition;

#[derive(Debug)]
pub enum Msg {
    // From the machine
    /// `held`: so long Windows kept it after the radio had it, in ms.
    Heard { at: Instant, held: Millis, address: u64, rssi: i16, data: Vec<u8> },
    SoundChanged,
    /// The Bluetooth link to the pair came up or went down.
    Link(bool),
    Bluetooth(Bluetooth),
    /// The PC goes to sleep now.
    Sleeping,
    Resumed,
    /// The PC shuts down, starts anew or signs out, and waits for an answer here.
    Ending(Sender<()>),
    /// Something plays on this PC, or nothing does any more.
    Playing(bool),
    /// What this PC's sound is used for. `None`: Windows does not say.
    Usage(Option<Usage>),
    /// The pair is here, and the sound goes to other speakers all the same.
    Elsewhere(bool),
    /// What the iPhone says about itself. Until the test kit (crates/probe)
    /// has shown that the laptop hears it, only the tests send this.
    #[cfg_attr(not(test), allow(dead_code))]
    Iphone(Says),
    /// A phone next to this PC is in use, and says this of itself (`nearby.rs`).
    PhoneInUse(u8),
    /// The search with this number ended.
    ScanStopped(u32, String),
    /// The pair's sound output is being set up again.
    Repairing,
    Note(String),
    // From the user
    /// The button went down on the tray icon. That alone closes an open flyout.
    /// The page says how long ago the click was that comes next, in ms.
    Clicked(f64),
    OutputChanged,
    TrayDown,
    TrayClick(PhysicalPosition<f64>),
    OpenFlyout,
    /// The same, with the settings on it.
    OpenSettings,
    User(Command),
    Set(String, serde_json::Value),
    BluetoothSettings,
    // From the windows
    Ready(Kind, f64),
    NotBuilt(Kind, String),
    /// The first picture after the window was shown.
    Drawn(Kind),
    /// Windows went dark or light.
    Theme,
    Close(Kind),
    /// A mouse button went down somewhere else while this window was open.
    #[cfg_attr(not(any(windows, test)), allow(dead_code))]
    Outside(Kind),
    Focus(Kind, bool),
}

/// While a window opens, the focus can leave and come back in a few milliseconds.
const BLUR_SETTLE: Millis = 120;
/// How often to ask Windows for a new pair while the steps for pairing are on screen.
const LOOK_FOR_A_PAIR: Millis = 2_000;
/// A click in the first moment was meant for what stood there before the card came.
const JUST_SHOWN: Millis = 300;
/// Sound endpoints change in bursts: look at once, and once more when it is over.
const SOUND_SETTLE: Millis = 120;
/// The windows are made after the start, so that they do not slow it down.
const FLYOUT_READY_AFTER: Millis = 600;
const POPUP_READY_AFTER: Millis = 1_600;
const SUMMARY_EVERY: Millis = 60_000;
/// What happens later than this no longer belongs to the click.
const ACTION_LIMIT: Millis = 25_000;
/// Pressing on the tray icon takes the focus from the flyout, which closes it just before or
/// after the press is reported. The rest of that click must not open it again.
const SAME_PRESS: Millis = 350;
/// A broadcast that waited longer than this is from before a sleep, and says how it was then.
const OLD_NEWS: Duration = Duration::from_secs(2);
/// So often something can be due at once, one after the other. After that the app rests in between, in ms.
const IN_A_ROW: u32 = 50;
const STUCK_REST: Millis = 100;
/// Nothing in this app is ever this late while the PC is awake.
const OVERSLEPT: Millis = 10_000;
/// Windows said that it goes to sleep, and the app still runs.
const DOZING_ENDS: Millis = 60_000;
/// It runs again, and Windows has not said that the PC is awake. A sleeping one can let programs run
/// for a moment. On the laptop the word came 0.4 s later.
const SAYS_AWAKE: Millis = 5_000;
const SCAN_RETRY: [Millis; 5] = [1_000, 3_000, 10_000, 30_000, 60_000];

pub struct Options {
    pub demo: bool,
    pub open_flyout: bool,
    pub dir: PathBuf,
}

/// What the user sees. The real one is [`crate::windows::Tauri`]; the tests have their own.
pub trait Screen {
    fn show(&mut self, view: &View);
    /// Moves a window one step closer to what is wanted.
    fn sync(&mut self, pane: &mut Pane, now: Millis) -> Said;
    fn tray(&mut self, before: Option<&Tray>, now: &Tray);
}

pub fn start(screen: impl Screen + Send + 'static, options: Options, to: Sender<Msg>, from: Receiver<Msg>) {
    let origin = Instant::now();
    // Never 0, so that "earlier" always exists.
    let clock = move || origin.elapsed().as_millis() as Millis + 1;
    std::thread::Builder::new()
        .name("host".into())
        .spawn(move || {
            let system = system::create(options.demo, &options.dir, to);
            Host::new(Box::new(screen), system, Box::new(clock), options).run(from)
        })
        .expect("the host thread");
}

pub struct Host {
    screen: Box<dyn Screen>,
    clock: Box<dyn Fn() -> Millis>,
    log: Log,
    store: Store,
    system: Box<dyn System>,
    engine: Engine,
    popup: Pane,
    flyout: Pane,
    flyout_had_focus: bool,
    /// The focus left the flyout; close it then, unless it comes back.
    flyout_blurred: Option<Millis>,
    flyout_closed_at: Option<Millis>,
    /// The flyout was asked for with its settings.
    at_settings: bool,
    /// While the steps for pairing are on screen: when to look whether Windows has a pair now.
    pair_check: Option<Millis>,
    /// The current press on the tray icon is closing the flyout.
    press_closes: bool,
    devices: Vec<Device>,
    device: Option<Device>,
    bluetooth: Bluetooth,
    starts_with_windows: bool,
    sound_check: Option<Millis>,
    scan_retry: Option<Millis>,
    scan_failures: usize,
    sent: String,
    tray: Option<Tray>,
    tray_checked: bool,
    phase: Phase,
    refused: Vec<(Refusal, u32)>,
    /// What the user is waiting for, to log its stages.
    action: Option<Action>,
    on_the_way: Option<f64>,
    tally: Tally,
    /// The user is letting go with the button, now.
    clicked: bool,
    /// When each window was asked for.
    asked: [Millis; 2],
    air: Air,
    next_summary: Millis,
    /// The number of the search that is on.
    scan: u32,
    /// The longest that Windows held back a broadcast, since the last summary.
    held_back: Millis,
    link: bool,
    watches_usage: bool,
    watches_link: bool,
    listens_closely: bool,
    watches_phone: bool,
    phone_said: Option<u8>,
    usage: Option<Usage>,
    last_voice: Option<Millis>,
    cases: Cases,
    /// When the next thing was due, as of the last look.
    due: Option<Millis>,
    /// Windows said then that the PC goes to sleep.
    dozing: Option<Millis>,
    /// Awake for good by then, also if Windows does not say so.
    awake_by: Option<Millis>,
    /// When it last noticed that the PC woke up.
    awake_since: Millis,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tray {
    pub connected: bool,
    pub light: bool,
    pub tooltip: String,
}

impl Host {
    pub fn new(screen: Box<dyn Screen>, mut system: Box<dyn System>, clock: Box<dyn Fn() -> Millis>, options: Options) -> Self {
        let _ = std::fs::create_dir_all(&options.dir);
        let log = Log::open(&options.dir);
        log.line(format!("start {} {} demo={}", env!("CARGO_PKG_VERSION"), std::env::consts::ARCH, options.demo));
        let (store, problem) = Store::open(&options.dir);
        if let Some(p) = problem {
            log.line(p);
        }
        let p = store.now.prefs;
        let on = |v: bool| if v { "on" } else { "off" };
        log.line(format!(
            "settings: card {}, pause {}, resume {}, hand back on sleep {}, back on waking {}, take for media {}, auto hand back {}, unused {} min, silent {} min",
            on(p.popup),
            on(p.pause_on_remove),
            on(p.resume_on_return),
            on(p.hand_back_on_sleep),
            on(p.back_on_wake),
            on(p.take_for_media),
            on(p.auto_hand_back),
            p.unused_minutes,
            p.silent_minutes
        ));
        let mut engine = Engine::new(store.now.prefs, Rules::default());
        engine.needs_bluetooth = !system.is_laptop();
        log.line(if engine.needs_bluetooth { "a PC without a lid: Bluetooth stays on while it sleeps" } else { "a laptop" });
        let mut flyout = Pane::new(Kind::Flyout);
        flyout.want(options.open_flyout);
        Host {
            engine,
            system,
            screen,
            clock,
            log,
            store,
            popup: Pane::new(Kind::Popup),
            flyout,
            flyout_had_focus: false,
            flyout_blurred: None,
            flyout_closed_at: None,
            at_settings: false,
            pair_check: None,
            press_closes: false,
            devices: Vec::new(),
            device: None,
            bluetooth: Bluetooth::On,
            starts_with_windows: false,
            sound_check: None,
            scan_retry: None,
            scan_failures: 0,
            sent: String::new(),
            tray: None,
            tray_checked: false,
            phase: Phase::Idle,
            refused: Vec::new(),
            action: None,
            on_the_way: None,
            tally: Tally::default(),
            clicked: false,
            asked: [0; 2],
            air: Air::default(),
            next_summary: SUMMARY_EVERY,
            scan: 0,
            held_back: 0,
            link: false,
            watches_usage: false,
            watches_link: false,
            listens_closely: false,
            watches_phone: false,
            phone_said: None,
            usage: None,
            last_voice: None,
            cases: Cases::default(),
            due: None,
            dozing: None,
            awake_by: None,
            awake_since: 0,
        }
    }

    fn now(&self) -> Millis {
        (self.clock)()
    }

    /// First what the user can see, then what it needs.
    pub fn begin(&mut self) {
        self.show_tray(false, crate::NAME.into());
        self.bluetooth = self.system.bluetooth();
        self.find_devices();
        self.listen();
        self.starts_with_windows = self.system.starts_with_windows();
        self.settle();
    }

    fn run(mut self, from: Receiver<Msg>) {
        self.begin();
        let mut in_a_row = 0u32;
        loop {
            let rest = self.wake_at().map(|at| at.saturating_sub(self.now()));
            in_a_row = if rest == Some(0) { in_a_row.saturating_add(1) } else { 0 };
            // Something is due and stays due: a mistake in here. It must not cost him a whole processor.
            let stuck = in_a_row > IN_A_ROW;
            if in_a_row == IN_A_ROW + 1 {
                self.log.line(format!("something is due again and again: phase {:?}, {:?}", self.phase, self.engine.wake_at()));
            }
            let msg = match rest {
                None => from.recv().map_err(|_| RecvTimeoutError::Disconnected),
                Some(ms) => from.recv_timeout(Duration::from_millis(if stuck { STUCK_REST } else { ms })),
            };
            // To see what a failure does, in a program that is built for testing.
            #[cfg(debug_assertions)]
            if std::env::var("PODS_FAIL_AFTER").is_ok_and(|t| t.parse().is_ok_and(|t: Millis| self.now() > t)) {
                panic!("asked to fail");
            }
            match msg {
                Ok(m) => self.serve(Some(m)),
                Err(RecvTimeoutError::Timeout) => self.serve(None),
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    }

    /// One message, or what is due. After a message what is due has its turn as well: a message that brings
    /// the next one would keep it waiting for ever.
    pub fn serve(&mut self, msg: Option<Msg>) {
        if let Some(m) = msg {
            self.on(m);
            self.settle();
            if self.wake_at().is_none_or(|t| t > self.now()) {
                return;
            }
        }
        self.on_time();
        self.settle();
    }

    #[cfg(test)]
    pub fn window_open(&self) -> bool {
        self.flyout.wanted()
    }

    pub fn wake_at(&self) -> Option<Millis> {
        let windows_ready = [FLYOUT_READY_AFTER, POPUP_READY_AFTER].into_iter().find(|t| self.now() < *t);
        [
            self.engine.wake_at(),
            self.popup.wake_at(),
            self.flyout.wake_at(),
            self.sound_check,
            self.scan_retry,
            self.flyout_blurred,
            self.pair_check,
            // It takes no calls while it sleeps. If it does not sleep after all, that must end.
            self.dozing.map(|t| t + DOZING_ENDS),
            self.awake_by,
            windows_ready,
        ]
            .into_iter()
            .flatten()
            .min()
    }

    /// What was due long ago belongs to the time before the PC slept: a request to connect, for
    /// one. Windows says that the PC woke up, but this can run first.
    fn overslept(&mut self) {
        let now = self.now();
        // What was due before a sleep that is known already does not tell of another one. It did until
        // 0.5.7: noticing a sleep asks Windows about the pair, the answer came first, and so on, 60
        // times a second for an hour (laptop test 7).
        if self.due.take().is_some_and(|t| now > t.max(self.awake_since) + OVERSLEPT) {
            self.woke_up("the PC seems to have slept", false);
        } else if self.dozing.is_some_and(|t| now > t + OVERSLEPT) {
            // What was forgotten for the sleep has to be asked again.
            self.woke_up("the PC is awake, though Windows did not say so", false);
        }
    }

    fn woke_up(&mut self, why: &str, certain: bool) {
        self.dozing = None;
        self.awake_since = self.now();
        self.log.line(why);
        // Noticed already, and now Windows says so too: what he clicked meanwhile goes on.
        if self.awake_by.is_none() {
            self.feed(Input::Slept);
        }
        self.awake_by = Some(self.now() + SAYS_AWAKE);
        if certain {
            self.is_awake();
        }
        self.bluetooth = self.system.bluetooth();
        self.find_devices();
        self.listen();
    }

    fn is_awake(&mut self) {
        if self.awake_by.take().is_some() {
            self.feed(Input::Awake);
        }
    }

    pub fn on_time(&mut self) {
        self.overslept();
        let now = self.now();
        if self.awake_by.is_some_and(|t| now >= t) {
            self.is_awake();
        }
        if self.sound_check.is_some_and(|t| now >= t) {
            self.sound_check = None;
            self.check_sound();
        }
        if self.flyout_blurred.is_some_and(|t| now >= t) {
            self.close_flyout("lost the focus");
        }
        if self.pair_check.is_some_and(|t| now >= t) {
            self.find_devices();
        }
        if self.scan_retry.is_some_and(|t| now >= t) {
            self.listen();
        }
        if now >= FLYOUT_READY_AFTER {
            self.flyout.keep_ready();
        }
        if now >= POPUP_READY_AFTER {
            self.popup.keep_ready();
        }
        self.feed(Input::Tick);
    }

    pub fn on(&mut self, msg: Msg) {
        self.overslept();
        if matches!(msg, Msg::TrayDown | Msg::TrayClick(_) | Msg::OpenFlyout) {
            self.is_awake();
        }
        match msg {
            Msg::Heard { at, held, address, rssi, data } => {
                self.scan_failures = 0;
                if at.elapsed() < OLD_NEWS {
                    let parsed = Advert::parse(&data);
                    if parsed.is_err() {
                        self.air.unread(rssi, &data);
                    }
                    match parsed {
                        Ok(advert) => self.heard(at, held, address, rssi, &data, advert),
                        // For the log alone: see `bud_core::case`.
                        Err(_) if self.cases.changed(self.now(), address, rssi, &data) => {
                            let worn = self.engine.snapshot().pair.map_or(0, |p| p.worn());
                            self.log.line(format!("a case says something new, at {rssi} dBm, with {worn} in the ears"));
                        }
                        Err(_) => {}
                    }
                }
            }
            Msg::SoundChanged => {
                if self.sound_check.is_none() {
                    self.sound_check = Some(self.now() + SOUND_SETTLE);
                    self.check_sound();
                }
            }
            Msg::Link(up) => {
                if up != self.link {
                    self.link = up;
                    self.stage(if up { "link up" } else { "link down" });
                    self.tally.link(self.now(), up);
                }
                self.feed(Input::Link(up));
            }
            Msg::Bluetooth(state) => {
                self.log.line(format!("bluetooth {state:?}"));
                self.bluetooth = state;
                self.feed(if state == Bluetooth::On { Input::RadioOn } else { Input::RadioReset });
                if state == Bluetooth::On {
                    self.find_devices();
                    self.listen();
                } else {
                    self.system.stop_listening();
                    self.scan_retry = None;
                    self.set_audio(Audio::Disconnected);
                }
            }
            Msg::Sleeping => {
                self.log.line("the PC goes to sleep");
                self.feed(Input::Sleeping);
                self.system.before_sleep();
                self.dozing = Some(self.now());
                self.awake_by = None;
            }
            Msg::Resumed => self.woke_up("the PC woke up", true),
            Msg::Ending(done) => {
                self.log.line("the PC shuts down, starts anew or signs out");
                self.feed(Input::Ending);
                self.system.when_let_go(done);
            }
            Msg::Playing(on) => {
                self.stage(if on { "something plays here" } else { "nothing plays here" });
                self.feed(Input::Playing(on));
            }
            // One answer can still come after the app stopped asking.
            Msg::Usage(_) if !self.watches_usage => {}
            Msg::Usage(usage) => {
                // A voice comes and goes every second: a line for the first word is enough.
                let but_the_voice = |u: Option<Usage>| u.map(|u| Usage { voice: false, ..u });
                let speaks = usage.is_some_and(|u| u.voice) && self.last_voice.is_none_or(|t| self.now() > t + 10_000);
                if but_the_voice(usage) != but_the_voice(self.usage) || speaks {
                    self.log.line(match usage {
                        None => "what the sound is used for is not known".into(),
                        Some(u) => format!("sound {}, microphone {}, call {}, voice {}, listens {}", u.sound, u.microphone, u.call, u.voice, u.listens),
                    });
                }
                if usage.is_some_and(|u| u.voice) {
                    self.last_voice = Some(self.now());
                }
                self.usage = usage;
                self.feed(Input::Usage(usage));
            }
            Msg::Elsewhere(on) => {
                self.stage(if on { "the sound goes to other speakers" } else { "the sound goes to the pair, or the pair is gone" });
                self.feed(Input::Elsewhere(on));
            }
            Msg::PhoneInUse(_) if !self.watches_phone => {}
            Msg::PhoneInUse(says) => {
                if self.phone_said.replace(says) != Some(says) {
                    self.log.line(format!("an iPhone next to this PC says {says:#04x}: {}", nearby::meaning(says)));
                }
                self.feed(Input::PhoneInUse { plays: nearby::plays(says) });
            }
            Msg::Iphone(says) => {
                self.log.line(format!("the iPhone says {says:?}"));
                self.feed(Input::Iphone(says));
            }
            // The end of one that this app replaced itself is no news.
            Msg::ScanStopped(number, _) if number != self.scan => {}
            Msg::ScanStopped(_, why) => {
                self.log.line(format!("scan stopped: {why}"));
                self.retry_scan();
            }
            Msg::Repairing => self.feed(Input::Repairing),
            Msg::Note(text) => {
                self.tally.note(&text);
                self.stage(&text);
            }
            Msg::Clicked(ago) => self.on_the_way = Some(ago),
            Msg::OutputChanged => self.system.output_changed(),
            Msg::TrayDown => {
                let now = self.now();
                self.press_closes = self.flyout.wanted() || self.flyout_closed_at.is_some_and(|t| now < t + SAME_PRESS);
            }
            Msg::TrayClick(at) => {
                if std::mem::take(&mut self.press_closes) || self.flyout.wanted() {
                    self.close_flyout("tray icon");
                } else {
                    self.flyout.near = Some(at);
                    self.open_flyout();
                }
            }
            Msg::OpenFlyout => self.open_flyout(),
            Msg::OpenSettings => {
                self.at_settings = true;
                self.open_flyout();
            }
            Msg::User(command) => {
                let name = match command {
                    Command::Connect => Some("connect"),
                    Command::Disconnect => Some("hand back"),
                    Command::DismissPopup => None,
                };
                if let Some(name) = name {
                    self.action = Some(Action::new(name, self.now()));
                }
                // First do it, then write it down.
                self.clicked = command == Command::Disconnect;
                self.feed(Input::User(command));
                self.clicked = false;
                let pair = self.engine.snapshot().pair;
                let way = self.on_the_way.take().unwrap_or(0.0);
                self.stage(&format!(
                    "clicked {way:.1} ms before it got here, link {}, the pair said {:?} {} ms ago",
                    if self.link { "up" } else { "down" },
                    pair.map(|p| p.link),
                    pair.map_or(0, |p| self.now().saturating_sub(p.last_seen)),
                ));
            }
            Msg::Set(key, value) => self.set(&key, value),
            Msg::BluetoothSettings => {
                self.system.open_bluetooth_settings();
                if !self.shows_steps() {
                    self.close_flyout("went to Windows settings");
                }
            }
            Msg::Ready(kind, height) => {
                self.pane(kind).ready(height);
            }
            Msg::NotBuilt(kind, e) => {
                self.log.line(format!("{}: not created yet: {e}", kind.label()));
                let now = self.now();
                self.pane(kind).not_built(now);
            }
            Msg::Drawn(kind) => {
                if self.pane(kind).drawn() {
                    let took = self.now() - self.asked[kind as usize];
                    self.log.line(format!("{}: on screen after {took} ms", kind.label()));
                }
            }
            // Forget what is shown, and `settle` looks at the taskbar again.
            Msg::Theme => self.tray_checked = false,
            Msg::Close(Kind::Popup) => self.on(Msg::User(Command::DismissPopup)),
            Msg::Close(Kind::Flyout) => self.close_flyout("Esc or a click beside it"),
            Msg::Outside(kind) if self.now() < self.asked[kind as usize] + JUST_SHOWN => {}
            Msg::Outside(Kind::Popup) => {
                if self.popup.wanted() {
                    self.log.line("popup: closed, a click outside");
                    self.feed(Input::User(Command::DismissPopup));
                }
            }
            // He reads the steps while he clicks in Windows' settings.
            Msg::Outside(Kind::Flyout) if self.shows_steps() => {}
            Msg::Outside(Kind::Flyout) => self.close_flyout("a click outside"),
            Msg::Focus(Kind::Flyout, true) => {
                self.flyout_had_focus = true;
                self.flyout_blurred = None;
            }
            Msg::Focus(Kind::Flyout, false) if self.flyout_had_focus && !self.shows_steps() => self.flyout_blurred = Some(self.now() + BLUR_SETTLE),
            Msg::Focus(..) => {}
        }
    }

    fn open_flyout(&mut self) {
        self.flyout_had_focus = false;
        self.flyout_blurred = None;
        self.want(Kind::Flyout, true);
        self.settle();
        // Two cards in one corner would overlap.
        self.feed(Input::User(Command::DismissPopup));
        // Settings and pairings may have changed in Windows meanwhile.
        self.starts_with_windows = self.system.starts_with_windows();
        if self.device.is_none() {
            self.find_devices();
        }
    }

    #[cfg(test)]
    pub fn is_open(&self) -> bool {
        self.flyout.wanted()
    }

    #[cfg(test)]
    pub fn looks_for_a_pair(&self) -> bool {
        self.pair_check.is_some()
    }

    /// The steps for pairing are on screen: Bluetooth is on and Windows knows no pair. They stay until he
    /// closes them (Esc, their button, the tray icon) or a pair is there.
    fn shows_steps(&self) -> bool {
        self.flyout.wanted() && self.bluetooth == Bluetooth::On && self.device.is_none()
    }

    fn close_flyout(&mut self, why: &str) {
        self.flyout_blurred = None;
        self.at_settings = false;
        if self.flyout.wanted() {
            self.log.line(format!("flyout: closed, {why}"));
            self.flyout.want(false);
            self.flyout_closed_at = Some(self.now());
            self.flyout.near = None;
        }
    }

    fn pane(&mut self, kind: Kind) -> &mut Pane {
        if kind == Kind::Popup { &mut self.popup } else { &mut self.flyout }
    }

    fn want(&mut self, kind: Kind, on: bool) {
        if on && !self.pane(kind).wanted() {
            self.asked[kind as usize] = self.now();
        }
        self.pane(kind).want(on);
    }

    /// A line for the log, with the time since the click if the user is waiting for something.
    fn stage(&mut self, what: &str) {
        let now = self.now();
        match &self.action {
            Some(a) if a.since(now) < ACTION_LIMIT => self.log.line(a.stage(now, what)),
            _ => self.log.line(what),
        }
    }

    fn heard(&mut self, at: Instant, held: Millis, address: u64, rssi: i16, data: &[u8], advert: Advert) {
        let before = self.engine.snapshot().pair;
        let ignored = self.refused.iter().map(|r| r.1).sum::<u32>();
        self.feed(Input::Frame { address, rssi, advert });
        let now = self.now();
        if self.refused.iter().map(|r| r.1).sum::<u32>() > ignored {
            // The pair's own model, and still refused: worth a look later.
            if self.refused.iter().any(|(r, n)| *r != Refusal::OtherModel && n.is_power_of_two()) {
                let own = self.device.as_ref().and_then(|d| d.model) == Some(advert.model);
                if own {
                    self.log.line(format!("refused: {} at {rssi} dBm", hex(data.get(..11).unwrap_or_default())));
                }
            }
            return;
        }
        self.held_back = self.held_back.max(held);
        let after = self.engine.snapshot().pair;
        for line in self.air.heard(now, rssi, data, &advert, before, after) {
            let late = at.elapsed().as_millis() + u128::from(held);
            self.log.line(if line.starts_with("ear") { format!("{line}; {late} ms from the radio to here") } else { line });
        }
        if now >= self.next_summary {
            self.next_summary = now + SUMMARY_EVERY;
            let held = std::mem::take(&mut self.held_back);
            if let Some(line) = self.air.summary(now) {
                self.log.line(format!("{line}, held back by Windows for {held} ms at most"));
            }
        }
    }

    fn feed(&mut self, input: Input) {
        let now = self.now();
        if self.engine.asks_for_hands(now) {
            let last = self.system.hands_rest_for().map(|t| now.saturating_sub(t));
            // Only a moment that ends in a hand back has effects, and then this is all there is to do.
            let (effects, _) = self.engine.handle(now, Input::Hands(last));
            self.follow_up(now, effects);
        }
        let (effects, refusal) = self.engine.handle(now, input);
        if let Some(r) = refusal {
            // One line per reason and doubling count, or a busy café would fill the log.
            let i = self.refused.iter().position(|(k, _)| *k == r).unwrap_or_else(|| {
                self.refused.push((r, 0));
                self.refused.len() - 1
            });
            let n = &mut self.refused[i].1;
            *n += 1;
            if n.is_power_of_two() {
                self.log.line(format!("ignored {n} so far: {r:?}"));
            }
        }
        self.follow_up(now, effects);
    }

    fn follow_up(&mut self, now: Millis, effects: Vec<Effect>) {
        if let Some(why) = self.engine.why() {
            self.log.line(format!("turns: {why}"));
        }
        let id = self.device.as_ref().map(|d| &d.id);
        if self.engine.has_another && id.is_some() && self.store.now.shared.as_ref() != id {
            self.store.now.shared = id.cloned();
            self.save();
        }
        let snapshot = self.engine.snapshot();
        if let Some(b) = snapshot.pair.and_then(|p| p.case.battery)
            && let Some(id) = id
            && (self.store.now.case, self.store.now.case_of.as_ref()) != (Some(b), Some(id))
        {
            (self.store.now.case, self.store.now.case_of) = (Some(b), Some(id.clone()));
            self.save();
        }
        let phase = snapshot.phase;
        let line = (phase != self.phase).then(|| self.tally.phase(now, &snapshot, self.clicked)).flatten();
        for e in effects {
            self.carry_out(e);
        }
        if phase != self.phase {
            self.stage(&format!("{:?} -> {phase:?}", self.phase));
            self.phase = phase;
            // Until its result has been shown.
            if phase == Phase::Idle && self.action.is_some_and(|a| a.name == "hand back") {
                self.action = None;
            }
        }
        if let Some(line) = line {
            self.log.line(line);
        }
    }

    fn doing(&self, names: &[&str]) -> bool {
        self.action.is_some_and(|a| names.contains(&a.name) && a.since(self.now()) < ACTION_LIMIT)
    }

    fn carry_out(&mut self, e: Effect) {
        match e {
            // The first half of a hand back keeps that name.
            Effect::PauseMedia if self.engine.snapshot().holding && self.doing(&["hand back"]) => {}
            Effect::PauseMedia | Effect::PauseLost => self.action = Some(Action::new("pause", self.now())),
            // By itself, or it would have a name already.
            Effect::ConnectAudio if !self.doing(&["connect", "take"]) => self.action = Some(Action::new("take", self.now())),
            Effect::HandBack | Effect::PassOn if !self.doing(&["hand back"]) => self.action = Some(Action::new("hand back", self.now())),
            Effect::ResumeMedia if self.action.is_none_or(|a| a.name == "pause" || a.name == "play") => {
                self.action = Some(Action::new("play", self.now()));
            }
            _ => {}
        }
        if matches!(e, Effect::HandBack | Effect::PassOn) {
            self.tally.asked(self.now());
        }
        if e == Effect::ConnectAudio && self.engine.snapshot().attempt <= 1 && !self.link {
            self.tally.fetches(self.engine.snapshot().pair.map(|p| p.link));
        }
        self.act(e);
        self.stage(&format!("do {e:?}"));
    }

    fn act(&mut self, e: Effect) {
        let id = self.device.as_ref().map(|d| d.id.clone());
        match (e, id) {
            (Effect::ShowPopup, _) => {
                if self.flyout.wanted() || self.system.do_not_interrupt() {
                    self.feed(Input::User(Command::DismissPopup));
                } else {
                    self.want(Kind::Popup, true);
                }
            }
            (Effect::HidePopup, _) => self.want(Kind::Popup, false),
            (Effect::ConnectAudio, Some(id)) => {
                if self.engine.snapshot().pair.is_none() {
                    // Nothing in range has the learned colour: it may be wrong. Learn it again.
                    self.engine.rules().color = None;
                }
                self.system.start(Do::Connect(id));
            }
            (Effect::HandBack, Some(id)) => self.system.start(Do::HandBack(id)),
            (Effect::PassOn, Some(id)) => self.system.start(Do::PassOn(id)),
            (Effect::DropLink, Some(id)) => self.system.start(Do::DropLink(id)),
            (Effect::WarmLink, Some(id)) => self.system.start(Do::Warm(id)),
            (Effect::ConnectAudio | Effect::HandBack | Effect::PassOn | Effect::DropLink | Effect::WarmLink, None) => {}
            (Effect::ShutDoor, _) => self.system.start(Do::Door { open: false }),
            (Effect::OpenDoor, _) => self.system.start(Do::Door { open: true }),
            (Effect::RadioOff, _) => self.system.start(Do::RadioOff),
            (Effect::PauseMedia, _) => self.system.start(Do::Pause),
            (Effect::PauseLost, _) => self.system.start(Do::PauseLost),
            (Effect::ResumeMedia, _) => self.system.start(Do::Resume),
            (Effect::LearnColor(c), id) => {
                self.store.now.color = Some(c);
                self.store.now.color_of = id;
                self.save();
            }
        }
    }

    fn set_audio(&mut self, audio: Audio) {
        let changed = self.engine.snapshot().audio != audio;
        if let Some(d) = &mut self.device {
            d.audio = audio;
        }
        self.feed(Input::Audio(audio));
        if changed {
            self.stage(&format!("sound {audio:?}"));
            if audio == Audio::Connected {
                let how = if self.doing(&["connect"]) { "Connect" } else if self.doing(&["take"]) { "the app" } else { "itself" };
                self.tally.arrived(self.now(), how);
            }
            // Windows need not have moved the sound with it.
            self.system.output_changed();
        }
    }

    fn check_sound(&mut self) {
        let known = self.device.as_ref().map(|d| d.id.clone()).and_then(|id| self.system.audio(&id));
        match known {
            Some(audio) => self.set_audio(audio),
            // Nothing paired yet, or its endpoints are gone.
            None => self.find_devices(),
        }
    }

    fn find_devices(&mut self) {
        match self.system.devices() {
            Ok(list) => self.devices = list,
            Err(e) => {
                self.log.line(format!("paired devices: {e}"));
                return;
            }
        }
        let wanted = self.store.now.device.as_deref();
        let chosen = self
            .devices
            .iter()
            .find(|d| Some(d.id.as_str()) == wanted)
            .or_else(|| self.devices.iter().find(|d| d.audio == Audio::Connected))
            .or(self.devices.first())
            .cloned();
        if chosen.as_ref().map(|d| (&d.id, d.model)) != self.device.as_ref().map(|d| (&d.id, d.model)) {
            self.log.line(match &chosen {
                Some(d) => format!("using a pair with model {:04x?}, of {}", d.model, self.devices.len()),
                None => "no AirPods are paired".into(),
            });
            let settings = &self.store.now;
            let key = |text: &Option<String>| text.as_deref().and_then(Key::from_text);
            *self.engine.rules() = Rules {
                model: chosen.as_ref().and_then(|d| d.model),
                color: settings.color.filter(|_| chosen.as_ref().map(|d| &d.id) == settings.color_of.as_ref()),
                identity_key: key(&settings.identity_key),
                encryption_key: key(&settings.encryption_key),
                ..Rules::default()
            };
            self.engine.has_another = chosen.is_some() && chosen.as_ref().map(|d| &d.id) == settings.shared.as_ref();
        }
        self.device = chosen;
        if let Some(d) = &self.device {
            self.system.follow(&d.id);
        }
        let audio = self.device.as_ref().map_or(Audio::NotPaired, |d| d.audio);
        self.set_audio(audio);
        if self.watches_usage {
            // Paired again, the pair has another number in Windows. And after a break the app has
            // forgotten the last answer, which would not come again by itself.
            self.system.watch_usage(true);
        }
    }

    /// Only after a start, a sleep or an error. Up to 0.5.0 it also began again to listen "faster" or
    /// "easier", which made it deaf for a second now and then, and both were the same.
    fn listen(&mut self) {
        self.scan_retry = None;
        if self.bluetooth == Bluetooth::Missing {
            // Right after sign-in the adapter can come up later than this app.
            self.bluetooth = self.system.bluetooth();
            match self.bluetooth {
                Bluetooth::Missing => return self.retry_scan(),
                Bluetooth::On => self.find_devices(),
                Bluetooth::Off => {}
            }
        }
        if self.bluetooth != Bluetooth::On {
            return;
        }
        self.feed(Input::Listening);
        self.scan += 1;
        match self.system.listen(self.scan) {
            Ok(how) => self.log.line(format!("listening {how}")),
            Err(e) => {
                self.log.line(format!("cannot listen: {e}"));
                self.retry_scan();
            }
        }
    }

    fn retry_scan(&mut self) {
        let wait = SCAN_RETRY[self.scan_failures.min(SCAN_RETRY.len() - 1)];
        self.scan_failures += 1;
        self.scan_retry = Some(self.now() + wait);
    }

    fn set(&mut self, key: &str, value: serde_json::Value) {
        let on = value.as_bool();
        let prefs = &mut self.store.now.prefs;
        match (key, on) {
            ("popup", Some(v)) => prefs.popup = v,
            ("pause_on_remove", Some(v)) => prefs.pause_on_remove = v,
            ("resume_on_return", Some(v)) => prefs.resume_on_return = v,
            ("hand_back_on_sleep", Some(v)) => prefs.hand_back_on_sleep = v,
            ("back_on_wake", Some(v)) => prefs.back_on_wake = v,
            ("take_for_media", Some(v)) => prefs.take_for_media = v,
            ("auto_hand_back", Some(v)) => prefs.auto_hand_back = v,
            // No window has these switches (`settings.rs`). The stories in `world` keep the rule alive.
            #[cfg(test)]
            ("take_turns", Some(v)) => prefs.take_turns = v,
            #[cfg(test)]
            ("take_from_music", Some(v)) => prefs.take_from_music = v,
            #[cfg(test)]
            ("back_to_last", Some(v)) => prefs.back_to_last = v,
            ("start_with_windows", Some(v)) => {
                if let Err(e) = self.system.set_start_with_windows(v) {
                    self.log.line(format!("start with Windows: {e}"));
                }
                self.starts_with_windows = self.system.starts_with_windows();
                // The switch must show what is true, even if nothing changed.
                self.sent.clear();
                return;
            }
            ("unused_minutes" | "silent_minutes", None) => {
                let Some(m) = value.as_u64().filter(|m| (1..=240).contains(m)) else { return self.log.line("unknown time") };
                *(if key == "unused_minutes" { &mut prefs.unused_minutes } else { &mut prefs.silent_minutes }) = m as u8;
                self.log.line(format!("setting {key}: {m}"));
                return self.prefer();
            }
            ("look", None) => {
                let Ok(look) = serde_json::from_value(value.clone()) else { return self.log.line("unknown look") };
                self.store.now.look = look;
                self.log.line(format!("setting look: {look:?}"));
                self.save();
                return;
            }
            ("device", None) => {
                let Some(id) = value.as_str().filter(|id| self.devices.iter().any(|d| d.id == *id)) else { return };
                self.store.now.device = Some(id.to_owned());
                self.save();
                self.feed(Input::OtherPair);
                self.find_devices();
                return;
            }
            _ => return self.log.line(format!("unknown setting {key}")),
        }
        self.log.line(format!("setting {key}: {}", if on == Some(true) { "on" } else { "off" }));
        self.prefer();
    }

    fn prefer(&mut self) {
        let now = self.now();
        self.engine.prefer(now, self.store.now.prefs);
        self.save();
    }

    fn save(&self) {
        if let Err(e) = self.store.save() {
            self.log.line(format!("settings not saved: {e}"));
        }
    }

    /// After every message: bring the windows and the tray icon in line with the state.
    pub fn settle(&mut self) {
        let snapshot = self.engine.snapshot();
        if snapshot.wants_usage != self.watches_usage {
            self.watches_usage = snapshot.wants_usage;
            self.system.watch_usage(self.watches_usage);
            if !self.watches_usage {
                self.feed(Input::Usage(None));
            }
        }
        let wants_link = self.engine.wants_link(self.now());
        if wants_link != self.watches_link {
            self.watches_link = wants_link;
            self.system.watch_link(wants_link);
        }
        if snapshot.wants_ears != self.listens_closely {
            self.listens_closely = snapshot.wants_ears;
            self.system.listen_closely(self.listens_closely);
            self.log.line(format!("listens {}", if self.listens_closely { "closely: Windows searches for devices as well" } else { "as before" }));
        }
        if snapshot.goes_back != self.watches_phone {
            self.watches_phone = snapshot.goes_back;
            self.phone_said = None;
            self.system.watch_phone(self.watches_phone);
        }
        let view = View::new(Facts {
            snapshot,
            settings: &self.store.now,
            devices: &self.devices,
            chosen: self.device.as_ref(),
            bluetooth: self.bluetooth,
            starts_with_windows: self.starts_with_windows,
            at_settings: self.at_settings,
        });
        let connected = view.audio == Audio::Connected;
        let tooltip = view.tooltip();
        let text = serde_json::to_string(&view).unwrap_or_default();
        if text != self.sent {
            self.screen.show(&view);
            self.sent = text;
        }
        let now = self.now();
        for said in [self.screen.sync(&mut self.popup, now), self.screen.sync(&mut self.flyout, now)].into_iter().flatten() {
            self.log.line(said);
        }
        self.show_tray(connected, tooltip);
        self.pair_check = self.shows_steps().then(|| self.pair_check.filter(|t| *t > now).unwrap_or(now + LOOK_FOR_A_PAIR));
        self.due = self.wake_at();
    }

    /// Always there: it is the way in while the pair is elsewhere. Grey until connected.
    fn show_tray(&mut self, connected: bool, tooltip: String) {
        let same = self.tray.as_ref().is_some_and(|t| t.connected == connected && t.tooltip == tooltip);
        if same && self.tray_checked {
            return;
        }
        self.tray_checked = true;
        let light = self.system.taskbar_is_light();
        let next = Tray { connected, light, tooltip };
        self.screen.tray(self.tray.as_ref(), &next);
        self.tray = Some(next);
    }
}
