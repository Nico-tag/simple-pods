//! Whether the pair can call this PC. Shut in its case it calls whoever had it last. If this PC
//! answers while it falls asleep, nobody passes the pair on, and the iPhone never gets it
//! (laptop test 6).
//!
//! Two ways, and both are the radio's, not the pair's:
//! - **Take no calls** ([`link::set_reachable`]), for some seconds around the case, and asleep. What is
//!   connected stays, and this PC can still call anyone. A mouse that wakes up then waits. The laptop
//!   of the tests refused it every time.
//! - **Bluetooth off** ([`radio::switch`]), only while the PC sleeps and only if the pair is owed to the
//!   iPhone. A mouse on Bluetooth cannot wake the PC then.
//!
//! So neither must ever stay. A note in the app's folder says what was changed, from before the switch
//! until after it is back: the next start of the app reads it.

use bud_win::{link, radio};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};

const NOTE: &str = "not-reachable";
/// Words in the note. Before 0.5.5 it was empty and meant the first.
const NO_CALLS: &str = "calls";
const HIDDEN: &str = "visible";
const RADIO: &str = "radio";

/// It did not work, right after waking up for one: again until it does.
const TRY_AGAIN: Duration = Duration::from_secs(1);
/// Windows gives an app about 2 s before the sleep, and the hand back needs 0.3 s of it.
const OFF_LIMIT: Duration = Duration::from_millis(1_200);
const ON_LIMIT: Duration = Duration::from_secs(5);
const LET_GO_FIRST: Duration = Duration::from_millis(500);
/// With nothing after it. The hand back itself waits 700 ms at most for the sound to be gone.
const LET_GO_ONLY: Duration = Duration::from_millis(800);
/// Windows had not switched it off in time, and then it slept. It may do so after waking, when it is
/// "on again" already. So for so long after that the app looks again every second.
const MAY_COME_LATE: Duration = Duration::from_secs(15);

pub enum Order {
    Open,
    Shut,
    RadioOff,
    /// Say when everything before this is done.
    Tell,
}

fn noted(dir: &Path) -> Option<String> {
    std::fs::read_to_string(dir.join(NOTE)).ok()
}

fn write_down(dir: &Path, what: &str) -> std::io::Result<()> {
    let before = noted(dir).unwrap_or_default();
    std::fs::write(dir.join(NOTE), format!("{before} {what}"))
}

/// Without a note, nothing is touched: then it is not this app that changed it.
pub fn open_if_left_shut(dir: &Path) -> Option<String> {
    let what = noted(dir)?;
    let mut said = Vec::new();
    let mut back = true;
    if what.contains(RADIO) {
        match radio::switch(true, ON_LIMIT) {
            Ok(()) => said.push("Bluetooth is on again".into()),
            Err(e) => {
                back = false;
                said.push(format!("Bluetooth is not on again yet: {e}"));
            }
        }
    }
    // Not while Bluetooth is off: that always fails.
    if back && (what.contains(NO_CALLS) || !what.contains(RADIO)) {
        match link::set_reachable(true, what.contains(HIDDEN)) {
            Ok(()) => said.push("this PC takes calls again".into()),
            Err(e) => {
                back = false;
                said.push(format!("this PC still takes no calls: {}", e.code()));
            }
        }
    }
    if back {
        let _ = std::fs::remove_file(dir.join(NOTE));
    }
    Some(said.join(", "))
}

fn shut(dir: &Path) -> String {
    // Somebody else's doing, and theirs to undo.
    if link::is_reachable().is_ok_and(|on| !on) {
        return "this PC takes no calls anyway, left as it is".into();
    }
    let visible = link::is_visible();
    let hide = visible.as_ref().is_ok_and(|on| *on);
    let before = noted(dir);
    if let Err(e) = write_down(dir, &if hide { format!("{NO_CALLS} {HIDDEN}") } else { NO_CALLS.into() }) {
        return format!("this PC goes on taking calls, the note cannot be written: {e}");
    }
    match link::set_reachable(false, hide) {
        Ok(()) => format!("this PC takes no calls now (Windows says reachable: {:?}; it was visible: {visible:?})", link::is_reachable()),
        Err(e) => {
            // As it was before.
            let _ = match before {
                Some(b) => std::fs::write(dir.join(NOTE), b),
                None if hide => Ok(()),
                None => std::fs::remove_file(dir.join(NOTE)),
            };
            format!("this PC goes on taking calls, Windows refused: {} (visible: {visible:?})", e.code())
        }
    }
}

/// The sound first, then the link: the iPhone takes them sooner after a proper goodbye.
fn let_go_first(letting_go: &AtomicBool, limit: Duration) {
    let t = Instant::now();
    while letting_go.load(Ordering::SeqCst) && t.elapsed() < limit {
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Until a hand back under way is done.
pub fn when_let_go(letting_go: &AtomicBool) {
    let_go_first(letting_go, LET_GO_ONLY);
}

/// And whether it may still go off later.
fn switch_off(dir: &Path, letting_go: &AtomicBool) -> (String, bool) {
    let_go_first(letting_go, LET_GO_FIRST);
    match radio::is_on() {
        Ok(Some(true)) => {}
        // His own switch, and his to undo.
        Ok(_) => return ("Bluetooth is off anyway, left as it is".into(), false),
        Err(e) => return (format!("nobody knows whether Bluetooth is on: {e}; {}", shut(dir)), false),
    }
    if let Err(e) = write_down(dir, RADIO) {
        return (format!("Bluetooth stays on, the note cannot be written: {e}"), false);
    }
    match radio::switch(false, OFF_LIMIT) {
        Ok(()) => ("Bluetooth is off for the sleep".into(), false),
        // The note stays: switching it on when it is on does no harm.
        Err(e) => (format!("Bluetooth did not go off: {e}; {}", shut(dir)), true),
    }
}

/// `ready` is told after [`Order::Tell`].
pub fn worker(dir: PathBuf, letting_go: Arc<AtomicBool>, ready: Sender<()>, note: impl Fn(String) + Send + 'static) -> Sender<Order> {
    let (tx, rx) = channel::<Order>();
    std::thread::spawn(move || {
        bud_win::init_thread();
        let (mut late, mut look_until) = (false, None);
        let mut last = open_if_left_shut(&dir).unwrap_or_default();
        if !last.is_empty() {
            note(last.clone());
        }
        // Right after sign-in the radio can come up later than this app.
        let mut next = noted(&dir).map(|_| TRY_AGAIN);
        // While the user is there: Windows may ask.
        if let Err(e) = radio::may_switch() {
            note(format!("this app may not switch Bluetooth: {e}"));
        }
        loop {
            let order = match next {
                None => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
                Some(after) => rx.recv_timeout(after),
            };
            let t = Instant::now();
            let once_more = matches!(order, Err(RecvTimeoutError::Timeout));
            let (said, open) = match order {
                Err(RecvTimeoutError::Disconnected) => return,
                Ok(Order::Tell) => {
                    let_go_first(&letting_go, LET_GO_ONLY);
                    let _ = ready.send(());
                    continue;
                }
                Ok(Order::Shut) => (Some(shut(&dir)), false),
                Ok(Order::RadioOff) => {
                    let (said, may_come_late) = switch_off(&dir, &letting_go);
                    late = may_come_late;
                    (Some(said), false)
                }
                Ok(Order::Open) => {
                    // Did it last through the sleep? The log is the only one that can tell.
                    let was = noted(&dir).map(|_| (radio::is_on(), link::is_reachable()));
                    let said = open_if_left_shut(&dir);
                    look_until = std::mem::take(&mut late).then(|| t + MAY_COME_LATE);
                    (said.map(|s| format!("{s} (until now Windows said on, reachable: {was:?})")), true)
                }
                Err(RecvTimeoutError::Timeout) => (open_if_left_shut(&dir), true),
            };
            if !open {
                look_until = None;
            } else if look_until.is_some_and(|until| Instant::now() < until) {
                let _ = write_down(&dir, RADIO);
            }
            next = (open && noted(&dir).is_some()).then_some(TRY_AGAIN);
            // Not every second the same.
            if let Some(said) = said.filter(|s| !once_more || *s != last) {
                note(format!("{said}, took {} ms", t.elapsed().as_millis()));
                last = said;
            }
        }
    });
    tx
}
