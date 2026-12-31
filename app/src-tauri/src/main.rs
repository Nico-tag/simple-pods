#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod crash;
mod host;
mod log;
mod report;
mod settings;
mod setup;
mod system;
mod tally;
mod trace;
mod view;
mod windows;
#[cfg(test)]
mod world;

use bud_core::engine::Command;
use host::{Msg, Options};
use std::sync::mpsc::{Sender, channel};
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, RunEvent, State, WebviewWindow, WindowEvent};
use windows::{Kind, Shared};

/// Shown in the windows, and the name of the folder, the start-up entry and the log. Another one: here, in
/// tauri.conf.json, Cargo.toml and build-windows.sh, and this one goes to `FORMER` in setup.rs.
pub const NAME: &str = "Simple-pods";
pub const TRAY: &str = "tray";

pub struct ToHost(Sender<Msg>);

impl ToHost {
    pub fn send(&self, msg: Msg) {
        let _ = self.0.send(msg);
    }
}

#[tauri::command]
fn state(shared: State<Shared>) -> Result<view::View, &'static str> {
    shared.lock().unwrap().clone().ok_or("not started yet")
}

/// A hand back takes 0.2 s, and half a second if the sound driver hangs. Windows gives an app five.
const BEFORE_THE_END: std::time::Duration = std::time::Duration::from_millis(1_500);

#[tauri::command]
fn ready(window: WebviewWindow, host: State<ToHost>, height: f64) {
    if let Some(kind) = Kind::from_label(window.label()) {
        host.send(Msg::Ready(kind, height.clamp(120.0, 900.0)));
    }
}

#[tauri::command]
fn drawn(window: WebviewWindow, host: State<ToHost>) {
    if let Some(kind) = Kind::from_label(window.label()) {
        host.send(Msg::Drawn(kind));
    }
}

#[tauri::command]
fn close(window: WebviewWindow, host: State<ToHost>) {
    if let Some(kind) = Kind::from_label(window.label()) {
        host.send(Msg::Close(kind));
    }
}

/// `at` is when the click happened, by the page's clock, in ms since 1970.
fn clicked(host: &ToHost, at: f64, command: Command) {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64() * 1000.0);
    host.send(Msg::Clicked((now - at).clamp(-9_999.0, 9_999.0)));
    host.send(Msg::User(command));
}

#[tauri::command]
fn connect(host: State<ToHost>, at: f64) {
    clicked(&host, at, Command::Connect);
}

#[tauri::command]
fn disconnect(host: State<ToHost>, at: f64) {
    clicked(&host, at, Command::Disconnect);
}

#[tauri::command]
fn set(host: State<ToHost>, key: String, value: serde_json::Value) {
    host.send(Msg::Set(key, value));
}

#[tauri::command]
fn bluetooth_settings(host: State<ToHost>) {
    host.send(Msg::BluetoothSettings);
}

/// What a page has to say about itself, for the log: how it draws, and errors.
#[tauri::command]
fn note(window: WebviewWindow, host: State<ToHost>, text: String) {
    let text: String = text.chars().map(|c| if c.is_control() { ' ' } else { c }).take(300).collect();
    host.send(Msg::Note(format!("{}: {text}", window.label())));
}

#[tauri::command]
fn quit(app: AppHandle) {
    app.exit(0);
}

/// The pages and settings built into the program. In one place, or they would be in it twice.
fn context() -> tauri::Context {
    tauri::generate_context!()
}

fn main() {
    let has = |flag: &str| std::env::args().any(|a| a == flag);
    #[cfg(windows)]
    if has("--install") || has("--uninstall") {
        std::process::exit(setup::quietly(has("--install")));
    }
    if setup::wanted() {
        return setup::run(context());
    }
    crash::wait_for_the_old_one();
    // Only the Start menu asks for the window. Any other start is silent: with Windows, after the
    // installation, after an update.
    let (demo, open_flyout) = (has("--demo"), has("--open"));
    let (to_host, from_all) = channel::<Msg>();

    let app = tauri::Builder::default()
        // Starting it again by hand opens the window; Windows starting it again does not.
        .plugin(tauri_plugin_single_instance::init(|app, args, _| {
            if args.iter().any(|a| a == "--quit") {
                app.exit(0);
            } else if !args.iter().any(|a| a == "--background") {
                app.state::<ToHost>().send(Msg::OpenFlyout);
            }
        }))
        .manage(ToHost(to_host.clone()))
        .manage(Shared::default())
        .manage(report::Draft::default())
        .invoke_handler(tauri::generate_handler![
            state, ready, drawn, close, connect, disconnect, set, bluetooth_settings, note, quit,
            report::report_open, report::report_state, report::report_log, report::report_keep, report::report_page, report::report_save, report::report_close,
        ])
        .on_window_event(|window, event| {
            let Some(kind) = Kind::from_label(window.label()) else { return };
            let host = window.state::<ToHost>();
            match event {
                WindowEvent::Focused(on) => host.send(Msg::Focus(kind, *on)),
                WindowEvent::ThemeChanged(_) => host.send(Msg::Theme),
                WindowEvent::CloseRequested { api, .. } => {
                    api.prevent_close();
                    host.send(Msg::Close(kind));
                }
                _ => {}
            }
        })
        .setup(move |app| {
            if has("--quit") {
                // Nothing was running. Before anything shows up:
                std::process::exit(0);
            }
            // The title opens the window, as a click on the icon does: for the keyboard and screen readers.
            // One that cannot be chosen would be grey, hard to read on a dark menu.
            let title = MenuItem::with_id(app, "open", format!("{NAME} {}", env!("CARGO_PKG_VERSION")), true, None::<&str>)?;
            let line = PredefinedMenuItem::separator(app)?;
            let prefs = MenuItem::with_id(app, "settings", "Settings", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
            let tray = TrayIconBuilder::with_id(TRAY)
                .menu(&Menu::with_items(app, &[&title, &line, &prefs, &quit])?)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, e| match e.id().as_ref() {
                    "open" => app.state::<ToHost>().send(Msg::OpenFlyout),
                    "settings" => app.state::<ToHost>().send(Msg::OpenSettings),
                    "quit" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, e| {
                    if let TrayIconEvent::Click { button: MouseButton::Left, button_state, position, .. } = e {
                        tray.app_handle().state::<ToHost>().send(match button_state {
                            MouseButtonState::Down => Msg::TrayDown,
                            MouseButtonState::Up => Msg::TrayClick(position),
                        });
                    }
                })
                .build(app)?;
            tray.set_visible(false)?;

            let dir = app.path().app_local_data_dir()?;
            crash::watch(dir.join(log::NAME));
            let left_by_setup = setup::scratch(app.handle())?;
            std::thread::spawn(move || std::fs::remove_dir_all(left_by_setup));
            let options = Options { demo, open_flyout, dir };
            let screen = windows::Tauri {
                app: app.handle().clone(),
                shared: app.state::<Shared>().inner().clone(),
                #[cfg(windows)]
                outside: Default::default(),
            };
            host::start(screen, options, to_host, from_all);
            Ok(())
        })
        .build(context());

    let mut asked_to_quit = false;
    match app {
        Ok(app) => app.run(move |app, event| match event {
            // Without a window the app would end; it lives in the background.
            RunEvent::ExitRequested { api, code: None, .. } => api.prevent_exit(),
            // The menu, the settings or the installer.
            RunEvent::ExitRequested { .. } => asked_to_quit = true,
            RunEvent::Exit => {
                if !asked_to_quit {
                    // The PC shuts down, starts anew or signs out (`WM_ENDSESSION`). Windows waits for
                    // this, and what comes after it is the end of this process.
                    let (done, is_done) = channel();
                    app.state::<ToHost>().send(Msg::Ending(done));
                    let _ = is_done.recv_timeout(BEFORE_THE_END);
                }
                if let Ok(dir) = app.path().app_local_data_dir() {
                    system::leave(&dir);
                }
            }
            _ => {}
        }),
        Err(e) => eprintln!("{NAME} could not start: {e}"),
    }
}
