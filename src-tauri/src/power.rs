use std::ffi::c_void;
use std::sync::atomic::{AtomicIsize, Ordering};
use tauri::{AppHandle, Manager};
use windows_sys::Win32::{
    System::Power::{
        PowerRegisterSuspendResumeNotification, PowerUnregisterSuspendResumeNotification,
        DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS,
    },
    UI::WindowsAndMessaging::{DEVICE_NOTIFY_CALLBACK, PBT_APMRESUMEAUTOMATIC, PBT_APMSUSPEND},
};

pub struct PowerSubscription {
    handle: AtomicIsize,
    _context: Box<AppHandle>,
}
unsafe extern "system" fn power_event(context: *const c_void, kind: u32, _: *const c_void) -> u32 {
    // Windows keeps this pointer until the subscription is unregistered in Drop.
    let app = unsafe { &*context.cast::<AppHandle>() };
    if matches!(kind, PBT_APMSUSPEND | PBT_APMRESUMEAUTOMATIC) {
        crate::live::suspend(app);
        crate::typing::dismiss(app);
    }
    0
}
impl Drop for PowerSubscription {
    fn drop(&mut self) {
        self.close();
    }
}
impl PowerSubscription {
    pub fn close(&self) {
        let handle = self.handle.swap(0, Ordering::SeqCst);
        if handle != 0 {
            unsafe {
                PowerUnregisterSuspendResumeNotification(handle);
            }
        }
    }
}
pub fn register(app: &AppHandle) -> crate::core::error::Result<()> {
    let context = Box::new(app.clone());
    let parameters = DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS {
        Callback: Some(power_event),
        Context: (&*context as *const AppHandle).cast_mut().cast(),
    };
    let mut handle = std::ptr::null_mut();
    let result = unsafe {
        PowerRegisterSuspendResumeNotification(
            DEVICE_NOTIFY_CALLBACK,
            (&parameters as *const DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS)
                .cast_mut()
                .cast(),
            &mut handle,
        )
    };
    if result != 0 {
        return Err(crate::qwen::fail("无法注册 Windows 休眠通知"));
    }
    app.manage(PowerSubscription {
        handle: AtomicIsize::new(handle as isize),
        _context: context,
    });
    Ok(())
}
