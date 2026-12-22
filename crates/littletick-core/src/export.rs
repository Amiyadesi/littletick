use chrono::Local;
use rusqlite::params;
use std::collections::HashMap;
use std::path::Path;

use crate::db::Database;
use crate::error::{LittleTickError, Result};
use crate::models::{
    AiTaskStatus, AppSettings, AppUsageEntry, BackupBundle, ExecutionType, PlanSource, Priority,
    TaskFilter, TaskStatus,
};

pub const BACKUP_FORMAT_VERSION: u32 = 2;

impl Database {
    pub fn export_bundle(&self) -> Result<BackupBundle> {
        let settings = self.get_settings()?;
        let categories = self.categories()?;
        let tasks = self.list_tasks(&TaskFilter {
            include_archived: true,
            include_deleted: true,
            ..Default::default()
        })?;
        let time_entries = self.list_all_time_entries()?;
        let ai_tasks = self.list_ai_tasks(true)?;
        let plan_changes = self.list_plan_changes(1000)?;
        let app_usage = self.list_all_app_usage()?;
        let inbox_items = self.list_inbox_items(true)?;
        let task_switches = self.list_task_switches(200)?;

        Ok(BackupBundle {
            format_version: BACKUP_FORMAT_VERSION,
            exported_at: chrono::Utc::now().to_rfc3339(),
            settings,
            categories,
            tasks,
            time_entries,
            ai_tasks,
            plan_changes,
            app_usage,
            inbox_items,
            task_switches,
        })
    }

    pub fn export_json_to_file(&self, path: &Path) -> Result<()> {
        let bundle = self.export_bundle()?;
        let json = serde_json::to_string_pretty(&bundle)?;
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, json)?;
        std::fs::rename(&tmp, path)?;
        Ok(())
    }

    /// Validates and atomically replaces all database records from a JSON backup bundle (v1 or v2).
    pub fn import_bundle(&mut self, bundle: &BackupBundle) -> Result<()> {
        if bundle.format_version == 0 || bundle.format_version > BACKUP_FORMAT_VERSION {
            return Err(LittleTickError::InvalidInput(format!(
                "不支持的备份格式版本: {}",
                bundle.format_version
            )));
        }
        if bundle.categories.is_empty() {
            return Err(LittleTickError::InvalidInput(
                "备份文件缺少分类定义，已拒绝覆盖当前数据".to_string(),
            ));
        }

        if let Some(db_path) = &self.path {
            let dir = crate::db::default_backup_dir(db_path);
            let ts = Local::now().format("%Y%m%d-%H%M%S").to_string();
            let _ = self.create_sqlite_backup(&dir.join(format!("pre-import-{ts}.db")));
        }

        let tx = self.conn.transaction()?;
        tx.execute("DELETE FROM task_switches", [])?;
        tx.execute("DELETE FROM inbox_items", [])?;
        tx.execute("DELETE FROM app_usage", [])?;
        tx.execute("DELETE FROM plan_changes", [])?;
        tx.execute("DELETE FROM ai_tasks", [])?;
        tx.execute("DELETE FROM time_entries", [])?;
        tx.execute("DELETE FROM tasks", [])?;
        tx.execute("DELETE FROM categories", [])?;

        for c in &bundle.categories {
            tx.execute(
                "INSERT INTO categories(id, name, color, is_default, sort_order) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![c.id, c.name, c.color, c.is_default as i64, c.sort_order],
            )?;
        }

        // Insert tasks without FK violation on parent_task_id / recurrence_source_id first.
        for t in &bundle.tasks {
            let rel_json = serde_json::to_string(&t.related_task_ids)?;
            tx.execute(
                "INSERT INTO tasks(
                    id, title, description, category_id, priority, status, plan_source,
                    execution_type, planned_date, due_at, estimated_minutes, estimated_minutes_max,
                    actual_seconds, reminder_muted, created_at, updated_at, completed_at, deleted_at,
                    sort_order, task_type, scheduled_start, scheduled_end, deadline, expires_at,
                    review_at, recurrence_rule, parent_task_id, deferred_until, is_deferred,
                    completion_policy, is_today_focus, focus_date, seed_key, related_task_ids,
                    recurrence_source_id, recurrence_instance_date
                ) VALUES (
                    ?1, ?2, ?3, ?4, ?5, ?6, ?7,
                    ?8, ?9, ?10, ?11, ?12,
                    ?13, ?14, ?15, ?16, ?17, ?18,
                    ?19, ?20, ?21, ?22, ?23, ?24,
                    ?25, ?26, NULL, ?27, ?28,
                    ?29, ?30, ?31, ?32, ?33,
                    NULL, ?34
                )",
                params![
                    t.id,
                    t.title,
                    t.description,
                    t.category_id,
                    t.priority.as_str(),
                    t.status.as_str(),
                    t.plan_source.as_str(),
                    t.execution_type.as_str(),
                    t.planned_date,
                    t.due_at,
                    t.estimated_minutes,
                    t.estimated_minutes_max,
                    t.actual_seconds.max(0),
                    t.reminder_muted as i64,
                    t.created_at,
                    t.updated_at,
                    t.completed_at,
                    t.deleted_at,
                    t.sort_order,
                    t.task_type.as_str(),
                    t.scheduled_start,
                    t.scheduled_end,
                    t.deadline,
                    t.expires_at,
                    t.review_at,
                    t.recurrence_rule,
                    t.deferred_until,
                    t.is_deferred as i64,
                    t.completion_policy,
                    t.is_today_focus as i64,
                    t.focus_date,
                    t.seed_key,
                    rel_json,
                    t.recurrence_instance_date
                ],
            )?;
        }

        // Second pass to restore parent_task_id and recurrence_source_id references.
        for t in &bundle.tasks {
            if t.parent_task_id.is_some() || t.recurrence_source_id.is_some() {
                tx.execute(
                    "UPDATE tasks SET parent_task_id = ?1, recurrence_source_id = ?2 WHERE id = ?3",
                    params![t.parent_task_id, t.recurrence_source_id, t.id],
                )?;
            }
        }

        for e in &bundle.time_entries {
            tx.execute(
                "INSERT INTO time_entries(
                    id, task_id, task_title, category_id, plan_source, started_at, ended_at,
                    last_heartbeat_at, duration_seconds, is_manual, note
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                params![
                    e.id,
                    e.task_id,
                    e.task_title,
                    e.category_id,
                    e.plan_source.as_str(),
                    e.started_at,
                    e.ended_at,
                    e.last_heartbeat_at,
                    e.duration_seconds.max(0),
                    e.is_manual as i64,
                    e.note
                ],
            )?;
        }

        for a in &bundle.ai_tasks {
            tx.execute(
                "INSERT INTO ai_tasks(
                    id, task_id, title, agent_name, project_name, status, started_at,
                    completed_at, updated_at, project_path, result_note, result_url, created_at
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
                params![
                    a.id,
                    a.task_id,
                    a.title,
                    a.agent_name,
                    a.project_name,
                    a.status.as_str(),
                    a.started_at,
                    a.completed_at,
                    a.updated_at,
                    a.project_path,
                    a.result_note,
                    a.result_url,
                    a.created_at
                ],
            )?;
        }

        for i in &bundle.inbox_items {
            tx.execute(
                "INSERT INTO inbox_items(id, content, notes, status, converted_task_id, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    i.id,
                    i.content,
                    i.notes,
                    i.status.as_str(),
                    i.converted_task_id,
                    i.created_at,
                    i.updated_at
                ],
            )?;
        }

        for sw in &bundle.task_switches {
            tx.execute(
                "INSERT INTO task_switches(id, from_task_id, from_task_title, to_task_id, to_task_title, switched_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    sw.id,
                    sw.from_task_id,
                    sw.from_task_title,
                    sw.to_task_id,
                    sw.to_task_title,
                    sw.switched_at
                ],
            )?;
        }

        for p in &bundle.plan_changes {
            tx.execute(
                "INSERT INTO plan_changes(id, entity_type, entity_id, change_type, summary, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![p.id, p.entity_type, p.entity_id, p.change_type, p.summary, p.created_at],
            )?;
        }

        for u in &bundle.app_usage {
            tx.execute(
                "INSERT INTO app_usage(id, app_name, started_at, ended_at, duration_seconds)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![u.id, u.app_name, u.started_at, u.ended_at, u.duration_seconds.max(0)],
            )?;
        }

        let settings_json = serde_json::to_string(&sanitize_settings(&bundle.settings))?;
        let now = chrono::Utc::now().to_rfc3339();
        tx.execute(
            "INSERT INTO app_meta(key, value, updated_at) VALUES ('settings', ?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
            params![settings_json, now],
        )?;

        tx.commit()?;
        Ok(())
    }

    pub fn import_json_from_file(&mut self, path: &Path) -> Result<()> {
        let raw = std::fs::read_to_string(path)?;
        let bundle: BackupBundle = serde_json::from_str(&raw)?;
        self.import_bundle(&bundle)
    }

    pub fn export_markdown(&self) -> Result<String> {
        let bundle = self.export_bundle()?;
        let cat_map: HashMap<&str, &str> = bundle
            .categories
            .iter()
            .map(|c| (c.id.as_str(), c.name.as_str()))
            .collect();

        let today = Local::now().format("%Y-%m-%d").to_string();
        let mut out = String::new();
        out.push_str("# LittleTick · 小小待办导出\n\n");
        out.push_str(&format!("- 导出时间：{}\n", bundle.exported_at));
        out.push_str(&format!("- 导出日期：{today}\n\n"));

        out.push_str("## 任务清单\n\n");
        for t in bundle.tasks.iter().filter(|t| t.deleted_at.is_none()) {
            let check = if t.status == TaskStatus::Completed {
                "x"
            } else {
                " "
            };
            let cat = cat_map.get(t.category_id.as_str()).copied().unwrap_or("未分类");
            let source = match t.plan_source {
                PlanSource::Planned => "原定计划",
                PlanSource::AdHoc => "临时插入",
            };
            let exec = match t.execution_type {
                ExecutionType::Human => "自己",
                ExecutionType::Ai => "AI",
            };
            let prio = match t.priority {
                Priority::High => "高",
                Priority::Medium => "中",
                Priority::Low => "低",
            };
            let mins = t.actual_seconds / 60;
            let est = match (t.estimated_minutes, t.estimated_minutes_max) {
                (Some(lo), Some(hi)) => format!(" / 预计 {lo}-{hi} 分钟"),
                (Some(lo), None) => format!(" / 预计 {lo} 分钟"),
                _ => String::new(),
            };
            let date = t.planned_date.as_deref().unwrap_or("任务池");
            let deferred = if t.is_deferred { " · 已暂缓" } else { "" };
            out.push_str(&format!(
                "- [{check}] **{}** (`{}` · {cat} · {:?} · {source} · {exec} · 优先级:{prio}{deferred} · 已投入 {mins} 分钟{est})\n",
                t.title, date, t.task_type
            ));
            if !t.description.trim().is_empty() {
                out.push_str(&format!(
                    "  > {}\n",
                    t.description.trim().replace('\n', "\n  > ")
                ));
            }
        }

        out.push_str("\n## 临时想法收件箱（Inbox）\n\n");
        if bundle.inbox_items.is_empty() {
            out.push_str("_暂无想法_\n");
        } else {
            for item in &bundle.inbox_items {
                out.push_str(&format!("- [{}] {}\n", item.status.as_str(), item.content));
            }
        }

        out.push_str("\n## AI 后台任务\n\n");
        if bundle.ai_tasks.is_empty() {
            out.push_str("_暂无 AI 后台任务_\n");
        } else {
            out.push_str("| 任务 | 代理 | 项目 | 状态 | 更新时间 | 备注 |\n");
            out.push_str("| --- | --- | --- | --- | --- | --- |\n");
            for a in &bundle.ai_tasks {
                let status = match a.status {
                    AiTaskStatus::Queued => "排队中",
                    AiTaskStatus::Running => "执行中",
                    AiTaskStatus::WaitingConfirm => "等待确认",
                    AiTaskStatus::Completed => "已完成",
                    AiTaskStatus::Failed => "失败",
                };
                out.push_str(&format!(
                    "| {} | {} | {} | {status} | {} | {} |\n",
                    a.title.replace('|', "\\|"),
                    a.agent_name.replace('|', "\\|"),
                    a.project_name.replace('|', "\\|"),
                    a.updated_at,
                    a.result_note.as_deref().unwrap_or("").replace('|', "\\|")
                ));
            }
        }

        out.push_str("\n## 专注时间记录\n\n");
        if bundle.time_entries.is_empty() {
            out.push_str("_暂无计时记录_\n");
        } else {
            out.push_str("| 任务 | 来源 | 开始 | 结束 | 时长(分) | 手动 | 备注 |\n");
            out.push_str("| --- | --- | --- | --- | --- | --- | --- |\n");
            for e in &bundle.time_entries {
                let src = match e.plan_source {
                    PlanSource::Planned => "原定",
                    PlanSource::AdHoc => "临时",
                };
                out.push_str(&format!(
                    "| {} | {src} | {} | {} | {:.1} | {} | {} |\n",
                    e.task_title.replace('|', "\\|"),
                    e.started_at,
                    e.ended_at.as_deref().unwrap_or("进行中"),
                    e.duration_seconds as f64 / 60.0,
                    if e.is_manual { "是" } else { "否" },
                    e.note.replace('|', "\\|")
                ));
            }
        }

        out.push_str("\n## 计划变化历史（最近 50 条）\n\n");
        for p in bundle.plan_changes.iter().take(50) {
            out.push_str(&format!(
                "- `{}` [{}] {}\n",
                p.created_at, p.change_type, p.summary
            ));
        }

        Ok(out)
    }

    pub fn export_markdown_to_file(&self, path: &Path) -> Result<()> {
        let md = self.export_markdown()?;
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let tmp = path.with_extension("md.tmp");
        std::fs::write(&tmp, md)?;
        std::fs::rename(&tmp, path)?;
        Ok(())
    }

    fn list_all_app_usage(&self) -> Result<Vec<AppUsageEntry>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, app_name, started_at, ended_at, duration_seconds FROM app_usage ORDER BY started_at DESC",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(AppUsageEntry {
                id: r.get(0)?,
                app_name: r.get(1)?,
                started_at: r.get(2)?,
                ended_at: r.get(3)?,
                duration_seconds: r.get(4)?,
            })
        })?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(Into::into)
    }
}

pub fn sanitize_settings(s: &AppSettings) -> AppSettings {
    let mut out = s.clone();
    out.capsule_opacity = out.capsule_opacity.clamp(0.45, 1.0);
    out.capsule_position.y_ratio = out.capsule_position.y_ratio.clamp(0.0, 1.0);
    out.reminders.interval_minutes = out.reminders.interval_minutes.max(30);
    out.reminders.cooldown_minutes = out.reminders.cooldown_minutes.max(10);
    out.budget.daily_minutes = out.budget.daily_minutes.clamp(0, 1440);
    out.today_focus_limit = out.today_focus_limit.clamp(1, 10);
    if out.budget.mode != "duration" && out.budget.mode != "end_time" {
        out.budget.mode = "duration".to_string();
    }
    if chrono::NaiveTime::parse_from_str(&out.budget.work_end_time, "%H:%M").is_err() {
        out.budget.work_end_time = "22:00".to_string();
    }
    out
}
