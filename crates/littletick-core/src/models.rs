use std::collections::HashMap;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Priority {
    Low,
    #[default]
    Medium,
    High,
}

impl Priority {
    pub fn as_str(self) -> &'static str {
        match self {
            Priority::Low => "low",
            Priority::Medium => "medium",
            Priority::High => "high",
        }
    }

    pub fn from_db(s: &str) -> Self {
        match s {
            "low" => Priority::Low,
            "high" => Priority::High,
            _ => Priority::Medium,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TaskStatus {
    Unscheduled,
    #[default]
    Todo,
    InProgress,
    Paused,
    Waiting,
    Completed,
    Archived,
}

impl TaskStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            TaskStatus::Unscheduled => "unscheduled",
            TaskStatus::Todo => "todo",
            TaskStatus::InProgress => "in_progress",
            TaskStatus::Paused => "paused",
            TaskStatus::Waiting => "waiting",
            TaskStatus::Completed => "completed",
            TaskStatus::Archived => "archived",
        }
    }

    pub fn from_db(s: &str) -> Self {
        match s {
            "unscheduled" => TaskStatus::Unscheduled,
            "todo" => TaskStatus::Todo,
            "in_progress" => TaskStatus::InProgress,
            "paused" => TaskStatus::Paused,
            "waiting" => TaskStatus::Waiting,
            "completed" => TaskStatus::Completed,
            "archived" => TaskStatus::Archived,
            _ => TaskStatus::Todo,
        }
    }

    pub fn is_open_for_today(self) -> bool {
        matches!(
            self,
            TaskStatus::Todo | TaskStatus::InProgress | TaskStatus::Paused | TaskStatus::Waiting
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TaskType {
    #[default]
    Task,
    DailyPlan,
    Event,
    ExpiringTask,
    Goal,
    RecurringTask,
}

impl TaskType {
    pub fn as_str(self) -> &'static str {
        match self {
            TaskType::Task => "task",
            TaskType::DailyPlan => "daily_plan",
            TaskType::Event => "event",
            TaskType::ExpiringTask => "expiring_task",
            TaskType::Goal => "goal",
            TaskType::RecurringTask => "recurring_task",
        }
    }

    pub fn from_db(s: &str) -> Self {
        match s {
            "daily_plan" => TaskType::DailyPlan,
            "event" => TaskType::Event,
            "expiring_task" => TaskType::ExpiringTask,
            "goal" => TaskType::Goal,
            "recurring_task" => TaskType::RecurringTask,
            _ => TaskType::Task,
        }
    }
}

/// Time-derived awareness state (distinct from user-chosen `TaskStatus`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TimeState {
    #[default]
    NotStarted,
    StartingSoon,
    ActiveWindow,
    Overdue,
    Expired,
    NeedsReschedule,
    Deferred,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ExecutionType {
    #[default]
    Human,
    Ai,
}

impl ExecutionType {
    pub fn as_str(self) -> &'static str {
        match self {
            ExecutionType::Human => "human",
            ExecutionType::Ai => "ai",
        }
    }

    pub fn from_db(s: &str) -> Self {
        match s {
            "ai" => ExecutionType::Ai,
            _ => ExecutionType::Human,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PlanSource {
    #[default]
    Planned,
    AdHoc,
}

impl PlanSource {
    pub fn as_str(self) -> &'static str {
        match self {
            PlanSource::Planned => "planned",
            PlanSource::AdHoc => "ad_hoc",
        }
    }

    pub fn from_db(s: &str) -> Self {
        match s {
            "ad_hoc" => PlanSource::AdHoc,
            _ => PlanSource::Planned,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AiTaskStatus {
    #[default]
    Queued,
    Running,
    WaitingConfirm,
    Completed,
    Failed,
}

impl AiTaskStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            AiTaskStatus::Queued => "queued",
            AiTaskStatus::Running => "running",
            AiTaskStatus::WaitingConfirm => "waiting_confirm",
            AiTaskStatus::Completed => "completed",
            AiTaskStatus::Failed => "failed",
        }
    }

    pub fn from_db(s: &str) -> Self {
        match s {
            "queued" => AiTaskStatus::Queued,
            "running" => AiTaskStatus::Running,
            "waiting_confirm" => AiTaskStatus::WaitingConfirm,
            "completed" => AiTaskStatus::Completed,
            "failed" => AiTaskStatus::Failed,
            _ => AiTaskStatus::Queued,
        }
    }

    pub fn is_active(self) -> bool {
        matches!(
            self,
            AiTaskStatus::Queued | AiTaskStatus::Running | AiTaskStatus::WaitingConfirm
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum InboxStatus {
    #[default]
    Open,
    Converted,
    Archived,
}

impl InboxStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            InboxStatus::Open => "open",
            InboxStatus::Converted => "converted",
            InboxStatus::Archived => "archived",
        }
    }

    pub fn from_db(s: &str) -> Self {
        match s {
            "converted" => InboxStatus::Converted,
            "archived" => InboxStatus::Archived,
            _ => InboxStatus::Open,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Category {
    pub id: String,
    pub name: String,
    pub color: String,
    pub is_default: bool,
    pub sort_order: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Task {
    pub id: String,
    pub title: String,
    pub description: String,
    pub category_id: String,
    pub priority: Priority,
    pub status: TaskStatus,
    pub plan_source: PlanSource,
    pub execution_type: ExecutionType,
    pub planned_date: Option<String>, // YYYY-MM-DD (local date)
    pub due_at: Option<String>,       // RFC3339
    pub estimated_minutes: Option<i64>,
    #[serde(default)]
    pub estimated_minutes_max: Option<i64>,
    pub actual_seconds: i64,
    pub reminder_muted: bool,
    pub created_at: String, // RFC3339 UTC
    pub updated_at: String, // RFC3339 UTC
    pub completed_at: Option<String>,
    pub deleted_at: Option<String>,
    pub sort_order: i64,
    // --- Phase 2 Lifecycle & Hierarchy ---
    #[serde(default)]
    pub task_type: TaskType,
    #[serde(default)]
    pub scheduled_start: Option<String>,
    #[serde(default)]
    pub scheduled_end: Option<String>,
    #[serde(default)]
    pub deadline: Option<String>,
    #[serde(default)]
    pub expires_at: Option<String>,
    #[serde(default)]
    pub review_at: Option<String>,
    #[serde(default)]
    pub recurrence_rule: Option<String>,
    #[serde(default)]
    pub parent_task_id: Option<String>,
    #[serde(default)]
    pub deferred_until: Option<String>,
    #[serde(default)]
    pub is_deferred: bool,
    #[serde(default = "default_completion_policy")]
    pub completion_policy: String,
    #[serde(default)]
    pub is_today_focus: bool,
    #[serde(default)]
    pub focus_date: Option<String>,
    #[serde(default)]
    pub seed_key: Option<String>,
    #[serde(default)]
    pub related_task_ids: Vec<String>,
    #[serde(default)]
    pub recurrence_source_id: Option<String>,
    #[serde(default)]
    pub recurrence_instance_date: Option<String>,
    /// Computed dynamically from real time + task type; never persisted as completion status.
    #[serde(default)]
    pub time_state: TimeState,
}

fn default_completion_policy() -> String {
    "manual".to_string()
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CreateTaskInput {
    pub title: String,
    #[serde(default)]
    pub description: String,
    pub category_id: Option<String>,
    #[serde(default)]
    pub priority: Priority,
    pub status: Option<TaskStatus>,
    #[serde(default)]
    pub plan_source: PlanSource,
    #[serde(default)]
    pub execution_type: ExecutionType,
    pub planned_date: Option<String>,
    pub due_at: Option<String>,
    pub estimated_minutes: Option<i64>,
    pub estimated_minutes_max: Option<i64>,
    #[serde(default)]
    pub reminder_muted: bool,
    #[serde(default)]
    pub task_type: TaskType,
    pub scheduled_start: Option<String>,
    pub scheduled_end: Option<String>,
    pub deadline: Option<String>,
    pub expires_at: Option<String>,
    pub review_at: Option<String>,
    pub recurrence_rule: Option<String>,
    pub parent_task_id: Option<String>,
    pub deferred_until: Option<String>,
    #[serde(default)]
    pub is_deferred: bool,
    pub completion_policy: Option<String>,
    #[serde(default)]
    pub is_today_focus: bool,
    pub focus_date: Option<String>,
    pub related_task_ids: Option<Vec<String>>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UpdateTaskInput {
    pub id: String,
    pub title: Option<String>,
    pub description: Option<String>,
    pub category_id: Option<String>,
    pub priority: Option<Priority>,
    pub status: Option<TaskStatus>,
    pub plan_source: Option<PlanSource>,
    pub execution_type: Option<ExecutionType>,
    pub planned_date: Option<Option<String>>,
    pub due_at: Option<Option<String>>,
    pub estimated_minutes: Option<Option<i64>>,
    pub estimated_minutes_max: Option<Option<i64>>,
    pub reminder_muted: Option<bool>,
    pub sort_order: Option<i64>,
    pub task_type: Option<TaskType>,
    pub scheduled_start: Option<Option<String>>,
    pub scheduled_end: Option<Option<String>>,
    pub deadline: Option<Option<String>>,
    pub expires_at: Option<Option<String>>,
    pub review_at: Option<Option<String>>,
    pub recurrence_rule: Option<Option<String>>,
    pub parent_task_id: Option<Option<String>>,
    pub deferred_until: Option<Option<String>>,
    pub is_deferred: Option<bool>,
    pub completion_policy: Option<String>,
    pub is_today_focus: Option<bool>,
    pub focus_date: Option<Option<String>>,
    pub related_task_ids: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct TaskFilter {
    pub planned_date: Option<String>,
    pub status: Option<TaskStatus>,
    pub task_type: Option<TaskType>,
    pub category_id: Option<String>,
    pub execution_type: Option<ExecutionType>,
    pub plan_source: Option<PlanSource>,
    pub query: Option<String>,
    pub parent_task_id: Option<String>,
    #[serde(default)]
    pub top_level_only: bool,
    #[serde(default)]
    pub include_archived: bool,
    #[serde(default)]
    pub include_deleted: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InboxItem {
    pub id: String,
    pub content: String,
    pub notes: String,
    pub status: InboxStatus,
    pub converted_task_id: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskSwitchRecord {
    pub id: String,
    pub from_task_id: Option<String>,
    pub from_task_title: Option<String>,
    pub to_task_id: Option<String>,
    pub to_task_title: Option<String>,
    pub switched_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecoverThoughtView {
    pub active_timer: Option<ActiveTimerSnapshot>,
    pub suggested_next_task: Option<Task>,
    pub today_focus_tasks: Vec<Task>,
    pub recent_tasks: Vec<Task>,
    pub recent_inbox: Vec<InboxItem>,
    pub recent_switches: Vec<TaskSwitchRecord>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DailyCheckinView {
    pub today_date: String,
    pub should_prompt: bool,
    pub needs_reschedule_tasks: Vec<Task>,
    pub today_scheduled_tasks: Vec<Task>,
    pub approaching_deadline_tasks: Vec<Task>,
    pub pool_candidates: Vec<Task>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TimeEntry {
    pub id: String,
    pub task_id: String,
    pub task_title: String,
    pub category_id: String,
    pub plan_source: PlanSource,
    pub started_at: String,
    pub ended_at: Option<String>,
    pub last_heartbeat_at: String,
    pub duration_seconds: i64,
    pub is_manual: bool,
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateTimeEntryInput {
    pub id: String,
    pub started_at: Option<String>,
    pub ended_at: Option<String>,
    pub duration_seconds: Option<i64>,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateManualTimeEntryInput {
    pub task_id: String,
    pub started_at: String,
    pub ended_at: String,
    #[serde(default)]
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiTask {
    pub id: String,
    pub task_id: Option<String>,
    pub title: String,
    pub agent_name: String,
    pub project_name: String,
    pub status: AiTaskStatus,
    pub started_at: Option<String>,
    pub completed_at: Option<String>,
    pub updated_at: String,
    pub project_path: Option<String>,
    pub result_note: Option<String>,
    pub result_url: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateAiTaskInput {
    pub title: String,
    pub agent_name: String,
    #[serde(default)]
    pub project_name: String,
    #[serde(default)]
    pub status: AiTaskStatus,
    pub task_id: Option<String>,
    pub project_path: Option<String>,
    pub result_note: Option<String>,
    pub result_url: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UpdateAiTaskInput {
    pub id: String,
    pub title: Option<String>,
    pub agent_name: Option<String>,
    pub project_name: Option<String>,
    pub status: Option<AiTaskStatus>,
    pub project_path: Option<Option<String>>,
    pub result_note: Option<Option<String>>,
    pub result_url: Option<Option<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlanChange {
    pub id: String,
    pub entity_type: String,
    pub entity_id: String,
    pub change_type: String,
    pub summary: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppUsageEntry {
    pub id: String,
    pub app_name: String,
    pub started_at: String,
    pub ended_at: String,
    pub duration_seconds: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppUsageSummary {
    pub app_name: String,
    pub total_seconds: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DailyBudgetSummary {
    pub date: String,
    pub mode: String,
    pub total_budget_minutes: i64,
    pub planned_remaining_minutes: i64,
    pub ad_hoc_remaining_minutes: i64,
    pub actual_today_seconds: i64,
    pub remaining_available_minutes: i64,
    pub over_budget_minutes: i64,
    pub is_over_budget: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RestState {
    pub active: bool,
    pub date: Option<String>,
    pub activated_at: Option<String>,
    pub paused_task_id: Option<String>,
    pub previous_reminder_paused_until: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ThemeMode {
    Light,
    Dark,
    #[default]
    System,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum EdgeSide {
    Left,
    #[default]
    Right,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CapsulePosition {
    pub edge: EdgeSide,
    pub y_ratio: f64,
    pub monitor_id: Option<String>,
    pub last_x: Option<i32>,
    pub last_y: Option<i32>,
    pub last_scale: Option<f64>,
}

impl Default for CapsulePosition {
    fn default() -> Self {
        Self {
            edge: EdgeSide::Right,
            y_ratio: 0.35,
            monitor_id: None,
            last_x: None,
            last_y: None,
            last_scale: None,
        }
    }
}

fn default_recover_shortcut() -> String {
    "Ctrl+Alt+R".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShortcutSettings {
    pub toggle_panel: String,
    pub quick_add: String,
    pub toggle_pause: String,
    #[serde(default = "default_recover_shortcut")]
    pub recover_thought: String,
}

impl Default for ShortcutSettings {
    fn default() -> Self {
        Self {
            toggle_panel: "Ctrl+Alt+T".to_string(),
            quick_add: "Ctrl+Alt+N".to_string(),
            toggle_pause: "Ctrl+Alt+P".to_string(),
            recover_thought: default_recover_shortcut(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReminderSettings {
    pub enabled: bool,
    pub dnd: bool,
    pub paused_until: Option<String>,
    pub interval_minutes: i64,
    pub cooldown_minutes: i64,
    pub notify_due: bool,
    pub notify_overrun: bool,
    pub notify_idle: bool,
    pub notify_budget: bool,
    pub notify_ai_done: bool,
    pub suppress_in_fullscreen: bool,
}

impl Default for ReminderSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            dnd: false,
            paused_until: None,
            interval_minutes: 30,
            cooldown_minutes: 30,
            notify_due: true,
            notify_overrun: true,
            notify_idle: true,
            notify_budget: true,
            notify_ai_done: true,
            suppress_in_fullscreen: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BudgetSettings {
    pub mode: String,
    pub daily_minutes: i64,
    pub work_end_time: String,
}

impl Default for BudgetSettings {
    fn default() -> Self {
        Self {
            mode: "duration".to_string(),
            daily_minutes: 360,
            work_end_time: "22:00".to_string(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PetSkinId {
    #[default]
    None,
    AmiyaDesi,
    Lyra,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PetSettings {
    pub enabled: bool,
    pub skin: PetSkinId,
    pub custom_asset_dir: Option<String>,
}

impl Default for PetSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            skin: PetSkinId::None,
            custom_asset_dir: None,
        }
    }
}

fn default_focus_limit() -> usize {
    3
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSettings {
    pub locale: String,
    pub theme: ThemeMode,
    pub capsule_opacity: f64,
    pub capsule_always_on_top: bool,
    pub capsule_collapsed: bool,
    pub capsule_hide_in_fullscreen: bool,
    pub capsule_position: CapsulePosition,
    pub launch_at_startup: bool,
    pub shortcuts: ShortcutSettings,
    pub reminders: ReminderSettings,
    pub budget: BudgetSettings,
    pub app_usage_tracking_enabled: bool,
    pub app_usage_consent_at: Option<String>,
    pub pet: PetSettings,
    // --- Phase 2 Progressive Disclosure & Daily Check-in ---
    #[serde(default = "default_focus_limit")]
    pub today_focus_limit: usize,
    #[serde(default)]
    pub popup_groups_expanded: HashMap<String, bool>,
    #[serde(default = "default_true")]
    pub daily_checkin_prompt_enabled: bool,
    #[serde(default)]
    pub last_checkin_date: Option<String>,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            locale: "zh-CN".to_string(),
            theme: ThemeMode::System,
            capsule_opacity: 0.94,
            capsule_always_on_top: true,
            capsule_collapsed: false,
            capsule_hide_in_fullscreen: true,
            capsule_position: CapsulePosition::default(),
            launch_at_startup: false,
            shortcuts: ShortcutSettings::default(),
            reminders: ReminderSettings::default(),
            budget: BudgetSettings::default(),
            app_usage_tracking_enabled: false,
            app_usage_consent_at: None,
            pet: PetSettings::default(),
            today_focus_limit: default_focus_limit(),
            popup_groups_expanded: HashMap::new(),
            daily_checkin_prompt_enabled: true,
            last_checkin_date: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParsedTaskDraft {
    pub raw_input: String,
    pub title: String,
    pub planned_date: Option<String>,
    pub due_at: Option<String>,
    pub estimated_minutes: Option<i64>,
    pub category_hint: Option<String>,
    pub priority: Option<Priority>,
    pub execution_type: ExecutionType,
    pub ai_agent_hint: Option<String>,
    pub unrecognized_tokens: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActiveTimerSnapshot {
    pub task_id: String,
    pub task_title: String,
    pub category_id: String,
    pub started_at: String,
    pub base_task_seconds: i64,
    pub running_segment_seconds: i64,
    pub total_task_seconds: i64,
    pub estimated_minutes: Option<i64>,
    pub is_overrun: bool,
    pub reminder_muted: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SnapshotSettlementNotice {
    pub task_id: String,
    pub task_title: String,
    pub settled_seconds: i64,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSnapshot {
    pub today_date: String,
    pub settings: AppSettings,
    pub categories: Vec<Category>,
    pub today_tasks: Vec<Task>,
    /// Today's explicitly pinned focus items (up to `today_focus_limit`).
    #[serde(default)]
    pub today_focus_tasks: Vec<Task>,
    /// Upcoming tasks/events scheduled in the next 7 days (excluding today).
    #[serde(default)]
    pub upcoming_tasks: Vec<Task>,
    /// Approaching start or due/overdue scheduled items across open tasks.
    #[serde(default)]
    pub attention_tasks: Vec<Task>,
    /// Top-level unscheduled pool tasks & active long-term goals (non-deferred).
    #[serde(default)]
    pub pool_tasks: Vec<Task>,
    /// Tasks currently in `waiting` status (excluding deferred).
    #[serde(default)]
    pub waiting_tasks: Vec<Task>,
    /// Explicitly deferred items/projects (quiet, no nagging).
    #[serde(default)]
    pub deferred_tasks: Vec<Task>,
    /// Subtask count map: parent_task_id -> (completed_subtasks, total_subtasks).
    #[serde(default)]
    pub subtask_counts: HashMap<String, (usize, usize)>,
    /// Next gentle suggested action for popup/capsule attention panel.
    #[serde(default)]
    pub suggested_next_task: Option<Task>,
    /// Open inbox ideas count (kept strictly separate from today tasks).
    #[serde(default)]
    pub inbox_open_count: usize,
    #[serde(default)]
    pub inbox_items: Vec<InboxItem>,
    pub carry_over_tasks: Vec<Task>,
    pub active_timer: Option<ActiveTimerSnapshot>,
    pub ai_tasks: Vec<AiTask>,
    pub ai_active_count: usize,
    pub today_remaining_count: usize,
    pub today_completed_count: usize,
    pub today_total_count: usize,
    pub budget: DailyBudgetSummary,
    pub rest_state: RestState,
    pub settlement_notice: Option<SnapshotSettlementNotice>,
    pub active_reminder: Option<ReminderMessage>,
    pub db_recovery_notice: Option<String>,
    #[serde(default)]
    pub daily_checkin_needed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReminderKind {
    NoActiveTask,
    TaskOverrun,
    IdleCheck,
    UnstartedPlanned,
    BudgetOverrun,
    TaskDue,
    AiCompleted,
    AiWaitingConfirm,
    StartingSoon,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReminderMessage {
    pub id: String,
    pub kind: ReminderKind,
    pub message: String,
    pub task_id: Option<String>,
    pub urgent: bool,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CategoryTimeStat {
    pub category_id: String,
    pub category_name: String,
    pub color: String,
    pub total_seconds: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DailyTimePoint {
    pub date: String,
    pub planned_seconds: i64,
    pub ad_hoc_seconds: i64,
    pub estimated_minutes: i64,
    pub completed_tasks: i64,
    pub ai_completed: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LedgerReport {
    pub range_start: String,
    pub range_end: String,
    pub total_seconds: i64,
    pub planned_seconds: i64,
    pub ad_hoc_seconds: i64,
    pub estimated_minutes: i64,
    pub completed_task_count: i64,
    pub ai_completed_count: i64,
    pub by_category: Vec<CategoryTimeStat>,
    pub daily_points: Vec<DailyTimePoint>,
    pub time_entries: Vec<TimeEntry>,
    pub app_usage: Vec<AppUsageSummary>,
    pub app_usage_total_seconds: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupBundle {
    pub format_version: u32,
    pub exported_at: String,
    pub settings: AppSettings,
    pub categories: Vec<Category>,
    pub tasks: Vec<Task>,
    pub time_entries: Vec<TimeEntry>,
    pub ai_tasks: Vec<AiTask>,
    pub plan_changes: Vec<PlanChange>,
    pub app_usage: Vec<AppUsageEntry>,
    #[serde(default)]
    pub inbox_items: Vec<InboxItem>,
    #[serde(default)]
    pub task_switches: Vec<TaskSwitchRecord>,
}
