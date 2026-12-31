//! Windows. Slow calls go to three workers: the sound connection, the link, and media, so that a
//! hanging driver can never delay a pause.

use super::{Bluetooth, Device, Do, System, door, drivers};
use crate::host::Msg;
use crate::tally::DRIVER;
use bud_core::Millis;
use bud_core::engine::Audio;
use bud_core::link_state::LinkState;
use bud_core::nearby::{Heard, Phones};
use bud_core::player::{After, Insist, Outlet, letting_go};
use bud_win::audio::{self, Output, Request};
use bud_win::ble::{self, Filter, Search, Watcher};
use bud_win::link::{self, Link};
use bud_win::media::{self, Media};
use bud_win::paired::Paired;
use bud_win::{desktop, paired, power, radio};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows_core::GUID;

/// How long Windows gets to bring back a missing sound output.
const REPAIR_LIMIT: Duration = Duration::from_secs(32);

/// The sound must be paused before it can jump to the laptop's speakers. It takes about 25 ms.
const PAUSE_LIMIT: Duration = Duration::from_millis(80);
/// After connecting, Windows takes a moment to send the sound to the new output.
const OUTPUT_LIMIT: Duration = Duration::from_millis(1_000);

enum Sound {
    /// Look up what the requests need, while nobody waits.
    Prepare(Paired),
    /// The sound came: whatever was missing then should be there now.
    Complete,
    Connect(Paired),
    HandBack { pair: Paired, clicked: Instant, paused: Receiver<()> },
}

enum Line {
    Follow(Paired),
    Warm,
    /// Windows told something new of the link to this address.
    Told(u64, bool),
    /// Look at it often from now on, or no longer.
    Watch(bool),
    /// The app cut it, or there was none to cut.
    Cut(u64),
}

/// So often the link is looked at while something depends on it, and later on less often.
const LINK_LOOK: Duration = Duration::from_millis(250);
const LINK_LOOK_LATER: Duration = Duration::from_secs(2);
const LINK_SOON: Duration = Duration::from_secs(70);
/// Cut, it was down 72 to 120 ms later, 76 times of 76 (the laptop's log of 0.5.4). By then it
/// is, whatever Windows says of it.
const CUT_BY_THEN: Duration = Duration::from_millis(400);
/// So often the parts of the sound are looked at, for the log of a slow connection.
const PARTS_LOOK: Duration = Duration::from_secs(1);
/// Windows' two answers about it may differ for a moment. After that it is worth a line in the log.
const LINK_DIFFERS: Duration = Duration::from_secs(2);

/// Letting go takes less.
const BEFORE_SLEEP: Duration = Duration::from_millis(400);
/// And switching Bluetooth off so long at most. Together they stay below the 2 s that Windows gives an
/// app (<https://learn.microsoft.com/en-us/windows/win32/power/pbt-apmsuspend>).
const DOOR_LIMIT: Duration = Duration::from_millis(1_400);

/// How often to look at what the sound is used for. Windows tells of no such change by itself.
const USAGE_EVERY: Duration = Duration::from_secs(1);

/// Windows' search for devices is started anew this often. How long one goes on is not written
/// down anywhere; people report that it gets lazy after about 30 s.
const SEARCH_ANEW: Duration = Duration::from_secs(25);
/// Between the end of one search and the next.
const SEARCH_REST: Duration = Duration::from_millis(200);
const SEARCH_RETRY: Duration = Duration::from_secs(60);

/// While Windows searches for devices, this PC hears five times as many broadcasts of the pair (Lab,
/// twice; laptop test 4, the ear tones). What it finds does not matter.
fn search_worker(to: Sender<Msg>) -> Sender<bool> {
    let (tx, rx) = channel::<bool>();
    std::thread::spawn(move || {
        bud_win::init_thread();
        let mut on = false;
        let mut told = false;
        loop {
            if !on {
                match rx.recv() {
                    Ok(wanted) => on = wanted,
                    Err(_) => return,
                }
                continue;
            }
            let search = Search::start();
            if let Err(e) = &search
                && !std::mem::replace(&mut told, true)
            {
                let _ = to.send(Msg::Note(format!("Windows does not search for devices: {e}")));
            }
            let limit = if search.is_ok() { SEARCH_ANEW } else { SEARCH_RETRY };
            let until = Instant::now() + limit;
            while on {
                match rx.recv_timeout(until.saturating_duration_since(Instant::now())) {
                    Ok(wanted) => on = wanted,
                    Err(RecvTimeoutError::Timeout) => break,
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            }
            drop(search);
            std::thread::sleep(SEARCH_REST);
        }
    });
    tx
}

enum Player {
    /// Sound may go somewhere else now. Look, so that a pause need not.
    Look(Vec<GUID>),
    /// Pause what plays, then say so.
    Pause {
        on: Vec<GUID>,
        /// Because the pair is gone, not because a bud came out.
        lost: bool,
        done: Option<Sender<()>>,
    },
    /// Look at what the sound is used for from now on, or no longer.
    Usage(Option<Vec<GUID>>),
    Resume(Vec<GUID>),
    /// Some player started, stopped, came or went.
    Changed,
}

pub struct Windows {
    to: Sender<Msg>,
    paired: Vec<Paired>,
    scan: Option<Watcher>,
    search: Sender<bool>,
    /// Listens for the iPhone.
    phone: Option<Watcher>,
    sound: Sender<Sound>,
    /// A hand back is under way, and cuts the link itself when the driver is done.
    letting_go: Arc<AtomicBool>,
    line: Sender<Line>,
    door: Sender<door::Order>,
    player: Sender<Player>,
    /// Without it the app would not hear that the pair came or went.
    sound_watch: Option<audio::Watch>,
    radio: Option<radio::Watch>,
}

fn id(p: &Paired) -> String {
    format!("{:012x}", p.address)
}

fn audio_of(p: &Paired) -> Audio {
    match p.container.map(audio::output) {
        Some(Ok(Output::Active)) => Audio::Connected,
        _ => Audio::Disconnected,
    }
}

/// Without its sound service the pair has no output, and every request to connect is in vain.
/// Seen on the laptop after a test was interrupted.
fn repair(p: &Paired, to: &Sender<Msg>) -> bool {
    let missing = || p.container.is_some_and(|c| audio::output(c).is_ok_and(|o| o == Output::Missing));
    if !missing() {
        return false;
    }
    let note = |text: String| drop(to.send(Msg::Note(text)));
    let _ = to.send(Msg::Repairing);
    let t = Instant::now();
    note(format!("the sound output is missing, switching it on: {:?}", link::switch_sound_on(p.address)));
    while missing() && t.elapsed() < REPAIR_LIMIT {
        std::thread::sleep(Duration::from_millis(250));
    }
    note(format!("sound output {} after {} ms", if missing() { "still missing" } else { "is back" }, t.elapsed().as_millis()));
    true
}

impl Windows {
    pub fn new(dir: &Path, to: Sender<Msg>) -> Self {
        bud_win::init_thread();
        let awake = to.clone();
        let (ready, is_ready) = channel::<()>();
        let is_ready = Mutex::new(is_ready);
        power::watch(move |on| {
            let Ok(ready) = is_ready.lock() else { return };
            // Left over from a time when it took too long.
            while ready.try_recv().is_ok() {}
            let _ = awake.send(if on { Msg::Resumed } else { Msg::Sleeping });
            if !on {
                // Windows waits for this. What the app does before a sleep is done by then.
                std::thread::sleep(BEFORE_SLEEP);
                let _ = ready.recv_timeout(DOOR_LIMIT);
            }
        });
        let from_door = to.clone();
        let player = player_worker(to.clone());
        if desktop::has_admin_rights() {
            let _ = to.send(Msg::Note("started with administrator rights, which it does not need".into()));
        }
        let letting_go = Arc::new(AtomicBool::new(false));
        let line = line_worker(to.clone());
        Windows {
            sound: sound_worker(to.clone(), line.clone(), letting_go.clone()),
            search: search_worker(to.clone()),
            line,
            door: door::worker(dir.into(), letting_go.clone(), ready, move |text| drop(from_door.send(Msg::Note(text)))),
            letting_go,
            player,
            to,
            paired: Vec::new(),
            scan: None,
            phone: None,
            sound_watch: None,
            radio: None,
        }
    }

    /// Right after the start of Windows this can fail, so it is tried again with every look.
    fn watch_sound(&mut self) {
        if self.sound_watch.is_some() {
            return;
        }
        let (sound, output) = (self.to.clone(), self.to.clone());
        match audio::Watch::start(move || drop(sound.send(Msg::SoundChanged)), move || drop(output.send(Msg::OutputChanged))) {
            Ok(w) => self.sound_watch = Some(w),
            Err(e) => drop(self.to.send(Msg::Note(format!("the sound watch did not start: {e}")))),
        }
    }

    fn containers(&self) -> Vec<GUID> {
        self.paired.iter().filter_map(|p| p.container).collect()
    }

    fn find(&self, id_: &str) -> Option<Paired> {
        self.paired.iter().find(|p| id(p) == id_).cloned()
    }
}

/// Windows' answer to a cut where there is no link: `ERROR_DEVICE_NOT_CONNECTED`.
const NO_LINK: windows_core::HRESULT = windows_core::HRESULT(0x8007_048F_u32 as i32);

fn cut(p: &Paired, to: &Sender<Msg>, line: &Sender<Line>) {
    let t = Instant::now();
    let done = link::drop_link(p.address);
    if done.as_ref().map_or_else(|e| e.code() == NO_LINK, |()| true) {
        let _ = line.send(Line::Cut(p.address));
    }
    let said = done.map_or_else(|e| e.code().to_string(), |()| "ok".into());
    let _ = to.send(Msg::Note(format!("link cut: {said}, took {} ms", t.elapsed().as_millis())));
}

/// Windows' sound driver, asked to connect or to let go.
struct Driver(Request);

impl drivers::Sound for Driver {
    type Of = GUID;
    type Answer = audio::Answer;
    type Error = windows_core::Error;
    fn find(&self, of: GUID) -> windows_core::Result<Vec<String>> {
        audio::drivers(of)
    }
    fn send(&self, to: &[String]) -> windows_core::Result<Vec<audio::Answer>> {
        audio::request_to(to, self.0)
    }
    fn is_ok(answer: &audio::Answer) -> bool {
        answer.result.is_ok()
    }
}

type Drivers = drivers::Drivers<GUID>;

/// Only looks, asks for nothing.
const LOOK: Driver = Driver(Request::Connect);

fn say_parts(d: &Drivers, to: &Sender<Msg>) {
    let _ = to.send(Msg::Note(format!("the sound driver: {}", if d.is_whole() { "music and calls" } else { "only half of it is there" })));
}

fn ask(d: &mut Drivers, p: &Paired, what: Request, to: &Sender<Msg>) {
    let t = Instant::now();
    let note = |text: String| drop(to.send(Msg::Note(text)));
    let Some(container) = p.container else {
        return note(format!("{what:?}: the device has no container id"));
    };
    match d.ask(&Driver(what), container) {
        Err(e) => note(format!("{what:?} failed: {e}")),
        Ok(answers) => {
            let one = |a: &audio::Answer| {
                let said = a.result.as_ref().map_or_else(|e| e.code().to_string(), |()| "ok".into());
                format!("{} {said} in {} ms", if a.is_music() { "music" } else { "calls" }, a.took.as_millis())
            };
            let said: Vec<_> = answers.iter().map(one).collect();
            note(format!("{DRIVER}{}; {} ms in all", said.join(", "), t.elapsed().as_millis()));
        }
    }
    // The endpoint watch normally reports the result; this covers a missed signal.
    let _ = to.send(Msg::SoundChanged);
}

fn sound_worker(to: Sender<Msg>, line: Sender<Line>, letting_go: Arc<AtomicBool>) -> Sender<Sound> {
    let (tx, rx) = channel::<Sound>();
    std::thread::spawn(move || {
        bud_win::init_thread();
        let mut drivers = Drivers::default();
        for job in rx {
            match job {
                Sound::Prepare(p) => {
                    if let Some(c) = p.container {
                        let _ = drivers.look(&LOOK, c);
                        say_parts(&drivers, &to);
                    }
                }
                Sound::Complete => {
                    if let Some(c) = drivers.of().filter(|_| !drivers.is_whole())
                        && !drivers.complete(&LOOK, c).is_empty()
                    {
                        say_parts(&drivers, &to);
                    }
                }
                Sound::Connect(p) => {
                    // The request itself first: nearly always the output is there.
                    ask(&mut drivers, &p, Request::Connect, &to);
                    if repair(&p, &to) {
                        drivers.forget();
                        ask(&mut drivers, &p, Request::Connect, &to);
                    }
                }
                // The pause, which takes 43 ms at most, and the driver at once. The sound takes over
                // 100 ms to leave the output, so the pause is in time. Only the cut waits for both.
                Sound::HandBack { pair, clicked, paused } => {
                    letting_go.store(true, Ordering::SeqCst);
                    let (asked, answered) = channel::<()>();
                    let (p, tell, mut known) = (pair.clone(), to.clone(), drivers.clone());
                    // Apart, for it can hang for 10 s, and a new request to connect must not wait.
                    std::thread::spawn(move || {
                        bud_win::init_thread();
                        ask(&mut known, &p, Request::Disconnect, &tell);
                        let _ = asked.send(());
                    });
                    let left = |limit: Duration| (clicked + limit).saturating_duration_since(Instant::now());
                    let done = answered.recv_timeout(left(Duration::from_millis(letting_go::LIMIT))).is_ok();
                    let _ = paused.recv_timeout(left(PAUSE_LIMIT));
                    if done {
                        let gone = || pair.container.is_none_or(|c| audio::output(c).is_ok_and(|o| o != Output::Active));
                        let silent = loop {
                            if gone() {
                                break true;
                            }
                            let rest = left(Duration::from_millis(letting_go::SILENT));
                            if rest.is_zero() {
                                break false;
                            }
                            std::thread::sleep(rest.min(Duration::from_millis(10)));
                        };
                        let after = clicked.elapsed().as_millis();
                        let _ = to.send(Msg::Note(format!("the sound is {} after {after} ms, now the link", if silent { "gone" } else { "still there" })));
                    } else {
                        let _ = to.send(Msg::Note("the sound driver has not answered yet, the link is cut all the same".into()));
                    }
                    cut(&pair, &to, &line);
                    letting_go.store(false, Ordering::SeqCst);
                }
            }
        }
    });
    tx
}

/// The pair whose link is watched.
struct Near {
    address: u64,
    container: Option<GUID>,
    /// Windows' own messages. Missing if it does not want to send any.
    events: Option<Arc<Link>>,
    link: LinkState,
    /// The two answers differ since then. `None` in it: the log knows.
    differs: Option<Option<Instant>>,
    /// The driver gave no answer once: the log knows.
    mute: bool,
    /// Music and microphone, as last seen: for the log.
    parts: [bool; 2],
    looked: Option<Instant>,
    cut: Option<Instant>,
}

impl Near {
    fn new(p: &Paired, told: Sender<Line>, note: &impl Fn(String)) -> Self {
        let address = p.address;
        let events = Link::watch(address, move |up| drop(told.send(Line::Told(address, up))));
        let events = events.map_err(|e| note(format!("Windows sends no messages about the link: {e}"))).ok().map(Arc::new);
        let mut link = LinkState::default();
        if let Some(l) = &events {
            link.told(l.is_up());
        }
        Near { address, container: p.container, events, link, differs: None, mute: false, parts: [false; 2], looked: None, cut: None }
    }

    /// The link, if that is news.
    fn look(&mut self, note: &impl Fn(String)) -> Option<bool> {
        let news = match link::is_linked(self.address) {
            Ok(up) => self.link.asked(up),
            Err(e) => {
                if !std::mem::replace(&mut self.mute, true) {
                    note(format!("the driver does not say whether there is a link: {e}"));
                }
                None
            }
        };
        let news = match self.cut {
            Some(t) if t.elapsed() >= CUT_BY_THEN => {
                self.cut = None;
                let up = self.link.is_up();
                if up {
                    note("the link is cut, though Windows calls it up".into());
                    self.link.cut();
                }
                up.then_some(false).or(news)
            }
            _ => news,
        };
        if !self.link.contradicts() {
            self.differs = None;
        } else if self.differs.get_or_insert(Some(Instant::now())).is_some_and(|t| t.elapsed() > LINK_DIFFERS) {
            self.differs = Some(None);
            note(format!("Windows sends no message about the link, and its driver says: {}", if self.link.is_up() { "up" } else { "down" }));
        }
        news
    }

    /// For the log of a slow connection: which part came when.
    fn look_at_the_parts(&mut self, note: &impl Fn(String)) {
        let Some(c) = self.container.filter(|_| self.looked.is_none_or(|t| t.elapsed() >= PARTS_LOOK)) else { return };
        if !self.link.is_up() && self.parts == [false; 2] {
            return;
        }
        self.looked = Some(Instant::now());
        let there = |o: windows_core::Result<Output>| o.is_ok_and(|o| o == Output::Active);
        let now = [there(audio::output(c)), there(audio::microphone(c))];
        for (i, name) in ["music", "microphone"].into_iter().enumerate() {
            if std::mem::replace(&mut self.parts[i], now[i]) != now[i] {
                note(format!("the pair's {name} is {}", if now[i] { "there" } else { "gone" }));
            }
        }
    }
}

fn line_worker(to: Sender<Msg>) -> Sender<Line> {
    let (tx, rx) = channel::<Line>();
    let told = tx.clone();
    std::thread::spawn(move || {
        bud_win::init_thread();
        let note = |text: String| drop(to.send(Msg::Note(text)));
        let mut near: Option<Near> = None;
        let mut watch: Option<Instant> = None;
        let warming = Arc::new(AtomicBool::new(false));
        loop {
            let job = match watch.map(|since| if since.elapsed() < LINK_SOON { LINK_LOOK } else { LINK_LOOK_LATER }) {
                None => match rx.recv() {
                    Ok(job) => Some(job),
                    Err(_) => return,
                },
                Some(rest) => match rx.recv_timeout(rest) {
                    Ok(job) => Some(job),
                    Err(RecvTimeoutError::Timeout) => None,
                    Err(RecvTimeoutError::Disconnected) => return,
                },
            };
            let follow = matches!(job, Some(Line::Follow(_)));
            let mut news = None;
            match job {
                Some(Line::Follow(p)) => match near.as_mut().filter(|n| n.address == p.address) {
                    None => {
                        // The old one first, or its last message could come after this.
                        drop(near.take());
                        near = Some(Near::new(&p, told.clone(), &note));
                    }
                    Some(n) => {
                        n.container = p.container;
                        if let Some(l) = &n.events {
                            n.link.told(l.is_up());
                        }
                    }
                },
                Some(Line::Told(address, up)) => {
                    if let Some(n) = near.as_mut().filter(|n| n.address == address) {
                        news = n.link.told(up);
                        // Up anew after the cut.
                        n.cut = n.cut.filter(|_| !up);
                    }
                }
                Some(Line::Cut(address)) => {
                    if let Some(n) = near.as_mut().filter(|n| n.address == address) {
                        n.cut = Some(Instant::now());
                    }
                }
                Some(Line::Watch(on)) => watch = on.then(Instant::now),
                Some(Line::Warm) => {
                    if let Some(l) = near.as_ref().and_then(|n| n.events.clone())
                        && !warming.swap(true, Ordering::SeqCst)
                    {
                        // Apart, for it takes up to 8 s, and the link is to be looked at meanwhile.
                        let (to, warming) = (to.clone(), warming.clone());
                        std::thread::spawn(move || {
                            bud_win::init_thread();
                            let t = Instant::now();
                            let said = l.warm().map_or_else(|e| e.to_string(), |()| "ok".into());
                            let _ = to.send(Msg::Note(format!("link prepared: {said}, took {} ms", t.elapsed().as_millis())));
                            warming.store(false, Ordering::SeqCst);
                        });
                    }
                }
                None => {}
            }
            let Some(n) = near.as_mut() else { continue };
            news = n.look(&note).or(news);
            // After a sleep the app wants to hear it again.
            if let Some(up) = news.or(follow.then_some(n.link.is_up())) {
                let _ = to.send(Msg::Link(up));
            }
            if watch.is_some() {
                n.look_at_the_parts(&note);
            }
        }
    });
    tx
}

fn player_worker(to: Sender<Msg>) -> Sender<Player> {
    let (tx, rx) = channel::<Player>();
    let signal = tx.clone();
    std::thread::spawn(move || {
        bud_win::init_thread();
        let origin = Instant::now();
        let now = || origin.elapsed().as_millis() as Millis;
        let note = |text: String| drop(to.send(Msg::Note(text)));
        // When Windows does not say, assume yes: pausing is what the user expects.
        let to_the_buds = |on: &[GUID]| on.iter().any(|c| audio::is_output(*c).unwrap_or(true));
        let look = |outlet: &mut Outlet, on: &[GUID]| {
            let there = on.iter().any(|c| audio::output(*c).is_ok_and(|o| o == Output::Active));
            let heard_there = to_the_buds(on);
            outlet.looked(now(), heard_there, there);
            there && !heard_there
        };
        // As of the last change of the output. Asked again if there never was one.
        let mut outlet = Outlet::default();
        let mut elsewhere = false;
        let mut tell_where = |on: bool| {
            if std::mem::replace(&mut elsewhere, on) != on {
                let _ = to.send(Msg::Elsewhere(on));
            }
        };
        let mut media = Media::default();
        if let Err(e) = media.prepare() {
            note(format!("media control is not ready yet: {e}"));
        }
        let watch_players = || {
            let signal = signal.clone();
            media::Watch::start(move || drop(signal.send(Player::Changed)))
        };
        let mut watch = watch_players();
        if let Err(e) = &watch {
            note(format!("what plays cannot be watched: {e}"));
        }
        let mut playing = None;
        if let Some(on) = plays_now(&mut watch, &mut playing) {
            let _ = to.send(Msg::Playing(on));
        }
        let mut watched: Option<Vec<GUID>> = None;
        let (mut usage, mut volume, mut next) = (None, None, Instant::now());
        // A player that said yes to a pause: did it stop?
        let (mut insist, mut look_at) = (None::<Insist>, Instant::now());
        loop {
            let due = [watched.as_ref().map(|_| next), insist.map(|_| look_at)].into_iter().flatten().min();
            // A request that comes during a look waits for its end, a few milliseconds.
            let job = match due {
                None => rx.recv().ok(),
                Some(due) => match rx.recv_timeout(due.saturating_duration_since(Instant::now())) {
                    Err(RecvTimeoutError::Timeout) => {
                        if let Some(i) = insist.as_mut().filter(|_| Instant::now() >= look_at) {
                            let after = if media.plays_on() { i.still_plays(now()) } else { After::Stopped };
                            match after {
                                After::Wait => {}
                                After::Ask => {
                                    note("the player said yes to the pause and plays on, asked again".into());
                                    media.pause_again();
                                }
                                After::Stop => note(format!("it plays on, told to stop: {:?}", media.stop())),
                                After::Stopped if i.asked() == 0 => {}
                                After::Stopped => note(format!("it stopped after {} more requests", i.asked())),
                                After::GiveUp => note("it plays on all the same, given up".into()),
                            }
                            if matches!(after, After::Stopped | After::GiveUp) {
                                insist = None;
                            }
                            look_at = Instant::now() + Duration::from_millis(Insist::LOOK_EVERY);
                        }
                        if let Some(on) = watched.as_ref().filter(|_| Instant::now() >= next) {
                            let now = audio::usage(on).ok();
                            if usage.replace(now) != Some(now) {
                                let _ = to.send(Msg::Usage(now));
                            }
                            // For the log only: does a new volume make the pair speak up?
                            let loud = audio::volume().ok();
                            if let Some(v) = loud.filter(|_| std::mem::replace(&mut volume, loud) != loud) {
                                note(format!("the volume is {v} %"));
                            }
                            next = Instant::now() + USAGE_EVERY;
                        }
                        continue;
                    }
                    other => other.ok(),
                },
            };
            let Some(job) = job else { break };
            let t = Instant::now();
            // Going on, or another pause: the last one is over.
            if matches!(job, Player::Pause { .. } | Player::Resume(_)) {
                insist = None;
            }
            let said = match job {
                Player::Usage(on) => {
                    (watched, usage, next) = (on, None, t);
                    continue;
                }
                Player::Look(on) => {
                    tell_where(look(&mut outlet, &on));
                    // Right after the start of Windows this can fail the first time.
                    if watch.is_err() {
                        watch = watch_players();
                        let _ = signal.send(Player::Changed);
                    }
                    continue;
                }
                Player::Changed => {
                    if let Some(on) = plays_now(&mut watch, &mut playing) {
                        let _ = to.send(Msg::Playing(on));
                    }
                    continue;
                }
                Player::Pause { on, lost, done } => {
                    if !outlet.is_known() {
                        tell_where(look(&mut outlet, &on));
                    }
                    // Taking a bud out must not stop what plays on other speakers.
                    if outlet.may_pause(now(), lost) {
                        let said = media.pause();
                        if let Some(done) = done {
                            let _ = done.send(());
                        }
                        (insist, look_at) = (Some(Insist::new(now())), t + Duration::from_millis(Insist::LOOK_EVERY));
                        format!("paused {said:?}")
                    } else {
                        "not paused: the sound plays elsewhere".into()
                    }
                }
                Player::Resume(on) if media.has_paused() => {
                    while !to_the_buds(&on) && t.elapsed() < OUTPUT_LIMIT {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    if to_the_buds(&on) {
                        format!("output there after {} ms, resumed {:?}", t.elapsed().as_millis(), media.resume())
                    } else {
                        // Windows kept it on other speakers. Nobody wants it aloud.
                        media.forget();
                        "not resumed: the sound goes elsewhere".into()
                    }
                }
                Player::Resume(_) => "nothing to resume".into(),
            };
            note(format!("{said}, took {} ms", t.elapsed().as_millis()));
            // For the next time, now that nobody waits.
            let _ = media.prepare();
        }
    });
    tx
}

/// Whether anything plays, if that changed.
fn plays_now(watch: &mut windows_core::Result<media::Watch>, known: &mut Option<bool>) -> Option<bool> {
    let now = watch.as_mut().ok()?.look().ok()?;
    (known.replace(now) != Some(now)).then_some(now)
}

impl System for Windows {
    fn bluetooth(&mut self) -> Bluetooth {
        if self.radio.is_none() {
            let to = self.to.clone();
            let changed = move |on| drop(to.send(Msg::Bluetooth(if on { Bluetooth::On } else { Bluetooth::Off })));
            self.radio = radio::Watch::start(changed).ok().flatten();
        }
        match radio::is_on() {
            Ok(Some(true)) => Bluetooth::On,
            Ok(Some(false)) => Bluetooth::Off,
            Ok(None) => Bluetooth::Missing,
            // Asking can fail while the PC starts. Assume on: the scan will tell.
            Err(_) => Bluetooth::On,
        }
    }

    fn devices(&mut self) -> Result<Vec<Device>, String> {
        self.watch_sound();
        self.paired = paired::list().map_err(|e| e.to_string())?.into_iter().filter(Paired::is_airpods).collect();
        Ok(self
            .paired
            .iter()
            .map(|p| Device {
                id: id(p),
                name: p.name.clone(),
                model: p.product.filter(|_| p.is_apple()).map(|(_, model)| model),
                audio: audio_of(p),
            })
            .collect())
    }

    fn audio(&mut self, id: &str) -> Option<Audio> {
        let p = self.find(id)?;
        match audio::output(p.container?) {
            Ok(Output::Active) => Some(Audio::Connected),
            Ok(Output::Away) => Some(Audio::Disconnected),
            _ => None,
        }
    }

    fn follow(&mut self, id: &str) {
        if let Some(p) = self.find(id) {
            let _ = self.sound.send(Sound::Prepare(p.clone()));
            let _ = self.line.send(Line::Follow(p));
            self.output_changed();
        }
    }

    fn watch_link(&mut self, on: bool) {
        let _ = self.line.send(Line::Watch(on));
    }

    fn output_changed(&mut self) {
        let _ = self.player.send(Player::Look(self.containers()));
        let _ = self.sound.send(Sound::Complete);
    }

    fn watch_usage(&mut self, on: bool) {
        let _ = self.player.send(Player::Usage(on.then(|| self.containers())));
    }

    fn watch_phone(&mut self, on: bool) {
        self.phone = None;
        if !on {
            return;
        }
        let (to, phones, origin) = (self.to.clone(), Mutex::new((Phones::default(), Heard::default())), Instant::now());
        let heard = move |h: ble::Heard| {
            let now = origin.elapsed().as_millis() as Millis;
            let Ok(mut p) = phones.lock() else { return };
            if let Some(says) = p.0.observe(now, h.address, h.rssi, &h.data) {
                let _ = to.send(Msg::PhoneInUse(says));
            }
            if let Some(line) = p.1.count(now, h.rssi, &h.data) {
                let _ = to.send(Msg::Note(line));
            }
        };
        match Watcher::start(Filter::AllApple, ble::Pace::Fast, true, heard, |_| ()) {
            Ok(w) => self.phone = Some(w),
            Err(e) => drop(self.to.send(Msg::Note(format!("the iPhone is not listened for: {e}")))),
        }
    }

    fn listen_closely(&mut self, on: bool) {
        let _ = self.search.send(on);
    }

    fn listen(&mut self, number: u32) -> Result<String, String> {
        self.scan = None;
        let (heard, stopped) = (self.to.clone(), self.to.clone());
        let watcher = Watcher::start(
            Filter::AirPodsOnly,
            ble::Pace::Fast,
            true,
            move |h| drop(heard.send(Msg::Heard { at: Instant::now(), held: h.held, address: h.address, rssi: h.rssi, data: h.data })),
            move |e| drop(stopped.send(Msg::ScanStopped(number, format!("{e:?}")))),
        )
        .map_err(|e| e.to_string())?;
        let how = watcher.how.clone();
        self.scan = Some(watcher);
        Ok(how)
    }

    fn stop_listening(&mut self) {
        self.scan = None;
    }

    fn start(&mut self, what: Do) {
        match what.clone() {
            Do::Connect(id) => {
                if let Some(p) = self.find(&id) {
                    let _ = self.sound.send(Sound::Connect(p));
                }
            }
            Do::HandBack(id) => {
                if let Some(pair) = self.find(&id) {
                    let (done, paused) = channel();
                    self.letting_go.store(true, Ordering::SeqCst);
                    let _ = self.player.send(Player::Pause { on: self.containers(), lost: false, done: Some(done) });
                    let _ = self.sound.send(Sound::HandBack { pair, clicked: Instant::now(), paused });
                }
            }
            Do::PassOn(id) => {
                if let Some(pair) = self.find(&id) {
                    // Nobody is on the other end: nothing to wait for.
                    let (_, paused) = channel();
                    self.letting_go.store(true, Ordering::SeqCst);
                    let _ = self.sound.send(Sound::HandBack { pair, clicked: Instant::now(), paused });
                }
            }
            // Not before the driver is done: the hand back does it then.
            Do::DropLink(_) if self.letting_go.load(Ordering::SeqCst) => {}
            // Not behind the sound worker, which can be busy.
            Do::DropLink(id) => {
                if let Some(p) = self.find(&id) {
                    let (to, line) = (self.to.clone(), self.line.clone());
                    std::thread::spawn(move || cut(&p, &to, &line));
                }
            }
            Do::Warm(_) => drop(self.line.send(Line::Warm)),
            Do::Door { open } => drop(self.door.send(if open { door::Order::Open } else { door::Order::Shut })),
            Do::RadioOff => drop(self.door.send(door::Order::RadioOff)),
            Do::Pause | Do::PauseLost => {
                let lost = matches!(what, Do::PauseLost);
                let _ = self.player.send(Player::Pause { on: self.containers(), lost, done: None });
            }
            Do::Resume => drop(self.player.send(Player::Resume(self.containers()))),
        }
    }

    fn before_sleep(&mut self) {
        let _ = self.door.send(door::Order::Tell);
    }

    fn when_let_go(&mut self, done: Sender<()>) {
        let letting_go = self.letting_go.clone();
        std::thread::spawn(move || {
            door::when_let_go(&letting_go);
            let _ = done.send(());
        });
    }

    /// If Windows does not say, as before 0.5.7: the case and the laptop's lid must work.
    fn is_laptop(&mut self) -> bool {
        power::is_laptop().unwrap_or(true)
    }

    fn starts_with_windows(&mut self) -> bool {
        desktop::starts_with_windows(crate::NAME)
    }

    fn set_start_with_windows(&mut self, on: bool) -> Result<(), String> {
        desktop::set_start_with_windows(crate::NAME, on).map_err(|e| e.to_string())
    }

    fn taskbar_is_light(&mut self) -> bool {
        desktop::taskbar_is_light()
    }

    fn hands_rest_for(&mut self) -> Option<Millis> {
        desktop::hands_rest_for().map(Millis::from)
    }

    fn do_not_interrupt(&mut self) -> bool {
        desktop::do_not_interrupt()
    }

    fn open_bluetooth_settings(&mut self) {
        desktop::open_bluetooth_settings();
    }
}
