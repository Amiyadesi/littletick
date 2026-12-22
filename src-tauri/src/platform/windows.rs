use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{CloseHandle, HWND, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY,
    HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_SZ,
};
use windows_sys::Win32::System::SystemInformation::GetTickCount;
use windows_sys::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
use windows_sys::Win32::UI::Shell::{
    SHQueryUserNotificationState, QUNS_BUSY, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, GetForegroundWindow, GetWindowRect, GetWindowThreadProcessId, IsIconic,
};

const RUN_KEY_PATH: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const APP_VALUE_NAME: &str = "LittleTick";

fn to_wide_null(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(Some(0)).collect()
}

pub fn is_fullscreen_app_active(own_hwnds: &[isize]) -> bool {
    unsafe {
        let mut state = 0_i32;
        if SHQueryUserNotificationState(&mut state) == 0 {
            if state == QUNS_RUNNING_D3D_FULL_SCREEN
                || state == QUNS_PRESENTATION_MODE
                || state == QUNS_BUSY
            {
                return true;
            }
        }

        let fg: HWND = GetForegroundWindow();
        if fg.is_null() || IsIconic(fg) != 0 {
            return false;
        }
        if own_hwnds.contains(&(fg as isize)) {
            return false;
        }

        // Ignore Windows desktop & taskbar surfaces.
        let mut class_buf = [0_u16; 128];
        let len = GetClassNameW(fg, class_buf.as_mut_ptr(), class_buf.len() as i32);
        if len > 0 {
            let class_name = String::from_utf16_lossy(&class_buf[..len as usize]);
            if matches!(
                class_name.as_str(),
                "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
            ) {
                return false;
            }
        }

        let mut win_rect: RECT = std::mem::zeroed();
        if GetWindowRect(fg, &mut win_rect) == 0 {
            return false;
        }
        let monitor = MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST);
        if monitor.is_null() {
            return false;
        }
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(monitor, &mut mi) == 0 {
            return false;
        }

        let mr = mi.rcMonitor;
        win_rect.left <= mr.left
            && win_rect.top <= mr.top
            && win_rect.right >= mr.right
            && win_rect.bottom >= mr.bottom
    }
}

pub fn foreground_app_name() -> Option<String> {
    unsafe {
        let fg: HWND = GetForegroundWindow();
        if fg.is_null() {
            return None;
        }
        let mut pid = 0_u32;
        GetWindowThreadProcessId(fg, &mut pid);
        if pid == 0 {
            return None;
        }
        let proc_handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if proc_handle.is_null() {
            return None;
        }
        let mut buf = vec![0_u16; 512];
        let mut size = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(proc_handle, 0, buf.as_mut_ptr(), &mut size);
        CloseHandle(proc_handle);
        if ok == 0 || size == 0 {
            return None;
        }
        let full_path = String::from_utf16_lossy(&buf[..size as usize]);
        Path::new(&full_path)
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
    }
}

pub fn system_idle_seconds() -> Option<u64> {
    unsafe {
        let mut lii = LASTINPUTINFO {
            cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
            dwTime: 0,
        };
        if GetLastInputInfo(&mut lii) == 0 {
            return None;
        }
        let now_tick = GetTickCount();
        let elapsed_ms = now_tick.wrapping_sub(lii.dwTime);
        Some((elapsed_ms / 1000) as u64)
    }
}

pub fn set_autostart(enabled: bool, exe_path: &Path) -> Result<(), String> {
    let key_w = to_wide_null(RUN_KEY_PATH);
    let val_w = to_wide_null(APP_VALUE_NAME);
    unsafe {
        let mut hkey: HKEY = null_mut();
        let status = RegOpenKeyExW(HKEY_CURRENT_USER, key_w.as_ptr(), 0, KEY_WRITE, &mut hkey);
        if status != 0 {
            return Err(format!("无法打开开机启动注册表项 (错误码 {status})"));
        }
        let result = if enabled {
            let quoted = format!("\"{}\"", exe_path.display());
            let data_w = to_wide_null(&quoted);
            let byte_len = (data_w.len() * std::mem::size_of::<u16>()) as u32;
            let rc = RegSetValueExW(
                hkey,
                val_w.as_ptr(),
                0,
                REG_SZ,
                data_w.as_ptr() as *const u8,
                byte_len,
            );
            if rc == 0 {
                Ok(())
            } else {
                Err(format!("写入开机启动项失败 (错误码 {rc})"))
            }
        } else {
            let rc = RegDeleteValueW(hkey, val_w.as_ptr());
            // ERROR_FILE_NOT_FOUND (2) is fine when disabling.
            if rc == 0 || rc == 2 {
                Ok(())
            } else {
                Err(format!("移除开机启动项失败 (错误码 {rc})"))
            }
        };
        RegCloseKey(hkey);
        result
    }
}

pub fn get_autostart_enabled() -> bool {
    let key_w = to_wide_null(RUN_KEY_PATH);
    let val_w = to_wide_null(APP_VALUE_NAME);
    unsafe {
        let mut hkey: HKEY = null_mut();
        if RegOpenKeyExW(HKEY_CURRENT_USER, key_w.as_ptr(), 0, KEY_READ, &mut hkey) != 0 {
            return false;
        }
        let mut size = 0_u32;
        let rc = RegQueryValueExW(
            hkey,
            val_w.as_ptr(),
            null(),
            null_mut(),
            null_mut(),
            &mut size,
        );
        RegCloseKey(hkey);
        rc == 0 && size > 0
    }
}
