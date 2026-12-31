//! The seventh test on the laptop, with app 0.5.7, replayed through today's engine:
//! laptop test 7. Seconds since its first start.

mod replay;
use bud_core::engine::{Effect, Phase};

/// Five Connects of six in these 20 minutes had no sound after 18 s. The app gave up then, he pressed "Try
/// Again", and the sound came 21.2 to 30.6 s after his first click, once without a second one.
#[test]
fn one_click_is_enough() {
    let r = replay::replay(include_str!("laptop-8.log"), None);
    for (click, sound) in [(429.707, 430.588), (578.352, 600.969), (797.822, 828.371), (858.234, 882.094), (923.519, 945.299), (1172.966, 1194.205)] {
        let during: Vec<Phase> = r.phases.iter().filter(|(t, _)| (click..sound).contains(&(*t as f64 / 1e3))).map(|(_, p)| *p).collect();
        assert_eq!(during, [Phase::Connecting], "after the click at {click}");
        // Nothing is cut meanwhile: a new link would begin the 21 s anew.
        assert_eq!(r.first(Effect::DropLink, click, sound), None);
    }
}

/// 20:51:12, 16 s after the case was opened: on the laptop, and nobody had pressed Connect. 28 s earlier the
/// same, for 0.3 s: closed in the case, they went by themselves.
#[test]
fn they_do_not_stay_uninvited() {
    let r = replay::replay(include_str!("laptop-8.log"), None);
    let came = 185.646;
    assert!(r.first(Effect::PassOn, came + 0.9, came + 1.1).is_some());
    assert_eq!(r.first(Effect::PassOn, 157.0, came), None);
    // Those he asked for stay until he hands them back.
    for (sound, back) in [(430.588, 549.6), (600.969, 785.8), (828.371, 843.1), (882.094, 908.3), (945.299, 1156.5)] {
        assert_eq!(r.first(Effect::PassOn, sound, back), None, "from {sound}");
    }
}
