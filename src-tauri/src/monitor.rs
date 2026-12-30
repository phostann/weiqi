#[cfg(target_os = "windows")]
use std::sync::atomic::AtomicIsize;
use std::sync::OnceLock;
#[cfg(target_os = "windows")]
use std::sync::Mutex;
#[cfg(target_os = "windows")]
use std::time::{Duration, Instant};

use tauri::{AppHandle, Emitter};

static APP_HANDLE: OnceLock<AppHandle> = OnceLock::new();

// 应用自身为休息计时关屏/亮屏时，Windows 同样会推送控制台显示状态变更。
// 这段时间内的事件不是用户操作，需要忽略，避免误触发“亮屏后重新计时”。
#[cfg(target_os = "windows")]
const SELF_DISPLAY_EVENT_WINDOW: Duration = Duration::from_secs(3);
#[cfg(target_os = "windows")]
static SELF_DISPLAY_OFF_AT: Mutex<Option<Instant>> = Mutex::new(None);
#[cfg(target_os = "windows")]
static SELF_DISPLAY_ON_AT: Mutex<Option<Instant>> = Mutex::new(None);

#[cfg(target_os = "windows")]
fn mark_self_display_event(at: &'static Mutex<Option<Instant>>) {
    if let Ok(mut guard) = at.lock() {
        *guard = Some(Instant::now());
    }
}

#[cfg(target_os = "windows")]
fn is_self_display_event(at: &'static Mutex<Option<Instant>>) -> bool {
    at.lock()
        .ok()
        .and_then(|guard| *guard)
        .is_some_and(|when| when.elapsed() <= SELF_DISPLAY_EVENT_WINDOW)
}

#[cfg(target_os = "windows")]
static WATCHER_HWND: AtomicIsize = AtomicIsize::new(0);

pub fn set_app_handle(handle: AppHandle) {
    let _ = APP_HANDLE.set(handle);
}

#[cfg(not(target_os = "windows"))]
pub fn start_watcher() {}

#[cfg(target_os = "windows")]
pub fn start_watcher() {
    std::thread::spawn(run_watcher);
}

#[cfg(not(target_os = "windows"))]
pub fn turn_off_display() {}

#[cfg(target_os = "windows")]
pub fn turn_off_display() {
    mark_self_display_event(&SELF_DISPLAY_OFF_AT);
    win::turn_off_display()
}

#[cfg(not(target_os = "windows"))]
pub fn turn_on_display() {}

#[cfg(target_os = "windows")]
pub fn turn_on_display() {
    mark_self_display_event(&SELF_DISPLAY_ON_AT);
    win::turn_on_display()
}

fn emit(event: &str) {
    if let Some(handle) = APP_HANDLE.get() {
        let _ = handle.emit(event, ());
    }
}

#[cfg(target_os = "windows")]
mod win {
    use super::emit;
    use std::sync::atomic::Ordering;
    use windows::core::{w, GUID};
    use windows::Win32::Foundation::{HANDLE, HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::System::Power::{
        RegisterPowerSettingNotification, RegisterSuspendResumeNotification,
        UnregisterPowerSettingNotification,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, PostMessageW,
        PostQuitMessage, RegisterClassW, TranslateMessage, DEVICE_NOTIFY_WINDOW_HANDLE, MSG,
        PBT_APMRESUMEAUTOMATIC, PBT_APMRESUMESUSPEND, PBT_APMSUSPEND, PBT_POWERSETTINGCHANGE,
        SC_MONITORPOWER, WINDOW_EX_STYLE, WINDOW_STYLE, WM_DESTROY, WM_POWERBROADCAST,
        WM_SYSCOMMAND, WNDCLASSW,
    };

    const GUID_CONSOLE_DISPLAY_STATE: GUID =
        GUID::from_u128(0x6FE69556_704A_47A0_8F24_C28D936FDA47);

    #[repr(C)]
    struct PowerBroadcastSetting {
        power_setting: GUID,
        data_length: u32,
        data: [u8; 1],
    }

    unsafe extern "system" fn wnd_proc(
        hwnd: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        match message {
            WM_POWERBROADCAST => {
                match wparam.0 as u32 {
                    PBT_APMRESUMESUSPEND | PBT_APMRESUMEAUTOMATIC => {
                        if !super::is_self_display_event(&super::SELF_DISPLAY_ON_AT) {
                            emit("screen-wake");
                        }
                    }
                    PBT_APMSUSPEND => {
                        if !super::is_self_display_event(&super::SELF_DISPLAY_OFF_AT) {
                            emit("screen-sleep");
                        }
                    }
                    PBT_POWERSETTINGCHANGE => {
                        let setting = &*(lparam.0 as *const PowerBroadcastSetting);
                        if setting.power_setting == GUID_CONSOLE_DISPLAY_STATE
                            && setting.data_length > 0
                        {
                            match setting.data[0] {
                                1 => {
                                    if !super::is_self_display_event(
                                        &super::SELF_DISPLAY_ON_AT,
                                    ) {
                                        emit("screen-wake");
                                    }
                                }
                                0 | 2 => {
                                    if !super::is_self_display_event(
                                        &super::SELF_DISPLAY_OFF_AT,
                                    ) {
                                        emit("screen-sleep");
                                    }
                                }
                                _ => {}
                            }
                        }
                    }
                    _ => {}
                }
                LRESULT(0)
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, message, wparam, lparam),
        }
    }

    fn send_monitor_power(lparam: isize) {
        let raw = super::WATCHER_HWND.load(Ordering::Acquire);
        if raw == 0 {
            return;
        }
        let hwnd = HWND(raw as *mut core::ffi::c_void);
        unsafe {
            let _ = PostMessageW(
                Some(hwnd),
                WM_SYSCOMMAND,
                WPARAM(SC_MONITORPOWER as usize),
                LPARAM(lparam),
            );
        }
    }

    pub(super) fn turn_off_display() {
        send_monitor_power(2);
    }

    pub(super) fn turn_on_display() {
        send_monitor_power(-1);
    }

    pub(super) unsafe fn run_watcher() {
        let hinstance = match GetModuleHandleW(None) {
            Ok(handle) => handle,
            Err(_) => return,
        };

        let class_name = w!("WeiqiPowerWatcher");
        let window_class = WNDCLASSW {
            lpfnWndProc: Some(wnd_proc),
            hInstance: HINSTANCE(hinstance.0),
            lpszClassName: class_name,
            ..Default::default()
        };

        if RegisterClassW(&window_class) == 0 {
            return;
        }

        let hwnd = match CreateWindowExW(
            WINDOW_EX_STYLE(0),
            class_name,
            w!(""),
            WINDOW_STYLE(0),
            0,
            0,
            0,
            0,
            None,
            None,
            Some(HINSTANCE(hinstance.0)),
            None,
        ) {
            Ok(hwnd) => hwnd,
            Err(_) => return,
        };

        super::WATCHER_HWND.store(hwnd.0 as isize, Ordering::Release);

        let recipient = HANDLE(hwnd.0);
        let display_notification = RegisterPowerSettingNotification(
            recipient,
            &GUID_CONSOLE_DISPLAY_STATE,
            DEVICE_NOTIFY_WINDOW_HANDLE,
        );
        let resume_notification =
            RegisterSuspendResumeNotification(recipient, DEVICE_NOTIFY_WINDOW_HANDLE);

        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }

        if let Ok(notification) = display_notification {
            let _ = UnregisterPowerSettingNotification(notification);
        }
        if let Ok(notification) = resume_notification {
            let _ = UnregisterPowerSettingNotification(notification);
        }
    }
}

#[cfg(target_os = "windows")]
fn run_watcher() {
    unsafe { win::run_watcher() }
}
