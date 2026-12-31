//! Taking turns with the iPhone. The app takes the pair when something starts here, and gives it
//! back when it is quiet here again, whoever connected it. Off unless the user switches it on.
//!
//! The rules, as the settings page tells them (`rules` in ui/src/words.ts). If one changes here, it
//! changes there:
//!
//! 1. It takes them when a video, music or a call starts on this PC and one is in an ear.
//! 2. Never from a call on the iPhone. From music only with the second switch.
//! 3. They go back after 20 seconds without sound on them, also when the user connected them.
//!    After 3 seconds if an iPhone next to this PC says that it plays, after 10 if its screen is on.
//!    After the user's Connect they wait a minute for something to play.
//! 4. The user's hand back is at once, but for one thing: they have to have been here for 16 seconds,
//!    or the iPhone does not take them (laptop test 5). The next start here takes them
//!    again, and one during those seconds keeps them.
//! 5. An open microphone alone moves nothing, in neither direction. It is a call once somebody is
//!    heard in the program that listens; that takes them once, and they stay until it is over.
//!
//!    Until 0.5.1 the open microphone was the call, and dictation took them. The way back looked
//!    only at sound, so they left again while he still spoke (laptop test 4).
//!
//!    Until 0.5.0 what the user connected stayed, and after the user's Disconnect nothing was taken
//!    until the next Connect. In the first test on the laptop that read as "it never lets go" and
//!    "it never takes them again" (laptop test 3).
//!
//! What the app took is given back sooner, after a moment, if Windows plays on other speakers all
//! the same. Then it is not taken again until the next Connect or the case.
//!
//! 6. With a model nobody tried, it takes nothing until this pair has told of music or a call once.
//!    Until then, "nobody has them" could be all that this model ever says.
//!
//! **Since 0.6.0 this is in the app again, but only a part of it:** with "Take when something plays here"
//! rule 1 holds for music and videos, never for a call or any other use of a microphone, and rule 2. They do
//! not go back by rule 3: for that there is Auto hand back (`quiet.rs`). All of it together, `take_turns`, no
//! window offers.
//!
//! What the iPhone is doing is known from the pair's own broadcasts, as long as the iPhone has it.
//! While this PC has it, only the iPhone itself could tell: see [`Says`].

use crate::Millis;
use crate::advert::Link;
use crate::models;
use crate::tracker::Pair;

pub mod timing {
    use crate::Millis;
    /// What was started here waits this long for a word from the pair. Later it would be a surprise.
    pub const WISH: Millis = 4_000;
    /// The pair's word is good for this long.
    pub const FRESH: Millis = 2_500;
    /// Broadcasts right after letting go can still describe this PC's own sound.
    pub const SETTLE: Millis = 3_000;
    /// Quiet here for this long: they go back.
    pub const QUIET: Millis = 20_000;
    /// And only for this long if the iPhone says that it plays: the user has changed over.
    pub const PHONE_PLAYS: Millis = 3_000;
    /// Or for this long if its screen is on. That can be a look at a message during a short pause,
    /// and every switch sounds a chime.
    pub const PHONE_IN_HAND: Millis = 10_000;
    /// Not connected by then: the card says what is going on.
    pub const SHOW_CARD: Millis = 4_000;
    /// Connected later than this, what was paused stays paused.
    pub const GO_ON: Millis = 10_000;
    /// After a try that failed.
    pub const REST: Millis = 10 * 60_000;
    /// A player that stops and starts again within this time has gone on to the next track. A hand
    /// takes longer (assumed: no log holds a change of track).
    pub const NEXT_TRACK: Millis = 800;
    /// Connecting, the sound moves to the pair within a second. If it is not there by then, the
    /// user has chosen other speakers.
    pub const MOVES_OVER: Millis = 2_500;
    /// After a longer call on the iPhone nobody waits for the music.
    pub const LONG_CALL: Millis = 30 * 60_000;
    /// Somebody heard for so long makes an open microphone a call.
    pub const VOICE: Millis = 2_500;
    /// A sound shorter than this is a signal, as programs that take dictation give it, and does not
    /// count. The app looks once a second, so a short one seems to last a second.
    pub const SIGNAL: Millis = 1_500;
    /// Silent for so long, and the next sound begins to count anew.
    pub const VOICE_GAP: Millis = 10_000;
    /// The microphone closed for less than this is the same call: Windows moves it when the pair
    /// comes or goes, which took one second.
    pub const SAME_CALL: Millis = 5_000;
    /// What the sound is used for is looked at once a second.
    pub const USAGE_IS_OLD: Millis = 1_500;
    /// An open microphone with nobody to be heard keeps them for so long. Some programs never
    /// close it.
    pub const MIC_HOLDS: Millis = 5 * 60_000;
}
use timing::*;

/// What this PC's sound is used for. Only looked at while it matters.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Usage {
    /// Something can be heard on the pair, whatever program it comes from.
    pub sound: bool,
    /// Something listens through the pair's microphone.
    pub microphone: bool,
    /// One program has a microphone and a speaker open: a call, or dictation. They look the same
    /// until somebody is heard.
    pub call: bool,
    /// And that program can be heard now, wherever it plays.
    pub voice: bool,
    /// Some program has a microphone open, whichever and for whatever.
    pub listens: bool,
}

/// A microphone on this PC, whoever uses it.
#[derive(Clone, Copy, Debug)]
struct Mic {
    /// `None`: it was open before anybody looked.
    since: Option<Millis>,
    closed: Option<Millis>,
}

/// One program has a microphone and a speaker open.
#[derive(Debug, Default)]
struct Talk {
    /// Somebody was heard for so long, not counting now.
    heard: Millis,
    /// And can be heard since then.
    voice: Option<Millis>,
    silent_since: Millis,
    /// That was long enough: a call.
    real: bool,
    /// It does not take the pair any more: it has, or the user sent the pair back, or it was going
    /// on before anybody looked.
    told: bool,
    /// The microphone seems closed since then.
    closed: Option<Millis>,
}

impl Talk {
    /// When it becomes a call, if the voice goes on.
    fn real_at(&self) -> Option<Millis> {
        self.voice.filter(|_| !self.real).map(|t| t + VOICE.saturating_sub(self.heard).max(SIGNAL))
    }
}

/// What the iPhone says about itself while this PC has the pair.
///
/// **To be plugged in.** Whether this laptop hears it is for Simple-pods Lab to tell ("PHONE CALL",
/// "AUDIO PLAYING"). Until then nothing sends it, and only quiet or the user's click gives the
/// pair back. The rules for it are here and tried with the simulated pair. Whoever sends it must
/// also send `Quiet` when the iPhone is no longer heard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Says {
    Quiet,
    Plays,
    Calls,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Start {
    /// A media player.
    Media,
    /// A program opened the microphone and speaks.
    Call,
    /// The iPhone's call, for which the pair was given back, is over.
    AfterCall,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    Take(Start),
    Wait,
    Leave(&'static str),
}

#[derive(Debug, Default)]
pub struct Turns {
    /// Something started here at this time.
    wish: Option<(Start, Millis)>,
    /// The connection under way is the app's own idea.
    pub taking: bool,
    /// The app took the pair by itself.
    pub borrowed: bool,
    /// The pair was here and Windows kept the sound on other speakers. Taking it is of no use.
    elsewhere: bool,
    /// This pair has told of music or a call before.
    tells: bool,
    rest_until: Option<Millis>,
    pub usage: Option<Usage>,
    playing: bool,
    /// What plays goes to other speakers, though the pair is here.
    away: bool,
    /// It stopped at this time, also when the app did it.
    silent_since: Option<Millis>,
    /// It stopped at this time, and whether it was still waiting for the pair then.
    stopped: Option<(Millis, bool)>,
    /// Nothing can be heard here since then, and no microphone is open. `None` also when Windows
    /// does not say.
    quiet_since: Option<Millis>,
    /// Nothing can be heard here since then, whatever the microphone does.
    hushed_since: Option<Millis>,
    talk: Option<Talk>,
    mic: Option<Mic>,
    says: Option<Says>,
    /// Given back for the iPhone's call at this time, with something playing here.
    gave_way: Option<Millis>,
}

impl Turns {
    pub fn new(playing: bool, away: bool) -> Self {
        Turns { playing, away, ..Turns::default() }
    }

    /// The PC slept, or Bluetooth was off: what was known is old, what the user decided is not.
    pub fn after_a_break(&self, still_here: bool) -> Self {
        Turns { elsewhere: self.elsewhere, tells: self.tells, borrowed: self.borrowed && still_here, ..Turns::new(self.playing, self.away) }
    }

    /// Something started. The answer comes from [`Turns::ask`].
    pub fn started(&mut self, now: Millis, what: Start) {
        let next_track = self.stopped.is_some_and(|(t, waited)| now < t + NEXT_TRACK && !waited);
        if what != Start::Media || !next_track {
            self.wish = Some((what, now));
        }
    }

    /// A broadcast of the pair.
    pub fn heard(&mut self, link: Link) {
        self.tells |= matches!(link, Link::Music | Link::Call | Link::Ringing);
    }

    /// Windows plays on other speakers though the pair is here.
    pub fn of_no_use(&mut self) {
        self.elsewhere = true;
    }

    /// The pair is here, or on its way.
    pub fn fulfilled(&mut self) {
        self.wish = None;
    }

    pub fn waiting(&self) -> bool {
        self.wish.is_some()
    }

    pub fn failed(&mut self, now: Millis) {
        self.rest_until = Some(now + REST);
    }

    /// The user's click, or the case: a fresh start.
    pub fn trust_again(&mut self) {
        self.elsewhere = false;
        self.rest_until = None;
        self.gave_way = None;
    }

    /// `own`: the app has just paused it.
    pub fn playing(&mut self, now: Millis, on: bool, own: bool) {
        self.playing = on;
        self.silent_since = (!on).then_some(now);
        if !on && !own {
            let waited = matches!(self.wish, Some((Start::Media, _)));
            self.stopped = Some((now, waited));
            if waited {
                // Over before it was worth it.
                self.wish = None;
            }
        }
        self.look(now);
    }

    pub fn plays_elsewhere(&mut self, now: Millis, on: bool) {
        self.away = on;
        self.look(now);
    }

    pub fn used(&mut self, now: Millis, usage: Option<Usage>) {
        let first = std::mem::replace(&mut self.usage, usage).is_none();
        self.look(now);
        self.mic = match (usage.is_some_and(|u| u.listens), self.mic) {
            (true, Some(m)) if m.closed.is_none() => Some(m),
            (true, _) => Some(Mic { since: (!first).then_some(now), closed: None }),
            (false, m) => m.map(|m| Mic { closed: m.closed.or(Some(now)), ..m }),
        };
        match usage {
            None => self.talk = None,
            Some(u) if u.call => {
                // One that was going on already is not a start.
                let talk = self.talk.get_or_insert(Talk { told: first, ..Talk::default() });
                talk.closed = None;
                // A browser is one program: what it plays is not somebody who talks.
                match (u.voice && !self.playing, talk.voice) {
                    (true, None) => {
                        if now > talk.silent_since + VOICE_GAP {
                            talk.heard = 0;
                        }
                        talk.voice = Some(now);
                    }
                    (false, Some(t)) => {
                        talk.heard += Some(now - t).filter(|d| *d >= SIGNAL).unwrap_or(0);
                        (talk.voice, talk.silent_since) = (None, now);
                    }
                    _ => {}
                }
            }
            Some(_) => {
                if let Some(talk) = &mut self.talk {
                    // Short sounds of many dictations must not add up.
                    *talk = Talk { closed: talk.closed.or(Some(now)), real: talk.real, told: talk.told, ..Talk::default() };
                }
            }
        }
    }

    /// A call, or somebody dictates, or just did: a program that takes dictation stops what plays and starts
    /// it again, and that is no start. One that has a microphone open for good does not count.
    pub fn is_listening(&self, now: Millis) -> bool {
        self.usage.is_some_and(|u| u.call)
            || self.mic.is_some_and(|m| match m.closed {
                Some(t) => now < t + SAME_CALL,
                None => m.since.is_some_and(|t| now < t + MIC_HOLDS),
            })
    }

    /// Has a call just begun here? Says so once for each.
    pub fn call_begins(&mut self, now: Millis) -> bool {
        if self.talk.as_ref().and_then(|t| t.closed).is_some_and(|t| now >= t + SAME_CALL) {
            self.talk = None;
        }
        let Some(talk) = &mut self.talk else { return false };
        talk.real |= talk.real_at().is_some_and(|t| now >= t);
        let news = talk.real && !talk.told;
        talk.told |= news;
        news
    }

    /// The user gave the pair back: what goes on here does not take it again.
    pub fn sent_back(&mut self) {
        if let Some(talk) = &mut self.talk {
            talk.told = true;
        }
    }

    /// The app gave it back. Somebody who begins to talk now is a reason to take it.
    pub fn gave_back(&mut self) {
        if let Some(talk) = &mut self.talk {
            *talk = Talk { closed: talk.closed, ..Talk::default() };
        }
    }

    /// Is it quiet on the pair? Unknown is not quiet.
    fn look(&mut self, now: Millis) {
        let hushed = (!self.playing || self.away) && self.usage.is_some_and(|u| !u.sound);
        self.hushed_since = self.hushed_since.or(Some(now)).filter(|_| hushed);
        let open = self.usage.is_some_and(|u| u.microphone || u.call);
        self.quiet_since = self.quiet_since.or(Some(now)).filter(|_| hushed && !open);
    }

    /// The pair has just come, or a bud is back: the 20 seconds start now.
    pub fn count_anew(&mut self, now: Millis) {
        self.quiet_since = self.quiet_since.map(|_| now);
        self.hushed_since = self.hushed_since.map(|_| now);
    }

    pub fn quiet_for(&self, now: Millis, time: Millis) -> bool {
        self.quiet_since.is_some_and(|t| now >= t + time)
    }

    /// Quiet for long enough by then.
    pub fn quiet_at(&self) -> Option<Millis> {
        let soon = self.quiet_since.map(|t| t + QUIET);
        soon.into_iter().chain(self.hushed_since.map(|t| t + MIC_HOLDS)).min()
    }

    /// Nothing plays here, and nobody listens. The sound is looked at once a second: right after the
    /// player stopped, that it can still be heard is old.
    pub fn has_just_stopped(&self, now: Millis) -> bool {
        let old = self.silent_since.is_some_and(|t| now < t + USAGE_IS_OLD);
        !self.playing && self.usage.is_some_and(|u| !u.call && !u.microphone && (!u.sound || old))
    }

    /// This PC certainly does not use the pair for a call.
    pub fn silent_here(&self) -> bool {
        self.usage.is_some_and(|u| !u.call && !u.microphone)
    }

    fn talking_here(&self) -> bool {
        self.usage.is_none_or(|u| u.microphone) || self.talk.as_ref().is_some_and(|t| t.real)
    }

    /// The iPhone said something. Returns whether the pair goes back at once, if it is here.
    pub fn heard_iphone(&mut self, now: Millis, says: Says, here_since: Option<Millis>) -> bool {
        let before = self.says.replace(says);
        let Some(here_since) = here_since else { return false };
        if before == Some(says) || self.talking_here() {
            return false;
        }
        match says {
            Says::Calls => {
                self.gave_way = self.playing.then_some(now);
                true
            }
            // Started there after it came here: that is what the user wants to hear now.
            Says::Plays => before == Some(Says::Quiet) && now >= here_since + SETTLE,
            Says::Quiet => false,
        }
    }

    /// May the pair be taken now? `let_go_at`: when this PC last had it. `music`: also while the
    /// iPhone plays.
    pub fn ask(&mut self, now: Millis, pair: Option<&Pair>, let_go_at: Option<Millis>, music: bool) -> Option<Answer> {
        if let Some(t) = self.gave_way {
            let over = pair.is_some_and(|p| p.worn() > 0 && p.last_seen > t + SETTLE && free(p.link));
            if now > t + LONG_CALL || self.playing {
                self.gave_way = None;
            } else if over && self.says == Some(Says::Quiet) {
                self.gave_way = None;
                self.wish = Some((Start::AfterCall, now));
            }
        }
        let (what, at) = self.wish?;
        let settling = let_go_at.is_some_and(|t| now < t + SETTLE);
        let answer = match self.judge(now, (what, at), pair, settling, music) {
            Err(why) if now >= until(at, let_go_at) => Answer::Leave(why),
            Err(_) => Answer::Wait,
            Ok(a) => a,
        };
        if answer != Answer::Wait {
            self.wish = None;
        }
        Some(answer)
    }

    /// `Err`: not now, but a moment later it may be yes.
    fn judge(
        &self,
        now: Millis,
        (what, at): (Start, Millis),
        pair: Option<&Pair>,
        settling: bool,
        music: bool,
    ) -> Result<Answer, &'static str> {
        if self.elsewhere {
            return Ok(Answer::Leave("the sound went to other speakers last time"));
        }
        if self.rest_until.is_some_and(|t| now < t) {
            return Ok(Answer::Leave("the last try failed a short while ago"));
        }
        let pair = pair.filter(|p| p.last_seen + FRESH >= now).ok_or("the pair is not heard")?;
        if pair.worn() == 0 {
            return Err("not in the ears");
        }
        if !self.tells && !models::of(pair.model).tested {
            return Ok(Answer::Leave("this pair has not told of music or a call yet, and its model is untested"));
        }
        match self.says {
            Some(Says::Calls) => return Ok(Answer::Leave("the iPhone says that it is in a call")),
            Some(Says::Plays) if !music => {
                return Ok(Answer::Leave("the iPhone says that it plays"));
            }
            _ => {}
        }
        match pair.link {
            // The iPhone may just be picking them up, for a call even. That passes: ask again.
            Link::Disconnected if pair.last_seen < at => Err("nobody had them a moment ago"),
            l if free(l) => Ok(Answer::Take(what)),
            Link::Music if music && !settling => Ok(Answer::Take(what)),
            // It may still be this PC's own music that the pair speaks of.
            _ if settling => Err("the pair speaks of an older connection"),
            Link::Music => Ok(Answer::Leave("music plays on the other device")),
            Link::Call | Link::Ringing | Link::HangingUp => Ok(Answer::Leave("the other device is in a call")),
            _ => Ok(Answer::Leave("nobody knows what the other device does")),
        }
    }

    pub fn wish_ends(&self, let_go_at: Option<Millis>) -> Option<Millis> {
        self.wish.map(|(_, at)| until(at, let_go_at))
    }

    /// When an open microphone may turn out to be a call, or to be closed.
    pub fn talk_changes(&self) -> Option<Millis> {
        let talk = self.talk.as_ref()?;
        talk.closed.map(|t| t + SAME_CALL).or(talk.real_at())
    }
}

fn until(started: Millis, let_go_at: Option<Millis>) -> Millis {
    (started + WISH).max(let_go_at.map_or(0, |t| t + SETTLE + FRESH))
}

fn free(link: Link) -> bool {
    matches!(link, Link::Disconnected | Link::Idle)
}
