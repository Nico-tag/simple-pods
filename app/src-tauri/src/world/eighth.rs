//! The test of 0.5.7 on the laptop.

use super::*;
use Command::{Connect, Disconnect};

const MINUTE: Millis = 60_000;

// ------------------------------------------------------------------ Auto hand back

/// Switched on, with these minutes for "nobody uses this PC" and for "no sound".
fn auto(unused: u8, silent: u8, faults: Faults) -> Sim {
    let mut s = Sim::with_turns(false, faults);
    s.set("auto_hand_back", true);
    s.set("unused_minutes", unused);
    s.set("silent_minutes", silent);
    s.connect_and_wait();
    s
}

/// Off unless he switches it on, and then nothing here changes: worn and silent for hours, they stay.
#[test]
fn auto_01_off() {
    let mut s = Sim::with_turns(false, Faults::default());
    s.connect_and_wait();
    let t = s.now();
    s.wait(3 * 60 * MINUTE);
    assert_eq!((s.hand_backs(t), s.whose()), (0, Has::Laptop));
    // Nor does the app look once a second what plays, for nobody needs to know.
    assert!(s.w.borrow().watched.is_none());
}

/// Nobody touches the PC and it is silent: the short time, from the last sound or the last touch. And one
/// way only: what starts here afterwards does not bring them back.
#[test]
fn auto_02_nobody_uses_this_pc() {
    for minutes in [1, 3, 10] {
        let mut s = auto(minutes, 30, Faults::default());
        s.play();
        s.wait(3 * MINUTE);
        s.stop();
        let t = s.now();
        s.types(MINUTE);
        s.wait(Millis::from(minutes) * MINUTE - 10_000);
        assert_eq!((s.hand_backs(t), s.whose()), (0, Has::Laptop), "{minutes} min: too soon");
        s.wait(25_000);
        assert_eq!((s.hand_backs(t), s.whose()), (1, Has::Iphone), "{minutes} min");
        s.play();
        s.wait(5 * MINUTE);
        assert_eq!((s.requests(t), s.whose()), (0, Has::Iphone), "they came back by themselves");
    }
}

/// He types all the time, and nothing is to be heard: the long time.
#[test]
fn auto_03_no_sound_while_he_types() {
    let mut s = auto(3, 30, Faults::default());
    let t = s.now();
    s.types(29 * MINUTE);
    assert_eq!(s.hand_backs(t), 0);
    s.types(MINUTE + 15_000);
    assert_eq!((s.hand_backs(t), s.whose()), (1, Has::Iphone));
}

/// A film with the hands off the keyboard, on the buds or over the loudspeakers, or a call in which nobody
/// says a word: they stay.
#[test]
fn auto_04_not_while_something_plays() {
    let mut s = auto(1, 1, Faults::default());
    let t = s.now();
    s.play();
    s.wait(120 * MINUTE);
    s.choose_output(Output::Speakers);
    s.wait(20 * MINUTE);
    s.choose_output(Output::Buds);
    s.stop();
    s.wait(20_000);
    s.call_here(true);
    s.wait(60 * MINUTE);
    assert_eq!((s.hand_backs(t), s.whose()), (0, Has::Laptop));
    s.call_here(false);
    s.wait(MINUTE + 15_000);
    assert_eq!((s.hand_backs(t), s.whose()), (1, Has::Iphone));
}

/// A new time counts from the moment he sets it. Or they would go while he looks at the settings.
#[test]
fn auto_05_a_new_time() {
    let mut s = auto(30, 60, Faults::default());
    s.wait(10 * MINUTE);
    let t = s.now();
    s.set("unused_minutes", 1);
    s.wait(MINUTE - 5_000);
    assert_eq!(s.hand_backs(t), 0);
    s.wait(20_000);
    assert_eq!(s.hand_backs(t), 1);
    // And off is off at once.
    s.wait(MINUTE);
    s.click(Connect);
    s.wait(30_000);
    let t = s.now();
    s.set("auto_hand_back", false);
    s.wait(90 * MINUTE);
    assert_eq!((s.hand_backs(t), s.whose()), (0, Has::Laptop));
}

/// Nobody comes for them: it is not tried again and again.
#[test]
fn auto_06_once() {
    let mut s = auto(1, 30, Faults { iphone_takes: None, ..Faults::default() });
    let t = s.now();
    s.wait(30 * MINUTE);
    assert_eq!((s.hand_backs(t), s.whose()), (1, Has::Nobody));
    // The button is the same as ever.
    s.click(Connect);
    s.wait(20_000);
    let t = s.now();
    s.click(Disconnect);
    s.wait(5_000);
    assert_eq!(s.hand_backs(t - 1), 1);
}

/// A sleep in between: they are here again, and the time runs anew.
#[test]
fn auto_07_after_a_sleep() {
    let mut s = auto(5, 30, Faults { stays_connected_asleep: true, says_asleep: true, door_stuck: false, ..Faults::default() });
    s.set("hand_back_on_sleep", false);
    s.wait(4 * MINUTE);
    s.sleep(60 * MINUTE);
    let t = s.now();
    s.wait(4 * MINUTE);
    assert_eq!((s.hand_backs(t), s.whose()), (0, Has::Laptop));
    s.wait(MINUTE + 15_000);
    assert_eq!((s.hand_backs(t), s.whose()), (1, Has::Iphone));
}

/// Windows does not say whether somebody types: then only the long time counts.
#[test]
fn auto_08_hands_unknown() {
    let mut s = auto(1, 10, Faults::default());
    s.w.borrow_mut().hands = None;
    let t = s.now();
    s.wait(9 * MINUTE);
    assert_eq!(s.hand_backs(t), 0);
    s.wait(MINUTE + 15_000);
    assert_eq!((s.hand_backs(t), s.whose()), (1, Has::Iphone));
}

// ------------------------------------------------------------------ "Hand back when this PC sleeps" is off

/// Since 0.6.0 the coming back has a switch of its own. Who had the first one off gets it on
/// (`settings.rs`).
fn stays() -> Sim {
    let mut s = Sim::with_turns(false, Faults { says_asleep: true, ..Faults::default() });
    s.set("hand_back_on_sleep", false);
    s.set("back_on_wake", true);
    s.connect_and_wait();
    s.wait(5 * MINUTE);
    s
}

impl Sim {
    /// The lid is shut until the chime: Windows drops them, and the iPhone takes them, twice of twice.
    fn sleep_until_the_chime(&mut self, then: impl FnOnce(&mut World)) {
        self.sleep_while(10 * MINUTE, |w| {
            w.iphone_has_them();
            then(w);
        });
    }
}

/// Awake again they are here, without a click. For however long it slept.
#[test]
fn stay_01_back_on_waking() {
    let mut s = stays();
    let (t, cards) = (s.now(), s.cards());
    s.sleep_until_the_chime(|_| ());
    s.wait(12_000);
    assert_eq!((s.whose(), s.sound(), s.hand_backs(t - 1), s.cards()), (Has::Laptop, true, 0, cards));
    // Once for each sleep: what he does afterwards is his.
    s.wait(MINUTE);
    s.picks_on_the_iphone();
    s.wait(5 * MINUTE);
    assert_eq!(s.whose(), Has::Iphone);
}

/// Never out of music or a call on the iPhone, and not when it stops a moment later either.
#[test]
fn stay_02_not_from_music_or_a_call() {
    for does in [Iphone::Music, Iphone::Call, Iphone::Ringing] {
        let mut s = stays();
        let t = s.now();
        s.sleep_until_the_chime(|w| w.iphone = does);
        s.wait(20_000);
        assert_eq!((s.whose(), s.requests(t)), (Has::Iphone, 0), "{does:?}");
        s.iphone(Iphone::Quiet);
        s.wait(5 * MINUTE);
        assert_eq!((s.whose(), s.requests(t)), (Has::Iphone, 0), "{does:?}, over");
    }
}

/// Put away meanwhile, or handed back before the sleep: that was the end of it.
#[test]
fn stay_03_not_when_he_was_done() {
    let mut s = stays();
    let t = s.now();
    s.sleep_until_the_chime(|w| {
        w.buds = [Case; 2];
        w.told = true;
    });
    s.wait(MINUTE);
    assert_eq!(s.requests(t), 0, "from the case");
    let mut s = stays();
    s.click(Disconnect);
    s.wait(10_000);
    let t = s.now();
    s.sleep(10 * MINUTE);
    s.wait(MINUTE);
    assert_eq!((s.whose(), s.requests(t)), (Has::Iphone, 0), "after Hand Back");
}

/// He is quicker, and one of the two is enough.
#[test]
fn stay_04_he_clicks_himself() {
    for after in [100, 1_000, 3_000] {
        let mut s = stays();
        s.sleep_until_the_chime(|_| ());
        s.wait(after);
        s.click(Connect);
        s.wait(10_000);
        assert!(s.sound(), "{after} ms");
        let t = s.now();
        s.wait(MINUTE);
        s.click(Disconnect);
        s.wait(5 * MINUTE);
        assert_eq!((s.whose(), s.requests(t)), (Has::Iphone, 0), "{after} ms");
    }
}

/// Bluetooth is there only after the PC, or Windows says late that it is awake. A click before that is
/// not lost: up to 0.5.7 it was.
#[test]
fn stay_06_a_click_right_after_waking() {
    for on_sleep in [true, false] {
        for says_awake_after in [Some(300), Some(2_000), None] {
            let mut s = Sim::with_turns(false, Faults { says_asleep: true, says_awake_after, ..Faults::default() });
            s.set("hand_back_on_sleep", on_sleep);
            s.sleep(10 * MINUTE);
            s.wait(100);
            s.click(Connect);
            s.wait(200);
            s.deliver(Msg::Bluetooth(Bluetooth::On));
            s.wait(12_000);
            assert!(s.sound(), "{on_sleep}, {says_awake_after:?}");
        }
    }
}

/// Not in the room when the laptop wakes: later they come only when he says so.
#[test]
fn stay_05_not_much_later() {
    let mut s = stays();
    let t = s.now();
    s.walk_away();
    s.sleep_until_the_chime(|_| ());
    s.wait(3 * MINUTE);
    s.come_back();
    s.wait(MINUTE);
    assert_eq!((s.whose(), s.requests(t)), (Has::Iphone, 0));
}

// ------------------------------------------------------------------ the card

/// He opens the case, puts one in, then the other, and shuts the case. The card waits for his click.
#[test]
fn card_01_time_to_press_connect() {
    let mut s = Sim::new(Faults { iphone_takes: Some(1_500), ..Faults::default() });
    s.lid(true);
    s.wait(1_500);
    assert!(s.card());
    s.put(Side::Right, Ear);
    s.wait(3_000);
    assert!(s.card(), "gone when the first one was in");
    s.put(Side::Left, Ear);
    s.wait(1_500);
    s.lid(false);
    s.wait(3_000);
    assert!(s.card(), "gone with the lid");
    s.click(Connect);
    s.wait(6_000);
    assert!(s.sound() && !s.card());
}

/// If he does nothing, it goes by itself, and does not come back.
#[test]
fn card_02_and_then_it_goes() {
    let mut s = Sim::new(Faults { iphone_takes: Some(1_500), ..Faults::default() });
    s.lid(true);
    s.wait(1_500);
    s.put(Side::Right, Ear);
    s.wait(300);
    s.put(Side::Left, Ear);
    s.wait(13_000);
    assert!(!s.card());
    s.lid(false);
    s.wait(MINUTE);
    assert_eq!((s.card(), s.cards()), (false, 1));
}

/// A click somewhere else closes it, in every state, and it does not come back for the same opening.
#[test]
fn card_04_a_click_outside() {
    for state in 0..4 {
        let mut s = Sim::new(Faults { refused: if state == 2 { 99 } else { 0 }, ..Faults::default() });
        s.lid(true);
        s.wait(1_500);
        if state > 0 {
            s.click(Connect);
        }
        // Waiting, connecting, failed, connected.
        s.wait([0, 300, 40_000, 1_400][state]);
        assert!(s.card(), "state {state}: {:?}", s.phase());
        s.deliver(Msg::Outside(Kind::Popup));
        assert!(!s.card(), "state {state}: {:?}", s.phase());
        s.wait(20_000);
        assert_eq!(s.cards(), 1, "state {state}");
        // Connecting goes on without the card.
        assert_eq!(s.sound(), state == 1 || state == 3, "state {state}");
    }
}

/// The click that was under way when it came up was not meant for it.
#[test]
fn card_05_not_by_the_click_before() {
    let mut s = Sim::new(Faults::default());
    s.lid(true);
    while !s.card() {
        s.wait(STEP);
    }
    s.deliver(Msg::Outside(Kind::Popup));
    assert!(s.card());
}

/// Opened and shut again with both inside: that was a look at the battery. It goes with the lid.
#[test]
fn card_03_shut_again() {
    let mut s = Sim::new(Faults::default());
    s.lid(true);
    s.wait(3_000);
    assert!(s.card());
    s.lid(false);
    s.wait(2_500);
    assert!(!s.card());
}
