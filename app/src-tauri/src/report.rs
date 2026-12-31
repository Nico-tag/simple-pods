//! A bug or an idea, from the user to whoever looks after the app, with the log, in a window of its own: the small
//! one by the clock closes with the next click somewhere else, and would take the text with it.
//!
//! **The app itself sends nothing.** It saves one file with the text and the log, and opens a page in the
//! browser with the text filled in. There the user attaches the file, or not, and presses the button.

use crate::settings::Look;
use crate::windows::Shared;
use crate::{NAME, log};
use bud_core::privacy::anonymous;
use serde::Serialize;
use std::path::Path;
use std::sync::Mutex;
use tauri::{AppHandle, Manager, State, WebviewUrl, WebviewWindowBuilder};

/// The page. Either `https://github.com/<owner>/<name>/issues/new`: public, and only for people with an
/// account there. Or a form of a service that needs none, with the fields `what`, `about` and `log` filled in
/// through the address: the one on Tally. Nothing has to be saved or attached for it. Empty, the window only
/// saves the file.
pub const PAGE: &str = "https://tally.so/r/zEZLVg";
const GITHUB: &str = "https://github.com/";
/// The form on GitHub, and its fields by their `id`: .github/ISSUE_TEMPLATE/feedback.yml.
const FORM: &str = "feedback.yml";
/// Windows and browsers get into trouble with much longer addresses.
const LINK: usize = 2_000;
/// With the log in it. Windows 11 handed 12,000 to Edge whole, tried on 2026-12-31. The form took 9,500 and
/// refused 15,000.
const LINK_WITH_LOG: usize = 7_800;
/// Behind a text that is too long for the address.
const MORE: &str = "… (the rest is in the file)";

const LABEL: &str = "report";
/// Must fit ui/src/report.ts and the space around the card in layout.css.
const SIZE: (f64, f64) = (428.0, 640.0);
/// So much of the log goes along, its end. That was enough for every question so far.
const LOG: usize = 512 * 1024;
const TEXT: usize = 8_000;

/// What was typed, until it is on its way. The window can be closed by mistake.
#[derive(Default)]
pub struct Draft(Mutex<String>);

/// For a test of the whole way before there is a page.
fn page() -> String {
    std::env::var("PODS_PAGE").ok().filter(|_| cfg!(debug_assertions)).unwrap_or(PAGE.into())
}

/// Both files of the log, and of them the last [`LOG`] bytes in whole lines.
fn gather(dir: &Path) -> String {
    let path = dir.join(log::NAME);
    let read = |p: &Path| std::fs::read(p).map(|t| String::from_utf8_lossy(&t).into_owned()).unwrap_or_default();
    let all = read(&path.with_extension("old.log")) + &read(&path);
    if all.len() <= LOG {
        return all;
    }
    let from = all.len() - LOG;
    all.as_bytes()[from..].iter().position(|&b| b == b'\n').map_or(String::new(), |n| all[from + n + 1..].into())
}

/// Names that could stand in the log and are nobody's business.
fn names(shared: &Shared) -> Vec<String> {
    let mut names: Vec<String> = ["USERNAME", "COMPUTERNAME"].iter().filter_map(|v| std::env::var(v).ok()).collect();
    if let Some(home) = std::env::var_os("USERPROFILE") {
        // The folder can be called something else than the user.
        names.extend(Path::new(&home).file_name().map(|n| n.to_string_lossy().into_owned()));
    }
    if let Some(view) = shared.lock().unwrap().as_ref() {
        names.push(view.name.clone());
        names.extend(view.devices.iter().map(|d| d.name.clone()));
    }
    names
}

fn about(shared: &Shared) -> String {
    let model = shared.lock().unwrap().as_ref().and_then(|v| v.pair).map_or("unknown".into(), |p| format!("{:04x}", p.model));
    #[cfg(windows)]
    let windows = bud_win::desktop::windows_build();
    #[cfg(not(windows))]
    let windows = "not Windows".to_owned();
    format!("{NAME} {} {}, Windows build {windows}, headphones {model}", env!("CARGO_PKG_VERSION"), std::env::consts::ARCH)
}

fn clean_log(app: &AppHandle) -> Result<String, String> {
    let dir = app.path().app_local_data_dir().map_err(|e| e.to_string())?;
    let shared = app.state::<Shared>();
    Ok(format!("{}\n{}", about(&shared), anonymous(&names(&shared), &gather(&dir))))
}

fn cut(text: &str, at: usize) -> String {
    text.trim().chars().take(at).collect()
}

fn as_file(text: &str, log: &str) -> String {
    format!("{text}\n\n----------\n{log}")
}

fn kind(page: &str) -> Option<&'static str> {
    (!page.is_empty()).then_some(if page.starts_with(GITHUB) { "github" } else { "form" })
}

/// The address that opens the form with everything filled in but the log: a page cannot be given a file.
fn filled_in(page: &str, text: &str, about: &str) -> Option<String> {
    let title: String = cut(text.lines().next().unwrap_or_default(), 70);
    let link = |what: &str| {
        let own: &[(&str, &str)] = if page.starts_with(GITHUB) { &[("template", FORM), ("title", &title)] } else { &[] };
        let filled = own.iter().copied().chain([("what", what), ("about", about)]);
        tauri::Url::parse_with_params(page, filled).ok().filter(|u| u.scheme() == "https").map(String::from)
    };
    let mut fits = link(text)?;
    let mut keep = text.chars().count();
    while fits.len() > LINK && keep > 0 {
        keep = keep * 9 / 10;
        fits = link(&(cut(text, keep) + MORE))?;
    }
    Some(fits)
}

/// Too much for an address, and seldom what tells the cause.
const CHATTER: [&str; 11] =
    [" air: ", " pictures, one", "a case says", " listens ", " listening ", "refused", " ignored ", "the pair's ", " flyout: ", "microphone false", " popup: "];

/// The last things that happened, as many as fit into `room` of an address: how it was set, and then what it
/// did, in seconds before the end.
fn recent(log: &str, room: usize) -> String {
    let parts = |l: &'_ str| l.split_once(' ').and_then(|(t, what)| Some((t.parse::<u64>().ok()?, what.trim().chars().take(130).collect::<String>())));
    let end = log.lines().rev().find_map(parts).map_or(0, |(t, _)| t);
    let line = |(t, what): (u64, String)| format!("-{:.1} {what}\n", end.saturating_sub(t) as f64 / 1_000.0);
    let size = |l: &str| tauri::Url::parse_with_params("https://a.a/", [("", l)]).map_or(usize::MAX, |u| u.as_str().len() - "https://a.a/?=".len());
    let set = log.lines().rev().find(|l| l.contains(" settings: ")).and_then(|l| l.split_once(' ')).map_or(String::new(), |(_, l)| format!("{l}\n"));
    let mut left = room.saturating_sub(size(&set));
    let mut last = Vec::new();
    for l in log.lines().rev().filter(|l| !CHATTER.iter().any(|c| l.contains(c)) && !l.contains(" settings: ")).filter_map(parts).map(line) {
        let Some(rest) = left.checked_sub(size(&l)) else { break };
        left = rest;
        last.push(l);
    }
    if size(&set) > room {
        return String::new();
    }
    last.push(set);
    last.into_iter().rev().collect()
}

/// The form with the text and the last part of the log. Nothing else has to go along.
fn with_log(page: &str, text: &str, about: &str, log: &str) -> Option<String> {
    let link = filled_in(page, text, about)?;
    let log = recent(log, LINK_WITH_LOG.saturating_sub(link.len() + "&log=".len()));
    let mut link = tauri::Url::parse(&link).ok()?;
    link.query_pairs_mut().append_pair("log", &log);
    Some(link.into())
}

#[derive(Serialize)]
pub struct Before {
    app: &'static str,
    look: Look,
    /// Where the page is that takes it: "github", "form" or nowhere yet.
    page: Option<&'static str>,
    text: String,
}

#[tauri::command]
pub fn report_open(app: AppHandle) {
    if let Some(w) = app.get_webview_window(LABEL) {
        let _ = w.unminimize();
        let _ = w.set_focus();
        return;
    }
    // Takes a few hundred ms, and a command must not wait for a window.
    std::thread::spawn(move || {
        let made = WebviewWindowBuilder::new(&app, LABEL, WebviewUrl::App("index.html?view=report".into()))
            .title(format!("{NAME}: Bug or Idea"))
            .inner_size(SIZE.0, SIZE.1)
            .center()
            .decorations(false)
            .transparent(true)
            .shadow(false)
            .resizable(cfg!(not(windows)))
            .maximizable(false)
            .browser_accelerator_keys(false)
            .build();
        if let Err(e) = made {
            app.state::<crate::ToHost>().send(crate::host::Msg::Note(format!("{LABEL}: could not open: {e}")));
        }
    });
}

#[tauri::command]
pub fn report_state(shared: State<Shared>, draft: State<Draft>) -> Before {
    let look = shared.lock().unwrap().as_ref().map(|v| v.settings.look).unwrap_or_default();
    let text = draft.0.lock().unwrap().clone();
    Before { app: NAME, look, page: kind(&page()), text }
}

/// Everything that would go along, for the user to read. What he types can still push out the oldest lines.
#[tauri::command(async)]
pub fn report_log(app: AppHandle) -> Result<String, String> {
    let log = clean_log(&app)?;
    let page = page();
    if kind(&page) != Some("form") {
        return Ok(log);
    }
    let empty = filled_in(&page, "", &about(&app.state::<Shared>())).map_or(0, |l| l.len());
    Ok(recent(&log, LINK_WITH_LOG.saturating_sub(empty + "&log=".len())))
}

#[tauri::command]
pub fn report_keep(draft: State<Draft>, text: String) {
    *draft.0.lock().unwrap() = cut(&text, TEXT);
}

/// A form gets the last part of the log in its address. GitHub's page asks for the file, so that comes first.
/// `false`: he changed his mind about it, and nothing opens.
#[tauri::command(async)]
pub fn report_page(app: AppHandle, text: String) -> Result<bool, String> {
    let page = page();
    let (typed, about) = (cut(&text, TEXT), about(&app.state::<Shared>()));
    let form = kind(&page) == Some("form");
    if !form && !report_save(app.clone(), Some(text))? {
        return Ok(false);
    }
    let link = if form { with_log(&page, &typed, &about, &clean_log(&app)?) } else { filled_in(&page, &typed, &about) };
    let opened = link.is_some_and(|link| open(&link));
    // Never what was written.
    let said = if opened { "the page opened" } else { "the page did not open" };
    app.state::<crate::ToHost>().send(crate::host::Msg::Note(format!("{LABEL}: {said}")));
    if !opened {
        return Err(if form { "The page did not open" } else { "The file is saved, but the page did not open" }.into());
    }
    app.state::<Draft>().0.lock().unwrap().clear();
    Ok(true)
}

fn open(link: &str) -> bool {
    #[cfg(windows)]
    return bud_win::desktop::open_page(link);
    #[cfg(not(windows))]
    {
        println!("would open {link}");
        true
    }
}

/// Asks where to, beginning with Downloads. `false`: he changed his mind. Without `text` only the log.
#[tauri::command(async)]
pub fn report_save(app: AppHandle, text: Option<String>) -> Result<bool, String> {
    let log = clean_log(&app)?;
    let (what, all) = match text {
        None => ("log", log),
        Some(t) => ("report", as_file(&cut(&t, TEXT), &log)),
    };
    #[cfg(windows)]
    let now = bud_win::desktop::local_time();
    #[cfg(not(windows))]
    let now = [2026, 12, 31, 9, 5];
    let name = file_name(what, now);
    #[cfg(windows)]
    {
        let owner = app.get_webview_window(LABEL).and_then(|w| w.hwnd().ok()).map(|h| h.0 as isize);
        let Some(path) = bud_win::save::ask(owner, &name).map_err(|e| not_saved(e.message()))? else { return Ok(false) };
        std::fs::write(path, all.replace('\n', "\r\n")).map_err(not_saved)?;
    }
    #[cfg(not(windows))]
    std::fs::write(std::env::temp_dir().join(format!("{name}.txt")), all).map_err(not_saved)?;
    Ok(true)
}

/// Year, month, day, hour and minute on this PC's clock. Sorted by name they are sorted by time.
fn file_name(what: &str, [year, month, day, hour, minute]: [u16; 5]) -> String {
    format!("{NAME}-{what}-{year}-{month:02}-{day:02}-{hour:02}{minute:02}")
}

fn not_saved(why: impl std::fmt::Display) -> String {
    format!("Not saved: {why}")
}

#[tauri::command]
pub fn report_close(app: AppHandle) {
    if let Some(w) = app.get_webview_window(LABEL) {
        let _ = w.destroy();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str, old: &str, now: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("simple-pods-report-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("simple-pods.old.log"), old).unwrap();
        std::fs::write(dir.join(log::NAME), now).unwrap();
        dir
    }

    /// The file begins anew at half a megabyte. A report right after that still needs what was before.
    #[test]
    fn the_end_of_both_logs_in_whole_lines() {
        let d = dir("ends", "1 first\n2 second\n", "3 third\n");
        assert_eq!(gather(&d), "1 first\n2 second\n3 third\n");
        std::fs::remove_dir_all(d).unwrap();
        // Letters of two bytes, so that the cut can fall into one.
        let old: String = (0..40_000).map(|n| format!("{n} señal ñandú\n")).collect();
        let d = dir("cut", &old, "last\n");
        let all = gather(&d);
        assert!(all.len() <= LOG && all.len() > LOG - 100, "{}", all.len());
        assert!(all.ends_with("39999 señal ñandú\nlast\n") && all.lines().next().unwrap().ends_with(" señal ñandú"));
        std::fs::remove_dir_all(d).unwrap();
        assert_eq!(gather(Path::new("/nowhere")), "");
    }

    /// The form tells people to look for a file that begins like this.
    #[test]
    fn the_file_says_when() {
        assert_eq!(file_name("report", [2026, 12, 31, 9, 5]), "Simple-pods-report-2026-12-31-0905");
    }

    #[test]
    fn a_report_as_a_file() {
        assert_eq!(as_file("It hangs", "log"), "It hangs\n\n----------\nlog");
        assert_eq!(cut("  añb  ", 2), "añ");
    }

    const AT: &str = "https://github.com/someone/simple-pods/issues/new";

    fn filled(link: &str) -> std::collections::HashMap<String, String> {
        tauri::Url::parse(link).unwrap().query_pairs().into_owned().collect()
    }

    #[test]
    fn the_page_has_the_text_filled_in() {
        let text = "Señal & 100% lost? #1\nAfter a sleep + the lid";
        let link = filled_in(AT, text, "Simple-pods 0.7.1").unwrap();
        assert!(link.starts_with(&format!("{AT}?template=feedback.yml&")) && link.is_ascii() && !link.contains([' ', '"', '#']), "{link}");
        let f = filled(&link);
        assert_eq!((f["title"].as_str(), f["what"].as_str(), f["about"].as_str()), ("Señal & 100% lost? #1", text, "Simple-pods 0.7.1"));
        assert_eq!(kind(AT), Some("github"));
    }

    /// Another service gets nothing that only GitHub understands.
    #[test]
    fn a_form_somewhere_else_gets_the_two_fields() {
        let form = "https://forms.example/r/abc";
        assert_eq!(filled_in(form, "It hangs", "Simple-pods 0.7.1").unwrap(), format!("{form}?what=It+hangs&about=Simple-pods+0.7.1"));
        assert_eq!((kind(form), kind("")), (Some("form"), None));
    }

    /// What the form gets: how it was set and what it did last, in whole lines, and none of the chatter.
    #[test]
    fn a_form_gets_the_last_part_of_the_log() {
        let mut log = "Simple-pods 0.8.1\n1798000000000 start 0.8.1\n1798000000001 settings: card on, pause on\n".to_owned();
        for n in 0..3_000u64 {
            log += &format!("{} air: right says 0b 77 at -57 dBm\n{} connect +{n} ms: 100 % & done, ñ\n", 1_798_000_001_000 + n * 1_000, 1_798_000_001_500 + n * 1_000);
        }
        for text in ["It hangs".to_owned(), "🎧".repeat(4_000)] {
            let link = with_log("https://forms.example/r/abc", &text, "Simple-pods 0.8.1", &log).unwrap();
            assert!(link.len() <= LINK_WITH_LOG && link.len() > LINK_WITH_LOG - 150, "{}", link.len());
            let sent = &filled(&link)["log"];
            assert!(sent.starts_with("settings: card on, pause on\n-") && sent.ends_with("-0.0 connect +2999 ms: 100 % & done, ñ\n"), "{sent}");
            assert!(sent.contains("\n-1.0 connect +2998 ms") && !sent.contains(" air: "));
        }
        assert_eq!((recent("", 500), recent("no time here", 500), recent(&log, 10)), (String::new(), String::new(), String::new()));
    }

    /// Letters that take six and twelve signs in an address, and a text as long as the window allows.
    #[test]
    fn a_long_text_still_makes_an_address_that_opens() {
        for text in ["ñ".repeat(8_000), "🎧".repeat(4_000), "It hangs. ".repeat(800), "short\n".to_owned() + &"x".repeat(7_000)] {
            let link = filled_in(AT, &text, "Simple-pods 0.7.1 aarch64, Windows build 26200, headphones 2027").unwrap();
            let what = &filled(&link)["what"];
            assert!(link.len() <= LINK && what.ends_with(MORE), "{} {what}", link.len());
            assert!(text.starts_with(what.strip_suffix(MORE).unwrap()) && what.chars().count() > 60);
        }
    }

    /// The address goes to Windows to open, so it must be a web page and nothing else.
    #[test]
    fn opens_only_web_pages() {
        for bad in ["", "nonsense", "http://a.example/new", "file:///c:/windows/notepad.exe", "ms-settings:bluetooth"] {
            assert_eq!(filled_in(bad, "x", "y"), None, "{bad}");
        }
    }

    /// The form on GitHub is filled in by these names.
    #[test]
    fn the_form_has_the_fields() {
        let form = include_str!("../../.github/ISSUE_TEMPLATE/feedback.yml");
        for id in ["what", "about", "log"] {
            assert!(form.contains(&format!("id: {id}\n")), "{id}");
        }
    }

    /// Everybody can read what is in the program.
    #[test]
    fn no_mail_address_and_no_key_in_it() {
        assert!(PAGE.is_empty() || PAGE.starts_with("https://") && (!PAGE.starts_with(GITHUB) || PAGE.ends_with("/issues/new")));
        assert!(!PAGE.contains(['@', '?']));
    }
}
