//! The third test on the laptop, with app 0.5.0: every broadcast, click, sound and link of that
//! log, replayed through today's engine.

mod replay;
use bud_core::Millis;
use bud_core::engine::Effect;
use replay::Replay;

/// The switch was on from about here: the log speaks of the sound's use from then on.
const TURNS_FROM: Millis = 1_555_000;

/// `take_turns`: switched on when he did it.
fn replay(take_turns: bool) -> Replay {
    replay::replay(include_str!("laptop-4.log"), take_turns.then_some(TURNS_FROM))
}

/// The four times he put them away while the laptop had them. The sound fell out by itself 4 to 6 s
/// after both were in the case, and then nobody had them. Now they are given back before.
#[test]
fn put_away_they_are_handed_back_in_time() {
    let r = replay(false);
    for (from, lost) in [(377.0, 383.56), (1437.0, 1443.45), (1485.0, 1491.27), (2215.0, 2224.30)] {
        let back = r.first(Effect::HandBack, from, lost);
        println!("put away after {from}: handed back at {back:?}, lost at {lost}");
        assert!(back.is_some_and(|t| t + 3.0 < lost), "{back:?}, lost at {lost}");
    }
}

/// Opened, they came to the laptop without a click (417, 1063 and 1818 s): on to the iPhone. The first
/// time the case was shut again before they came: then they are cut off at once.
#[test]
fn what_comes_by_itself_goes_on() {
    let r = replay(false);
    for (opened, sound) in [(1063.7, 1066.36), (1818.6, 1833.03), (417.6, 422.5)] {
        let on = r.first(if opened == 417.6 { Effect::DropLink } else { Effect::PassOn }, opened, opened + 8.0);
        println!("opened at {opened}: sent on at {on:?}, sound at {sound}");
        assert!(on.is_some(), "opened at {opened}");
    }
}

/// Every opening with both in the case, while the laptop did not have them, shows the card. 0.5.0
/// left out two.
#[test]
fn a_card_for_every_opening() {
    let r = replay(false);
    for opened in [417.6, 1063.7, 1763.7, 1774.2, 1785.1, 1789.2, 1818.6] {
        assert!(r.first(Effect::ShowPopup, opened, opened + 1.0).is_some(), "no card at {opened}");
    }
}

/// With the switch on, he connected at 1851 s and paused at 1949 s. 0.5.0 kept them for 156 s,
/// until he pressed Disconnect. The same at 2139 s.
#[test]
fn twenty_quiet_seconds_and_they_go_back() {
    let r = replay(true);
    let back = r.first(Effect::HandBack, 1855.0, 2100.0);
    assert_eq!(back.map(|t| t.round()), Some(1970.0));
    assert_eq!(r.first(Effect::HandBack, 2131.0, 2200.0).map(|t| t.round()), Some(2159.0));
}

/// And nothing of all that happens when it should not: only put away, quiet for long, or clicked.
#[test]
fn nothing_is_handed_back_in_between() {
    let r = replay(false);
    let times: Vec<f64> = r.did.iter().filter(|(_, e)| *e == Effect::HandBack).map(|(t, _)| *t as f64 / 1e3).collect();
    println!("{times:?}");
    let known = [(377.0, 383.6), (1074.0, 1082.0), (1337.0, 1338.0), (1437.0, 1443.5), (1485.0, 1491.3), (1622.0, 1623.0), (1700.0, 1701.0), (1733.0, 1734.0), (1841.0, 1842.0), (2105.0, 2107.0), (2215.0, 2224.4)];
    for t in times {
        assert!(known.iter().any(|(a, b)| (*a..*b).contains(&t)), "at {t}");
    }
}
