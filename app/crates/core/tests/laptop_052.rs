//! The fifth test on the laptop, with app 0.5.2, replayed through today's engine:
//! laptop test 5. Seconds since the start of that app.

mod replay;
use bud_core::engine::Effect;

fn replayed() -> replay::Replay {
    replay::replay(include_str!("laptop-6.log"), None)
}

/// His three clicks on Hand Back: 1.8, 3.5 and 8.2 s after they came. 0.5.2 let go at once, and nobody
/// had them until he picked them on the iPhone. Now the sound stops at once, and they stay for 16 s.
#[test]
fn the_button_does_not_let_go_too_soon() {
    let r = replayed();
    for t in [8633.83, 8769.97, 8952.38] {
        assert!(r.first(Effect::PauseMedia, t - 0.1, t + 0.1).is_some(), "at {t}: the sound goes on");
        assert_eq!(r.first(Effect::HandBack, t - 0.1, t + 0.5), None, "at {t}: let go at once");
    }
}

/// All seven times he put them away while the laptop had them, it takes no calls from the moment it
/// lets go. (14:07 to 14:12 are in the log of 0.5.1.)
#[test]
fn the_door_is_shut_when_they_go_into_the_case() {
    let r = replayed();
    let back: Vec<f64> = [(7215.0, 7230.0), (7410.0, 7430.0), (7785.0, 7810.0), (8020.0, 8030.0), (8055.0, 8060.0), (8402.0, 8412.0), (8482.0, 8492.0)]
        .into_iter()
        .filter_map(|(from, to)| r.first(Effect::HandBack, from, to))
        .collect();
    println!("handed back at {back:?}");
    for t in &back {
        assert!(r.first(Effect::ShutDoor, t - 0.1, t + 1.0).is_some(), "at {t}");
    }
}

/// Twice they called the laptop out of the closed case (16:21:57 and 16:25:16), and it kept them until
/// they slept. If Windows lets them through all the same, they are cut off at once.
#[test]
fn a_call_from_the_closed_case_is_cut_off() {
    let r = replayed();
    for t in [7221.82, 7420.87] {
        let cut = r.first(Effect::DropLink, t - 0.05, t + 0.5);
        println!("called at {t}: cut at {cut:?}");
        assert!(cut.is_some(), "at {t}");
    }
}

/// Asleep it takes none either, and awake again it does.
#[test]
fn no_calls_while_it_sleeps() {
    let r = replayed();
    for (sleeps, wakes) in [(7485.08, 7531.99), (8062.86, 8085.87), (8422.22, 8446.19), (8499.40, 8525.58)] {
        let shut = r.first(Effect::ShutDoor, sleeps - 25.0, sleeps + 0.1).or(r.first(Effect::RadioOff, sleeps - 0.1, sleeps + 0.1));
        assert!(shut.is_some(), "at {sleeps}");
        assert!(r.first(Effect::OpenDoor, wakes - 0.1, wakes + 15.0).is_some(), "at {wakes}");
    }
}

/// The left one had been silent for 17.9 and 19.4 s, and said "in the ear" once more while both were
/// on their way into the case. 0.5.2 started the video in the middle of the hand back.
#[test]
fn an_old_word_does_not_start_the_video() {
    let r = replayed();
    for t in [7773.90, 7806.44, 8057.11] {
        assert_eq!(r.first(Effect::ResumeMedia, t - 1.0, t + 2.0), None, "at {t}");
    }
}

/// Connected at 16:02:32, and no hand back until he had switched automatic switching off and on. Three
/// things in a row: the wait after Connect (2 minutes then, 1 now), from 16:03:32.3 to 16:04:27 a
/// program with an open microphone, and a sound that started the 20 seconds anew. No switch was stuck:
/// today it goes the same way, for the microphone was opened 0.4 s before the end of the minute.
#[test]
fn an_open_microphone_after_connect() {
    let r = replayed();
    assert_eq!(r.first(Effect::HandBack, 6057.0, 6186.0), None);
    let back = r.first(Effect::HandBack, 6186.0, 6260.0);
    println!("on again at 6186.7, handed back at {back:?}");
    assert!(back.is_some_and(|t| (6206.0..6208.0).contains(&t)));
}
