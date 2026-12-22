use std::collections::HashMap;

use chrono::{DateTime, Duration, Local, NaiveDate, TimeZone, Utc};
use rusqlite::{params, OptionalExtension, Row};
use uuid::Uuid;

use crate::budget::compute_daily_budget;
use crate::db::Database;
use crate::error::{LittleTickError, Result};
use crate::export::sanitize_settings;
use crate::lifecycle::{compute_time_state, recurrence_matches_date};
use crate::models::{
    ActiveTimerSnapshot, AiTask, AiTaskStatus, AppSettings, AppSnapshot, AppUsageEntry,
    AppUsageSummary, Category, CategoryTimeStat, CreateAiTaskInput, CreateManualTimeEntryInput,
    CreateTaskInput, DailyCheckinView, DailyTimePoint, ExecutionType, InboxItem, InboxStatus,
    LedgerReport, PlanChange, PlanSource, Priority, RecoverThoughtView, ReminderMessage, RestState,
    SnapshotSettlementNotice, Task, TaskFilter, TaskStatus, TaskSwitchRecord, TaskType, TimeEntry,
    TimeState, UpdateAiTaskInput, UpdateTaskInput, UpdateTimeEntryInput,
};
use crate::reminder::ReminderRuntimeState;

pub const TASK_SELECT_COLS: &str = "id, title, description, category_id, priority, status, plan_source,
    execution_type, planned_date, due_at, estimated_minutes, estimated_minutes_max,
    actual_seconds, reminder_muted, created_at, updated_at, completed_at, deleted_at,
    sort_order, task_type, scheduled_start, scheduled_end, deadline, expires_at,
    review_at, recurrence_rule, parent_task_id, deferred_until, is_deferred,
    completion_policy, is_today_focus, focus_date, seed_key, related_task_ids,
    recurrence_source_id, recurrence_instance_date";

pub fn today_local_str() -> String {
    Local::now().format("%Y-%m-%d").to_string()
}

fn map_task(row: &Row<'_>) -> rusqlite::Result<Task> {
    let related_raw: String = row.get::<_, Option<String>>(33)?.unwrap_or_else(|| "[]".to_string());
    let related_task_ids: Vec<String> = serde_json::from_str(&related_raw).unwrap_or_default();
    Ok(Task {
        id: row.get(0)?,
        title: row.get(1)?,
        description: row.get(2)?,
        category_id: row.get(3)?,
        priority: Priority::from_db(&row.get::<_, String>(4)?),
        status: TaskStatus::from_db(&row.get::<_, String>(5)?),
        plan_source: PlanSource::from_db(&row.get::<_, String>(6)?),
        execution_type: ExecutionType::from_db(&row.get::<_, String>(7)?),
        planned_date: row.get(8)?,
        due_at: row.get(9)?,
        estimated_minutes: row.get(10)?,
        estimated_minutes_max: row.get(11)?,
        actual_seconds: row.get(12)?,
        reminder_muted: row.get::<_, i64>(13)? != 0,
        created_at: row.get(14)?,
        updated_at: row.get(15)?,
        completed_at: row.get(16)?,
        deleted_at: row.get(17)?,
        sort_order: row.get(18)?,
        task_type: TaskType::from_db(&row.get::<_, String>(19)?),
        scheduled_start: row.get(20)?,
        scheduled_end: row.get(21)?,
        deadline: row.get(22)?,
        expires_at: row.get(23)?,
        review_at: row.get(24)?,
        recurrence_rule: row.get(25)?,
        parent_task_id: row.get(26)?,
        deferred_until: row.get(27)?,
        is_deferred: row.get::<_, i64>(28)? != 0,
        completion_policy: row
            .get::<_, Option<String>>(29)?
            .unwrap_or_else(|| "manual".to_string()),
        is_today_focus: row.get::<_, i64>(30)? != 0,
        focus_date: row.get(31)?,
        seed_key: row.get(32)?,
        related_task_ids,
        recurrence_source_id: row.get(34)?,
        recurrence_instance_date: row.get(35)?,
        time_state: TimeState::NotStarted,
    })
}

fn attach_time_state(mut task: Task, now_utc: DateTime<Utc>, today_local: NaiveDate) -> Task {
    task.time_state = compute_time_state(&task, now_utc, today_local);
    task
}

fn map_time_entry(row: &Row<'_>) -> rusqlite::Result<TimeEntry> {
    Ok(TimeEntry {
        id: row.get(0)?,
        task_id: row.get(1)?,
        task_title: row.get(2)?,
        category_id: row.get(3)?,
        plan_source: PlanSource::from_db(&row.get::<_, String>(4)?),
        started_at: row.get(5)?,
        ended_at: row.get(6)?,
        last_heartbeat_at: row.get(7)?,
        duration_seconds: row.get(8)?,
        is_manual: row.get::<_, i64>(9)? != 0,
        note: row.get(10)?,
    })
}

fn map_ai_task(row: &Row<'_>) -> rusqlite::Result<AiTask> {
    Ok(AiTask {
        id: row.get(0)?,
        task_id: row.get(1)?,
        title: row.get(2)?,
        agent_name: row.get(3)?,
        project_name: row.get(4)?,
        status: AiTaskStatus::from_db(&row.get::<_, String>(5)?),
        started_at: row.get(6)?,
        completed_at: row.get(7)?,
        updated_at: row.get(8)?,
        project_path: row.get(9)?,
        result_note: row.get(10)?,
        result_url: row.get(11)?,
        created_at: row.get(12)?,
    })
}

fn map_inbox(row: &Row<'_>) -> rusqlite::Result<InboxItem> {
    Ok(InboxItem {
        id: row.get(0)?,
        content: row.get(1)?,
        notes: row.get(2)?,
        status: InboxStatus::from_db(&row.get::<_, String>(3)?),
        converted_task_id: row.get(4)?,
        created_at: row.get(5)?,
        updated_at: row.get(6)?,
    })
}

fn parse_rfc3339_utc(s: &str) -> Result<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(s)
        .map(|d| d.with_timezone(&Utc))
        .map_err(|e| LittleTickError::InvalidInput(format!("时间格式无效 ({s}): {e}")))
}

fn validate_date_str(s: &str) -> Result<()> {
    NaiveDate::parse_from_str(s, "%Y-%m-%d")
        .map(|_| ())
        .map_err(|_| LittleTickError::InvalidInput(format!("日期格式应为 YYYY-MM-DD: {s}")))
}

impl Database {
    pub fn get_settings(&self) -> Result<AppSettings> {
        let s: Option<AppSettings> = self.get_meta_json("settings")?;
        Ok(sanitize_settings(&s.unwrap_or_default()))
    }

    pub fn save_settings(&self, settings: &AppSettings) -> Result<AppSettings> {
        let clean = sanitize_settings(settings);
        self.set_meta_json("settings", &clean)?;
        Ok(clean)
    }

    pub fn get_rest_state(&self) -> Result<RestState> {
        let r: Option<RestState> = self.get_meta_json("rest_state")?;
        let mut state = r.unwrap_or(RestState {
            active: false,
            date: None,
            activated_at: None,
            paused_task_id: None,
            previous_reminder_paused_until: None,
        });
        let today = today_local_str();
        if state.active && state.date.as_deref() != Some(today.as_str()) {
            state.active = false;
            state.paused_task_id = None;
            state.previous_reminder_paused_until = None;
            self.set_meta_json("rest_state", &state)?;
        }
        Ok(state)
    }

    pub fn get_reminder_state(&self) -> Result<ReminderRuntimeState> {
        Ok(self.get_meta_json("reminder_state")?.unwrap_or_default())
    }

    pub fn save_reminder_state(&self, state: &ReminderRuntimeState) -> Result<()> {
        self.set_meta_json("reminder_state", state)
    }

    pub fn log_plan_change(
        &self,
        entity_type: &str,
        entity_id: &str,
        change_type: &str,
        summary: &str,
    ) -> Result<()> {
        self.conn.execute(
            "INSERT INTO plan_changes(id, entity_type, entity_id, change_type, summary, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                Uuid::new_v4().to_string(),
                entity_type,
                entity_id,
                change_type,
                summary,
                Utc::now().to_rfc3339()
            ],
        )?;
        Ok(())
    }

    pub fn list_plan_changes(&self, limit: usize) -> Result<Vec<PlanChange>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, entity_type, entity_id, change_type, summary, created_at
             FROM plan_changes ORDER BY created_at DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map([limit as i64], |r| {
            Ok(PlanChange {
                id: r.get(0)?,
                entity_type: r.get(1)?,
                entity_id: r.get(2)?,
                change_type: r.get(3)?,
                summary: r.get(4)?,
                created_at: r.get(5)?,
            })
        })?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(Into::into)
    }

    // ---------------- Categories ----------------

    pub fn create_category(&self, name: &str, color: &str) -> Result<Category> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err(LittleTickError::InvalidInput("分类名称不能为空".into()));
        }
        let clean_color = if color.trim().starts_with('#') && color.trim().len() >= 4 {
            color.trim().to_string()
        } else {
            "#A78BFA".to_string()
        };
        let max_sort: i64 =
            self.conn
                .query_row("SELECT COALESCE(MAX(sort_order), 0) FROM categories", [], |r| {
                    r.get(0)
                })?;
        let cat = Category {
            id: format!("cat_{}", Uuid::new_v4().simple()),
            name: trimmed.to_string(),
            color: clean_color,
            is_default: false,
            sort_order: max_sort + 10,
        };
        self.conn.execute(
            "INSERT INTO categories(id, name, color, is_default, sort_order) VALUES (?1, ?2, ?3, 0, ?4)",
            params![cat.id, cat.name, cat.color, cat.sort_order],
        )?;
        Ok(cat)
    }

    pub fn update_category(&self, id: &str, name: &str, color: &str) -> Result<Category> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err(LittleTickError::InvalidInput("分类名称不能为空".into()));
        }
        let changed = self.conn.execute(
            "UPDATE categories SET name = ?1, color = ?2 WHERE id = ?3",
            params![trimmed, color.trim(), id],
        )?;
        if changed == 0 {
            return Err(LittleTickError::NotFound(format!("分类 {id}")));
        }
        self.categories()?
            .into_iter()
            .find(|c| c.id == id)
            .ok_or_else(|| LittleTickError::NotFound(format!("分类 {id}")))
    }

    pub fn delete_category(&self, id: &str, reassign_to: Option<&str>) -> Result<()> {
        let is_default: Option<i64> = self
            .conn
            .query_row(
                "SELECT is_default FROM categories WHERE id = ?1",
                [id],
                |r| r.get(0),
            )
            .optional()?;
        let Some(def) = is_default else {
            return Err(LittleTickError::NotFound(format!("分类 {id}")));
        };
        if def != 0 {
            return Err(LittleTickError::Conflict("默认分类不支持删除".into()));
        }
        let ref_count: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM tasks WHERE category_id = ?1",
            [id],
            |r| r.get(0),
        )?;
        if ref_count > 0 {
            let target = reassign_to.unwrap_or("cat_daily");
            self.conn.execute(
                "UPDATE tasks SET category_id = ?1 WHERE category_id = ?2",
                params![target, id],
            )?;
        }
        self.conn
            .execute("DELETE FROM categories WHERE id = ?1", [id])?;
        Ok(())
    }

    pub fn resolve_category_id(&self, hint_or_id: Option<&str>) -> Result<String> {
        let cats = self.categories()?;
        if let Some(raw) = hint_or_id.map(str::trim).filter(|s| !s.is_empty()) {
            if let Some(c) = cats
                .iter()
                .find(|c| c.id == raw || c.name.eq_ignore_ascii_case(raw))
            {
                return Ok(c.id.clone());
            }
        }
        cats.iter()
            .find(|c| c.id == "cat_daily")
            .or_else(|| cats.first())
            .map(|c| c.id.clone())
            .ok_or_else(|| LittleTickError::Conflict("系统中没有可用分类".into()))
    }

    // ---------------- Tasks ----------------

    pub fn create_task(&self, input: CreateTaskInput) -> Result<Task> {
        let title = input.title.trim();
        if title.is_empty() {
            return Err(LittleTickError::InvalidInput("任务标题不能为空".into()));
        }
        if let Some(d) = &input.planned_date {
            validate_date_str(d)?;
        }
        let category_id = self.resolve_category_id(input.category_id.as_deref())?;
        let task_type = if input.planned_date.is_some() && input.task_type == TaskType::Task {
            TaskType::DailyPlan
        } else {
            input.task_type
        };
        let status = match input.status {
            Some(s) => s,
            None if input.planned_date.is_some() || input.scheduled_start.is_some() => {
                TaskStatus::Todo
            }
            None => TaskStatus::Unscheduled,
        };
        let now_utc = Utc::now();
        let now = now_utc.to_rfc3339();
        let max_sort: i64 = self.conn.query_row(
            "SELECT COALESCE(MAX(sort_order), 0) FROM tasks WHERE deleted_at IS NULL",
            [],
            |r| r.get(0),
        )?;
        let related_ids = input.related_task_ids.unwrap_or_default();
        let rel_json = serde_json::to_string(&related_ids)?;
        let completion_policy = input
            .completion_policy
            .unwrap_or_else(|| "manual".to_string());
        let id = Uuid::new_v4().to_string();

        self.conn.execute(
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
                0, ?13, ?14, ?14, ?15, NULL,
                ?16, ?17, ?18, ?19, ?20, ?21,
                ?22, ?23, ?24, ?25, ?26,
                ?27, ?28, ?29, NULL, ?30,
                NULL, NULL
            )",
            params![
                id,
                title,
                input.description.trim(),
                category_id,
                input.priority.as_str(),
                status.as_str(),
                input.plan_source.as_str(),
                input.execution_type.as_str(),
                input.planned_date,
                input.due_at,
                input.estimated_minutes.filter(|m| *m > 0),
                input.estimated_minutes_max.filter(|m| *m > 0),
                input.reminder_muted as i64,
                now,
                (status == TaskStatus::Completed).then_some(now.clone()),
                max_sort + 10,
                task_type.as_str(),
                input.scheduled_start,
                input.scheduled_end,
                input.deadline,
                input.expires_at,
                input.review_at,
                input.recurrence_rule,
                input.parent_task_id,
                input.deferred_until,
                input.is_deferred as i64,
                completion_policy,
                input.is_today_focus as i64,
                input.focus_date,
                rel_json
            ],
        )?;

        let src_label = match input.plan_source {
            PlanSource::Planned => "原定计划",
            PlanSource::AdHoc => "临时插入",
        };
        let _ = self.log_plan_change(
            "task",
            &id,
            "created",
            &format!("新建任务（{src_label}）：{title}"),
        );

        self.get_task_at(&id, now_utc, Local::now().date_naive())
    }

    pub fn get_task(&self, id: &str) -> Result<Task> {
        self.get_task_at(id, Utc::now(), Local::now().date_naive())
    }

    pub fn get_task_at(
        &self,
        id: &str,
        now_utc: DateTime<Utc>,
        today_local: NaiveDate,
    ) -> Result<Task> {
        let sql = format!("SELECT {TASK_SELECT_COLS} FROM tasks WHERE id = ?1");
        let task = self
            .conn
            .query_row(&sql, [id], map_task)
            .optional()?
            .ok_or_else(|| LittleTickError::NotFound(format!("任务 {id}")))?;
        Ok(attach_time_state(task, now_utc, today_local))
    }

    pub fn list_tasks(&self, filter: &TaskFilter) -> Result<Vec<Task>> {
        self.list_tasks_at(filter, Utc::now(), Local::now().date_naive())
    }

    pub fn list_tasks_at(
        &self,
        filter: &TaskFilter,
        now_utc: DateTime<Utc>,
        today_local: NaiveDate,
    ) -> Result<Vec<Task>> {
        let mut sql = format!("SELECT {TASK_SELECT_COLS} FROM tasks WHERE 1=1");
        let mut values: Vec<Box<dyn rusqlite::ToSql>> = Vec::new();

        if !filter.include_deleted {
            sql.push_str(" AND deleted_at IS NULL");
        }
        if !filter.include_archived && filter.status != Some(TaskStatus::Archived) {
            sql.push_str(" AND status != 'archived'");
        }
        if filter.top_level_only {
            sql.push_str(" AND parent_task_id IS NULL");
        }
        if let Some(pid) = &filter.parent_task_id {
            sql.push_str(" AND parent_task_id = ?");
            values.push(Box::new(pid.clone()));
        }
        if let Some(date) = &filter.planned_date {
            sql.push_str(" AND planned_date = ?");
            values.push(Box::new(date.clone()));
        }
        if let Some(status) = filter.status {
            sql.push_str(" AND status = ?");
            values.push(Box::new(status.as_str().to_string()));
        }
        if let Some(tt) = filter.task_type {
            sql.push_str(" AND task_type = ?");
            values.push(Box::new(tt.as_str().to_string()));
        }
        if let Some(cat) = &filter.category_id {
            sql.push_str(" AND category_id = ?");
            values.push(Box::new(cat.clone()));
        }
        if let Some(exec) = filter.execution_type {
            sql.push_str(" AND execution_type = ?");
            values.push(Box::new(exec.as_str().to_string()));
        }
        if let Some(src) = filter.plan_source {
            sql.push_str(" AND plan_source = ?");
            values.push(Box::new(src.as_str().to_string()));
        }
        if let Some(q) = filter.query.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            sql.push_str(" AND (title LIKE ? OR description LIKE ?)");
            let pat = format!("%{q}%");
            values.push(Box::new(pat.clone()));
            values.push(Box::new(pat));
        }

        sql.push_str(" ORDER BY CASE status WHEN 'in_progress' THEN 0 WHEN 'paused' THEN 1 WHEN 'todo' THEN 2 WHEN 'waiting' THEN 3 WHEN 'unscheduled' THEN 4 WHEN 'completed' THEN 5 ELSE 6 END, sort_order ASC, created_at ASC");

        let mut stmt = self.conn.prepare(&sql)?;
        let params_refs: Vec<&dyn rusqlite::ToSql> = values.iter().map(|v| v.as_ref()).collect();
        let rows = stmt.query_map(params_refs.as_slice(), map_task)?;
        let items = rows.collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(items
            .into_iter()
            .map(|t| attach_time_state(t, now_utc, today_local))
            .collect())
    }

    pub fn list_today_tasks(&self, today: &str) -> Result<Vec<Task>> {
        self.list_tasks(&TaskFilter {
            planned_date: Some(today.to_string()),
            include_archived: false,
            include_deleted: false,
            ..Default::default()
        })
    }

    pub fn list_subtasks(&self, parent_id: &str) -> Result<Vec<Task>> {
        self.list_tasks(&TaskFilter {
            parent_task_id: Some(parent_id.to_string()),
            include_archived: true,
            include_deleted: false,
            ..Default::default()
        })
    }

    pub fn subtask_counts(&self) -> Result<HashMap<String, (usize, usize)>> {
        let mut stmt = self.conn.prepare(
            "SELECT parent_task_id,
                    SUM(CASE WHEN status = 'completed' THEN 1 ELSE 0 END),
                    COUNT(*)
             FROM tasks
             WHERE deleted_at IS NULL AND parent_task_id IS NOT NULL
             GROUP BY parent_task_id",
        )?;
        let mut map = HashMap::new();
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, i64>(1)? as usize,
                r.get::<_, i64>(2)? as usize,
            ))
        })?;
        for row in rows {
            let (pid, done, total) = row?;
            map.insert(pid, (done, total));
        }
        Ok(map)
    }

    /// Returns unfinished tasks whose `planned_date` is strictly before `today`.
    /// Never auto-moved to tomorrow and never silently dropped.
    pub fn list_carry_over_tasks(&self, today: &str) -> Result<Vec<Task>> {
        self.list_carry_over_tasks_at(today, Utc::now(), Local::now().date_naive())
    }

    pub fn list_carry_over_tasks_at(
        &self,
        today: &str,
        now_utc: DateTime<Utc>,
        today_local: NaiveDate,
    ) -> Result<Vec<Task>> {
        let sql = format!(
            "SELECT {TASK_SELECT_COLS} FROM tasks
             WHERE deleted_at IS NULL
               AND planned_date IS NOT NULL
               AND planned_date < ?1
               AND status IN ('todo', 'in_progress', 'paused', 'waiting')
               AND is_deferred = 0
             ORDER BY planned_date ASC, sort_order ASC"
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map([today], map_task)?;
        let items = rows.collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(items
            .into_iter()
            .map(|t| attach_time_state(t, now_utc, today_local))
            .collect())
    }

    pub fn update_task(&mut self, input: UpdateTaskInput) -> Result<Task> {
        let current = self.get_task(&input.id)?;
        let now = Utc::now();
        let now_str = now.to_rfc3339();

        let title = input
            .title
            .map(|t| t.trim().to_string())
            .unwrap_or_else(|| current.title.clone());
        if title.is_empty() {
            return Err(LittleTickError::InvalidInput("任务标题不能为空".into()));
        }
        let description = input
            .description
            .map(|d| d.trim().to_string())
            .unwrap_or_else(|| current.description.clone());
        let category_id = match input.category_id {
            Some(c) => self.resolve_category_id(Some(&c))?,
            None => current.category_id.clone(),
        };
        let priority = input.priority.unwrap_or(current.priority);
        let plan_source = input.plan_source.unwrap_or(current.plan_source);
        let execution_type = input.execution_type.unwrap_or(current.execution_type);
        let planned_date_updated = input.planned_date.is_some();
        let planned_date = match input.planned_date {
            Some(Some(d)) => {
                validate_date_str(&d)?;
                Some(d)
            }
            Some(None) => None,
            None => current.planned_date.clone(),
        };
        let due_at = input.due_at.unwrap_or_else(|| current.due_at.clone());
        let estimated_minutes = input
            .estimated_minutes
            .unwrap_or(current.estimated_minutes)
            .filter(|m| *m > 0);
        let estimated_minutes_max = input
            .estimated_minutes_max
            .unwrap_or(current.estimated_minutes_max)
            .filter(|m| *m > 0);
        let reminder_muted = input.reminder_muted.unwrap_or(current.reminder_muted);
        let sort_order = input.sort_order.unwrap_or(current.sort_order);
        let task_type = input.task_type.unwrap_or(current.task_type);
        let scheduled_start = input
            .scheduled_start
            .unwrap_or_else(|| current.scheduled_start.clone());
        let scheduled_end = input
            .scheduled_end
            .unwrap_or_else(|| current.scheduled_end.clone());
        let deadline = input.deadline.unwrap_or_else(|| current.deadline.clone());
        let expires_at = input
            .expires_at
            .unwrap_or_else(|| current.expires_at.clone());
        let review_at = input.review_at.unwrap_or_else(|| current.review_at.clone());
        let recurrence_rule = input
            .recurrence_rule
            .unwrap_or_else(|| current.recurrence_rule.clone());
        let parent_task_id = input
            .parent_task_id
            .unwrap_or_else(|| current.parent_task_id.clone());
        if parent_task_id.as_deref() == Some(current.id.as_str()) {
            return Err(LittleTickError::InvalidInput("任务不能作为自己的父任务".into()));
        }
        let deferred_until = input
            .deferred_until
            .unwrap_or_else(|| current.deferred_until.clone());
        let is_deferred = input.is_deferred.unwrap_or(current.is_deferred);
        let completion_policy = input
            .completion_policy
            .unwrap_or_else(|| current.completion_policy.clone());
        let is_today_focus = input.is_today_focus.unwrap_or(current.is_today_focus);
        let focus_date = input
            .focus_date
            .unwrap_or_else(|| current.focus_date.clone());
        let related_task_ids = input
            .related_task_ids
            .unwrap_or_else(|| current.related_task_ids.clone());
        let rel_json = serde_json::to_string(&related_task_ids)?;

        let mut new_status = input.status.unwrap_or(current.status);
        if input.status.is_none() && planned_date_updated {
            if planned_date.is_some() && current.status == TaskStatus::Unscheduled {
                new_status = TaskStatus::Todo;
            } else if planned_date.is_none() && current.status == TaskStatus::Todo {
                new_status = TaskStatus::Unscheduled;
            }
        }

        if current.status == TaskStatus::InProgress && new_status != TaskStatus::InProgress {
            self.close_active_entry_if_task(&current.id, now)?;
        }

        let completed_at = if new_status == TaskStatus::Completed {
            current.completed_at.clone().or_else(|| Some(now_str.clone()))
        } else {
            None
        };

        self.conn.execute(
            "UPDATE tasks SET
                title = ?1, description = ?2, category_id = ?3, priority = ?4,
                status = ?5, plan_source = ?6, execution_type = ?7, planned_date = ?8,
                due_at = ?9, estimated_minutes = ?10, estimated_minutes_max = ?11,
                reminder_muted = ?12, updated_at = ?13, completed_at = ?14, sort_order = ?15,
                task_type = ?16, scheduled_start = ?17, scheduled_end = ?18, deadline = ?19,
                expires_at = ?20, review_at = ?21, recurrence_rule = ?22, parent_task_id = ?23,
                deferred_until = ?24, is_deferred = ?25, completion_policy = ?26,
                is_today_focus = ?27, focus_date = ?28, related_task_ids = ?29
             WHERE id = ?30",
            params![
                title,
                description,
                category_id,
                priority.as_str(),
                new_status.as_str(),
                plan_source.as_str(),
                execution_type.as_str(),
                planned_date,
                due_at,
                estimated_minutes,
                estimated_minutes_max,
                reminder_muted as i64,
                now_str,
                completed_at,
                sort_order,
                task_type.as_str(),
                scheduled_start,
                scheduled_end,
                deadline,
                expires_at,
                review_at,
                recurrence_rule,
                parent_task_id,
                deferred_until,
                is_deferred as i64,
                completion_policy,
                is_today_focus as i64,
                focus_date,
                rel_json,
                current.id
            ],
        )?;

        if current.planned_date != planned_date {
            let desc = match (&current.planned_date, &planned_date) {
                (Some(old), Some(new)) => format!("改期：{title}（{old} → {new}）"),
                (Some(old), None) => format!("移回任务池：{title}（原定 {old}）"),
                (None, Some(new)) => format!("排入日程：{title}（{new}）"),
                (None, None) => String::new(),
            };
            if !desc.is_empty() {
                let _ = self.log_plan_change("task", &current.id, "rescheduled", &desc);
            }
        } else if current.status != new_status {
            let _ = self.log_plan_change(
                "task",
                &current.id,
                "status_changed",
                &format!(
                    "状态变更：{title}（{} → {}）",
                    current.status.as_str(),
                    new_status.as_str()
                ),
            );
        }

        self.conn.execute(
            "UPDATE time_entries SET task_title = ?1, category_id = ?2, plan_source = ?3
             WHERE task_id = ?4 AND ended_at IS NULL",
            params![title, category_id, plan_source.as_str(), current.id],
        )?;

        self.get_task(&current.id)
    }

    /// Pins/unpins a task into today's focus list, respecting `settings.today_focus_limit`.
    /// Also schedules the task to `today_date` if it wasn't scheduled yet (explicit user action).
    pub fn set_task_today_focus(
        &mut self,
        task_id: &str,
        enabled: bool,
        today_date: &str,
    ) -> Result<Task> {
        validate_date_str(today_date)?;
        let task = self.get_task(task_id)?;
        if enabled {
            let limit = self.get_settings()?.today_focus_limit.max(1);
            let current_count: i64 = self.conn.query_row(
                "SELECT COUNT(*) FROM tasks
                 WHERE deleted_at IS NULL
                   AND status NOT IN ('completed', 'archived')
                   AND is_today_focus = 1
                   AND focus_date = ?1
                   AND id != ?2",
                params![today_date, task_id],
                |r| r.get(0),
            )?;
            if current_count as usize >= limit {
                return Err(LittleTickError::Conflict(format!(
                    "今日重点上限为 {limit} 项，可在设置中调整数量或先取消其他重点任务"
                )));
            }
            let next_date = task
                .planned_date
                .clone()
                .or_else(|| Some(today_date.to_string()));
            self.update_task(UpdateTaskInput {
                id: task_id.to_string(),
                is_today_focus: Some(true),
                focus_date: Some(Some(today_date.to_string())),
                planned_date: Some(next_date),
                is_deferred: Some(false),
                ..Default::default()
            })
        } else {
            self.update_task(UpdateTaskInput {
                id: task_id.to_string(),
                is_today_focus: Some(false),
                focus_date: Some(None),
                ..Default::default()
            })
        }
    }

    /// Idempotently creates daily instances for matching `RecurringTask` templates.
    pub fn materialize_recurring_tasks(&self, target_date: NaiveDate) -> Result<usize> {
        let target_str = target_date.format("%Y-%m-%d").to_string();
        let sql = format!(
            "SELECT {TASK_SELECT_COLS} FROM tasks
             WHERE deleted_at IS NULL
               AND status NOT IN ('completed', 'archived')
               AND is_deferred = 0
               AND task_type = 'recurring_task'
               AND recurrence_source_id IS NULL
               AND recurrence_rule IS NOT NULL"
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let templates: Vec<Task> = stmt
            .query_map([], map_task)?
            .collect::<std::result::Result<Vec<_>, _>>()?;

        let now = Utc::now().to_rfc3339();
        let mut created = 0_usize;
        for tpl in templates {
            let Some(rule) = tpl.recurrence_rule.as_deref() else {
                continue;
            };
            let anchor = tpl
                .planned_date
                .as_deref()
                .and_then(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok())
                .or_else(|| {
                    parse_rfc3339_utc(&tpl.created_at)
                        .ok()
                        .map(|d| d.with_timezone(&Local).date_naive())
                })
                .unwrap_or(target_date);
            if !recurrence_matches_date(rule, anchor, target_date) {
                continue;
            }
            let exists: Option<String> = self
                .conn
                .query_row(
                    "SELECT id FROM tasks WHERE recurrence_source_id = ?1 AND recurrence_instance_date = ?2",
                    params![tpl.id, target_str],
                    |r| r.get(0),
                )
                .optional()?;
            if exists.is_some() {
                continue;
            }
            self.conn.execute(
                "INSERT INTO tasks(
                    id, title, description, category_id, priority, status, plan_source,
                    execution_type, planned_date, due_at, estimated_minutes, estimated_minutes_max,
                    actual_seconds, reminder_muted, created_at, updated_at, completed_at, deleted_at,
                    sort_order, task_type, completion_policy, is_deferred, is_today_focus,
                    related_task_ids, recurrence_source_id, recurrence_instance_date
                ) VALUES (
                    ?1, ?2, ?3, ?4, ?5, 'todo', 'planned',
                    ?6, ?7, NULL, ?8, ?9,
                    0, ?10, ?11, ?11, NULL, NULL,
                    ?12, 'daily_plan', ?13, 0, 0,
                    '[]', ?14, ?15
                )",
                params![
                    Uuid::new_v4().to_string(),
                    tpl.title,
                    tpl.description,
                    tpl.category_id,
                    tpl.priority.as_str(),
                    tpl.execution_type.as_str(),
                    target_str,
                    tpl.estimated_minutes,
                    tpl.estimated_minutes_max,
                    tpl.reminder_muted as i64,
                    now,
                    tpl.sort_order,
                    tpl.completion_policy,
                    tpl.id,
                    target_str
                ],
            )?;
            created += 1;
        }
        Ok(created)
    }

    pub fn reorder_tasks(&mut self, ordered_ids: &[String]) -> Result<()> {
        let tx = self.conn.transaction()?;
        for (idx, id) in ordered_ids.iter().enumerate() {
            tx.execute(
                "UPDATE tasks SET sort_order = ?1 WHERE id = ?2",
                params![(idx as i64 + 1) * 10, id],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn complete_task(&mut self, id: &str, now_utc: DateTime<Utc>) -> Result<Task> {
        self.close_active_entry_if_task(id, now_utc)?;
        self.update_task(UpdateTaskInput {
            id: id.to_string(),
            status: Some(TaskStatus::Completed),
            ..Default::default()
        })
    }

    pub fn soft_delete_task(&mut self, id: &str) -> Result<()> {
        let task = self.get_task(id)?;
        self.close_active_entry_if_task(id, Utc::now())?;
        let now = Utc::now().to_rfc3339();
        self.conn.execute(
            "UPDATE tasks SET deleted_at = ?1, updated_at = ?1,
                status = CASE WHEN status = 'in_progress' THEN 'paused' ELSE status END
             WHERE id = ?2",
            params![now, id],
        )?;
        let _ = self.log_plan_change("task", id, "deleted", &format!("删除任务：{}", task.title));
        Ok(())
    }

    pub fn restore_task(&self, id: &str) -> Result<Task> {
        let task = self.get_task(id)?;
        let now = Utc::now().to_rfc3339();
        let next_status = if task.status == TaskStatus::Archived {
            if task.planned_date.is_some() {
                TaskStatus::Todo
            } else {
                TaskStatus::Unscheduled
            }
        } else {
            task.status
        };
        self.conn.execute(
            "UPDATE tasks SET deleted_at = NULL, status = ?1, updated_at = ?2 WHERE id = ?3",
            params![next_status.as_str(), now, id],
        )?;
        let _ = self.log_plan_change("task", id, "restored", &format!("恢复任务：{}", task.title));
        self.get_task(id)
    }

    pub fn purge_task(&self, id: &str) -> Result<()> {
        let changed = self.conn.execute("DELETE FROM tasks WHERE id = ?1", [id])?;
        if changed == 0 {
            return Err(LittleTickError::NotFound(format!("任务 {id}")));
        }
        Ok(())
    }

    // ---------------- Inbox (临时想法收件箱) ----------------

    pub fn create_inbox_item(&self, content: &str, notes: &str) -> Result<InboxItem> {
        let clean = content.trim();
        if clean.is_empty() {
            return Err(LittleTickError::InvalidInput("想法内容不能为空".into()));
        }
        let now = Utc::now().to_rfc3339();
        let item = InboxItem {
            id: Uuid::new_v4().to_string(),
            content: clean.to_string(),
            notes: notes.trim().to_string(),
            status: InboxStatus::Open,
            converted_task_id: None,
            created_at: now.clone(),
            updated_at: now,
        };
        self.conn.execute(
            "INSERT INTO inbox_items(id, content, notes, status, converted_task_id, created_at, updated_at)
             VALUES (?1, ?2, ?3, 'open', NULL, ?4, ?5)",
            params![item.id, item.content, item.notes, item.created_at, item.updated_at],
        )?;
        Ok(item)
    }

    pub fn list_inbox_items(&self, include_closed: bool) -> Result<Vec<InboxItem>> {
        let sql = if include_closed {
            "SELECT id, content, notes, status, converted_task_id, created_at, updated_at
             FROM inbox_items ORDER BY CASE status WHEN 'open' THEN 0 WHEN 'converted' THEN 1 ELSE 2 END, created_at DESC"
        } else {
            "SELECT id, content, notes, status, converted_task_id, created_at, updated_at
             FROM inbox_items WHERE status = 'open' ORDER BY created_at DESC"
        };
        let mut stmt = self.conn.prepare(sql)?;
        let rows = stmt.query_map([], map_inbox)?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(Into::into)
    }

    pub fn update_inbox_status(&self, id: &str, status: InboxStatus) -> Result<InboxItem> {
        let now = Utc::now().to_rfc3339();
        let changed = self.conn.execute(
            "UPDATE inbox_items SET status = ?1, updated_at = ?2 WHERE id = ?3",
            params![status.as_str(), now, id],
        )?;
        if changed == 0 {
            return Err(LittleTickError::NotFound(format!("Inbox 项 {id}")));
        }
        self.conn
            .query_row(
                "SELECT id, content, notes, status, converted_task_id, created_at, updated_at FROM inbox_items WHERE id = ?1",
                [id],
                map_inbox,
            )
            .map_err(Into::into)
    }

    pub fn convert_inbox_to_task(
        &self,
        inbox_id: &str,
        task_type: TaskType,
        planned_date: Option<String>,
        category_id: Option<String>,
    ) -> Result<Task> {
        let item: InboxItem = self
            .conn
            .query_row(
                "SELECT id, content, notes, status, converted_task_id, created_at, updated_at FROM inbox_items WHERE id = ?1",
                [inbox_id],
                map_inbox,
            )
            .optional()?
            .ok_or_else(|| LittleTickError::NotFound(format!("Inbox 项 {inbox_id}")))?;
        let task = self.create_task(CreateTaskInput {
            title: item.content,
            description: item.notes,
            category_id,
            task_type,
            planned_date,
            plan_source: PlanSource::AdHoc,
            ..Default::default()
        })?;
        let now = Utc::now().to_rfc3339();
        self.conn.execute(
            "UPDATE inbox_items SET status = 'converted', converted_task_id = ?1, updated_at = ?2 WHERE id = ?3",
            params![task.id, now, inbox_id],
        )?;
        Ok(task)
    }

    pub fn delete_inbox_item(&self, id: &str) -> Result<()> {
        self.conn
            .execute("DELETE FROM inbox_items WHERE id = ?1", [id])?;
        Ok(())
    }

    pub fn list_task_switches(&self, limit: usize) -> Result<Vec<TaskSwitchRecord>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, from_task_id, from_task_title, to_task_id, to_task_title, switched_at
             FROM task_switches ORDER BY switched_at DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map([limit as i64], |r| {
            Ok(TaskSwitchRecord {
                id: r.get(0)?,
                from_task_id: r.get(1)?,
                from_task_title: r.get(2)?,
                to_task_id: r.get(3)?,
                to_task_title: r.get(4)?,
                switched_at: r.get(5)?,
            })
        })?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(Into::into)
    }

    // ---------------- Automatic Human Timer ----------------

    fn close_active_entry_if_task(&mut self, task_id: &str, now_utc: DateTime<Utc>) -> Result<()> {
        let active: Option<(String, String)> = self
            .conn
            .query_row(
                "SELECT id, started_at FROM time_entries WHERE task_id = ?1 AND ended_at IS NULL",
                [task_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        if let Some((entry_id, started_str)) = active {
            let started = parse_rfc3339_utc(&started_str)?;
            let dur = (now_utc - started).num_seconds().max(0);
            let now_str = now_utc.to_rfc3339();
            let tx = self.conn.transaction()?;
            tx.execute(
                "UPDATE time_entries SET ended_at = ?1, last_heartbeat_at = ?1, duration_seconds = ?2 WHERE id = ?3",
                params![now_str, dur, entry_id],
            )?;
            Self::recompute_task_actual_seconds_tx(&tx, task_id)?;
            tx.commit()?;
        }
        Ok(())
    }

    fn recompute_task_actual_seconds_tx(tx: &rusqlite::Transaction<'_>, task_id: &str) -> Result<()> {
        let total: i64 = tx.query_row(
            "SELECT COALESCE(SUM(duration_seconds), 0) FROM time_entries WHERE task_id = ?1 AND ended_at IS NOT NULL",
            [task_id],
            |r| r.get(0),
        )?;
        tx.execute(
            "UPDATE tasks SET actual_seconds = ?1 WHERE id = ?2",
            params![total.max(0), task_id],
        )?;
        Ok(())
    }

    pub fn start_task(&mut self, task_id: &str, now_utc: DateTime<Utc>) -> Result<Task> {
        let target = self.get_task(task_id)?;
        if target.deleted_at.is_some() {
            return Err(LittleTickError::Conflict("已删除的任务无法开始计时".into()));
        }
        if target.execution_type == ExecutionType::Ai {
            return Err(LittleTickError::InvalidInput(
                "AI 后台任务不会计入个人专注计时，请在 AI 后台任务区管理状态".into(),
            ));
        }

        let now_str = now_utc.to_rfc3339();
        let today = today_local_str();
        let tx = self.conn.transaction()?;

        let existing_same: Option<String> = tx
            .query_row(
                "SELECT id FROM time_entries WHERE task_id = ?1 AND ended_at IS NULL",
                [task_id],
                |r| r.get(0),
            )
            .optional()?;
        if existing_same.is_some() {
            tx.commit()?;
            return self.get_task(task_id);
        }

        let active_other: Option<(String, String, String, String)> = tx
            .query_row(
                "SELECT id, task_id, task_title, started_at FROM time_entries WHERE ended_at IS NULL",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional()?;
        let (from_id, from_title) = if let Some((entry_id, prev_task_id, prev_title, started_str)) =
            active_other
        {
            let started = parse_rfc3339_utc(&started_str)?;
            let dur = (now_utc - started).num_seconds().max(0);
            tx.execute(
                "UPDATE time_entries SET ended_at = ?1, last_heartbeat_at = ?1, duration_seconds = ?2 WHERE id = ?3",
                params![now_str, dur, entry_id],
            )?;
            Self::recompute_task_actual_seconds_tx(&tx, &prev_task_id)?;
            tx.execute(
                "UPDATE tasks SET status = 'paused', updated_at = ?1 WHERE id = ?2 AND status = 'in_progress'",
                params![now_str, prev_task_id],
            )?;
            (Some(prev_task_id), Some(prev_title))
        } else {
            (None, None)
        };

        let next_planned = target.planned_date.clone().or_else(|| Some(today));
        tx.execute(
            "UPDATE tasks SET status = 'in_progress', planned_date = ?1, completed_at = NULL, is_deferred = 0, updated_at = ?2 WHERE id = ?3",
            params![next_planned, now_str, target.id],
        )?;
        tx.execute(
            "INSERT INTO time_entries(
                id, task_id, task_title, category_id, plan_source, started_at,
                ended_at, last_heartbeat_at, duration_seconds, is_manual, note
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, NULL, ?6, 0, 0, '')",
            params![
                Uuid::new_v4().to_string(),
                target.id,
                target.title,
                target.category_id,
                target.plan_source.as_str(),
                now_str
            ],
        )?;
        // Record explicit in-app task switch for "找回思路" (zero invasive tracking).
        tx.execute(
            "INSERT INTO task_switches(id, from_task_id, from_task_title, to_task_id, to_task_title, switched_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                Uuid::new_v4().to_string(),
                from_id,
                from_title,
                target.id,
                target.title,
                now_str
            ],
        )?;
        tx.commit()?;

        self.get_task(&target.id)
    }

    pub fn pause_active_timer(&mut self, now_utc: DateTime<Utc>) -> Result<Option<Task>> {
        let active: Option<(String, String, String)> = self
            .conn
            .query_row(
                "SELECT id, task_id, started_at FROM time_entries WHERE ended_at IS NULL",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        let Some((entry_id, task_id, started_str)) = active else {
            return Ok(None);
        };
        let started = parse_rfc3339_utc(&started_str)?;
        let dur = (now_utc - started).num_seconds().max(0);
        let now_str = now_utc.to_rfc3339();

        let tx = self.conn.transaction()?;
        tx.execute(
            "UPDATE time_entries SET ended_at = ?1, last_heartbeat_at = ?1, duration_seconds = ?2 WHERE id = ?3",
            params![now_str, dur, entry_id],
        )?;
        Self::recompute_task_actual_seconds_tx(&tx, &task_id)?;
        tx.execute(
            "UPDATE tasks SET status = 'paused', updated_at = ?1 WHERE id = ?2",
            params![now_str, task_id],
        )?;
        tx.commit()?;

        Ok(Some(self.get_task(&task_id)?))
    }

    pub fn heartbeat_or_settle_active_timer(
        &mut self,
        now_utc: DateTime<Utc>,
        max_gap_secs: i64,
        reason: &str,
    ) -> Result<Option<SnapshotSettlementNotice>> {
        let active: Option<(String, String, String, String, String)> = self
            .conn
            .query_row(
                "SELECT id, task_id, task_title, started_at, last_heartbeat_at FROM time_entries WHERE ended_at IS NULL",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )
            .optional()?;
        let Some((entry_id, task_id, task_title, started_str, hb_str)) = active else {
            return Ok(None);
        };

        let started = parse_rfc3339_utc(&started_str)?;
        let last_hb = parse_rfc3339_utc(&hb_str)?;
        let gap = (now_utc - last_hb).num_seconds();

        if gap > max_gap_secs {
            let safe_end = if last_hb > started { last_hb } else { started };
            let settled_secs = (safe_end - started).num_seconds().max(0);
            let safe_end_str = safe_end.to_rfc3339();
            let now_str = now_utc.to_rfc3339();
            let tx = self.conn.transaction()?;
            tx.execute(
                "UPDATE time_entries SET ended_at = ?1, duration_seconds = ?2 WHERE id = ?3",
                params![safe_end_str, settled_secs, entry_id],
            )?;
            Self::recompute_task_actual_seconds_tx(&tx, &task_id)?;
            tx.execute(
                "UPDATE tasks SET status = 'paused', updated_at = ?1 WHERE id = ?2 AND status = 'in_progress'",
                params![now_str, task_id],
            )?;
            tx.commit()?;
            let _ = self.log_plan_change(
                "timer",
                &task_id,
                reason,
                &format!(
                    "计时自动结算：{task_title}（已保留 {} 分钟，未计入休眠/中断时间）",
                    settled_secs / 60
                ),
            );
            return Ok(Some(SnapshotSettlementNotice {
                task_id,
                task_title,
                settled_seconds: settled_secs,
                reason: reason.to_string(),
            }));
        }

        if now_utc > last_hb {
            let now_str = now_utc.to_rfc3339();
            self.conn.execute(
                "UPDATE time_entries SET last_heartbeat_at = ?1 WHERE id = ?2",
                params![now_str, entry_id],
            )?;
        }
        Ok(None)
    }

    pub fn get_active_timer(&self, now_utc: DateTime<Utc>) -> Result<Option<ActiveTimerSnapshot>> {
        let row: Option<(String, String, String, Option<i64>, i64, bool)> = self
            .conn
            .query_row(
                "SELECT te.task_id, te.started_at, t.title, t.estimated_minutes, t.actual_seconds, t.reminder_muted
                 FROM time_entries te
                 JOIN tasks t ON t.id = te.task_id
                 WHERE te.ended_at IS NULL
                 LIMIT 1",
                [],
                |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get(4)?,
                        r.get::<_, i64>(5)? != 0,
                    ))
                },
            )
            .optional()?;
        let Some((task_id, started_str, task_title, estimated_minutes, base_secs, reminder_muted)) =
            row
        else {
            return Ok(None);
        };
        let cat_id: String =
            self.conn
                .query_row("SELECT category_id FROM tasks WHERE id = ?1", [&task_id], |r| {
                    r.get(0)
                })?;
        let started = parse_rfc3339_utc(&started_str)?;
        let running = (now_utc - started).num_seconds().max(0);
        let total = base_secs + running;
        let is_overrun = estimated_minutes
            .filter(|m| *m > 0)
            .map(|m| total > m * 60)
            .unwrap_or(false);
        Ok(Some(ActiveTimerSnapshot {
            task_id,
            task_title,
            category_id: cat_id,
            started_at: started_str,
            base_task_seconds: base_secs,
            running_segment_seconds: running,
            total_task_seconds: total,
            estimated_minutes,
            is_overrun,
            reminder_muted,
        }))
    }

    pub fn list_all_time_entries(&self) -> Result<Vec<TimeEntry>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, task_id, task_title, category_id, plan_source, started_at, ended_at,
                    last_heartbeat_at, duration_seconds, is_manual, note
             FROM time_entries ORDER BY started_at DESC",
        )?;
        let rows = stmt.query_map([], map_time_entry)?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(Into::into)
    }

    pub fn create_manual_time_entry(
        &mut self,
        input: CreateManualTimeEntryInput,
    ) -> Result<TimeEntry> {
        let task = self.get_task(&input.task_id)?;
        let start = parse_rfc3339_utc(&input.started_at)?;
        let end = parse_rfc3339_utc(&input.ended_at)?;
        if end < start {
            return Err(LittleTickError::InvalidInput("结束时间不能早于开始时间".into()));
        }
        let dur = (end - start).num_seconds().max(0);
        let id = Uuid::new_v4().to_string();
        let tx = self.conn.transaction()?;
        tx.execute(
            "INSERT INTO time_entries(
                id, task_id, task_title, category_id, plan_source, started_at, ended_at,
                last_heartbeat_at, duration_seconds, is_manual, note
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7, ?8, 1, ?9)",
            params![
                id,
                task.id,
                task.title,
                task.category_id,
                task.plan_source.as_str(),
                start.to_rfc3339(),
                end.to_rfc3339(),
                dur,
                input.note.trim()
            ],
        )?;
        Self::recompute_task_actual_seconds_tx(&tx, &task.id)?;
        tx.commit()?;
        self.conn
            .query_row(
                "SELECT id, task_id, task_title, category_id, plan_source, started_at, ended_at,
                        last_heartbeat_at, duration_seconds, is_manual, note
                 FROM time_entries WHERE id = ?1",
                [id],
                map_time_entry,
            )
            .map_err(Into::into)
    }

    pub fn update_time_entry(&mut self, input: UpdateTimeEntryInput) -> Result<TimeEntry> {
        let current: TimeEntry = self
            .conn
            .query_row(
                "SELECT id, task_id, task_title, category_id, plan_source, started_at, ended_at,
                        last_heartbeat_at, duration_seconds, is_manual, note
                 FROM time_entries WHERE id = ?1",
                [&input.id],
                map_time_entry,
            )
            .optional()?
            .ok_or_else(|| LittleTickError::NotFound(format!("时间记录 {}", input.id)))?;

        if current.ended_at.is_none() {
            return Err(LittleTickError::Conflict(
                "请先暂停正在进行的计时记录再手动修改".into(),
            ));
        }

        let started_at = input.started_at.unwrap_or(current.started_at);
        let ended_at = input
            .ended_at
            .unwrap_or_else(|| current.ended_at.unwrap_or_else(|| started_at.clone()));
        let start_dt = parse_rfc3339_utc(&started_at)?;
        let end_dt = parse_rfc3339_utc(&ended_at)?;
        let dur = match input.duration_seconds {
            Some(d) => d.max(0),
            None => (end_dt - start_dt).num_seconds().max(0),
        };
        let note = input.note.unwrap_or(current.note);

        let tx = self.conn.transaction()?;
        tx.execute(
            "UPDATE time_entries SET started_at = ?1, ended_at = ?2, last_heartbeat_at = ?2,
                duration_seconds = ?3, is_manual = 1, note = ?4 WHERE id = ?5",
            params![started_at, ended_at, dur, note.trim(), current.id],
        )?;
        Self::recompute_task_actual_seconds_tx(&tx, &current.task_id)?;
        tx.commit()?;

        self.conn
            .query_row(
                "SELECT id, task_id, task_title, category_id, plan_source, started_at, ended_at,
                        last_heartbeat_at, duration_seconds, is_manual, note
                 FROM time_entries WHERE id = ?1",
                [&current.id],
                map_time_entry,
            )
            .map_err(Into::into)
    }

    pub fn delete_time_entry(&mut self, id: &str) -> Result<()> {
        let task_id: Option<String> = self
            .conn
            .query_row("SELECT task_id FROM time_entries WHERE id = ?1", [id], |r| {
                r.get(0)
            })
            .optional()?;
        let Some(task_id) = task_id else {
            return Err(LittleTickError::NotFound(format!("时间记录 {id}")));
        };
        let tx = self.conn.transaction()?;
        tx.execute("DELETE FROM time_entries WHERE id = ?1", [id])?;
        Self::recompute_task_actual_seconds_tx(&tx, &task_id)?;
        tx.commit()?;
        Ok(())
    }

    // ---------------- AI Background Tasks ----------------

    pub fn create_ai_task(&self, input: CreateAiTaskInput) -> Result<AiTask> {
        let title = input.title.trim();
        let agent = input.agent_name.trim();
        if title.is_empty() {
            return Err(LittleTickError::InvalidInput("AI 任务名称不能为空".into()));
        }
        if agent.is_empty() {
            return Err(LittleTickError::InvalidInput("代理名称不能为空".into()));
        }
        let now = Utc::now().to_rfc3339();
        let started_at = matches!(input.status, AiTaskStatus::Running | AiTaskStatus::WaitingConfirm)
            .then_some(now.clone());
        let completed_at = matches!(input.status, AiTaskStatus::Completed | AiTaskStatus::Failed)
            .then_some(now.clone());
        let ai = AiTask {
            id: Uuid::new_v4().to_string(),
            task_id: input.task_id,
            title: title.to_string(),
            agent_name: agent.to_string(),
            project_name: input.project_name.trim().to_string(),
            status: input.status,
            started_at,
            completed_at,
            updated_at: now.clone(),
            project_path: input.project_path.filter(|s| !s.trim().is_empty()),
            result_note: input.result_note.filter(|s| !s.trim().is_empty()),
            result_url: input.result_url.filter(|s| !s.trim().is_empty()),
            created_at: now,
        };
        self.conn.execute(
            "INSERT INTO ai_tasks(
                id, task_id, title, agent_name, project_name, status, started_at,
                completed_at, updated_at, project_path, result_note, result_url, created_at
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
            params![
                ai.id,
                ai.task_id,
                ai.title,
                ai.agent_name,
                ai.project_name,
                ai.status.as_str(),
                ai.started_at,
                ai.completed_at,
                ai.updated_at,
                ai.project_path,
                ai.result_note,
                ai.result_url,
                ai.created_at
            ],
        )?;
        let _ = self.log_plan_change(
            "ai_task",
            &ai.id,
            "created",
            &format!("新建 AI 任务：{} · {}", ai.agent_name, ai.title),
        );
        Ok(ai)
    }

    pub fn list_ai_tasks(&self, include_finished: bool) -> Result<Vec<AiTask>> {
        let sql = if include_finished {
            "SELECT id, task_id, title, agent_name, project_name, status, started_at,
                    completed_at, updated_at, project_path, result_note, result_url, created_at
             FROM ai_tasks
             ORDER BY CASE status WHEN 'waiting_confirm' THEN 0 WHEN 'running' THEN 1 WHEN 'queued' THEN 2 WHEN 'failed' THEN 3 ELSE 4 END, updated_at DESC"
        } else {
            "SELECT id, task_id, title, agent_name, project_name, status, started_at,
                    completed_at, updated_at, project_path, result_note, result_url, created_at
             FROM ai_tasks
             WHERE status IN ('queued', 'running', 'waiting_confirm')
             ORDER BY CASE status WHEN 'waiting_confirm' THEN 0 WHEN 'running' THEN 1 ELSE 2 END, updated_at DESC"
        };
        let mut stmt = self.conn.prepare(sql)?;
        let rows = stmt.query_map([], map_ai_task)?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(Into::into)
    }

    pub fn update_ai_task(&self, input: UpdateAiTaskInput) -> Result<AiTask> {
        let current: AiTask = self
            .conn
            .query_row(
                "SELECT id, task_id, title, agent_name, project_name, status, started_at,
                        completed_at, updated_at, project_path, result_note, result_url, created_at
                 FROM ai_tasks WHERE id = ?1",
                [&input.id],
                map_ai_task,
            )
            .optional()?
            .ok_or_else(|| LittleTickError::NotFound(format!("AI 任务 {}", input.id)))?;

        let now = Utc::now().to_rfc3339();
        let title = input
            .title
            .map(|s| s.trim().to_string())
            .unwrap_or(current.title);
        let agent = input
            .agent_name
            .map(|s| s.trim().to_string())
            .unwrap_or(current.agent_name);
        let project = input
            .project_name
            .map(|s| s.trim().to_string())
            .unwrap_or(current.project_name);
        let status = input.status.unwrap_or(current.status);
        let started_at = current.started_at.or_else(|| {
            matches!(status, AiTaskStatus::Running | AiTaskStatus::WaitingConfirm)
                .then_some(now.clone())
        });
        let completed_at = if matches!(status, AiTaskStatus::Completed | AiTaskStatus::Failed) {
            current.completed_at.or_else(|| Some(now.clone()))
        } else {
            None
        };
        let project_path = input.project_path.unwrap_or(current.project_path);
        let result_note = input.result_note.unwrap_or(current.result_note);
        let result_url = input.result_url.unwrap_or(current.result_url);

        self.conn.execute(
            "UPDATE ai_tasks SET title = ?1, agent_name = ?2, project_name = ?3, status = ?4,
                started_at = ?5, completed_at = ?6, updated_at = ?7, project_path = ?8,
                result_note = ?9, result_url = ?10 WHERE id = ?11",
            params![
                title,
                agent,
                project,
                status.as_str(),
                started_at,
                completed_at,
                now,
                project_path,
                result_note,
                result_url,
                current.id
            ],
        )?;
        if current.status != status {
            let _ = self.log_plan_change(
                "ai_task",
                &current.id,
                "status_changed",
                &format!("AI 任务状态：{agent} · {title} → {}", status.as_str()),
            );
        }
        self.conn
            .query_row(
                "SELECT id, task_id, title, agent_name, project_name, status, started_at,
                        completed_at, updated_at, project_path, result_note, result_url, created_at
                 FROM ai_tasks WHERE id = ?1",
                [&current.id],
                map_ai_task,
            )
            .map_err(Into::into)
    }

    pub fn delete_ai_task(&self, id: &str) -> Result<()> {
        let changed = self.conn.execute("DELETE FROM ai_tasks WHERE id = ?1", [id])?;
        if changed == 0 {
            return Err(LittleTickError::NotFound(format!("AI 任务 {id}")));
        }
        Ok(())
    }

    // ---------------- "今天够了" ----------------

    pub fn activate_enough_for_today(&mut self, now_utc: DateTime<Utc>) -> Result<RestState> {
        let mut settings = self.get_settings()?;
        let prev_paused = settings.reminders.paused_until.clone();

        let paused_task = self.pause_active_timer(now_utc)?;
        let paused_task_id = paused_task.map(|t| t.id);

        let tomorrow_local = (Local::now().date_naive() + Duration::days(1))
            .and_hms_opt(0, 0, 0)
            .expect("valid midnight");
        let end_of_day = Local
            .from_local_datetime(&tomorrow_local)
            .earliest()
            .map(|dt| dt.with_timezone(&Utc).to_rfc3339());
        settings.reminders.paused_until = end_of_day;
        self.save_settings(&settings)?;

        let rest = RestState {
            active: true,
            date: Some(today_local_str()),
            activated_at: Some(now_utc.to_rfc3339()),
            paused_task_id,
            previous_reminder_paused_until: prev_paused,
        };
        self.set_meta_json("rest_state", &rest)?;
        let _ = self.log_plan_change(
            "day",
            &today_local_str(),
            "enough_for_today",
            "触发“今天够了”，已暂停个人计时并进入休息状态（AI 后台任务保持不变）",
        );
        Ok(rest)
    }

    pub fn undo_enough_for_today(
        &mut self,
        now_utc: DateTime<Utc>,
        resume_previous_task: bool,
    ) -> Result<RestState> {
        let current = self.get_rest_state()?;
        let mut settings = self.get_settings()?;
        settings.reminders.paused_until = current.previous_reminder_paused_until.clone();
        self.save_settings(&settings)?;

        if resume_previous_task {
            if let Some(tid) = &current.paused_task_id {
                if self.get_task(tid).is_ok() {
                    let _ = self.start_task(tid, now_utc);
                }
            }
        }

        let cleared = RestState {
            active: false,
            date: None,
            activated_at: None,
            paused_task_id: None,
            previous_reminder_paused_until: None,
        };
        self.set_meta_json("rest_state", &cleared)?;
        let _ = self.log_plan_change(
            "day",
            &today_local_str(),
            "enough_for_today_undo",
            "撤销“今天够了”，恢复常规提醒与计划视图",
        );
        Ok(cleared)
    }

    // ---------------- Optional Foreground App Usage ----------------

    pub fn record_app_usage(
        &self,
        app_name: &str,
        started_at: DateTime<Utc>,
        ended_at: DateTime<Utc>,
    ) -> Result<()> {
        let clean = app_name.trim();
        if clean.is_empty() {
            return Ok(());
        }
        let dur = (ended_at - started_at).num_seconds().max(0);
        if dur == 0 {
            return Ok(());
        }
        self.conn.execute(
            "INSERT INTO app_usage(id, app_name, started_at, ended_at, duration_seconds)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                Uuid::new_v4().to_string(),
                clean,
                started_at.to_rfc3339(),
                ended_at.to_rfc3339(),
                dur
            ],
        )?;
        Ok(())
    }

    pub fn list_app_usage_summary(
        &self,
        start_utc: DateTime<Utc>,
        end_utc: DateTime<Utc>,
    ) -> Result<Vec<AppUsageSummary>> {
        let mut stmt = self.conn.prepare(
            "SELECT app_name, SUM(duration_seconds) AS total
             FROM app_usage
             WHERE started_at >= ?1 AND started_at < ?2
             GROUP BY app_name
             ORDER BY total DESC",
        )?;
        let rows = stmt.query_map(
            params![start_utc.to_rfc3339(), end_utc.to_rfc3339()],
            |r| {
                Ok(AppUsageSummary {
                    app_name: r.get(0)?,
                    total_seconds: r.get(1)?,
                })
            },
        )?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(Into::into)
    }

    pub fn clear_all_app_usage(&self) -> Result<usize> {
        let count = self.conn.execute("DELETE FROM app_usage", [])?;
        Ok(count)
    }

    pub fn list_app_usage_entries(&self, limit: usize) -> Result<Vec<AppUsageEntry>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, app_name, started_at, ended_at, duration_seconds
             FROM app_usage ORDER BY started_at DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map([limit as i64], |r| {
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

    // ---------------- Daily Check-in & Recover Thought ----------------

    pub fn dismiss_daily_checkin(&self, today_date: &str) -> Result<AppSettings> {
        let mut s = self.get_settings()?;
        s.last_checkin_date = Some(today_date.to_string());
        self.save_settings(&s)
    }

    pub fn build_daily_checkin_at(
        &self,
        now_utc: DateTime<Utc>,
        now_local: DateTime<Local>,
    ) -> Result<DailyCheckinView> {
        let today_local = now_local.date_naive();
        let today = today_local.format("%Y-%m-%d").to_string();
        let settings = self.get_settings()?;
        let should_prompt = settings.daily_checkin_prompt_enabled
            && settings.last_checkin_date.as_deref() != Some(today.as_str());

        let all = self.list_tasks_at(
            &TaskFilter {
                top_level_only: true,
                ..Default::default()
            },
            now_utc,
            today_local,
        )?;
        let needs_reschedule_tasks = all
            .iter()
            .filter(|t| t.time_state == TimeState::NeedsReschedule)
            .cloned()
            .collect();
        let today_scheduled_tasks = all
            .iter()
            .filter(|t| {
                t.planned_date.as_deref() == Some(today.as_str())
                    && t.status != TaskStatus::Completed
                    && !t.is_deferred
            })
            .cloned()
            .collect();
        let approaching_deadline_tasks = all
            .iter()
            .filter(|t| matches!(t.time_state, TimeState::StartingSoon | TimeState::Overdue))
            .cloned()
            .collect();
        let pool_candidates = all
            .iter()
            .filter(|t| {
                t.planned_date.is_none()
                    && !t.is_deferred
                    && t.status != TaskStatus::Completed
                    && t.execution_type == ExecutionType::Human
            })
            .take(12)
            .cloned()
            .collect();

        Ok(DailyCheckinView {
            today_date: today,
            should_prompt,
            needs_reschedule_tasks,
            today_scheduled_tasks,
            approaching_deadline_tasks,
            pool_candidates,
        })
    }

    pub fn build_recover_thought_at(
        &self,
        now_utc: DateTime<Utc>,
        now_local: DateTime<Local>,
    ) -> Result<RecoverThoughtView> {
        let snap = self.build_snapshot_at(now_utc, now_local, None, None)?;
        let recent_sql = format!(
            "SELECT {TASK_SELECT_COLS} FROM tasks
             WHERE deleted_at IS NULL AND status NOT IN ('archived')
             ORDER BY created_at DESC LIMIT 6"
        );
        let mut stmt = self.conn.prepare(&recent_sql)?;
        let recent_tasks: Vec<Task> = stmt
            .query_map([], map_task)?
            .collect::<std::result::Result<Vec<_>, _>>()?
            .into_iter()
            .map(|t| attach_time_state(t, now_utc, now_local.date_naive()))
            .collect();
        let recent_inbox = self.list_inbox_items(false)?.into_iter().take(5).collect();
        let recent_switches = self.list_task_switches(6)?;

        Ok(RecoverThoughtView {
            active_timer: snap.active_timer,
            suggested_next_task: snap.suggested_next_task,
            today_focus_tasks: snap.today_focus_tasks,
            recent_tasks,
            recent_inbox,
            recent_switches,
        })
    }

    // ---------------- Ledger & Snapshot ----------------

    pub fn actual_seconds_for_local_date(
        &self,
        date: NaiveDate,
        now_utc: DateTime<Utc>,
    ) -> Result<i64> {
        let day_start_local = date.and_hms_opt(0, 0, 0).expect("valid day start");
        let day_end_local = (date + Duration::days(1))
            .and_hms_opt(0, 0, 0)
            .expect("valid day end");
        let start_utc = Local
            .from_local_datetime(&day_start_local)
            .earliest()
            .expect("valid local dt")
            .with_timezone(&Utc);
        let end_utc = Local
            .from_local_datetime(&day_end_local)
            .earliest()
            .expect("valid local dt")
            .with_timezone(&Utc);

        let closed: i64 = self.conn.query_row(
            "SELECT COALESCE(SUM(duration_seconds), 0) FROM time_entries
             WHERE ended_at IS NOT NULL AND started_at >= ?1 AND started_at < ?2",
            params![start_utc.to_rfc3339(), end_utc.to_rfc3339()],
            |r| r.get(0),
        )?;
        let active_bonus: i64 = match self.get_active_timer(now_utc)? {
            Some(t) => {
                let s = parse_rfc3339_utc(&t.started_at)?;
                if s >= start_utc && s < end_utc {
                    t.running_segment_seconds
                } else {
                    0
                }
            }
            None => 0,
        };
        Ok(closed + active_bonus)
    }

    pub fn build_ledger_report(&self, start_str: &str, end_str: &str) -> Result<LedgerReport> {
        validate_date_str(start_str)?;
        validate_date_str(end_str)?;
        let start_date = NaiveDate::parse_from_str(start_str, "%Y-%m-%d").unwrap();
        let end_date = NaiveDate::parse_from_str(end_str, "%Y-%m-%d").unwrap();
        if end_date < start_date {
            return Err(LittleTickError::InvalidInput("结束日期不能早于开始日期".into()));
        }

        let start_utc = Local
            .from_local_datetime(&start_date.and_hms_opt(0, 0, 0).unwrap())
            .earliest()
            .unwrap()
            .with_timezone(&Utc);
        let end_utc = Local
            .from_local_datetime(&(end_date + Duration::days(1)).and_hms_opt(0, 0, 0).unwrap())
            .earliest()
            .unwrap()
            .with_timezone(&Utc);

        let categories = self.categories()?;
        let cat_map: HashMap<String, Category> = categories
            .into_iter()
            .map(|c| (c.id.clone(), c))
            .collect();

        let mut stmt = self.conn.prepare(
            "SELECT id, task_id, task_title, category_id, plan_source, started_at, ended_at,
                    last_heartbeat_at, duration_seconds, is_manual, note
             FROM time_entries
             WHERE ended_at IS NOT NULL AND started_at >= ?1 AND started_at < ?2
             ORDER BY started_at DESC",
        )?;
        let entries: Vec<TimeEntry> = stmt
            .query_map(
                params![start_utc.to_rfc3339(), end_utc.to_rfc3339()],
                map_time_entry,
            )?
            .collect::<std::result::Result<Vec<_>, _>>()?;

        let mut total_seconds = 0_i64;
        let mut planned_seconds = 0_i64;
        let mut ad_hoc_seconds = 0_i64;
        let mut by_cat: HashMap<String, i64> = HashMap::new();
        let mut day_planned: HashMap<String, i64> = HashMap::new();
        let mut day_ad_hoc: HashMap<String, i64> = HashMap::new();

        for e in &entries {
            total_seconds += e.duration_seconds;
            match e.plan_source {
                PlanSource::Planned => planned_seconds += e.duration_seconds,
                PlanSource::AdHoc => ad_hoc_seconds += e.duration_seconds,
            }
            *by_cat.entry(e.category_id.clone()).or_insert(0) += e.duration_seconds;
            if let Ok(dt) = parse_rfc3339_utc(&e.started_at) {
                let dkey = dt.with_timezone(&Local).format("%Y-%m-%d").to_string();
                match e.plan_source {
                    PlanSource::Planned => {
                        *day_planned.entry(dkey).or_insert(0) += e.duration_seconds
                    }
                    PlanSource::AdHoc => {
                        *day_ad_hoc.entry(dkey).or_insert(0) += e.duration_seconds
                    }
                }
            }
        }

        let mut cat_stats: Vec<CategoryTimeStat> = by_cat
            .into_iter()
            .map(|(cid, secs)| {
                let (name, color) = cat_map
                    .get(&cid)
                    .map(|c| (c.name.clone(), c.color.clone()))
                    .unwrap_or_else(|| ("其他".to_string(), "#94A3B8".to_string()));
                CategoryTimeStat {
                    category_id: cid,
                    category_name: name,
                    color,
                    total_seconds: secs,
                }
            })
            .collect();
        cat_stats.sort_by(|a, b| b.total_seconds.cmp(&a.total_seconds));

        let mut tstmt = self.conn.prepare(
            "SELECT planned_date, estimated_minutes, status, completed_at
             FROM tasks WHERE deleted_at IS NULL",
        )?;
        let mut estimated_total = 0_i64;
        let mut completed_total = 0_i64;
        let mut day_est: HashMap<String, i64> = HashMap::new();
        let mut day_done: HashMap<String, i64> = HashMap::new();
        let task_rows = tstmt.query_map([], |r| {
            Ok((
                r.get::<_, Option<String>>(0)?,
                r.get::<_, Option<i64>>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, Option<String>>(3)?,
            ))
        })?;
        for row in task_rows {
            let (pdate, est, status, comp_at) = row?;
            if let Some(d) = pdate {
                if d.as_str() >= start_str && d.as_str() <= end_str {
                    if let Some(m) = est {
                        estimated_total += m;
                        *day_est.entry(d).or_insert(0) += m;
                    }
                }
            }
            if status == "completed" {
                if let Some(cat_str) = comp_at {
                    if let Ok(dt) = parse_rfc3339_utc(&cat_str) {
                        let dkey = dt.with_timezone(&Local).format("%Y-%m-%d").to_string();
                        if dkey.as_str() >= start_str && dkey.as_str() <= end_str {
                            completed_total += 1;
                            *day_done.entry(dkey).or_insert(0) += 1;
                        }
                    }
                }
            }
        }

        let mut ai_completed_count = 0_i64;
        let mut day_ai_done: HashMap<String, i64> = HashMap::new();
        let mut astmt = self.conn.prepare(
            "SELECT completed_at FROM ai_tasks WHERE status = 'completed' AND completed_at IS NOT NULL",
        )?;
        let ai_rows = astmt.query_map([], |r| r.get::<_, String>(0))?;
        for row in ai_rows {
            if let Ok(dt) = parse_rfc3339_utc(&row?) {
                let dkey = dt.with_timezone(&Local).format("%Y-%m-%d").to_string();
                if dkey.as_str() >= start_str && dkey.as_str() <= end_str {
                    ai_completed_count += 1;
                    *day_ai_done.entry(dkey).or_insert(0) += 1;
                }
            }
        }

        let mut daily_points = Vec::new();
        let mut cursor = start_date;
        while cursor <= end_date {
            let key = cursor.format("%Y-%m-%d").to_string();
            daily_points.push(DailyTimePoint {
                planned_seconds: *day_planned.get(&key).unwrap_or(&0),
                ad_hoc_seconds: *day_ad_hoc.get(&key).unwrap_or(&0),
                estimated_minutes: *day_est.get(&key).unwrap_or(&0),
                completed_tasks: *day_done.get(&key).unwrap_or(&0),
                ai_completed: *day_ai_done.get(&key).unwrap_or(&0),
                date: key,
            });
            cursor += Duration::days(1);
        }

        let app_usage = self.list_app_usage_summary(start_utc, end_utc)?;
        let app_usage_total_seconds = app_usage.iter().map(|u| u.total_seconds).sum();

        Ok(LedgerReport {
            range_start: start_str.to_string(),
            range_end: end_str.to_string(),
            total_seconds,
            planned_seconds,
            ad_hoc_seconds,
            estimated_minutes: estimated_total,
            completed_task_count: completed_total,
            ai_completed_count,
            by_category: cat_stats,
            daily_points,
            time_entries: entries,
            app_usage,
            app_usage_total_seconds,
        })
    }

    pub fn build_snapshot(
        &self,
        now_utc: DateTime<Utc>,
        settlement_notice: Option<SnapshotSettlementNotice>,
        active_reminder: Option<ReminderMessage>,
    ) -> Result<AppSnapshot> {
        self.build_snapshot_at(
            now_utc,
            now_utc.with_timezone(&Local),
            settlement_notice,
            active_reminder,
        )
    }

    /// Clock-injectable snapshot builder powering capsule, popup, manager, CLI, and date-shift tests.
    pub fn build_snapshot_at(
        &self,
        now_utc: DateTime<Utc>,
        now_local: DateTime<Local>,
        settlement_notice: Option<SnapshotSettlementNotice>,
        active_reminder: Option<ReminderMessage>,
    ) -> Result<AppSnapshot> {
        let today_local = now_local.date_naive();
        let today = today_local.format("%Y-%m-%d").to_string();
        let week_ahead = (today_local + Duration::days(7)).format("%Y-%m-%d").to_string();
        let settings = self.get_settings()?;
        let categories = self.categories()?;
        let subtask_counts = self.subtask_counts()?;

        let all_open = self.list_tasks_at(
            &TaskFilter {
                include_archived: false,
                include_deleted: false,
                ..Default::default()
            },
            now_utc,
            today_local,
        )?;

        // Today tasks: strictly scheduled for `today` (never past DailyPlans, never unscheduled Goals, never Deferred).
        let today_tasks: Vec<Task> = all_open
            .iter()
            .filter(|t| t.planned_date.as_deref() == Some(today.as_str()) && !t.is_deferred)
            .cloned()
            .collect();

        let carry_over_tasks = self.list_carry_over_tasks_at(&today, now_utc, today_local)?;
        let active_timer = self.get_active_timer(now_utc)?;
        let ai_tasks = self.list_ai_tasks(true)?;
        let ai_active_count = ai_tasks.iter().filter(|a| a.status.is_active()).count();

        let today_focus_tasks: Vec<Task> = today_tasks
            .iter()
            .filter(|t| {
                t.execution_type == ExecutionType::Human
                    && t.status != TaskStatus::Completed
                    && t.is_today_focus
                    && t.focus_date.as_deref() == Some(today.as_str())
            })
            .take(settings.today_focus_limit.max(1))
            .cloned()
            .collect();

        let upcoming_tasks: Vec<Task> = all_open
            .iter()
            .filter(|t| {
                !t.is_deferred
                    && t.status != TaskStatus::Completed
                    && t.parent_task_id.is_none()
                    && t.planned_date
                        .as_deref()
                        .map(|d| d > today.as_str() && d <= week_ahead.as_str())
                        .unwrap_or(false)
            })
            .cloned()
            .collect();

        let attention_tasks: Vec<Task> = all_open
            .iter()
            .filter(|t| {
                t.status != TaskStatus::Completed
                    && t.completion_policy != "no_penalty_habit"
                    && matches!(t.time_state, TimeState::StartingSoon | TimeState::Overdue)
            })
            .cloned()
            .collect();

        let deferred_tasks: Vec<Task> = all_open
            .iter()
            .filter(|t| {
                t.status != TaskStatus::Completed
                    && t.parent_task_id.is_none()
                    && t.time_state == TimeState::Deferred
            })
            .cloned()
            .collect();

        let waiting_tasks: Vec<Task> = all_open
            .iter()
            .filter(|t| {
                t.status == TaskStatus::Waiting
                    && t.time_state != TimeState::Deferred
                    && t.parent_task_id.is_none()
            })
            .cloned()
            .collect();

        // Top-level pool items (unscheduled tasks/goals; subtasks stay tucked under parent!).
        let pool_tasks: Vec<Task> = all_open
            .iter()
            .filter(|t| {
                t.parent_task_id.is_none()
                    && t.planned_date.is_none()
                    && t.status != TaskStatus::Completed
                    && t.status != TaskStatus::Waiting
                    && t.time_state != TimeState::Deferred
                    && t.time_state != TimeState::Expired
            })
            .cloned()
            .collect();

        // Suggested next action (gentle, never pushes deferred/expired/goals).
        let active_id = active_timer.as_ref().map(|a| a.task_id.as_str());
        let suggested_next_task = attention_tasks
            .iter()
            .find(|t| t.time_state == TimeState::StartingSoon && Some(t.id.as_str()) != active_id)
            .or_else(|| {
                today_focus_tasks
                    .iter()
                    .find(|t| Some(t.id.as_str()) != active_id)
            })
            .or_else(|| {
                today_tasks.iter().find(|t| {
                    t.execution_type == ExecutionType::Human
                        && t.status.is_open_for_today()
                        && Some(t.id.as_str()) != active_id
                })
            })
            .cloned();

        let inbox_items = self.list_inbox_items(false)?;
        let inbox_open_count = inbox_items.len();

        let human_today: Vec<&Task> = today_tasks
            .iter()
            .filter(|t| t.execution_type == ExecutionType::Human)
            .collect();
        let today_total_count = human_today.len();
        let today_completed_count = human_today
            .iter()
            .filter(|t| t.status == TaskStatus::Completed)
            .count();
        let today_remaining_count = human_today
            .iter()
            .filter(|t| t.status.is_open_for_today())
            .count();

        let actual_today_seconds = self.actual_seconds_for_local_date(today_local, now_utc)?;
        let budget = compute_daily_budget(
            &today,
            now_local,
            &settings.budget,
            &today_tasks,
            actual_today_seconds,
            active_id,
            active_timer
                .as_ref()
                .map(|t| t.running_segment_seconds)
                .unwrap_or(0),
        );
        let rest_state = self.get_rest_state()?;
        let daily_checkin_needed = settings.daily_checkin_prompt_enabled
            && settings.last_checkin_date.as_deref() != Some(today.as_str());

        Ok(AppSnapshot {
            today_date: today,
            settings,
            categories,
            today_tasks,
            today_focus_tasks,
            upcoming_tasks,
            attention_tasks,
            pool_tasks,
            waiting_tasks,
            deferred_tasks,
            subtask_counts,
            suggested_next_task,
            inbox_open_count,
            inbox_items,
            carry_over_tasks,
            active_timer,
            ai_tasks,
            ai_active_count,
            today_remaining_count,
            today_completed_count,
            today_total_count,
            budget,
            rest_state,
            settlement_notice,
            active_reminder,
            db_recovery_notice: self.recovery_notice.clone(),
            daily_checkin_needed,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lifecycle::{Clock, FixedClock};
    use crate::models::TaskFilter;
    use chrono::Datelike;

    #[test]
    fn switching_tasks_atomically_closes_previous_timer_and_records_switch() {
        let mut db = Database::open_in_memory().unwrap();
        let today = today_local_str();
        let t1 = db
            .create_task(CreateTaskInput {
                title: "写战斗系统".into(),
                category_id: Some("cat_dev".into()),
                planned_date: Some(today.clone()),
                plan_source: PlanSource::Planned,
                ..Default::default()
            })
            .unwrap();
        let t2 = db
            .create_task(CreateTaskInput {
                title: "临时修 bug".into(),
                category_id: Some("cat_dev".into()),
                planned_date: Some(today),
                plan_source: PlanSource::AdHoc,
                ..Default::default()
            })
            .unwrap();

        let base = Utc::now() - Duration::minutes(10);
        db.start_task(&t1.id, base).unwrap();
        db.start_task(&t2.id, base + Duration::seconds(180)).unwrap();

        let t1_after = db.get_task(&t1.id).unwrap();
        let t2_after = db.get_task(&t2.id).unwrap();
        assert_eq!(t1_after.status, TaskStatus::Paused);
        assert_eq!(t1_after.actual_seconds, 180);
        assert_eq!(t2_after.status, TaskStatus::InProgress);

        let switches = db.list_task_switches(10).unwrap();
        assert_eq!(switches.len(), 2);
        assert_eq!(switches[0].from_task_id.as_deref(), Some(t1.id.as_str()));
        assert_eq!(switches[0].to_task_id.as_deref(), Some(t2.id.as_str()));
    }

    #[test]
    fn sleep_gap_does_not_inflate_focus_time() {
        let mut db = Database::open_in_memory().unwrap();
        let task = db
            .create_task(CreateTaskInput {
                title: "复习概率论".into(),
                planned_date: Some(today_local_str()),
                ..Default::default()
            })
            .unwrap();

        let t0 = Utc::now() - Duration::hours(5);
        db.start_task(&task.id, t0).unwrap();
        for step in [2, 4, 6, 8, 10, 12] {
            assert!(db
                .heartbeat_or_settle_active_timer(t0 + Duration::minutes(step), 180, "sleep_gap")
                .unwrap()
                .is_none());
        }
        let notice = db
            .heartbeat_or_settle_active_timer(t0 + Duration::hours(5), 180, "sleep_gap")
            .unwrap()
            .expect("should settle on large gap");
        assert_eq!(notice.settled_seconds, 12 * 60);
        assert_eq!(db.get_task(&task.id).unwrap().actual_seconds, 12 * 60);
    }

    #[test]
    fn ai_tasks_never_interfere_with_human_timer() {
        let mut db = Database::open_in_memory().unwrap();
        let t0 = Utc::now() - Duration::minutes(5);
        let task = db
            .create_task(CreateTaskInput {
                title: "设计关卡".into(),
                planned_date: Some(today_local_str()),
                ..Default::default()
            })
            .unwrap();
        db.start_task(&task.id, t0).unwrap();
        db.create_ai_task(CreateAiTaskInput {
            title: "优化存档系统".into(),
            agent_name: "Codex".into(),
            project_name: "MyGame".into(),
            status: AiTaskStatus::Running,
            task_id: None,
            project_path: None,
            result_note: None,
            result_url: None,
        })
        .unwrap();

        db.activate_enough_for_today(t0 + Duration::seconds(120))
            .unwrap();
        assert_eq!(db.get_task(&task.id).unwrap().status, TaskStatus::Paused);
        assert_eq!(db.list_ai_tasks(true).unwrap()[0].status, AiTaskStatus::Running);
        db.undo_enough_for_today(t0 + Duration::seconds(200), true)
            .unwrap();
        assert_eq!(db.get_task(&task.id).unwrap().status, TaskStatus::InProgress);
    }

    #[test]
    fn sample_seed_import_is_idempotent_and_preserves_user_edits_and_date_lifecycle() {
        let mut db = Database::open_in_memory().unwrap();
        let today = today_local_str();
        let r1 = db.import_real_initial_tasks(true).unwrap();
        assert_eq!(r1.inserted, 12);
        assert!(!r1.already_completed_once);

        // User edits sample task #2 title.
        let all = db.list_tasks(&TaskFilter::default()).unwrap();
        let article = all.iter().find(|t| t.title.contains("博客")).unwrap().clone();
        db.update_task(UpdateTaskInput {
            id: article.id.clone(),
            title: Some("撰写技术博客（已修改）".into()),
            ..Default::default()
        })
        .unwrap();

        // Repeated explicit import must NOT duplicate or overwrite user edits.
        let r2 = db.import_real_initial_tasks(false).unwrap();
        assert_eq!(r2.inserted, 0);
        assert_eq!(r2.skipped_existing, 12);
        assert_eq!(db.get_task(&article.id).unwrap().title, "撰写技术博客（已修改）");

        // On runtime today, exactly 3 planned tasks belong to today; deferred project #12 is isolated!
        let today_date = NaiveDate::parse_from_str(&today, "%Y-%m-%d").unwrap();
        let c_today = FixedClock::from_local_ymd_hms(
            today_date.year(),
            today_date.month(),
            today_date.day(),
            18,
            0,
            0,
        );
        let snap_today = db
            .build_snapshot_at(c_today.now_utc(), c_today.now_local(), None, None)
            .unwrap();
        assert_eq!(snap_today.today_remaining_count, 3);
        assert_eq!(snap_today.deferred_tasks.len(), 1);
        assert!(snap_today.deferred_tasks[0].title.contains("多平台"));
        assert!(!snap_today.pool_tasks.iter().any(|t| t.title.contains("多平台")));

        // On next day, previous day's daily plans MUST NOT be shown as today's plan!
        let next_day = today_date + Duration::days(1);
        let c_next = FixedClock::from_local_ymd_hms(
            next_day.year(),
            next_day.month(),
            next_day.day(),
            9,
            0,
            0,
        );
        let snap_next = db
            .build_snapshot_at(c_next.now_utc(), c_next.now_local(), None, None)
            .unwrap();
        assert_eq!(snap_next.today_remaining_count, 0);
        assert_eq!(snap_next.carry_over_tasks.len(), 3);
        assert!(snap_next
            .carry_over_tasks
            .iter()
            .all(|t| t.time_state == TimeState::NeedsReschedule));

        // Existing user DB with non-seed tasks must NOT auto-receive sample tasks.
        let mut db_existing = Database::open_in_memory().unwrap();
        db_existing
            .create_task(CreateTaskInput {
                title: "已有用户任务".into(),
                ..Default::default()
            })
            .unwrap();
        let r_skip = db_existing.import_real_initial_tasks(true).unwrap();
        assert_eq!(r_skip.inserted, 0);
        assert!(r_skip.already_completed_once);
    }

    #[test]
    fn subtasks_stay_nested_and_inbox_never_inflates_today_count() {
        let mut db = Database::open_in_memory().unwrap();
        let today = today_local_str();
        let parent = db
            .create_task(CreateTaskInput {
                title: "制作大学生 AI 指南视频".into(),
                task_type: TaskType::Task,
                ..Default::default()
            })
            .unwrap();
        let sub1 = db
            .create_task(CreateTaskInput {
                title: "收集资料".into(),
                parent_task_id: Some(parent.id.clone()),
                ..Default::default()
            })
            .unwrap();
        db.create_task(CreateTaskInput {
            title: "撰写脚本".into(),
            parent_task_id: Some(parent.id.clone()),
            ..Default::default()
        })
        .unwrap();

        db.create_inbox_item("突然想到的新机制点子", "").unwrap();

        let snap = db.build_snapshot(Utc::now(), None, None).unwrap();
        assert_eq!(snap.pool_tasks.len(), 1); // Only parent visible in pool!
        assert_eq!(snap.subtask_counts.get(&parent.id), Some(&(0, 2)));
        assert_eq!(snap.today_remaining_count, 0); // Inbox & unscheduled subtasks excluded!
        assert_eq!(snap.inbox_open_count, 1);

        // Schedule ONLY subtask 1 to today.
        db.update_task(UpdateTaskInput {
            id: sub1.id.clone(),
            planned_date: Some(Some(today)),
            ..Default::default()
        })
        .unwrap();
        let snap2 = db.build_snapshot(Utc::now(), None, None).unwrap();
        assert_eq!(snap2.today_remaining_count, 1);
    }

    #[test]
    fn recurring_task_materializes_once_per_day() {
        let db = Database::open_in_memory().unwrap();
        db.create_task(CreateTaskInput {
            title: "晚间整理笔记".into(),
            task_type: TaskType::RecurringTask,
            planned_date: Some("2026-12-22".into()),
            recurrence_rule: Some("daily".into()),
            ..Default::default()
        })
        .unwrap();
        let target = NaiveDate::from_ymd_opt(2026, 12, 23).unwrap();
        assert_eq!(db.materialize_recurring_tasks(target).unwrap(), 1);
        assert_eq!(db.materialize_recurring_tasks(target).unwrap(), 0);
    }

    #[test]
    fn backup_roundtrip_and_markdown_export() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("test.db");
        let db = Database::open(&db_path).unwrap();
        assert_eq!(db.schema_version().unwrap(), 2);
        db.create_task(CreateTaskInput {
            title: "准备考试".into(),
            category_id: Some("学习".into()),
            planned_date: Some(today_local_str()),
            estimated_minutes: Some(45),
            ..Default::default()
        })
        .unwrap();
        db.create_inbox_item("周末试试新 shader", "").unwrap();

        let json_path = dir.path().join("backup.json");
        db.export_json_to_file(&json_path).unwrap();
        let md = db.export_markdown().unwrap();
        assert!(md.contains("准备考试"));
        assert!(md.contains("周末试试新 shader"));

        let mut db2 = Database::open_in_memory().unwrap();
        db2.import_json_from_file(&json_path).unwrap();
        assert_eq!(db2.list_tasks(&TaskFilter::default()).unwrap().len(), 1);
        assert_eq!(db2.list_inbox_items(false).unwrap().len(), 1);
    }

    #[test]
    fn corrupt_db_is_quarantined_without_silent_crash() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("littletick.db");
        std::fs::write(&db_path, b"not a valid sqlite database!!!").unwrap();

        let db = Database::open(&db_path).unwrap();
        assert!(db.recovery_notice.is_some());
        let files: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().to_string())
            .collect();
        assert!(files.iter().any(|f| f.contains(".corrupt-")));
    }

    #[test]
    fn v1_database_migrates_cleanly_to_v2_without_losing_tasks() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("v1.db");
        {
            let conn = rusqlite::Connection::open(&db_path).unwrap();
            conn.execute_batch(
                "CREATE TABLE schema_migrations (version INTEGER PRIMARY KEY, applied_at TEXT NOT NULL);
                 INSERT INTO schema_migrations VALUES (1, '2026-12-22T00:00:00Z');
                 CREATE TABLE app_meta (key TEXT PRIMARY KEY, value TEXT NOT NULL, updated_at TEXT NOT NULL);
                 CREATE TABLE categories (id TEXT PRIMARY KEY, name TEXT NOT NULL UNIQUE, color TEXT NOT NULL, is_default INTEGER NOT NULL DEFAULT 0, sort_order INTEGER NOT NULL DEFAULT 0);
                 INSERT INTO categories VALUES ('cat_daily', '日常', '#93C5FD', 1, 10);
                 CREATE TABLE tasks (
                    id TEXT PRIMARY KEY, title TEXT NOT NULL, description TEXT NOT NULL DEFAULT '',
                    category_id TEXT NOT NULL, priority TEXT NOT NULL DEFAULT 'medium', status TEXT NOT NULL DEFAULT 'todo',
                    plan_source TEXT NOT NULL DEFAULT 'planned', execution_type TEXT NOT NULL DEFAULT 'human',
                    planned_date TEXT, due_at TEXT, estimated_minutes INTEGER, actual_seconds INTEGER NOT NULL DEFAULT 0,
                    reminder_muted INTEGER NOT NULL DEFAULT 0, created_at TEXT NOT NULL, updated_at TEXT NOT NULL,
                    completed_at TEXT, deleted_at TEXT, sort_order INTEGER NOT NULL DEFAULT 0
                 );
                 INSERT INTO tasks(id, title, category_id, created_at, updated_at) VALUES ('old1', '旧版本任务', 'cat_daily', '2026-12-22T00:00:00Z', '2026-12-22T00:00:00Z');
                 CREATE TABLE time_entries (id TEXT PRIMARY KEY, task_id TEXT NOT NULL, task_title TEXT NOT NULL, category_id TEXT NOT NULL, plan_source TEXT NOT NULL DEFAULT 'planned', started_at TEXT NOT NULL, ended_at TEXT, last_heartbeat_at TEXT NOT NULL, duration_seconds INTEGER NOT NULL DEFAULT 0, is_manual INTEGER NOT NULL DEFAULT 0, note TEXT NOT NULL DEFAULT '');
                 CREATE TABLE ai_tasks (id TEXT PRIMARY KEY, task_id TEXT, title TEXT NOT NULL, agent_name TEXT NOT NULL, project_name TEXT NOT NULL DEFAULT '', status TEXT NOT NULL DEFAULT 'queued', started_at TEXT, completed_at TEXT, updated_at TEXT NOT NULL, project_path TEXT, result_note TEXT, result_url TEXT, created_at TEXT NOT NULL);
                 CREATE TABLE plan_changes (id TEXT PRIMARY KEY, entity_type TEXT NOT NULL, entity_id TEXT NOT NULL, change_type TEXT NOT NULL, summary TEXT NOT NULL, created_at TEXT NOT NULL);
                 CREATE TABLE app_usage (id TEXT PRIMARY KEY, app_name TEXT NOT NULL, started_at TEXT NOT NULL, ended_at TEXT NOT NULL, duration_seconds INTEGER NOT NULL);"
            ).unwrap();
        }
        let db = Database::open(&db_path).unwrap();
        assert_eq!(db.schema_version().unwrap(), 2);
        let old = db.get_task("old1").unwrap();
        assert_eq!(old.title, "旧版本任务");
        assert_eq!(old.task_type, TaskType::Task);
    }
}
