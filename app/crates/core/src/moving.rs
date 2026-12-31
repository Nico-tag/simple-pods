//! The app got another name, and its folder with it. What the user chose moves along.
//!
//! Two steps, so that nothing is lost if the second one never comes: first everything is copied, and only
//! when the new version is in place the old folder goes.

use std::ffi::OsStr;
use std::io::{ErrorKind, Result};
use std::path::{Path, PathBuf};

const SETTINGS: &str = "settings.json";
/// Folders the browser part made, for itself. It makes new ones.
const OF_THE_BROWSER: [&str; 2] = ["EBWebView", "setup"];

/// The log is named after the app.
fn renamed(file: &OsStr, was: &str, is: &str) -> PathBuf {
    let name = file.to_string_lossy();
    name.strip_prefix(was).map_or_else(|| file.into(), |rest| format!("{is}{rest}").into())
}

fn files(dir: &Path) -> Result<Vec<PathBuf>> {
    let mut all = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        if entry.file_type()?.is_file() {
            all.push(entry.path());
        }
    }
    // The settings last: once they are there, the rest is there as well.
    all.sort_by_key(|p| p.file_name() == Some(OsStr::new(SETTINGS)));
    Ok(all)
}

/// Copies what the app `was` kept in `from` into the folder of the app it `is` now. What is there already
/// stays: then this ran before, or the new one has been in use.
pub fn take_over(from: &Path, was: &str, to: &Path, is: &str) -> Result<()> {
    if to.join(SETTINGS).exists() {
        return Ok(());
    }
    let all = match files(from) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(()),
        other => other?,
    };
    std::fs::create_dir_all(to)?;
    for file in all {
        let Some(name) = file.file_name() else { continue };
        let place = to.join(renamed(name, was, is));
        if place.exists() {
            continue;
        }
        // Written beside and swapped, so that no half a file is taken for a whole one.
        let beside = to.join("moving.tmp");
        std::fs::copy(&file, &beside)?;
        std::fs::rename(&beside, &place)?;
    }
    Ok(())
}

/// Removes from `from` what has its copy in `to`, and the folder if nothing else is in it.
pub fn clear(from: &Path, was: &str, to: &Path, is: &str) {
    for file in files(from).unwrap_or_default() {
        let Some(name) = file.file_name() else { continue };
        if std::fs::metadata(to.join(renamed(name, was, is))).is_ok_and(|m| m.is_file()) {
            let _ = std::fs::remove_file(&file);
        }
    }
    for dir in OF_THE_BROWSER {
        let _ = std::fs::remove_dir_all(from.join(dir));
    }
    let _ = std::fs::remove_dir(from);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(name: &str) -> (PathBuf, PathBuf) {
        let all = std::env::temp_dir().join(format!("simple-pods-moving-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&all);
        let (from, to) = (all.join("old"), all.join("new"));
        std::fs::create_dir_all(from.join("EBWebView/Default")).unwrap();
        for (file, text) in [(SETTINGS, "mine"), ("budtray.log", "log"), ("budtray.old.log", "older"), ("settings.broken-1.json", "keys")] {
            std::fs::write(from.join(file), text).unwrap();
        }
        (from, to)
    }

    fn read(p: PathBuf) -> String {
        std::fs::read_to_string(p).unwrap_or_else(|_| "none".into())
    }

    #[test]
    fn everything_moves_and_the_old_folder_goes() {
        let (from, to) = place("all");
        take_over(&from, "budtray", &to, "simple-pods").unwrap();
        // Until the new version is in place, the old one could still go on.
        assert_eq!(read(from.join(SETTINGS)), "mine");
        clear(&from, "budtray", &to, "simple-pods");
        assert!(!from.exists());
        let now = [SETTINGS, "simple-pods.log", "simple-pods.old.log", "settings.broken-1.json"].map(|f| read(to.join(f)));
        assert_eq!(now, ["mine", "log", "older", "keys"]);
        assert_eq!(std::fs::read_dir(&to).unwrap().count(), 4);
        std::fs::remove_dir_all(from.parent().unwrap()).unwrap();
    }

    /// He installs again, or an old installer ran in between: what he chose in the new one counts.
    #[test]
    fn it_never_writes_over_newer_settings() {
        let (from, to) = place("twice");
        std::fs::create_dir_all(&to).unwrap();
        std::fs::write(to.join(SETTINGS), "newer").unwrap();
        take_over(&from, "budtray", &to, "simple-pods").unwrap();
        assert_eq!((read(to.join(SETTINGS)), read(to.join("simple-pods.log"))), ("newer".into(), "none".into()));
        clear(&from, "budtray", &to, "simple-pods");
        // Not copied, so not removed: the log and the file with the keys.
        assert_eq!((read(from.join("budtray.log")), read(from.join("settings.broken-1.json"))), ("log".into(), "keys".into()));
        std::fs::remove_dir_all(from.parent().unwrap()).unwrap();
    }

    /// Stopped in the middle, for instance by a full disk, and started once more.
    #[test]
    fn half_way_is_not_done() {
        let (from, to) = place("half");
        std::fs::create_dir_all(&to).unwrap();
        std::fs::write(to.join("simple-pods.log"), "log").unwrap();
        std::fs::write(to.join("moving.tmp"), "mi").unwrap();
        take_over(&from, "budtray", &to, "simple-pods").unwrap();
        assert_eq!((read(to.join(SETTINGS)), read(to.join("settings.broken-1.json"))), ("mine".into(), "keys".into()));
        assert!(!to.join("moving.tmp").exists());
        std::fs::remove_dir_all(from.parent().unwrap()).unwrap();
    }

    #[test]
    fn what_is_not_ours_stays_and_nothing_there_is_fine() {
        let (from, to) = place("else");
        std::fs::create_dir_all(from.join("notes")).unwrap();
        take_over(&from, "budtray", &to, "simple-pods").unwrap();
        clear(&from, "budtray", &to, "simple-pods");
        assert!(from.join("notes").exists() && !from.join(SETTINGS).exists());
        let nowhere = from.join("nowhere");
        take_over(&nowhere, "budtray", &to, "simple-pods").unwrap();
        clear(&nowhere, "budtray", &to, "simple-pods");
        std::fs::remove_dir_all(from.parent().unwrap()).unwrap();
    }
}
