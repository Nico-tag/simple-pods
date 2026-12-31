//! Other AirPods and Beats, as public sources describe them (`MODELS.md` at the top of the repository). No real one was here:
//! these stories show that the app does what it should if the sources are right, and nothing
//! rash if they are not.

use super::*;
use Command::{Connect, Disconnect};
use Side::{Left, Right};
use bud_core::models::{self, Form, Wear};

fn with(model: u16) -> Faults {
    Faults { model, untold: [false; 2], ..Faults::default() }
}

/// Headphones go on and off the head in one piece.
fn both(s: &mut Sim, to: Place) {
    s.put(Left, to);
    s.put(Right, to);
}

/// On the head, the iPhone has them.
fn on_the_head(model: u16) -> Sim {
    let mut s = Sim::new(with(model));
    both(&mut s, Hand);
    s.wait(2_000);
    both(&mut s, Ear);
    s.w.borrow_mut().holder = Has::Iphone;
    s.wait(40_000);
    s
}

fn playing(s: &Sim) -> bool {
    s.w.borrow().playing
}

/// Every model: connect, listen, disconnect. No card without a case that opens.
#[test]
fn every_model_connects_and_goes_back() {
    for m in models::ALL {
        let mut s = on_the_head(m.id);
        let cards = s.cards();
        s.click(Connect);
        s.wait(5_000);
        assert!(s.sound(), "{}", m.name);
        s.play();
        s.wait(60_000);
        assert!(playing(&s), "{}: paused for no reason", m.name);
        let v = s.view();
        let p = v.pair.expect(m.name);
        assert_eq!(p.left.battery, Some(80), "{}", m.name);
        if m.form != Form::Buds {
            assert!(!p.any_in_case && p.case.battery.is_none(), "{}", m.name);
            assert_eq!(s.cards(), cards, "{}: a card", m.name);
            assert!(v.tooltip().ends_with("Battery 80%"), "{:?}", v.tooltip());
        }
        s.click(Disconnect);
        s.wait(8_000);
        assert_eq!((s.sound(), s.phase()), (false, Phase::HandedBack), "{}", m.name);
    }
}

/// Taken off: it pauses. Back on: it goes on. Only where the headphones say so.
#[test]
fn off_the_head_and_on_again() {
    for m in models::ALL.iter().filter(|m| m.form != Form::Buds) {
        let mut s = on_the_head(m.id);
        s.click(Connect);
        s.wait(5_000);
        s.play();
        s.wait(20_000);
        both(&mut s, Hand);
        s.wait(3_000);
        assert_eq!(playing(&s), m.wear == Wear::Unknown, "{} off", m.name);
        both(&mut s, Ear);
        s.wait(3_000);
        assert!(playing(&s), "{} on again", m.name);
    }
}

/// The sound drops out and he connects again. What was paused goes on, also when the headphones
/// never say that they are worn.
#[test]
fn it_goes_on_after_connecting_again() {
    for id in [0x200A, 0x2006, 0x2011, 0x2010] {
        let mut s = on_the_head(id);
        s.click(Connect);
        s.wait(5_000);
        s.play();
        s.wait(20_000);
        s.walk_away();
        s.wait(12_000);
        assert!(!s.sound() && !playing(&s), "{id:04x}");
        s.come_back();
        s.wait(2_000);
        s.click(Connect);
        s.wait(6_000);
        assert!(s.sound() && playing(&s), "{id:04x}: stays paused");
    }
}

/// Automatic switching trusts a model nobody tried only after this pair has told of music or a
/// call. Until then "nobody has them" could simply be all it ever says.
#[test]
fn nothing_is_taken_from_a_model_that_never_told_of_a_call() {
    for id in [0x200A, 0x2014, 0x2012] {
        let mut s = on_the_head(id);
        s.set("take_turns", true);
        s.wait(2_000);
        s.play();
        s.wait(8_000);
        assert!(!s.sound(), "{id:04x}: taken on trust");
        s.stop();
        // Now it has told of music once.
        s.iphone(Iphone::Music);
        s.wait(5_000);
        s.iphone(Iphone::Quiet);
        s.wait(5_000);
        s.play();
        s.wait(8_000);
        assert!(s.sound() && s.view().goes_back, "{id:04x}: not taken");
    }
}

/// Without a word about being worn there is no automatic switching at all.
#[test]
fn never_worn_means_never_taken() {
    let mut s = on_the_head(0x2011);
    s.set("take_turns", true);
    s.iphone(Iphone::Music);
    s.wait(5_000);
    s.iphone(Iphone::Quiet);
    s.wait(5_000);
    s.play();
    s.wait(10_000);
    assert!(!s.sound());
}

/// What the windows are told, also when the headphones are not heard.
#[test]
fn the_window_knows_the_kind() {
    let mut s = Sim::new(Faults { lost: 100, ..with(0x200A) });
    s.wait(1_000);
    let k = s.view().kind;
    assert_eq!((k.form, k.wear, k.tested, k.airpods), (Form::Headphones, true, false, true));
    assert!(s.view().pair.is_none());
    let k = Sim::new(Faults::default()).view().kind;
    assert_eq!((k.form, k.wear, k.tested, k.airpods), (Form::Buds, true, true, true));
    let k = Sim::new(with(0x2010)).view().kind;
    assert_eq!((k.form, k.wear, k.tested, k.airpods), (Form::Neckband, false, false, false));
}
