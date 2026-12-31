//! The fourth test on the laptop, with app 0.5.1 and automatic switching on, replayed through today's
//! engine: laptop test 4.

mod replay;
use bud_core::engine::Effect;

fn replayed() -> replay::Replay {
    replay::replay(include_str!("laptop-5.log"), Some(0))
}

/// When 0.5.1 took them because a program had opened the microphone, in seconds. In none of them
/// could anybody be heard.
const TOOK_FOR_A_CALL: [f64; 12] =
    [646.60, 668.85, 1058.77, 1106.78, 1150.57, 1636.57, 1913.04, 2113.64, 2203.38, 2612.03, 2725.98, 2753.37];

#[test]
fn an_open_microphone_takes_nothing() {
    let r = replayed();
    for t in TOOK_FOR_A_CALL {
        assert_eq!(r.first(Effect::ConnectAudio, t - 0.5, t + 3.0), None, "at {t}");
    }
}

/// When it took them for a video. That stays, and at once.
#[test]
fn a_video_still_takes_them() {
    let r = replayed();
    for t in [895.88, 1549.63, 1849.56, 2083.20, 2147.24, 2313.10, 2390.65] {
        let asked = r.first(Effect::ConnectAudio, t - 0.5, t + 3.0);
        println!("a video at {t}: asked at {asked:?}");
        assert!(asked.is_some_and(|a| a < t + 0.1), "at {t}: {asked:?}");
    }
}

/// The four times he put them away with the sound here. 0.5.1 let go 0.2 to 1.4 s before the lid was
/// shut. The iPhone needs 1.4 to 4.2 s, and in the closed case it took them once, 2.3 s after the lid.
#[test]
fn put_away_they_are_handed_back_with_the_first_one() {
    let r = replayed();
    for (from, then, lid) in [(3645.0, 3652.24, 3652.53), (3845.0, 3848.30, 3849.73), (3885.0, 3887.39, 3888.81), (3923.0, 3926.01, 3926.25)] {
        let back = r.first(Effect::HandBack, from, lid).expect("not handed back");
        println!("lid shut at {lid}: 0.5.1 let go {:.1} s before, today {:.1} s", lid - then, lid - back);
        assert!(lid - back > 2.5, "{back}, lid {lid}");
    }
}

/// Twice the pair called the laptop some time after the case was opened, and brought no sound. 0.5.1
/// kept that link, so that the iPhone could not have them.
#[test]
fn a_late_call_is_sent_on() {
    let r = replayed();
    for link in [3691.62, 3829.26] {
        let on = r.first(Effect::PassOn, link, link + 3.0);
        println!("the pair called at {link}: sent on at {on:?}");
        assert!(on.is_some());
    }
}

/// The second one slipped, and the video went on for a third of a second.
#[test]
fn putting_away_does_not_start_the_video() {
    let r = replayed();
    assert_eq!(r.first(Effect::ResumeMedia, 3646.0, 3653.0), None);
    assert_eq!(r.first(Effect::ResumeMedia, 3884.0, 3889.0), None);
}
