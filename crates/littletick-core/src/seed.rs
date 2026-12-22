use chrono::Utc;
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::db::Database;
use crate::error::Result;
use crate::models::{ExecutionType, PlanSource, Priority, TaskStatus, TaskType};

pub const SEED_META_KEY: &str = "seed_import_samples_v1";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SeedImportReport {
    pub inserted: usize,
    pub skipped_existing: usize,
    pub already_completed_once: bool,
}

struct SeedSpec<'a> {
    seed_key: &'a str,
    title: &'a str,
    description: &'a str,
    category_name: &'a str,
    category_color: &'a str,
    task_type: TaskType,
    status: TaskStatus,
    priority: Priority,
    plan_source: PlanSource,
    planned_date: Option<&'a str>,
    est_min: Option<i64>,
    est_max: Option<i64>,
    is_deferred: bool,
    reminder_muted: bool,
    completion_policy: &'a str,
    related_seed_keys: &'a [&'a str],
    sort_order: i64,
}

/// Generic sample tasks illustrating every LittleTick lifecycle type without embedding personal user data.
const SAMPLE_SEED_SPECS: &[SeedSpec<'static>] = &[
    SeedSpec {
        seed_key: "sample_daily_01_walk",
        title: "傍晚散步与拉伸",
        description: "无惩罚日常恢复习惯示例。",
        category_name: "日常生活",
        category_color: "#93C5FD",
        task_type: TaskType::DailyPlan,
        status: TaskStatus::Todo,
        priority: Priority::Medium,
        plan_source: PlanSource::Planned,
        planned_date: None, // Assigned dynamically to runtime local today only on fresh first import.
        est_min: Some(20),
        est_max: None,
        is_deferred: false,
        reminder_muted: false,
        completion_policy: "no_penalty_habit",
        related_seed_keys: &[],
        sort_order: 10,
    },
    SeedSpec {
        seed_key: "sample_daily_02_article",
        title: "撰写技术博客草稿",
        description: "示例文章任务：梳理主题结构、配图与要点。",
        category_name: "文章创作",
        category_color: "#F9A8D4",
        task_type: TaskType::DailyPlan,
        status: TaskStatus::Todo,
        priority: Priority::Medium,
        plan_source: PlanSource::Planned,
        planned_date: None,
        est_min: Some(60),
        est_max: Some(90),
        is_deferred: false,
        reminder_muted: false,
        completion_policy: "manual",
        related_seed_keys: &[],
        sort_order: 20,
    },
    SeedSpec {
        seed_key: "sample_daily_03_vo",
        title: "录制短视频配音",
        description: "示例创作任务：分段录音并标注需要剪辑的口误。",
        category_name: "视频创作",
        category_color: "#C4B5FD",
        task_type: TaskType::DailyPlan,
        status: TaskStatus::Todo,
        priority: Priority::Medium,
        plan_source: PlanSource::Planned,
        planned_date: None,
        est_min: Some(30),
        est_max: Some(60),
        is_deferred: false,
        reminder_muted: false,
        completion_policy: "manual",
        related_seed_keys: &[],
        sort_order: 30,
    },
    SeedSpec {
        seed_key: "sample_pool_04_vlog",
        title: "剪辑并发布周末 Vlog",
        description: "",
        category_name: "视频创作",
        category_color: "#C4B5FD",
        task_type: TaskType::Task,
        status: TaskStatus::Unscheduled,
        priority: Priority::Medium,
        plan_source: PlanSource::Planned,
        planned_date: None,
        est_min: None,
        est_max: None,
        is_deferred: false,
        reminder_muted: false,
        completion_policy: "manual",
        related_seed_keys: &[],
        sort_order: 40,
    },
    SeedSpec {
        seed_key: "sample_pool_05_guide",
        title: "制作效率工具入门指南",
        description: "示例父任务：可拆解为资料收集、脚本、录制、剪辑、发布等子任务。",
        category_name: "视频创作",
        category_color: "#C4B5FD",
        task_type: TaskType::Task,
        status: TaskStatus::Unscheduled,
        priority: Priority::Medium,
        plan_source: PlanSource::Planned,
        planned_date: None,
        est_min: None,
        est_max: None,
        is_deferred: false,
        reminder_muted: false,
        completion_policy: "manual",
        related_seed_keys: &[],
        sort_order: 50,
    },
    SeedSpec {
        seed_key: "sample_goal_06_portfolio",
        title: "持续维护个人作品集",
        description: "长期目标示例：不自动出现在今日待办中。",
        category_name: "作品宣发",
        category_color: "#FDBA74",
        task_type: TaskType::Goal,
        status: TaskStatus::Unscheduled,
        priority: Priority::Medium,
        plan_source: PlanSource::Planned,
        planned_date: None,
        est_min: None,
        est_max: None,
        is_deferred: false,
        reminder_muted: false,
        completion_policy: "manual",
        related_seed_keys: &[],
        sort_order: 60,
    },
    SeedSpec {
        seed_key: "sample_pool_07_playtest_a",
        title: "试玩独立游戏原型 A 并记录反馈",
        description: "体验核心玩法并列出改进项。",
        category_name: "游戏开发",
        category_color: "#6EE7B7",
        task_type: TaskType::Task,
        status: TaskStatus::Unscheduled,
        priority: Priority::Medium,
        plan_source: PlanSource::Planned,
        planned_date: None,
        est_min: None,
        est_max: None,
        is_deferred: false,
        reminder_muted: false,
        completion_policy: "manual",
        related_seed_keys: &[],
        sort_order: 70,
    },
    SeedSpec {
        seed_key: "sample_goal_08_ai_tasks",
        title: "根据试玩反馈拆分 AI 辅助开发任务",
        description: "关联原型试玩记录。",
        category_name: "游戏开发",
        category_color: "#6EE7B7",
        task_type: TaskType::Goal,
        status: TaskStatus::Unscheduled,
        priority: Priority::Medium,
        plan_source: PlanSource::Planned,
        planned_date: None,
        est_min: None,
        est_max: None,
        is_deferred: false,
        reminder_muted: false,
        completion_policy: "manual",
        related_seed_keys: &["sample_pool_07_playtest_a"],
        sort_order: 80,
    },
    SeedSpec {
        seed_key: "sample_goal_09_exam",
        title: "课程复习计划",
        description: "具体日期可按个人安排补充。",
        category_name: "学习",
        category_color: "#A78BFA",
        task_type: TaskType::Goal,
        status: TaskStatus::Unscheduled,
        priority: Priority::High,
        plan_source: PlanSource::Planned,
        planned_date: None,
        est_min: None,
        est_max: None,
        is_deferred: false,
        reminder_muted: false,
        completion_policy: "manual",
        related_seed_keys: &[],
        sort_order: 90,
    },
    SeedSpec {
        seed_key: "sample_goal_10_gaming",
        title: "留出自由玩游戏的时间",
        description: "休息与娱乐也是正式事项。",
        category_name: "娱乐",
        category_color: "#C4B5FD",
        task_type: TaskType::Goal,
        status: TaskStatus::Unscheduled,
        priority: Priority::Medium,
        plan_source: PlanSource::Planned,
        planned_date: None,
        est_min: None,
        est_max: None,
        is_deferred: false,
        reminder_muted: true,
        completion_policy: "no_penalty_habit",
        related_seed_keys: &[],
        sort_order: 100,
    },
    SeedSpec {
        seed_key: "sample_goal_11_sleep",
        title: "保证正常睡眠与休息",
        description: "不设置强制签到及失败惩罚。",
        category_name: "生活",
        category_color: "#5EEAD4",
        task_type: TaskType::Goal,
        status: TaskStatus::Unscheduled,
        priority: Priority::Medium,
        plan_source: PlanSource::Planned,
        planned_date: None,
        est_min: None,
        est_max: None,
        is_deferred: false,
        reminder_muted: true,
        completion_policy: "no_penalty_habit",
        related_seed_keys: &[],
        sort_order: 110,
    },
    SeedSpec {
        seed_key: "sample_proj_12_workflow",
        title: "整合多平台内容发布工作流",
        description: "长期项目示例（默认暂缓）：待需要时再开启，不会主动提醒或挤占今日计划。",
        category_name: "自动化",
        category_color: "#94A3B8",
        task_type: TaskType::Goal,
        status: TaskStatus::Waiting,
        priority: Priority::Low,
        plan_source: PlanSource::Planned,
        planned_date: None,
        est_min: None,
        est_max: None,
        is_deferred: true,
        reminder_muted: true,
        completion_policy: "manual",
        related_seed_keys: &[],
        sort_order: 120,
    },
];

impl Database {
    /// Idempotently imports generic sample tasks for new users.
    /// When `only_on_first_run` is true, skips if already run OR if the database already contains tasks
    /// so existing personal databases are never altered or polluted.
    pub fn import_real_initial_tasks(&mut self, only_on_first_run: bool) -> Result<SeedImportReport> {
        let already_done: Option<String> = self
            .conn
            .query_row(
                "SELECT value FROM app_meta WHERE key = ?1",
                [SEED_META_KEY],
                |r| r.get(0),
            )
            .optional()?;
        let existing_tasks: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM tasks", [], |r| r.get(0))
            .unwrap_or(0);
        if only_on_first_run && (already_done.is_some() || existing_tasks > 0) {
            return Ok(SeedImportReport {
                inserted: 0,
                skipped_existing: 0,
                already_completed_once: already_done.is_some() || existing_tasks > 0,
            });
        }

        let today_str = crate::repo::today_local_str();
        let now = Utc::now().to_rfc3339();
        let tx = self.conn.transaction()?;

        let mut cat_sort = 100_i64;
        for spec in SAMPLE_SEED_SPECS {
            let exists: Option<String> = tx
                .query_row(
                    "SELECT id FROM categories WHERE name = ?1",
                    [spec.category_name],
                    |r| r.get(0),
                )
                .optional()?;
            if exists.is_none() {
                tx.execute(
                    "INSERT INTO categories(id, name, color, is_default, sort_order) VALUES (?1, ?2, ?3, 0, ?4)",
                    params![
                        format!("cat_seed_{}", Uuid::new_v4().simple()),
                        spec.category_name,
                        spec.category_color,
                        cat_sort
                    ],
                )?;
                cat_sort += 10;
            }
        }

        let mut id_by_seed = std::collections::HashMap::<String, String>::new();
        let mut inserted = 0_usize;
        let mut skipped_existing = 0_usize;

        for spec in SAMPLE_SEED_SPECS {
            let existing_id: Option<String> = tx
                .query_row(
                    "SELECT id FROM tasks WHERE seed_key = ?1",
                    [spec.seed_key],
                    |r| r.get(0),
                )
                .optional()?;
            if let Some(eid) = existing_id {
                id_by_seed.insert(spec.seed_key.to_string(), eid);
                skipped_existing += 1;
                continue;
            }

            let cat_id: String = tx.query_row(
                "SELECT id FROM categories WHERE name = ?1",
                [spec.category_name],
                |r| r.get(0),
            )?;
            let id = format!("seed_{}", spec.seed_key);
            let planned_date = if spec.task_type == TaskType::DailyPlan {
                spec.planned_date.or(Some(today_str.as_str()))
            } else {
                spec.planned_date
            };
            tx.execute(
                "INSERT INTO tasks(
                    id, title, description, category_id, priority, status, plan_source,
                    execution_type, planned_date, due_at, estimated_minutes, estimated_minutes_max,
                    actual_seconds, reminder_muted, created_at, updated_at, completed_at, deleted_at,
                    sort_order, task_type, is_deferred, completion_policy, is_today_focus,
                    focus_date, seed_key, related_task_ids
                ) VALUES (
                    ?1, ?2, ?3, ?4, ?5, ?6, ?7,
                    ?8, ?9, NULL, ?10, ?11,
                    0, ?12, ?13, ?13, NULL, NULL,
                    ?14, ?15, ?16, ?17, 0,
                    NULL, ?18, '[]'
                )",
                params![
                    id,
                    spec.title,
                    spec.description,
                    cat_id,
                    spec.priority.as_str(),
                    spec.status.as_str(),
                    spec.plan_source.as_str(),
                    ExecutionType::Human.as_str(),
                    planned_date,
                    spec.est_min,
                    spec.est_max,
                    spec.reminder_muted as i64,
                    now,
                    spec.sort_order,
                    spec.task_type.as_str(),
                    spec.is_deferred as i64,
                    spec.completion_policy,
                    spec.seed_key
                ],
            )?;
            id_by_seed.insert(spec.seed_key.to_string(), id);
            inserted += 1;
        }

        for spec in SAMPLE_SEED_SPECS {
            if spec.related_seed_keys.is_empty() {
                continue;
            }
            if let Some(tid) = id_by_seed.get(spec.seed_key) {
                let current_rel: String = tx.query_row(
                    "SELECT COALESCE(related_task_ids, '[]') FROM tasks WHERE id = ?1",
                    [tid],
                    |r| r.get(0),
                )?;
                if current_rel == "[]" {
                    let ids: Vec<String> = spec
                        .related_seed_keys
                        .iter()
                        .filter_map(|k| id_by_seed.get(*k).cloned())
                        .collect();
                    let json = serde_json::to_string(&ids)?;
                    tx.execute(
                        "UPDATE tasks SET related_task_ids = ?1 WHERE id = ?2",
                        params![json, tid],
                    )?;
                }
            }
        }

        tx.execute(
            "INSERT INTO app_meta(key, value, updated_at) VALUES (?1, ?2, ?3)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
            params![SEED_META_KEY, "done", now],
        )?;
        tx.commit()?;

        if inserted > 0 {
            let _ = self.log_plan_change(
                "seed",
                SEED_META_KEY,
                "imported",
                &format!("已幂等导入 {inserted} 项示例任务"),
            );
        }

        Ok(SeedImportReport {
            inserted,
            skipped_existing,
            already_completed_once: already_done.is_some(),
        })
    }
}
