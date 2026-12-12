use std::sync::OnceLock;

use tauri::{AppHandle, Emitter};

static APP_HANDLE: OnceLock<AppHandle> = OnceLock::new();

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
    unsafe { win::turn_off_display() }
}

#[cfg(not(target_os = "windows"))]
pub fn turn_on_display() {}

#[cfg(target_os = "windows")]
pub fn turn_on_display() {
    unsafe { win::turn_on_display() }
}

fn emit(event: &str) {
    if let Some(handle) = APP_HANDLE.get() {
        let _ = handle.emit(event, ());
    }
}

#[cfg(target_os = "windows")]
mod win {
    use super::emit;
    use windows::core::{w, GUID};
    use windows::Win32::Foundation::{HANDLE, HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::System::Power::{
        RegisterPowerSettingNotification, RegisterSuspendResumeNotification,
        UnregisterPowerSettingNotification,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, PostQuitMessage,
        RegisterClassW, SendMessageW, TranslateMessage, DEVICE_NOTIFY_WINDOW_HANDLE,
        HWND_BROADCAST, HWND_MESSAGE, MSG, PBT_APMRESUMEAUTOMATIC, PBT_APMRESUMESUSPEND,
        PBT_APMSUSPEND, PBT_POWERSETTINGCHANGE, SC_MONITORPOWER, WINDOW_EX_STYLE, WINDOW_STYLE,
        WM_DESTROY, WM_POWERBROADCAST, WM_SYSCOMMAND, WNDCLASSW,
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
                    PBT_APMRESUMESUSPEND | PBT_APMRESUMEAUTOMATIC => emit("screen-wake"),
                    PBT_APMSUSPEND => emit("screen-sleep"),
                    PBT_POWERSETTINGCHANGE => {
                        let setting = &*(lparam.0 as *const PowerBroadcastSetting);
                        if setting.power_setting == GUID_CONSOLE_DISPLAY_STATE
                            && setting.data_length > 0
                        {
                            match setting.data[0] {
                                1 => emit("screen-wake"),
                                0 | 2 => emit("screen-sleep"),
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

    pub(super) unsafe fn turn_off_display() {
        let _ = SendMessageW(
            HWND_BROADCAST,
            WM_SYSCOMMAND,
            Some(WPARAM(SC_MONITORPOWER as usize)),
            Some(LPARAM(2)),
        );
    }

    pub(super) unsafe fn turn_on_display() {
        let _ = SendMessageW(
            HWND_BROADCAST,
            WM_SYSCOMMAND,
            Some(WPARAM(SC_MONITORPOWER as usize)),
            Some(LPARAM(-1)),
        );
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
            Some(HWND_MESSAGE),
            None,
            Some(HINSTANCE(hinstance.0)),
            None,
        ) {
            Ok(hwnd) => hwnd,
            Err(_) => return,
        };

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
