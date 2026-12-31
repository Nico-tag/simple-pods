//! The log of the test of 0.5.7: laptop test 7.

use super::*;
use Command::{Connect, Disconnect};

const MINUTE: Millis = 60_000;

// ------------------------------------------------------------------ the loop after waking up

/// The sound had just changed when the laptop fell asleep, and the app meant to look again 120 ms later.
/// Awake, it took that for a new sleep, asked everything anew, got an answer, and took the same for a new
/// sleep: 60 times a second, until he started it anew. The card came and went, a click beside it did
/// nothing, and the tray icon opened nothing.
#[test]
fn loop_01_a_sleep_is_noticed_once() {
    for (says_asleep, wakes_to_a_message) in [(false, true), (true, true), (false, false), (true, false)] {
        for just_before in [0, 40, 100] {
            let mut s = Sim::with_turns(false, Faults { says_asleep, wakes_to_a_message, says_awake_after: None, ..Faults::default() });
            s.connect_and_wait();
            s.w.borrow_mut().sound_off();
            s.wait(just_before);
            let scans = s.w.borrow().scans.len();
            s.sleep(8 * MINUTE);
            s.wait(MINUTE);
            let anew = s.w.borrow().scans.len() - scans;
            assert!(anew <= 3, "it began to listen {anew} times ({says_asleep}, {just_before} ms)");
            // And everything works.
            s.click(Connect);
            s.wait(5_000);
            assert!(s.sound());
        }
    }
}

/// Messages without end, whatever sends them: what is due is still done.
#[test]
fn loop_02_messages_do_not_hold_up_the_clock() {
    let mut s = Sim::with_turns(false, Faults::default());
    s.open_window();
    s.host.on(Msg::Focus(Kind::Flyout, true));
    s.host.on(Msg::Focus(Kind::Flyout, false));
    s.host.settle();
    assert!(s.window());
    s.w.borrow_mut().chatter = true;
    s.w.borrow_mut().say(Msg::Focus(Kind::Popup, false));
    s.wait(1_000);
    assert!(!s.window(), "a click beside the window did not close it");
}

/// They are to stay, and he switches Bluetooth off and on just after waking. What the app was about to do
/// with them a moment later is no longer due. Found by a random story, no. 1383.
#[test]
fn loop_03_bluetooth_off_just_after_waking() {
    for heard_for in (0..2_000).step_by(100) {
        let mut s = Sim::with_turns(false, Faults { says_asleep: true, ..Faults::default() });
        s.set("hand_back_on_sleep", false);
        s.set("back_on_wake", true);
        s.connect_and_wait();
        s.wait(20_000);
        s.sleep(8 * MINUTE);
        s.wait(heard_for);
        s.bluetooth(false);
        s.wait(700);
        s.bluetooth(true);
        s.wait(MINUTE);
        assert_eq!((s.whose(), s.sound()), (Has::Laptop, true), "off after {heard_for} ms");
    }
}

// ------------------------------------------------------------------ Windows needs 21 s for the sound

/// 21:02:25 to 21:02:49. The link was there after 3.1 s and the sound 20.7 s later. The app gave up at 18 s,
/// he pressed "Try again", and it came at the same moment as it would have without.
#[test]
fn slow_01_it_waits() {
    for (paging, sound_after_link) in [(400, 20_600), (1_750, 20_900), (3_100, 20_750), (9_600, 20_950)] {
        let mut s = Sim::with_turns(false, Faults { paging, sound_after_link, ..Faults::default() });
        let t = s.now();
        s.click(Connect);
        s.wait(paging + sound_after_link + 1_500);
        assert!(s.sound(), "after {} ms", paging + sound_after_link);
        assert!(!s.story().contains(&Phase::ConnectFailed), "it gave up too soon");
        assert!(s.requests(t) <= 6);
        s.wait(MINUTE);
        assert_eq!((s.whose(), s.phase()), (Has::Laptop, Phase::Idle));
    }
}

/// Heard, but nothing ever comes: it says so, 32 to 40 s after the click.
#[test]
fn slow_02_not_for_ever() {
    let mut s = Sim::with_turns(false, Faults { refused: 99, ..Faults::default() });
    s.click(Connect);
    s.wait(28_000);
    assert_eq!(s.phase(), Phase::Connecting);
    s.wait(13_000);
    assert_eq!(s.phase(), Phase::ConnectFailed);
}

/// Handed back and fetched again while Windows is slow, over and over.
#[test]
fn slow_03_again_and_again() {
    let mut s = Sim::with_turns(false, Faults { paging: 1_000, sound_after_link: 20_800, ..Faults::default() });
    for n in 1..=5 {
        s.click(Connect);
        s.wait(23_000);
        assert!(s.sound(), "no. {n}");
        s.wait(30_000);
        s.click(Disconnect);
        s.wait(12_000);
        assert_eq!(s.whose(), Has::Iphone, "no. {n}");
    }
    assert!(!s.story().contains(&Phase::ConnectFailed));
}

/// Slow each time, also when he gave up waiting: from the second one on the window says what ends it. Once
/// Bluetooth was off and on, or a Connect was quick, it says no more of it.
#[test]
fn slow_04_what_helps_is_said_the_second_time() {
    let mut s = Sim::with_turns(false, Faults { paging: 1_000, sound_after_link: 20_800, ..Faults::default() });
    let hint = |s: &Sim| s.view().slow_again;
    s.click(Connect);
    s.wait(14_000);
    assert!(!hint(&s));
    s.wait(20_000);
    s.click(Disconnect);
    s.wait(15_000);
    s.click(Connect);
    s.wait(14_000);
    assert!(hint(&s) && s.phase() == Phase::Connecting);
    s.wait(20_000);
    s.bluetooth(false);
    s.wait(5_000);
    s.bluetooth(true);
    s.w.borrow_mut().faults.sound_after_link = 300;
    s.wait(5_000);
    assert!(!hint(&s));
    s.click(Connect);
    s.wait(5_000);
    assert!(s.sound() && !hint(&s));
}

// ------------------------------------------------------------------ they come by themselves

/// In his ears, the iPhone has them, and 16 s after he opened the case they are on the laptop as well.
fn come_by_themselves(touched: Option<Millis>, plays: bool) -> Sim {
    let mut s = Sim::worn_with_iphone(Faults::default());
    s.set("take_turns", false);
    s.lid(false);
    s.lid(true);
    s.wait(13_000);
    if plays {
        s.w.borrow_mut().playing = true;
        s.w.borrow_mut().say(Msg::Playing(true));
    }
    s.w.borrow_mut().hands = touched.map(|ago| s.now() - ago);
    s.w.borrow_mut().plan(1, Ev::WindowsTakesBack);
    s.wait(1_500);
    s
}

/// 20:51:12, nobody had pressed Connect: on to the iPhone. That is the rule for the first 6 s since 0.4.0.
#[test]
fn alone_01_back_to_the_iphone() {
    let mut s = come_by_themselves(Some(20_000), false);
    s.wait(8_000);
    // Whether the iPhone takes them so soon, `world.rs` has no word for: at 20:50:44 it did, after 3 s.
    assert!(!s.sound() && s.whose() != Has::Laptop);
    s.wait(MINUTE);
    assert!(!s.sound(), "it keeps coming back");
}

/// He may have clicked in Windows' own list. Or something plays here, or Windows does not say when the
/// mouse was used: they stay.
#[test]
fn alone_02_unless_he_may_have_wanted_it() {
    for (touched, plays) in [(Some(1_000), false), (Some(20_000), true), (None, false)] {
        let mut s = come_by_themselves(touched, plays);
        s.wait(8_000);
        assert_eq!((s.whose(), s.sound()), (Has::Laptop, true), "{touched:?} {plays}");
    }
}

// ------------------------------------------------------------------ Windows says nothing about the link

/// The app starts while the link is up, and Windows never tells that it went down. At 21:26:30, 21:35:40 and
/// 21:38:50 the app then saw "a link that came by itself" with each opening of the case, let go three times
/// of what was not there, and said that Windows does not let go.
#[test]
fn silent_01_no_letting_go_of_nothing() {
    let mut s = Sim::with_turns(false, Faults { no_link_news: true, ..Faults::default() });
    s.connect_and_wait();
    s.wait(20_000);
    s.start_the_app_again();
    s.wait(10_000);
    s.click(Disconnect);
    s.wait(20_000);
    assert_eq!(s.whose(), Has::Iphone);
    s.puts_them_away();
    s.wait(5 * MINUTE);
    let t = s.now();
    s.lid(true);
    s.wait(20_000);
    assert_eq!(s.count(t, |d| matches!(d, Do::PassOn(..) | Do::HandBack(..) | Do::DropLink(_))), 0);
    assert!(!s.story().contains(&Phase::DisconnectFailed));
}

/// A link that comes late and without the sound goes on to the iPhone, as with a Windows that tells of it.
#[test]
fn silent_02_a_late_link_goes_on() {
    let calls = Faults { no_link_news: true, calls_late: Some(26_000), ..Faults::default() };
    let mut s = Sim::with_turns(false, calls);
    s.connect_and_wait();
    s.wait(20_000);
    s.puts_them_away();
    s.wait(13_000);
    s.lid(true);
    s.wait(MINUTE);
    assert!(!s.w.borrow().link && s.whose() != Has::Laptop, "it keeps the pair without a use");
}
