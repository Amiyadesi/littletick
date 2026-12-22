use littletick_core::{CapsulePosition, EdgeSide};
use tauri::{AppHandle, Manager, Monitor, PhysicalPosition, PhysicalSize, WebviewWindow};

pub const CAPSULE_EXPANDED_W: f64 = 196.0;
pub const CAPSULE_EXPANDED_H: f64 = 68.0;
pub const CAPSULE_COLLAPSED_W: f64 = 104.0;
pub const CAPSULE_COLLAPSED_H: f64 = 38.0;
pub const POPUP_W: f64 = 356.0;
pub const POPUP_H: f64 = 548.0;
pub const EDGE_MARGIN_LOGICAL: f64 = 6.0;
pub const POPUP_GAP_LOGICAL: f64 = 10.0;

pub fn capsule_logical_size(collapsed: bool) -> (f64, f64) {
    if collapsed {
        (CAPSULE_COLLAPSED_W, CAPSULE_COLLAPSED_H)
    } else {
        (CAPSULE_EXPANDED_W, CAPSULE_EXPANDED_H)
    }
}

fn monitor_id_of(m: &Monitor) -> String {
    m.name()
        .cloned()
        .unwrap_or_else(|| format!("{}x{}@{},{}", m.size().width, m.size().height, m.position().x, m.position().y))
}

fn find_target_monitor(app: &AppHandle, pos: &CapsulePosition) -> Option<Monitor> {
    let monitors = app.available_monitors().ok()?;
    if monitors.is_empty() {
        return None;
    }
    if let Some(target_id) = &pos.monitor_id {
        if let Some(m) = monitors.iter().find(|m| &monitor_id_of(m) == target_id) {
            return Some(m.clone());
        }
    }
    if let (Some(lx), Some(ly)) = (pos.last_x, pos.last_y) {
        if let Some(m) = monitors.iter().find(|m| {
            let p = m.position();
            let s = m.size();
            lx >= p.x && lx < p.x + s.width as i32 && ly >= p.y && ly < p.y + s.height as i32
        }) {
            return Some(m.clone());
        }
    }
    app.primary_monitor().ok().flatten().or_else(|| monitors.into_iter().next())
}

fn find_monitor_containing_point(app: &AppHandle, x: i32, y: i32) -> Option<Monitor> {
    let monitors = app.available_monitors().ok()?;
    monitors
        .iter()
        .find(|m| {
            let p = m.position();
            let s = m.size();
            x >= p.x && x < p.x + s.width as i32 && y >= p.y && y < p.y + s.height as i32
        })
        .cloned()
        .or_else(|| app.primary_monitor().ok().flatten())
        .or_else(|| monitors.into_iter().next())
}

pub fn apply_capsule_geometry(
    app: &AppHandle,
    pos: &CapsulePosition,
    collapsed: bool,
    always_on_top: bool,
) -> Option<CapsulePosition> {
    let win = app.get_webview_window("capsule")?;
    let monitor = find_target_monitor(app, pos)?;
    let scale = monitor.scale_factor();
    let (lw, lh) = capsule_logical_size(collapsed);
    let pw = (lw * scale).round() as u32;
    let ph = (lh * scale).round() as u32;
    let margin = (EDGE_MARGIN_LOGICAL * scale).round() as i32;

    let wa = monitor.work_area();
    let wa_x = wa.position.x;
    let wa_y = wa.position.y;
    let wa_w = wa.size.width as i32;
    let wa_h = wa.size.height as i32;

    let target_x = match pos.edge {
        EdgeSide::Left => wa_x + margin,
        EdgeSide::Right => (wa_x + wa_w - pw as i32 - margin).max(wa_x),
    };
    let max_y = (wa_y + wa_h - ph as i32 - margin).max(wa_y + margin);
    let min_y = wa_y + margin;
    let usable_h = (max_y - min_y).max(0) as f64;
    let ratio = pos.y_ratio.clamp(0.0, 1.0);
    let target_y = (min_y as f64 + usable_h * ratio).round() as i32;

    let _ = win.set_always_on_top(always_on_top);
    let _ = win.set_size(PhysicalSize::new(pw, ph));
    let _ = win.set_position(PhysicalPosition::new(target_x, target_y));

    Some(CapsulePosition {
        edge: pos.edge,
        y_ratio: ratio,
        monitor_id: Some(monitor_id_of(&monitor)),
        last_x: Some(target_x),
        last_y: Some(target_y),
        last_scale: Some(scale),
    })
}

/// Snaps the capsule's current window center to the closest left/right edge of its monitor work area.
pub fn snap_capsule_to_nearest_edge(app: &AppHandle, collapsed: bool) -> Option<CapsulePosition> {
    let win = app.get_webview_window("capsule")?;
    let outer = win.outer_position().ok()?;
    let size = win.outer_size().ok()?;
    let center_x = outer.x + (size.width as i32) / 2;
    let center_y = outer.y + (size.height as i32) / 2;

    let monitor = find_monitor_containing_point(app, center_x, center_y)?;
    let scale = monitor.scale_factor();
    let wa = monitor.work_area();
    let wa_x = wa.position.x;
    let wa_y = wa.position.y;
    let wa_w = wa.size.width as i32;
    let wa_h = wa.size.height as i32;

    let (lw, lh) = capsule_logical_size(collapsed);
    let pw = (lw * scale).round() as u32;
    let ph = (lh * scale).round() as u32;
    let margin = (EDGE_MARGIN_LOGICAL * scale).round() as i32;

    let edge = if center_x < wa_x + wa_w / 2 {
        EdgeSide::Left
    } else {
        EdgeSide::Right
    };

    let target_x = match edge {
        EdgeSide::Left => wa_x + margin,
        EdgeSide::Right => (wa_x + wa_w - pw as i32 - margin).max(wa_x),
    };
    let min_y = wa_y + margin;
    let max_y = (wa_y + wa_h - ph as i32 - margin).max(min_y);
    let target_y = outer.y.clamp(min_y, max_y);
    let usable_h = (max_y - min_y) as f64;
    let y_ratio = if usable_h > 0.0 {
        ((target_y - min_y) as f64 / usable_h).clamp(0.0, 1.0)
    } else {
        0.35
    };

    let _ = win.set_size(PhysicalSize::new(pw, ph));
    let _ = win.set_position(PhysicalPosition::new(target_x, target_y));

    Some(CapsulePosition {
        edge,
        y_ratio,
        monitor_id: Some(monitor_id_of(&monitor)),
        last_x: Some(target_x),
        last_y: Some(target_y),
        last_scale: Some(scale),
    })
}

/// Anchors the popup panel cleanly beside the capsule, clamped inside the current monitor's work area.
pub fn position_popup_near_capsule(app: &AppHandle, saved_pos: &CapsulePosition) {
    let Some(popup) = app.get_webview_window("popup") else {
        return;
    };
    let capsule_opt = app.get_webview_window("capsule");

    let (cap_pos, cap_size, monitor) = if let Some(cap) = capsule_opt {
        let p = cap.outer_position().ok();
        let s = cap.outer_size().ok();
        let m = p
            .as_ref()
            .zip(s.as_ref())
            .and_then(|(pos, sz)| {
                find_monitor_containing_point(app, pos.x + sz.width as i32 / 2, pos.y + sz.height as i32 / 2)
            })
            .or_else(|| find_target_monitor(app, saved_pos));
        (p, s, m)
    } else {
        (None, None, find_target_monitor(app, saved_pos))
    };

    let Some(monitor) = monitor else {
        return;
    };
    let scale = monitor.scale_factor();
    let wa = monitor.work_area();
    let wa_x = wa.position.x;
    let wa_y = wa.position.y;
    let wa_w = wa.size.width as i32;
    let wa_h = wa.size.height as i32;

    let pw = (POPUP_W * scale).round() as i32;
    let max_avail_h = (wa_h - (20.0 * scale).round() as i32).max(360);
    let ph = ((POPUP_H * scale).round() as i32).min(max_avail_h);
    let gap = (POPUP_GAP_LOGICAL * scale).round() as i32;
    let margin = (EDGE_MARGIN_LOGICAL * scale).round() as i32;

    let (target_x, target_y) = if let (Some(cp), Some(cs)) = (cap_pos, cap_size) {
        let tx = match saved_pos.edge {
            EdgeSide::Right => cp.x - pw - gap,
            EdgeSide::Left => cp.x + cs.width as i32 + gap,
        };
        let ty = cp.y - (24.0 * scale).round() as i32;
        (tx, ty)
    } else {
        (
            wa_x + (wa_w - pw) / 2,
            wa_y + (wa_h - ph) / 2,
        )
    };

    let clamped_x = target_x.clamp(wa_x + margin, (wa_x + wa_w - pw - margin).max(wa_x + margin));
    let clamped_y = target_y.clamp(wa_y + margin, (wa_y + wa_h - ph - margin).max(wa_y + margin));

    let _ = popup.set_size(PhysicalSize::new(pw as u32, ph as u32));
    let _ = popup.set_position(PhysicalPosition::new(clamped_x, clamped_y));
}

pub fn show_popup(app: &AppHandle, focus_quick_add: bool, saved_pos: &CapsulePosition) {
    position_popup_near_capsule(app, saved_pos);
    if let Some(popup) = app.get_webview_window("popup") {
        let _ = popup.show();
        let _ = popup.set_focus();
        if focus_quick_add {
            let _ = tauri::Emitter::emit(&popup, "littletick://focus-quick-add", ());
        }
    }
}

pub fn show_popup_with_section(app: &AppHandle, section: &str, saved_pos: &CapsulePosition) {
    position_popup_near_capsule(app, saved_pos);
    if let Some(popup) = app.get_webview_window("popup") {
        let _ = popup.show();
        let _ = popup.set_focus();
        let _ = tauri::Emitter::emit(&popup, "littletick://popup-section", section);
    }
}

pub fn hide_popup(app: &AppHandle) {
    if let Some(popup) = app.get_webview_window("popup") {
        let _ = popup.hide();
    }
}

pub fn show_manager(app: &AppHandle) {
    if let Some(manager) = app.get_webview_window("manager") {
        let _ = manager.unminimize();
        let _ = manager.show();
        let _ = manager.set_focus();
    }
}

pub fn collect_own_hwnds(app: &AppHandle) -> Vec<isize> {
    let mut hwnds = Vec::new();
    for label in ["capsule", "popup", "manager"] {
        if let Some(w) = app.get_webview_window(label) {
            if let Ok(hwnd) = w.hwnd() {
                hwnds.push(hwnd.0 as isize);
            }
        }
    }
    hwnds
}

#[allow(dead_code)]
pub fn is_window_visible(w: &WebviewWindow) -> bool {
    w.is_visible().unwrap_or(false)
}
