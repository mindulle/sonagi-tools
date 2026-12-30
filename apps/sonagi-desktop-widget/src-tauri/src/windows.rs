//! Windows-specific desktop pinning, Win+D defense, MSIX detection, and autostart.
//!
//! Deliberately avoids WorkerW reparenting: on Windows 11 24H2+ that breaks
//! WebView2 keyboard/IME input (including Korean composition). Instead the
//! widget uses `WS_EX_TOOLWINDOW` (off Alt+Tab/taskbar), bottom Z-order
//! clamping via `WM_WINDOWPOSCHANGING`, and restores itself after the
//! shell's Show Desktop minimize.

use crate::core;
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::Storage::Packaging::Appx::GetCurrentPackageFullName;
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
    KEY_SET_VALUE, REG_SZ,
};
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallWindowProcW, DefWindowProcW, GetWindowLongPtrW, PostMessageW, SetWindowLongPtrW,
    SetWindowPos, ShowWindow, GWL_EXSTYLE, GWL_WNDPROC, HTCAPTION, HWND_BOTTOM, HWND_TOPMOST,
    PBT_APMRESUMEAUTOMATIC, PBT_APMRESUMECRITICAL, PBT_APMRESUMESTANDBY, PBT_APMRESUMESUSPEND,
    SIZE_MINIMIZED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SW_RESTORE,
    SW_SHOWNORMAL, WINDOWPOS, WM_APP, WM_NCLBUTTONDOWN, WM_POWERBROADCAST, WM_SIZE,
    WM_WINDOWPOSCHANGING, WNDPROC, WS_EX_APPWINDOW, WS_EX_TOOLWINDOW,
};

const WM_APP_RESTORE: u32 = WM_APP + 1;
const WM_APP_POWER_RESUME: u32 = WM_APP + 2;

type ResumeCallback = Arc<dyn Fn() + Send + Sync>;

static PINNED_TO_DESKTOP: AtomicBool = AtomicBool::new(true);
static ALWAYS_ON_TOP: AtomicBool = AtomicBool::new(false);
static LOCKED: AtomicBool = AtomicBool::new(false);

static PREVIOUS_PROCS: OnceLock<Mutex<HashMap<usize, WNDPROC>>> = OnceLock::new();
static RESUME_HANDLER: OnceLock<Mutex<Option<ResumeCallback>>> = OnceLock::new();

fn previous_procs() -> &'static Mutex<HashMap<usize, WNDPROC>> {
    PREVIOUS_PROCS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn resume_handler() -> &'static Mutex<Option<ResumeCallback>> {
    RESUME_HANDLER.get_or_init(|| Mutex::new(None))
}

/// Register a non-blocking callback invoked when Windows wakes from sleep/standby.
pub fn set_resume_handler<F: Fn() + Send + Sync + 'static>(handler: F) {
    if let Ok(mut slot) = resume_handler().lock() {
        *slot = Some(Arc::new(handler));
    }
}

fn is_power_resume_event(wparam: WPARAM) -> bool {
    matches!(
        wparam as u32,
        PBT_APMRESUMEAUTOMATIC
            | PBT_APMRESUMESUSPEND
            | PBT_APMRESUMESTANDBY
            | PBT_APMRESUMECRITICAL
    )
}

/// Return `true` when the current process runs with MSIX/AppX package identity.
pub fn is_packaged_msix() -> bool {
    let mut length: u32 = 0;
    let status = unsafe { GetCurrentPackageFullName(&mut length, std::ptr::null_mut()) };
    core::is_msix_package_query_result(status)
}

/// Open Windows Settings -> Startup Apps so MSIX users can toggle the declared
/// `<desktop:StartupTask>` natively without writing to the Run registry key.
pub fn open_startup_apps_settings() -> Result<(), String> {
    let operation = core::to_wide_null("open");
    let target = core::to_wide_null(core::STARTUP_APPS_SETTINGS_URI);
    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            operation.as_ptr(),
            target.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    if (result as isize) > 32 {
        Ok(())
    } else {
        Err(format!(
            "ShellExecuteW failed to open startup settings: {}",
            result as isize
        ))
    }
}

/// Update the atomic flags read by the window subclass procedure.
pub fn set_flags(pinned_to_desktop: bool, always_on_top: bool, locked: bool) {
    PINNED_TO_DESKTOP.store(pinned_to_desktop, Ordering::Relaxed);
    ALWAYS_ON_TOP.store(always_on_top, Ordering::Relaxed);
    LOCKED.store(locked, Ordering::Relaxed);
}

/// Install the Z-order/minimize subclass and add `WS_EX_TOOLWINDOW`.
pub fn install(hwnd_raw: isize) -> Result<(), String> {
    if hwnd_raw == 0 {
        return Err("invalid HWND".to_string());
    }
    let hwnd = hwnd_raw as HWND;
    let key = hwnd_raw as usize;

    if previous_procs()
        .lock()
        .map(|map| map.contains_key(&key))
        .unwrap_or(false)
    {
        return Ok(());
    }

    unsafe {
        let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let new_style = ((ex_style as u32) | WS_EX_TOOLWINDOW) & !WS_EX_APPWINDOW;
        if new_style as isize != ex_style {
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, new_style as isize);
        }
    }

    let new_proc = widget_wndproc as *const () as isize;
    let old_proc = unsafe { SetWindowLongPtrW(hwnd, GWL_WNDPROC, new_proc) };
    if old_proc == 0 {
        return Err("SetWindowLongPtrW failed".to_string());
    }
    let previous: WNDPROC = unsafe { std::mem::transmute::<isize, WNDPROC>(old_proc) };
    if let Ok(mut map) = previous_procs().lock() {
        map.insert(key, previous);
    }
    Ok(())
}

/// Apply bottom-pinned or always-on-top Z-order.
pub fn apply_z_order(hwnd_raw: isize, always_on_top: bool) {
    if hwnd_raw == 0 {
        return;
    }
    let hwnd = hwnd_raw as HWND;
    let insert_after = if always_on_top {
        HWND_TOPMOST
    } else {
        HWND_BOTTOM
    };
    unsafe {
        SetWindowPos(
            hwnd,
            insert_after,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
    }
}

unsafe extern "system" fn widget_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let always_on_top = ALWAYS_ON_TOP.load(Ordering::Relaxed);

    match msg {
        WM_WINDOWPOSCHANGING if PINNED_TO_DESKTOP.load(Ordering::Relaxed) && !always_on_top => {
            let window_pos = lparam as *mut WINDOWPOS;
            if !window_pos.is_null() {
                (*window_pos).hwndInsertAfter = HWND_BOTTOM;
                // Make sure Windows applies our Z-order even if caller passed SWP_NOZORDER.
                (*window_pos).flags &= !SWP_NOZORDER;
            }
        }
        WM_NCLBUTTONDOWN if LOCKED.load(Ordering::Relaxed) && wparam == HTCAPTION as usize => {
            // Block dragging the frameless header while the position is locked.
            return 0;
        }
        WM_SIZE
            if wparam == SIZE_MINIMIZED as usize && PINNED_TO_DESKTOP.load(Ordering::Relaxed) =>
        {
            // Win+D / Show Desktop minimizes all windows. Restore asynchronously
            // so Show Desktop cannot banish the widget.
            let _ = PostMessageW(hwnd, WM_APP_RESTORE, 0, 0);
        }
        WM_APP_RESTORE => {
            if PINNED_TO_DESKTOP.load(Ordering::Relaxed) {
                let insert_after = if ALWAYS_ON_TOP.load(Ordering::Relaxed) {
                    HWND_TOPMOST
                } else {
                    HWND_BOTTOM
                };
                unsafe {
                    ShowWindow(hwnd, SW_RESTORE);
                    SetWindowPos(
                        hwnd,
                        insert_after,
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                    );
                }
            }
            return 0;
        }
        WM_POWERBROADCAST if is_power_resume_event(wparam) => {
            // Defer recovery trigger out of WM_POWERBROADCAST so Windows power
            // notifications return immediately without blocking the message loop.
            let _ = PostMessageW(hwnd, WM_APP_POWER_RESUME, 0, 0);
        }
        WM_APP_POWER_RESUME => {
            // Clone the Arc and release the mutex BEFORE invoking handler() so
            // back-to-back power resume messages cannot self-deadlock on COM STA re-entrancy.
            let handler = resume_handler().lock().ok().and_then(|slot| slot.clone());
            if let Some(handler) = handler {
                handler();
            }
            return 0;
        }
        _ => {}
    }

    let previous = previous_procs()
        .lock()
        .ok()
        .and_then(|map| map.get(&(hwnd as usize)).copied());
    match previous {
        Some(proc_handle) => unsafe { CallWindowProcW(proc_handle, hwnd, msg, wparam, lparam) },
        None => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

/// Add or remove `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`.
/// Uses only HKCU so no administrator rights are needed.
/// Refuses to write to the Run key when running inside an MSIX package.
pub fn set_autostart(enabled: bool, exe_path: &str) -> Result<(), String> {
    if !core::should_use_registry_autostart(is_packaged_msix()) {
        return Err("HKCU Run autostart is disabled inside an MSIX package".to_string());
    }

    let subkey = core::to_wide_null(core::RUN_KEY);
    let value_name = core::to_wide_null(core::RUN_VALUE_NAME);
    let mut key: HKEY = std::ptr::null_mut();

    unsafe {
        let status = RegCreateKeyExW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            0,
            std::ptr::null(),
            0,
            KEY_SET_VALUE,
            std::ptr::null(),
            &mut key,
            std::ptr::null_mut(),
        );
        if status != 0 {
            return Err(format!("RegCreateKeyExW failed: {status}"));
        }

        let result = if enabled {
            let command = core::startup_command(Path::new(exe_path));
            let wide = core::to_wide_null(&command);
            RegSetValueExW(
                key,
                value_name.as_ptr(),
                0,
                REG_SZ,
                wide.as_ptr().cast::<u8>(),
                // REG_SZ data must include the trailing NUL code unit in cbData.
                (wide.len() * 2) as u32,
            )
        } else {
            RegDeleteValueW(key, value_name.as_ptr())
        };

        RegCloseKey(key);

        // ERROR_FILE_NOT_FOUND (2) when disabling is already the desired state.
        if result == 0 || (!enabled && result == 2) {
            Ok(())
        } else {
            Err(format!("registry update failed: {result}"))
        }
    }
}
