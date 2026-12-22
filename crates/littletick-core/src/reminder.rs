use std::collections::{HashMap, HashSet};

use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::i18n::{
    reminder_ai_done, reminder_ai_waiting, reminder_budget_overrun, reminder_due, reminder_idle,
    reminder_overrun, reminder_unstarted_planned, Locale,
};
use crate::lifecycle::{reminder_weight, TimeAlertWeight};
use crate::models::{
    ActiveTimerSnapshot, AiTask, AiTaskStatus, DailyBudgetSummary, PlanSource, ReminderKind,
    ReminderMessage, ReminderSettings, RestState, Task, TaskStatus, TaskType, TimeState,
};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ReminderRuntimeState {
    pub last_normal_sent_at: Option<String>,
    pub last_sent_by_key: HashMap<String, String>,
    pub notified_ai_updates: HashSet<String>,
    pub last_interaction_at: Option<String>,
}

pub struct ReminderEvalInput<'a> {
    pub now_utc: DateTime<Utc>,
    pub today_date: &'a str,
    pub locale: Locale,
    pub settings: &'a ReminderSettings,
    pub rest_state: &'a RestState,
    pub is_fullscreen: bool,
    pub active_timer: Option<&'a ActiveTimerSnapshot>,
    pub today_tasks: &'a [Task],
    pub attention_tasks: &'a [Task],
    pub ai_tasks: &'a [AiTask],
    pub budget: &'a DailyBudgetSummary,
}

impl ReminderRuntimeState {
    pub fn mark_interaction(&mut self, now_utc: DateTime<Utc>) {
        self.last_interaction_at = Some(now_utc.to_rfc3339());
    }

    pub fn is_globally_suppressed(
        &self,
        now_utc: DateTime<Utc>,
        settings: &ReminderSettings,
        rest_state: &RestState,
    ) -> bool {
        if !settings.enabled || settings.dnd || rest_state.active {
            return true;
        }
        if let Some(paused_until) = &settings.paused_until {
            if let Ok(dt) = DateTime::parse_from_rfc3339(paused_until) {
                if now_utc < dt.with_timezone(&Utc) {
                    return true;
                }
            }
        }
        false
    }

    fn key_in_cooldown(&self, key: &str, now_utc: DateTime<Utc>, cooldown_mins: i64) -> bool {
        let Some(ts) = self.last_sent_by_key.get(key) else {
            return false;
        };
        let Ok(dt) = DateTime::parse_from_rfc3339(ts) else {
            return false;
        };
        now_utc - dt.with_timezone(&Utc) < Duration::minutes(cooldown_mins.max(10))
    }

    fn normal_interval_ready(&self, now_utc: DateTime<Utc>, interval_mins: i64) -> bool {
        let Some(ts) = &self.last_normal_sent_at else {
            return true;
        };
        let Ok(dt) = DateTime::parse_from_rfc3339(ts) else {
            return true;
        };
        now_utc - dt.with_timezone(&Utc) >= Duration::minutes(interval_mins.max(30))
    }

    fn emit(
        &mut self,
        now_utc: DateTime<Utc>,
        kind: ReminderKind,
        key: String,
        message: String,
        task_id: Option<String>,
        urgent: bool,
    ) -> ReminderMessage {
        let ts = now_utc.to_rfc3339();
        self.last_sent_by_key.insert(key, ts.clone());
        if !urgent {
            self.last_normal_sent_at = Some(ts.clone());
        }
        ReminderMessage {
            id: Uuid::new_v4().to_string(),
            kind,
            message,
            task_id,
            urgent,
            created_at: ts,
        }
    }

    /// Evaluates adaptive reminder rules with real-time lifecycle weighting.
    /// Priority: starting-soon events > imminent deadlines > AI waiting confirm > today focus.
    /// Suppressed: expired events/tasks, deferred projects, unscheduled goals, no-penalty habits.
    pub fn evaluate(&mut self, input: ReminderEvalInput<'_>) -> Option<ReminderMessage> {
        let now = input.now_utc;
        if self.is_globally_suppressed(now, input.settings, input.rest_state) {
            return None;
        }
        let suppress_non_urgent = input.is_fullscreen && input.settings.suppress_in_fullscreen;
        let cooldown = input.settings.cooldown_minutes.max(10);
        let interval = input.settings.interval_minutes.max(30);

        // 1. High-priority: Starting-soon fixed events and imminent deadlines (urgent).
        if input.settings.notify_due {
            for task in input.attention_tasks.iter().chain(input.today_tasks.iter()) {
                if reminder_weight(task, task.time_state, input.today_date) != TimeAlertWeight::High {
                    continue;
                }
                if task.time_state == TimeState::StartingSoon && task.task_type == TaskType::Event {
                    let key = format!("starting_soon:{}", task.id);
                    if !self.key_in_cooldown(&key, now, 120) {
                        let msg = match input.locale {
                            Locale::ZhCn => format!("即将开始的日程：{}", task.title),
                            Locale::EnUs => format!("Event starting soon: {}", task.title),
                            Locale::JaJp => format!("まもなく始まる予定：{}", task.title),
                        };
                        return Some(self.emit(
                            now,
                            ReminderKind::StartingSoon,
                            key,
                            msg,
                            Some(task.id.clone()),
                            true,
                        ));
                    }
                }
                if let Some(due_str) = task.deadline.as_deref().or(task.due_at.as_deref()) {
                    if let Ok(due_dt) = DateTime::parse_from_rfc3339(due_str) {
                        let diff = due_dt.with_timezone(&Utc) - now;
                        if diff <= Duration::minutes(15) && diff >= Duration::minutes(-60) {
                            let key = format!("due:{}:{due_str}", task.id);
                            if !self.key_in_cooldown(&key, now, 120) {
                                return Some(self.emit(
                                    now,
                                    ReminderKind::TaskDue,
                                    key,
                                    reminder_due(input.locale, &task.title),
                                    Some(task.id.clone()),
                                    true,
                                ));
                            }
                        }
                    }
                }
            }
        }

        if suppress_non_urgent {
            return None;
        }

        // 2. AI waiting confirmation / completed (once per status update timestamp).
        if input.settings.notify_ai_done {
            for ai in input.ai_tasks {
                if !matches!(ai.status, AiTaskStatus::WaitingConfirm | AiTaskStatus::Completed) {
                    continue;
                }
                let event_key = format!("ai:{}:{}:{}", ai.id, ai.status.as_str(), ai.updated_at);
                if self.notified_ai_updates.contains(&event_key) {
                    continue;
                }
                self.notified_ai_updates.insert(event_key.clone());
                let (kind, msg) = if ai.status == AiTaskStatus::Completed {
                    (
                        ReminderKind::AiCompleted,
                        reminder_ai_done(input.locale, &ai.agent_name, &ai.title),
                    )
                } else {
                    (
                        ReminderKind::AiWaitingConfirm,
                        reminder_ai_waiting(input.locale, &ai.agent_name, &ai.title),
                    )
                };
                return Some(self.emit(now, kind, event_key, msg, ai.task_id.clone(), false));
            }
        }

        if !self.normal_interval_ready(now, interval) {
            return None;
        }

        // 3. Active task overrun (never applies to no_penalty_habit like sleep/rest/gaming).
        if input.settings.notify_overrun {
            if let Some(timer) = input.active_timer {
                let is_gentle_habit = input
                    .today_tasks
                    .iter()
                    .find(|t| t.id == timer.task_id)
                    .map(|t| t.completion_policy == "no_penalty_habit")
                    .unwrap_or(false);
                if timer.is_overrun && !timer.reminder_muted && !is_gentle_habit {
                    let key = format!("overrun:{}", timer.task_id);
                    if !self.key_in_cooldown(&key, now, cooldown) {
                        return Some(self.emit(
                            now,
                            ReminderKind::TaskOverrun,
                            key,
                            reminder_overrun(input.locale).to_string(),
                            Some(timer.task_id.clone()),
                            false,
                        ));
                    }
                }
            }
        }

        // 4. Budget overrun.
        if input.settings.notify_budget && input.budget.is_over_budget {
            let key = format!("budget:{}", input.budget.date);
            if !self.key_in_cooldown(&key, now, cooldown.max(60)) {
                return Some(self.emit(
                    now,
                    ReminderKind::BudgetOverrun,
                    key,
                    reminder_budget_overrun(input.locale, input.budget.over_budget_minutes),
                    None,
                    false,
                ));
            }
        }

        // 5. Long idle check: prioritize today's focus or planned items; ignore goals/deferred/inbox.
        if input.settings.notify_idle && input.active_timer.is_none() {
            let idle_ready = match &self.last_interaction_at {
                Some(ts) => DateTime::parse_from_rfc3339(ts)
                    .map(|dt| now - dt.with_timezone(&Utc) >= Duration::minutes(interval))
                    .unwrap_or(false),
                None => false,
            };
            if idle_ready {
                let unstarted_high = input
                    .today_tasks
                    .iter()
                    .filter(|t| {
                        t.execution_type == crate::models::ExecutionType::Human
                            && t.status == TaskStatus::Todo
                            && reminder_weight(t, t.time_state, input.today_date) != TimeAlertWeight::Suppressed
                            && (t.is_today_focus || t.plan_source == PlanSource::Planned)
                    })
                    .count();
                if unstarted_high > 0 {
                    let key = "unstarted_planned".to_string();
                    if !self.key_in_cooldown(&key, now, cooldown) {
                        return Some(self.emit(
                            now,
                            ReminderKind::UnstartedPlanned,
                            key,
                            reminder_unstarted_planned(input.locale, unstarted_high),
                            None,
                            false,
                        ));
                    }
                } else {
                    let key = "idle_check".to_string();
                    if !self.key_in_cooldown(&key, now, cooldown) {
                        return Some(self.emit(
                            now,
                            ReminderKind::IdleCheck,
                            key,
                            reminder_idle(input.locale).to_string(),
                            None,
                            false,
                        ));
                    }
                }
            }
        }

        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base_budget() -> DailyBudgetSummary {
        DailyBudgetSummary {
            date: "2026-12-22".to_string(),
            mode: "duration".to_string(),
            total_budget_minutes: 240,
            planned_remaining_minutes: 60,
            ad_hoc_remaining_minutes: 0,
            actual_today_seconds: 0,
            remaining_available_minutes: 240,
            over_budget_minutes: 0,
            is_over_budget: false,
        }
    }

    fn base_rest() -> RestState {
        RestState {
            active: false,
            date: None,
            activated_at: None,
            paused_task_id: None,
            previous_reminder_paused_until: None,
        }
    }

    #[test]
    fn suppresses_when_dnd_or_resting_or_disabled() {
        let now = Utc::now();
        let mut settings = ReminderSettings::default();
        settings.dnd = true;
        let mut state = ReminderRuntimeState::default();
        let timer = ActiveTimerSnapshot {
            task_id: "t1".into(),
            task_title: "Test".into(),
            category_id: "cat_dev".into(),
            started_at: now.to_rfc3339(),
            base_task_seconds: 3700,
            running_segment_seconds: 100,
            total_task_seconds: 3800,
            estimated_minutes: Some(60),
            is_overrun: true,
            reminder_muted: false,
        };
        assert!(state
            .evaluate(ReminderEvalInput {
                now_utc: now,
                today_date: "2026-12-22",
                locale: Locale::ZhCn,
                settings: &settings,
                rest_state: &base_rest(),
                is_fullscreen: false,
                active_timer: Some(&timer),
                today_tasks: &[],
                attention_tasks: &[],
                ai_tasks: &[],
                budget: &base_budget(),
            })
            .is_none());
    }

    #[test]
    fn overrun_respects_per_task_mute_and_cooldown() {
        let now = Utc::now();
        let settings = ReminderSettings::default();
        let mut state = ReminderRuntimeState::default();
        let mut timer = ActiveTimerSnapshot {
            task_id: "t1".into(),
            task_title: "Test".into(),
            category_id: "cat_dev".into(),
            started_at: now.to_rfc3339(),
            base_task_seconds: 3700,
            running_segment_seconds: 100,
            total_task_seconds: 3800,
            estimated_minutes: Some(60),
            is_overrun: true,
            reminder_muted: true,
        };
        assert!(state
            .evaluate(ReminderEvalInput {
                now_utc: now,
                today_date: "2026-12-22",
                locale: Locale::ZhCn,
                settings: &settings,
                rest_state: &base_rest(),
                is_fullscreen: false,
                active_timer: Some(&timer),
                today_tasks: &[],
                attention_tasks: &[],
                ai_tasks: &[],
                budget: &base_budget(),
            })
            .is_none());

        timer.reminder_muted = false;
        let first = state.evaluate(ReminderEvalInput {
            now_utc: now,
            today_date: "2026-12-22",
            locale: Locale::ZhCn,
            settings: &settings,
            rest_state: &base_rest(),
            is_fullscreen: false,
            active_timer: Some(&timer),
            today_tasks: &[],
            attention_tasks: &[],
            ai_tasks: &[],
            budget: &base_budget(),
        });
        assert!(first.is_some());

        let second = state.evaluate(ReminderEvalInput {
            now_utc: now + Duration::minutes(5),
            today_date: "2026-12-22",
            locale: Locale::ZhCn,
            settings: &settings,
            rest_state: &base_rest(),
            is_fullscreen: false,
            active_timer: Some(&timer),
            today_tasks: &[],
            attention_tasks: &[],
            ai_tasks: &[],
            budget: &base_budget(),
        });
        assert!(second.is_none());
    }

    #[test]
    fn suppresses_non_urgent_in_fullscreen() {
        let now = Utc::now();
        let settings = ReminderSettings::default();
        let mut state = ReminderRuntimeState::default();
        let timer = ActiveTimerSnapshot {
            task_id: "t1".into(),
            task_title: "Test".into(),
            category_id: "cat_dev".into(),
            started_at: now.to_rfc3339(),
            base_task_seconds: 3700,
            running_segment_seconds: 100,
            total_task_seconds: 3800,
            estimated_minutes: Some(60),
            is_overrun: true,
            reminder_muted: false,
        };
        assert!(state
            .evaluate(ReminderEvalInput {
                now_utc: now,
                today_date: "2026-12-22",
                locale: Locale::ZhCn,
                settings: &settings,
                rest_state: &base_rest(),
                is_fullscreen: true,
                active_timer: Some(&timer),
                today_tasks: &[],
                attention_tasks: &[],
                ai_tasks: &[],
                budget: &base_budget(),
            })
            .is_none());
    }

    #[test]
    fn expired_and_deferred_tasks_are_never_reminded() {
        let now = Utc::now();
        let settings = ReminderSettings::default();
        let mut state = ReminderRuntimeState::default();
        let expired = Task {
            id: "exp1".into(),
            title: "过期事项".into(),
            description: String::new(),
            category_id: "cat_daily".into(),
            priority: crate::models::Priority::High,
            status: TaskStatus::Todo,
            plan_source: PlanSource::Planned,
            execution_type: crate::models::ExecutionType::Human,
            planned_date: Some("2026-12-20".into()),
            due_at: Some((now - Duration::minutes(10)).to_rfc3339()),
            estimated_minutes: None,
            estimated_minutes_max: None,
            actual_seconds: 0,
            reminder_muted: false,
            created_at: now.to_rfc3339(),
            updated_at: now.to_rfc3339(),
            completed_at: None,
            deleted_at: None,
            sort_order: 0,
            task_type: TaskType::ExpiringTask,
            scheduled_start: None,
            scheduled_end: None,
            deadline: None,
            expires_at: Some((now - Duration::minutes(5)).to_rfc3339()),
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
            time_state: TimeState::Expired,
        };
        assert!(state
            .evaluate(ReminderEvalInput {
                now_utc: now,
                today_date: "2026-12-22",
                locale: Locale::ZhCn,
                settings: &settings,
                rest_state: &base_rest(),
                is_fullscreen: false,
                active_timer: None,
                today_tasks: &[],
                attention_tasks: &[expired],
                ai_tasks: &[],
                budget: &base_budget(),
            })
            .is_none());
    }
}
