//! A small local log: what happened and when, never what is private.
//!
//! Every line goes to Windows at once, so a crash of the app loses nothing. After a burst of
//! lines the file is also flushed to the disk and closed: until then the File Explorer shows an
//! old size, and a power cut could lose the end.

use bud_core::privacy::mask;
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const NAME: &str = "simple-pods.log";
const LIMIT: u64 = 512 * 1024;
const QUIET: Duration = Duration::from_millis(60);
/// Also when the lines never stop.
const AT_LEAST_EVERY: usize = 40;

pub struct Log {
    path: PathBuf,
    file: Arc<Mutex<Option<File>>>,
    /// Bytes in the file, about.
    size: AtomicU64,
    wrote: Sender<()>,
}

/// The app runs for weeks, so not only at the start.
fn begin_anew(path: &Path) {
    let _ = std::fs::rename(path, path.with_extension("old.log"));
}

impl Log {
    pub fn open(dir: &Path) -> Self {
        let path = dir.join(NAME);
        let mut size = std::fs::metadata(&path).map_or(0, |m| m.len());
        if size > LIMIT {
            begin_anew(&path);
            size = 0;
        }
        let file = Arc::new(Mutex::new(None::<File>));
        let (wrote, rx) = channel::<()>();
        let shared = file.clone();
        std::thread::spawn(move || {
            while rx.recv().is_ok() {
                let mut lines = 1;
                while lines < AT_LEAST_EVERY && !matches!(rx.recv_timeout(QUIET), Err(RecvTimeoutError::Timeout)) {
                    lines += 1;
                }
                // Taken out first, so that a slow disk never holds up the next line.
                let done = shared.lock().ok().and_then(|mut f| f.take());
                if let Some(f) = done {
                    let _ = f.sync_all();
                }
            }
        });
        Log { path, file, size: size.into(), wrote }
    }

    pub fn line(&self, text: impl AsRef<str>) {
        let t = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis());
        let line = format!("{t} {}\n", mask(text.as_ref()));
        if cfg!(debug_assertions) {
            eprint!("{line}");
        }
        if let Ok(mut file) = self.file.lock() {
            if self.size.fetch_add(line.len() as u64, Ordering::Relaxed) > LIMIT {
                *file = None;
                begin_anew(&self.path);
                self.size.store(line.len() as u64, Ordering::Relaxed);
            }
            if file.is_none() {
                *file = OpenOptions::new().create(true).append(true).open(&self.path).ok();
            }
            // In one piece, so that two handles cannot mix their lines.
            if let Some(f) = file.as_mut() {
                let _ = f.write_all(line.as_bytes());
            }
        }
        let _ = self.wrote.send(());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_line_is_in_the_file_at_once_and_the_file_gets_closed() {
        let dir = std::env::temp_dir().join(format!("simple-pods-log-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let log = Log::open(&dir);
        let read = || std::fs::read_to_string(dir.join("simple-pods.log")).unwrap();
        for n in 1..=100 {
            log.line(format!("line {n}"));
            assert_eq!(read().lines().count(), n);
        }
        std::thread::sleep(QUIET * 4);
        assert!(log.file.lock().unwrap().is_none(), "still open");
        log.line("after a pause");
        assert!(read().ends_with("after a pause\n"));
        assert_eq!(read().lines().count(), 101);
        // Windows does not delete a file that is still open.
        drop(log);
        std::thread::sleep(QUIET * 2);
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// The app runs for weeks. Its log must not grow for weeks.
    #[test]
    fn it_does_not_grow_without_end() {
        let dir = std::env::temp_dir().join(format!("simple-pods-log-long-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let log = Log::open(&dir);
        let text = "x".repeat(1_000);
        for n in 0..3_000 {
            log.line(format!("{n} {text}"));
        }
        std::thread::sleep(QUIET * 4);
        let size: u64 = std::fs::read_dir(&dir).unwrap().map(|f| f.unwrap().metadata().unwrap().len()).sum();
        assert!(size < 3 * LIMIT, "{size} bytes");
        // The newest lines are where they are looked for.
        assert!(std::fs::read_to_string(dir.join("simple-pods.log")).unwrap().contains("2999 "));
        drop(log);
        std::thread::sleep(QUIET * 2);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
