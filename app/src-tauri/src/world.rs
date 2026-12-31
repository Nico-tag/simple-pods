//! A laptop, a pair of AirPods and an iPhone that misbehave, under a clock the test moves.
//! The app's real loop and engine run inside; only Windows and the radio are imaginary.
//!
//! How the pair broadcasts is taken from the laptop logs (laptop test 1), and whom it
//! goes to after the laptop had it from the log of 0.5.0 (laptop test 3; times like
//! "1493 s" are seconds since the start of 0.5.0 in it). What is assumed rather than seen says so.

use crate::host::{Host, Msg, Options, Screen, Tray};
use crate::system::{Bluetooth, Device, Do, System};
use crate::view::View;
use crate::windows::{Kind, Pane, Said};
use bud_core::Millis;
use bud_core::engine::{Audio, Command, Phase};
use bud_core::player::{After, Insist, Outlet, letting_go};
use bud_core::sim::Frame;
use bud_core::turns::{Says, Usage};
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;
use std::time::Instant;

mod fifth;
mod fourth;
mod others;
mod second;
mod sixth;
mod seventh;
mod eighth;
mod eleventh;
mod twelfth;
mod ninth;
mod tenth;
mod third;
mod trouble;
mod turns;

const ID: &str = "pair";
const SECOND: &str = "second";
const STEP: Millis = 10;
/// Shut in the case, the pair keeps its link for 4.0 to 6.4 s, and in that time the iPhone can
/// still take it (304 s: 2.4 s after the lid closed).
const AWAKE_SHUT: Millis = 4_000;
/// The iPhone took them once in the closed case, 2.3 s after the lid. Four times it did not.
const TAKEN_SHUT: Millis = 2_400;
/// Opened again this soon, they call nobody and nobody comes for them, whoever had them (shut for 10
/// to 13 s: three times of three in 0.5.1, once in 0.5.0). Where the limit is, nobody knows.
const SHORT_NAP: Millis = 20_000;
/// So long after the lid closed the laptop could still pull the pair out (1495 s: after 8.6 s).
const PULLED_OUT: Millis = 10_000;
/// Opened, whoever had them last gets them after 1 to 2 s (340, 419, 1065, 1819 s).
const CALLS_AFTER: Millis = 1_300;
/// Let go sooner than this after they came to the laptop, the iPhone does not take them. In the logs of
/// all versions 14.5 s and more were always enough, under 11.8 s never, in between both was seen
/// (laptop test 5). That is what happened. Why, nobody knows.
const STAY_NEEDED: Millis = 14_500;
/// Shut in the case after the laptop had them, they call it this long after the lid (2.5 to 3.3 s,
/// 3 times in the log of 0.5.2). In other runs the iPhone had them at that moment.
const CALLS_FROM_CASE: Millis = 3_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Case,
    Ear,
    Hand,
}
use Place::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Has {
    Nobody,
    Laptop,
    Iphone,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Iphone {
    Quiet,
    Music,
    Ringing,
    Call,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Output {
    Buds,
    Speakers,
    /// Another headset, or speakers the user chose himself.
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
}

/// How this pair and this laptop misbehave.
#[derive(Clone, Debug)]
pub struct Faults {
    pub model: u16,
    /// Whose moves between ear and hand the other, speaking bud does not tell while music plays. Up
    /// to 0.2.0 the right one spoke and the left one was the silent one, in 0.5.0 the other way
    /// round: it is the role, not the side.
    pub untold: [bool; 2],
    /// Out of the ear for so long, the speaking bud leaves the word to the worn one. In 0.5.0 it
    /// kept it when it was out for 2 to 5.5 s (five times), and lost it within 11.8 s (once).
    pub hands_over_after: Millis,
    /// So long it goes on saying the old thing (over a minute: d4rken-org/capod#750).
    pub stale_for: Millis,
    /// A bud in the hand broadcasts too, and is wrong about the worn one (AirPodsDesktop#4).
    pub speaks_in_hand: bool,
    /// Percent of the broadcasts that are not heard.
    pub lost: u32,
    /// Worn, they speak about once in this time.
    pub worn_gap: Millis,
    /// The driver accepts so many requests and then nothing happens (seen once in ten).
    pub refused: u8,
    /// The player says yes to so many requests to pause, and plays on (4 of 13 in the log of 0.5.0).
    pub plays_on: u8,
    /// It never does what a request to pause says (16:31 and 16:43 in the log of 0.5.2). That it obeys
    /// a request to stop is taken from Chromium's source, not from the laptop.
    pub deaf_to_pause: bool,
    /// So often Windows takes the pair back by itself, one second after letting go (assumed).
    pub comes_back: u8,
    /// Calling the pair until the link is up.
    pub paging: Millis,
    /// From the link to the sound. 0.6 to 2 s up to 0.5.4; in the test of 0.5.7, from the first sleep on
    /// until Bluetooth was switched off and on, 20.7 to 20.9 s, whatever the app asked meanwhile.
    pub sound_after_link: Millis,
    /// Windows sends no message when a link comes or goes, as in the whole log of 0.5.7.
    pub no_link_news: bool,
    /// Windows tells of a link so long after the pair spoke of it (10 ms at 16:21:57.012; more is
    /// assumed).
    pub link_told_after: Millis,
    /// The sound driver answers a request to let go after this. If the link is cut before, it hangs
    /// for 10 s, and the iPhone gets the pair late (7 of 27 in the log of 0.5.1).
    pub driver: Millis,
    /// The iPhone picks the pair up so long after it was let go. `None`: it does not.
    pub iphone_takes: Option<Millis>,
    /// So often it does not, for no reason that the logs tell.
    pub iphone_misses: u8,
    /// Shut in the case, the pair calls the laptop. If that does not answer, it goes to the iPhone
    /// (assumed: with the laptop far away it did).
    pub calls_from_case: bool,
    /// Windows refuses to take no calls. On the laptop it did, 29 times of 29 (0.5.4).
    pub door_stuck: bool,
    /// Windows does not let the app switch Bluetooth off (not known).
    pub radio_refused: bool,
    /// Nobody takes them any more after a hand back, until they were shut in their case (01:52 to 02:18).
    pub stuck: bool,
    /// Opened after a sleep in the case, the pair calls the laptop if that had it last. Seen 3 times
    /// of 4. If not, nobody has it.
    pub comes_to_laptop: bool,
    /// After a short nap it calls the laptop as well, so long after the opening, and brings no
    /// sound (26 s and 4 s after opening in the log of 0.5.1).
    pub calls_late: Option<Millis>,
    pub clock_stops_in_sleep: bool,
    /// Windows says that it goes to sleep, a moment before.
    pub says_asleep: bool,
    /// The first the app hears after a sleep is a message, and not its own clock.
    pub wakes_to_a_message: bool,
    /// After waking, Windows says so only after this long, or not at all.
    pub says_awake_after: Option<Millis>,
    /// Bluetooth is there again after a sleep, and so long after that Windows calls the pair by itself, with
    /// the sound. 8 and 9 s in the log of 0.5.7 (21:43:35), and seen in the test of 0.5.8.
    pub calls_on_waking: Option<Millis>,
    /// Only after Bluetooth was off and on. Seen five times that way, and not once in 52 s without it
    /// (laptop test 9).
    pub calls_after_radio_only: bool,
    /// The laptop only rests (Modern Standby): link and sound are still there afterwards (assumed).
    pub stays_connected_asleep: bool,
    /// It has no lid.
    pub desktop: bool,
}

impl Default for Faults {
    fn default() -> Self {
        Faults {
            model: 0x2027,
            untold: [true, true],
            hands_over_after: 10_000,
            stale_for: 70_000,
            speaks_in_hand: false,
            lost: 0,
            worn_gap: 800,
            refused: 0,
            plays_on: 0,
            deaf_to_pause: false,
            comes_back: 0,
            paging: 1_000,
            sound_after_link: 300,
            no_link_news: false,
            link_told_after: 0,
            driver: 35,
            iphone_takes: Some(2_400),
            iphone_misses: 0,
            calls_from_case: false,
            door_stuck: true,
            radio_refused: false,
            stuck: false,
            comes_to_laptop: true,
            calls_late: None,
            clock_stops_in_sleep: false,
            says_asleep: false,
            wakes_to_a_message: false,
            says_awake_after: Some(300),
            calls_on_waking: None,
            calls_after_radio_only: false,
            stays_connected_asleep: false,
            desktop: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Ev {
    Connect,
    LinkUp,
    Sound,
    LetGo,
    Cut,
    Warm,
    Paused,
    /// The app looks whether the player stopped.
    Look,
    Resumed,
    IphoneTakes,
    /// The case was opened, and the pair calls the laptop. Nobody asked for it.
    ComesByItself,
    /// The same, but only the link.
    CallsLate,
    /// From the closed case.
    CallsFromCase,
    WindowsTakesBack,
    LinkTold,
    /// The laptop notices that the pair is out of reach.
    LinkLost,
    SayAwake,
    /// The app switches Bluetooth.
    RadioOff,
    RadioOn,
}

pub struct World {
    pub now: Millis,
    pub faults: Faults,
    pub buds: [Place; 2],
    pub battery: [Option<u8>; 2],
    pub lid_open: bool,
    closed_at: Millis,
    lid_count: [u8; 2],
    /// The bud with the microphone. Out of the case only this one broadcasts.
    speaker: usize,
    /// What it says about the other one, and since when that is old.
    told: bool,
    old_since: Option<Millis>,
    hands_over_at: Option<Millis>,
    next_frame: [Millis; 2],
    once: [bool; 2],
    /// A bud was last in an ear at this time.
    worn_at: Millis,
    /// And this was the bud.
    worn_last: usize,
    pub here: bool,
    pub iphone: Iphone,
    pub holder: Has,
    /// Who had them before nobody had them.
    last: Has,
    /// The laptop has had them since then.
    came_at: Millis,
    /// Windows takes calls from Bluetooth devices.
    pub answers: bool,
    /// The sound was released before the link went. Without that, once, nobody took them (1669 s).
    goodbye: bool,
    /// Asleep in the closed case since the lid was last open.
    slept: bool,
    /// So often. Assumed: they wake up with new addresses. That explains why no card came at 1063
    /// and 1819 s.
    naps: u64,
    /// One was taken out of the case, and until then the other one still says "both in the case".
    both_until: Millis,
    pub link: bool,
    link_since: Millis,
    link_falls: Option<Millis>,
    pub sound: bool,
    calling: bool,
    /// Nobody asked for this connection: Windows made it.
    windows_idea: bool,
    /// Nor for this one: the pair called. What plays on the speakers belongs there.
    pairs_idea: bool,
    pub radio_on: bool,
    /// Switched off by the app, now or once.
    off_by_app: bool,
    pub was_off: bool,
    pub paired: bool,
    /// Paired again, Windows gives the pair a new container.
    container: u32,
    /// A second pair is paired. Nobody uses it.
    pub second_pair: bool,
    asleep: bool,
    scanning: bool,
    /// Windows searches for devices as well.
    searches: bool,
    pub tells_old_end: bool,
    /// When the app started to listen, or started again.
    pub scans: Vec<Millis>,
    pub output: Output,
    pub playing: bool,
    pressed_play: Millis,
    /// A message each time the app is done with one, from whatever part of Windows.
    chatter: bool,
    /// The app looks at the link by itself, as real.rs does, and saw this.
    looks_at_link: Option<bool>,
    /// The mouse or the keyboard was used last then. `None`: Windows does not say.
    hands: Option<Millis>,
    /// What plays was started, or went on, with the sound on the buds.
    on_buds: bool,
    /// A call in a program on the laptop. It has no media session.
    pub call_here: bool,
    /// The other side can be heard in it.
    pub they_talk: bool,
    /// He speaks a text. To Windows it is what a call is: one program with a microphone and a
    /// speaker open, 12 times out of 12 in the log of 0.5.1.
    pub dictates: bool,
    /// The program that takes the text gives a short sound until then.
    pub beeps_until: Millis,
    /// The pair came or went, and Windows moves the open microphone. For one look it seems closed
    /// (13:17:23 and 13:17:45 in the log of 0.5.1).
    moving_until: Millis,
    /// A player that Windows' media control does not know.
    pub other_player: bool,
    /// The app wants to know what the sound is used for, and was told this.
    watched: Option<Option<Usage>>,
    /// The containers it asked about: those that were paired then.
    watched_on: u32,
    /// The laptop hears what the iPhone says about itself (route D).
    pub hears_iphone: bool,
    /// He has the iPhone in his hand. The laptop hears that, if the app listens for it.
    pub phone_in_hand: bool,
    pub phone_locked: bool,
    listens_for_phone: bool,
    /// Something he started himself sounds from the speakers, for so long.
    pub aloud: Millis,
    /// What the app's player last saw, and what it was told of what plays.
    outlet: Outlet,
    insist: Option<Insist>,
    told_elsewhere: bool,
    told_playing: bool,
    // As media.rs does it.
    paused: bool,
    paused_at: Option<Millis>,
    later: Vec<(Millis, Ev)>,
    worker_free: Millis,
    /// The driver hangs because of this hand back.
    hung: bool,
    inbox: VecDeque<Msg>,
    rnd: u32,
    /// Everything the app asked the machine to do.
    pub asked: Vec<(Millis, Do)>,
    pub pauses: Vec<Millis>,
    pub resumes: Vec<Millis>,
    /// The app started music that did not go to a worn bud.
    pub unasked: Vec<Millis>,
    /// Music from the buds was heard from the laptop's speakers for so long.
    pub leaked: Millis,
    /// So often the sound fell out of the buds while they were playing.
    pub losses: u32,
    /// The laptop took the pair while the iPhone was in a call or ringing.
    pub taken_from_call: Vec<Millis>,
    /// Or while it played.
    pub taken_from_music: Vec<Millis>,
    /// The iPhone's state last changed at this time, or it got the pair.
    iphone_since: Millis,
}

impl World {
    fn new(faults: Faults) -> Self {
        World {
            now: 1,
            faults,
            buds: [Case; 2],
            battery: [Some(80); 2],
            lid_open: false,
            closed_at: 0,
            lid_count: [1, 5],
            speaker: 1,
            told: false,
            old_since: None,
            hands_over_at: None,
            next_frame: [0; 2],
            once: [false; 2],
            worn_at: 0,
            worn_last: 0,
            here: true,
            iphone: Iphone::Quiet,
            holder: Has::Nobody,
            last: Has::Iphone,
            came_at: 0,
            answers: true,
            goodbye: false,
            slept: false,
            naps: 0,
            both_until: 0,
            link: false,
            link_since: 0,
            link_falls: None,
            sound: false,
            calling: false,
            windows_idea: false,
            pairs_idea: false,
            radio_on: true,
            off_by_app: false,
            was_off: false,
            paired: true,
            container: 1,
            second_pair: false,
            asleep: false,
            scanning: false,
            searches: false,
            tells_old_end: false,
            scans: Vec::new(),
            output: Output::Speakers,
            playing: false,
            pressed_play: 0,
            chatter: false,
            looks_at_link: None,
            hands: Some(0),
            on_buds: false,
            call_here: false,
            they_talk: true,
            dictates: false,
            beeps_until: 0,
            moving_until: 0,
            other_player: false,
            watched: None,
            watched_on: 0,
            hears_iphone: false,
            phone_in_hand: false,
            phone_locked: false,
            listens_for_phone: false,
            aloud: 0,
            outlet: Outlet::default(),
            insist: None,
            told_elsewhere: false,
            told_playing: false,
            paused: false,
            paused_at: None,
            later: Vec::new(),
            worker_free: 0,
            hung: false,
            inbox: VecDeque::new(),
            rnd: 0x9E37_79B9,
            asked: Vec::new(),
            pauses: Vec::new(),
            resumes: Vec::new(),
            unasked: Vec::new(),
            losses: 0,
            leaked: 0,
            taken_from_call: Vec::new(),
            taken_from_music: Vec::new(),
            iphone_since: 0,
        }
    }

    fn note(&self, text: impl AsRef<str>) {
        eprintln!("[{:>7}] {}", self.now, text.as_ref());
    }

    fn random(&mut self, n: u32) -> u32 {
        self.rnd ^= self.rnd << 13;
        self.rnd ^= self.rnd >> 17;
        self.rnd ^= self.rnd << 5;
        self.rnd % n.max(1)
    }

    fn say(&mut self, m: Msg) {
        if !self.asleep {
            self.inbox.push_back(m);
        }
    }

    fn plan(&mut self, after: Millis, e: Ev) {
        self.later.push((self.now + after, e));
    }

    fn drop_plans(&mut self, which: &[Ev]) {
        self.later.retain(|(_, e)| !which.contains(e));
    }

    fn shut(&self) -> bool {
        !self.lid_open && self.buds == [Case; 2]
    }

    fn reachable(&self) -> bool {
        self.here && self.radio_on && !self.asleep && (!self.shut() || self.now < self.closed_at + PULLED_OUT)
    }

    // ---- the pair

    fn move_bud(&mut self, i: usize, to: Place) {
        if self.buds == [Case; 2] && to != Case {
            // Up to a second in the log.
            self.both_until = self.now + self.random(1_000) as Millis;
        }
        let from = std::mem::replace(&mut self.buds[i], to);
        let other = 1 - i;
        self.hands_over_at = None;
        if to == Hand && i == self.speaker && self.buds[other] == Ear && self.faults.hands_over_after > 0 {
            self.hands_over_at = Some(self.now + self.faults.hands_over_after);
        } else if to != Ear && i == self.speaker && self.buds[other] != Case {
            // The one that stays takes over, and knows. Seen on the laptop, both times.
            self.speaker = other;
            self.told = to == Ear;
            self.old_since = None;
        } else if to == Ear && i != self.speaker && self.buds[other] == Hand {
            // The microphone moves to the one that is worn.
            self.speaker = i;
            self.told = false;
            self.old_since = None;
        } else if i != self.speaker && from != to {
            if from == Case || to == Case || !self.faults.untold[i] {
                self.told = to == Ear;
                self.old_since = None;
            } else if self.link_state() == 5 {
                self.old_since = Some(self.now);
            } else {
                // Without music it takes a moment.
                self.old_since = Some((self.now + 2_000).saturating_sub(self.faults.stale_for));
            }
        }
        self.next_frame[self.speaker] = self.now + 40;
        self.next_frame[i] = self.now + 40;
        if self.buds == [Case; 2] || self.buds[other] == Case && to != Case {
            self.speaker = i;
            self.told = self.buds[1 - i] == Ear;
        }
    }

    fn speaks_once(&mut self, i: usize) {
        self.once[i] = true;
        self.next_frame[i] = self.now + 250;
    }

    /// Something made the pair look again: the speaking bud knows the truth now.
    fn refresh(&mut self) {
        self.told = self.buds[1 - self.speaker] == Ear;
        self.old_since = None;
        self.next_frame[self.speaker] = self.now + 60;
    }

    fn link_state(&self) -> u8 {
        match (self.holder, self.iphone) {
            (Has::Nobody, _) => 0,
            (Has::Laptop, _) if self.call_here && self.they_talk => 5,
            (Has::Laptop, _) => 4 + (self.playing && self.output == Output::Buds) as u8,
            (Has::Iphone, Iphone::Quiet) => 4,
            (Has::Iphone, Iphone::Music) => 5,
            (Has::Iphone, Iphone::Call) => 6,
            (Has::Iphone, Iphone::Ringing) => 7,
        }
    }

    fn broadcast(&mut self) {
        if self.old_since.is_some_and(|t| self.now >= t + self.faults.stale_for) {
            self.refresh();
        }
        if self.hands_over_at.is_some_and(|t| self.now >= t) {
            self.hands_over_at = None;
            self.speaker = 1 - self.speaker;
            self.told = false;
            self.next_frame[self.speaker] = self.now + 40;
        }
        for i in 0..2 {
            if self.now < self.next_frame[i] {
                continue;
            }
            let cased = self.buds[i] == Case;
            let in_hand = self.buds[i] == Hand && i != self.speaker;
            let once = std::mem::take(&mut self.once[i]);
            let speaks = match () {
                () if once => true,
                () if cased => self.lid_open || self.now < self.closed_at + 4_600,
                () if in_hand => self.faults.speaks_in_hand,
                () => i == self.speaker,
            };
            if !speaks {
                continue;
            }
            // Measured twice with the Lab: 5 or 6 of them in 10 s, and 29 while Windows searches.
            let gap = if cased { 200 } else { self.faults.worn_gap / if self.searches { 5 } else { 1 } };
            let wait = gap / 2 + self.random(gap as u32) as Millis;
            self.next_frame[i] = self.now + wait;
            if !self.here || !self.radio_on || self.asleep || !self.scanning || self.random(100) < self.faults.lost {
                continue;
            }
            let own = self.buds[i] == Ear;
            let other = match () {
                () if in_hand => false,
                () if i != self.speaker || cased => self.buds[1 - i] == Ear,
                () => self.told,
            };
            let left = i == 0;
            let both = self.buds == [Case; 2] || cased && self.now < self.both_until;
            let other = other && !both;
            let f = Frame {
                left_primary: left,
                this_in_case: cased,
                both_in_case: both,
                one_in_case: self.buds.contains(&Case) && !both,
                left: self.battery[0],
                right: self.battery[1],
                case: cased.then_some(60),
                left_charging: self.buds[0] == Case,
                right_charging: self.buds[1] == Case,
                left_ear: if left { own } else { other },
                right_ear: if left { other } else { own },
                lid_closed: !self.lid_open,
                lid_counter: self.lid_count[i],
                link: self.link_state(),
                model: self.faults.model,
                ..Frame::in_case(0, 0, 0)
            };
            let near = if self.buds[i] == Hand { -38 } else { -52 };
            let rssi = near + self.random(9) as i16 - 4;
            self.say(Msg::Heard { at: Instant::now(), held: 0, address: 0x4000_0000_0001 + i as u64 + 0x10 * self.naps, rssi, data: f.bytes() });
        }
    }

    fn iphone_has_them(&mut self) {
        (self.holder, self.last) = (Has::Iphone, Has::Iphone);
        self.drop_plans(&[Ev::ComesByItself]);
    }

    // ---- the sound

    fn set_output(&mut self, to: Output) {
        if self.output != to {
            self.output = to;
            self.moving_until = self.now + 1_000;
            self.say(Msg::OutputChanged);
        }
    }

    fn sound_off(&mut self) {
        if !std::mem::take(&mut self.sound) {
            return;
        }
        self.note("the sound is gone from the buds");
        if self.output == Output::Buds {
            // Windows' own way: what plays goes on over the speakers.
            self.losses += self.playing as u32;
            if self.now < self.pressed_play + 300 {
                // In the very moment of a hand back: then he wants it here.
                self.on_buds = false;
            }
            self.set_output(Output::Speakers);
        }
        self.say(Msg::SoundChanged);
        self.set_free();
        if self.faults.comes_back > 0 {
            self.faults.comes_back -= 1;
            self.plan(1_000, Ev::WindowsTakesBack);
        }
    }

    /// The laptop has them no longer.
    fn set_free(&mut self) {
        if self.holder != Has::Laptop {
            return;
        }
        self.holder = Has::Nobody;
        let stayed = self.now - self.came_at;
        self.note(format!("the laptop had the pair for {stayed} ms"));
        if self.faults.calls_from_case && self.shut() {
            self.drop_plans(&[Ev::CallsFromCase]);
            let at = self.closed_at + CALLS_FROM_CASE;
            // Cut off, not at once again: no log tells how soon.
            self.plan(at.saturating_sub(self.now).max(1_000), Ev::CallsFromCase);
        }
        let taken = stayed >= STAY_NEEDED && self.goodbye && !self.faults.stuck;
        if taken && self.faults.iphone_misses > 0 {
            self.faults.iphone_misses -= 1;
            self.note("the iPhone misses it");
        } else if let Some(t) = self.faults.iphone_takes.filter(|_| taken) {
            self.drop_plans(&[Ev::IphoneTakes]);
            // 18.2 s once, 4 to 9 s four times.
            self.plan(if self.hung { t + 6_000 } else { t }, Ev::IphoneTakes);
        } else {
            self.note("nobody has the pair, and nobody will come for it");
        }
    }

    fn link_up(&mut self) {
        if !std::mem::replace(&mut self.link, true) {
            self.link_since = self.now;
            match self.faults.link_told_after {
                _ if self.faults.no_link_news => {}
                0 => self.say(Msg::Link(true)),
                t => self.plan(t, Ev::LinkTold),
            }
        }
        if self.holder == Has::Nobody {
            // Out of the case or out of nowhere: the pair is the laptop's now.
            self.came_at = self.now;
            self.drop_plans(&[Ev::IphoneTakes, Ev::ComesByItself]);
            (self.holder, self.last) = (Has::Laptop, Has::Laptop);
        }
    }

    fn link_down(&mut self) {
        self.link_falls = None;
        if std::mem::take(&mut self.link) && !self.faults.no_link_news {
            self.say(Msg::Link(false));
        }
        self.sound_off();
        self.set_free();
    }

    fn event(&mut self, e: Ev) {
        match e {
            Ev::Connect if self.faults.refused > 0 => {
                self.faults.refused -= 1;
                self.note("the driver said ok, and nothing will follow");
            }
            Ev::Connect | Ev::WindowsTakesBack => {
                if self.sound || self.calling {
                    return;
                }
                self.windows_idea = e == Ev::WindowsTakesBack;
                self.pairs_idea = false;
                self.calling = true;
                // A link that is being used does not fall.
                self.link_falls = None;
                let sound = (self.link_since + self.faults.sound_after_link).saturating_sub(self.now).max(600);
                if self.link { self.plan(sound, Ev::Sound) } else { self.plan(self.faults.paging, Ev::LinkUp) }
            }
            Ev::LinkUp => {
                // Removed in Windows meanwhile: there is nobody to answer.
                if !self.reachable() || !self.paired {
                    self.calling = false;
                    return;
                }
                self.link_up();
                self.plan(self.faults.sound_after_link, Ev::Sound);
            }
            Ev::ComesByItself | Ev::CallsLate => {
                if self.holder != Has::Nobody || self.last != Has::Laptop || self.shut() || !self.reachable() || self.calling {
                    return;
                }
                if !self.answers {
                    self.note("the pair calls the laptop, and it does not answer");
                    if self.faults.iphone_takes.is_some() {
                        self.plan(1_000, Ev::IphoneTakes);
                    }
                    return;
                }
                self.note("the pair calls the laptop by itself");
                self.link_up();
                if e == Ev::ComesByItself {
                    self.pairs_idea = true;
                    self.calling = true;
                    self.plan(900, Ev::Sound);
                } else {
                    // Let go, it goes to the iPhone, though no sound was ever here (14:08:23).
                    self.goodbye = true;
                }
            }
            Ev::CallsFromCase => {
                if self.holder != Has::Nobody || self.last != Has::Laptop || !self.shut() || self.slept {
                    return;
                }
                if self.answers {
                    self.note("the pair calls the laptop out of the closed case");
                    self.link_up();
                } else if self.faults.iphone_takes.is_some() {
                    self.note("the laptop does not answer, and the iPhone does");
                    self.iphone_has_them();
                }
            }
            Ev::Sound => {
                let go = std::mem::take(&mut self.calling) && self.link && self.reachable();
                // Put away meanwhile: his click no longer counts, and what plays may stay aloud.
                self.pairs_idea |= self.buds == [Case; 2];
                if !go || self.sound {
                    return;
                }
                if self.holder == Has::Iphone && !self.windows_idea && matches!(self.iphone, Iphone::Call | Iphone::Ringing) {
                    self.taken_from_call.push(self.now);
                }
                if self.iphone == Iphone::Music {
                    if self.holder == Has::Iphone && !self.windows_idea {
                        self.taken_from_music.push(self.now);
                    }
                    self.iphone = Iphone::Quiet;
                }
                // What ran on the speakers while the PC woke up was aloud before, and may be again.
                self.pairs_idea |= self.windows_idea && self.faults.calls_on_waking.is_some() && self.playing && self.output == Output::Speakers;
                self.note("the sound is on the buds");
                self.sound = true;
                self.goodbye = false;
                self.link_falls = None;
                if self.holder != Has::Laptop {
                    self.came_at = self.now;
                }
                (self.holder, self.last) = (Has::Laptop, Has::Laptop);
                self.drop_plans(&[Ev::IphoneTakes, Ev::ComesByItself]);
                if self.output == Output::Speakers {
                    self.set_output(Output::Buds);
                }
                self.say(Msg::SoundChanged);
            }
            Ev::LetGo => {
                self.calling = false;
                self.say(Msg::Note(format!("{}music ok in 1 ms, calls ok in 0 ms; 1 ms in all", crate::tally::DRIVER)));
                self.sound_off();
            }
            Ev::Cut => self.link_down(),
            Ev::Warm => {
                if !self.reachable() || self.sound || self.calling {
                    return;
                }
                self.link_up();
                if self.holder == Has::Iphone && self.iphone == Iphone::Music {
                    // 1657 s.
                    self.note("the iPhone's music ends because of the laptop's link");
                    self.iphone = Iphone::Quiet;
                }
                self.link_falls = Some(self.now + 6_000);
            }
            Ev::Paused => {
                // As in media.rs: a pause soon after another belongs to it.
                let belongs = self.paused_at.is_some_and(|t| self.now < t + 15_000);
                if !belongs {
                    self.paused = false;
                }
                if self.playing && (self.faults.plays_on > 0 || self.faults.deaf_to_pause) {
                    self.faults.plays_on = self.faults.plays_on.saturating_sub(1);
                    self.note("the player says yes and plays on");
                } else if std::mem::take(&mut self.playing) {
                    self.note("music paused by the app");
                    self.pauses.push(self.now);
                    self.paused = true;
                    self.paused_at = Some(self.now);
                    self.refresh_soon();
                }
                self.drop_plans(&[Ev::Look]);
                self.insist = self.playing.then(|| Insist::new(self.now));
                if self.insist.is_some() {
                    self.plan(Insist::LOOK_EVERY, Ev::Look);
                }
            }
            // As in real.rs, with the same rule.
            Ev::Look => match self.insist.as_mut().filter(|_| self.playing).map(|i| i.still_plays(self.now)) {
                Some(After::Wait) => self.plan(Insist::LOOK_EVERY, Ev::Look),
                Some(After::Ask) => {
                    self.note("the app asks the player again");
                    let since = self.insist;
                    self.event(Ev::Paused);
                    self.insist = since.filter(|_| self.playing);
                }
                Some(After::Stop) => {
                    self.note("the app tells the player to stop");
                    self.playing = false;
                    self.pauses.push(self.now);
                    // That it cannot start again.
                    self.paused = false;
                    self.insist = None;
                    self.refresh_soon();
                }
                _ => self.insist = None,
            },
            Ev::Resumed => self.resumed(),
            Ev::IphoneTakes => {
                if self.holder == Has::Nobody && (!self.shut() || self.now < self.closed_at + TAKEN_SHUT) {
                    self.note("the iPhone has the pair");
                    self.iphone_since = self.now;
                    (self.holder, self.last) = (Has::Iphone, Has::Iphone);
                }
            }
            Ev::LinkTold if self.link => self.say(Msg::Link(true)),
            Ev::LinkTold => {}
            Ev::LinkLost => self.link_down(),
            Ev::SayAwake => self.say(Msg::Resumed),
            Ev::RadioOff => {
                self.note("the app switches Bluetooth off");
                (self.off_by_app, self.was_off, self.radio_on) = (true, true, false);
                self.calling = false;
                self.link_down();
                self.say(Msg::Bluetooth(Bluetooth::Off));
            }
            Ev::RadioOn => {
                self.note("the app switches Bluetooth on again");
                self.radio_on = true;
                self.say(Msg::Bluetooth(Bluetooth::On));
                self.windows_calls_them();
            }
        }
    }

    fn windows_calls_them(&mut self) {
        if let Some(t) = self.faults.calls_on_waking.filter(|_| !self.shut()) {
            self.plan(t, Ev::WindowsTakesBack);
        }
    }

    /// Pausing and playing makes the pair look again (capod#750).
    fn refresh_soon(&mut self) {
        if self.old_since.is_some() {
            self.old_since = Some((self.now + 400).saturating_sub(self.faults.stale_for));
        }
    }

    fn tick(&mut self) {
        // As often as real.rs.
        if (self.now / 10).is_multiple_of(25) && self.faults.no_link_news && self.looks_at_link.is_some_and(|l| l != self.link) {
            self.looks_at_link = Some(self.link);
            self.say(Msg::Link(self.link));
        }
        // As far as the pair tells: about the left one it can be wrong, and nobody can know.
        if self.buds.contains(&Ear) || self.told {
            self.worn_at = self.now;
            self.worn_last = usize::from(self.buds[1] == Ear);
        }
        let mut due: Vec<_> = self.later.iter().copied().filter(|(t, _)| *t <= self.now).collect();
        due.sort_by_key(|(t, _)| *t);
        self.later.retain(|(t, _)| *t > self.now);
        for (_, e) in due {
            self.event(e);
        }
        if self.link_falls.is_some_and(|t| self.now >= t) {
            self.link_down();
        }
        if self.shut() && !self.slept && self.now >= self.closed_at.max(if self.link { self.link_since } else { 0 }) + AWAKE_SHUT {
            self.note("asleep in the case");
            self.slept = true;
            self.naps += 1;
            self.link_down();
            self.holder = Has::Nobody;
            self.drop_plans(&[Ev::IphoneTakes]);
            // The lid counters start again.
            self.lid_count = [0; 2];
        }
        if self.playing {
            match self.output {
                Output::Buds => self.on_buds = !self.pairs_idea,
                Output::Speakers if self.on_buds => self.leaked += STEP,
                _ => self.on_buds = false,
            }
        }
        self.aloud += if self.playing && self.output == Output::Speakers { STEP } else { 0 };
        if self.now % 1_000 < STEP {
            self.look_at_usage();
            if self.phone_in_hand && self.listens_for_phone {
                // Music with the screen on is only "screen on"; once it is locked it says more.
                self.say(Msg::PhoneInUse(if self.phone_locked && self.iphone == Iphone::Music { 0x05 } else { 0x07 }));
            }
        }
        if self.playing != self.told_playing {
            self.told_playing = self.playing;
            self.say(Msg::Playing(self.playing));
        }
        self.broadcast();
    }

    /// As `usage` in crates/win/src/audio.rs does it, once a second.
    fn look_at_usage(&mut self) {
        let Some(told) = self.watched else { return };
        let open = (self.call_here || self.dictates) && self.now >= self.moving_until;
        let voice = open && (self.call_here && self.they_talk || self.now < self.beeps_until);
        let on_buds = self.watched_on == self.container && self.sound && self.output == Output::Buds;
        let now = Some(Usage {
            sound: on_buds && (self.playing || voice || self.other_player),
            // The laptop's own one, all through the log.
            microphone: false,
            call: open,
            voice,
            listens: open,
        });
        if told != now {
            self.watched = Some(now);
            self.say(Msg::Usage(now));
        }
    }

    // ---- what the app asks for

    fn start(&mut self, what: Do) {
        self.note(format!("asked: {what:?}"));
        if !matches!(what, Do::Door { .. } | Do::RadioOff) {
            // That does nothing to the pair.
            self.asked.push((self.now, what.clone()));
        }
        match what {
            Do::Connect(_) => {
                self.hung = false;
                let wait = self.worker_free.saturating_sub(self.now);
                self.worker_free = self.now + wait + 60;
                self.plan(wait + 20, Ev::Connect);
            }
            Do::HandBack(_) | Do::PassOn(_) => {
                self.goodbye = true;
                if matches!(what, Do::HandBack(_)) {
                    self.pause(false);
                }
                let wait = self.worker_free.saturating_sub(self.now);
                let cut = letting_go::cut_at(Some(self.faults.driver), Some(self.faults.driver + 100));
                self.hung = cut < self.faults.driver;
                // As in real.rs: a driver that hangs keeps nobody waiting.
                self.worker_free = self.now + wait + cut;
                self.plan(wait + self.faults.driver + 100, Ev::LetGo);
                self.plan(wait + cut + 15, Ev::Cut);
            }
            Do::DropLink(_) => self.plan(10, Ev::Cut),
            Do::Warm(_) => self.plan(self.faults.paging, Ev::Warm),
            Do::Door { open } => {
                self.answers = open || self.faults.door_stuck;
                if open && std::mem::take(&mut self.off_by_app) {
                    self.plan(900, Ev::RadioOn);
                }
            }
            // As in door.rs: if that is refused, the milder way.
            Do::RadioOff if self.faults.radio_refused => self.answers = self.faults.door_stuck,
            Do::RadioOff if self.radio_on => self.plan(300, Ev::RadioOff),
            Do::RadioOff => {}
            Do::Pause => self.pause(false),
            Do::PauseLost => self.pause(true),
            Do::Resume => self.resume(),
        }
    }

    fn pause(&mut self, lost: bool) {
        if self.outlet.may_pause(self.now, lost) {
            self.plan(20, Ev::Paused);
        } else {
            self.note("not paused: the sound plays elsewhere");
        }
    }

    /// The app waits a second for the sound to move to the buds.
    fn resume(&mut self) {
        self.insist = None;
        if self.paused {
            self.plan(if self.output == Output::Buds { 0 } else { 1_000 }, Ev::Resumed);
        }
    }

    fn resumed(&mut self) {
        if std::mem::take(&mut self.paused) && !self.playing && self.output == Output::Buds {
            self.note("music started by the app");
            self.playing = true;
            self.on_buds = self.output == Output::Buds;
            self.resumes.push(self.now);
            // The app hears of a bud within a second or two. If only the one in the hand tells it,
            // the app waits ten seconds before it believes that: `ears_06`.
            let known_after = if self.speaker == self.worn_last { 2_500 } else { 12_500 };
            if self.output != Output::Buds || self.now > self.worn_at + known_after {
                self.unasked.push(self.now);
            }
            self.refresh_soon();
        }
    }
}

struct Machine(Rc<RefCell<World>>);

impl System for Machine {
    fn bluetooth(&mut self) -> Bluetooth {
        if self.0.borrow().radio_on { Bluetooth::On } else { Bluetooth::Off }
    }
    fn devices(&mut self) -> Result<Vec<Device>, String> {
        let Some(audio) = self.audio(ID) else { return Ok(Vec::new()) };
        let mut all = vec![Device { id: ID.into(), name: "AirPods".into(), model: Some(self.0.borrow().faults.model), audio }];
        if self.0.borrow().second_pair {
            all.push(Device { id: SECOND.into(), name: "Others".into(), model: Some(0x2014), audio: Audio::Disconnected });
        }
        Ok(all)
    }
    fn audio(&mut self, id: &str) -> Option<Audio> {
        let w = self.0.borrow();
        if id == SECOND {
            return w.second_pair.then_some(Audio::Disconnected);
        }
        w.paired.then_some(if w.sound { Audio::Connected } else { Audio::Disconnected })
    }
    fn follow(&mut self, _: &str) {
        // As in real.rs: each time the app looks for the pair, it is told of the link again.
        {
            let mut w = self.0.borrow_mut();
            let link = w.link;
            w.say(Msg::Link(link));
        }
        self.output_changed();
    }
    fn watch_link(&mut self, on: bool) {
        let mut w = self.0.borrow_mut();
        w.looks_at_link = on.then_some(w.link);
        let link = w.link;
        if on && w.faults.no_link_news {
            w.say(Msg::Link(link));
        }
    }
    fn output_changed(&mut self) {
        let mut w = self.0.borrow_mut();
        let (now, to, there) = (w.now, w.output == Output::Buds, w.sound);
        w.outlet.looked(now, to, there);
        if std::mem::replace(&mut w.told_elsewhere, there && !to) != (there && !to) {
            w.say(Msg::Elsewhere(there && !to));
        }
    }
    fn watch_usage(&mut self, on: bool) {
        let mut w = self.0.borrow_mut();
        w.watched = on.then_some(None);
        w.watched_on = if w.paired { w.container } else { 0 };
    }
    fn watch_phone(&mut self, on: bool) {
        self.0.borrow_mut().listens_for_phone = on;
    }
    fn listen_closely(&mut self, on: bool) {
        self.0.borrow_mut().searches = on;
    }
    fn listen(&mut self, number: u32) -> Result<String, String> {
        let mut w = self.0.borrow_mut();
        let now = w.now;
        w.scans.push(now);
        if std::mem::replace(&mut w.scanning, true) && w.tells_old_end {
            // The end of the one before is told as well (1063.75 s in the log of 0.5.0, once in 25).
            w.say(Msg::ScanStopped(number - 1, "replaced".into()));
        }
        Ok(format!("no. {number}"))
    }
    fn stop_listening(&mut self) {
        self.0.borrow_mut().scanning = false;
    }
    fn start(&mut self, what: Do) {
        self.0.borrow_mut().start(what);
    }
    fn is_laptop(&mut self) -> bool {
        !self.0.borrow().faults.desktop
    }

    fn hands_rest_for(&mut self) -> Option<Millis> {
        let w = self.0.borrow();
        w.hands.map(|t| w.now - t)
    }
    fn starts_with_windows(&mut self) -> bool {
        false
    }
    fn set_start_with_windows(&mut self, _: bool) -> Result<(), String> {
        Ok(())
    }
    fn taskbar_is_light(&mut self) -> bool {
        false
    }
    fn do_not_interrupt(&mut self) -> bool {
        false
    }
    fn open_bluetooth_settings(&mut self) {}
}

#[derive(Default)]
struct Shown {
    view: Option<View>,
    card: bool,
    cards: usize,
    /// Every state the windows were told.
    story: Vec<(Phase, Audio, u8)>,
}

struct Glass(Rc<RefCell<Shown>>);

impl Screen for Glass {
    fn show(&mut self, view: &View) {
        let mut s = self.0.borrow_mut();
        let told = (view.phase, view.audio, view.attempt);
        if s.story.last() != Some(&told) {
            s.story.push(told);
        }
        s.view = Some(view.clone());
    }
    fn sync(&mut self, pane: &mut Pane, now: Millis) -> Said {
        pane.pretend(now);
        if pane.is(Kind::Popup) {
            let mut s = self.0.borrow_mut();
            if pane.wanted() && !s.card {
                s.cards += 1;
            }
            s.card = pane.wanted();
        }
        None
    }
    fn tray(&mut self, _: Option<&Tray>, _: &Tray) {}
}

/// The test's hands: they move buds, press buttons, call the iPhone and wait.
pub struct Sim {
    pub w: Rc<RefCell<World>>,
    host: Host,
    clock: Rc<Cell<Millis>>,
    glass: Rc<RefCell<Shown>>,
    dir: std::path::PathBuf,
    /// The app started at this time, less one.
    zero: Millis,
    /// When the sound last came or went, for a test that reads the button.
    pub turned: Millis,
}

impl Drop for Sim {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

impl Sim {
    pub fn new(faults: Faults) -> Self {
        static COUNT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("simple-pods-world-{}-{n}", std::process::id()));
        let w = Rc::new(RefCell::new(World::new(faults)));
        let clock = Rc::new(Cell::new(1));
        let glass = Rc::new(RefCell::new(Shown::default()));
        let time = clock.clone();
        let options = Options { demo: false, open_flyout: false, dir: dir.clone() };
        w.borrow_mut().say(Msg::Playing(false));
        let mut host = Host::new(Box::new(Glass(glass.clone())), Box::new(Machine(w.clone())), Box::new(move || time.get()), options);
        host.begin();
        let mut s = Sim { w, host, clock, glass, dir, zero: 0, turned: 0 };
        s.wait(5_000);
        s
    }

    /// The program ends and starts, and nothing else changes. As the real one, it says first
    /// whether anything plays.
    pub fn start_the_app_again(&mut self) {
        self.note("the app starts again");
        {
            let mut w = self.w.borrow_mut();
            w.inbox.clear();
            w.watched = None;
            w.outlet = Outlet::default();
            let on = w.playing;
            w.told_playing = on;
            w.say(Msg::Playing(on));
        }
        // Its clock begins at 1 again.
        let (time, zero) = (self.clock.clone(), self.clock.get() - 1);
        let options = Options { demo: false, open_flyout: false, dir: self.dir.clone() };
        let screen = Box::new(Glass(self.glass.clone()));
        self.host = Host::new(screen, Box::new(Machine(self.w.clone())), Box::new(move || time.get() - zero), options);
        self.zero = zero;
        self.host.begin();
        self.catch_up();
    }

    fn catch_up(&mut self) {
        let mut rounds = 0;
        loop {
            let msg = self.w.borrow_mut().inbox.pop_front();
            if msg.is_none() && self.host.wake_at().is_none_or(|t| t > self.clock.get() - self.zero) {
                return;
            }
            if msg.is_some() && self.w.borrow().chatter {
                self.w.borrow_mut().say(Msg::Focus(Kind::Popup, false));
                if rounds > 20 {
                    return;
                }
            }
            self.host.serve(msg);
            rounds += 1;
            assert!(rounds < 100, "the app does not come to rest");
        }
    }

    pub fn wait(&mut self, ms: Millis) {
        for _ in 0..ms / STEP {
            let before = self.sound();
            self.clock.set(self.clock.get() + STEP);
            {
                let mut w = self.w.borrow_mut();
                w.now += STEP;
                w.tick();
            }
            self.catch_up();
            if self.sound() != before {
                self.turned = self.now();
            }
        }
    }

    pub fn note(&self, text: &str) {
        self.w.borrow().note(format!("-- {text}"));
    }

    // ---- hands

    pub fn put(&mut self, side: Side, to: Place) {
        self.note(&format!("{side:?} to {to:?}"));
        self.w.borrow_mut().move_bud(side as usize, to);
    }

    pub fn lid(&mut self, open: bool) {
        self.note(if open { "lid open" } else { "lid closed" });
        let mut w = self.w.borrow_mut();
        if w.lid_open != open {
            w.lid_open = open;
            if open {
                w.lid_count = w.lid_count.map(|c| (c + 1) & 7);
                let slept = std::mem::take(&mut w.slept);
                // Before the story began they had slept for long.
                if w.buds == [Case; 2] && slept && w.naps > 1 && w.now < w.closed_at + SHORT_NAP {
                    w.note("they slept too short, and call nobody");
                    if let Some(t) = w.faults.calls_late {
                        w.last = Has::Laptop;
                        w.plan(t, Ev::CallsLate);
                    }
                } else if w.buds == [Case; 2] && w.holder == Has::Nobody {
                    match w.last {
                        // Opened soon after it was shut, nobody came for them (1763 to 1789 s).
                        Has::Laptop if slept && w.faults.comes_to_laptop => w.plan(CALLS_AFTER, Ev::ComesByItself),
                        Has::Laptop => {}
                        _ if w.faults.iphone_takes.is_some() => w.plan(CALLS_AFTER, Ev::IphoneTakes),
                        _ => {}
                    }
                }
            } else {
                w.closed_at = w.now;
                w.slept = false;
                w.faults.stuck &= w.buds != [Case; 2];
                if w.faults.calls_from_case && w.buds == [Case; 2] {
                    w.drop_plans(&[Ev::CallsFromCase]);
                    w.plan(CALLS_FROM_CASE, Ev::CallsFromCase);
                }
            }
            let now = w.now;
            let late = w.random(500) as Millis;
            w.next_frame = [now + 30, now + 30 + late];
            if w.random(2) == 0 {
                // Either of the two can be the first to tell.
                w.next_frame.swap(0, 1);
            }
        }
    }

    pub fn iphone(&mut self, does: Iphone) {
        self.note(&format!("iPhone: {does:?}"));
        let mut w = self.w.borrow_mut();
        w.iphone = does;
        w.iphone_since = w.now;
        if w.hears_iphone {
            w.say(Msg::Iphone(match does {
                Iphone::Quiet => Says::Quiet,
                Iphone::Music => Says::Plays,
                Iphone::Ringing | Iphone::Call => Says::Calls,
            }));
        }
        let s = w.speaker;
        w.next_frame[s] = w.now + 100;
    }

    pub fn click(&mut self, c: Command) {
        self.note(&format!("click: {c:?}"));
        self.host.on(Msg::User(c));
        self.host.settle();
        self.catch_up();
    }

    /// The button in the window, which does what its label says at that moment (ui/src/words.ts).
    pub fn press(&mut self) {
        let (phase, audio) = (self.phase(), self.audio());
        match (phase, audio) {
            (Phase::Connecting | Phase::Disconnecting, _) => self.note("press on a busy button"),
            (_, Audio::Connected) => self.click(Command::Disconnect),
            _ => self.click(Command::Connect),
        }
    }

    /// This bud says something soon, though it is not the one that broadcasts.
    pub fn hear_from(&mut self, side: Side) {
        self.w.borrow_mut().speaks_once(side as usize);
    }

    pub fn open_window(&mut self) {
        self.host.on(Msg::OpenFlyout);
        self.host.settle();
        self.catch_up();
    }

    pub fn play(&mut self) {
        self.note("he presses play on the laptop");
        let mut w = self.w.borrow_mut();
        if w.link && !w.sound && !w.calling {
            // With a link there, Windows brings the sound over by itself (1668 s).
            w.calling = true;
            w.plan(1_100, Ev::Sound);
        }
        w.playing = true;
        w.pressed_play = w.now;
        w.hands = w.hands.map(|_| w.now);
        w.on_buds = w.output == Output::Buds;
        w.refresh_soon();
    }

    /// He writes, or moves the mouse, once in a while for so long.
    pub fn types(&mut self, ms: Millis) {
        self.note(&format!("he types for {ms} ms"));
        for _ in 0..ms / 5_000 {
            {
                let mut w = self.w.borrow_mut();
                w.hands = w.hands.map(|_| w.now);
            }
            self.wait(5_000);
        }
    }

    pub fn stop(&mut self) {
        self.note("he pauses on the laptop");
        let mut w = self.w.borrow_mut();
        w.playing = false;
        w.refresh_soon();
    }

    /// A call in a program on the laptop, from joining to hanging up.
    pub fn call_here(&mut self, on: bool) {
        self.note(if on { "a call on the laptop" } else { "he hangs up on the laptop" });
        self.w.borrow_mut().call_here = on;
    }

    pub fn set(&mut self, key: &str, to: impl Into<serde_json::Value>) {
        let to = to.into();
        self.note(&format!("setting {key}: {to}"));
        self.host.on(Msg::Set(key.into(), to));
        self.host.settle();
        self.catch_up();
    }

    pub fn choose_output(&mut self, to: Output) {
        self.note(&format!("sound goes to {to:?}"));
        self.w.borrow_mut().set_output(to);
    }

    pub fn walk_away(&mut self) {
        self.note("out of range");
        let mut w = self.w.borrow_mut();
        w.here = false;
        w.plan(4_000, Ev::LinkLost);
    }

    pub fn come_back(&mut self) {
        self.note("in range again");
        self.w.borrow_mut().here = true;
    }

    pub fn bluetooth(&mut self, on: bool) {
        self.note(if on { "bluetooth on" } else { "bluetooth off" });
        let mut w = self.w.borrow_mut();
        w.radio_on = on;
        if !on {
            w.calling = false;
            w.link_down();
        }
        w.say(Msg::Bluetooth(if on { Bluetooth::On } else { Bluetooth::Off }));
    }

    /// He picks them in the iPhone's Bluetooth settings.
    pub fn picks_on_the_iphone(&mut self) {
        self.note("picked on the iPhone");
        let mut w = self.w.borrow_mut();
        w.link_down();
        w.iphone_has_them();
    }

    pub fn unpair(&mut self) {
        self.note("removed in Windows' settings");
        let mut w = self.w.borrow_mut();
        w.paired = false;
        w.calling = false;
        w.link_down();
        w.say(Msg::SoundChanged);
    }

    /// The PC shuts down. Windows waits for the app, and then the radio is off.
    pub fn shut_down(&mut self) {
        self.note("the PC shuts down");
        let (done, _) = std::sync::mpsc::channel();
        self.host.on(Msg::Ending(done));
        self.host.settle();
        self.wait(400);
        let mut w = self.w.borrow_mut();
        w.radio_on = false;
        w.link_down();
    }

    pub fn sleep(&mut self, ms: Millis) {
        self.sleep_while(ms, |_| ());
    }

    /// He takes them out of the case and puts them in his ears next to the sleeping laptop. Asleep it
    /// still takes calls, unless it was told not to: awake again, it had them at once, twice of three
    /// times (16:27:07 and 16:43:40 in the log of 0.5.2). What it does in between, no log can tell.
    pub fn sleep_and_wear(&mut self, ms: Millis) {
        self.sleep_while(ms, |w| {
            w.buds = [Ear; 2];
            w.told = true;
            w.slept = false;
            w.drop_plans(&[Ev::CallsFromCase]);
            if w.last == Has::Laptop && w.answers && w.radio_on {
                w.note("the sleeping laptop answers the pair");
                (w.holder, w.link, w.sound, w.came_at) = (Has::Laptop, true, true, w.now);
                w.output = Output::Buds;
            } else if w.faults.iphone_takes.is_some() {
                w.note("the iPhone has the pair, the laptop sleeps");
                w.iphone_has_them();
            }
        });
    }

    fn sleep_while(&mut self, ms: Millis, meanwhile: impl FnOnce(&mut World)) {
        self.note(&format!("sleep for {ms} ms"));
        if self.w.borrow().faults.says_asleep {
            self.host.on(Msg::Sleeping);
            self.host.settle();
            // Windows waits so long for the app, and in the log it ran on for 0.3 s after that.
            self.wait(400);
        }
        {
            let mut w = self.w.borrow_mut();
            w.asleep = true;
            if !w.faults.stays_connected_asleep {
                w.calling = false;
                w.link_down();
            }
            // Requests under way die with the radio.
            w.later.retain(|(_, e)| *e == Ev::IphoneTakes);
            meanwhile(&mut w);
            w.now += ms;
            // Whatever changed in between is told afterwards: the app listens to the players.
            let told = w.told_playing;
            w.tick();
            w.inbox.clear();
            w.told_playing = told;
            w.asleep = false;
            if let Some(t) = w.faults.says_awake_after {
                w.plan(t, Ev::SayAwake);
            }
            if w.radio_on && !w.faults.calls_after_radio_only {
                w.windows_calls_them();
            }
        }
        if !self.w.borrow().faults.clock_stops_in_sleep {
            self.clock.set(self.clock.get() + ms);
        }
        self.note("awake");
        // The clock is what the app's thread sees first, or something from Windows.
        if self.w.borrow().faults.wakes_to_a_message {
            self.w.borrow_mut().say(Msg::OutputChanged);
        }
        self.catch_up();
        let mut w = self.w.borrow_mut();
        let link = w.link;
        w.say(Msg::Link(link));
        w.say(Msg::OutputChanged);
        w.say(Msg::SoundChanged);
    }

    /// Awake again, and Windows hands over what they said before the sleep, together with a new word.
    pub fn hears_an_old_word(&mut self, old: u8) {
        self.wait(400);
        {
            let mut w = self.w.borrow_mut();
            for link in [old, w.link_state()] {
                let left = w.speaker == 0;
                let f = Frame { left_primary: left, left: w.battery[0], right: w.battery[1], link, model: w.faults.model, ..Frame::worn(0, 0, true, true) };
                let address = 0x4000_0000_0001 + w.speaker as u64 + 0x10 * w.naps;
                w.say(Msg::Heard { at: Instant::now(), held: 0, address, rssi: -52, data: f.bytes() });
            }
        }
        self.catch_up();
    }

    pub fn pair_again(&mut self) {
        self.note("paired again in Windows' settings");
        let mut w = self.w.borrow_mut();
        w.paired = true;
        w.container += 1;
        w.say(Msg::SoundChanged);
    }

    pub fn choose_pair(&mut self, id: &str) {
        self.note(&format!("he chooses the pair {id}"));
        self.host.on(Msg::Set("device".into(), id.into()));
        self.host.settle();
        self.catch_up();
    }

    /// A message that was on its way for a while.
    pub fn deliver(&mut self, m: Msg) {
        self.host.on(m);
        self.host.settle();
        self.catch_up();
    }

    // ---- what there is to see

    pub fn view(&self) -> View {
        self.glass.borrow().view.clone().expect("a state")
    }

    pub fn phase(&self) -> Phase {
        self.view().phase
    }

    pub fn audio(&self) -> Audio {
        self.view().audio
    }

    pub fn window(&self) -> bool {
        self.host.window_open()
    }

    /// Every state that the windows were shown.
    pub fn story(&self) -> Vec<Phase> {
        self.glass.borrow().story.iter().map(|(p, ..)| *p).collect()
    }

    pub fn card(&self) -> bool {
        self.glass.borrow().card
    }

    pub fn cards(&self) -> usize {
        self.glass.borrow().cards
    }

    /// Everything the app did, in one line, to compare two versions of it: `PODS_TRACE=file`.
    pub fn trace(&self, story: &str) {
        use std::io::Write;
        let Some(file) = std::env::var_os("PODS_TRACE") else { return };
        let (w, g) = (self.w.borrow(), self.glass.borrow());
        let line = format!("{story} {:?} {:?} {:?} {} {:?}\n", w.asked, w.pauses, w.resumes, g.cards, g.story);
        let _ = std::fs::OpenOptions::new().create(true).append(true).open(file).and_then(|mut f| f.write_all(line.as_bytes()));
    }

    pub fn sound(&self) -> bool {
        self.w.borrow().sound
    }

    pub fn now(&self) -> Millis {
        self.w.borrow().now
    }

    pub fn count(&self, since: Millis, what: fn(&Do) -> bool) -> usize {
        self.w.borrow().asked.iter().filter(|(t, d)| *t > since && what(d)).count()
    }

    pub fn requests(&self, since: Millis) -> usize {
        self.count(since, |d| matches!(d, Do::Connect(_)))
    }

    // ---- where most stories begin

    /// Both in the ears, the iPhone has them.
    pub fn worn_with_iphone(faults: Faults) -> Self {
        let mut s = Sim::new(faults);
        s.lid(true);
        s.wait(1_500);
        // The right one first, as in the first laptop log: it becomes the one that broadcasts.
        s.put(Side::Right, Ear);
        s.wait(300);
        s.put(Side::Left, Ear);
        s.wait(500);
        s.lid(false);
        s.w.borrow_mut().iphone_has_them();
        // Long enough that nothing from the start matters any more.
        s.wait(40_000);
        s
    }

    /// Both in the ears, connected here, music plays.
    pub fn listening_here(faults: Faults) -> Self {
        let refused = faults.refused;
        let mut s = Sim::worn_with_iphone(Faults { refused: 0, ..faults });
        s.click(Command::Connect);
        s.wait(5_000);
        assert!(s.sound());
        s.w.borrow_mut().faults.refused = refused;
        s.play();
        s.wait(20_000);
        s
    }
}
