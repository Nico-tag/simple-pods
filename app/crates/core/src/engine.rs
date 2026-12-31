//! What the app does, as a state machine: inputs and the time in, effects out.
//!
//! It never reads a clock and never calls the system. The host feeds it, carries out the
//! effects, and asks [`Engine::wake_at`] when to call again, so nothing polls while idle.

use crate::Millis;
use crate::advert::{Advert, Lid, Link};
use crate::ears::Reading;
use crate::lid::Change;
use crate::models::{self, Wear};
use crate::quiet::{Quiet, Times};
use crate::tracker::{News, Pair, Refusal, Rules, Tracker};
use crate::turns::{Answer, Says, Start, Turns, Usage};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    pub popup: bool,
    pub pause_on_remove: bool,
    pub resume_on_return: bool,
    /// Take turns with the iPhone: see [`crate::turns`].
    pub take_turns: bool,
    /// Also while the iPhone plays music.
    pub take_from_music: bool,
    /// Out of the case they come back here, if this PC played last. Otherwise the iPhone gets them.
    pub back_to_last: bool,
    /// The PC sleeps or shuts down: the other device gets them, worn or not. Off: they stay.
    pub hand_back_on_sleep: bool,
    /// Awake again, this PC takes back what was here before. Off: nothing comes back by waking up.
    pub back_on_wake: bool,
    /// Worn, they come here when music or a video starts. Never for a microphone. See [`crate::turns`].
    pub take_for_media: bool,
    /// This PC is silent for some minutes: the other device gets them. See [`Times`] for the two.
    pub auto_hand_back: bool,
    pub unused_minutes: u8,
    pub silent_minutes: u8,
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs {
            popup: true,
            pause_on_remove: true,
            resume_on_return: true,
            take_turns: false,
            take_from_music: false,
            back_to_last: false,
            hand_back_on_sleep: true,
            back_on_wake: false,
            take_for_media: false,
            auto_hand_back: false,
            unused_minutes: 3,
            silent_minutes: 30,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Audio {
    /// No such pair is paired with this PC.
    #[default]
    NotPaired,
    Disconnected,
    /// Windows has an output that plays on the pair.
    Connected,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Command {
    Connect,
    Disconnect,
    DismissPopup,
}

#[derive(Clone, Copy, Debug)]
pub enum Input {
    Frame { address: u64, rssi: i16, advert: Advert },
    Audio(Audio),
    /// Windows had no sound output for the pair; it is being set up again, which takes a while.
    Repairing,
    User(Command),
    /// The Bluetooth link between this PC and the pair, which the sound needs.
    Link(bool),
    /// Something plays on this PC, or nothing does any more.
    Playing(bool),
    /// The pair has a sound output here, and Windows plays on another one.
    Elsewhere(bool),
    /// What this PC's sound is used for. `None`: nobody looks any more.
    Usage(Option<Usage>),
    /// What the iPhone says about itself. Nothing sends this yet: see [`Says`].
    Iphone(Says),
    /// A phone next to this PC is in use. Comes about once a second as long as it is.
    PhoneInUse {
        /// It says that it plays, or has a call. Otherwise its screen is on, no more.
        plays: bool,
    },
    /// Listening starts now. What is heard first was so before.
    Listening,
    /// The PC goes to sleep. The pair may be opened next to it meanwhile.
    Sleeping,
    /// The PC is awake, and that is certain.
    Awake,
    /// It shuts down or signs out, and this app ends.
    Ending,
    /// The mouse or the keyboard was used last at this time. `None`: Windows does not say.
    Hands(Option<Millis>),
    /// Bluetooth was switched, or the PC may have slept: what was known is stale.
    RadioReset,
    /// The PC slept, though Windows may not have said so, and what was known is old.
    Slept,
    /// Bluetooth is on again. Everything known is old, but not a click of a moment ago: after a sleep
    /// Bluetooth comes later than the PC.
    RadioOn,
    /// The user chose another pair. Its state comes next, and is no change.
    OtherPair,
    Tick,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    ShowPopup,
    HidePopup,
    ConnectAudio,
    /// Pause, let the sound go and cut the link, all at once.
    HandBack,
    /// The same, but what plays here goes on: the pair came by itself, and nothing here waited for
    /// it.
    PassOn,
    DropLink,
    /// No device can call this PC from now on. What is connected stays.
    ShutDoor,
    /// The PC falls asleep, and the pair would call it: Bluetooth off until it is awake.
    RadioOff,
    /// Devices can call this PC again, and Bluetooth is on again if [`Effect::RadioOff`] was asked for.
    OpenDoor,
    /// Call the pair in a second way: bring the link up without the sound.
    WarmLink,
    PauseMedia,
    /// The pair is gone and Windows plays on aloud: pause what the buds were playing.
    PauseLost,
    ResumeMedia,
    /// The pair that connected had this colour: remember it.
    LearnColor(u8),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    #[default]
    Idle,
    /// Until the sound output is there and stays there. That the driver accepted the request
    /// means nothing: on the laptop it accepted the one that failed.
    Connecting,
    ConnectFailed,
    /// A call began on the other device before the connection stood. Not tried again.
    CallElsewhere,
    Disconnecting,
    /// Let go; waiting for another device to take the pair.
    HandingBack,
    /// The pair reports that another device has it.
    HandedBack,
    /// Let go, and nothing took it.
    Released,
    DisconnectFailed,
}

#[derive(Clone, Debug, Serialize)]
pub struct Snapshot {
    pub pair: Option<Pair>,
    pub audio: Audio,
    pub phase: Phase,
    /// Which try to connect this is, from 1.
    pub attempt: u8,
    pub repairing: bool,
    pub popup: bool,
    /// It is here, and the app gives it back when it is quiet.
    pub goes_back: bool,
    /// Letting go, but the pair has not been here for long enough: in some seconds.
    pub holding: bool,
    /// It takes longer than usual, but an iPhone can take 20 s.
    pub lingers: bool,
    /// Let go for a while, and nobody has taken the pair yet.
    pub waits: bool,
    /// That is the second time in a row, and they were not in the closed case since.
    pub stuck: bool,
    /// The Connect before this one took very long as well.
    pub slow_again: bool,
    /// When the other device had taken it, once the phase is [`Phase::HandedBack`].
    pub taken_at: Option<Millis>,
    /// Something started here, and the next word from the pair decides.
    pub waiting: bool,
    /// The host should report [`Input::Usage`].
    pub wants_usage: bool,
    /// A bud may leave an ear or come back to one, and what plays here depends on it.
    pub wants_ears: bool,
}

/// How this PC takes calls from the pair.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Door {
    #[default]
    Open,
    Shut,
    /// Bluetooth is off, for the sleep.
    Off,
}

pub mod timing {
    use crate::Millis;
    /// No broadcast for this long means the card has nothing left to show. The longest silence
    /// with an open lid was 0.6 s.
    pub const POPUP_SILENCE: Millis = 5_000;
    pub const POPUP_MAX: Millis = 60_000;
    /// Awake again, or with Bluetooth on again, this PC has so long to hear them, if they are to come back.
    pub const BACK_AFTER_SLEEP: Millis = 30_000;
    /// What Windows connects by itself within this time after that goes on to the other device. It did that
    /// 8 to 9 s after Bluetooth was on, and once after 31 s (laptop test 8).
    pub const WINDOWS_CALLS: Millis = 60_000;
    /// And they have to say for so long that nobody plays or calls.
    pub const NOBODY_PLAYS: Millis = 1_000;
    /// Awake again, Windows can hand over first what they said before the sleep: "music", this PC's own,
    /// and in the same moment the new word (laptop test 10). Only who says it again after so long means it.
    pub const STILL_PLAYS: Millis = 3_000;
    /// Told to pause for a hand back, a player can say yes, play on and stop later (0.2 to 0.5 s in the
    /// log of 0.5.7). That is no start.
    pub const PLAYER_WAVERS: Millis = 3_000;
    /// Time for the lid on the card to close. Opening again within it keeps the card.
    pub const POPUP_AFTER_CLOSING: Millis = 900;
    /// The first one is in the ear, and he may want to press Connect. Until 0.5.7 it was 0.7 s: too
    /// short for that.
    pub const POPUP_AFTER_WEARING: Millis = 10_000;
    pub const POPUP_AFTER_CONNECT: Millis = 1_800;
    /// "Open" this soon after a bud was out of the case means it is being put away.
    pub const PUT_AWAY: Millis = 30_000;
    /// Nine of ten connections came within 1.4 s, or after 5.8 s: Bluetooth gives one call
    /// about 5 s to be answered. So the next try waits until the last one is certainly over.
    pub const CONNECT_RETRY: Millis = 6_000;
    pub const CONNECT_TRIES: u8 = 5;
    /// A pair that is heard is given up on after this, and not before.
    ///
    /// In the test of 0.5.7 seven Connects of seven had no sound after 18 s, which was the limit then:
    /// Windows had the link in 1.8 to 9.6 s and the sound 20.7 to 20.9 s after that, whatever the app
    /// asked for meanwhile (laptop test 7). A new link would begin those 21 s anew, so
    /// nothing is cut or reset while it lasts.
    pub const SLOW_SOUND: Millis = 32_000;
    /// The same, from the moment the link came up.
    pub const SLOW_SOUND_AFTER_LINK: Millis = 23_000;
    /// From here on a connection was slow. The good ones took 7.5 s at most.
    pub const SLOW: Millis = 15_000;
    /// And with a link that comes and goes, not for ever.
    pub const SLOW_SOUND_AT_MOST: Millis = 40_000;
    /// When nothing was heard of the pair and no link came up, a third try is a waste of time.
    pub const CONNECT_TRIES_UNHEARD: u8 = 2;
    /// No link by then: call the pair in a second way as well. Good connections took 1.3 to 4.5 s
    /// in all, and the one that failed never got a link.
    pub const SECOND_WAY: Millis = 2_500;
    /// With the link up the sound followed within 0.9 s. If not, that request got lost.
    pub const SOUND_AFTER_LINK: Millis = 1_500;
    /// A link that has just come up is not given up on before this.
    pub const LINK_DESERVES: Millis = 4_000;
    /// Windows took the pair back by itself this soon after letting go: let go again.
    pub const CAME_BACK: Millis = 4_000;
    /// Opened, the pair calls whoever had it last: 0.8 to 2.1 s later the link was up, and the
    /// sound came 0.8 s after that. Such a connection is nobody's wish.
    pub const COMES_BY_ITSELF: Millis = 6_000;
    /// It can call later than that, 26 s after the opening once, and then brings only the link. A
    /// link without sound is nobody's wish for this long: what Windows connects on a click has sound
    /// within a second. With the sound (16 s after the opening, 20:51:12 in the log of 0.5.7) it is
    /// nobody's wish either, if nobody has touched the PC for [`A_CLICK_AGO`].
    pub const CALLS_LATE: Millis = 60_000;
    /// Somebody who chose them in Windows' own list has just used the mouse or the keyboard.
    pub const A_CLICK_AGO: Millis = 10_000;
    /// Time to press play on them, which says as well that they are wanted here.
    pub const PLAYS_SOON: Millis = 1_000;
    /// Its sound is waited for so long. The two times this pair went from here to the iPhone in one
    /// go, the sound had been here first.
    pub const SOUND_FIRST: Millis = 2_000;
    /// Sent on more often than this after one opening, the pair seems to want to be here.
    pub const PASS_ON_TIMES: u8 = 3;
    /// The first one is in the case. What happens within this time belongs to putting them away.
    /// From there to the shut lid it took 2.6 to 6.5 s, and the iPhone needs 1.4 to 4.2 s to take
    /// them. From the moment both are in, only 0.2 to 1.4 s are left (laptop test 4).
    pub const PUTTING_AWAY: Millis = 5_000;
    /// None was in the case for so long before that. Taken out one by one, they contradict each other
    /// for up to a second.
    pub const OUT_BEFORE: Millis = 2_000;
    /// Out of the case and in the ears, and nobody has had them for this long: nobody comes. The
    /// iPhone takes 1 to 2 s.
    pub const NOBODY_COMES: Millis = 2_500;
    /// A hand back is through after that.
    pub const IN_THAT_MOMENT: Millis = 3_000;
    /// After Connect the user looks for something to play. So long the silence does not count.
    pub const UNTIL_IT_PLAYS: Millis = 60_000;
    /// A case that stands open next to the PC is heard within this time.
    pub const LISTENING_SETTLE: Millis = 2_500;
    /// Others measured over 30 s to switch the sound services on; the connection itself is quick.
    pub const REPAIR_TIME: Millis = 40_000;
    /// A sound output that is gone again within this time was not a connection.
    pub const CONNECT_STABLE: Millis = 700;
    pub const CONNECT_FAILED_SHOWN: Millis = 30_000;
    pub const DISCONNECT_RETRY: Millis = 1_500;
    pub const DISCONNECT_TRIES: u8 = 3;
    /// Broadcasts right after letting go can still describe the old connection.
    pub const HAND_BACK_SETTLE: Millis = 3_000;
    /// Let go sooner than this after they came, the iPhone often does not take them. Worn, here for
    /// 14.5 s or more, it had them 34 times of 39, and the other five were fetched back too soon to
    /// tell. Here for less: 2 times of 7, after 11.8 and 12.2 s (laptop test 5). There it
    /// is counted from the request, here from the sound, about 1 s later. Why, no log shows.
    pub const STAY: Millis = 16_000;
    /// The iPhone took them after 1.2 to 7.2 s, but 6 times of 34 only after 9 to 28.5 s.
    pub const HAND_BACK_GIVE_UP: Millis = 30_000;
    /// "A device has me" can mean this PC: at 16:21:57.012 the pair said it 10 ms before the link was
    /// here. For so long without a link, it is the other one.
    pub const NOT_THIS_PC: Millis = 1_500;
    /// It takes longer than usual, and nothing is wrong yet.
    pub const LINGERS: Millis = 8_000;
    /// The slowest iPhone that took them at all took 18.7 s (laptop test 8). Only now the window
    /// gives advice. Until 0.5.8 it was 7 s, and he read it a moment before the iPhone took them.
    pub const TAKES_LONG: Millis = 24_000;
    /// In the closed case nobody needs to know.
    pub const SHUT_AWAY: Millis = 8_000;
    /// Let go, the pair may call this PC for so long.
    pub const CALLS_BACK: Millis = 8_000;
    /// From the closed case it calls whoever had it last, 2.5 to 3.3 s after the lid.
    pub const CALLS_FROM_CASE: Millis = 15_000;
    pub const RESULT_SHOWN: Millis = 6_000;
    /// That nobody has them needs a hand: it stays on the screen longer.
    pub const RELEASED_SHOWN: Millis = 60_000;
    /// One reading is enough, except this soon after the last change: a bud being pushed into
    /// place flickers.
    pub const EAR_CALM: Millis = 1_000;
    /// Then a change must hold this long, or be repeated.
    pub const EAR_CONFIRM: Millis = 250;
    pub const RESUME_WINDOW: Millis = 5 * 60_000;
    /// The button changes its meaning when the sound comes or goes. A click this soon after was
    /// aimed at the old one: a double click, or an impatient one.
    pub const SAME_CLICK: Millis = 600;
    /// A pair that is gone and back within this time was never put away.
    pub const DROPOUT: Millis = 10_000;
    /// Pressing play makes the buds look at each other again. What one says about the other then
    /// is not new.
    pub const LATE_NEWS: Millis = 3_000;
    /// Letting go pauses what plays within this time.
    pub const OWN_PAUSE: Millis = 500;
    /// With the link up, this PC's own sound follows within 0.9 s. A call that the pair speaks of
    /// later than this, without any sound here, is not this PC's.
    pub const OWN_CALL: Millis = 1_000;
    /// Windows can go on calling the pair this long after a request.
    pub const STILL_CALLING: Millis = 12_000;
    /// After the app pressed play something plays within this time, or there was nothing to play.
    /// Up to 1 s of it is waiting for the sound to move to the buds.
    pub const PLAY_FOLLOWS: Millis = 3_000;
}
use crate::turns::timing::{GO_ON, MOVES_OVER, PHONE_IN_HAND, PHONE_PLAYS, SETTLE, SHOW_CARD};
use timing::*;

#[derive(Debug, Default)]
struct Ear {
    worn: u8,
    changed: Option<Millis>,
    candidate: Option<(u8, Millis)>,
    paused: Option<Paused>,
}

#[derive(Clone, Copy, Debug)]
struct Paused {
    at: Millis,
    /// This many buds were in the ears, and in the case.
    worn: u8,
    cased: u8,
    /// They count as back, but only because one of them went on saying so.
    settled: bool,
    /// Something played, as far as Windows knows. What stood still is not started.
    played: bool,
}

/// See [`Engine::back_after_sleep`].
#[derive(Clone, Copy, Debug, Default)]
struct Stay {
    /// They were not handed back for the sleep, and are free to call this PC during it.
    kept: bool,
    until: Option<Millis>,
    /// Since then they say that nobody plays on them.
    free_since: Option<Millis>,
    /// Since then they say that somebody does.
    busy_since: Option<Millis>,
}

#[derive(Debug, Default)]
pub struct Engine {
    pub prefs: Prefs,
    tracker: Tracker,
    audio: Audio,
    phase: Phase,
    phase_since: Millis,
    tries: u8,
    /// When to ask the driver again, or to give up.
    next_try: Option<Millis>,
    /// While connecting: when to try to bring up the link in another way.
    second_way: Option<Millis>,
    /// While connecting, with the link up: when to ask for the sound again.
    ask_again: Option<Millis>,
    repairing: bool,
    /// The sound came at this time, on this try. It has to stay a moment.
    fresh: Option<(Millis, u8)>,
    link: bool,
    link_since: Millis,
    /// Until then, a connection that nobody asked for goes on to the iPhone.
    pass_on_until: Option<Millis>,
    /// The link came by itself: when to send it on, with or without sound.
    pass_on_at: Option<Millis>,
    /// And so soon after the opening that its sound is not wanted either.
    came_unasked: bool,
    /// The case was opened, for the last time at this time.
    opened_at: Option<Millis>,
    /// They came with their sound, long after the case was opened, and nobody asked here. Then it is
    /// decided whether they stay.
    came_late: Option<Millis>,
    /// The click on Connect that the sound is waited for, also after giving up.
    clicked_at: Option<Millis>,
    /// The last Connect took longer than [`SLOW`]. Bluetooth off and on ends that.
    slow_before: bool,
    /// Neither of them is in the case since then.
    both_out_since: Option<Millis>,
    /// The first one went into the case at this time.
    first_in_at: Option<Millis>,
    /// What played last on them came from this PC.
    played_here: bool,
    /// Something has played on them since they came here.
    played_since: bool,
    /// The app gave them back by itself, and paused whatever played at that moment.
    gave_back_at: Option<Millis>,
    /// The user pressed Connect for this link, or chose that they come back after the case.
    wanted_here: bool,
    /// Out of the case, they are to come back here, unless another device takes them first.
    fetches: bool,
    /// Nobody has them and they are worn: when to fetch them.
    fetch_at: Option<Millis>,
    passed_on: u8,
    /// Letting go now without pausing what plays here.
    quietly: bool,
    /// Letting go at this time. Until then the pair stays, for the iPhone would not take it.
    hold_until: Option<Millis>,
    /// Let go, and no other device has had them since.
    owed: bool,
    /// Handed back so many times in a row, and nobody took them. Picked on the iPhone
    /// and then shut in the case, that was over (laptop test 6).
    missed: u8,
    /// Another device has had this pair. If none ever does, nobody waits for it. Whoever runs the
    /// engine keeps this from one start to the next.
    pub has_another: bool,
    /// A PC without a lid: a mouse or keyboard has to wake it, and those may be on Bluetooth. So it is
    /// not touched for a sleep. Whoever runs the engine says so.
    pub needs_bluetooth: bool,
    /// Until then this PC should take no calls: they are in the case, or were a moment ago.
    no_calls_until: Option<Millis>,
    door: Door,
    asleep: bool,
    /// Since it came here, a bud was outside the case.
    used: bool,
    /// Last asked to let go at this time. That pauses what plays, too.
    let_go_at: Option<Millis>,
    /// Paused then because the pair went away. Goes on when the user brings it back.
    left_at: Option<Millis>,
    /// The pair went away then without being asked to.
    lost_at: Option<Millis>,
    /// The sound last came or went at this time.
    turned_at: Option<Millis>,
    /// Does anything play here? `None`: Windows has not said.
    playing: Option<bool>,
    /// Windows plays on other speakers since then, though the pair is here.
    elsewhere: Option<Millis>,
    /// The user pressed play here at this time.
    started_at: Option<Millis>,
    /// The app pressed play at this time. What starts right after is its doing.
    resumed: Option<Millis>,
    /// The user pressed Connect knowing of the call on the other device.
    call_known: bool,
    /// Connecting was called off. The request may still be under way: until then, no link.
    called_off: Option<Millis>,
    /// Until then, an open lid is not an opening.
    settle_until: Millis,
    /// After letting go, the pair said that nobody has it.
    seen_free: bool,
    held_frames: u8,
    /// Since when it says that a device has it, without a link to this PC.
    held_since: Option<Millis>,
    taken_at: Option<Millis>,
    /// Handing back for longer than [`LINGERS`].
    lingers: bool,
    /// And for longer than [`TAKES_LONG`].
    waits: bool,
    popup: bool,
    popup_closes: Option<Millis>,
    turns: Turns,
    quiet: Quiet,
    /// They were here when the PC went to sleep, and are to stay or to come back.
    stay: Option<Stay>,
    /// Until then Windows calls them because the PC woke up. They stay: to the laptop and back again is
    /// worse than either. For the log.
    woke_until: Option<Millis>,
    /// They were in the ears when the PC went to sleep. Then no closed case calls it.
    worn_then: bool,
    /// Auto hand back let them go, and he has not said a word about it since.
    left_alone: bool,
    /// While the app connects by itself: when the card says so.
    card_at: Option<Millis>,
    /// Why the app took the pair, or did not. For the log.
    why: Option<&'static str>,
    /// When a bud was last outside the case.
    out_at: Option<Millis>,
    ear: Ear,
}

impl Engine {
    pub fn new(prefs: Prefs, rules: Rules) -> Self {
        Engine { prefs, tracker: Tracker::new(rules), ..Default::default() }
    }

    /// He changed a setting. A new time for the silence counts from now, or they would go while he looks
    /// at it.
    pub fn prefer(&mut self, now: Millis, prefs: Prefs) {
        let times = |p: Prefs| (p.auto_hand_back, p.unused_minutes, p.silent_minutes);
        if times(std::mem::replace(&mut self.prefs, prefs)) != times(prefs) {
            self.quiet.anew(now);
        }
    }

    pub fn rules(&mut self) -> &mut Rules {
        &mut self.tracker.rules
    }

    pub fn snapshot(&self) -> Snapshot {
        Snapshot {
            pair: self.tracker.pair().copied(),
            audio: self.audio,
            phase: self.phase,
            attempt: if self.phase == Phase::Connecting { self.tries } else { 0 },
            repairing: self.repairing,
            popup: self.popup,
            goes_back: self.prefs.take_turns && self.audio == Audio::Connected,
            holding: self.hold_until.is_some(),
            lingers: self.lingers,
            waits: self.waits,
            // Never while they may be on their way: with two misses before, it was said at once.
            stuck: self.has_another && self.missed + self.waits as u8 > 1 && (self.waits || self.phase != Phase::HandingBack),
            slow_again: self.slow_before,
            taken_at: self.taken_at,
            waiting: self.turns.waiting(),
            wants_ears: self.prefs.pause_on_remove && self.audio == Audio::Connected && (self.playing == Some(true) || self.ear.paused.is_some()),
            wants_usage: self.prefs.auto_hand_back && self.audio == Audio::Connected
                || self.prefs.take_turns && self.audio == Audio::Connected
                || self.takes() && self.audio != Audio::Connected && self.tracker.pair().is_some_and(|p| p.worn() > 0),
        }
    }

    /// A line for the log, once.
    pub fn why(&mut self) -> Option<&'static str> {
        self.why.take()
    }

    /// Why the last frame was ignored is useful in the log, so it is returned.
    pub fn handle(&mut self, now: Millis, input: Input) -> (Vec<Effect>, Option<Refusal>) {
        let mut fx = Vec::new();
        let mut refusal = None;
        match input {
            Input::Frame { address, rssi, advert } => match self.tracker.observe(now, address, rssi, advert) {
                Ok(news) => self.on_pair(now, news, &mut fx),
                Err(r) => refusal = Some(r),
            },
            Input::Audio(audio) => self.on_audio(now, audio, &mut fx),
            Input::Repairing if self.phase == Phase::Connecting => {
                self.repairing = true;
                self.second_way = None;
                self.next_try = Some(now + REPAIR_TIME);
            }
            Input::Repairing => {}
            Input::User(cmd) => self.on_user(now, cmd, &mut fx),
            Input::Link(up) => {
                if up && self.called_off.is_some_and(|t| now < t) {
                    // The sound would follow 0.3 s later.
                    fx.push(Effect::DropLink);
                }
                if up && !self.link && self.phase == Phase::Connecting && !self.repairing {
                    self.ask_again = Some(now + SOUND_AFTER_LINK);
                    self.next_try = self.next_try.map(|t| t.max(now + LINK_DESERVES));
                }
                if up && !self.link {
                    self.link_since = now;
                    self.came_unasked = self.nobody_asked(now);
                    self.owed |= self.came_unasked;
                    if self.came_unasked && self.phase == Phase::HandedBack {
                        // It was this PC that the pair spoke of (16:21:57.012, 10 ms before the link).
                        self.enter(now, Phase::HandingBack);
                    }
                    if self.came_unasked && self.is_shut_away() {
                        // It sleeps in a second or two: no time for the sound, and no need to count.
                        fx.push(Effect::DropLink);
                    } else if self.audio == Audio::Disconnected && (self.came_unasked || self.calls_late(now)) {
                        self.pass_on_at = Some(now + SOUND_FIRST);
                    }
                }
                if !up {
                    self.pass_on_at = None;
                    self.came_unasked = false;
                    if self.phase == Phase::Disconnecting && self.audio != Audio::Connected {
                        // It had come without the sound.
                        self.enter(now, Phase::HandingBack);
                    }
                }
                self.link = up;
                self.held_since = self.held_since.filter(|_| !up);
            }
            Input::Playing(on) => {
                // The first word is how things are. Only after that is something a start.
                let before = self.playing.replace(on);
                let news = before.is_some();
                if on && self.audio == Audio::Connected && self.elsewhere.is_none() {
                    (self.played_here, self.played_since) = (true, true);
                }
                if on && !self.resumed.take().is_some_and(|t| now < t + PLAY_FOLLOWS) {
                    // The user's from now on, not the app's to start again.
                    self.started_at = Some(now);
                    self.ear.paused = None;
                    self.left_at = None;
                    let wavers = !self.prefs.take_turns && self.let_go_at.is_some_and(|t| now < t + PLAYER_WAVERS);
                    if news && !wavers && !self.stays_after_all(now) && self.may_start() {
                        self.turns.started(now, Start::Media);
                    }
                }
                let own = self.let_go_at.is_some_and(|t| now < t + OWN_PAUSE);
                self.turns.playing(now, on, own);
                self.quiet.playing(now, on);
            }
            Input::Elsewhere(on) => {
                self.elsewhere = if on { self.elsewhere.or(Some(now)) } else { None };
                self.turns.plays_elsewhere(now, on);
            }
            Input::Usage(usage) => {
                if self.audio == Audio::Connected && usage.is_some_and(|u| u.sound) {
                    (self.played_here, self.played_since) = (true, true);
                }
                self.turns.used(now, usage);
                self.quiet.used(now, usage);
            }
            Input::Iphone(says) => {
                let here = self.audio == Audio::Connected && self.phase == Phase::Idle && self.prefs.take_turns;
                if self.turns.heard_iphone(now, says, here.then_some(self.turned_at.unwrap_or(0))) {
                    self.why = Some("back to the iPhone: something started there");
                    self.give_back(now, &mut fx);
                }
            }
            Input::PhoneInUse { plays } => {
                let settled = self.audio == Audio::Connected && self.phase == Phase::Idle && self.prefs.take_turns;
                if settled && self.ear.paused.is_none() && self.played_since && self.turns.quiet_for(now, if plays { PHONE_PLAYS } else { PHONE_IN_HAND }) {
                    self.why = Some("quiet here, and the iPhone is in use: they go back");
                    self.give_back(now, &mut fx);
                }
            }
            Input::Hands(last) => {
                self.quiet.hands(now, last);
                self.stays_or_goes(now, last, &mut fx);
            }
            Input::Listening => self.settle_until = now + LISTENING_SETTLE,
            Input::Awake => {
                // Windows does not always say that it goes to sleep.
                self.asleep = false;
                match &mut self.stay {
                    Some(s) => drop(s.until.get_or_insert(now + BACK_AFTER_SLEEP)),
                    None => self.not_by_waking(now),
                }
            }
            Input::Ending => self.leave_them(now, &mut fx),
            Input::Sleeping | Input::RadioReset | Input::RadioOn | Input::OtherPair | Input::Slept => {
                if matches!(input, Input::Sleeping) {
                    self.leave_them(now, &mut fx);
                }
                self.stay = match input {
                    // Told of the sleep, what is known from then counts: meanwhile Windows let go of them.
                    Input::Slept if self.asleep => self.stay.take(),
                    Input::Sleeping | Input::Slept if self.stays_here() => Some(Stay { kept: true, ..Stay::default() }),
                    Input::Sleeping | Input::Slept if self.comes_back() => Some(Stay::default()),
                    Input::Sleeping => None,
                    Input::OtherPair => None,
                    _ => self.stay.take(),
                };
                let click = matches!(input, Input::RadioOn) && self.phase == Phase::Connecting && !self.turns.taking;
                self.hold_until = None;
                // Bluetooth that goes off is no waking up: the app does that itself, for the sleep.
                self.asleep |= matches!(input, Input::Sleeping);
                self.tracker.forget();
                self.ear = Ear::default();
                self.out_at = None;
                self.pass_on_until = None;
                self.no_calls_until = None;
                self.pass_on_at = None;
                self.came_unasked = false;
                self.opened_at = None;
                self.came_late = None;
                match input {
                    Input::RadioOn => {
                        self.slow_before = false;
                        // After a sleep Bluetooth comes later than the PC, and only now they can be heard.
                        let anew = |t: &mut Option<Millis>, by: Millis| *t = t.filter(|t| now < *t).map(|_| now + by).or(*t);
                        anew(&mut self.woke_until, WINDOWS_CALLS);
                        self.stay.iter_mut().for_each(|s| anew(&mut s.until, BACK_AFTER_SLEEP));
                    }
                    Input::Sleeping => self.woke_until = None,
                    Input::Slept if self.stay.is_none() => self.not_by_waking(now),
                    Input::OtherPair => (self.woke_until, self.left_alone) = (None, false),
                    _ => {}
                }
                self.both_out_since = None;
                self.first_in_at = None;
                self.fetches = false;
                self.fetch_at = None;
                self.used = false;
                self.fresh = None;
                self.link = false;
                self.left_at = None;
                self.lost_at = None;
                self.turned_at = None;
                self.called_off = None;
                self.turns = if matches!(input, Input::OtherPair) {
                    self.played_here = false;
                    (self.owed, self.has_another, self.missed) = (false, false, 0);
                    self.audio = Audio::NotPaired;
                    Turns::new(self.playing == Some(true), self.elsewhere.is_some())
                } else {
                    self.turns.after_a_break(self.audio == Audio::Connected)
                };
                self.quiet.forget();
                self.enter(now, Phase::Idle);
                if click && self.audio == Audio::Disconnected {
                    self.connect(now, &mut fx);
                } else {
                    self.hide(&mut fx);
                }
            }
            Input::Tick => {}
        }
        self.on_time(now, &mut fx);
        self.mind_the_door(now, &mut fx);
        (fx, refusal)
    }

    /// While they are put away or taken out, this PC takes no calls: from the closed case the pair
    /// calls whoever had it last, and is awake for only 4 to 6 s. Taken and cut again, it was asleep
    /// before it turned to the iPhone, twice of twice (laptop test 5).
    ///
    /// Asleep, nobody can pass them on. If they are owed to the iPhone, Bluetooth is off meanwhile:
    /// Windows refused the milder way every time, and the sleeping laptop took them
    /// (laptop test 6). But not while they are worn: on again after the sleep, Windows called
    /// them each time, and Connect was slow after it (laptop test 9). Connected and to stay, they may come back if the link breaks.
    fn mind_the_door(&mut self, now: Millis, fx: &mut Vec<Effect>) {
        let unwanted = self.audio == Audio::Disconnected && !self.trying() && self.no_calls_until.is_some_and(|t| now < t);
        let asleep = self.asleep && !self.needs_bluetooth;
        let stay = (self.audio == Audio::Connected || self.stay.is_some_and(|s| s.kept)) && !self.owed;
        let door = if asleep && (self.door == Door::Off || self.owed && self.has_another && !self.worn_then) {
            Door::Off
        } else if asleep && !stay || unwanted {
            Door::Shut
        } else {
            Door::Open
        };
        if std::mem::replace(&mut self.door, door) != door {
            fx.push(match door {
                Door::Off => Effect::RadioOff,
                Door::Shut => Effect::ShutDoor,
                Door::Open => Effect::OpenDoor,
            });
        }
    }

    /// The PC sleeps or ends in a moment, and later there is nobody to let go. So at once, however short
    /// they have been here, and worn or not.
    fn leave_them(&mut self, now: Millis, fx: &mut Vec<Effect>) {
        self.worn_then = self.tracker.pair().is_some_and(|p| p.worn() > 0);
        let asked = self.hold_until.take().is_some();
        let here = self.audio == Audio::Connected && self.phase != Phase::Disconnecting;
        if asked || here && self.prefs.hand_back_on_sleep {
            if !asked {
                self.why = Some("this PC sleeps or ends: they go back");
            }
            (self.owed, self.quietly) = (true, false);
            self.ask_to_let_go(now, fx);
        } else if self.prefs.hand_back_on_sleep && (self.trying() || self.link && self.audio == Audio::Disconnected) {
            // On their way here.
            self.owed = true;
            fx.push(Effect::DropLink);
        }
    }

    /// He switched the hand back for a sleep off, and they are in use here, or were before a nap.
    fn stays_here(&self) -> bool {
        !self.prefs.hand_back_on_sleep && (self.is_used_here() || self.stay.is_some_and(|s| s.kept))
    }

    /// He wants back what was here before the sleep, or what left only because nobody was at the PC.
    fn comes_back(&self) -> bool {
        self.prefs.back_on_wake && (self.is_used_here() || self.stay.is_some() || self.left_alone)
    }

    fn is_used_here(&self) -> bool {
        self.audio == Audio::Connected && self.phase != Phase::Disconnecting && !self.is_shut_away()
    }

    /// From now on, what comes here comes because the PC woke up.
    fn not_by_waking(&mut self, now: Millis) {
        self.woke_until = Some(now + WINDOWS_CALLS);
        self.passed_on = 0;
    }

    /// Windows drops them when it sleeps, and then the iPhone takes them (twice of twice on 12-29). Awake
    /// again this PC calls them back, if he wants that, but never out of music or a call.
    fn back_after_sleep(&mut self, now: Millis, fx: &mut Vec<Effect>) {
        let Some(Stay { until: Some(until), free_since, busy_since, .. }) = self.stay else { return };
        if self.audio == Audio::Connected && self.owed && now < until {
            // Handed back for the sleep. That they are here is the last word from before it.
            return;
        }
        if self.audio == Audio::Connected && self.turned_at.is_none() && now < until {
            // The same, if Windows did not say that it goes to sleep.
            return;
        }
        if self.audio != Audio::Disconnected || self.trying() || now >= until || !self.prefs.back_on_wake {
            self.stay = None;
            return;
        }
        // Not heard since it woke up, or since Bluetooth was switched: what was heard before is over.
        let Some(p) = self.tracker.pair() else {
            self.stay = self.stay.map(|s| Stay { free_since: None, ..s });
            return;
        };
        let worn = p.worn() > 0 || !self.says_worn();
        let free_since = match p.link {
            Link::Music | Link::Call | Link::Ringing | Link::HangingUp => {
                let since = busy_since.unwrap_or(p.last_seen);
                if p.last_seen < since + STILL_PLAYS {
                    self.stay = self.stay.map(|s| Stay { free_since: None, busy_since: Some(since), ..s });
                    return;
                }
                self.why = Some("awake again, but the other device plays or calls: they stay there");
                self.stay = None;
                self.not_by_waking(now);
                return;
            }
            Link::Idle | Link::Disconnected if worn => Some(free_since.unwrap_or(now)),
            _ => None,
        };
        if p.both_in_case {
            self.stay = None;
        } else if free_since.is_some_and(|t| now >= t + NOBODY_PLAYS) {
            self.stay = None;
            self.why = Some("awake again: they were here before the sleep, and come back");
            self.connect(now, fx);
        } else {
            self.stay = self.stay.map(|s| Stay { free_since, busy_since: None, ..s });
        }
    }

    fn is_shut_away(&self) -> bool {
        self.tracker.pair().is_some_and(|p| p.both_in_case && p.lid == Lid::Closed)
    }

    fn enter(&mut self, now: Millis, phase: Phase) {
        if self.phase == Phase::HandingBack {
            match phase {
                // Later than that, he may have picked them there himself. That did not help the next one.
                Phase::HandedBack if !self.waits => self.missed = 0,
                Phase::HandedBack => {}
                _ if self.waits => self.missed = self.missed.saturating_add(1),
                _ => {}
            }
        }
        self.phase = phase;
        self.phase_since = now;
        self.next_try = None;
        self.second_way = None;
        self.ask_again = None;
        self.repairing = false;
        self.seen_free = false;
        self.held_frames = 0;
        self.held_since = None;
        (self.lingers, self.waits) = (false, false);
        self.card_at = None;
        self.hold_until = None;
        if !self.trying() {
            self.turns.taking = false;
        }
    }

    fn hide(&mut self, fx: &mut Vec<Effect>) {
        self.popup_closes = None;
        if std::mem::take(&mut self.popup) {
            fx.push(Effect::HidePopup);
        }
    }

    /// The card goes at `at`, or earlier if that was already planned.
    fn hide_by(&mut self, at: Millis) {
        if self.popup {
            self.popup_closes = Some(self.popup_closes.map_or(at, |t| t.min(at)));
        }
    }

    /// Is the other device in a call, or ringing? With the link up it can be this PC's own call.
    fn call_elsewhere(&self, now: Millis) -> bool {
        self.audio != Audio::Connected
            && self.tracker.pair().is_some_and(|p| match p.link {
                Link::Ringing => true,
                Link::Call => !self.link || now >= self.link_since + OWN_CALL || self.turns.silent_here(),
                _ => false,
            })
    }

    /// Do these headphones say whether they are worn?
    fn says_worn(&self) -> bool {
        let model = self.tracker.pair().map(|p| p.model).or(self.tracker.rules.model);
        models::of(model.unwrap_or_default()).wear != Wear::Unknown
    }

    /// Connecting, or saying why that did not work.
    fn trying(&self) -> bool {
        matches!(self.phase, Phase::Connecting | Phase::ConnectFailed | Phase::CallElsewhere)
    }

    fn on_pair(&mut self, now: Millis, News { pair, lid, ears, stowed }: News, fx: &mut Vec<Effect>) {
        let trying = self.trying();
        match lid {
            // It stood open before this app, or the PC, woke up.
            Some(Change::Opened) if now < self.settle_until => {}
            Some(Change::Opened) => self.on_opened(now, &pair, fx),
            Some(Change::Closed) => {
                // Whatever was put away is away now.
                self.out_at = None;
                self.fetches &= !pair.both_in_case;
                if trying && pair.both_in_case {
                    // The user changed their mind. For some seconds the pair can still be called
                    // out of the closed case (1495 s): then it goes on to the iPhone.
                    self.enter(now, Phase::Idle);
                    self.expect_it(now + STILL_CALLING);
                }
                // Taken out first, the card waits for his click.
                self.hide_by(now + if pair.both_in_case { POPUP_AFTER_CLOSING } else { POPUP_AFTER_WEARING });
            }
            None => {}
        }
        if pair.worn() > 0 || !pair.any_in_case {
            self.out_at = Some(now);
        }
        if pair.worn() > 0 && !trying && self.audio != Audio::Connected {
            self.hide_by(now + POPUP_AFTER_WEARING);
        }

        // With a link to this PC it is this PC that has them, or is about to.
        if matches!(self.phase, Phase::HandingBack | Phase::Released) && !self.link {
            self.on_hand_back(now, pair.link);
        }
        if pair.any_in_case {
            if self.both_out_since.take().is_some_and(|t| now >= t + OUT_BEFORE) && self.audio == Audio::Connected {
                self.first_in_at = Some(now);
            }
        } else {
            self.both_out_since.get_or_insert(now);
        }
        self.who_played(now, pair.link);
        self.who_has_them(now, &pair);
        self.fetch(now, &pair);
        self.used |= !pair.both_in_case;
        let may_go = self.phase == Phase::Idle || self.hold_until.is_some();
        if stowed && !self.stays_for_the_case() && self.audio == Audio::Connected && may_go && (self.used || pair.lid == Lid::Closed) {
            // Now, while they are awake: shut in the case they sleep after 4 to 6 s, and then call
            // whoever had them last.
            self.why = Some("both are in the case: they go back");
            self.put_away(now, fx);
        }
        let settled = self.turned_at.is_none_or(|t| now >= t + SETTLE);
        if self.phase == Phase::Connecting && self.turns.taking && pair.link == Link::Music && settled && !self.prefs.take_from_music {
            // Started there after it started here, and the last one counts.
            self.why = Some("not taken after all: music started on the other device");
            self.enter(now, Phase::Idle);
            self.called_off = Some(now + STILL_CALLING);
            fx.push(Effect::DropLink);
            self.hide(fx);
        }
        self.turns.heard(pair.link);
        if pair.both_in_case {
            self.turns.trust_again();
            self.left_alone = false;
        }
        self.on_ear(now, &pair, ears, fx);
    }

    /// The user wants them back here after the case, for this PC played last.
    fn stays_for_the_case(&self) -> bool {
        self.prefs.back_to_last && self.played_here
    }

    fn who_played(&mut self, now: Millis, link: Link) {
        // Right after letting go the pair still speaks of this PC's sound.
        let settled = self.turned_at.is_none_or(|t| now >= t + SETTLE);
        if self.audio != Audio::Connected && !self.link && settled && matches!(link, Link::Music | Link::Call | Link::Ringing) {
            self.played_here = false;
        }
    }

    /// Did another device take them since this PC let go?
    fn who_has_them(&mut self, now: Millis, pair: &Pair) {
        if self.is_shut_away() {
            self.missed = 0;
        }
        let away = self.audio == Audio::Disconnected && !self.link && !self.trying();
        let settled = self.turned_at.is_none_or(|t| now >= t + SETTLE);
        if away && settled && pair.link.held_by_a_device() {
            (self.owed, self.has_another) = (false, true);
        }
    }

    /// Something was started here before they left: then they stay.
    fn stays_after_all(&mut self, now: Millis) -> bool {
        if self.hold_until.is_none() || !self.takes() {
            return false;
        }
        self.keep(now, "something starts here: they stay");
        self.turns.borrowed = true;
        true
    }

    fn keep(&mut self, now: Millis, why: &'static str) {
        self.why = Some(why);
        self.enter(now, Phase::Idle);
        (self.owed, self.left_alone) = (false, false);
        (self.left_at, self.woke_until) = (None, None);
    }

    /// Out of the case, with this PC as the last one that played. The iPhone may be quicker.
    fn fetch(&mut self, now: Millis, pair: &Pair) {
        self.fetches &= self.prefs.back_to_last && self.can_ask();
        let nobody = self.fetches && pair.worn() > 0 && (self.link || !pair.link.held_by_a_device());
        self.fetch_at = if nobody { self.fetch_at.or(Some(now + NOBODY_COMES)) } else { None };
    }

    /// The first one lies in the case, and the other one is on its way, or nothing plays here. Now,
    /// and not when both are in: the iPhone needs the time until the lid is shut.
    fn being_put_away(&self, now: Millis) -> bool {
        let settled = self.phase == Phase::Idle && self.fresh.is_none() || self.hold_until.is_some();
        self.audio == Audio::Connected
            && settled
            && !self.stays_for_the_case()
            && self.first_in_at.is_some_and(|t| now < t + PUTTING_AWAY)
            && (self.ear.worn == 0 && self.says_worn() || self.prefs.take_turns && self.turns.has_just_stopped(now) || self.hold_until.is_some())
    }

    /// Whatever connects before `until` is nobody's wish.
    fn expect_it(&mut self, until: Millis) {
        self.pass_on_until = Some(until);
        self.no_calls_until = Some(until);
        self.passed_on = 0;
    }

    fn nobody_asked(&self, now: Millis) -> bool {
        self.pass_on_until.is_some_and(|t| now < t) && self.passed_on < PASS_ON_TIMES && !self.trying()
    }

    /// A link so long after the opening is nobody's wish if no sound comes with it.
    fn calls_late(&self, now: Millis) -> bool {
        self.opened_at.is_some_and(|t| now < t + CALLS_LATE) && self.passed_on < PASS_ON_TIMES && !self.trying() && !self.fetches
    }

    /// They came late and unasked. If he may have wanted it, they stay.
    fn stays_or_goes(&mut self, now: Millis, touched: Option<Millis>, fx: &mut Vec<Effect>) {
        if self.came_late.is_none_or(|t| now < t) {
            return;
        }
        self.came_late = None;
        let clicked = touched.is_none_or(|t| now < t + A_CLICK_AGO);
        if !clicked && self.playing != Some(true) && self.audio == Audio::Connected && self.phase == Phase::Idle {
            self.pass_on(now, fx);
        }
    }

    fn pass_on(&mut self, now: Millis, fx: &mut Vec<Effect>) {
        self.why = Some("they came by themselves: on to the iPhone");
        self.passed_on += 1;
        self.pass_on_at = None;
        self.came_unasked = false;
        // If it comes again: also then.
        self.pass_on_until = Some(now + COMES_BY_ITSELF);
        self.no_calls_until = self.pass_on_until;
        self.turns.borrowed = false;
        self.let_go(now, true, fx);
        self.left_at = None;
    }

    fn on_opened(&mut self, now: Millis, pair: &Pair, fx: &mut Vec<Effect>) {
        self.opened_at = Some(now);
        self.fetches = self.stays_for_the_case() && self.can_ask();
        if self.audio == Audio::Disconnected && !self.trying() && !self.fetches {
            self.expect_it(now + COMES_BY_ITSELF);
            if self.link {
                self.pass_on_at = Some(now + SOUND_FIRST);
            }
        }
        if self.popup {
            // Closed and opened again before the card was gone: it stays.
            if !self.trying() {
                self.popup_closes = Some(now + POPUP_MAX);
            }
            return;
        }
        let putting_away = pair.worn() > 0 || self.out_at.is_some_and(|t| now < t + PUT_AWAY);
        let here = self.audio == Audio::Connected && self.phase != Phase::Disconnecting;
        if self.prefs.popup && !here && self.phase != Phase::Connecting && !putting_away {
            self.popup = true;
            self.popup_closes = Some(now + POPUP_MAX);
            fx.push(Effect::ShowPopup);
        }
    }

    /// Has another device picked the pair up? The clear sign is "nobody has it" followed by
    /// "somebody has it". The first half can go unheard, so later on the second is enough.
    fn on_hand_back(&mut self, now: Millis, link: Link) {
        match link {
            Link::Disconnected => {
                self.seen_free = true;
                self.held_frames = 0;
            }
            l if l.held_by_a_device() => self.held_frames += 1,
            _ => {}
        }
        let settled = now >= self.phase_since + HAND_BACK_SETTLE;
        if link == Link::Disconnected {
            self.held_since = None;
        } else if self.held_frames > 0 && (self.seen_free || (settled && self.held_frames >= 2)) {
            self.held_since.get_or_insert(now);
        }
        if !settled && !self.seen_free {
            self.held_frames = 0;
        }
    }

    fn on_ear(&mut self, now: Millis, pair: &Pair, ears: Reading, fx: &mut Vec<Effect>) {
        let worn = pair.worn();
        let cased = pair.cased();
        if self.ear.paused.is_some_and(|p| cased > p.cased) {
            // Put away: coming back later is a new session, not a return.
            self.ear.paused = None;
        }
        let late = ears.hearsay && worn < self.ear.worn && self.started_at.is_some_and(|t| now < t + LATE_NEWS);
        if worn == self.ear.worn {
            self.ear.candidate = None;
            if ears.back {
                self.ears_back(now, worn, fx);
            }
        } else if !ears.sure || late {
            self.ear.worn = worn;
            self.ear.candidate = None;
            if let Some(p) = &mut self.ear.paused {
                p.settled = worn >= p.worn;
            }
        } else {
            let calm = self.ear.changed.is_none_or(|t| now >= t + EAR_CALM);
            match self.ear.candidate {
                Some((w, _)) if w == worn => self.commit_ear(now, worn, cased, fx),
                _ if calm => self.commit_ear(now, worn, cased, fx),
                _ => self.ear.candidate = Some((worn, now)),
            }
        }
    }

    fn commit_ear(&mut self, now: Millis, worn: u8, cased: u8, fx: &mut Vec<Effect>) {
        let before = self.ear.worn;
        self.ear.worn = worn;
        self.ear.changed = Some(now);
        self.ear.candidate = None;
        if self.audio != Audio::Connected {
            self.ear.paused = None;
            return;
        }
        if worn < before {
            // Going from one bud to none after a pause keeps the first pause.
            if self.prefs.pause_on_remove && self.ear.paused.is_none_or(|p| p.settled) {
                self.ear.paused = Some(Paused { at: now, worn: before, cased, settled: false, played: self.playing != Some(false) });
                fx.push(Effect::PauseMedia);
            }
        } else {
            if before == 0 {
                // Just put in: the user is about to play something.
                self.turns.count_anew(now);
                self.quiet.anew(now);
            }
            self.ears_back(now, worn, fx);
        }
    }

    /// As many are worn as before the pause: go on.
    fn ears_back(&mut self, now: Millis, worn: u8, fx: &mut Vec<Effect>) {
        if let Some(p) = self.ear.paused
            && worn >= p.worn
        {
            self.ear.paused = None;
            // On its way into the case a bud says "in the ear" for a moment (16:31:41.653: the video
            // went on in the middle of the hand back).
            let leaving = self.phase != Phase::Idle || self.first_in_at.is_some_and(|t| now < t + PUTTING_AWAY);
            if p.played && !leaving && self.prefs.resume_on_return && now.saturating_sub(p.at) <= RESUME_WINDOW {
                self.resume(now, fx);
            }
        }
    }

    fn resume(&mut self, now: Millis, fx: &mut Vec<Effect>) {
        self.turns.count_anew(now);
        self.resumed = Some(now);
        fx.push(Effect::ResumeMedia);
    }

    fn on_audio(&mut self, now: Millis, audio: Audio, fx: &mut Vec<Effect>) {
        if audio == self.audio {
            return;
        }
        let before = std::mem::replace(&mut self.audio, audio);
        let was_here = before == Audio::Connected;
        self.came_late = (audio == Audio::Connected && before == Audio::Disconnected && self.calls_late(now)).then_some(now + PLAYS_SOON);
        self.pass_on_at = None;
        self.first_in_at = None;
        self.played_since = audio == Audio::Connected && self.playing == Some(true);
        self.played_here |= self.played_since;
        let unasked = std::mem::take(&mut self.came_unasked);
        self.used = self.tracker.pair().is_some_and(|p| !p.both_in_case);
        // Finding it connected at the start is no change.
        if was_here || before == Audio::Disconnected {
            self.turned_at = Some(now);
        }
        let borrowed = std::mem::take(&mut self.turns.borrowed);
        if audio == Audio::NotPaired {
            // Removed in Windows. Nothing here can go on.
            self.fresh = None;
            self.enter(now, Phase::Idle);
        }
        match (audio, self.phase) {
            (Audio::Connected, Phase::HandingBack) if now < self.phase_since + CAME_BACK && self.tries < DISCONNECT_TRIES => {
                self.enter(now, Phase::Disconnecting);
                self.tries += 1;
                self.passed_on += 1;
                self.next_try = Some(now + DISCONNECT_RETRY);
                self.ask_to_let_go(now, fx);
            }
            (Audio::Connected, _) if self.called_off.is_some_and(|t| now < t) => fx.push(Effect::DropLink),
            // Put in the case, opened again: it calls the last one that had it.
            (Audio::Connected, _) if self.nobody_asked(now) || unasked && !self.trying() => self.pass_on(now, fx),
            (Audio::Connected, phase) => {
                if !self.trying() && self.woke_until.take().is_some_and(|t| now < t) {
                    self.why = Some("Windows connected them because the PC woke up: they stay here");
                }
                (self.owed, self.left_alone) = (false, false);
                // Asked for here, also when it took longer than we waited, or connected by Windows.
                let asked = self.trying();
                if let Some(t) = self.clicked_at.take().filter(|_| asked) {
                    self.slow_before = now >= t + SLOW;
                }
                let taken = self.turns.taking;
                self.turns.borrowed = taken;
                self.wanted_here = asked && !taken;
                self.turns.count_anew(now);
                self.quiet.anew(now);
                let dropout = self.lost_at.take().is_some_and(|t| now < t + DROPOUT);
                self.fresh = (phase == Phase::Connecting).then_some((now, self.tries));
                self.enter(now, Phase::Idle);
                if self.fresh.is_none() {
                    self.learn_color(fx);
                }
                // When Windows connects by itself later on, nobody expects music.
                let window = if taken { GO_ON } else { RESUME_WINDOW };
                let went_on = self.left_at.take().filter(|t| (asked || dropout) && now.saturating_sub(*t) <= window);
                if let Some(at) = went_on {
                    let (worn, cased) = self.tracker.pair().map_or((0, 0), |p| (p.worn(), p.cased()));
                    if worn > 0 || !self.says_worn() {
                        self.resume(now, fx);
                    } else {
                        // Connected from the case: go on when the first one is in the ear.
                        self.ear.paused = Some(Paused { at, worn: 1, cased, settled: false, played: true });
                    }
                }
                self.popup_closes = self.popup.then_some(now + POPUP_AFTER_CONNECT);
            }
            (_, Phase::Disconnecting) => {
                self.ear.paused = None;
                if self.hold_until.is_some() && self.playing != Some(false) {
                    // Gone before the app let go, and what started meanwhile goes on over the speakers.
                    fx.push(Effect::PauseLost);
                }
                self.enter(now, Phase::HandingBack);
                // Asked for already, with the rest. If the link came back up in between, the pair
                // would stay half connected here, and the iPhone would wait.
                fx.push(Effect::DropLink);
            }
            _ => {
                self.ear.paused = None;
                let shut = self.tracker.pair().is_some_and(|p| p.both_in_case && p.lid == Lid::Closed);
                if let Some((_, tries)) = self.fresh.take().filter(|_| !shut) {
                    // There for a moment and gone: ask again soon.
                    self.enter(now, Phase::Connecting);
                    self.turns.taking = borrowed;
                    self.tries = tries;
                    self.next_try = Some(now + CONNECT_STABLE);
                    self.popup_closes = None;
                }
                if was_here {
                    // Out of range, taken by the other device, Bluetooth off, put away unheard.
                    // Windows goes on playing over its own speakers.
                    self.lost_at = Some(now);
                    self.left_at = (self.playing != Some(false)).then_some(now);
                    if self.prefs.pause_on_remove {
                        fx.push(Effect::PauseLost);
                    }
                }
            }
        }
    }

    fn learn_color(&mut self, fx: &mut Vec<Effect>) {
        if let Some(c) = self.tracker.pair().and_then(|p| p.color)
            && self.tracker.rules.color != Some(c)
        {
            self.tracker.rules.color = Some(c);
            fx.push(Effect::LearnColor(c));
        }
    }

    fn on_user(&mut self, now: Millis, cmd: Command, fx: &mut Vec<Effect>) {
        let meant_the_other = self.turned_at.is_some_and(|t| now < t + SAME_CLICK);
        match cmd {
            Command::Connect => {
                self.asleep = false;
                if self.audio != Audio::Disconnected || meant_the_other {
                    return;
                }
                self.turns.trust_again();
                self.turns.taking = false;
                if self.phase != Phase::Connecting {
                    self.connect(now, fx);
                }
            }
            Command::Disconnect => {
                if self.audio != Audio::Connected || self.phase == Phase::Disconnecting || meant_the_other {
                    return;
                }
                self.turns.trust_again();
                self.turns.sent_back();
                (self.left_alone, self.stay) = (false, None);
                self.hand_back(now, fx);
                self.left_at = Some(now);
            }
            Command::DismissPopup => self.hide(fx),
        }
    }

    fn connect(&mut self, now: Millis, fx: &mut Vec<Effect>) {
        self.call_known = self.call_elsewhere(now);
        self.called_off = None;
        self.enter(now, Phase::Connecting);
        self.clicked_at = Some(now);
        self.tries = 1;
        self.next_try = Some(now + CONNECT_RETRY);
        self.second_way = Some(now + SECOND_WAY);
        // The result decides when the card goes, not the clock.
        self.popup_closes = None;
        self.pass_on_until = None;
        self.woke_until = None;
        self.no_calls_until = None;
        self.pass_on_at = None;
        self.came_unasked = false;
        self.fetches = false;
        self.fetch_at = None;
        fx.push(Effect::ConnectAudio);
    }

    /// Lets go of them, worn: now, or as soon as they have been here for long enough. What plays is
    /// paused now in either case.
    fn hand_back(&mut self, now: Millis, fx: &mut Vec<Effect>) {
        // Here since before the app, or the PC, woke up: long enough.
        let until = self.turned_at.map_or(0, |t| t + STAY);
        if now >= until {
            return self.let_go(now, false, fx);
        }
        self.why.get_or_insert("handed back, but they came only now: they go when they have been here for 16 s");
        self.enter(now, Phase::Disconnecting);
        self.hold_until = Some(until);
        self.fresh = None;
        self.quietly = false;
        self.let_go_at = Some(now);
        fx.push(Effect::PauseMedia);
    }

    /// The case does not wait: shut, they are asleep in seconds.
    fn put_away(&mut self, now: Millis, fx: &mut Vec<Effect>) {
        self.gives_back(now);
        self.let_go(now, false, fx);
        self.expect_it(now + CALLS_FROM_CASE);
        self.passed_on = 1;
        self.left_at = None;
    }

    fn let_go(&mut self, now: Millis, quietly: bool, fx: &mut Vec<Effect>) {
        self.owed = true;
        if !quietly {
            // Back here by itself a moment later, even if the iPhone had them in between: on again.
            // Three times in all: this one counts.
            self.pass_on_until = Some(now + CALLS_BACK);
            self.passed_on = 1;
        }
        self.enter(now, Phase::Disconnecting);
        self.tries = 1;
        self.next_try = Some(now + DISCONNECT_RETRY);
        self.fresh = None;
        self.quietly = quietly;
        self.ask_to_let_go(now, fx);
    }

    fn ask_to_let_go(&mut self, now: Millis, fx: &mut Vec<Effect>) {
        if self.quietly {
            fx.push(Effect::PassOn);
        } else {
            self.let_go_at = Some(now);
            fx.push(Effect::HandBack);
        }
    }

    // ---- taking turns with the iPhone, by itself

    /// Something that starts here now is a reason to take the pair, if the rest allows it.
    fn may_start(&self) -> bool {
        let away = self.audio == Audio::Disconnected || self.phase == Phase::Disconnecting;
        self.takes() && away && !self.trying()
    }

    /// What starts here can fetch them: all of it, or only music and videos.
    fn takes(&self) -> bool {
        self.prefs.take_turns || self.prefs.take_for_media
    }

    fn can_ask(&self) -> bool {
        self.audio == Audio::Disconnected && !self.trying() && self.phase != Phase::Disconnecting
    }

    fn take(&mut self, now: Millis, what: Start, fx: &mut Vec<Effect>) {
        self.why = Some(match what {
            Start::Media => "taking the pair: something plays here",
            Start::Call => "taking the pair: a call started here",
            Start::AfterCall => "taking the pair again: the call on the iPhone is over",
        });
        self.connect(now, fx);
        self.turns.taking = true;
        // What the user started now plays on, from the speakers until the pair is here: the picture
        // must not freeze. What stopped for a call on the iPhone goes on when they are back, and what
        // was started in the very moment they went back, and paused with it.
        let paused = what == Start::AfterCall || self.gave_back_at.is_some_and(|t| now < t + IN_THAT_MOMENT);
        self.left_at = paused.then_some(now);
        self.card_at = Some(now + SHOW_CARD);
    }

    fn gives_back(&mut self, now: Millis) {
        self.turns.borrowed = false;
        self.turns.gave_back();
        self.gave_back_at = Some(now);
    }

    fn give_back(&mut self, now: Millis, fx: &mut Vec<Effect>) {
        self.gives_back(now);
        self.hand_back(now, fx);
        self.left_at = None;
    }

    fn goes_back_at(&self) -> Option<Millis> {
        let settled = self.audio == Audio::Connected && self.phase == Phase::Idle && self.fresh.is_none();
        let quiet = self.turns.quiet_at().filter(|_| settled && self.prefs.take_turns)?;
        // The user asked for them, and is still looking for what to play.
        let quiet = match self.turned_at.filter(|_| self.wanted_here && !self.played_since) {
            Some(came) => quiet.max(came + UNTIL_IT_PLAYS),
            None => quiet,
        };
        // A bud is out: the user is about to go on.
        Some(self.ear.paused.map_or(quiet, |p| quiet.max(p.at + RESUME_WINDOW)))
    }

    /// The times for Auto hand back, while they can be over. The case, a sleep and the button go first.
    fn times(&self) -> Option<Times> {
        let settled = self.audio == Audio::Connected && self.phase == Phase::Idle && self.fresh.is_none();
        (self.prefs.auto_hand_back && settled).then_some(Times { unused: self.prefs.unused_minutes.max(1), silent: self.prefs.silent_minutes.max(1) })
    }

    /// What happens next depends on the Bluetooth link: look at it often. With the sound here there is no
    /// need, for the sound tells of its end by itself.
    pub fn wants_link(&self, now: Millis) -> bool {
        let let_go = matches!(self.phase, Phase::Disconnecting | Phase::DisconnectFailed);
        let away = self.audio == Audio::Disconnected && (self.link || self.phase == Phase::HandingBack || self.trying());
        let may_come = self.audio == Audio::Disconnected && self.opened_at.is_some_and(|t| now < t + CALLS_LATE);
        let_go || away || may_come
    }

    /// Say now when the mouse or the keyboard was used last: [`Input::Hands`].
    pub fn asks_for_hands(&self, now: Millis) -> bool {
        self.came_late.is_some_and(|t| now >= t) || self.times().is_some_and(|t| self.quiet.asks_for_hands(now, t))
    }

    fn of_no_use_at(&self) -> Option<Millis> {
        let settled = self.audio == Audio::Connected && self.phase == Phase::Idle && self.turns.borrowed;
        self.elsewhere.filter(|_| settled).map(|t| t.max(self.turned_at.unwrap_or(0)) + MOVES_OVER)
    }

    fn take_turns(&mut self, now: Millis, fx: &mut Vec<Effect>) {
        // Also when it was switched off meanwhile: the connection is still on its way.
        if self.card_at.is_some_and(|t| now >= t) {
            self.card_at = None;
            if self.prefs.popup && !std::mem::replace(&mut self.popup, true) {
                self.popup_closes = None;
                fx.push(Effect::ShowPopup);
            }
        }
        if !self.takes() {
            // As if this did not exist.
            self.turns = Turns::new(self.playing == Some(true), self.elsewhere.is_some());
            return;
        }
        let call = self.turns.call_begins(now) && self.prefs.take_turns;
        if call && !self.stays_after_all(now) && self.may_start() {
            self.turns.started(now, Start::Call);
        }
        if self.trying() || (self.audio == Audio::Connected && self.phase != Phase::Disconnecting) {
            self.turns.fulfilled();
        }
        if self.can_ask() {
            let only_media = !self.prefs.take_turns;
            match self.turns.ask(now, self.tracker.pair(), self.turned_at, self.prefs.take_from_music) {
                Some(Answer::Take(_)) if only_media && self.turns.is_listening(now) => {
                    self.why = Some("something plays here, but a program listens or just did: not taken");
                }
                Some(Answer::Take(what)) => self.take(now, what, fx),
                Some(Answer::Leave(why)) => self.why = Some(why),
                Some(Answer::Wait) | None => {}
            }
        }
        if self.of_no_use_at().is_some_and(|t| now >= t) {
            self.why = Some("back to the iPhone: the sound here goes to other speakers");
            self.turns.of_no_use();
            self.give_back(now, fx);
        }
        if self.goes_back_at().is_some_and(|t| now >= t) {
            self.why = Some("quiet here: they go back");
            self.give_back(now, fx);
        }
    }

    fn on_time(&mut self, now: Millis, fx: &mut Vec<Effect>) {
        self.tracker.expire(now);
        // The click came before it rang. Asking again would take the pair out of the call, and so would
        // a request that is halfway through.
        if self.call_elsewhere(now) && self.phase == Phase::Connecting && !self.call_known {
            self.enter(now, Phase::CallElsewhere);
            self.called_off = Some(now + STILL_CALLING);
            fx.push(Effect::DropLink);
            self.hide_by(now + CONNECT_FAILED_SHOWN);
        }
        // Nobody said a word about the mouse: then they stay.
        self.came_late = self.came_late.filter(|t| now < *t);
        if self.pass_on_at.is_some_and(|t| now >= t) {
            self.pass_on_at = None;
            if self.link && !self.trying() && self.passed_on < PASS_ON_TIMES {
                self.pass_on(now, fx);
            }
        }
        if self.being_put_away(now) {
            self.why = Some("the first one is in the case: they go back");
            self.put_away(now, fx);
        }
        if self.hold_until.is_some_and(|t| now >= t) {
            self.let_go(now, false, fx);
            self.why = Some("they have been here for long enough: now they go");
        }
        if self.fetch_at.is_some_and(|t| now >= t) {
            self.fetch_at = None;
            if std::mem::take(&mut self.fetches) && self.can_ask() && !self.call_elsewhere(now) {
                self.why = Some("out of the case: back to this PC, which played last");
                self.left_at = None;
                self.connect(now, fx);
            }
        }

        if self.fresh.is_some_and(|(t, _)| now >= t + CONNECT_STABLE) {
            self.fresh = None;
            self.learn_color(fx);
        }
        if self.second_way.is_some_and(|t| now >= t) {
            self.second_way = None;
            if !self.link {
                fx.push(Effect::WarmLink);
            }
        }
        if self.ask_again.is_some_and(|t| now >= t) {
            self.ask_again = None;
            if self.link {
                fx.push(Effect::ConnectAudio);
            }
        }
        if self.next_try.is_some_and(|t| now >= t) {
            self.next_try = None;
            self.repairing = false;
            let heard = self.link || self.tracker.pair().is_some();
            // What was started here plays on over the speakers meanwhile, so there is time also then.
            let patient = heard && !(self.turns.taking && self.prefs.take_turns);
            let tries = if patient { CONNECT_TRIES } else { CONNECT_TRIES_UNHEARD };
            match self.phase {
                Phase::Connecting if self.tries < tries => {
                    self.tries += 1;
                    self.next_try = Some(now + CONNECT_RETRY);
                    self.second_way = Some(now + SECOND_WAY);
                    fx.push(Effect::ConnectAudio);
                }
                Phase::Connecting if patient && now < self.sound_is_due() => self.next_try = Some(self.sound_is_due()),
                Phase::Connecting => {
                    if self.turns.taking {
                        self.turns.failed(now);
                    }
                    self.enter(now, Phase::ConnectFailed);
                    self.hide_by(now + CONNECT_FAILED_SHOWN);
                }
                Phase::Disconnecting if self.tries < DISCONNECT_TRIES => {
                    self.tries += 1;
                    self.next_try = Some(now + DISCONNECT_RETRY);
                    self.ask_to_let_go(now, fx);
                }
                Phase::Disconnecting => {
                    self.enter(now, Phase::DisconnectFailed);
                    // Not at once again.
                    self.turns.count_anew(now);
                    self.quiet.anew(now);
                }
                _ => {}
            }
        }
        if self.held_since.is_some_and(|t| now >= t + NOT_THIS_PC) {
            self.taken_at = self.held_since;
            self.enter(now, Phase::HandedBack);
        }
        self.lingers |= self.lingers_from().is_some_and(|t| now >= t);
        self.waits |= self.waits_from().is_some_and(|t| now >= t);
        if self.phase_ends().is_some_and(|t| now >= t) {
            // Shut in the case nobody needs to know who has them.
            let next = if self.phase == Phase::HandingBack && !self.is_shut_away() { Phase::Released } else { Phase::Idle };
            self.enter(now, next);
        }

        if self.popup && (self.popup_closes.is_some_and(|t| now >= t) || self.popup_falls_silent().is_some_and(|t| now >= t)) {
            self.hide(fx);
        }

        if let Some((worn, since)) = self.ear.candidate
            && now.saturating_sub(since) >= EAR_CONFIRM
        {
            let cased = self.tracker.pair().map_or(0, Pair::cased);
            self.commit_ear(now, worn, cased, fx);
        }
        self.back_after_sleep(now, fx);
        self.quiet.look(now);
        if let Some(why) = self.times().and_then(|t| self.quiet.is_over(now, t)) {
            self.why = Some(why);
            self.hand_back(now, fx);
            self.left_at = None;
            self.left_alone = true;
        }
        self.take_turns(now, fx);
    }

    /// By then also a slow Windows has the sound on the pair.
    fn sound_is_due(&self) -> Millis {
        let after_link = if self.link { self.link_since + SLOW_SOUND_AFTER_LINK } else { 0 };
        after_link.clamp(self.phase_since + SLOW_SOUND, self.phase_since + SLOW_SOUND_AT_MOST)
    }

    /// For the phases that only the clock ends.
    fn phase_ends(&self) -> Option<Millis> {
        let shown = match self.phase {
            Phase::HandingBack if self.is_shut_away() => SHUT_AWAY,
            Phase::HandingBack => HAND_BACK_GIVE_UP,
            Phase::ConnectFailed | Phase::CallElsewhere => CONNECT_FAILED_SHOWN,
            Phase::Released => RELEASED_SHOWN,
            Phase::HandedBack | Phase::DisconnectFailed => RESULT_SHOWN,
            Phase::Idle | Phase::Connecting | Phase::Disconnecting => return None,
        };
        Some(self.phase_since + shown)
    }

    fn lingers_from(&self) -> Option<Millis> {
        (self.phase == Phase::HandingBack && !self.lingers && !self.is_shut_away()).then_some(self.phase_since + LINGERS)
    }

    fn waits_from(&self) -> Option<Millis> {
        // Another device has them, or so it seems: another moment.
        let nobody = self.phase == Phase::HandingBack && self.held_since.is_none();
        (nobody && !self.waits && !self.is_shut_away()).then_some(self.phase_since + TAKES_LONG)
    }

    /// The card has nothing to show when the pair goes quiet, unless it shows a result.
    fn popup_falls_silent(&self) -> Option<Millis> {
        let holds = self.trying() || self.audio == Audio::Connected;
        (self.popup && !holds).then(|| self.tracker.pair().map_or(0, |p| p.last_seen + POPUP_SILENCE))
    }

    /// When to send the next [`Input::Tick`]. `None` means nothing is pending.
    pub fn wake_at(&self) -> Option<Millis> {
        [
            self.fresh.map(|(t, _)| t + CONNECT_STABLE),
            self.pass_on_at,
            self.came_late,
            self.fetch_at,
            self.hold_until,
            self.no_calls_until.filter(|_| self.door == Door::Shut && !self.asleep),
            self.next_try,
            self.second_way,
            self.ask_again,
            self.phase_ends(),
            self.held_since.map(|t| t + NOT_THIS_PC),
            self.lingers_from(),
            self.waits_from(),
            self.popup_closes,
            self.popup_falls_silent(),
            self.ear.candidate.map(|(_, t)| t + EAR_CONFIRM),
            self.card_at,
            self.goes_back_at(),
            self.times().and_then(|t| self.quiet.next(t)),
            self.stay.and_then(|s| s.free_since.map(|t| t + NOBODY_PLAYS).or(s.until)),
            self.of_no_use_at(),
            self.turns.wish_ends(self.turned_at).filter(|_| self.can_ask()),
            self.turns.talk_changes(),
            self.tracker.pair().map(|p| p.last_seen + self.tracker.rules.lost_after),
        ]
        .into_iter()
        .flatten()
        .min()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::Frame;

    struct Rig {
        e: Engine,
        now: Millis,
        log: Vec<(Millis, Effect)>,
    }

    impl Rig {
        fn new(audio: Audio) -> Self {
            let mut r = Rig {
                e: Engine::new(Prefs::default(), Rules { model: Some(0x2027), ..Default::default() }),
                now: 0,
                log: vec![],
            };
            r.put(Input::Audio(audio));
            r
        }
        fn put(&mut self, i: Input) {
            let (fx, _) = self.e.handle(self.now, i);
            self.log.extend(fx.into_iter().map(|f| (self.now, f)));
        }
        fn frame(&mut self, f: &Frame) {
            self.put(Input::Frame { address: 1, rssi: -45, advert: Advert::parse(&f.bytes()).unwrap() });
        }
        /// Moves time forward the way a host does: waking only when asked.
        fn wait(&mut self, ms: Millis) {
            let end = self.now + ms;
            while let Some(t) = self.e.wake_at().filter(|&t| t <= end) {
                assert!(t > self.now || self.log.len() < 10_000, "busy loop");
                self.now = t.max(self.now);
                self.put(Input::Tick);
                if self.e.wake_at().is_some_and(|n| n <= t) {
                    panic!("wake_at did not move past {t}: {:?}", self.e);
                }
            }
            self.now = end;
        }
        /// Repeats a frame every 200 ms.
        fn stream(&mut self, f: &Frame, ms: Millis) {
            for _ in 0..ms / 200 {
                self.frame(f);
                self.wait(200);
            }
        }
        fn count(&self, e: Effect) -> usize {
            self.log.iter().filter(|(_, x)| *x == e).count()
        }
        fn at(&self, e: Effect) -> Millis {
            self.log.iter().rev().find(|(_, x)| *x == e).unwrap_or_else(|| panic!("no {e:?}")).0
        }
    }

    fn closed(counter: u8) -> Frame {
        Frame { lid_closed: true, lid_counter: counter, ..Frame::in_case(80, 80, 60) }
    }
    fn open(counter: u8) -> Frame {
        Frame { lid_counter: counter, ..Frame::in_case(80, 80, 60) }
    }

    #[test]
    fn ten_open_and_close_cycles() {
        let mut r = Rig::new(Audio::Disconnected);
        for i in 0..10u8 {
            let opened = r.now;
            r.stream(&open(i * 2 % 8), 3_000);
            assert_eq!(r.at(Effect::ShowPopup), opened);
            let shut = r.now;
            r.stream(&closed((i * 2 + 1) % 8), 600);
            r.wait(1_000);
            assert_eq!(r.at(Effect::HidePopup) - shut, POPUP_AFTER_CLOSING);
            r.wait(5_000);
        }
        assert_eq!((r.count(Effect::ShowPopup), r.count(Effect::HidePopup)), (10, 10));
    }

    #[test]
    fn popup_goes_when_the_closing_frame_was_missed() {
        let mut r = Rig::new(Audio::Disconnected);
        r.stream(&open(1), 1_000);
        r.wait(10_000);
        assert_eq!(r.count(Effect::HidePopup), 1);
    }

    #[test]
    fn popup_goes_when_worn_and_stays_dismissed() {
        let mut r = Rig::new(Audio::Disconnected);
        r.stream(&open(1), 1_000);
        // He wants to press Connect now.
        r.stream(&Frame::worn(80, 80, true, false), POPUP_AFTER_WEARING - 1_000);
        assert_eq!(r.count(Effect::HidePopup), 0);
        r.stream(&Frame::worn(80, 80, true, false), 2_000);
        assert_eq!(r.count(Effect::HidePopup), 1);

        let mut r = Rig::new(Audio::Disconnected);
        r.stream(&open(1), 1_000);
        r.put(Input::User(Command::DismissPopup));
        r.stream(&open(1), 5_000);
        assert_eq!(r.count(Effect::ShowPopup), 1);
        r.stream(&open(3), 1_000);
        assert_eq!(r.count(Effect::ShowPopup), 2);
    }

    #[test]
    fn no_popup_when_already_connected() {
        let mut r = Rig::new(Audio::Connected);
        r.stream(&open(1), 2_000);
        assert_eq!(r.count(Effect::ShowPopup), 0);
    }

    #[test]
    fn connect_keeps_the_popup_until_the_result() {
        let mut r = Rig::new(Audio::Disconnected);
        r.stream(&open(1), 1_000);
        r.put(Input::User(Command::Connect));
        r.stream(&Frame::worn(80, 80, true, true), 2_000);
        assert_eq!(r.count(Effect::HidePopup), 0);
        r.put(Input::Audio(Audio::Connected));
        // The check mark comes with the sound, not after it.
        let done = r.now;
        assert_eq!(r.e.snapshot().phase, Phase::Idle);
        r.wait(5_000);
        assert_eq!(r.at(Effect::HidePopup), done + POPUP_AFTER_CONNECT);
        assert_eq!(r.count(Effect::LearnColor(0)), 1);
    }

    #[test]
    fn connect_retries_then_says_so() {
        let mut r = Rig::new(Audio::Disconnected);
        let worn = Frame::worn(80, 80, true, true);
        r.frame(&worn);
        r.put(Input::User(Command::Connect));
        r.stream(&worn, SLOW_SOUND - 500);
        assert_eq!((r.count(Effect::ConnectAudio), r.e.snapshot().phase), (CONNECT_TRIES as usize, Phase::Connecting));
        r.stream(&worn, 1_000);
        assert_eq!(r.e.snapshot().phase, Phase::ConnectFailed);
        r.wait(60_000);
        assert_eq!(r.e.snapshot().phase, Phase::Idle);
        // Nothing heard at all: it can still be tried, and the answer comes sooner.
        let mut r = Rig::new(Audio::Disconnected);
        r.put(Input::User(Command::Connect));
        r.wait(CONNECT_RETRY * CONNECT_TRIES_UNHEARD as Millis);
        assert_eq!(r.count(Effect::ConnectAudio), CONNECT_TRIES_UNHEARD as usize);
        assert_eq!(r.e.snapshot().phase, Phase::ConnectFailed);
    }

    #[test]
    fn a_sound_output_that_vanishes_again_is_not_a_connection() {
        let mut r = Rig::new(Audio::Disconnected);
        r.put(Input::User(Command::Connect));
        r.wait(1_000);
        r.put(Input::Audio(Audio::Connected));
        r.wait(300);
        assert_eq!(r.count(Effect::LearnColor(0)), 0);
        r.put(Input::Audio(Audio::Disconnected));
        assert_eq!((r.e.snapshot().phase, r.e.snapshot().attempt), (Phase::Connecting, 1));
        r.wait(CONNECT_STABLE);
        assert_eq!((r.count(Effect::ConnectAudio), r.e.snapshot().attempt), (2, 2));
        r.put(Input::Audio(Audio::Connected));
        r.wait(CONNECT_STABLE);
        assert_eq!(r.e.snapshot().phase, Phase::Idle);
        r.wait(60_000);
        assert_eq!(r.count(Effect::ConnectAudio), 2);
    }

    #[test]
    fn try_again_after_a_failure_keeps_the_card() {
        let mut r = Rig::new(Audio::Disconnected);
        r.stream(&open(1), 1_000);
        r.put(Input::User(Command::Connect));
        r.stream(&open(1), SLOW_SOUND);
        assert_eq!(r.e.snapshot().phase, Phase::ConnectFailed);
        r.put(Input::User(Command::Connect));
        r.stream(&open(1), 1_000);
        r.put(Input::Audio(Audio::Connected));
        r.wait(CONNECT_STABLE);
        assert_eq!((r.count(Effect::ShowPopup), r.count(Effect::HidePopup)), (1, 0));
        r.wait(POPUP_AFTER_CONNECT);
        assert_eq!(r.count(Effect::HidePopup), 1);
    }

    #[test]
    fn a_repair_gets_its_time() {
        let mut r = Rig::new(Audio::Disconnected);
        r.put(Input::User(Command::Connect));
        r.wait(100);
        r.put(Input::Repairing);
        r.wait(REPAIR_TIME - 1_000);
        assert_eq!((r.count(Effect::ConnectAudio), r.e.snapshot().repairing), (1, true));
        r.put(Input::Audio(Audio::Connected));
        r.wait(CONNECT_STABLE);
        assert_eq!((r.e.snapshot().phase, r.e.snapshot().repairing), (Phase::Idle, false));
    }

    #[test]
    fn closing_the_case_while_connecting_stops_trying() {
        let mut r = Rig::new(Audio::Disconnected);
        r.stream(&open(1), 1_000);
        r.put(Input::User(Command::Connect));
        r.stream(&open(1), 1_000);
        r.stream(&closed(1), 2_000);
        assert_eq!((r.e.snapshot().phase, r.count(Effect::HidePopup)), (Phase::Idle, 1));
        r.wait(60_000);
        assert_eq!(r.count(Effect::ConnectAudio), 1);
    }

    #[test]
    fn opening_again_at_once_keeps_the_card() {
        let mut r = Rig::new(Audio::Disconnected);
        r.stream(&open(1), 1_000);
        r.stream(&closed(1), 600);
        r.stream(&open(2), 3_000);
        assert_eq!((r.count(Effect::ShowPopup), r.count(Effect::HidePopup)), (1, 0));
    }

    #[test]
    fn putting_them_away_does_not_open_the_card() {
        let mut r = Rig::new(Audio::Disconnected);
        r.stream(&Frame::worn(80, 80, true, true), 2_000);
        r.stream(&Frame::worn(80, 80, false, false), 1_000);
        r.wait(10_000);
        r.stream(&open(1), 4_000);
        r.stream(&closed(1), 4_000);
        assert_eq!(r.count(Effect::ShowPopup), 0);
        // Closed: away. The next opening is meant.
        r.stream(&open(2), 1_000);
        assert_eq!(r.count(Effect::ShowPopup), 1);
    }

    #[test]
    fn letting_go_happens_at_the_click() {
        let mut r = Rig::new(Audio::Connected);
        r.wait(1_000);
        r.put(Input::User(Command::Disconnect));
        r.wait(180);
        r.put(Input::Audio(Audio::Disconnected));
        r.wait(60_000);
        // The second cut is the safety net: it finds the link down already.
        assert_eq!(r.log, [(1_000, Effect::HandBack), (1_180, Effect::DropLink)]);
    }

    #[test]
    fn a_link_that_does_not_let_go_is_asked_again() {
        let mut r = Rig::new(Audio::Connected);
        r.put(Input::User(Command::Disconnect));
        r.wait(DISCONNECT_RETRY * DISCONNECT_TRIES as Millis);
        assert_eq!(r.count(Effect::HandBack), DISCONNECT_TRIES as usize);
        assert_eq!(r.e.snapshot().phase, Phase::DisconnectFailed);
    }

    #[test]
    fn what_was_paused_by_handing_back_goes_on_after_the_return() {
        let worn = Frame::worn(80, 80, true, true);
        let round = |away: Millis, frame: &Frame| {
            let mut r = Rig::new(Audio::Connected);
            r.stream(&worn, 1_000);
            r.put(Input::User(Command::Disconnect));
            r.put(Input::Audio(Audio::Disconnected));
            r.wait(away);
            r.stream(frame, 1_000);
            r.put(Input::User(Command::Connect));
            r.put(Input::Audio(Audio::Connected));
            r.count(Effect::ResumeMedia)
        };
        assert_eq!(round(60_000, &worn), 1);
        // After a long while nobody expects sound.
        assert_eq!(round(RESUME_WINDOW, &worn), 0);
        assert_eq!(round(60_000, &open(1)), 0);
    }

    #[test]
    fn connected_from_the_case_it_goes_on_with_the_first_one_in_the_ear() {
        let mut r = Rig::new(Audio::Connected);
        r.stream(&Frame::worn(80, 80, true, true), 1_000);
        r.put(Input::User(Command::Disconnect));
        r.put(Input::Audio(Audio::Disconnected));
        r.wait(40_000);
        r.stream(&open(1), 1_000);
        r.put(Input::User(Command::Connect));
        r.put(Input::Audio(Audio::Connected));
        r.stream(&open(1), 2_000);
        assert_eq!(r.count(Effect::ResumeMedia), 0);
        r.stream(&Frame::worn(80, 80, false, false), 1_000);
        assert_eq!(r.count(Effect::ResumeMedia), 0);
        r.stream(&Frame::worn(80, 80, true, false), 400);
        r.stream(&Frame::worn(80, 80, true, true), 5_000);
        assert_eq!(r.count(Effect::ResumeMedia), 1);
    }

    #[test]
    fn a_link_without_sound_is_asked_again_soon() {
        let mut r = Rig::new(Audio::Disconnected);
        r.put(Input::User(Command::Connect));
        r.wait(1_500);
        r.put(Input::Link(true));
        r.wait(SOUND_AFTER_LINK);
        assert_eq!((r.count(Effect::ConnectAudio), r.at(Effect::ConnectAudio)), (2, 1_500 + SOUND_AFTER_LINK));
    }

    #[test]
    fn without_a_link_the_pair_is_called_in_a_second_way() {
        let mut r = Rig::new(Audio::Disconnected);
        r.put(Input::User(Command::Connect));
        r.wait(SECOND_WAY);
        assert_eq!((r.count(Effect::WarmLink), r.at(Effect::WarmLink)), (1, SECOND_WAY));
        // It answers late: the sound is asked for again soon, and the try is not cut short.
        r.wait(2_500);
        r.put(Input::Link(true));
        r.wait(SOUND_AFTER_LINK);
        assert_eq!(r.count(Effect::ConnectAudio), 2);
        r.wait(LINK_DESERVES - SOUND_AFTER_LINK - 1);
        assert_eq!((r.count(Effect::ConnectAudio), r.e.snapshot().phase), (2, Phase::Connecting));
    }

    #[test]
    fn a_pair_that_cannot_be_reached_is_given_up_after_two_tries() {
        let mut r = Rig::new(Audio::Disconnected);
        r.put(Input::User(Command::Connect));
        r.wait(2 * CONNECT_RETRY);
        assert_eq!((r.count(Effect::ConnectAudio), r.e.snapshot().phase), (2, Phase::ConnectFailed));
    }

    /// The app cuts the link while Windows is still letting go. Should Windows answer that by
    /// connecting again, the user's click still stands.
    #[test]
    fn a_pair_that_comes_back_at_once_is_let_go_again() {
        let mut r = Rig::new(Audio::Connected);
        r.stream(&Frame::worn(80, 80, true, true), 1_000);
        r.put(Input::User(Command::Disconnect));
        for n in 2..=DISCONNECT_TRIES as usize {
            r.put(Input::Audio(Audio::Disconnected));
            r.wait(1_000);
            r.put(Input::Audio(Audio::Connected));
            assert_eq!((r.count(Effect::HandBack), r.e.snapshot().phase), (n, Phase::Disconnecting));
        }
        assert_eq!(r.count(Effect::ResumeMedia), 0);
        r.put(Input::Audio(Audio::Disconnected));
        r.wait(1_000);
        r.put(Input::Audio(Audio::Connected));
        assert_eq!((r.count(Effect::HandBack), r.e.snapshot().phase), (3, Phase::Idle));
    }

    #[test]
    fn a_connection_from_windows_is_left_alone() {
        let mut r = Rig::new(Audio::Connected);
        r.put(Input::User(Command::Disconnect));
        r.put(Input::Audio(Audio::Disconnected));
        r.wait(HAND_BACK_GIVE_UP);
        r.put(Input::Audio(Audio::Connected));
        r.wait(60_000);
        assert_eq!((r.count(Effect::HandBack), r.e.snapshot().phase), (1, Phase::Idle));
    }

    #[test]
    fn sees_the_phone_take_the_pair() {
        let mut r = Rig::new(Audio::Connected);
        r.put(Input::User(Command::Disconnect));
        r.put(Input::Audio(Audio::Disconnected));
        let free = Frame { link: 0, ..Frame::worn(80, 80, true, true) };
        r.stream(&free, 3_000);
        assert_eq!(r.e.snapshot().phase, Phase::HandingBack);
        r.stream(&Frame::worn(80, 80, true, true), 2_000);
        assert_eq!(r.e.snapshot().phase, Phase::HandedBack);
    }

    /// 16:21:57.012: "a device has me", and 10 ms later the link was here. It was this PC.
    #[test]
    fn not_done_as_long_as_it_may_be_this_pc() {
        let mut r = Rig::new(Audio::Connected);
        r.put(Input::User(Command::Disconnect));
        r.put(Input::Audio(Audio::Disconnected));
        let (free, held) = (Frame { link: 0, ..Frame::worn(80, 80, true, true) }, Frame::worn(80, 80, true, true));
        r.stream(&free, 4_000);
        r.stream(&held, 1_000);
        assert_eq!(r.e.snapshot().phase, Phase::HandingBack, "said too early");
        r.put(Input::Link(true));
        r.stream(&held, 3_000);
        assert_ne!(r.e.snapshot().phase, Phase::HandedBack, "said with the link here");
        r.put(Input::Link(false));
        r.stream(&free, 500);
        r.stream(&held, 2_000);
        assert_eq!(r.e.snapshot().phase, Phase::HandedBack);
    }

    /// A hand back that takes longer than most: the window says whose turn it is.
    #[test]
    fn says_that_it_waits_for_the_other_device() {
        let mut r = Rig::new(Audio::Connected);
        r.put(Input::User(Command::Disconnect));
        r.put(Input::Audio(Audio::Disconnected));
        let free = Frame { link: 0, ..Frame::worn(80, 80, true, true) };
        r.stream(&free, 14_000);
        assert!(!r.e.snapshot().waits && r.e.snapshot().lingers);
        r.stream(&free, 8_000);
        assert!(!r.e.snapshot().waits);
        r.stream(&free, 3_000);
        assert!(r.e.snapshot().waits && r.e.snapshot().phase == Phase::HandingBack);
        r.stream(&Frame::worn(80, 80, true, true), 2_000);
        assert!(!r.e.snapshot().waits);
    }

    #[test]
    fn says_released_when_nothing_takes_it() {
        let mut r = Rig::new(Audio::Connected);
        r.put(Input::User(Command::Disconnect));
        r.put(Input::Audio(Audio::Disconnected));
        r.wait(HAND_BACK_GIVE_UP);
        assert_eq!(r.e.snapshot().phase, Phase::Released);
    }

    /// Either bud, whichever of the two is broadcasting, with both or only one in use.
    #[test]
    fn five_ear_cycles() {
        let both = |by_left: bool| Frame { left_primary: by_left, ..Frame::worn(80, 80, true, true) };
        let out = |by_left: bool, left: bool| Frame { left_ear: !left, right_ear: left, ..both(by_left) };
        let alone = |left: bool| Frame { one_in_case: true, left_primary: left, ..Frame::worn(80, 80, left, !left) };
        for (full, less) in [
            // The bud that stays in tells it, as on the laptop.
            (both(true), out(true, false)),
            (both(false), out(false, true)),
            // The one that comes out was broadcasting, and the other one takes over.
            (both(true), out(false, true)),
            (both(false), out(true, false)),
            // The one that comes out tells it itself.
            (both(true), out(true, true)),
            (both(false), out(false, false)),
            // Only one in use, the other one in the case.
            (alone(true), Frame { left_ear: false, ..alone(true) }),
            (alone(false), Frame { right_ear: false, ..alone(false) }),
        ] {
            let mut r = Rig::new(Audio::Connected);
            r.stream(&full, 2_000);
            for i in 1..=5 {
                let out = r.now;
                r.stream(&less, 2_000);
                assert_eq!((r.count(Effect::PauseMedia), r.at(Effect::PauseMedia)), (i, out), "{less:?}");
                let back = r.now;
                r.stream(&full, 2_000);
                assert_eq!((r.count(Effect::ResumeMedia), r.at(Effect::ResumeMedia)), (i, back), "{less:?}");
            }
        }
    }

    #[test]
    fn a_flicker_while_pushing_a_bud_in_does_not_pause() {
        let mut r = Rig::new(Audio::Connected);
        let both = Frame::worn(80, 80, true, true);
        let one = Frame::worn(80, 80, true, false);
        r.stream(&one, 2_000);
        r.stream(&both, 400);
        r.frame(&one);
        r.wait(100);
        r.stream(&both, 1_000);
        assert_eq!(r.count(Effect::PauseMedia), 0);
        // Later the same single reading is enough.
        r.frame(&one);
        assert_eq!(r.count(Effect::PauseMedia), 1);
    }

    #[test]
    fn an_old_word_does_not_start_the_music_in_the_hand() {
        let mut r = Rig::new(Audio::Connected);
        let right_says = |left: bool| Frame { left_primary: false, ..Frame::worn(80, 80, left, true) };
        r.stream(&right_says(true), 2_000);
        // The left bud comes out and says so once; the right one has not noticed.
        r.frame(&Frame::worn(80, 80, false, true));
        r.stream(&right_says(true), 60_000);
        assert_eq!((r.count(Effect::PauseMedia), r.count(Effect::ResumeMedia)), (1, 0));
    }

    #[test]
    fn no_resume_after_the_pods_went_in_the_case() {
        let mut r = Rig::new(Audio::Connected);
        let both = Frame::worn(80, 80, true, true);
        r.stream(&both, 1_000);
        r.stream(&Frame::worn(80, 80, false, false), 1_000);
        r.stream(&open(1), 1_000);
        r.stream(&both, 1_000);
        assert_eq!((r.count(Effect::PauseMedia), r.count(Effect::ResumeMedia)), (1, 0));
    }

    #[test]
    fn ear_changes_do_nothing_while_the_phone_has_the_pair() {
        let mut r = Rig::new(Audio::Disconnected);
        r.stream(&Frame::worn(80, 80, true, true), 1_000);
        r.stream(&Frame::worn(80, 80, false, true), 1_000);
        assert_eq!(r.count(Effect::PauseMedia), 0);
    }

    #[test]
    fn sleeping_with_the_popup_open_closes_it() {
        let mut r = Rig::new(Audio::Disconnected);
        r.stream(&open(1), 1_000);
        r.put(Input::RadioReset);
        assert_eq!(r.count(Effect::HidePopup), 1);
        assert!(r.e.snapshot().pair.is_none());
    }

    #[test]
    fn a_case_that_stood_open_before_shows_no_card() {
        // At the start, and after sleep.
        let mut r = Rig::new(Audio::Disconnected);
        for _ in 0..2 {
            r.put(Input::Listening);
            r.wait(300);
            r.stream(&open(1), 20_000);
            assert_eq!(r.count(Effect::ShowPopup), 0);
            r.put(Input::RadioReset);
        }
        // An opening after that is one.
        r.put(Input::Listening);
        r.wait(300);
        r.stream(&open(1), 4_000);
        r.stream(&closed(1), 4_000);
        r.stream(&open(2), 1_000);
        assert_eq!(r.count(Effect::ShowPopup), 1);
    }

    #[test]
    fn nothing_is_scheduled_when_idle() {
        let mut r = Rig::new(Audio::Connected);
        r.stream(&Frame::worn(80, 80, true, true), 1_000);
        r.wait(120_000);
        assert_eq!(r.e.wake_at(), None);
    }

    /// Random inputs: no panic, no busy loop, and show/hide always alternate.
    #[test]
    fn random_walk() {
        for seed in 1..200u32 {
            let mut x = seed.wrapping_mul(0x9E37_79B9) | 1;
            let mut rnd = |n: u32| {
                x ^= x << 13;
                x ^= x >> 17;
                x ^= x << 5;
                x % n
            };
            let mut r = Rig::new(Audio::Disconnected);
            for _ in 0..300 {
                match rnd(12) {
                    0 => r.put(Input::Audio(Audio::Connected)),
                    1 => r.put(Input::Audio(Audio::Disconnected)),
                    2 => r.put(Input::User(Command::Connect)),
                    3 => r.put(Input::User(Command::Disconnect)),
                    4 => r.put(Input::User(Command::DismissPopup)),
                    5 => r.frame(&closed(rnd(8) as u8)),
                    6 => r.frame(&open(rnd(8) as u8)),
                    7 => r.put(Input::RadioReset),
                    8 | 9 => r.put(Input::Link(rnd(2) == 0)),
                    10 => r.put(Input::Listening),
                    _ => r.frame(&Frame::worn(80, 80, rnd(2) == 0, rnd(2) == 0)),
                }
                r.wait(rnd(6_000) as Millis);
            }
            let mut shown = false;
            for (_, e) in &r.log {
                match e {
                    Effect::ShowPopup => assert!(!std::mem::replace(&mut shown, true)),
                    Effect::HidePopup => assert!(std::mem::replace(&mut shown, false)),
                    _ => {}
                }
            }
        }
    }
}
