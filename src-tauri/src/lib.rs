mod commands;
mod platform;
mod ticker;
mod windows;

use std::str::FromStr;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::Mutex;

use chrono::Utc;
use littletick_core::{
    default_db_path, Database, ReminderMessage, ReminderRuntimeState, ShortcutSettings,
    SnapshotSettlementNotice,
};
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, WindowEvent};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

pub struct AppState {
    pub db: Mutex<Database>,
    pub reminder_state: Mutex<ReminderRuntimeState>,
    pub popup_editing_guard: AtomicBool,
    pub popup_last_shown_ms: AtomicI64,
    pub capsule_hidden_by_fullscreen: AtomicBool,
    pub capsule_hidden_by_user: AtomicBool,
    pub active_reminder: Mutex<Option<ReminderMessage>>,
    pub last_settlement_notice: Mutex<Option<SnapshotSettlementNotice>>,
    pub shortcut_conflicts: Mutex<Vec<String>>,
    pub app_usage_buffer: Mutex<Option<(String, chrono::DateTime<Utc>)>>,
    pub last_data_version: AtomicI64,
}

#[derive(Clone, Copy)]
enum ShortcutAction {
    TogglePanel,
    QuickAdd,
    TogglePause,
    RecoverThought,
}

pub fn register_global_shortcuts(app: &AppHandle, shortcuts: &ShortcutSettings) -> Vec<String> {
    let gs = app.global_shortcut();
    let _ = gs.unregister_all();

    let mut conflicts = Vec::new();
    let entries = [
        ("展开/收起面板", &shortcuts.toggle_panel, ShortcutAction::TogglePanel),
        ("快速添加任务", &shortcuts.quick_add, ShortcutAction::QuickAdd),
        ("暂停/恢复计时", &shortcuts.toggle_pause, ShortcutAction::TogglePause),
        ("找回思路", &shortcuts.recover_thought, ShortcutAction::RecoverThought),
    ];

    for (label, combo, action) in entries {
        let trimmed = combo.trim();
        if trimmed.is_empty() {
            continue;
        }
        let parsed = match Shortcut::from_str(trimmed) {
            Ok(s) => s,
            Err(err) => {
                conflicts.push(format!("{label} ({trimmed}) 格式无效: {err}"));
                continue;
            }
        };
        let app_handle = app.clone();
        if let Err(err) = gs.on_shortcut(parsed, move |_app, _sc, event| {
            if event.state() != ShortcutState::Pressed {
                return;
            }
            handle_shortcut_action(&app_handle, action);
        }) {
            conflicts.push(format!("{label} ({trimmed}) 注册失败（可能已被其他程序占用）: {err}"));
        }
    }

    if let Some(state) = app.try_state::<AppState>() {
        if let Ok(mut slot) = state.shortcut_conflicts.lock() {
            *slot = conflicts.clone();
        }
    }
    conflicts
}

fn handle_shortcut_action(app: &AppHandle, action: ShortcutAction) {
    let state = app.state::<AppState>();
    match action {
        ShortcutAction::TogglePanel => {
            if let Some(popup) = app.get_webview_window("popup") {
                if popup.is_visible().unwrap_or(false) {
                    windows::hide_popup(app);
                } else {
                    let pos = state
                        .db
                        .lock()
                        .ok()
                        .and_then(|db| db.get_settings().ok())
                        .map(|s| s.capsule_position)
                        .unwrap_or_default();
                    state
                        .popup_last_shown_ms
                        .store(Utc::now().timestamp_millis(), Ordering::SeqCst);
                    windows::show_popup(app, false, &pos);
                }
            }
        }
        ShortcutAction::QuickAdd => {
            let pos = state
                .db
                .lock()
                .ok()
                .and_then(|db| db.get_settings().ok())
                .map(|s| s.capsule_position)
                .unwrap_or_default();
            state
                .popup_last_shown_ms
                .store(Utc::now().timestamp_millis(), Ordering::SeqCst);
            windows::show_popup(app, true, &pos);
        }
        ShortcutAction::RecoverThought => {
            let pos = state
                .db
                .lock()
                .ok()
                .and_then(|db| db.get_settings().ok())
                .map(|s| s.capsule_position)
                .unwrap_or_default();
            state
                .popup_last_shown_ms
                .store(Utc::now().timestamp_millis(), Ordering::SeqCst);
            windows::show_popup_with_section(app, "recover", &pos);
        }
        ShortcutAction::TogglePause => {
            let now = Utc::now();
            if let Ok(mut db) = state.db.lock() {
                let active = db.get_active_timer(now).ok().flatten();
                if active.is_some() {
                    let _ = db.pause_active_timer(now);
                } else {
                    // Resume most recently paused/todo task scheduled for today if present.
                    let today = littletick_core::today_local_str();
                    if let Ok(tasks) = db.list_today_tasks(&today) {
                        if let Some(target) = tasks
                            .iter()
                            .find(|t| {
                                t.execution_type == littletick_core::ExecutionType::Human
                                    && t.status == littletick_core::TaskStatus::Paused
                            })
                            .or_else(|| {
                                tasks.iter().find(|t| {
                                    t.execution_type == littletick_core::ExecutionType::Human
                                        && t.status == littletick_core::TaskStatus::Todo
                                })
                            })
                        {
                            let _ = db.start_task(&target.id, now);
                        }
                    }
                }
            }
            let _ = app.emit("littletick://snapshot-changed", ());
        }
    }
}

fn setup_tray(app: &AppHandle) -> tauri::Result<()> {
    let show_capsule = MenuItem::with_id(app, "show_capsule", "显示/恢复桌面胶囊", true, None::<&str>)?;
    let toggle_panel = MenuItem::with_id(app, "toggle_panel", "展开快速面板", true, None::<&str>)?;
    let open_mgr = MenuItem::with_id(app, "open_manager", "打开完整管理窗口", true, None::<&str>)?;
    let sep1 = PredefinedMenuItem::separator(app)?;
    let toggle_pause = MenuItem::with_id(app, "toggle_pause", "暂停/恢复当前计时", true, None::<&str>)?;
    let toggle_dnd = MenuItem::with_id(app, "toggle_dnd", "切换勿扰模式", true, None::<&str>)?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    let quit = MenuItem::with_id(app, "quit", "退出 LittleTick", true, None::<&str>)?;

    let menu = Menu::with_items(
        app,
        &[
            &show_capsule,
            &toggle_panel,
            &open_mgr,
            &sep1,
            &toggle_pause,
            &toggle_dnd,
            &sep2,
            &quit,
        ],
    )?;

    let icon = app
        .default_window_icon()
        .cloned()
        .expect("default window icon configured in tauri.conf.json");

    TrayIconBuilder::with_id("littletick-tray")
        .icon(icon)
        .tooltip("LittleTick · 小小待办")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "show_capsule" => {
                let state = app.state::<AppState>();
                state.capsule_hidden_by_user.store(false, Ordering::SeqCst);
                state
                    .capsule_hidden_by_fullscreen
                    .store(false, Ordering::SeqCst);
                if let Some(cap) = app.get_webview_window("capsule") {
                    let _ = cap.show();
                }
            }
            "toggle_panel" => handle_shortcut_action(app, ShortcutAction::TogglePanel),
            "open_manager" => windows::show_manager(app),
            "toggle_pause" => handle_shortcut_action(app, ShortcutAction::TogglePause),
            "toggle_dnd" => {
                let state = app.state::<AppState>();
                if let Ok(db) = state.db.lock() {
                    if let Ok(mut s) = db.get_settings() {
                        s.reminders.dnd = !s.reminders.dnd;
                        let _ = db.save_settings(&s);
                    }
                }
                let _ = app.emit("littletick://snapshot-changed", ());
            }
            "quit" => {
                // Flush active app usage buffer & update timer heartbeat cleanly before exit.
                let state = app.state::<AppState>();
                let now = Utc::now();
                if let Ok(mut buf) = state.app_usage_buffer.lock() {
                    if let Some((prev, started)) = buf.take() {
                        if let Ok(db) = state.db.lock() {
                            let _ = db.record_app_usage(&prev, started, now);
                        }
                    }
                }
                if let Ok(mut db) = state.db.lock() {
                    let _ = db.heartbeat_or_settle_active_timer(now, 180, "exit_heartbeat");
                }
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let app = tray.app_handle();
                let state = app.state::<AppState>();
                state.capsule_hidden_by_user.store(false, Ordering::SeqCst);
                if let Some(cap) = app.get_webview_window("capsule") {
                    if !cap.is_visible().unwrap_or(false) {
                        let _ = cap.show();
                    }
                }
                handle_shortcut_action(app, ShortcutAction::TogglePanel);
            }
        })
        .build(app)?;

    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let db_path = default_db_path().expect("failed to resolve local app data directory");
    let mut db = Database::open(&db_path).expect("failed to open LittleTick SQLite database");

    // Idempotently import the 15 real initial tasks on first run only (never overwrites edits).
    let _ = db.import_real_initial_tasks(true);

    // Materialize today's recurring task instances idempotently.
    let _ = db.materialize_recurring_tasks(chrono::Local::now().date_naive());

    // Recover/settle any stale running human timer from crash or reboot (> 3 minutes old).
    let startup_settlement = db
        .heartbeat_or_settle_active_timer(Utc::now(), 180, "restart_recovery")
        .ok()
        .flatten();

    // Write at most one daily automatic rotating SQLite backup.
    let _ = db.ensure_daily_backup();

    let init_settings = db.get_settings().unwrap_or_default();
    let reminder_state = db.get_reminder_state().unwrap_or_default();
    let init_dv = db.data_version().unwrap_or(0);

    // Manage AppState BEFORE any WebView window initializes so early IPC never races.
    let state = AppState {
        db: Mutex::new(db),
        reminder_state: Mutex::new(reminder_state),
        popup_editing_guard: AtomicBool::new(false),
        popup_last_shown_ms: AtomicI64::new(0),
        capsule_hidden_by_fullscreen: AtomicBool::new(false),
        capsule_hidden_by_user: AtomicBool::new(false),
        active_reminder: Mutex::new(None),
        last_settlement_notice: Mutex::new(startup_settlement),
        shortcut_conflicts: Mutex::new(Vec::new()),
        app_usage_buffer: Mutex::new(None),
        last_data_version: AtomicI64::new(init_dv),
    };

    tauri::Builder::default()
        .manage(state)
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            let state = app.state::<AppState>();
            state.capsule_hidden_by_user.store(false, Ordering::SeqCst);
            if let Some(cap) = app.get_webview_window("capsule") {
                let _ = cap.show();
            }
            windows::show_manager(app);
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .setup(move |app| {
            let mut settings = init_settings;
            // Restore capsule position/size across monitors & DPI, then reveal without stealing focus.
            if let Some(applied_pos) = windows::apply_capsule_geometry(
                app.handle(),
                &settings.capsule_position,
                settings.capsule_collapsed,
                settings.capsule_always_on_top,
            ) {
                settings.capsule_position = applied_pos;
                if let Ok(db) = app.state::<AppState>().db.lock() {
                    let _ = db.save_settings(&settings);
                }
            }
            if let Some(cap) = app.get_webview_window("capsule") {
                let _ = cap.show();
            }

            // Register configured global shortcuts (recording any conflicts without crashing).
            let _ = register_global_shortcuts(app.handle(), &settings.shortcuts);

            // Build system tray.
            setup_tray(app.handle())?;

            // Start adaptive low-frequency background ticker.
            ticker::spawn_background_ticker(app.handle().clone());

            Ok(())
        })
        .on_window_event(|window, event| match (window.label(), event) {
            ("manager", WindowEvent::CloseRequested { api, .. }) => {
                // Closing manager window hides it so the desktop capsule continues running.
                api.prevent_close();
                let _ = window.hide();
            }
            ("capsule", WindowEvent::CloseRequested { api, .. }) => {
                api.prevent_close();
                let state = window.app_handle().state::<AppState>();
                state.capsule_hidden_by_user.store(true, Ordering::SeqCst);
                let _ = window.hide();
            }
            ("popup", WindowEvent::CloseRequested { api, .. }) => {
                api.prevent_close();
                let _ = window.hide();
            }
            ("popup", WindowEvent::Focused(false)) => {
                let app = window.app_handle();
                let state = app.state::<AppState>();
                // Never auto-close while the user is actively editing or within 250ms of opening.
                let now_ms = Utc::now().timestamp_millis();
                let opened_ms = state.popup_last_shown_ms.load(Ordering::SeqCst);
                if state.popup_editing_guard.load(Ordering::SeqCst) || now_ms - opened_ms < 250 {
                    return;
                }
                let _ = window.hide();
            }
            _ => {}
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_snapshot,
            commands::dismiss_reminder,
            commands::dismiss_settlement_notice,
            commands::parse_quick_input,
            commands::list_tasks,
            commands::create_task,
            commands::update_task,
            commands::reorder_tasks,
            commands::complete_task,
            commands::delete_task,
            commands::restore_task,
            commands::purge_task,
            commands::start_task,
            commands::pause_active_timer,
            commands::create_category,
            commands::update_category,
            commands::delete_category,
            commands::create_ai_task,
            commands::update_ai_task,
            commands::delete_ai_task,
            commands::activate_enough_for_today,
            commands::undo_enough_for_today,
            commands::get_ledger_report,
            commands::create_manual_time_entry,
            commands::update_time_entry,
            commands::delete_time_entry,
            commands::list_plan_changes,
            commands::list_app_usage_entries,
            commands::clear_app_usage,
            commands::save_settings,
            commands::get_shortcut_conflicts,
            commands::get_autostart_status,
            commands::set_popup_editing_guard,
            commands::toggle_popup,
            commands::hide_popup,
            commands::open_manager,
            commands::toggle_capsule_collapsed,
            commands::capsule_drag_move,
            commands::capsule_get_outer_position,
            commands::capsule_snap_edge,
            commands::show_capsule,
            commands::export_json_file,
            commands::export_markdown_file,
            commands::import_json_file,
            commands::list_backups,
            commands::create_manual_backup,
            commands::restore_sqlite_backup,
            commands::get_pet_status,
            commands::get_data_paths,
            commands::set_task_today_focus,
            commands::list_subtasks,
            commands::create_inbox_item,
            commands::list_inbox_items,
            commands::update_inbox_status,
            commands::convert_inbox_to_task,
            commands::delete_inbox_item,
            commands::get_recover_thought,
            commands::get_daily_checkin,
            commands::dismiss_daily_checkin,
            commands::import_real_seed_tasks,
            commands::set_popup_group_expanded,
            commands::open_popup_section,
        ])
        .run(tauri::generate_context!())
        .expect("error while running LittleTick desktop application");
}
