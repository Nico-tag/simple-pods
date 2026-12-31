//! Small things about the user's desktop: start with Windows, taskbar colour, settings page.

use windows::Win32::Foundation::{CloseHandle, ERROR_FILE_NOT_FOUND, HWND, WIN32_ERROR};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Registry::*;
use windows::Win32::System::SystemInformation::{GetLocalTime, GetTickCount};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
use windows::Win32::UI::Shell::{
    QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN, SHQueryUserNotificationState, ShellExecuteW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    HWND_TOPMOST, SW_HIDE, SW_SHOWNORMAL, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SetWindowPos, ShowWindow,
};
use std::path::{Path, PathBuf};
use windows::core::{Error, HSTRING, PCWSTR, Result, w};

const RUN: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
/// Where Task Manager and Settings keep the user's "off" for a startup app.
const APPROVED: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run");

fn start_command(exe: &Path) -> String {
    format!("\"{}\" --background", exe.display())
}

fn read_bytes(path: PCWSTR, name: &HSTRING, kind: REG_ROUTINE_FLAGS) -> Option<Vec<u8>> {
    let mut size = 0u32;
    unsafe {
        RegGetValueW(HKEY_CURRENT_USER, path, name, kind, None, None, Some(&mut size)).ok().ok()?;
        let mut data = vec![0u8; size as usize];
        RegGetValueW(HKEY_CURRENT_USER, path, name, kind, None, Some(data.as_mut_ptr().cast()), Some(&mut size))
            .ok()
            .ok()?;
        data.truncate(size as usize);
        Some(data)
    }
}

/// Year, month, day, hour and minute, as the clock in the taskbar shows them.
pub fn local_time() -> [u16; 5] {
    let t = unsafe { GetLocalTime() };
    [t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute]
}

/// As `winver` shows it, "26200".
pub fn windows_build() -> String {
    let (mut text, mut size) = ([0u16; 32], 64u32);
    let place = w!(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion");
    let r = unsafe {
        RegGetValueW(HKEY_LOCAL_MACHINE, place, w!("CurrentBuildNumber"), RRF_RT_REG_SZ, None, Some(text.as_mut_ptr().cast()), Some(&mut size))
    };
    let end = text.iter().position(|&c| c == 0).unwrap_or(text.len());
    if r.is_ok() { String::from_utf16_lossy(&text[..end]) } else { "unknown".into() }
}

/// True only if Windows will really start the app: Task Manager can switch the entry off.
pub fn starts_with_windows(app: &str) -> bool {
    let name = HSTRING::from(app);
    let off = read_bytes(APPROVED, &name, RRF_RT_REG_BINARY).is_some_and(|d| d.first().is_some_and(|b| b & 1 == 1));
    read_bytes(RUN, &name, RRF_RT_REG_SZ).is_some() && !off
}

pub(crate) fn read_text(key: &HSTRING, name: &str) -> Option<String> {
    let data = read_bytes(PCWSTR(key.as_ptr()), &HSTRING::from(name), RRF_RT_REG_SZ)?;
    let wide: Vec<u16> = data.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|&c| c != 0).collect();
    Some(String::from_utf16_lossy(&wide))
}

fn write(key: &HSTRING, name: &str, kind: REG_VALUE_TYPE, data: &[u8]) -> Result<()> {
    unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, key, &HSTRING::from(name), kind.0, Some(data.as_ptr().cast()), data.len() as u32) }.ok()
}

pub(crate) fn write_text(key: &HSTRING, name: &str, text: &str) -> Result<()> {
    let data: Vec<u8> = text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
    write(key, name, REG_SZ, &data)
}

pub(crate) fn write_number(key: &HSTRING, name: &str, value: u32) -> Result<()> {
    write(key, name, REG_DWORD, &value.to_le_bytes())
}

pub(crate) fn gone_is_fine(e: WIN32_ERROR) -> Result<()> {
    if e == ERROR_FILE_NOT_FOUND { Ok(()) } else { e.ok() }
}

pub fn set_start_with_windows(app: &str, on: bool) -> Result<()> {
    let exe = std::env::current_exe().map_err(|_| Error::from_thread())?;
    set_start_with_windows_at(app, on.then_some(&exe))
}

/// `exe`: what to start, or nothing.
pub(crate) fn set_start_with_windows_at(app: &str, exe: Option<&PathBuf>) -> Result<()> {
    let name = HSTRING::from(app);
    gone_is_fine(unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, APPROVED, &name) })?;
    match exe {
        None => gone_is_fine(unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, &name) }),
        Some(exe) => write_text(&run_key(), app, &start_command(exe)),
    }
}

fn run_key() -> HSTRING {
    unsafe { RUN.to_hstring() }
}

/// The program may have been moved since the entry was written.
pub fn refresh_start_command(app: &str) -> Result<()> {
    let Ok(exe) = std::env::current_exe() else { return Ok(()) };
    if !starts_with_windows(app) || read_text(&run_key(), app) == Some(start_command(&exe)) {
        return Ok(());
    }
    set_start_with_windows(app, true)
}

/// This program was started as administrator. It never needs that.
pub fn has_admin_rights() -> bool {
    unsafe { windows::Win32::UI::Shell::IsUserAnAdmin().as_bool() }
}

/// The taskbar has its own light or dark setting, apart from the one for apps.
pub fn taskbar_is_light() -> bool {
    let mut on = 0u32;
    let mut size = 4u32;
    let r = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
            w!("SystemUsesLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut on).cast()),
            Some(&mut size),
        )
    };
    r.is_ok() && on != 0
}

/// A full-screen game or a presentation is running. Full-screen video does not count: that is
/// exactly when someone reaches for their earbuds.
pub fn do_not_interrupt() -> bool {
    unsafe { SHQueryUserNotificationState() }
        .is_ok_and(|s| s == QUNS_PRESENTATION_MODE || s == QUNS_RUNNING_D3D_FULL_SCREEN)
}

/// Nobody has touched the mouse, the keyboard or the screen for so long, in ms. Windows keeps that time
/// for every program; nothing is watched.
/// <https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getlastinputinfo>
pub fn hands_rest_for() -> Option<u32> {
    let mut last = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    // SAFETY: a plain structure that Windows fills in.
    unsafe { GetLastInputInfo(&mut last) }.as_bool().then(|| {
        // Both begin again after 49 days, and the input can be a little ahead.
        let rest = unsafe { GetTickCount() }.wrapping_sub(last.dwTime);
        if rest > u32::MAX / 2 { 0 } else { rest }
    })
}

pub fn open_bluetooth_settings() {
    unsafe { ShellExecuteW(None, w!("open"), w!("ms-settings:bluetooth"), None, None, SW_SHOWNORMAL) };
}

/// In the user's browser. Only web pages: Windows would open or start anything else as well.
pub fn open_page(link: &str) -> bool {
    // A number above 32 means that it worked, for reasons of 1992.
    link.starts_with("https://") && unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(link), None, None, SW_SHOWNORMAL) }.0 as usize > 32
}

/// Shows a window above the others and leaves the keyboard where it is.
pub fn show_without_focus(window: isize) -> Result<()> {
    let keep = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW;
    unsafe { SetWindowPos(HWND(window as *mut _), Some(HWND_TOPMOST), 0, 0, 0, 0, keep) }
}

pub fn hide(window: isize) {
    let _ = unsafe { ShowWindow(HWND(window as *mut _), SW_HIDE) };
}

/// The programs running now whose file name starts with one of these, in small letters.
pub fn running(names: &[&str]) -> Vec<String> {
    let mut found = Vec::new();
    unsafe {
        let Ok(list) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return found };
        let mut p = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(list, &mut p).is_ok();
        while more {
            let end = p.szExeFile.iter().position(|&c| c == 0).unwrap_or(p.szExeFile.len());
            let name = String::from_utf16_lossy(&p.szExeFile[..end]);
            let small = name.to_lowercase();
            if names.iter().any(|n| small.starts_with(n)) && p.th32ProcessID != std::process::id() && !found.contains(&name) {
                found.push(name);
            }
            more = Process32NextW(list, &mut p).is_ok();
        }
        let _ = CloseHandle(list);
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetFocus, SetFocus};
    use windows::Win32::UI::WindowsAndMessaging::*;

    #[test]
    #[ignore = "opens the browser"]
    fn opens_a_page() {
        assert!(open_page(&std::env::var("PODS_LINK").unwrap()));
        std::thread::sleep(std::time::Duration::from_secs(3));
    }

    #[test]
    fn opens_nothing_but_web_pages() {
        for other in ["", "notepad.exe", "ms-settings:bluetooth", "file:///c:/windows/win.ini", "http://a.example"] {
            assert!(!open_page(other), "{other}");
        }
    }

    /// By hand, on Windows or under Wine: `cargo xwin test -p bud-win --lib hands`.
    #[test]
    fn hands_at_rest_are_counted() {
        let before = hands_rest_for().expect("Windows says when somebody touched it");
        std::thread::sleep(std::time::Duration::from_millis(1_200));
        let after = hands_rest_for().unwrap();
        println!("untouched for {before} ms, then for {after} ms");
        assert!(after < before || after - before >= 1_000, "{before} ms, then {after} ms");
    }

    fn window(style: WINDOW_STYLE) -> HWND {
        let size = (0, 0, 90, 60);
        unsafe {
            CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), w!("t"), style, size.0, size.1, size.2, size.3, None, None, None, None)
                .unwrap()
        }
    }

    /// Needs a desktop, so it runs on Windows, or under Wine with a virtual screen.
    #[test]
    fn the_card_leaves_the_keyboard_alone() {
        let note = window(WS_POPUP | WS_VISIBLE);
        unsafe {
            let _ = SetFocus(Some(note));
            assert_eq!(GetFocus(), note);
            let card = window(WS_POPUP);
            show_without_focus(card.0 as isize).unwrap();
            assert!(IsWindowVisible(card).as_bool());
            assert_eq!(GetFocus(), note, "the card took the keyboard");
            assert_ne!(GetWindowLongPtrW(card, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0, 0);
            // Kept for the next time: hidden, and shown again just as quietly.
            hide(card.0 as isize);
            assert!(!IsWindowVisible(card).as_bool());
            show_without_focus(card.0 as isize).unwrap();
            assert!(IsWindowVisible(card).as_bool());
            assert_eq!(GetFocus(), note, "the card took the keyboard the second time");
            // The usual way does take it: this test would notice.
            let other = window(WS_POPUP);
            let _ = ShowWindow(other, SW_SHOW);
            assert_ne!(GetFocus(), note);
        }
    }
}
