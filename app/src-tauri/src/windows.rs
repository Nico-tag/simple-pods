//! The two windows. They are made once, shortly after the start, and then wait hidden and drawn:
//! making one took 360 ms on the laptop, showing one takes a frame or two.
//!
//! Callers say what they want with [`Pane::want`]; [`Pane::sync`] moves the window there step by
//! step, because creating and destroying windows both take time and can overlap.

use crate::host::{Msg, Screen, Tray};
use crate::view::View;
use bud_core::Millis;
use std::sync::{Arc, Mutex};
use tauri::image::Image;
use tauri::{AppHandle, Emitter, LogicalSize, Manager, Monitor, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindowBuilder, include_image};

/// The card plus the empty margin around it: its shadow, and the distance to the screen's edges.
/// Both are in ui/src/layout.css.
const WIDTH: f64 = 412.0;
/// Until the page reports its height, and for the flyout, whose card changes height: room for the
/// settings with a choice of pairs and a note. On a smaller screen that page scrolls.
const HEIGHT: f64 = 840.0;
const RETRY: Millis = 150;
/// A page that does not come up in this time is not coming.
const LOAD_LIMIT: Millis = 15_000;
/// A page on screen that has not drawn by then missed the message, and gets it again.
const TELL_AGAIN: Millis = 300;
/// And by then its browser process is gone or stuck: make a new one.
const DRAW_LIMIT: Millis = 1_500;
/// After a page did not load, before trying in the background again.
const LATER: Millis = 60_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Popup,
    Flyout,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Kind::Popup => "popup",
            Kind::Flyout => "flyout",
        }
    }

    /// How long the page needs to leave; the animations are in ui/src/layout.css.
    fn leave(self) -> Millis {
        match self {
            Kind::Popup => 320,
            Kind::Flyout => 220,
        }
    }

    pub fn from_label(label: &str) -> Option<Self> {
        [Kind::Popup, Kind::Flyout].into_iter().find(|k| k.label() == label)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Stage {
    Gone { not_before: Millis },
    Loading { since: Millis },
    /// Drawn and hidden.
    Ready,
    Shown { since: Millis, told: u8, drawn: bool },
    Leaving { until: Millis },
}

pub struct Pane {
    kind: Kind,
    stage: Stage,
    want: bool,
    /// Have it ready before it is wanted.
    keep: bool,
    height: f64,
    /// A page made because the last one did not draw. If this one does not either, leave it.
    second: bool,
    /// Where the tray icon was clicked; its monitor gets the window.
    pub near: Option<PhysicalPosition<f64>>,
}

/// Something worth a line in the log.
pub type Said = Option<String>;

/// What the windows see, ready to be asked for.
pub type Shared = Arc<Mutex<Option<View>>>;

/// The real windows and the real tray icon.
pub struct Tauri {
    pub app: AppHandle,
    pub shared: Shared,
    #[cfg(windows)]
    pub outside: Outside,
}

/// The windows on screen, each to be closed by a press of the mouse anywhere else. The card never has
/// the focus, so it cannot lose it; and in the seventh test on the laptop a window stayed open too.
#[cfg(windows)]
#[derive(Default)]
pub struct Outside {
    open: Arc<Mutex<[Option<isize>; 2]>>,
    watch: Option<bud_win::presses::Presses>,
}

#[cfg(windows)]
impl Outside {
    fn follow(&mut self, app: &AppHandle, kind: Kind, on_screen: bool) -> Said {
        let window = on_screen.then(|| app.get_webview_window(kind.label())?.hwnd().ok()).flatten().map(|h| h.0 as isize);
        let any = {
            let mut open = self.open.lock().unwrap();
            if open[kind as usize] == window {
                return None;
            }
            open[kind as usize] = window;
            open.iter().any(Option::is_some)
        };
        if !any {
            self.watch = None;
        } else if self.watch.is_none() {
            let (open, app) = (self.open.clone(), app.clone());
            let made = bud_win::presses::watch(move || {
                let open = *open.lock().unwrap();
                for kind in [Kind::Popup, Kind::Flyout] {
                    if open[kind as usize].is_some_and(bud_win::presses::is_outside) {
                        app.state::<crate::ToHost>().send(Msg::Outside(kind));
                    }
                }
            });
            match made {
                Ok(w) => self.watch = Some(w),
                Err(e) => return Some(format!("{}: a click outside will not be noticed: {e}", kind.label())),
            }
        }
        None
    }
}

impl Screen for Tauri {
    fn show(&mut self, view: &View) {
        *self.shared.lock().unwrap() = Some(view.clone());
        let _ = self.app.emit("state", view);
    }

    fn sync(&mut self, pane: &mut Pane, now: Millis) -> Said {
        let said = pane.sync(&self.app, now);
        #[cfg(windows)]
        let said = said.or(self.outside.follow(&self.app, pane.kind, matches!(pane.stage, Stage::Shown { .. })));
        said
    }

    fn tray(&mut self, before: Option<&Tray>, now: &Tray) {
        let Some(tray) = self.app.tray_by_id(crate::TRAY) else { return };
        if before.is_none_or(|t| (t.connected, t.light) != (now.connected, now.light)) {
            let _ = tray.set_icon(Some(tray_icon(now.light, now.connected)));
        }
        let _ = tray.set_tooltip(Some(&now.tooltip));
        if before.is_none() {
            let _ = tray.set_visible(true);
        }
    }
}

/// By taskbar colour, and whether the pair is connected here.
fn tray_icon(light: bool, connected: bool) -> Image<'static> {
    match (light, connected) {
        (true, true) => include_image!("icons/tray-light.png"),
        (true, false) => include_image!("icons/tray-light-off.png"),
        (false, true) => include_image!("icons/tray-dark.png"),
        (false, false) => include_image!("icons/tray-dark-off.png"),
    }
}

impl Pane {
    pub fn new(kind: Kind) -> Self {
        Pane { kind, stage: Stage::Gone { not_before: 0 }, want: false, keep: false, height: HEIGHT, second: false, near: None }
    }

    pub fn want(&mut self, on: bool) {
        self.want = on;
    }

    pub fn wanted(&self) -> bool {
        self.want
    }

    pub fn keep_ready(&mut self) {
        self.keep = true;
    }

    pub fn sync(&mut self, app: &AppHandle, now: Millis) -> Said {
        let label = self.kind.label();
        match self.stage {
            Stage::Gone { not_before } if (self.want || self.keep) && now >= not_before => {
                self.stage = Stage::Loading { since: now };
                let (app, kind) = (app.clone(), self.kind);
                // Takes a few hundred ms, and an earbud taken out must not wait for that.
                std::thread::spawn(move || {
                    if let Err(e) = build(&app, kind) {
                        app.state::<crate::ToHost>().send(Msg::NotBuilt(kind, e.to_string()));
                    }
                });
                None
            }
            Stage::Loading { since } if now >= since + LOAD_LIMIT => {
                self.want = false;
                self.destroy(app, now + LATER);
                Some(format!("{label}: the page did not load"))
            }
            Stage::Loading { .. } if !self.want && !self.keep => {
                self.destroy(app, now + RETRY);
                None
            }
            Stage::Ready if self.want => match self.place_and_show(app) {
                Ok(()) => {
                    self.stage = Stage::Shown { since: now, told: 1, drawn: false };
                    // Only now can the entrance be seen.
                    let _ = app.emit_to(label, "enter", ());
                    None
                }
                Err(e) => {
                    self.want = false;
                    self.destroy(app, now + RETRY);
                    Some(format!("{label}: could not be shown: {e}"))
                }
            },
            Stage::Shown { .. } if !self.want => {
                let _ = app.emit_to(label, "leave", ());
                self.stage = Stage::Leaving { until: now + self.kind.leave() };
                // The next one gets its own second try. Up to 0.5.7 two pages that did not draw were the
                // end of it: the tray icon opened nothing until the app was started anew.
                self.second = false;
                None
            }
            Stage::Shown { since, told: 1, drawn: false } if now >= since + TELL_AGAIN => {
                let _ = app.emit_to(label, "enter", ());
                self.stage = Stage::Shown { since, told: 2, drawn: false };
                Some(format!("{label}: told again to draw"))
            }
            Stage::Shown { since, drawn: false, .. } if now >= since + DRAW_LIMIT && !self.second => {
                self.second = true;
                self.destroy(app, now + RETRY);
                Some(format!("{label}: does not draw, making a new one"))
            }
            Stage::Leaving { .. } if self.want => {
                let _ = app.emit_to(label, "enter", ());
                self.stage = Stage::Shown { since: now, told: 1, drawn: false };
                None
            }
            Stage::Leaving { until } if now >= until => {
                if self.keep && self.hide(app).is_ok() {
                    self.stage = Stage::Ready;
                } else {
                    self.destroy(app, now + RETRY);
                }
                None
            }
            _ => None,
        }
    }

    #[cfg(test)]
    pub fn is(&self, kind: Kind) -> bool {
        self.kind == kind
    }

    /// As `sync`, with imaginary windows that never fail.
    #[cfg(test)]
    pub fn pretend(&mut self, now: Millis) {
        self.stage = match self.stage {
            Stage::Gone { not_before } if (self.want || self.keep) && now >= not_before => Stage::Ready,
            Stage::Ready if self.want => Stage::Shown { since: now, told: 1, drawn: true },
            Stage::Shown { .. } if !self.want => Stage::Leaving { until: now + self.kind.leave() },
            Stage::Leaving { .. } if self.want => Stage::Shown { since: now, told: 1, drawn: true },
            Stage::Leaving { until } if now >= until => Stage::Ready,
            same => same,
        };
    }

    pub fn wake_at(&self) -> Option<Millis> {
        match self.stage {
            Stage::Gone { not_before } => (self.want || self.keep).then_some(not_before),
            Stage::Loading { since } => Some(since + LOAD_LIMIT),
            Stage::Shown { since, told: 1, drawn: false } => Some(since + TELL_AGAIN),
            Stage::Shown { since, drawn: false, .. } => (!self.second).then_some(since + DRAW_LIMIT),
            Stage::Ready | Stage::Shown { .. } => None,
            Stage::Leaving { until } => Some(until),
        }
    }

    pub fn not_built(&mut self, now: Millis) {
        if let Stage::Loading { .. } = self.stage {
            self.stage = Stage::Gone { not_before: now + RETRY };
        }
    }

    /// The page has drawn itself, or has another height now.
    pub fn ready(&mut self, height: f64) {
        if self.kind == Kind::Popup {
            self.height = height;
        }
        if let Stage::Loading { .. } = self.stage {
            self.stage = Stage::Ready;
        }
    }

    /// The first picture of the entrance is on screen. True once per entrance.
    pub fn drawn(&mut self) -> bool {
        match &mut self.stage {
            Stage::Shown { drawn, .. } if !*drawn => {
                self.second = false;
                *drawn = true;
                true
            }
            _ => false,
        }
    }

    /// `not_before`: when the next one may be made. The name is free only after the window is
    /// really gone.
    fn destroy(&mut self, app: &AppHandle, not_before: Millis) {
        if let Some(w) = app.get_webview_window(self.kind.label()) {
            let _ = w.destroy();
        }
        self.stage = Stage::Gone { not_before };
    }

    fn hide(&self, app: &AppHandle) -> tauri::Result<()> {
        let Some(w) = app.get_webview_window(self.kind.label()) else { return Err(tauri::Error::WebviewNotFound) };
        // The framework does not know that the popup is visible; see `place_and_show`.
        #[cfg(windows)]
        if self.kind == Kind::Popup {
            bud_win::desktop::hide(w.hwnd()?.0 as isize);
            return Ok(());
        }
        w.hide()
    }

    fn monitor(&self, app: &AppHandle) -> tauri::Result<Option<Monitor>> {
        if let Some(p) = self.near
            && let Some(m) = app.monitor_from_point(p.x, p.y)?
        {
            return Ok(Some(m));
        }
        app.primary_monitor()
    }

    fn place_and_show(&self, app: &AppHandle) -> tauri::Result<()> {
        let Some(w) = app.get_webview_window(self.kind.label()) else { return Err(tauri::Error::WebviewNotFound) };
        let height = self.height;
        if let Some(m) = self.monitor(app)? {
            let area = m.work_area();
            let (at, size) = corner(area.position, area.size, m.scale_factor(), height);
            // Position first: moving to a screen with another scale makes Windows resize the window.
            w.set_position(at)?;
            w.set_size(size)?;
            // The card hangs from the bottom of the window, so a window of another size than asked
            // for is fine as long as its corner is right.
            w.set_position(keep_corner(at, size, w.outer_size().ok()))?;
        } else {
            w.set_size(LogicalSize::new(WIDTH, height))?;
        }
        if self.kind == Kind::Flyout {
            w.show()?;
            return w.set_focus();
        }
        // `show` would activate a window that was created hidden, whatever `focused` said.
        // The framework still believes the window is hidden after this, and would hide it at the next
        // change of its style. There is none, and `hide` goes around the framework too.
        #[cfg(windows)]
        bud_win::desktop::show_without_focus(w.hwnd()?.0 as isize).map_err(std::io::Error::other)?;
        #[cfg(not(windows))]
        w.show()?;
        Ok(())
    }
}

fn build(app: &AppHandle, kind: Kind) -> tauri::Result<()> {
    let popup = kind == Kind::Popup;
    WebviewWindowBuilder::new(app, kind.label(), WebviewUrl::App(format!("index.html?view={}", kind.label()).into()))
        .title(crate::NAME)
        .inner_size(WIDTH, HEIGHT)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        // GTK, used for the demo on Linux, ignores sizes set on a fixed window.
        .resizable(cfg!(not(windows)))
        .skip_taskbar(true)
        .always_on_top(true)
        .visible(false)
        // No print, reload or find: this is not a browser.
        .browser_accelerator_keys(false)
        // Made in the background: neither may take the keyboard now. The popup never does.
        .focused(false)
        .focusable(!popup)
        .build()?;
    Ok(())
}

/// The corner by the clock, inside the area the taskbar leaves free.
fn corner(at: PhysicalPosition<i32>, area: PhysicalSize<u32>, scale: f64, height: f64) -> (PhysicalPosition<i32>, PhysicalSize<u32>) {
    let w = ((WIDTH * scale).round() as u32).min(area.width);
    let h = ((height * scale).round() as u32).min(area.height);
    let x = at.x + (area.width - w) as i32;
    let y = at.y + (area.height - h) as i32;
    (PhysicalPosition::new(x, y), PhysicalSize::new(w, h))
}

/// Same bottom-right corner for a window that got another size than asked for. Some systems report
/// 0 x 0 for a window that was never shown; that is not a size.
fn keep_corner(at: PhysicalPosition<i32>, asked: PhysicalSize<u32>, real: Option<PhysicalSize<u32>>) -> PhysicalPosition<i32> {
    let real = real.filter(|r| r.width > 0 && r.height > 0).unwrap_or(asked);
    PhysicalPosition::new(
        at.x + asked.width as i32 - real.width as i32,
        at.y + asked.height as i32 - real.height as i32,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sits_in_the_corner_on_any_screen() {
        let (p, s) = corner(PhysicalPosition::new(0, 0), PhysicalSize::new(2880, 1824), 2.0, 382.0);
        assert_eq!((p.x + s.width as i32, p.y + s.height as i32), (2880, 1824));
        assert_eq!((s.width, s.height), (824, 764));
        // A second screen to the left, at another scale.
        let (p, s) = corner(PhysicalPosition::new(-1920, 200), PhysicalSize::new(1920, 1040), 1.25, 382.0);
        assert_eq!((p.x + s.width as i32, p.y + s.height as i32), (0, 1240));
    }

    #[test]
    fn another_size_keeps_the_corner() {
        let (at, asked) = (PhysicalPosition::new(1000, 500), PhysicalSize::new(344, 382));
        assert_eq!(keep_corner(at, asked, Some(PhysicalSize::new(344, 600))), PhysicalPosition::new(1000, 282));
        assert_eq!(keep_corner(at, asked, Some(PhysicalSize::new(0, 0))), at);
        assert_eq!(keep_corner(at, asked, None), at);
    }

    #[test]
    fn a_small_screen_gets_a_smaller_window() {
        let (p, s) = corner(PhysicalPosition::new(0, 0), PhysicalSize::new(1366, 720), 2.0, 600.0);
        assert_eq!((s.height, p.y), (720, 0));
    }
}
