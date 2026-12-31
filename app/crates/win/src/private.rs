//! Only for the test tool: can a program without a driver reach Apple's private channel?

use std::time::{Duration, Instant};
use windows::Win32::Devices::Bluetooth::{AF_BTH, BTHPROTO_L2CAP, SOCKADDR_BTH};
use windows::Win32::Networking::WinSock::*;

/// The channel over which AirPods report ears and share themselves between Apple devices.
const PSM: u32 = 0x1001;

/// Tries to open it for a moment and hangs up. Says in words what Windows answered.
pub fn try_private_channel(address: u64) -> String {
    let t = Instant::now();
    unsafe {
        let mut data = WSADATA::default();
        if WSAStartup(0x0202, &mut data) != 0 {
            return "no network functions".into();
        }
        let said = match socket(AF_BTH as i32, SOCK_STREAM, BTHPROTO_L2CAP as i32) {
            Err(e) => format!("no such socket: {e}"),
            Ok(s) => {
                let to = SOCKADDR_BTH { addressFamily: AF_BTH, btAddr: address, port: PSM, ..Default::default() };
                let r = connect(s, (&raw const to).cast(), size_of::<SOCKADDR_BTH>() as i32);
                let error = WSAGetLastError();
                closesocket(s);
                if r == 0 { "OPEN".into() } else { format!("refused, error {}", error.0) }
            }
        };
        WSACleanup();
        format!("{said}, after {} ms", (t.elapsed().min(Duration::from_secs(99))).as_millis())
    }
}
