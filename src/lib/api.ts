import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import type {
  AiTask,
  AppSettings,
  AppSnapshot,
  AppUsageEntry,
  CapsulePosition,
  Category,
  CreateAiTaskInput,
  CreateTaskInput,
  DailyCheckinView,
  InboxItem,
  InboxStatus,
  LedgerReport,
  ParsedTaskDraft,
  PetSkinId,
  PetSkinStatus,
  PlanChange,
  RecoverThoughtView,
  RestState,
  SeedImportReport,
  Task,
  TaskFilter,
  TaskType,
  TimeEntry,
  UpdateAiTaskInput,
  UpdateTaskInput,
} from './types';

export const api = {
  getSnapshot: () => invoke<AppSnapshot>('get_snapshot'),
  dismissReminder: () => invoke<void>('dismiss_reminder'),
  dismissSettlementNotice: () => invoke<void>('dismiss_settlement_notice'),
  parseQuickInput: (raw: string) => invoke<ParsedTaskDraft>('parse_quick_input', { raw }),

  listTasks: (filter: TaskFilter) => invoke<Task[]>('list_tasks', { filter }),
  listSubtasks: (parentId: string) => invoke<Task[]>('list_subtasks', { parentId }),
  createTask: (input: CreateTaskInput) => invoke<Task>('create_task', { input }),
  updateTask: (input: UpdateTaskInput) => invoke<Task>('update_task', { input }),
  setTaskTodayFocus: (id: string, enabled: boolean) =>
    invoke<Task>('set_task_today_focus', { id, enabled }),
  reorderTasks: (orderedIds: string[]) => invoke<void>('reorder_tasks', { orderedIds }),
  completeTask: (id: string) => invoke<Task>('complete_task', { id }),
  deleteTask: (id: string) => invoke<void>('delete_task', { id }),
  restoreTask: (id: string) => invoke<Task>('restore_task', { id }),
  purgeTask: (id: string) => invoke<void>('purge_task', { id }),

  startTask: (id: string) => invoke<Task>('start_task', { id }),
  pauseActiveTimer: () => invoke<Task | null>('pause_active_timer'),

  createInboxItem: (content: string, notes = '') =>
    invoke<InboxItem>('create_inbox_item', { content, notes }),
  listInboxItems: (includeClosed = false) =>
    invoke<InboxItem[]>('list_inbox_items', { includeClosed }),
  updateInboxStatus: (id: string, status: InboxStatus) =>
    invoke<InboxItem>('update_inbox_status', { id, status }),
  convertInboxToTask: (
    inboxId: string,
    taskType: TaskType,
    plannedDate: string | null,
    categoryId: string | null = null,
  ) =>
    invoke<Task>('convert_inbox_to_task', {
      inboxId,
      taskType,
      plannedDate,
      categoryId,
    }),
  deleteInboxItem: (id: string) => invoke<void>('delete_inbox_item', { id }),

  getRecoverThought: () => invoke<RecoverThoughtView>('get_recover_thought'),
  getDailyCheckin: () => invoke<DailyCheckinView>('get_daily_checkin'),
  dismissDailyCheckin: () => invoke<AppSettings>('dismiss_daily_checkin'),
  importRealSeedTasks: () => invoke<SeedImportReport>('import_real_seed_tasks'),
  setPopupGroupExpanded: (groupKey: string, expanded: boolean) =>
    invoke<void>('set_popup_group_expanded', { groupKey, expanded }),
  openPopupSection: (section: string) => invoke<void>('open_popup_section', { section }),

  createCategory: (name: string, color: string) =>
    invoke<Category>('create_category', { name, color }),
  updateCategory: (id: string, name: string, color: string) =>
    invoke<Category>('update_category', { id, name, color }),
  deleteCategory: (id: string) => invoke<void>('delete_category', { id }),

  createAiTask: (input: CreateAiTaskInput) => invoke<AiTask>('create_ai_task', { input }),
  updateAiTask: (input: UpdateAiTaskInput) => invoke<AiTask>('update_ai_task', { input }),
  deleteAiTask: (id: string) => invoke<void>('delete_ai_task', { id }),

  activateEnoughForToday: () => invoke<RestState>('activate_enough_for_today'),
  undoEnoughForToday: (resumePreviousTask: boolean) =>
    invoke<RestState>('undo_enough_for_today', { resumePreviousTask }),

  getLedgerReport: (rangeStart: string, rangeEnd: string) =>
    invoke<LedgerReport>('get_ledger_report', { rangeStart, rangeEnd }),
  createManualTimeEntry: (input: {
    task_id: string;
    started_at: string;
    ended_at: string;
    note?: string;
  }) => invoke<TimeEntry>('create_manual_time_entry', { input }),
  updateTimeEntry: (input: {
    id: string;
    started_at?: string;
    ended_at?: string;
    duration_seconds?: number;
    note?: string;
  }) => invoke<TimeEntry>('update_time_entry', { input }),
  deleteTimeEntry: (id: string) => invoke<void>('delete_time_entry', { id }),
  listPlanChanges: (limit = 120) => invoke<PlanChange[]>('list_plan_changes', { limit }),
  listAppUsageEntries: (limit = 100) => invoke<AppUsageEntry[]>('list_app_usage_entries', { limit }),
  clearAppUsage: () => invoke<number>('clear_app_usage'),

  saveSettings: (settings: AppSettings) =>
    invoke<[AppSettings, string[]]>('save_settings', { settings }),
  getShortcutConflicts: () => invoke<string[]>('get_shortcut_conflicts'),
  getAutostartStatus: () => invoke<boolean>('get_autostart_status'),

  setPopupEditingGuard: (editing: boolean) => invoke<void>('set_popup_editing_guard', { editing }),
  togglePopup: (focusQuickAdd = false) => invoke<void>('toggle_popup', { focusQuickAdd }),
  hidePopup: () => invoke<void>('hide_popup'),
  openManager: () => invoke<void>('open_manager'),
  toggleCapsuleCollapsed: () => invoke<AppSettings>('toggle_capsule_collapsed'),
  capsuleDragMove: (x: number, y: number) => invoke<void>('capsule_drag_move', { x, y }),
  capsuleGetOuterPosition: () => invoke<[number, number]>('capsule_get_outer_position'),
  capsuleSnapEdge: () => invoke<CapsulePosition>('capsule_snap_edge'),
  showCapsule: () => invoke<void>('show_capsule'),

  exportJsonFile: (path: string) => invoke<void>('export_json_file', { path }),
  exportMarkdownFile: (path: string) => invoke<void>('export_markdown_file', { path }),
  importJsonFile: (path: string) => invoke<void>('import_json_file', { path }),
  listBackups: () => invoke<string[]>('list_backups'),
  createManualBackup: () => invoke<string>('create_manual_backup'),
  restoreSqliteBackup: (backupPath: string) =>
    invoke<void>('restore_sqlite_backup', { backupPath }),

  getPetStatus: (skin: PetSkinId, customAssetDir: string | null) =>
    invoke<PetSkinStatus>('get_pet_status', { skin, customAssetDir }),
  getDataPaths: () => invoke<[string, string]>('get_data_paths'),
};

export function onSnapshotChanged(cb: () => void): Promise<UnlistenFn> {
  return listen('littletick://snapshot-changed', () => cb());
}

export function onFocusQuickAdd(cb: () => void): Promise<UnlistenFn> {
  return listen('littletick://focus-quick-add', () => cb());
}

export function onPopupSection(cb: (section: string) => void): Promise<UnlistenFn> {
  return listen<string>('littletick://popup-section', (ev) => cb(ev.payload));
}
