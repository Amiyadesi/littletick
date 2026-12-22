export type Priority = 'low' | 'medium' | 'high';
export type TaskStatus =
  | 'unscheduled'
  | 'todo'
  | 'in_progress'
  | 'paused'
  | 'waiting'
  | 'completed'
  | 'archived';
export type TaskType =
  | 'task'
  | 'daily_plan'
  | 'event'
  | 'expiring_task'
  | 'goal'
  | 'recurring_task';
export type TimeState =
  | 'not_started'
  | 'starting_soon'
  | 'active_window'
  | 'overdue'
  | 'expired'
  | 'needs_reschedule'
  | 'deferred';
export type ExecutionType = 'human' | 'ai';
export type PlanSource = 'planned' | 'ad_hoc';
export type AiTaskStatus = 'queued' | 'running' | 'waiting_confirm' | 'completed' | 'failed';
export type InboxStatus = 'open' | 'converted' | 'archived';
export type ThemeMode = 'light' | 'dark' | 'system';
export type EdgeSide = 'left' | 'right';
export type PetSkinId = 'none' | 'amiya_desi' | 'lyra';
export type ReminderKind =
  | 'no_active_task'
  | 'task_overrun'
  | 'idle_check'
  | 'unstarted_planned'
  | 'budget_overrun'
  | 'task_due'
  | 'ai_completed'
  | 'ai_waiting_confirm'
  | 'starting_soon';

export interface Category {
  id: string;
  name: string;
  color: string;
  is_default: boolean;
  sort_order: number;
}

export interface Task {
  id: string;
  title: string;
  description: string;
  category_id: string;
  priority: Priority;
  status: TaskStatus;
  plan_source: PlanSource;
  execution_type: ExecutionType;
  planned_date: string | null;
  due_at: string | null;
  estimated_minutes: number | null;
  estimated_minutes_max: number | null;
  actual_seconds: number;
  reminder_muted: boolean;
  created_at: string;
  updated_at: string;
  completed_at: string | null;
  deleted_at: string | null;
  sort_order: number;
  task_type: TaskType;
  scheduled_start: string | null;
  scheduled_end: string | null;
  deadline: string | null;
  expires_at: string | null;
  review_at: string | null;
  recurrence_rule: string | null;
  parent_task_id: string | null;
  deferred_until: string | null;
  is_deferred: boolean;
  completion_policy: string;
  is_today_focus: boolean;
  focus_date: string | null;
  seed_key: string | null;
  related_task_ids: string[];
  recurrence_source_id: string | null;
  recurrence_instance_date: string | null;
  time_state: TimeState;
}

export interface CreateTaskInput {
  title: string;
  description?: string;
  category_id?: string | null;
  priority?: Priority;
  status?: TaskStatus | null;
  plan_source?: PlanSource;
  execution_type?: ExecutionType;
  planned_date?: string | null;
  due_at?: string | null;
  estimated_minutes?: number | null;
  estimated_minutes_max?: number | null;
  reminder_muted?: boolean;
  task_type?: TaskType;
  scheduled_start?: string | null;
  scheduled_end?: string | null;
  deadline?: string | null;
  expires_at?: string | null;
  review_at?: string | null;
  recurrence_rule?: string | null;
  parent_task_id?: string | null;
  deferred_until?: string | null;
  is_deferred?: boolean;
  completion_policy?: string;
  is_today_focus?: boolean;
  focus_date?: string | null;
  related_task_ids?: string[];
}

export interface UpdateTaskInput {
  id: string;
  title?: string;
  description?: string;
  category_id?: string;
  priority?: Priority;
  status?: TaskStatus;
  plan_source?: PlanSource;
  execution_type?: ExecutionType;
  planned_date?: string | null;
  due_at?: string | null;
  estimated_minutes?: number | null;
  estimated_minutes_max?: number | null;
  reminder_muted?: boolean;
  sort_order?: number;
  task_type?: TaskType;
  scheduled_start?: string | null;
  scheduled_end?: string | null;
  deadline?: string | null;
  expires_at?: string | null;
  review_at?: string | null;
  recurrence_rule?: string | null;
  parent_task_id?: string | null;
  deferred_until?: string | null;
  is_deferred?: boolean;
  completion_policy?: string;
  is_today_focus?: boolean;
  focus_date?: string | null;
  related_task_ids?: string[];
}

export interface TaskFilter {
  planned_date?: string | null;
  status?: TaskStatus | null;
  task_type?: TaskType | null;
  category_id?: string | null;
  execution_type?: ExecutionType | null;
  plan_source?: PlanSource | null;
  query?: string | null;
  parent_task_id?: string | null;
  top_level_only?: boolean;
  include_archived?: boolean;
  include_deleted?: boolean;
}

export interface InboxItem {
  id: string;
  content: string;
  notes: string;
  status: InboxStatus;
  converted_task_id: string | null;
  created_at: string;
  updated_at: string;
}

export interface TaskSwitchRecord {
  id: string;
  from_task_id: string | null;
  from_task_title: string | null;
  to_task_id: string | null;
  to_task_title: string | null;
  switched_at: string;
}

export interface RecoverThoughtView {
  active_timer: ActiveTimerSnapshot | null;
  suggested_next_task: Task | null;
  today_focus_tasks: Task[];
  recent_tasks: Task[];
  recent_inbox: InboxItem[];
  recent_switches: TaskSwitchRecord[];
}

export interface DailyCheckinView {
  today_date: string;
  should_prompt: boolean;
  needs_reschedule_tasks: Task[];
  today_scheduled_tasks: Task[];
  approaching_deadline_tasks: Task[];
  pool_candidates: Task[];
}

export interface SeedImportReport {
  inserted: number;
  skipped_existing: number;
  already_completed_once: boolean;
}

export interface TimeEntry {
  id: string;
  task_id: string;
  task_title: string;
  category_id: string;
  plan_source: PlanSource;
  started_at: string;
  ended_at: string | null;
  last_heartbeat_at: string;
  duration_seconds: number;
  is_manual: boolean;
  note: string;
}

export interface AiTask {
  id: string;
  task_id: string | null;
  title: string;
  agent_name: string;
  project_name: string;
  status: AiTaskStatus;
  started_at: string | null;
  completed_at: string | null;
  updated_at: string;
  project_path: string | null;
  result_note: string | null;
  result_url: string | null;
  created_at: string;
}

export interface CreateAiTaskInput {
  title: string;
  agent_name: string;
  project_name?: string;
  status?: AiTaskStatus;
  task_id?: string | null;
  project_path?: string | null;
  result_note?: string | null;
  result_url?: string | null;
}

export interface UpdateAiTaskInput {
  id: string;
  title?: string;
  agent_name?: string;
  project_name?: string;
  status?: AiTaskStatus;
  project_path?: string | null;
  result_note?: string | null;
  result_url?: string | null;
}

export interface PlanChange {
  id: string;
  entity_type: string;
  entity_id: string;
  change_type: string;
  summary: string;
  created_at: string;
}

export interface AppUsageEntry {
  id: string;
  app_name: string;
  started_at: string;
  ended_at: string;
  duration_seconds: number;
}

export interface AppUsageSummary {
  app_name: string;
  total_seconds: number;
}

export interface DailyBudgetSummary {
  date: string;
  mode: string;
  total_budget_minutes: number;
  planned_remaining_minutes: number;
  ad_hoc_remaining_minutes: number;
  actual_today_seconds: number;
  remaining_available_minutes: number;
  over_budget_minutes: number;
  is_over_budget: boolean;
}

export interface RestState {
  active: boolean;
  date: string | null;
  activated_at: string | null;
  paused_task_id: string | null;
  previous_reminder_paused_until: string | null;
}

export interface CapsulePosition {
  edge: EdgeSide;
  y_ratio: number;
  monitor_id: string | null;
  last_x: number | null;
  last_y: number | null;
  last_scale: number | null;
}

export interface ShortcutSettings {
  toggle_panel: string;
  quick_add: string;
  toggle_pause: string;
  recover_thought: string;
}

export interface ReminderSettings {
  enabled: boolean;
  dnd: boolean;
  paused_until: string | null;
  interval_minutes: number;
  cooldown_minutes: number;
  notify_due: boolean;
  notify_overrun: boolean;
  notify_idle: boolean;
  notify_budget: boolean;
  notify_ai_done: boolean;
  suppress_in_fullscreen: boolean;
}

export interface BudgetSettings {
  mode: 'duration' | 'end_time';
  daily_minutes: number;
  work_end_time: string;
}

export interface PetSettings {
  enabled: boolean;
  skin: PetSkinId;
  custom_asset_dir: string | null;
}

export interface AppSettings {
  locale: string;
  theme: ThemeMode;
  capsule_opacity: number;
  capsule_always_on_top: boolean;
  capsule_collapsed: boolean;
  capsule_hide_in_fullscreen: boolean;
  capsule_position: CapsulePosition;
  launch_at_startup: boolean;
  shortcuts: ShortcutSettings;
  reminders: ReminderSettings;
  budget: BudgetSettings;
  app_usage_tracking_enabled: boolean;
  app_usage_consent_at: string | null;
  pet: PetSettings;
  today_focus_limit: number;
  popup_groups_expanded: Record<string, boolean>;
  daily_checkin_prompt_enabled: boolean;
  last_checkin_date: string | null;
}

export interface ParsedTaskDraft {
  raw_input: string;
  title: string;
  planned_date: string | null;
  due_at: string | null;
  estimated_minutes: number | null;
  category_hint: string | null;
  priority: Priority | null;
  execution_type: ExecutionType;
  ai_agent_hint: string | null;
  unrecognized_tokens: string[];
}

export interface ActiveTimerSnapshot {
  task_id: string;
  task_title: string;
  category_id: string;
  started_at: string;
  base_task_seconds: number;
  running_segment_seconds: number;
  total_task_seconds: number;
  estimated_minutes: number | null;
  is_overrun: boolean;
  reminder_muted: boolean;
}

export interface SnapshotSettlementNotice {
  task_id: string;
  task_title: string;
  settled_seconds: number;
  reason: string;
}

export interface ReminderMessage {
  id: string;
  kind: ReminderKind;
  message: string;
  task_id: string | null;
  urgent: boolean;
  created_at: string;
}

export interface AppSnapshot {
  today_date: string;
  settings: AppSettings;
  categories: Category[];
  today_tasks: Task[];
  today_focus_tasks: Task[];
  upcoming_tasks: Task[];
  attention_tasks: Task[];
  pool_tasks: Task[];
  waiting_tasks: Task[];
  deferred_tasks: Task[];
  subtask_counts: Record<string, [number, number]>;
  suggested_next_task: Task | null;
  inbox_open_count: number;
  inbox_items: InboxItem[];
  carry_over_tasks: Task[];
  active_timer: ActiveTimerSnapshot | null;
  ai_tasks: AiTask[];
  ai_active_count: number;
  today_remaining_count: number;
  today_completed_count: number;
  today_total_count: number;
  budget: DailyBudgetSummary;
  rest_state: RestState;
  settlement_notice: SnapshotSettlementNotice | null;
  active_reminder: ReminderMessage | null;
  db_recovery_notice: string | null;
  daily_checkin_needed: boolean;
}

export interface CategoryTimeStat {
  category_id: string;
  category_name: string;
  color: string;
  total_seconds: number;
}

export interface DailyTimePoint {
  date: string;
  planned_seconds: number;
  ad_hoc_seconds: number;
  estimated_minutes: number;
  completed_tasks: number;
  ai_completed: number;
}

export interface LedgerReport {
  range_start: string;
  range_end: string;
  total_seconds: number;
  planned_seconds: number;
  ad_hoc_seconds: number;
  estimated_minutes: number;
  completed_task_count: number;
  ai_completed_count: number;
  by_category: CategoryTimeStat[];
  daily_points: DailyTimePoint[];
  time_entries: TimeEntry[];
  app_usage: AppUsageSummary[];
  app_usage_total_seconds: number;
}

export interface PetSkinStatus {
  id: PetSkinId;
  display_name: string;
  available: boolean;
  reason: string | null;
  manifest: unknown | null;
}
