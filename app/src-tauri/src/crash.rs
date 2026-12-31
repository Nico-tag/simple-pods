//! If the app itself fails. Without this one part would stop, and the icon would stay and do
//! nothing. So: one line in the log, and start again.

use bud_core::privacy::mask;
use std::io::Write;
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Started this way, it first lets the old one go.
pub const AFTER: &str = "--after-a-crash";
const LET_IT_GO: Duration = Duration::from_millis(1_500);
/// One that fails sooner than this after its start would only fail again.
const WORTH_IT: Duration = Duration::from_secs(60);

pub fn wait_for_the_old_one() {
    if std::env::args().any(|a| a == AFTER) {
        std::thread::sleep(LET_IT_GO);
    }
}

fn again(ran: Duration) -> bool {
    let limit = std::env::var("PODS_WORTH_IT").ok().filter(|_| cfg!(debug_assertions)).and_then(|t| t.parse().ok());
    ran >= limit.map_or(WORTH_IT, Duration::from_millis)
}

/// From now on, a failure in any thread ends in this.
pub fn watch(log: PathBuf) {
    let started = Instant::now();
    std::panic::set_hook(Box::new(move |what| {
        let again = again(started.elapsed());
        if let Some(dir) = log.parent() {
            crate::system::leave(dir);
        }
        let at = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis());
        let line = format!("{at} the app failed: {} ({})\n", what.to_string().replace('\n', " "), if again { "starting again" } else { "too soon after the start to try again" });
        // Not through `Log`: the thread that failed may hold it.
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&log) {
            let _ = f.write_all(mask(&line).as_bytes());
        }
        if again && let Ok(program) = std::env::current_exe() {
            let demo = std::env::args().any(|a| a == "--demo").then_some("--demo");
            let _ = std::process::Command::new(program).args(demo).args(["--background", AFTER]).spawn();
        }
        std::process::exit(1);
    }));
}
