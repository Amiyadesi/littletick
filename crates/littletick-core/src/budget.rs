use chrono::{DateTime, Local, NaiveTime};

use crate::models::{BudgetSettings, DailyBudgetSummary, PlanSource, Task, TaskStatus};

pub fn compute_daily_budget(
    today_date: &str,
    now_local: DateTime<Local>,
    settings: &BudgetSettings,
    today_tasks: &[Task],
    actual_today_seconds: i64,
    active_task_id: Option<&str>,
    active_running_segment_seconds: i64,
) -> DailyBudgetSummary {
    let mut planned_remaining_minutes: i64 = 0;
    let mut ad_hoc_remaining_minutes: i64 = 0;

    for task in today_tasks {
        if task.execution_type != crate::models::ExecutionType::Human {
            continue;
        }
        if !matches!(
            task.status,
            TaskStatus::Todo | TaskStatus::InProgress | TaskStatus::Paused | TaskStatus::Waiting
        ) {
            continue;
        }
        let Some(est) = task.estimated_minutes else {
            continue;
        };
        if est <= 0 {
            continue;
        }
        let live_seconds = if active_task_id == Some(task.id.as_str()) {
            task.actual_seconds + active_running_segment_seconds
        } else {
            task.actual_seconds
        };
        let spent_minutes = (live_seconds + 59) / 60;
        let remain = (est - spent_minutes).max(0);
        match task.plan_source {
            PlanSource::Planned => planned_remaining_minutes += remain,
            PlanSource::AdHoc => ad_hoc_remaining_minutes += remain,
        }
    }

    let total_actual_seconds = actual_today_seconds.max(0);
    let actual_minutes = total_actual_seconds / 60;

    let (total_budget_minutes, remaining_available_minutes) = if settings.mode == "end_time" {
        let end_time = NaiveTime::parse_from_str(&settings.work_end_time, "%H:%M")
            .unwrap_or_else(|_| NaiveTime::from_hms_opt(22, 0, 0).expect("valid fallback time"));
        let now_time = now_local.time();
        let rem_secs = (end_time - now_time).num_seconds().max(0);
        let rem_mins = rem_secs / 60;
        (actual_minutes + rem_mins, rem_mins)
    } else {
        let total = settings.daily_minutes.max(0);
        let rem = (total - actual_minutes).max(0);
        (total, rem)
    };

    let demand = planned_remaining_minutes + ad_hoc_remaining_minutes;
    let over_budget_minutes = (demand - remaining_available_minutes).max(0);

    DailyBudgetSummary {
        date: today_date.to_string(),
        mode: settings.mode.clone(),
        total_budget_minutes,
        planned_remaining_minutes,
        ad_hoc_remaining_minutes,
        actual_today_seconds: total_actual_seconds,
        remaining_available_minutes,
        over_budget_minutes,
        is_over_budget: over_budget_minutes > 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{ExecutionType, Priority};
    use chrono::TimeZone;

    fn sample_task(id: &str, source: PlanSource, est: i64, actual_secs: i64, status: TaskStatus) -> Task {
        Task {
            id: id.to_string(),
            title: id.to_string(),
            description: String::new(),
            category_id: "cat_dev".to_string(),
            priority: Priority::Medium,
            status,
            plan_source: source,
            execution_type: ExecutionType::Human,
            planned_date: Some("2026-12-22".to_string()),
            due_at: None,
            estimated_minutes: Some(est),
            estimated_minutes_max: None,
            actual_seconds: actual_secs,
            reminder_muted: false,
            created_at: String::new(),
            updated_at: String::new(),
            completed_at: None,
            deleted_at: None,
            sort_order: 0,
            task_type: crate::models::TaskType::DailyPlan,
            scheduled_start: None,
            scheduled_end: None,
            deadline: None,
            expires_at: None,
            review_at: None,
            recurrence_rule: None,
            parent_task_id: None,
            deferred_until: None,
            is_deferred: false,
            completion_policy: "manual".to_string(),
            is_today_focus: false,
            focus_date: None,
            seed_key: None,
            related_task_ids: Vec::new(),
            recurrence_source_id: None,
            recurrence_instance_date: None,
            time_state: crate::models::TimeState::NotStarted,
        }
    }

    #[test]
    fn computes_over_budget_in_duration_mode() {
        let now = Local.with_ymd_and_hms(2026, 12, 22, 14, 0, 0).unwrap();
        let settings = BudgetSettings {
            mode: "duration".to_string(),
            daily_minutes: 120,
            work_end_time: "22:00".to_string(),
        };
        let tasks = vec![
            sample_task("p1", PlanSource::Planned, 90, 0, TaskStatus::Todo),
            sample_task("a1", PlanSource::AdHoc, 60, 0, TaskStatus::Todo),
        ];
        let summary = compute_daily_budget("2026-12-22", now, &settings, &tasks, 30 * 60, None, 0);
        assert_eq!(summary.planned_remaining_minutes, 90);
        assert_eq!(summary.ad_hoc_remaining_minutes, 60);
        assert_eq!(summary.remaining_available_minutes, 90);
        assert_eq!(summary.over_budget_minutes, 60);
        assert!(summary.is_over_budget);
    }

    #[test]
    fn ignores_completed_and_ai_tasks() {
        let now = Local.with_ymd_and_hms(2026, 12, 22, 14, 0, 0).unwrap();
        let settings = BudgetSettings::default();
        let mut ai = sample_task("ai1", PlanSource::AdHoc, 120, 0, TaskStatus::Todo);
        ai.execution_type = ExecutionType::Ai;
        let tasks = vec![
            sample_task("done", PlanSource::Planned, 60, 60 * 60, TaskStatus::Completed),
            ai,
        ];
        let summary = compute_daily_budget("2026-12-22", now, &settings, &tasks, 3600, None, 0);
        assert_eq!(summary.planned_remaining_minutes, 0);
        assert_eq!(summary.ad_hoc_remaining_minutes, 0);
        assert!(!summary.is_over_budget);
    }
}
