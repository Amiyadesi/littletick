use chrono::{DateTime, Datelike, Duration, Local, NaiveDate, Utc};
use serde::{Deserialize, Serialize};

use crate::models::{Task, TaskStatus, TaskType, TimeState};

/// Injectable clock trait so lifecycle rules never rely on hardcoded dates in business logic.
pub trait Clock: Send + Sync {
    fn now_utc(&self) -> DateTime<Utc>;
    fn now_local(&self) -> DateTime<Local> {
        self.now_utc().with_timezone(&Local)
    }
    fn today_local(&self) -> NaiveDate {
        self.now_local().date_naive()
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now_utc(&self) -> DateTime<Utc> {
        Utc::now()
    }
}

#[derive(Debug, Clone, Copy)]
pub struct FixedClock {
    pub utc: DateTime<Utc>,
}

impl FixedClock {
    pub fn new(utc: DateTime<Utc>) -> Self {
        Self { utc }
    }

    pub fn from_local_ymd_hms(y: i32, m: u32, d: u32, hh: u32, mm: u32, ss: u32) -> Self {
        use chrono::TimeZone;
        let naive = NaiveDate::from_ymd_opt(y, m, d)
            .and_then(|dt| dt.and_hms_opt(hh, mm, ss))
            .expect("valid fixed clock datetime");
        let local = Local
            .from_local_datetime(&naive)
            .earliest()
            .expect("valid local datetime");
        Self {
            utc: local.with_timezone(&Utc),
        }
    }
}

impl Clock for FixedClock {
    fn now_utc(&self) -> DateTime<Utc> {
        self.utc
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TimeAlertWeight {
    High,
    Medium,
    Low,
    Suppressed,
}

fn parse_rfc3339(s: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(s)
        .ok()
        .map(|dt| dt.with_timezone(&Utc))
}

fn parse_date(s: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(s, "%Y-%m-%d").ok()
}

/// Computes the time-awareness state strictly from real wall time and task type.
/// Never mutates or confuses user-chosen completion `status`.
pub fn compute_time_state(
    task: &Task,
    now_utc: DateTime<Utc>,
    today_local: NaiveDate,
) -> TimeState {
    // Completed/archived tasks are still tracked cleanly; deferred tasks stay quiet until lifted.
    if task.status == TaskStatus::Completed || task.status == TaskStatus::Archived {
        return TimeState::NotStarted;
    }

    if task.is_deferred {
        return TimeState::Deferred;
    }
    if let Some(def_until) = &task.deferred_until {
        if let Some(dt) = parse_date(def_until) {
            if dt > today_local {
                return TimeState::Deferred;
            }
        } else if let Some(dt) = parse_rfc3339(def_until) {
            if dt > now_utc {
                return TimeState::Deferred;
            }
        }
    }

    // 1. ExpiringTask: once expires_at passes -> expired (never silently marked completed).
    if let Some(exp) = task.expires_at.as_deref().and_then(parse_rfc3339) {
        if now_utc > exp {
            return TimeState::Expired;
        }
    }

    // 2. Fixed Event window.
    if task.task_type == TaskType::Event {
        let start = task.scheduled_start.as_deref().and_then(parse_rfc3339);
        let end = task.scheduled_end.as_deref().and_then(parse_rfc3339);
        if let Some(end_dt) = end {
            if now_utc > end_dt {
                return TimeState::Expired;
            }
        }
        if let Some(start_dt) = start {
            if now_utc >= start_dt {
                return TimeState::ActiveWindow;
            }
            if start_dt - now_utc <= Duration::minutes(60) {
                return TimeState::StartingSoon;
            }
            return TimeState::NotStarted;
        }
    }

    // 3. Explicit deadline check for non-expired open items (never invent deadlines!).
    let explicit_deadline = task
        .deadline
        .as_deref()
        .or(task.due_at.as_deref())
        .and_then(parse_rfc3339);
    if let Some(dl) = explicit_deadline {
        if now_utc > dl {
            return TimeState::Overdue;
        }
        if dl - now_utc <= Duration::minutes(60) {
            return TimeState::StartingSoon;
        }
    }

    // 4. Scheduled start window for non-event tasks.
    if let Some(start_dt) = task.scheduled_start.as_deref().and_then(parse_rfc3339) {
        let end_opt = task.scheduled_end.as_deref().and_then(parse_rfc3339);
        if let Some(end_dt) = end_opt {
            if now_utc >= start_dt && now_utc <= end_dt {
                return TimeState::ActiveWindow;
            }
            if now_utc > end_dt {
                return TimeState::NeedsReschedule;
            }
        } else if now_utc >= start_dt {
            return TimeState::ActiveWindow;
        }
        if start_dt - now_utc <= Duration::minutes(60) {
            return TimeState::StartingSoon;
        }
    }

    // 5. DailyPlan crossing midnight -> needs_reschedule (NEVER shown as today's plan!).
    if let Some(planned_str) = &task.planned_date {
        if let Some(planned_date) = parse_date(planned_str) {
            if planned_date < today_local {
                return match task.task_type {
                    TaskType::DailyPlan => TimeState::NeedsReschedule,
                    TaskType::Goal => TimeState::NotStarted,
                    _ => TimeState::NeedsReschedule,
                };
            }
            if planned_date == today_local {
                return TimeState::ActiveWindow;
            }
        }
    }

    // 6. ExpiringTask that hasn't expired yet is currently valid.
    if task.task_type == TaskType::ExpiringTask && task.expires_at.is_some() {
        return TimeState::ActiveWindow;
    }

    // 7. Active manual timer makes any open task currently active.
    if task.status == TaskStatus::InProgress {
        return TimeState::ActiveWindow;
    }

    TimeState::NotStarted
}

/// Evaluates whether a recurring task template should produce an instance for `date`.
/// Supported rules:
/// - `daily`
/// - `weekdays` (Mon-Fri)
/// - `weekends` (Sat-Sun)
/// - `weekly:1,3,5` (1=Mon .. 7=Sun)
/// - `every:Nd` (relative to template `planned_date` or `created_at` local date)
pub fn recurrence_matches_date(
    rule: &str,
    anchor_date: NaiveDate,
    target_date: NaiveDate,
) -> bool {
    if target_date < anchor_date {
        return false;
    }
    let clean = rule.trim().to_ascii_lowercase();
    if clean == "daily" {
        return true;
    }
    let weekday_num = target_date.weekday().number_from_monday(); // 1..=7
    if clean == "weekdays" {
        return (1..=5).contains(&weekday_num);
    }
    if clean == "weekends" {
        return weekday_num == 6 || weekday_num == 7;
    }
    if let Some(list) = clean.strip_prefix("weekly:") {
        return list
            .split(',')
            .filter_map(|s| s.trim().parse::<u32>().ok())
            .any(|d| d == weekday_num);
    }
    if let Some(rest) = clean.strip_prefix("every:") {
        if let Some(num_str) = rest.strip_suffix('d') {
            if let Ok(step) = num_str.trim().parse::<i64>() {
                if step >= 1 {
                    let days = (target_date - anchor_date).num_days();
                    return days >= 0 && days % step == 0;
                }
            }
        }
    }
    false
}

/// Adaptive reminder weighting derived from task type, time state, and policy.
/// Never applies punitive reminders to rest/sleep/free-gaming habits.
pub fn reminder_weight(task: &Task, time_state: TimeState, today_str: &str) -> TimeAlertWeight {
    if task.reminder_muted
        || task.status == TaskStatus::Completed
        || task.status == TaskStatus::Archived
    {
        return TimeAlertWeight::Suppressed;
    }
    if task.completion_policy == "no_penalty_habit" {
        return TimeAlertWeight::Suppressed;
    }
    if matches!(time_state, TimeState::Deferred | TimeState::Expired) {
        return TimeAlertWeight::Suppressed;
    }
    if task.task_type == TaskType::Event && time_state == TimeState::StartingSoon {
        return TimeAlertWeight::High;
    }
    if time_state == TimeState::Overdue || time_state == TimeState::StartingSoon {
        return TimeAlertWeight::High;
    }
    if task.is_today_focus && task.focus_date.as_deref() == Some(today_str) {
        return TimeAlertWeight::High;
    }
    if task.task_type == TaskType::Goal && task.planned_date.is_none() {
        return TimeAlertWeight::Low;
    }
    if task.status == TaskStatus::Waiting {
        return TimeAlertWeight::Low;
    }
    TimeAlertWeight::Medium
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{ExecutionType, PlanSource, Priority};
    use chrono::TimeZone;

    fn make_task(task_type: TaskType) -> Task {
        Task {
            id: "t1".into(),
            title: "sample".into(),
            description: String::new(),
            category_id: "cat_dev".into(),
            priority: Priority::Medium,
            status: TaskStatus::Todo,
            plan_source: PlanSource::Planned,
            execution_type: ExecutionType::Human,
            planned_date: None,
            due_at: None,
            estimated_minutes: None,
            estimated_minutes_max: None,
            actual_seconds: 0,
            reminder_muted: false,
            created_at: "2026-12-22T00:00:00Z".into(),
            updated_at: "2026-12-22T00:00:00Z".into(),
            completed_at: None,
            deleted_at: None,
            sort_order: 10,
            task_type,
            scheduled_start: None,
            scheduled_end: None,
            deadline: None,
            expires_at: None,
            review_at: None,
            recurrence_rule: None,
            parent_task_id: None,
            deferred_until: None,
            is_deferred: false,
            completion_policy: "manual".into(),
            is_today_focus: false,
            focus_date: None,
            seed_key: None,
            related_task_ids: Vec::new(),
            recurrence_source_id: None,
            recurrence_instance_date: None,
            time_state: TimeState::NotStarted,
        }
    }

    #[test]
    fn daily_plan_past_midnight_becomes_needs_reschedule() {
        let mut t = make_task(TaskType::DailyPlan);
        t.planned_date = Some("2026-12-22".into());
        let next_day = FixedClock::from_local_ymd_hms(2026, 12, 23, 9, 0, 0);
        assert_eq!(
            compute_time_state(&t, next_day.now_utc(), next_day.today_local()),
            TimeState::NeedsReschedule
        );
    }

    #[test]
    fn event_after_end_becomes_expired_not_completed() {
        let mut t = make_task(TaskType::Event);
        let start = Local.with_ymd_and_hms(2026, 12, 22, 14, 0, 0).unwrap();
        let end = Local.with_ymd_and_hms(2026, 12, 22, 15, 0, 0).unwrap();
        t.scheduled_start = Some(start.to_rfc3339());
        t.scheduled_end = Some(end.to_rfc3339());

        let soon = FixedClock::from_local_ymd_hms(2026, 12, 22, 13, 30, 0);
        assert_eq!(
            compute_time_state(&t, soon.now_utc(), soon.today_local()),
            TimeState::StartingSoon
        );

        let during = FixedClock::from_local_ymd_hms(2026, 12, 22, 14, 20, 0);
        assert_eq!(
            compute_time_state(&t, during.now_utc(), during.today_local()),
            TimeState::ActiveWindow
        );

        let after = FixedClock::from_local_ymd_hms(2026, 12, 22, 16, 0, 0);
        assert_eq!(
            compute_time_state(&t, after.now_utc(), after.today_local()),
            TimeState::Expired
        );
        assert_eq!(t.status, TaskStatus::Todo);
        assert_eq!(
            reminder_weight(&t, TimeState::Expired, "2026-12-22"),
            TimeAlertWeight::Suppressed
        );
    }

    #[test]
    fn no_penalty_habit_and_deferred_suppress_reminders() {
        let mut sleep = make_task(TaskType::Goal);
        sleep.completion_policy = "no_penalty_habit".into();
        assert_eq!(
            reminder_weight(&sleep, TimeState::NotStarted, "2026-12-22"),
            TimeAlertWeight::Suppressed
        );

        let mut deferred = make_task(TaskType::Goal);
        deferred.is_deferred = true;
        let clock = FixedClock::from_local_ymd_hms(2026, 12, 22, 18, 0, 0);
        let ts = compute_time_state(&deferred, clock.now_utc(), clock.today_local());
        assert_eq!(ts, TimeState::Deferred);
        assert_eq!(
            reminder_weight(&deferred, ts, "2026-12-22"),
            TimeAlertWeight::Suppressed
        );
    }

    #[test]
    fn recurrence_rules_match_accurately() {
        let anchor = NaiveDate::from_ymd_opt(2026, 12, 21).unwrap(); // Monday
        assert!(recurrence_matches_date("daily", anchor, anchor + Duration::days(3)));
        assert!(recurrence_matches_date("weekdays", anchor, anchor + Duration::days(4))); // Fri
        assert!(!recurrence_matches_date("weekdays", anchor, anchor + Duration::days(5))); // Sat
        assert!(recurrence_matches_date("weekly:1,3,5", anchor, anchor + Duration::days(2))); // Wed
        assert!(!recurrence_matches_date("weekly:1,3,5", anchor, anchor + Duration::days(1))); // Tue
        assert!(recurrence_matches_date("every:3d", anchor, anchor + Duration::days(6)));
        assert!(!recurrence_matches_date("every:3d", anchor, anchor + Duration::days(5)));
    }
}
