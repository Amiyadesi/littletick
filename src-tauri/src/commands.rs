use std::path::PathBuf;
use std::sync::atomic::Ordering;

use chrono::{Local, Utc};
use littletick_core::{
    default_backup_dir, inspect_pet_skin, list_backup_files, parse_task_input, today_local_str,
    AiTask, AppSettings, AppSnapshot, AppUsageEntry, CapsulePosition, Category, CreateAiTaskInput,
    CreateManualTimeEntryInput, CreateTaskInput, DailyCheckinView, InboxItem, InboxStatus,
    LedgerReport, ParsedTaskDraft, PetSkinId, PetSkinStatus, PlanChange, RecoverThoughtView,
    RestState, SeedImportReport, Task, TaskFilter, TaskType, TimeEntry, UpdateAiTaskInput,
    UpdateTaskInput, UpdateTimeEntryInput,
};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, State};

use crate::{platform, windows, AppState};

fn map_err<E: std::fmt::Display>(err: E) -> String {
    err.to_string()
}

fn mark_interaction_and_emit(app: &AppHandle, state: &AppState) {
    let now = Utc::now();
    if let Ok(mut rstate) = state.reminder_state.lock() {
        rstate.mark_interaction(now);
    }
    let _ = app.emit("littletick://snapshot-changed", ());
}

#[tauri::command]
pub fn get_snapshot(state: State<'_, AppState>) -> Result<AppSnapshot, String> {
    let db = state.db.lock().map_err(map_err)?;
    let settlement = state.last_settlement_notice.lock().ok().and_then(|s| s.clone());
    let active_reminder = state.active_reminder.lock().ok().and_then(|s| s.clone());
    let snap = db
        .build_snapshot(Utc::now(), settlement, active_reminder)
        .map_err(map_err)?;
    if let Ok(dv) = db.data_version() {
        state.last_data_version.store(dv, Ordering::SeqCst);
    }
    Ok(snap)
}

#[tauri::command]
pub fn dismiss_reminder(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    if let Ok(mut slot) = state.active_reminder.lock() {
        *slot = None;
    }
    mark_interaction_and_emit(&app, &state);
    Ok(())
}

#[tauri::command]
pub fn dismiss_settlement_notice(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    if let Ok(mut slot) = state.last_settlement_notice.lock() {
        *slot = None;
    }
    let _ = app.emit("littletick://snapshot-changed", ());
    Ok(())
}

#[tauri::command]
pub fn parse_quick_input(raw: String) -> ParsedTaskDraft {
    parse_task_input(&raw, Local::now().date_naive())
}

#[tauri::command]
pub fn list_tasks(state: State<'_, AppState>, filter: TaskFilter) -> Result<Vec<Task>, String> {
    let db = state.db.lock().map_err(map_err)?;
    db.list_tasks(&filter).map_err(map_err)
}

#[tauri::command]
pub fn create_task(
    app: AppHandle,
    state: State<'_, AppState>,
    input: CreateTaskInput,
) -> Result<Task, String> {
    let task = {
        let db = state.db.lock().map_err(map_err)?;
        db.create_task(input).map_err(map_err)?
    };
    mark_interaction_and_emit(&app, &state);
    Ok(task)
}

#[tauri::command]
pub fn update_task(
    app: AppHandle,
    state: State<'_, AppState>,
    input: UpdateTaskInput,
) -> Result<Task, String> {
    let task = {
        let mut db = state.db.lock().map_err(map_err)?;
        db.update_task(input).map_err(map_err)?
    };
    mark_interaction_and_emit(&app, &state);
    Ok(task)
}

#[tauri::command]
pub fn reorder_tasks(
    app: AppHandle,
    state: State<'_, AppState>,
    ordered_ids: Vec<String>,
) -> Result<(), String> {
    {
        let mut db = state.db.lock().map_err(map_err)?;
        db.reorder_tasks(&ordered_ids).map_err(map_err)?;
    }
    mark_interaction_and_emit(&app, &state);
    Ok(())
}

#[tauri::command]
pub fn complete_task(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<Task, String> {
    let task = {
        let mut db = state.db.lock().map_err(map_err)?;
        db.complete_task(&id, Utc::now()).map_err(map_err)?
    };
    mark_interaction_and_emit(&app, &state);
    Ok(task)
}

#[tauri::command]
pub fn delete_task(app: AppHandle, state: State<'_, AppState>, id: String) -> Result<(), String> {
    {
        let mut db = state.db.lock().map_err(map_err)?;
        db.soft_delete_task(&id).map_err(map_err)?;
    }
    mark_interaction_and_emit(&app, &state);
    Ok(())
}

#[tauri::command]
pub fn restore_task(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<Task, String> {
    let task = {
        let db = state.db.lock().map_err(map_err)?;
        db.restore_task(&id).map_err(map_err)?
    };
    mark_interaction_and_emit(&app, &state);
    Ok(task)
}

#[tauri::command]
pub fn purge_task(app: AppHandle, state: State<'_, AppState>, id: String) -> Result<(), String> {
    {
        let db = state.db.lock().map_err(map_err)?;
        db.purge_task(&id).map_err(map_err)?;
    }
    mark_interaction_and_emit(&app, &state);
    Ok(())
}

#[tauri::command]
pub fn start_task(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<Task, String> {
    let task = {
        let mut db = state.db.lock().map_err(map_err)?;
        db.start_task(&id, Utc::now()).map_err(map_err)?
    };
    mark_interaction_and_emit(&app, &state);
    Ok(task)
}

#[tauri::command]
pub fn pause_active_timer(app: AppHandle, state: State<'_, AppState>) -> Result<Option<Task>, String> {
    let task = {
        let mut db = state.db.lock().map_err(map_err)?;
        db.pause_active_timer(Utc::now()).map_err(map_err)?
    };
    mark_interaction_and_emit(&app, &state);
    Ok(task)
}

#[tauri::command]
pub fn create_category(
    app: AppHandle,
    state: State<'_, AppState>,
    name: String,
    color: String,
) -> Result<Category, String> {
    let cat = {
        let db = state.db.lock().map_err(map_err)?;
        db.create_category(&name, &color).map_err(map_err)?
    };
    let _ = app.emit("littletick://snapshot-changed", ());
    Ok(cat)
}

#[tauri::command]
pub fn update_category(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    name: String,
    color: String,
) -> Result<Category, String> {
    let cat = {
        let db = state.db.lock().map_err(map_err)?;
        db.update_category(&id, &name, &color).map_err(map_err)?
    };
    let _ = app.emit("littletick://snapshot-changed", ());
    Ok(cat)
}

#[tauri::command]
pub fn delete_category(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<(), String> {
    {
        let db = state.db.lock().map_err(map_err)?;
        db.delete_category(&id, None).map_err(map_err)?;
    }
    let _ = app.emit("littletick://snapshot-changed", ());
    Ok(())
}

// ---------------- AI Background Tasks ----------------

#[tauri::command]
pub fn create_ai_task(
    app: AppHandle,
    state: State<'_, AppState>,
    input: CreateAiTaskInput,
) -> Result<AiTask, String> {
    let ai = {
        let db = state.db.lock().map_err(map_err)?;
        db.create_ai_task(input).map_err(map_err)?
    };
    mark_interaction_and_emit(&app, &state);
    Ok(ai)
}

#[tauri::command]
pub fn update_ai_task(
    app: AppHandle,
    state: State<'_, AppState>,
    input: UpdateAiTaskInput,
) -> Result<AiTask, String> {
    let ai = {
        let db = state.db.lock().map_err(map_err)?;
        db.update_ai_task(input).map_err(map_err)?
    };
    mark_interaction_and_emit(&app, &state);
    Ok(ai)
}

#[tauri::command]
pub fn delete_ai_task(app: AppHandle, state: State<'_, AppState>, id: String) -> Result<(), String> {
    {
        let db = state.db.lock().map_err(map_err)?;
        db.delete_ai_task(&id).map_err(map_err)?;
    }
    mark_interaction_and_emit(&app, &state);
    Ok(())
}

// ---------------- "今天够了" ----------------

#[tauri::command]
pub fn activate_enough_for_today(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<RestState, String> {
    let rest = {
        let mut db = state.db.lock().map_err(map_err)?;
        db.activate_enough_for_today(Utc::now()).map_err(map_err)?
    };
    if let Ok(mut slot) = state.active_reminder.lock() {
        *slot = None;
    }
    mark_interaction_and_emit(&app, &state);
    Ok(rest)
}

#[tauri::command]
pub fn undo_enough_for_today(
    app: AppHandle,
    state: State<'_, AppState>,
    resume_previous_task: bool,
) -> Result<RestState, String> {
    let rest = {
        let mut db = state.db.lock().map_err(map_err)?;
        db.undo_enough_for_today(Utc::now(), resume_previous_task)
            .map_err(map_err)?
    };
    mark_interaction_and_emit(&app, &state);
    Ok(rest)
}

// ---------------- Time Entries & Ledger ----------------

#[tauri::command]
pub fn get_ledger_report(
    state: State<'_, AppState>,
    range_start: String,
    range_end: String,
) -> Result<LedgerReport, String> {
    let db = state.db.lock().map_err(map_err)?;
    db.build_ledger_report(&range_start, &range_end)
        .map_err(map_err)
}

#[tauri::command]
pub fn create_manual_time_entry(
    app: AppHandle,
    state: State<'_, AppState>,
    input: CreateManualTimeEntryInput,
) -> Result<TimeEntry, String> {
    let entry = {
        let mut db = state.db.lock().map_err(map_err)?;
        db.create_manual_time_entry(input).map_err(map_err)?
    };
    mark_interaction_and_emit(&app, &state);
    Ok(entry)
}

#[tauri::command]
pub fn update_time_entry(
    app: AppHandle,
    state: State<'_, AppState>,
    input: UpdateTimeEntryInput,
) -> Result<TimeEntry, String> {
    let entry = {
        let mut db = state.db.lock().map_err(map_err)?;
        db.update_time_entry(input).map_err(map_err)?
    };
    mark_interaction_and_emit(&app, &state);
    Ok(entry)
}

#[tauri::command]
pub fn delete_time_entry(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<(), String> {
    {
        let mut db = state.db.lock().map_err(map_err)?;
        db.delete_time_entry(&id).map_err(map_err)?;
    }
    mark_interaction_and_emit(&app, &state);
    Ok(())
}

#[tauri::command]
pub fn list_plan_changes(state: State<'_, AppState>, limit: usize) -> Result<Vec<PlanChange>, String> {
    let db = state.db.lock().map_err(map_err)?;
    db.list_plan_changes(limit).map_err(map_err)
}

#[tauri::command]
pub fn list_app_usage_entries(
    state: State<'_, AppState>,
    limit: usize,
) -> Result<Vec<AppUsageEntry>, String> {
    let db = state.db.lock().map_err(map_err)?;
    db.list_app_usage_entries(limit).map_err(map_err)
}

#[tauri::command]
pub fn clear_app_usage(app: AppHandle, state: State<'_, AppState>) -> Result<usize, String> {
    let deleted = {
        if let Ok(mut buf) = state.app_usage_buffer.lock() {
            *buf = None;
        }
        let db = state.db.lock().map_err(map_err)?;
        db.clear_all_app_usage().map_err(map_err)?
    };
    let _ = app.emit("littletick://snapshot-changed", ());
    Ok(deleted)
}

// ---------------- Settings, Shortcuts, Windows ----------------

#[tauri::command]
pub fn save_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    mut settings: AppSettings,
) -> Result<(AppSettings, Vec<String>), String> {
    let prev = {
        let db = state.db.lock().map_err(map_err)?;
        db.get_settings().map_err(map_err)?
    };

    // Apply OS autostart cleanly only if changed.
    if prev.launch_at_startup != settings.launch_at_startup {
        let exe = std::env::current_exe().map_err(map_err)?;
        platform::set_autostart(settings.launch_at_startup, &exe)?;
    }

    // Track explicit consent timestamp for optional foreground app usage tracking.
    if settings.app_usage_tracking_enabled && settings.app_usage_consent_at.is_none() {
        settings.app_usage_consent_at = Some(Utc::now().to_rfc3339());
    }

    // Re-register global shortcuts if changed, reporting any OS conflicts clearly.
    let conflicts = if prev.shortcuts.toggle_panel != settings.shortcuts.toggle_panel
        || prev.shortcuts.quick_add != settings.shortcuts.quick_add
        || prev.shortcuts.toggle_pause != settings.shortcuts.toggle_pause
    {
        crate::register_global_shortcuts(&app, &settings.shortcuts)
    } else {
        state
            .shortcut_conflicts
            .lock()
            .map(|v| v.clone())
            .unwrap_or_default()
    };

    let saved = {
        let db = state.db.lock().map_err(map_err)?;
        db.save_settings(&settings).map_err(map_err)?
    };

    if prev.capsule_collapsed != saved.capsule_collapsed
        || prev.capsule_always_on_top != saved.capsule_always_on_top
    {
        if let Some(updated_pos) = windows::apply_capsule_geometry(
            &app,
            &saved.capsule_position,
            saved.capsule_collapsed,
            saved.capsule_always_on_top,
        ) {
            if let Ok(db) = state.db.lock() {
                let mut s = saved.clone();
                s.capsule_position = updated_pos;
                let _ = db.save_settings(&s);
            }
        }
    }

    let _ = app.emit("littletick://snapshot-changed", ());
    Ok((saved, conflicts))
}

#[tauri::command]
pub fn get_shortcut_conflicts(state: State<'_, AppState>) -> Vec<String> {
    state
        .shortcut_conflicts
        .lock()
        .map(|v| v.clone())
        .unwrap_or_default()
}

#[tauri::command]
pub fn get_autostart_status() -> bool {
    platform::get_autostart_enabled()
}

#[tauri::command]
pub fn set_popup_editing_guard(state: State<'_, AppState>, editing: bool) {
    state.popup_editing_guard.store(editing, Ordering::SeqCst);
}

#[tauri::command]
pub fn toggle_popup(
    app: AppHandle,
    state: State<'_, AppState>,
    focus_quick_add: bool,
) -> Result<(), String> {
    let Some(popup) = app.get_webview_window("popup") else {
        return Ok(());
    };
    let is_vis = popup.is_visible().unwrap_or(false);
    if is_vis && !focus_quick_add {
        windows::hide_popup(&app);
        return Ok(());
    }
    let pos = {
        let db = state.db.lock().map_err(map_err)?;
        db.get_settings().map_err(map_err)?.capsule_position
    };
    state
        .popup_last_shown_ms
        .store(Utc::now().timestamp_millis(), Ordering::SeqCst);
    windows::show_popup(&app, focus_quick_add, &pos);
    Ok(())
}

#[tauri::command]
pub fn hide_popup(app: AppHandle) {
    windows::hide_popup(&app);
}

#[tauri::command]
pub fn open_manager(app: AppHandle) {
    windows::show_manager(&app);
}

#[tauri::command]
pub fn toggle_capsule_collapsed(app: AppHandle, state: State<'_, AppState>) -> Result<AppSettings, String> {
    let mut settings = {
        let db = state.db.lock().map_err(map_err)?;
        db.get_settings().map_err(map_err)?
    };
    settings.capsule_collapsed = !settings.capsule_collapsed;
    if let Some(updated_pos) = windows::apply_capsule_geometry(
        &app,
        &settings.capsule_position,
        settings.capsule_collapsed,
        settings.capsule_always_on_top,
    ) {
        settings.capsule_position = updated_pos;
    }
    let saved = {
        let db = state.db.lock().map_err(map_err)?;
        db.save_settings(&settings).map_err(map_err)?
    };
    let _ = app.emit("littletick://snapshot-changed", ());
    Ok(saved)
}

#[tauri::command]
pub fn capsule_drag_move(app: AppHandle, x: i32, y: i32) {
    if let Some(cap) = app.get_webview_window("capsule") {
        let _ = cap.set_position(PhysicalPosition::new(x, y));
    }
}

#[tauri::command]
pub fn capsule_get_outer_position(app: AppHandle) -> Result<(i32, i32), String> {
    let cap = app
        .get_webview_window("capsule")
        .ok_or_else(|| "capsule 窗口不存在".to_string())?;
    let p = cap.outer_position().map_err(map_err)?;
    Ok((p.x, p.y))
}

#[tauri::command]
pub fn capsule_snap_edge(app: AppHandle, state: State<'_, AppState>) -> Result<CapsulePosition, String> {
    let mut settings = {
        let db = state.db.lock().map_err(map_err)?;
        db.get_settings().map_err(map_err)?
    };
    if let Some(snapped) = windows::snap_capsule_to_nearest_edge(&app, settings.capsule_collapsed) {
        settings.capsule_position = snapped.clone();
        let db = state.db.lock().map_err(map_err)?;
        db.save_settings(&settings).map_err(map_err)?;
        let _ = app.emit("littletick://snapshot-changed", ());
        return Ok(snapped);
    }
    Ok(settings.capsule_position)
}

#[tauri::command]
pub fn show_capsule(app: AppHandle, state: State<'_, AppState>) {
    state.capsule_hidden_by_user.store(false, Ordering::SeqCst);
    state
        .capsule_hidden_by_fullscreen
        .store(false, Ordering::SeqCst);
    if let Some(cap) = app.get_webview_window("capsule") {
        let _ = cap.show();
    }
}

// ---------------- Export / Backup / Restore / Pet ----------------

#[tauri::command]
pub fn export_json_file(state: State<'_, AppState>, path: String) -> Result<(), String> {
    let db = state.db.lock().map_err(map_err)?;
    db.export_json_to_file(&PathBuf::from(path)).map_err(map_err)
}

#[tauri::command]
pub fn export_markdown_file(state: State<'_, AppState>, path: String) -> Result<(), String> {
    let db = state.db.lock().map_err(map_err)?;
    db.export_markdown_to_file(&PathBuf::from(path))
        .map_err(map_err)
}

#[tauri::command]
pub fn import_json_file(
    app: AppHandle,
    state: State<'_, AppState>,
    path: String,
) -> Result<(), String> {
    {
        let mut db = state.db.lock().map_err(map_err)?;
        db.import_json_from_file(&PathBuf::from(path))
            .map_err(map_err)?;
    }
    let _ = app.emit("littletick://snapshot-changed", ());
    Ok(())
}

#[tauri::command]
pub fn list_backups(state: State<'_, AppState>) -> Result<Vec<String>, String> {
    let db = state.db.lock().map_err(map_err)?;
    let Some(db_path) = &db.path else {
        return Ok(Vec::new());
    };
    let files = list_backup_files(&default_backup_dir(db_path));
    Ok(files
        .into_iter()
        .map(|p| p.to_string_lossy().to_string())
        .collect())
}

#[tauri::command]
pub fn create_manual_backup(state: State<'_, AppState>) -> Result<String, String> {
    let db = state.db.lock().map_err(map_err)?;
    let Some(db_path) = &db.path else {
        return Err("内存数据库不支持磁盘备份".into());
    };
    let dir = default_backup_dir(db_path);
    let ts = Local::now().format("%Y%m%d-%H%M%S").to_string();
    let target = dir.join(format!("manual-{ts}.db"));
    db.create_sqlite_backup(&target).map_err(map_err)?;
    Ok(target.to_string_lossy().to_string())
}

#[tauri::command]
pub fn restore_sqlite_backup(
    app: AppHandle,
    state: State<'_, AppState>,
    backup_path: String,
) -> Result<(), String> {
    let src = PathBuf::from(&backup_path);
    if !src.exists() {
        return Err("备份文件不存在".into());
    }
    let mut db = state.db.lock().map_err(map_err)?;
    let Some(db_path) = db.path.clone() else {
        return Err("内存数据库不支持恢复".into());
    };
    // Export validated bundle from backup sqlite file first, then atomically replace current DB.
    let backup_db = littletick_core::Database::open(&src).map_err(map_err)?;
    let bundle = backup_db.export_bundle().map_err(map_err)?;
    drop(backup_db);
    db.import_bundle(&bundle).map_err(map_err)?;
    let _ = db_path;
    drop(db);
    let _ = app.emit("littletick://snapshot-changed", ());
    Ok(())
}

#[tauri::command]
pub fn get_pet_status(skin: PetSkinId, custom_asset_dir: Option<String>) -> PetSkinStatus {
    inspect_pet_skin(skin, custom_asset_dir.as_deref())
}

// ---------------- Phase 2: Focus, Subtasks, Inbox, Recover Thought, Check-in ----------------

#[tauri::command]
pub fn set_task_today_focus(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    enabled: bool,
) -> Result<Task, String> {
    let task = {
        let mut db = state.db.lock().map_err(map_err)?;
        db.set_task_today_focus(&id, enabled, &today_local_str())
            .map_err(map_err)?
    };
    mark_interaction_and_emit(&app, &state);
    Ok(task)
}

#[tauri::command]
pub fn list_subtasks(state: State<'_, AppState>, parent_id: String) -> Result<Vec<Task>, String> {
    let db = state.db.lock().map_err(map_err)?;
    db.list_subtasks(&parent_id).map_err(map_err)
}

#[tauri::command]
pub fn create_inbox_item(
    app: AppHandle,
    state: State<'_, AppState>,
    content: String,
    notes: String,
) -> Result<InboxItem, String> {
    let item = {
        let db = state.db.lock().map_err(map_err)?;
        db.create_inbox_item(&content, &notes).map_err(map_err)?
    };
    mark_interaction_and_emit(&app, &state);
    Ok(item)
}

#[tauri::command]
pub fn list_inbox_items(
    state: State<'_, AppState>,
    include_closed: bool,
) -> Result<Vec<InboxItem>, String> {
    let db = state.db.lock().map_err(map_err)?;
    db.list_inbox_items(include_closed).map_err(map_err)
}

#[tauri::command]
pub fn update_inbox_status(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    status: InboxStatus,
) -> Result<InboxItem, String> {
    let item = {
        let db = state.db.lock().map_err(map_err)?;
        db.update_inbox_status(&id, status).map_err(map_err)?
    };
    mark_interaction_and_emit(&app, &state);
    Ok(item)
}

#[tauri::command]
pub fn convert_inbox_to_task(
    app: AppHandle,
    state: State<'_, AppState>,
    inbox_id: String,
    task_type: TaskType,
    planned_date: Option<String>,
    category_id: Option<String>,
) -> Result<Task, String> {
    let task = {
        let db = state.db.lock().map_err(map_err)?;
        db.convert_inbox_to_task(&inbox_id, task_type, planned_date, category_id)
            .map_err(map_err)?
    };
    mark_interaction_and_emit(&app, &state);
    Ok(task)
}

#[tauri::command]
pub fn delete_inbox_item(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<(), String> {
    {
        let db = state.db.lock().map_err(map_err)?;
        db.delete_inbox_item(&id).map_err(map_err)?;
    }
    mark_interaction_and_emit(&app, &state);
    Ok(())
}

#[tauri::command]
pub fn get_recover_thought(state: State<'_, AppState>) -> Result<RecoverThoughtView, String> {
    let db = state.db.lock().map_err(map_err)?;
    let now = Utc::now();
    db.build_recover_thought_at(now, Local::now()).map_err(map_err)
}

#[tauri::command]
pub fn get_daily_checkin(state: State<'_, AppState>) -> Result<DailyCheckinView, String> {
    let db = state.db.lock().map_err(map_err)?;
    db.build_daily_checkin_at(Utc::now(), Local::now())
        .map_err(map_err)
}

#[tauri::command]
pub fn dismiss_daily_checkin(app: AppHandle, state: State<'_, AppState>) -> Result<AppSettings, String> {
    let saved = {
        let db = state.db.lock().map_err(map_err)?;
        db.dismiss_daily_checkin(&today_local_str()).map_err(map_err)?
    };
    let _ = app.emit("littletick://snapshot-changed", ());
    Ok(saved)
}

#[tauri::command]
pub fn import_real_seed_tasks(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<SeedImportReport, String> {
    let report = {
        let mut db = state.db.lock().map_err(map_err)?;
        db.import_real_initial_tasks(false).map_err(map_err)?
    };
    let _ = app.emit("littletick://snapshot-changed", ());
    Ok(report)
}

#[tauri::command]
pub fn set_popup_group_expanded(
    app: AppHandle,
    state: State<'_, AppState>,
    group_key: String,
    expanded: bool,
) -> Result<(), String> {
    {
        let db = state.db.lock().map_err(map_err)?;
        let mut settings = db.get_settings().map_err(map_err)?;
        settings.popup_groups_expanded.insert(group_key, expanded);
        db.save_settings(&settings).map_err(map_err)?;
    }
    let _ = app.emit("littletick://snapshot-changed", ());
    Ok(())
}

#[tauri::command]
pub fn open_popup_section(
    app: AppHandle,
    state: State<'_, AppState>,
    section: String,
) -> Result<(), String> {
    let pos = {
        let db = state.db.lock().map_err(map_err)?;
        db.get_settings().map_err(map_err)?.capsule_position
    };
    state
        .popup_last_shown_ms
        .store(Utc::now().timestamp_millis(), Ordering::SeqCst);
    windows::show_popup_with_section(&app, &section, &pos);
    Ok(())
}

#[tauri::command]
pub fn get_data_paths(state: State<'_, AppState>) -> Result<(String, String), String> {
    let db = state.db.lock().map_err(map_err)?;
    let db_path = db
        .path
        .as_ref()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default();
    let backup_dir = db
        .path
        .as_ref()
        .map(|p| default_backup_dir(p).to_string_lossy().to_string())
        .unwrap_or_default();
    Ok((db_path, backup_dir))
}
