use std::path::Path;

#[cfg(windows)]
mod windows;
#[cfg(not(windows))]
mod stub;

pub fn is_fullscreen_app_active(own_hwnds: &[isize]) -> bool {
    #[cfg(windows)]
    {
        windows::is_fullscreen_app_active(own_hwnds)
    }
    #[cfg(not(windows))]
    {
        let _ = own_hwnds;
        stub::is_fullscreen_app_active()
    }
}

/// Returns ONLY the foreground executable filename (e.g. `Code.exe`).
/// Never collects window titles, URLs, keystrokes, screenshots, or file contents.
pub fn foreground_app_name() -> Option<String> {
    #[cfg(windows)]
    {
        windows::foreground_app_name()
    }
    #[cfg(not(windows))]
    {
        stub::foreground_app_name()
    }
}

pub fn system_idle_seconds() -> Option<u64> {
    #[cfg(windows)]
    {
        windows::system_idle_seconds()
    }
    #[cfg(not(windows))]
    {
        stub::system_idle_seconds()
    }
}

pub fn set_autostart(enabled: bool, exe_path: &Path) -> Result<(), String> {
    #[cfg(windows)]
    {
        windows::set_autostart(enabled, exe_path)
    }
    #[cfg(not(windows))]
    {
        stub::set_autostart(enabled, exe_path)
    }
}

pub fn get_autostart_enabled() -> bool {
    #[cfg(windows)]
    {
        windows::get_autostart_enabled()
    }
    #[cfg(not(windows))]
    {
        stub::get_autostart_enabled()
    }
}
