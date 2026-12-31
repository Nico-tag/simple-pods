//! Every press of a mouse button, wherever it lands, while the card is open. The card never has the
//! keyboard, so Windows tells it nothing of a click somewhere else.
//!
//! Raw input, as Microsoft advises in place of a mouse hook, which would sit in the way of every
//! movement of the mouse: <https://learn.microsoft.com/en-us/windows/win32/winmsg/lowlevelmouseproc>.
//! Only that a button went down is looked at, nothing is kept, and it ends with the card.

use std::sync::mpsc::channel;
use std::thread::JoinHandle;
use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::{
    GetRawInputData, HRAWINPUT, RAWINPUT, RAWINPUTDEVICE, RAWINPUTHEADER, RID_INPUT, RIDEV_INPUTSINK, RIDEV_REMOVE, RIM_TYPEMOUSE,
    RegisterRawInputDevices,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, DispatchMessageW, GA_ROOTOWNER, GetAncestor, GetCursorPos, GetMessageW, GetWindowRect, HWND_MESSAGE, MSG,
    PostThreadMessageW, RI_MOUSE_LEFT_BUTTON_DOWN, RI_MOUSE_MIDDLE_BUTTON_DOWN, RI_MOUSE_RIGHT_BUTTON_DOWN, WINDOW_EX_STYLE, WINDOW_STYLE,
    WM_INPUT, WM_QUIT, WindowFromPoint,
};
use windows::core::{Error, Result, w};

pub struct Presses {
    thread: u32,
    ends: Option<JoinHandle<()>>,
}

/// The mouse, in the words of USB: "generic desktop", "mouse".
fn mouse(flags: windows::Win32::UI::Input::RAWINPUTDEVICE_FLAGS, to: HWND) -> RAWINPUTDEVICE {
    RAWINPUTDEVICE { usUsagePage: 1, usUsage: 2, dwFlags: flags, hwndTarget: to }
}

fn register(device: RAWINPUTDEVICE) -> Result<()> {
    unsafe { RegisterRawInputDevices(&[device], size_of::<RAWINPUTDEVICE>() as u32) }
}

fn is_press(input: LPARAM) -> bool {
    let mut raw = RAWINPUT::default();
    let mut size = size_of::<RAWINPUT>() as u32;
    // SAFETY: the buffer is a whole RAWINPUT, which is all that a mouse sends.
    let read = unsafe {
        GetRawInputData(HRAWINPUT(input.0 as *mut _), RID_INPUT, Some((&raw mut raw).cast()), &mut size, size_of::<RAWINPUTHEADER>() as u32)
    };
    let down = RI_MOUSE_LEFT_BUTTON_DOWN | RI_MOUSE_RIGHT_BUTTON_DOWN | RI_MOUSE_MIDDLE_BUTTON_DOWN;
    // SAFETY: the kind says which part of the union it is.
    read != u32::MAX && raw.header.dwType == RIM_TYPEMOUSE.0 && unsafe { u32::from(raw.data.mouse.Anonymous.Anonymous.usButtonFlags) } & down != 0
}

/// `f` is called at every press until this is dropped. One at a time: Windows sends the mouse to one
/// window of a program only.
pub fn watch(f: impl Fn() + Send + 'static) -> Result<Presses> {
    let (tell, told) = channel();
    let ends = std::thread::spawn(move || {
        let made = unsafe {
            CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), None, WINDOW_STYLE(0), 0, 0, 0, 0, Some(HWND_MESSAGE), None, None, None)
        };
        let window = match made.and_then(|w| register(mouse(RIDEV_INPUTSINK, w)).map(|()| w)) {
            Ok(w) => w,
            Err(e) => return drop(tell.send(Err(e))),
        };
        let _ = tell.send(Ok(unsafe { GetCurrentThreadId() }));
        let mut m = MSG::default();
        while unsafe { GetMessageW(&mut m, None, 0, 0) }.0 > 0 {
            if m.message == WM_INPUT && is_press(m.lParam) {
                f();
            }
            // Windows cleans up after WM_INPUT in there.
            unsafe { DispatchMessageW(&m) };
        }
        let _ = register(mouse(RIDEV_REMOVE, HWND::default()));
        let _ = unsafe { DestroyWindow(window) };
    });
    let thread = told.recv().map_err(|_| Error::empty())??;
    Ok(Presses { thread, ends: Some(ends) })
}

impl Drop for Presses {
    fn drop(&mut self) {
        // The thread has made a window, so it has a queue that takes this.
        if unsafe { PostThreadMessageW(self.thread, WM_QUIT, WPARAM(0), LPARAM(0)) }.is_ok()
            && let Some(t) = self.ends.take()
        {
            let _ = t.join();
        }
    }
}

/// The mouse is not on this window now, nor on a list that hangs open from it.
pub fn is_outside(window: isize) -> bool {
    let (mut at, mut r) = (POINT::default(), RECT::default());
    let window = HWND(window as *mut _);
    unsafe {
        if GetCursorPos(&mut at).is_err() || GetWindowRect(window, &mut r).is_err() {
            return false;
        }
        let inside = (r.left..r.right).contains(&at.x) && (r.top..r.bottom).contains(&at.y);
        !inside && GetAncestor(WindowFromPoint(at), GA_ROOTOWNER) != window
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::time::Duration;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        INPUT, INPUT_0, INPUT_MOUSE, MOUSE_EVENT_FLAGS, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MOVE, MOUSEINPUT, SendInput,
    };
    use windows::Win32::UI::WindowsAndMessaging::{SetCursorPos, WS_POPUP, WS_VISIBLE};

    fn mouse_does(all: &[MOUSE_EVENT_FLAGS]) {
        for &f in all {
            let one = INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dwFlags: f, dx: 1, ..Default::default() } } };
            unsafe { SendInput(&[one], size_of::<INPUT>() as i32) };
        }
        std::thread::sleep(Duration::from_millis(150));
    }

    /// Needs a desktop, so it runs on Windows, or under Wine with a virtual screen.
    #[test]
    fn a_click_somewhere_else_is_noticed() {
        let card = unsafe {
            CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), w!("t"), WS_POPUP | WS_VISIBLE, 300, 300, 90, 60, None, None, None, None).unwrap()
        };
        let count = Arc::new(AtomicU32::new(0));
        let (to, card) = (count.clone(), card.0 as isize);
        let make = move || {
            let to = to.clone();
            watch(move || {
                to.fetch_add(if is_outside(card) { 1 } else { 100 }, Ordering::SeqCst);
            })
            .unwrap()
        };
        let presses = make();
        let click = |x, y| {
            unsafe { SetCursorPos(x, y).unwrap() };
            mouse_does(&[MOUSEEVENTF_MOVE, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP]);
        };
        click(20, 20);
        assert_eq!(count.load(Ordering::SeqCst), 1);
        click(320, 320);
        assert_eq!(count.load(Ordering::SeqCst), 101);
        // Not after it is over, and again for the next card.
        drop(presses);
        click(20, 20);
        assert_eq!(count.load(Ordering::SeqCst), 101);
        let again = make();
        click(20, 20);
        assert_eq!(count.load(Ordering::SeqCst), 102);
        drop(again);
    }
}
