//! The user's choices, in one small file in the app's own folder.

use bud_core::engine::Prefs;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

/// Of the app's windows. The icon by the clock follows the taskbar, or it could not be seen.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Look {
    #[default]
    Light,
    Dark,
    System,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Settings {
    pub prefs: Prefs,
    pub look: Look,
    /// Which paired AirPods to use, when there are several.
    pub device: Option<String>,
    /// Learned from the first connection; tells apart pairs of the same model.
    pub color: Option<u8>,
    /// The pair that colour belongs to. A new pair starts without one.
    pub color_of: Option<String>,
    /// The pair that another device has had as well: an iPhone, for one.
    pub shared: Option<String>,
    /// The last word on the case's battery, and of which pair: worn, they never tell it.
    pub case: Option<u8>,
    pub case_of: Option<String>,
    /// Optional, set by hand. With them the pair is recognised for certain and battery is exact.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub identity_key: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub encryption_key: Option<String>,
}

pub struct Store {
    path: PathBuf,
    pub now: Settings,
    /// The file is there, and could not be read. Then it is not written either.
    held: bool,
}

/// Takes every value that can be understood, and names the others. Never what they hold: a key
/// typed into the wrong line must not end up in the log.
fn understand(text: &[u8]) -> Result<(Settings, Vec<String>), String> {
    let text = text.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(text);
    let mut typed: Map<String, Value> = serde_json::from_slice(text).map_err(|e| format!("line {}, column {}", e.line(), e.column()))?;
    let mut good = Map::new();
    let mut wrong = Vec::new();
    let mut take = |name: String, put: &dyn Fn(&mut Map<String, Value>)| {
        let mut next = good.clone();
        put(&mut next);
        if serde_json::from_value::<Settings>(next.clone().into()).is_ok() { good = next } else { wrong.push(name) }
    };
    let prefs = typed.remove("prefs");
    let said = |k: &str| prefs.as_ref().and_then(|p| p.get(k)).and_then(Value::as_bool);
    // In 0.5.8 one switch did both: off, they came back after a sleep.
    let came_back = said("hand_back_on_sleep") == Some(false) && said("back_on_wake").is_none();
    for (k, v) in typed {
        take(k.clone(), &|m| drop(m.insert(k.clone(), v.clone())));
    }
    for (k, v) in prefs.iter().filter_map(Value::as_object).flatten() {
        take(k.clone(), &|m| {
            if let Some(p) = m.entry("prefs").or_insert_with(|| Map::new().into()).as_object_mut() {
                p.insert(k.clone(), v.clone());
            }
        });
    }
    let mut good: Settings = serde_json::from_value(good.into()).unwrap_or_default();
    // Out since 0.5.4, until handing back is solid (`turns.rs`). 0.5.3 and before may have saved it.
    (good.prefs.take_turns, good.prefs.take_from_music) = (false, false);
    good.prefs.back_on_wake |= came_back;
    // Out since 0.5.5: after the case they are always left to the other device.
    good.prefs.back_to_last = false;
    Ok((good, wrong))
}

/// Only looks, for the installer: that file belongs to the app.
pub fn look_in(dir: &Path) -> Look {
    let text = std::fs::read(dir.join("settings.json")).unwrap_or_default();
    understand(&text).map(|(s, _)| s.look).unwrap_or_default()
}

impl Store {
    pub fn open(dir: &Path) -> (Self, Option<String>) {
        let path = dir.join("settings.json");
        let mut held = false;
        let (now, problem) = match std::fs::read(&path) {
            Err(e) if e.kind() == ErrorKind::NotFound => (Settings::default(), None),
            Err(e) => {
                held = true;
                (Settings::default(), Some(format!("settings cannot be read, and will not be changed: {:?}", e.kind())))
            }
            Ok(text) => match understand(&text) {
                Ok((s, wrong)) if wrong.is_empty() => (s, None),
                Ok((s, wrong)) => (s, Some(format!("settings not understood, and left as they come: {}", wrong.join(", ")))),
                Err(at) => {
                    // Keep every unreadable file: one may hold keys typed by hand.
                    let free = (1..100).map(|n| path.with_extension(format!("broken-{n}.json"))).find(|p| !p.exists());
                    let _ = free.map(|p| std::fs::rename(&path, p));
                    (Settings::default(), Some(format!("settings were unreadable at {at}, starting fresh")))
                }
            },
        };
        (Store { path, now, held }, problem)
    }

    /// Writes beside and swaps, so a crash cannot leave half a file.
    pub fn save(&self) -> std::io::Result<()> {
        if self.held {
            return Err(ErrorKind::PermissionDenied.into());
        }
        let beside = self.path.with_extension("tmp");
        std::fs::write(&beside, serde_json::to_vec_pretty(&self.now)?)?;
        std::fs::rename(&beside, &self.path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "00112233445566778899aabbccddeeff";

    fn opened(name: &str, text: &[u8]) -> (PathBuf, Store, Option<String>) {
        let dir = std::env::temp_dir().join(format!("simple-pods-settings-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("settings.json"), text).unwrap();
        let (store, problem) = Store::open(&dir);
        (dir, store, problem)
    }

    /// Some editors put three invisible bytes in front (PowerShell's `Out-File` does).
    #[test]
    fn a_file_saved_by_a_windows_editor() {
        let (dir, store, problem) = opened("bom", "\u{feff}{\"color\": 3, \"fast_listening\": false, \"prefs\": {\"popup\": false}}".as_bytes());
        assert!(store.now.color == Some(3) && !store.now.prefs.popup);
        // `fast_listening` was a setting up to 0.5.0. Nothing to complain about.
        assert_eq!(problem, None);
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// One value typed wrong by hand costs that value, not all the others.
    #[test]
    fn one_wrong_value() {
        let text = format!(r#"{{"device": 5, "encryption_key": "{KEY}", "prefs": {{"popup": "x", "resume_on_return": false}}, "color": 700}}"#);
        let (dir, store, problem) = opened("wrong", text.as_bytes());
        assert_eq!(store.now.encryption_key.as_deref(), Some(KEY));
        assert!(store.now.device.is_none() && store.now.prefs.popup && !store.now.prefs.resume_on_return);
        // The log says which, and nothing of what stood there.
        let said = problem.unwrap();
        assert!(said.contains("device") && said.contains("popup") && said.contains("color"), "{said}");
        assert!(!said.contains("700") && !said.contains(KEY));
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Up to 0.5.3, for the last one up to 0.5.4, there was a switch. Whoever left it on must not keep a rule that no window
    /// shows any more, nor get it back by surprise in a later version.
    #[test]
    fn no_automatic_switching_left_over() {
        let (dir, store, problem) = opened("turns", br#"{"prefs": {"take_turns": true, "take_from_music": true, "back_to_last": true}}"#);
        assert_eq!(store.now.prefs, Prefs::default());
        assert_eq!(problem, None);
        store.save().unwrap();
        assert!(!std::fs::read_to_string(dir.join("settings.json")).unwrap().contains("take_turns\": true"));
        assert!(!std::fs::read_to_string(dir.join("settings.json")).unwrap().contains("back_to_last\": true"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// On for everybody who never chose: his file from 0.5.6 does not have that switch.
    #[test]
    fn a_sleep_hands_them_back_unless_switched_off() {
        for (text, on) in [(r#"{"prefs": {"popup": false}}"#, true), ("{}", true), (r#"{"prefs": {"hand_back_on_sleep": false}}"#, false)] {
            let (dir, store, _) = opened("on-sleep", text.as_bytes());
            assert_eq!(store.now.prefs.hand_back_on_sleep, on, "{text}");
            std::fs::remove_dir_all(dir).unwrap();
        }
    }

    /// Off for everybody who never chose, and then 3 and 30 minutes to begin with.
    #[test]
    fn auto_hand_back_is_off_unless_switched_on() {
        for (text, want) in [("{}", (false, 3, 30)), (r#"{"prefs": {"auto_hand_back": true, "silent_minutes": 45, "unused_minutes": -3}}"#, (true, 3, 45))] {
            let (dir, store, _) = opened("auto", text.as_bytes());
            let p = store.now.prefs;
            assert_eq!((p.auto_hand_back, p.unused_minutes, p.silent_minutes), want, "{text}");
            std::fs::remove_dir_all(dir).unwrap();
        }
    }

    /// Off for everybody, but for who had "Hand back when this PC sleeps" off in 0.5.8: there that switch said
    /// that they come back after a sleep. Once it is written down, it is his.
    #[test]
    fn coming_back_after_a_sleep_is_kept_from_0_5_8() {
        for (text, on) in [
            ("{}", false),
            (r#"{"prefs": {"hand_back_on_sleep": true}}"#, false),
            (r#"{"prefs": {"hand_back_on_sleep": false}}"#, true),
            (r#"{"prefs": {"hand_back_on_sleep": false, "back_on_wake": false}}"#, false),
            (r#"{"prefs": {"back_on_wake": true}}"#, true),
        ] {
            let (dir, store, _) = opened("waking", text.as_bytes());
            assert_eq!((store.now.prefs.back_on_wake, store.now.prefs.take_for_media), (on, false), "{text}");
            let _ = std::fs::remove_dir_all(dir);
        }
    }

    /// Light for everybody who never chose, also after an update.
    #[test]
    fn light_unless_chosen() {
        for (text, look) in [("{}", Look::Light), (r#"{"look": "dark"}"#, Look::Dark), (r#"{"look": "system"}"#, Look::System), (r#"{"look": 3}"#, Look::Light)] {
            let (dir, store, _) = opened("look", text.as_bytes());
            assert_eq!(store.now.look, look, "{text}");
            std::fs::remove_dir_all(dir).unwrap();
        }
    }

    /// The first unreadable file may hold the keys. The second one must not take its place.
    #[test]
    fn an_unreadable_file_is_kept_for_good() {
        let (dir, store, _) = opened("broken", KEY.as_bytes());
        store.save().unwrap();
        std::fs::write(dir.join("settings.json"), "{again").unwrap();
        let _ = Store::open(&dir);
        let kept: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|f| std::fs::read_to_string(f.unwrap().path()).unwrap()).collect();
        assert!(kept.iter().any(|t| t == KEY), "{kept:?}");
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Another program holds the file for a moment, a backup for one. The app starts with its
    /// defaults, and must not write those over it.
    #[test]
    fn a_file_that_cannot_be_read_now_is_not_overwritten() {
        let dir = std::env::temp_dir().join(format!("simple-pods-settings-held-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        // A folder in its place: there, and not readable.
        std::fs::create_dir_all(dir.join("settings.json")).unwrap();
        let (store, problem) = Store::open(&dir);
        assert!(problem.is_some());
        assert!(store.save().is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
