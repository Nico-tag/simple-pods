//! Everything that talks to Windows. Plain user-mode calls: no driver, no admin rights.
//!
//! Each module does one thing and reports what Windows answered, so the probe tool can log it.
#![cfg(windows)]

pub mod announce;
pub mod audio;
pub mod ble;
pub mod desktop;
pub mod install;
pub mod link;
pub mod media;
pub mod paired;
pub mod power;
pub mod presses;
pub mod private;
pub mod radio;
pub mod save;
pub mod tone;

use std::sync::OnceLock;
use std::sync::mpsc::sync_channel;
use std::time::Duration;
use windows::Win32::Foundation::ERROR_TIMEOUT;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::Win32::System::Console::SetConsoleCtrlHandler;
use windows::core::{BOOL, Error, Result};
use windows_future::{AsyncOperationCompletedHandler, IAsyncOperation};

static UNDO: OnceLock<fn()> = OnceLock::new();

/// Runs `undo` when the user closes the console window or presses Ctrl+C. Only for the test tool,
/// which changes a few things for a moment.
pub fn before_closing(undo: fn()) {
    unsafe extern "system" fn closing(_: u32) -> BOOL {
        init_thread();
        if let Some(undo) = UNDO.get() {
            undo();
        }
        false.into()
    }
    if UNDO.set(undo).is_ok() {
        let _ = unsafe { SetConsoleCtrlHandler(Some(closing), true) };
    }
}

/// Call once on every thread that uses this crate.
pub fn init_thread() {
    // Already initialised is fine.
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
}

fn timed_out() -> Error {
    ERROR_TIMEOUT.to_hresult().into()
}

/// Waits for a WinRT operation, but never forever: Bluetooth calls can hang when the radio
/// goes away half-way.
pub(crate) fn wait_op<T: windows::core::RuntimeType + 'static>(op: IAsyncOperation<T>, limit: Duration) -> Result<T> {
    let (tx, rx) = sync_channel(1);
    // Called at once if the operation is done already.
    op.SetCompleted(&AsyncOperationCompletedHandler::new(move |_, _| {
        let _ = tx.try_send(());
        Ok(())
    }))?;
    if rx.recv_timeout(limit).is_err() {
        let _ = op.Cancel();
        return Err(timed_out());
    }
    op.GetResults()
}
