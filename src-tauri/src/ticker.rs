use std::sync::atomic::Ordering;
use std::thread;
use std::time::{Duration, Instant};

use chrono::Utc;
use littletick_core::{i18n::Locale, ReminderEvalInput, ReminderKind};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_notification::NotificationExt;

use crate::platform;
use crate::AppState;

/// Starts the single low-frequency adaptive background loop.
/// Avoids busy polling: sleeps 5s when tracking/fullscreen-check/active task is running,
/// and 15s when completely idle.
pub fn spawn_background_ticker(app: AppHandle) {
    thread::Builder::new()
        .name("littletick-ticker".to_string())
        .spawn(move || {
            let mut last_mono = Instant::now();
            let mut last_wall = Utc::now();

            loop {
                let (has_active_task, fullscreen_opt, usage_enabled, hide_in_fullscreen) = {
                    let state = app.state::<AppState>();
                    let Ok(db) = state.db.lock() else {
                        thread::sleep(Duration::from_secs(10));
                        continue;
                    };
                    let settings = db.get_settings().unwrap_or_default();
                    let active = db.get_active_timer(Utc::now()).ok().flatten().is_some();
                    let own_hwnds = if settings.capsule_hide_in_fullscreen
                        || settings.reminders.suppress_in_fullscreen
                    {
                        crate::windows::collect_own_hwnds(&app)
                    } else {
                        Vec::new()
                    };
                    let fs = if settings.capsule_hide_in_fullscreen
                        || settings.reminders.suppress_in_fullscreen
                    {
                        platform::is_fullscreen_app_active(&own_hwnds)
                    } else {
                        false
                    };
                    (
                        active,
                        fs,
                        settings.app_usage_tracking_enabled,
                        settings.capsule_hide_in_fullscreen,
                    )
                };

                let sleep_secs = if has_active_task || usage_enabled || hide_in_fullscreen {
                    5
                } else {
                    15
                };
                thread::sleep(Duration::from_secs(sleep_secs));

                let now_mono = Instant::now();
                let now_wall = Utc::now();
                let mono_delta = now_mono.duration_since(last_mono).as_secs() as i64;
                let wall_delta = (now_wall - last_wall).num_seconds();
                last_mono = now_mono;
                last_wall = now_wall;

                let state = app.state::<AppState>();
                let mut should_emit = false;

                // 1. Sleep/hibernate detection: wall clock jumped far ahead of monotonic tick.
                let suspected_sleep = wall_delta > mono_delta + 120;
                if suspected_sleep {
                    if let Ok(mut db) = state.db.lock() {
                        if let Ok(Some(notice)) =
                            db.heartbeat_or_settle_active_timer(now_wall, 120, "sleep_gap")
                        {
                            if let Ok(mut slot) = state.last_settlement_notice.lock() {
                                *slot = Some(notice);
                            }
                        }
                        let _ = db.materialize_recurring_tasks(chrono::Local::now().date_naive());
                        should_emit = true;
                    }
                } else if has_active_task {
                    if let Ok(mut db) = state.db.lock() {
                        if let Ok(Some(notice)) =
                            db.heartbeat_or_settle_active_timer(now_wall, 180, "sleep_gap")
                        {
                            if let Ok(mut slot) = state.last_settlement_notice.lock() {
                                *slot = Some(notice);
                            }
                            should_emit = true;
                        }
                    }
                }

                // 2. Fullscreen capsule auto-hide (never steals focus when restoring).
                if let Some(capsule) = app.get_webview_window("capsule") {
                    let user_hidden = state.capsule_hidden_by_user.load(Ordering::SeqCst);
                    let was_fs_hidden = state.capsule_hidden_by_fullscreen.load(Ordering::SeqCst);
                    if hide_in_fullscreen && fullscreen_opt && !user_hidden {
                        if !was_fs_hidden {
                            state
                                .capsule_hidden_by_fullscreen
                                .store(true, Ordering::SeqCst);
                            let _ = capsule.hide();
                        }
                    } else if was_fs_hidden && !user_hidden {
                        state
                            .capsule_hidden_by_fullscreen
                            .store(false, Ordering::SeqCst);
                        let _ = capsule.show();
                    }
                }

                // 3. Optional foreground app usage tracking (default OFF, exe name only).
                if usage_enabled {
                    let current_app = platform::foreground_app_name();
                    if let Ok(mut buf) = state.app_usage_buffer.lock() {
                        match (&*buf, current_app) {
                            (Some((prev_name, started)), Some(curr)) if prev_name == &curr => {
                                // Flush segments every 60s so data is safe without rapid writes.
                                if (now_wall - *started).num_seconds() >= 60 {
                                    if let Ok(db) = state.db.lock() {
                                        let _ = db.record_app_usage(prev_name, *started, now_wall);
                                    }
                                    *buf = Some((curr, now_wall));
                                }
                            }
                            (Some((prev_name, started)), next_opt) => {
                                if let Ok(db) = state.db.lock() {
                                    let _ = db.record_app_usage(prev_name, *started, now_wall);
                                }
                                *buf = next_opt.map(|n| (n, now_wall));
                            }
                            (None, Some(curr)) => {
                                *buf = Some((curr, now_wall));
                            }
                            (None, None) => {}
                        }
                    }
                } else if let Ok(mut buf) = state.app_usage_buffer.lock() {
                    if let Some((prev_name, started)) = buf.take() {
                        if let Ok(db) = state.db.lock() {
                            let _ = db.record_app_usage(&prev_name, started, now_wall);
                        }
                    }
                }

                // 4. Detect external CLI SQLite writes via PRAGMA data_version.
                if let Ok(db) = state.db.lock() {
                    if let Ok(dv) = db.data_version() {
                        let prev = state.last_data_version.swap(dv, Ordering::SeqCst);
                        if prev != 0 && prev != dv {
                            should_emit = true;
                        }
                    }
                }

                // 5. Evaluate Adaptive Reminder engine (minimum 30m normal interval + cooldowns).
                let maybe_reminder = {
                    let Ok(db) = state.db.lock() else {
                        continue;
                    };
                    let Ok(snapshot) = db.build_snapshot(now_wall, None, None) else {
                        continue;
                    };
                    let Ok(mut rstate) = state.reminder_state.lock() else {
                        continue;
                    };
                    // Refresh interaction timestamp when user is actively interacting with OS?
                    // Only app interactions mark_interaction(), so idle check notices unattended plans.
                    let _ = platform::system_idle_seconds();
                    let ev = rstate.evaluate(ReminderEvalInput {
                        now_utc: now_wall,
                        today_date: &snapshot.today_date,
                        locale: Locale::from_code(&snapshot.settings.locale),
                        settings: &snapshot.settings.reminders,
                        rest_state: &snapshot.rest_state,
                        is_fullscreen: fullscreen_opt,
                        active_timer: snapshot.active_timer.as_ref(),
                        today_tasks: &snapshot.today_tasks,
                        attention_tasks: &snapshot.attention_tasks,
                        ai_tasks: &snapshot.ai_tasks,
                        budget: &snapshot.budget,
                    });
                    if ev.is_some() {
                        let _ = db.save_reminder_state(&rstate);
                    }
                    ev
                };

                if let Some(msg) = maybe_reminder {
                    if let Ok(mut slot) = state.active_reminder.lock() {
                        *slot = Some(msg.clone());
                    }
                    // Send OS notification only for due tasks (urgent) to stay quiet and non-intrusive.
                    if msg.kind == ReminderKind::TaskDue {
                        let _ = app
                            .notification()
                            .builder()
                            .title("LittleTick")
                            .body(&msg.message)
                            .show();
                    }
                    let _ = app.emit("littletick://reminder", &msg);
                    should_emit = true;
                }

                if should_emit {
                    let _ = app.emit("littletick://snapshot-changed", ());
                }
            }
        })
        .expect("failed to spawn LittleTick background ticker thread");
}
