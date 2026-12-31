//! What the user sees, and the run itself: every way to do the same thing, taking turns, all timed
//! by the same clock.

use crate::log::Log;
use bud_core::nearby;
use crate::pair::{self, Calls, Hearing, Imaginary, Pair, Problem, Real};
use crate::trace::{Sign, edge, share, sum_up};
use bud_core::advert::{Link, Side};
use bud_core::turns::Usage;
use bud_win::announce::Announce;
use bud_win::audio::{self, Request};
use bud_win::ble::{Filter, Heard, Pace, Watcher};
use bud_win::{desktop, link};
use bud_win::tone::{Hush, Mic, Tone};
use std::collections::HashMap;
use std::io::{BufRead, Write};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows_core::GUID;

const fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

pub fn run(demo: bool, only: Option<String>) {
    bud_win::init_thread();
    bud_win::before_closing(pair::undo);
    let log = match Log::create() {
        Ok(l) => l,
        Err(e) => return eprintln!("Cannot write a log file: {e}"),
    };
    println!("\nSimple-pods Lab. It tries every way to connect, hand back and go silent, and times them.");
    println!("Nothing is installed. Everything stays on this PC; the log is one text file.");
    println!("What it changes for a moment (volume, whether devices can call this PC) it puts back.\n");
    println!("First: right-click the Simple-pods icon next to the clock, Quit. Close MagicPods too.\n");
    let keys = Keys::start();
    loop {
        // They would connect and let go at the same time as this one.
        let others = desktop::running(&["simple-pods.exe", "budtray.exe", "magicpods"]);
        if others.is_empty() {
            break;
        }
        keys.ask(&format!("Still running: {}. Quit it, then press Enter. ", others.join(", ")));
    }
    let choice = only.unwrap_or_else(|| {
        println!("  Enter   the whole run, about 7 minutes. For most of it you only listen.");
        println!("  b       only what both AirPods tell when you take one out, about 1 minute");
        println!("  e       the same, and how well they are heard, about 3 minutes");
        println!("  m       only its last part, with the microphone, about 1 minute");
        println!("  2       what the iPhone tells the room, for multipoint, about 1 minute");
        println!("  r       repair: only if Windows has no \"Headphones\" output for the AirPods\n");
        keys.ask("Your choice: ")
    });
    let mut results = Results::default();
    let end = match choice.trim() {
        "2" => iphone(&log, &keys),
        "r" => repair(&log),
        choice => {
            let part = match choice {
                "b" => both_ears,
                "e" => ears,
                "m" => with_the_microphone,
                _ => whole_run,
            };
            let go = |p: &mut dyn Pair, results: &mut Results| {
                let end = part(&log, &keys, results, p);
                give_back(p);
                end
            };
            if demo {
                go(&mut Imaginary::new(&log), &mut results)
            } else {
                Real::new(&log).and_then(|mut p| go(&mut p, &mut results))
            }
        }
    };
    pair::undo();
    if let Err(e) = end {
        log.say(&format!("Stopped: {e}"));
    }
    results.show(&log);
    println!("\nDone. Send this file back:\n  {}\n", log.path.display());
    keys.ask("Press Enter to close.");
}

// ---------------------------------------------------------------- keyboard

struct Keys(Receiver<String>);

impl Keys {
    fn start() -> Self {
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            for line in std::io::stdin().lock().lines().map_while(Result::ok) {
                if tx.send(line).is_err() {
                    break;
                }
            }
        });
        Keys(rx)
    }
    fn ask(&self, prompt: &str) -> String {
        while self.0.try_recv().is_ok() {}
        print!("{prompt}");
        let _ = std::io::stdout().flush();
        self.0.recv().unwrap_or_default()
    }
}

// ---------------------------------------------------------------- results

type Ways = Vec<(&'static str, Vec<Option<Duration>>)>;

/// Each question with its candidates, in the order they came up.
#[derive(Default)]
struct Results(Vec<(&'static str, Ways)>);

impl Results {
    fn add(&mut self, question: &'static str, way: &'static str, value: Option<Duration>) {
        let q = entry(&mut self.0, question);
        entry(q, way).push(value);
    }

    fn show(&self, log: &Log) {
        for (question, ways) in &self.0 {
            log.say(&format!("\n{question}"));
            for (way, values) in ways {
                log.say(&format!("   {way:<34} {}", sum_up(values)));
                let each: Vec<_> = values.iter().map(|v| v.map_or("never".into(), |d| d.as_millis().to_string())).collect();
                log.quiet(&format!("RESULT {question} | {way} | {}", each.join(" ")));
            }
        }
    }
}

fn entry<'a, T: Default>(list: &'a mut Vec<(&'static str, T)>, name: &'static str) -> &'a mut T {
    let at = list.iter().position(|e| e.0 == name).unwrap_or_else(|| {
        list.push((name, T::default()));
        list.len() - 1
    });
    &mut list[at].1
}

// ---------------------------------------------------------------- the whole run

fn whole_run(log: &Log, keys: &Keys, results: &mut Results, p: &mut dyn Pair) -> Result<(), Problem> {
    p.listen(Hearing::APP)?;
    if sound_is_on(p) {
        let_go(p, Back::Now);
    }
    log.say("\n>> 1. Put both AirPods in. Play music on the iPhone and check that you hear it.");
    log.say(">> 2. Lock the iPhone and put it down next to the laptop.");
    keys.ask(">> 3. Press Enter, then only listen, about 30 seconds.");
    p.pretend_play();
    first_part(log, p)?;
    let heard = keys.ask("\n>> Did the music stutter or stop in the last 12 seconds? Type y or n, then Enter: ");
    log.quiet(&format!("RESULT a second link while the iPhone plays | stuttered: {heard}"));

    log.say("\nNow the laptop takes them and gives them back, 12 times. About 2 minutes.");
    log.say("Nothing to press. Leave the iPhone locked. The music on it will stop, that is fine.");
    let (mut backs, tos) = ([Back::Now, Back::AtOnce, Back::LinkOnly, Back::Unreachable], [To::Now, To::LinkFirst, To::MusicFirst]);
    if let Err(e) = p.reachable(false).and_then(|()| p.reachable(true)) {
        log.say(&format!("RESULT Windows does not let a program stop calls from the AirPods: {e}"));
        backs[3] = Back::Now;
    }
    for i in 0..12 {
        // Every way back meets every way here once.
        turn(log, results, p, &format!("{}/12", i + 1), tos[i % 3], backs[i % 4], "the iPhone is locked")?;
    }

    log.say("\nThe same 6 times while the iPhone plays. Unlock it and keep it in your hand.");
    log.say(">> Each time it says PLAY: press play on the iPhone. Nothing else.");
    let tos = [To::Now, To::LinkFirst, To::NowListening];
    for i in 0..6 {
        log.say("\n   >> PLAY on the iPhone");
        p.pretend_play();
        let t = Instant::now();
        let plays = p.trace().first(t, ms(12_000), |s| matches!(s, Sign::Said(a) if a.link == Link::Music));
        log.say(if plays.is_some() { "   It plays." } else { "   No music heard from here, going on without." });
        std::thread::sleep(ms(2_500));
        let condition = if plays.is_some() { "the iPhone plays" } else { "the iPhone is awake, not playing" };
        turn(log, results, p, &format!("{}/6", i + 1), tos[i % 3], Back::Now, condition)?;
    }

    if !connected(log, p) {
        return Err("could not connect for the rest".into());
    }
    log.say("\nHow well does the laptop hear them while it plays? 28 seconds, nothing to do.");
    {
        // Silence that is played keeps the sound channel as busy as music.
        let _busy = play(p, 0.0)?;
        for (name, how) in [("fast, every one (the app)", Hearing::APP), ("easy (while connecting)", Hearing::CALLING), NOT_EVERY, ANY_APPLE] {
            hear(log, p, "while the laptop plays", name, how, ms(7_000))?;
        }
        p.listen(Hearing::APP)?;
    }
    if let Err(e) = buds_out(log, keys, results, p) {
        log.say(&format!("Skipped: {e}"));
    }
    if let Err(e) = with_the_microphone(log, keys, results, p) {
        log.say(&format!("Skipped: {e}"));
    }
    Ok(())
}

/// Can the silent one be made to speak without anything to hear? Then the ear pause could work for both.
fn both_ears(log: &Log, keys: &Keys, results: &mut Results, p: &mut dyn Pair) -> Result<(), Problem> {
    p.listen(Hearing::APP)?;
    log.say("\n>> 1. Pause everything on the iPhone and lock it. Pause everything on this laptop.");
    keys.ask(">> 2. Put both AirPods in, then press Enter.");
    if connected(log, p) {
        // There they tell both ears at once. Windows' documents give it to drivers only.
        log.say(&format!("RESULT Apple's own channel, without a driver: {}", p.try_private_channel()));
    }
    buds_out(log, keys, results, p)
}

/// Why is the ear pause late, or missing? Which way to listen hears the most, and what makes the
/// silent one speak up.
fn ears(log: &Log, keys: &Keys, results: &mut Results, p: &mut dyn Pair) -> Result<(), Problem> {
    p.listen(Hearing::APP)?;
    log.say("\n>> 1. Pause everything on the iPhone and lock it.");
    keys.ask(">> 2. Put both AirPods in, then press Enter.");
    if !connected(log, p) {
        return Err("could not connect".into());
    }
    log.say("\nYou hear a soft tone for 1 minute. Listen whether it ever stutters. Nothing to press.");
    {
        let _soft = play(p, 0.02)?;
        let searching = Hearing { search: true, ..Hearing::APP };
        let asking = Hearing { pace: Pace::Asking, ..Hearing::APP };
        let ways = [("as the app", Hearing::APP), ("with a device search", searching), ("asking", asking)];
        // There and back again, so that a change of the room does not look like one of the way.
        for (i, (name, how)) in ways.into_iter().chain(ways.into_iter().rev()).enumerate() {
            log.say(&format!("   Part {} of 6", i + 1));
            hear(log, p, "while the laptop plays", name, how, ms(10_000))?;
        }
        p.listen(Hearing::APP)?;
    }
    let heard = keys.ask("\n>> Did it stutter? Type the parts, 1 to 6, or n. Then Enter: ");
    log.quiet(&format!("RESULT stuttered in parts: {heard}"));
    buds_out(log, keys, results, p)
}

const NOT_EVERY: (&str, Hearing) = ("fast, the chip may skip", Hearing { every_one: false, ..Hearing::APP });
const ANY_APPLE: (&str, Hearing) = ("fast, no choice by the chip", Hearing { filter: Filter::AllApple, ..Hearing::APP });

/// The iPhone plays: how well are they heard, and can the laptop join in?
fn first_part(log: &Log, p: &mut dyn Pair) -> Result<(), Problem> {
    for (name, how) in [("fast, every one (the app)", Hearing::APP), NOT_EVERY, ANY_APPLE] {
        hear(log, p, "while the iPhone plays", name, how, ms(6_000))?;
    }
    p.listen(Hearing::APP)?;
    log.quiet(&format!("private channel without a driver: {}", p.try_private_channel()));
    log.say("   Now a second link while the iPhone plays. Does the music stutter?");
    let t = Instant::now();
    while t.elapsed() < ms(12_000) {
        p.warm();
        std::thread::sleep(ms(1_500));
    }
    let ups = p.trace().count(t, |s| *s == Sign::Link(true));
    let still = p.trace().last(|s| if let Sign::Said(a) = s { Some(a.link) } else { None });
    log.say(&format!("   The link came up {ups} times; the AirPods say {}.", still.map_or("nothing".into(), |l| format!("{l:?}"))));
    p.cut();
    std::thread::sleep(ms(1_500));
    Ok(())
}

fn hear(log: &Log, p: &mut dyn Pair, when: &str, name: &str, how: Hearing, time: Duration) -> Result<(), Problem> {
    p.listen(how)?;
    let t = Instant::now();
    std::thread::sleep(time);
    let pauses = p.trace().pauses(t);
    let at = |part| share(&pauses, part).map_or("-".into(), |d| d.as_millis().to_string());
    log.say(&format!(
        "   heard {when}, {name:<28} {:3} broadcasts, one every {} ms, 9 of 10 within {}, longest pause {}",
        pauses.len() + 1,
        at(0.5),
        at(0.9),
        at(1.0)
    ));
    Ok(())
}

// ---------------------------------------------------------------- there and back

/// A way to take the pair.
#[derive(Clone, Copy, Debug, PartialEq)]
enum To {
    /// What the app does without a warning: ask the driver for music and calls.
    Now,
    /// What the app does when the pointer was near first: the link is there already.
    LinkFirst,
    /// Calls only after the music is there.
    MusicFirst,
    /// As `Now`, while the radio goes on listening nearly all the time.
    NowListening,
}

impl To {
    fn name(self) -> &'static str {
        match self {
            To::Now => "music and calls (the app)",
            To::LinkFirst => "link ready before the click",
            To::MusicFirst => "music first, calls after",
            To::NowListening => "the app's, but listening on",
        }
    }
}

/// A way to give it back.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Back {
    /// What the app does: the sound is asked to stop; the link is cut when the driver answered,
    /// after 40 ms at the latest.
    Now,
    /// The link is cut in the same moment.
    AtOnce,
    /// The link is cut and nothing else.
    LinkOnly,
    /// As `Now`, and for as long as it takes the pair cannot call this PC back.
    Unreachable,
}

impl Back {
    fn name(self) -> &'static str {
        match self {
            Back::Now => "sound, link 40 ms later (the app)",
            Back::AtOnce => "sound and link at once",
            Back::LinkOnly => "link only",
            Back::Unreachable => "the app's, and cannot be called back",
        }
    }
}

/// The output can take a moment to accept sound after Windows says that it is there.
fn play(p: &dyn Pair, level: f32) -> Result<Tone, Problem> {
    let t = Instant::now();
    loop {
        match Tone::start(p.container(), level) {
            Err(_) if t.elapsed() < ms(2_000) => std::thread::sleep(ms(20)),
            other => return Ok(other?),
        }
    }
}

fn sound_is_on(p: &dyn Pair) -> bool {
    p.trace().last(|s| if let Sign::Sound(on) = s { Some(*on) } else { None }).unwrap_or(false)
}

/// How long the link and the sound took. For `LinkFirst` the sound counts from the request.
fn take(p: &mut dyn Pair, way: To) -> Result<(Option<Duration>, Option<Duration>), Problem> {
    const LIMIT: Duration = ms(12_000);
    p.listen(if way == To::NowListening { Hearing::APP } else { Hearing::CALLING })?;
    let (link, sound) = (|s: &Sign| *s == Sign::Link(true), |s: &Sign| *s == Sign::Sound(true));
    let t = Instant::now();
    let q: &dyn Pair = p;
    // Windows can report the link a moment after the sound.
    let link_of = |sound: Option<Duration>| q.trace().first(t, sound.unwrap_or(LIMIT) + ms(500), link);
    let took = match way {
        To::Now | To::NowListening => {
            q.ask(Request::Connect, Calls::With);
            let sound = q.trace().first(t, LIMIT, sound);
            (link_of(sound), sound)
        }
        To::MusicFirst => {
            q.ask(Request::Connect, Calls::Without);
            let sound = q.trace().first(t, LIMIT, sound);
            q.ask(Request::Connect, Calls::Only);
            (link_of(sound), sound)
        }
        To::LinkFirst => std::thread::scope(|s| {
            s.spawn(|| {
                bud_win::init_thread();
                q.warm();
            });
            let up = q.trace().first(t, ms(8_000), link);
            let clicked = Instant::now();
            q.ask(Request::Connect, Calls::With);
            (up, q.trace().first(clicked, LIMIT, sound))
        }),
    };
    p.listen(Hearing::APP)?;
    Ok(took)
}

/// Returns the moment of the click.
fn let_go(p: &dyn Pair, way: Back) -> Instant {
    let t = Instant::now();
    if way == Back::Unreachable {
        let _ = p.reachable(false);
    }
    if way == Back::LinkOnly {
        p.cut();
        return t;
    }
    let (asked, answered) = channel::<()>();
    std::thread::scope(|s| {
        s.spawn(move || {
            if way != Back::AtOnce {
                let _ = answered.recv_timeout(ms(40));
            }
            p.cut();
        });
        p.ask(Request::Disconnect, Calls::With);
        let _ = asked.send(());
    });
    t
}

/// Takes the pair one way, gives it back another, and notes every stage.
fn turn(log: &Log, results: &mut Results, p: &mut dyn Pair, n: &str, to: To, back: Back, condition: &'static str) -> Result<(), Problem> {
    log.quiet(&format!("--- {n}: {to:?}, {back:?}, {condition}"));
    let playing = condition == "the iPhone plays";
    let (link, sound) = take(p, to)?;
    let (q_link, q_sound) = if playing {
        ("CONNECT while the iPhone plays: request to link", "CONNECT while the iPhone plays: click to sound")
    } else {
        ("CONNECT: request to link", "CONNECT: click to sound")
    };
    results.add(q_link, to.name(), link);
    results.add(q_sound, to.name(), sound);
    let show = |d: Option<Duration>| d.map_or("NEVER".into(), |d| format!("{} ms", d.as_millis()));
    if sound.is_none() {
        log.say(&format!("   {n}  did not connect ({})", to.name()));
        p.cut();
        std::thread::sleep(ms(3_000));
        return Ok(());
    }
    std::thread::sleep(ms(2_000));

    let t = let_go(p, back);
    let taken = p.trace().taken(t, ms(12_000));
    let first = |sign: Sign| p.trace().first(t, ms(0), |s| *s == sign);
    let (off, down) = (first(Sign::Sound(false)), first(Sign::Link(false)));
    let again = down.and_then(|d| p.trace().first(t + d, ms(0), |s| *s == Sign::Link(true)));
    if back == Back::Unreachable && p.reachable(true).is_err() {
        // Once more, a moment later: this one must not stay.
        std::thread::sleep(ms(500));
        p.reachable(true)?;
    }
    let q = if playing { "HAND BACK, iPhone awake: click to iPhone has them" } else { "HAND BACK, iPhone locked: click to iPhone has them" };
    results.add("HAND BACK: click to sound off", back.name(), off);
    results.add("HAND BACK: click to link down", back.name(), down);
    results.add("HAND BACK: click to AirPods free", back.name(), taken.free);
    results.add(q, back.name(), taken.held);
    log.say(&format!(
        "   {n}  here in {} ({}), back in {} ({}){}",
        show(sound),
        to.name(),
        show(taken.held),
        back.name(),
        if again.is_some() { ", CAME BACK here by itself" } else { "" }
    ));
    let longest = p.trace().pauses(t).last().copied();
    log.quiet(&format!("   link {}, off {}, down {}, free {}, again {}, longest pause between broadcasts {}", show(link), show(off), show(down), show(taken.free), show(again), show(longest)));
    std::thread::sleep(ms(1_500));
    Ok(())
}

fn connected(log: &Log, p: &mut dyn Pair) -> bool {
    for _ in 0..3 {
        if sound_is_on(p) || take(p, To::Now).is_ok_and(|t| t.1.is_some()) {
            return true;
        }
        log.say("   Did not connect, once more.");
        p.cut();
        std::thread::sleep(ms(3_000));
    }
    false
}

// ---------------------------------------------------------------- taking one out

/// From the hand to the broadcast. Your own reaction is in the number, about 0.1 s either way.
fn buds_out(log: &Log, keys: &Keys, results: &mut Results, p: &mut dyn Pair) -> Result<(), Problem> {
    const Q: &str = "TAKE ONE OUT: your hand to the laptop hears it";
    if !connected(log, p) {
        return Err("could not connect".into());
    }
    let mut busy = Some(play(p, 0.0)?);
    let says = Announce::start("Simple-pods Lab").map_err(|e| log.say(&format!("Windows takes no word about music from here: {e}"))).ok();
    log.say("\nTake one out, 4 times. Both are in your ears now.");
    log.say("It counts 3, 2, 1, NOW. Pull it out exactly at NOW and keep it in your hand.");
    keys.ask(">> Press Enter to start.");
    for (side, name) in [(Side::Right, "RIGHT"), (Side::Left, "LEFT"), (Side::Right, "RIGHT"), (Side::Left, "LEFT")] {
        let worn = move |s: &Sign| match s {
            Sign::Said(a) => Some(if side == Side::Left { a.left.in_ear } else { a.right.in_ear }),
            _ => None,
        };
        log.say(&format!("\n   The {name} one:"));
        std::thread::sleep(ms(1_200));
        for n in ["3", "2", "1"] {
            log.say(&format!("   {n}"));
            std::thread::sleep(ms(800));
        }
        log.say("   NOW");
        let t = Instant::now();
        p.pretend(side, false);
        let out = |from: Instant, limit| p.trace().first(from, limit, |s| worn(s) == Some(false)).map(|d| from + d - t);
        let mut seen = out(t, ms(5_000));
        results.add(Q, if side == Side::Left { "left" } else { "right" }, seen);
        // Not by itself. What makes it speak up? A question over the link and a change of the volume
        // did not (laptop test 4, the ear tones). The third try there paused nothing: this tone
        // is no media player. But others saw it speak at every pause (d4rken-org/capod#750), and so did
        // his log once, 0.6 s after one.
        for (nudge, word, sound) in [
            ("the word \"paused\", and the music goes on", true, false),
            ("a second without sound", false, true),
            ("both", true, true),
        ] {
            if seen.is_some() {
                break;
            }
            let from = Instant::now();
            // A word that Windows did not take proves nothing about the AirPods.
            let mut heard_by = String::new();
            if word {
                if let Err(e) = says.as_ref().map_or(Err("there is no way to say it".into()), |a| a.say(false).map_err(|e| e.to_string())) {
                    log.say(&format!("RESULT {name} one was silent; {nudge}: NOT TRIED, {e}"));
                    continue;
                }
                std::thread::sleep(ms(200));
                heard_by = format!(" (Windows listens to: {})", Announce::whose_turn());
            }
            if sound {
                busy = None;
            }
            std::thread::sleep(ms(1_000));
            if busy.is_none() {
                busy = Some(play(p, 0.0)?);
            }
            if let Some(a) = &says {
                let _ = a.say(true);
            }
            seen = out(from, ms(4_000));
            let said = seen.map_or("still silent".into(), |s| format!("it told, {} ms later", (t + s - from).as_millis()));
            log.say(&format!("RESULT {name} one was silent; after {nudge}: {said}{heard_by}"));
        }
        if let Some(s) = seen {
            log.say(&format!("   Heard after {} ms.", s.as_millis()));
        }
        log.say("   >> Put it back in.");
        p.pretend(side, true);
        let back = Instant::now();
        p.trace().first(back, ms(6_000), |s| worn(s) == Some(true));
        std::thread::sleep(ms(3_000));
    }
    Ok(())
}

// ---------------------------------------------------------------- what the ear gets

/// How loud the tone is at the microphone, off and on. Louder until it is heard, never very loud.
fn find_the_tone(log: &Log, mic: &Mic, tone: &Tone) -> Option<(f32, f32)> {
    let loudness = |level: f32, time: Duration| {
        tone.set(level);
        std::thread::sleep(ms(450));
        let t = Instant::now();
        std::thread::sleep(time);
        let mut all: Vec<_> = mic.heard(t).iter().map(|h| h.1).collect();
        all.sort_by(f32::total_cmp);
        (share(&all, 0.1).unwrap_or(0.0), share(&all, 0.5).unwrap_or(0.0), share(&all, 0.95).unwrap_or(0.0))
    };
    let mut good = 0;
    for i in 0..30 {
        let level = [0.03, 0.06, 0.12, 0.2][(i / 5).min(3)];
        let (_, _, quiet) = loudness(0.0, ms(300));
        let (low, loud, _) = loudness(level, ms(300));
        good = if low > quiet * 3.0 && low > 0.0005 { good + 1 } else { 0 };
        log.say(&format!("   {}", if good > 0 { "heard, keep it there" } else { "not heard yet, move it closer" }));
        log.quiet(&format!("   level {level}: quiet {quiet:.5}, loud {loud:.5}, lowest {low:.5}"));
        if good == 3 {
            // The levels that counted, for the measurements.
            tone.set(0.0);
            return Some((quiet, loud));
        }
    }
    None
}

/// The app's automatic switching asks Windows what the sound is used for. Is the answer right?
fn check_usage(log: &Log, on: Option<GUID>, case: &str, sound: bool, call: bool) {
    std::thread::sleep(ms(500));
    let t = Instant::now();
    let buds: Vec<_> = on.into_iter().collect();
    // The microphone in use is the laptop's own.
    let right = Usage { sound, microphone: false, call, voice: call && sound, listens: call };
    let said = match audio::usage(&buds) {
        Ok(found) if found == right => "right".into(),
        Ok(found) => format!("WRONG, {found:?}"),
        Err(e) => format!("no answer, {e}"),
    };
    log.quiet(&format!("RESULT what Windows says the sound is used for | {case}: {said}, took {} ms", t.elapsed().as_millis()));
}

fn with_the_microphone(log: &Log, keys: &Keys, results: &mut Results, p: &mut dyn Pair) -> Result<(), Problem> {
    const LEVEL: f32 = 0.2;
    log.say("\nLast part, about a minute: when does it really go silent? The laptop's microphone listens for a beep.");
    log.say("Nothing is recorded, only how loud the beep is.");
    log.say(">> Take ONE AirPod out and hold its loudspeaker right against the laptop's microphone,");
    log.say(">> usually the tiny hole next to the camera. Leave the other one in. Quiet beeps will play.");
    keys.ask(">> Press Enter, then hold it there until the end.");
    p.listen(Hearing::APP)?;
    if !connected(log, p) {
        return Err("could not connect".into());
    }
    let on = p.container();
    check_usage(log, on, "nothing", false, false);
    let mic = Mic::start(on)?;
    log.quiet(&format!("microphone: {}", mic.name));
    check_usage(log, on, "a program listens", false, false);
    let mut tone = play(p, 0.0)?;
    check_usage(log, on, "it also has a silent player", false, true);
    tone.set(0.05);
    check_usage(log, on, "it also plays", true, true);
    let (quiet, _) = find_the_tone(log, &mic, &tone).ok_or("the beep was not heard; the rest of the log is fine")?;

    // Loudness as it is now: the hand moves.
    let start = |tone: &Tone, results: &mut Results| {
        let t = Instant::now();
        tone.set(LEVEL);
        std::thread::sleep(ms(900));
        let heard = mic.heard(t);
        let mut end: Vec<_> = heard.iter().filter(|h| h.0 > t + ms(600)).map(|h| h.1).collect();
        end.sort_by(f32::total_cmp);
        let loud = share(&end, 0.5).unwrap_or(0.0);
        results.add("REAL SOUND: start to the ear", "a player starts", edge(&heard, t, quiet, loud, true));
        loud
    };
    const STOP: &str = "REAL SILENCE: until the ear hears nothing";
    log.say("   Beeps, 12 times.");
    {
        let hush = Hush::new(on)?;
        log.quiet(&format!("the volume is set in the AirPods themselves: {}", hush.in_the_device()));
        type Act<'a> = &'a dyn Fn(bool) -> Result<(), Problem>;
        let ways: [(&str, Act); 3] = [
            ("the player stops (a pause)", &|_| Ok(())),
            ("Windows mutes the output", &|silent| Ok(hush.mute(silent)?)),
            ("volume to zero", &|silent| Ok(hush.volume_zero(silent)?)),
        ];
        for round in 0..12 {
            let (way, act) = ways[round % 3];
            let loud = start(&tone, results);
            let t = Instant::now();
            if round % 3 == 0 {
                tone.set(0.0);
            }
            let done = act(true);
            std::thread::sleep(ms(800));
            match done {
                Ok(()) => results.add(STOP, way, edge(&mic.heard(t), t, quiet, loud, false)),
                Err(e) => log.quiet(&format!("{way}: {e}")),
            }
            tone.set(0.0);
            std::thread::sleep(ms(300));
            let _ = act(false);
            std::thread::sleep(ms(300));
        }
    }

    log.say("   Now with handing back and connecting, 3 times. Keep holding it there.");
    for i in 0..3 {
        let loud = start(&tone, results);
        let t = let_go(p, Back::Now);
        let taken = p.trace().taken(t, ms(12_000));
        results.add("HAND BACK: click to real silence", Back::Now.name(), edge(&mic.heard(t), t, quiet, loud, false));
        log.quiet(&format!("   {}/3: back in {:?}", i + 1, taken));
        drop(tone);
        std::thread::sleep(ms(1_500));
        p.listen(Hearing::CALLING)?;
        let t = Instant::now();
        p.ask(Request::Connect, Calls::With);
        if p.trace().first(t, ms(12_000), |s| *s == Sign::Sound(true)).is_none() && !connected(log, p) {
            return Err("could not connect again".into());
        }
        tone = play(p, LEVEL)?;
        let playing = Instant::now();
        std::thread::sleep(ms(2_500));
        p.listen(Hearing::APP)?;
        let heard = mic.heard(t);
        results.add("CONNECT: click to the first sound in the ear", To::Now.name(), edge(&heard, t, quiet, loud, true));
        results.add("CONNECT: output ready to the first sound in the ear", To::Now.name(), edge(&heard, playing, quiet, loud, true));
        tone.set(0.0);
        std::thread::sleep(ms(500));
    }
    Ok(())
}

/// Not left half connected at the end.
fn give_back(p: &dyn Pair) {
    if sound_is_on(p) {
        let_go(p, Back::Now);
    }
}

// ---------------------------------------------------------------- the iPhone's own broadcasts

/// Does the iPhone tell the room that it plays, or that it is in a call?
fn iphone(log: &Log, keys: &Keys) -> Result<(), Problem> {
    #[derive(Default)]
    struct Near {
        loudness: HashMap<u64, i16>,
        chosen: Option<u64>,
        last: Option<u8>,
        quiet_since: u64,
    }
    log.say("\n>> Put the iPhone right next to the laptop, screen on.");
    keys.ask(">> Press Enter, then wait 4 seconds.");
    let near = Arc::new(Mutex::new(Near::default()));
    let (state, out, out2) = (near.clone(), log.clone(), log.clone());
    let _w = Watcher::start(
        Filter::AllApple,
        Pace::Fast,
        true,
        move |h: Heard| {
            let Some(action) = nearby::action(&h.data) else { return };
            let now = out.ms();
            let mut n = state.lock().unwrap();
            n.loudness.insert(h.address, h.rssi);
            // The address changes every few minutes: then the next one as close takes its place.
            if n.chosen.is_some() && n.chosen != Some(h.address) && now - n.quiet_since > 5_000 && h.rssi > -50 {
                n.chosen = Some(h.address);
            }
            if n.chosen == Some(h.address) {
                n.quiet_since = now;
                if n.last != Some(action) {
                    n.last = Some(action);
                    out.say(&format!("   iPhone at {} dBm says: {} ({action:#04x})", h.rssi, nearby::meaning(action)));
                }
            }
        },
        move |why| out2.say(&format!("Windows stopped the scan: {why:?}")),
    )?;
    std::thread::sleep(Duration::from_secs(4));
    {
        let mut n = near.lock().unwrap();
        let loudest = n.loudness.iter().max_by_key(|(_, r)| **r).map(|(a, r)| (*a, *r));
        let Some((address, rssi)) = loudest else {
            log.say("RESULT iPhone status: nothing heard");
            return Ok(());
        };
        log.say(&format!("   {} Apple devices heard, the closest at {rssi} dBm", n.loudness.len()));
        (n.chosen, n.quiet_since) = (Some(address), log.ms());
    }
    for step in [
        "Lock the iPhone, press play on the lock screen, wait 5 seconds, pause.",
        "Unlock it and play a video for 5 seconds.",
        "If you can: have someone call it, let it ring 5 seconds. Otherwise skip.",
    ] {
        log.say(&format!("\n>> {step}"));
        keys.ask(">> Press Enter when done.");
        log.quiet(&format!("RESULT iPhone status, done: {step}"));
    }
    Ok(())
}

/// The first version of this tool switched the pair's sound services off for a moment, and closing
/// the window then left them off. This switches them on again. Safe to repeat.
fn repair(log: &Log) -> Result<(), Problem> {
    let p = pair::find()?;
    let r = link::switch_sound_on(p.address)?;
    log.say(&format!("Sound services on again: {r:?} (0 = switched on, 87 = was on). Waiting for Windows."));
    let c = p.container.ok_or("Windows gives no container id for this pair.")?;
    let t = Instant::now();
    while audio::output(c)? == audio::Output::Missing && t.elapsed() < Duration::from_secs(40) {
        std::thread::sleep(ms(250));
    }
    log.say(&format!("\"Headphones\" output: {:?} after {} ms", audio::output(c)?, t.elapsed().as_millis()));
    Ok(())
}
