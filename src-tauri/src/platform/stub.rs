use std::path::Path;

pub fn is_fullscreen_app_active() -> bool {
    false
}

pub fn foreground_app_name() -> Option<String> {
    None
}

pub fn system_idle_seconds() -> Option<u64> {
    None
}

pub fn set_autostart(_enabled: bool, _exe_path: &Path) -> Result<(), String> {
    Err("当前平台的自动开机启动尚未启用，请在系统启动项中手动添加可执行文件".to_string())
}

pub fn get_autostart_enabled() -> bool {
    false
}
