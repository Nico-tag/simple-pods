//! Nothing paired yet, and the menu of the tray icon.

use super::*;

fn new_here() -> Sim {
    let mut s = Sim::new(Faults::default());
    s.unpair();
    s.wait(1_000);
    s.deliver(Msg::OpenFlyout);
    s.wait(1_000);
    s
}

/// The steps are read while he clicks in Windows' settings. They go with Esc or the tray icon.
#[test]
fn steps_01_stay_while_he_pairs_them() {
    let mut s = new_here();
    for m in [Msg::BluetoothSettings, Msg::Focus(Kind::Flyout, true), Msg::Focus(Kind::Flyout, false), Msg::Outside(Kind::Flyout)] {
        s.deliver(m);
        s.wait(3_000);
        assert!(s.host.is_open());
    }
    s.deliver(Msg::Close(Kind::Flyout));
    s.wait(1_000);
    assert!(!s.host.is_open());
}

/// Paired, the window shows them within seconds, also if Windows says nothing about it. From then on it
/// closes like any other time.
#[test]
fn steps_02_go_when_a_pair_is_there() {
    let mut s = new_here();
    assert_eq!(s.audio(), Audio::NotPaired);
    s.w.borrow_mut().paired = true;
    s.wait(3_000);
    assert_eq!((s.audio(), s.host.looks_for_a_pair()), (Audio::Disconnected, false));
    assert!(s.host.is_open());
    s.deliver(Msg::Outside(Kind::Flyout));
    s.wait(1_000);
    assert!(!s.host.is_open());
}

/// Closed, or with Bluetooth off, nobody looks for a pair every two seconds.
#[test]
fn steps_03_only_while_they_are_on_screen() {
    let mut s = new_here();
    assert!(s.host.looks_for_a_pair());
    s.bluetooth(false);
    s.wait(1_000);
    assert!(!s.host.looks_for_a_pair());
    s.bluetooth(true);
    s.deliver(Msg::Close(Kind::Flyout));
    s.wait(1_000);
    assert!(!s.host.looks_for_a_pair());
}

/// "Settings" in the menu opens the window with them. The next click on the icon opens it as usual.
#[test]
fn menu_01_settings() {
    let mut s = Sim::new(Faults::default());
    s.deliver(Msg::OpenSettings);
    s.wait(1_000);
    assert!(s.host.is_open() && s.view().at_settings);
    s.deliver(Msg::Close(Kind::Flyout));
    s.wait(1_000);
    s.deliver(Msg::OpenFlyout);
    s.wait(1_000);
    assert!(s.host.is_open() && !s.view().at_settings);
}

#[test]
fn text_03_the_short_words_on_the_icon() {
    let mut s = Sim::new(Faults::default());
    s.lid(true);
    s.wait(3_000);
    let text = s.view().tooltip();
    assert!(text.contains("L ") && text.contains(", R ") && text.contains("Case ") && !text.contains("Left"), "{text:?}");
}
