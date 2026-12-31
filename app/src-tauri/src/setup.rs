//! The installer: this same program, started from a file with "setup" in its name. One window in
//! the app's own look, one click. What it does to the PC is in `bud_win::install`.

use crate::NAME;
use serde::Serialize;
use crate::settings::Look;
use tauri::{Manager, WebviewUrl, WebviewWindowBuilder};

const LABEL: &str = "setup";
/// Must fit ui/src/setup.ts and the space around the card in layout.css.
const SIZE: (f64, f64) = (428.0, 482.0);

#[cfg(windows)]
const PROGRAM: bud_win::install::Program =
    bud_win::install::Program { name: NAME, version: env!("CARGO_PKG_VERSION"), about: "AirPods on this PC", data: DATA, former: &FORMER };

/// The folder of the settings and the log, named after the identifier in tauri.conf.json.
const DATA: &str = "io.github.simple-pods";
/// The names it had before, the newest first, each with its folder. An update takes them over.
#[cfg(windows)]
const FORMER: [bud_win::install::Former; 1] = [bud_win::install::Former { name: "Budtray", data: "io.github.budtray" }];

#[test]
fn the_folder_is_the_apps() {
    assert!(include_str!("../tauri.conf.json").contains(&format!("\"identifier\": \"{DATA}\"")));
}

/// Started as an installer? Browsers may add to a file name, as in "Simple-pods Setup (1).exe".
pub fn wanted() -> bool {
    let by_name = std::env::current_exe()
        .ok()
        .and_then(|p| Some(p.file_stem()?.to_string_lossy().to_lowercase().contains("setup")))
        .unwrap_or(false);
    by_name || std::env::args().any(|a| a == "--setup")
}

#[cfg(windows)]
fn replace(start_with_windows: bool) -> Result<(), bud_win::install::Problem> {
    PROGRAM.install(start_with_windows)?;
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        // Stopped in the middle of a hand back, and its note did not move along: nobody else would read it.
        FORMER.iter().for_each(|f| crate::system::leave(&std::path::Path::new(&local).join(f.data)));
    }
    Ok(())
}

/// Work without a window: `--install` and `--uninstall`. Returns the exit code.
#[cfg(windows)]
pub fn quietly(install: bool) -> i32 {
    bud_win::init_thread();
    let done = if install { replace(true) } else { PROGRAM.uninstall() };
    if !install && let Some(local) = std::env::var_os("LOCALAPPDATA") {
        // The app may have been stopped in the middle of a hand back.
        crate::system::leave(&std::path::Path::new(&local).join(DATA));
    }
    done.map_or_else(
        |e| {
            eprintln!("{e}");
            1
        },
        |()| 0,
    )
}

#[derive(Serialize)]
pub struct Before {
    app: &'static str,
    version: &'static str,
    /// The version that is on this PC now.
    installed: Option<String>,
    /// And what it is called, if that is a name from before.
    former: Option<&'static str>,
    start_with_windows: bool,
    /// As chosen in the version that is here, or light.
    look: Look,
}

#[tauri::command]
pub fn setup_state(app: tauri::AppHandle) -> Before {
    #[cfg(windows)]
    let (called, installed) = PROGRAM.found().map_or((NAME, None), |(name, version)| (name, Some(version)));
    #[cfg(windows)]
    let (starts, data) = (bud_win::desktop::starts_with_windows(called), PROGRAM.data_of(called));
    #[cfg(not(windows))]
    let (called, installed, starts, data) = (NAME, None::<String>, false, DATA);
    let look = app.path().local_data_dir().map(|dir| crate::settings::look_in(&dir.join(data))).unwrap_or_default();
    // Up to 0.2 this was off unless asked for. Since 0.3 the icon is meant to be always there.
    let new = installed.as_deref().is_none_or(|v| v.starts_with("0.1.") || v.starts_with("0.2."));
    let former = (called != NAME).then_some(called);
    Before { app: NAME, version: env!("CARGO_PKG_VERSION"), installed, former, start_with_windows: starts || new, look }
}

#[tauri::command(async)]
pub fn setup_install(start_with_windows: bool) -> Result<(), String> {
    #[cfg(windows)]
    {
        bud_win::init_thread();
        replace(start_with_windows).map_err(|e| e.to_string())
    }
    #[cfg(not(windows))]
    {
        std::thread::sleep(std::time::Duration::from_millis(400));
        if start_with_windows { Ok(()) } else { Err("The old version is still open (demo)".into()) }
    }
}

/// After the first installation: the app's own window, which says how to pair them if nothing is paired.
/// Started again without `--background`, the running app opens it.
#[tauri::command(async)]
pub fn setup_open() {
    #[cfg(windows)]
    if let Err(e) = PROGRAM.open() {
        eprintln!("the app did not open: {e}");
    }
    #[cfg(not(windows))]
    println!("would open the app");
}

/// Its own place for the browser's files: the app that is being replaced uses the usual one.
/// The app removes this folder when it starts.
pub fn scratch(app: &tauri::AppHandle) -> tauri::Result<std::path::PathBuf> {
    Ok(app.path().app_local_data_dir()?.join("setup"))
}

pub fn run(context: tauri::Context) {
    let app = tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![setup_state, setup_install, setup_open, crate::quit])
        .setup(|app| {
            WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("index.html?view=setup".into()))
                .title(format!("{NAME} Setup"))
                .inner_size(SIZE.0, SIZE.1)
                .center()
                .decorations(false)
                .transparent(true)
                .shadow(false)
                .resizable(cfg!(not(windows)))
                .maximizable(false)
                .browser_accelerator_keys(false)
                .data_directory(scratch(app.handle())?)
                .build()?;
            Ok(())
        })
        .run(context);
    if let Err(e) = app {
        eprintln!("the installer could not open: {e}");
    }
}
