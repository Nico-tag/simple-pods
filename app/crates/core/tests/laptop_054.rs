//! The sixth test on the laptop, with app 0.5.4, replayed through today's engine:
//! laptop test 6. Seconds since the start of that app.

mod replay;
use bud_core::engine::Effect;

fn replayed() -> replay::Replay {
    replay::replay(include_str!("laptop-7.log"), None)
}

const CLICKS: [f64; 12] = [66.77, 99.10, 132.39, 158.20, 232.10, 260.86, 286.00, 317.38, 2332.77, 2408.13, 2442.13, 2477.44];

/// 01:52:19 and 01:55:08: into the case, the laptop's lid shut 3.8 and 2.8 s after they were let go,
/// and the iPhone never got them. Asleep, the laptop has no Bluetooth now, so that it cannot take
/// them. The third time (01:56:46) they were connected and stayed. Since 0.5.7 they are handed back
/// then as well, and never without a sleep.
#[test]
fn bluetooth_is_off_while_it_sleeps() {
    let r = replayed();
    for (sleeps, wakes) in [(1776.69, 1890.92), (1944.77, 2026.24)] {
        assert!(r.first(Effect::RadioOff, sleeps, sleeps + 0.1).is_some(), "at {sleeps}");
        assert!(r.first(Effect::OpenDoor, wakes, wakes + 0.1).is_some(), "at {wakes}");
    }
    let connected = 2039.44;
    assert!(r.first(Effect::HandBack, connected, connected + 0.1).is_some());
    let off = r.did.iter().filter(|(_, e)| *e == Effect::RadioOff).count();
    // Worn, that needs no switch since 0.8.0.
    assert_eq!(off, 2);
}

/// Four clicks in a row that brought them to nobody (02:01 to 02:04). 0.5.4 fetched them once more by
/// itself, 25 s after the first. That did not help either.
#[test]
fn no_second_try() {
    let r = replayed();
    for (from, to) in [(2332.8, 2398.0), (2408.2, 2435.9), (2442.2, 2473.2)] {
        assert_eq!(r.first(Effect::ConnectAudio, from, to), None, "after {from}");
    }
}

/// With the pair in his ears, a click on Hand Back changes nothing about who may call the laptop.
#[test]
fn a_click_leaves_the_door_alone() {
    let r = replayed();
    for t in CLICKS {
        assert_eq!(r.first(Effect::ShutDoor, t, t + 25.0), None, "at {t}");
    }
}
