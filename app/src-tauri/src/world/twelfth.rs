//! The test of 0.8.0 on the laptop.

use super::*;
use Command::Disconnect;

const MINUTE: Millis = 60_000;

/// A video runs here when he shuts the lid. On waking, Windows first hands over what the pair said before
/// the sleep ("music", this PC's own), and at the same moment what it says now. The app took the old word
/// for the iPhone's music, and left them there.
#[test]
fn back_01_an_old_word_of_music_is_not_the_iphone() {
    for says_asleep in [true, false] {
        for gap in [2_000, 5_000] {
            let mut s = Sim::with_turns(false, Faults { says_asleep, calls_after_radio_only: true, worn_gap: gap, ..Faults::default() });
            s.set("back_on_wake", true);
            s.connect_and_wait();
            s.play();
            s.wait(MINUTE);
            s.sleep_while(MINUTE, |w| {
                w.iphone_has_them();
                w.iphone = Iphone::Quiet;
            });
            s.hears_an_old_word(5);
            s.wait(20_000);
            assert!(s.sound(), "says asleep {says_asleep}, every {gap} ms");
        }
    }
}

/// But what plays there now stays there, and also what ends only later.
#[test]
fn back_02_music_that_goes_on_stays() {
    for ends in [None, Some(12_000)] {
        let mut s = Sim::with_turns(false, Faults { says_asleep: true, calls_after_radio_only: true, ..Faults::default() });
        s.set("back_on_wake", true);
        s.connect_and_wait();
        s.play();
        s.wait(MINUTE);
        s.sleep_while(MINUTE, |w| {
            w.iphone_has_them();
            w.iphone = Iphone::Music;
        });
        s.hears_an_old_word(5);
        s.stop();
        let t = s.now();
        if let Some(ms) = ends {
            s.wait(ms);
            s.iphone(Iphone::Quiet);
        }
        s.wait(MINUTE);
        assert_eq!((s.whose(), s.requests(t)), (Has::Iphone, 0), "{ends:?}");
    }
}

/// Worn, they never tell the case's battery. After a sleep, or a new start of the app, it was gone.
#[test]
fn case_01_its_battery_stays_known() {
    let mut s = Sim::with_turns(false, Faults { says_asleep: true, calls_after_radio_only: true, ..Faults::default() });
    s.connect_and_wait();
    s.put(Side::Left, Case);
    s.put(Side::Right, Case);
    s.wait(5_000);
    assert!(s.view().tooltip().contains("Case 60%"), "{}", s.view().tooltip());
    s.put(Side::Left, Ear);
    s.put(Side::Right, Ear);
    s.wait(MINUTE);
    s.sleep_while(MINUTE, |w| w.iphone_has_them());
    s.wait(MINUTE);
    assert!(s.view().tooltip().contains("Case 60%"), "{}", s.view().tooltip());
    s.start_the_app_again();
    s.wait(MINUTE);
    assert!(s.view().tooltip().contains("Case 60%"), "{}", s.view().tooltip());
    s.click(Disconnect);
}
