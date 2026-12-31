//! Tells the app when the PC goes to sleep and wakes up. What was under way is over by then, and a
//! Bluetooth scan started before may be dead after. And what kind of PC it is.

use std::ffi::c_void;
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::Power::{
    DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS, GetPwrCapabilities, PowerRegisterSuspendResumeNotification, SYSTEM_POWER_CAPABILITIES,
};
use windows::Win32::UI::WindowsAndMessaging::{DEVICE_NOTIFY_CALLBACK, PBT_APMRESUMEAUTOMATIC, PBT_APMSUSPEND};

type Callback = Box<dyn Fn(bool) + Send + Sync>;

unsafe extern "system" fn on_power(context: *const c_void, kind: u32, _: *const c_void) -> u32 {
    if kind == PBT_APMRESUMEAUTOMATIC || kind == PBT_APMSUSPEND {
        // SAFETY: `context` is the leaked callback from `watch`, alive for the whole process.
        unsafe { (*context.cast::<Callback>())(kind == PBT_APMRESUMEAUTOMATIC) };
    }
    0
}

/// `f` gets true when the PC woke up and false when it goes to sleep. For the life of the process.
pub fn watch(f: impl Fn(bool) + Send + Sync + 'static) -> bool {
    let context: &'static mut Callback = Box::leak(Box::new(Box::new(f)));
    let params: &'static mut DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS = Box::leak(Box::new(DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS {
        Callback: Some(on_power),
        Context: (context as *mut Callback).cast(),
    }));
    let mut handle = std::ptr::null_mut();
    unsafe {
        PowerRegisterSuspendResumeNotification(DEVICE_NOTIFY_CALLBACK, HANDLE((params as *mut DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS).cast()), &mut handle)
            .is_ok()
    }
}

/// It has a lid, or a battery that is more than a backup for the mains. `None`: Windows does not say.
/// <https://learn.microsoft.com/en-us/windows/win32/api/powerbase/nf-powerbase-getpwrcapabilities>
pub fn is_laptop() -> Option<bool> {
    let mut can = SYSTEM_POWER_CAPABILITIES::default();
    // SAFETY: a plain structure that Windows fills in.
    unsafe { GetPwrCapabilities(&mut can) }.then_some(can.LidPresent || can.SystemBatteriesPresent && !can.BatteriesAreShortTerm)
}
