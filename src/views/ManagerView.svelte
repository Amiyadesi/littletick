<script lang="ts">
  import { onMount } from 'svelte';
  import { open as dialogOpen, save as dialogSave } from '@tauri-apps/plugin-dialog';
  import { api, onSnapshotChanged } from '../lib/api';
  import type {
    AiTask,
    AiTaskStatus,
    AppSettings,
    AppSnapshot,
    Category,
    DailyCheckinView,
    ExecutionType,
    LedgerReport,
    PetSkinStatus,
    PlanChange,
    PlanSource,
    Task,
    TaskStatus,
    TaskType,
    TimeEntry,
  } from '../lib/types';
  import { getDict } from '../lib/i18n';
  import {
    applyDocumentTheme,
    formatDateTimeShort,
    formatDurationCompact,
    formatMinutesLabel,
    formatSecondsShort,
    localDateIso,
  } from '../lib/utils/format';
  import QuickAddBar from '../lib/components/QuickAddBar.svelte';
  import TaskItem from '../lib/components/TaskItem.svelte';
  import BudgetBar from '../lib/components/BudgetBar.svelte';
  import TaskEditor from '../lib/components/TaskEditor.svelte';
  import CarryOverBanner from '../lib/components/CarryOverBanner.svelte';
  import EnoughModal from '../lib/components/EnoughModal.svelte';
  import BarChart from '../lib/components/BarChart.svelte';
  import PetSlot from '../lib/components/PetSlot.svelte';

  type Page = 'today' | 'inbox' | 'pool' | 'ai' | 'ledger' | 'history' | 'settings';

  let page = $state<Page>('today');
  let snap = $state<AppSnapshot | null>(null);
  let tickOffset = $state(0);
  let editingTask = $state<Task | null>(null);
  let showEnoughModal = $state(false);
  let toast = $state('');
  let toastTimer: ReturnType<typeof setTimeout> | null = null;

  // Pool state
  let poolTasks = $state<Task[]>([]);
  let poolQuery = $state('');
  let poolStatus = $state<string>('');
  let poolType = $state<string>('');
  let poolCategory = $state<string>('');
  let poolExec = $state<string>('');
  let poolSource = $state<string>('');
  let poolTopLevelOnly = $state(true);
  let poolShowArchived = $state(false);
  let poolShowDeleted = $state(false);
  let newCatName = $state('');
  let newCatColor = $state('#B49CFA');
  let expandedParentId = $state<string | null>(null);
  let expandedSubtasks = $state<Task[]>([]);
  let newSubtaskTitle = $state('');

  // Inbox & Check-in state
  let inboxDraft = $state('');
  let inboxNotes = $state('');
  let checkin = $state<DailyCheckinView | null>(null);
  let showCheckinModal = $state(false);
  let checkinAutoShownOnce = false;

  // Drag reorder state
  let dragTaskId = $state<string | null>(null);

  // AI state
  let aiTitle = $state('');
  let aiAgent = $state('Codex');
  let aiProject = $state('');
  let aiStatus = $state<AiTaskStatus>('running');
  let aiPath = $state('');
  let aiNote = $state('');
  let editingAi = $state<AiTask | null>(null);

  // Ledger state
  let ledgerRange = $state<'today' | 'week' | 'month'>('week');
  let ledger = $state<LedgerReport | null>(null);
  let manualTaskId = $state('');
  let manualStart = $state('');
  let manualEnd = $state('');
  let manualNote = $state('');
  let editingEntry = $state<TimeEntry | null>(null);
  let editEntryMins = $state('');
  let editEntryNote = $state('');

  // History state
  let planChanges = $state<PlanChange[]>([]);
  let completedTasks = $state<Task[]>([]);

  // Settings state
  let draftSettings = $state<AppSettings | null>(null);
  let shortcutConflicts = $state<string[]>([]);
  let backups = $state<string[]>([]);
  let dataPaths = $state<[string, string]>(['', '']);
  let petStatus = $state<PetSkinStatus | null>(null);
  let showUsageConsentModal = $state(false);

  const dict = $derived(getDict(snap?.settings.locale ?? 'zh-CN'));
  const catMap = $derived(new Map((snap?.categories ?? []).map((c) => [c.id, c])));
  const active = $derived(snap?.active_timer ?? null);
  const liveSecs = $derived(active ? active.total_task_seconds + tickOffset : 0);

  const plannedToday = $derived(
    (snap?.today_tasks ?? []).filter(
      (t) => t.execution_type === 'human' && t.plan_source === 'planned',
    ),
  );
  const adHocToday = $derived(
    (snap?.today_tasks ?? []).filter(
      (t) => t.execution_type === 'human' && t.plan_source === 'ad_hoc',
    ),
  );
  const unfinishedToday = $derived(
    (snap?.today_tasks ?? []).filter(
      (t) =>
        t.execution_type === 'human' &&
        t.status !== 'completed' &&
        t.status !== 'archived',
    ),
  );

  function notify(msg: string) {
    toast = msg;
    if (toastTimer) clearTimeout(toastTimer);
    toastTimer = setTimeout(() => (toast = ''), 3200);
  }

  $effect(() => {
    if (!active) return;
    const id = setInterval(() => {
      tickOffset += 1;
    }, 1000);
    return () => clearInterval(id);
  });

  async function refreshAll() {
    try {
      const next = await api.getSnapshot();
      snap = next;
      tickOffset = 0;
      applyDocumentTheme(next.settings.theme);
      if (!draftSettings) {
        draftSettings = structuredClone(next.settings);
      }
      if (page === 'pool') await loadPool();
      if (page === 'ledger') await loadLedger();
      if (page === 'history') await loadHistory();
      if (page === 'settings') await loadSettingsExtras();
      if (next.daily_checkin_needed && !checkinAutoShownOnce) {
        checkinAutoShownOnce = true;
        checkin = await api.getDailyCheckin();
        showCheckinModal = true;
      }
    } catch (e) {
      notify(`读取数据失败: ${e}`);
    }
  }

  async function loadPool() {
    poolTasks = await api.listTasks({
      query: poolQuery.trim() || null,
      status: (poolStatus || null) as TaskStatus | null,
      task_type: (poolType || null) as TaskType | null,
      category_id: poolCategory || null,
      execution_type: (poolExec || null) as ExecutionType | null,
      plan_source: (poolSource || null) as PlanSource | null,
      top_level_only: poolTopLevelOnly,
      include_archived: poolShowArchived,
      include_deleted: poolShowDeleted,
    });
    if (expandedParentId) {
      expandedSubtasks = await api.listSubtasks(expandedParentId);
    }
  }

  async function toggleExpandSubtasks(task: Task) {
    if (expandedParentId === task.id) {
      expandedParentId = null;
      expandedSubtasks = [];
      return;
    }
    expandedParentId = task.id;
    expandedSubtasks = await api.listSubtasks(task.id);
  }

  async function addSubtask(e: SubmitEvent) {
    e.preventDefault();
    if (!expandedParentId || !newSubtaskTitle.trim()) return;
    await api.createTask({
      title: newSubtaskTitle.trim(),
      parent_task_id: expandedParentId,
      task_type: 'task',
      plan_source: 'planned',
    });
    newSubtaskTitle = '';
    await refreshAll();
  }

  async function toggleFocus(task: Task) {
    try {
      const currently = task.is_today_focus && task.focus_date === snap?.today_date;
      await api.setTaskTodayFocus(task.id, !currently);
      await refreshAll();
    } catch (err) {
      notify(String(err));
    }
  }

  async function addInbox(e: SubmitEvent) {
    e.preventDefault();
    if (!inboxDraft.trim()) return;
    await api.createInboxItem(inboxDraft.trim(), inboxNotes.trim());
    inboxDraft = '';
    inboxNotes = '';
    await refreshAll();
    notify('已存入收件箱（不计入今日待办）');
  }

  async function loadLedger() {
    const end = localDateIso(0);
    const start =
      ledgerRange === 'today'
        ? end
        : ledgerRange === 'week'
          ? localDateIso(-6)
          : localDateIso(-29);
    ledger = await api.getLedgerReport(start, end);
    if (!manualTaskId && snap && snap.today_tasks.length > 0) {
      manualTaskId = snap.today_tasks[0].id;
    }
  }

  async function loadHistory() {
    const [changes, done] = await Promise.all([
      api.listPlanChanges(150),
      api.listTasks({ status: 'completed', include_archived: true }),
    ]);
    planChanges = changes;
    completedTasks = done;
  }

  async function loadSettingsExtras() {
    const [conflicts, bk, paths] = await Promise.all([
      api.getShortcutConflicts(),
      api.listBackups(),
      api.getDataPaths(),
    ]);
    shortcutConflicts = conflicts;
    backups = bk;
    dataPaths = paths;
    if (draftSettings) {
      petStatus = await api.getPetStatus(
        draftSettings.pet.skin,
        draftSettings.pet.custom_asset_dir,
      );
    }
  }

  async function switchPage(next: Page) {
    page = next;
    if (next === 'pool') await loadPool();
    if (next === 'ledger') await loadLedger();
    if (next === 'history') await loadHistory();
    if (next === 'settings') {
      if (snap) draftSettings = structuredClone(snap.settings);
      await loadSettingsExtras();
    }
  }

  onMount(() => {
    void refreshAll();
    let unSnap: (() => void) | null = null;
    void onSnapshotChanged(() => void refreshAll()).then((fn) => (unSnap = fn));
    const mq = window.matchMedia?.('(prefers-color-scheme: dark)');
    const onTheme = () => {
      if (snap?.settings.theme === 'system') applyDocumentTheme('system');
    };
    mq?.addEventListener('change', onTheme);
    return () => {
      unSnap?.();
      mq?.removeEventListener('change', onTheme);
    };
  });

  // Task actions
  async function toggleComplete(task: Task) {
    if (task.status === 'completed') {
      await api.updateTask({ id: task.id, status: 'todo' });
    } else {
      await api.completeTask(task.id);
    }
    await refreshAll();
  }

  async function startOrPause(task: Task) {
    if (task.status === 'in_progress') {
      await api.pauseActiveTimer();
    } else {
      await api.startTask(task.id);
    }
    await refreshAll();
  }

  async function moveTask(task: Task, date: string | null) {
    await api.updateTask({ id: task.id, planned_date: date });
    await refreshAll();
  }

  async function archiveTask(task: Task) {
    await api.updateTask({ id: task.id, status: 'archived' });
    await refreshAll();
  }

  async function deleteTask(task: Task) {
    await api.deleteTask(task.id);
    notify('已移入回收站，可在任务池中恢复');
    await refreshAll();
  }

  async function handleReorderDrop(list: Task[], targetTask: Task) {
    if (!dragTaskId || dragTaskId === targetTask.id) return;
    const ids = list.map((t) => t.id);
    const fromIdx = ids.indexOf(dragTaskId);
    const toIdx = ids.indexOf(targetTask.id);
    if (fromIdx < 0 || toIdx < 0) return;
    ids.splice(fromIdx, 1);
    ids.splice(toIdx, 0, dragTaskId);
    dragTaskId = null;
    await api.reorderTasks(ids);
    await refreshAll();
  }

  async function addCategory(e: SubmitEvent) {
    e.preventDefault();
    if (!newCatName.trim()) return;
    try {
      await api.createCategory(newCatName.trim(), newCatColor);
      newCatName = '';
      await refreshAll();
      notify('已添加自定义分类');
    } catch (err) {
      notify(String(err));
    }
  }

  async function removeCategory(cat: Category) {
    try {
      await api.deleteCategory(cat.id);
      await refreshAll();
      notify(`已删除分类「${cat.name}」`);
    } catch (err) {
      notify(String(err));
    }
  }

  // AI task actions
  async function createAi(e: SubmitEvent) {
    e.preventDefault();
    if (!aiTitle.trim() || !aiAgent.trim()) return;
    await api.createAiTask({
      title: aiTitle.trim(),
      agent_name: aiAgent.trim(),
      project_name: aiProject.trim(),
      status: aiStatus,
      project_path: aiPath.trim() || null,
      result_note: aiNote.trim() || null,
    });
    aiTitle = '';
    aiProject = '';
    aiPath = '';
    aiNote = '';
    await refreshAll();
    notify('已记录 AI 后台任务');
  }

  async function saveAiEdit(e: SubmitEvent) {
    e.preventDefault();
    if (!editingAi) return;
    await api.updateAiTask({
      id: editingAi.id,
      title: editingAi.title,
      agent_name: editingAi.agent_name,
      project_name: editingAi.project_name,
      status: editingAi.status,
      project_path: editingAi.project_path,
      result_note: editingAi.result_note,
      result_url: editingAi.result_url,
    });
    editingAi = null;
    await refreshAll();
  }

  // Manual time entry
  async function addManualEntry(e: SubmitEvent) {
    e.preventDefault();
    if (!manualTaskId || !manualStart || !manualEnd) return;
    try {
      await api.createManualTimeEntry({
        task_id: manualTaskId,
        started_at: new Date(manualStart).toISOString(),
        ended_at: new Date(manualEnd).toISOString(),
        note: manualNote,
      });
      manualStart = '';
      manualEnd = '';
      manualNote = '';
      await refreshAll();
      notify('已添加手动时间记录');
    } catch (err) {
      notify(String(err));
    }
  }

  async function saveEntryEdit(e: SubmitEvent) {
    e.preventDefault();
    if (!editingEntry) return;
    const mins = Number.parseFloat(editEntryMins);
    await api.updateTimeEntry({
      id: editingEntry.id,
      duration_seconds: Number.isFinite(mins) && mins >= 0 ? Math.round(mins * 60) : undefined,
      note: editEntryNote,
    });
    editingEntry = null;
    await refreshAll();
    notify('已修正时间记录');
  }

  // Settings & backup actions
  async function saveSettingsNow() {
    if (!draftSettings) return;
    try {
      const [saved, conflicts] = await api.saveSettings(draftSettings);
      draftSettings = structuredClone(saved);
      shortcutConflicts = conflicts;
      applyDocumentTheme(saved.theme);
      await refreshAll();
      notify(conflicts.length > 0 ? '设置已保存，但存在快捷键冲突' : '设置已保存');
    } catch (err) {
      notify(`保存失败: ${err}`);
    }
  }

  async function pauseReminders(minutes: number) {
    if (!draftSettings) return;
    draftSettings.reminders.paused_until = new Date(Date.now() + minutes * 60_000).toISOString();
    await saveSettingsNow();
  }

  async function resumeReminders() {
    if (!draftSettings) return;
    draftSettings.reminders.paused_until = null;
    draftSettings.reminders.dnd = false;
    await saveSettingsNow();
  }

  async function exportJson() {
    const target = await dialogSave({
      defaultPath: `littletick-backup-${localDateIso(0)}.json`,
      filters: [{ name: 'JSON', extensions: ['json'] }],
    });
    if (!target) return;
    await api.exportJsonFile(target);
    notify(`已导出 JSON 备份`);
  }

  async function exportMd() {
    const target = await dialogSave({
      defaultPath: `littletick-export-${localDateIso(0)}.md`,
      filters: [{ name: 'Markdown', extensions: ['md'] }],
    });
    if (!target) return;
    await api.exportMarkdownFile(target);
    notify(`已导出 Markdown`);
  }

  async function importJson() {
    const target = await dialogOpen({
      multiple: false,
      filters: [{ name: 'JSON', extensions: ['json'] }],
    });
    if (!target || typeof target !== 'string') return;
    try {
      await api.importJsonFile(target);
      draftSettings = null;
      await refreshAll();
      notify('已恢复 JSON 备份（原数据库已自动留存备份）');
    } catch (err) {
      notify(`导入失败: ${err}`);
    }
  }

  async function manualBackup() {
    const path = await api.createManualBackup();
    await loadSettingsExtras();
    notify(`已创建备份: ${path.split(/[\\/]/).pop()}`);
  }

  async function restoreBackup(path: string) {
    try {
      await api.restoreSqliteBackup(path);
      draftSettings = null;
      await refreshAll();
      notify('已从备份恢复数据');
    } catch (err) {
      notify(`恢复失败: ${err}`);
    }
  }

  async function pickPetAssetDir() {
    const dir = await dialogOpen({ directory: true, multiple: false });
    if (!dir || typeof dir !== 'string' || !draftSettings) return;
    draftSettings.pet.custom_asset_dir = dir;
    petStatus = await api.getPetStatus(draftSettings.pet.skin, dir);
  }

  async function validatePet() {
    if (!draftSettings) return;
    petStatus = await api.getPetStatus(
      draftSettings.pet.skin,
      draftSettings.pet.custom_asset_dir,
    );
  }
</script>

<div class="shell">
  <aside class="sidebar">
    <div class="brand">
      <div class="logo"></div>
      <div>
        <div class="brand-name">LittleTick</div>
        <div class="brand-sub">小小待办</div>
      </div>
    </div>

    <nav class="nav">
      <button class={{ active: page === 'today' }} onclick={() => switchPage('today')}>
        <span>{dict.nav.today}</span>
        {#if snap}
          <span class="nav-count tabular">{snap.today_remaining_count}</span>
        {/if}
      </button>
      <button class={{ active: page === 'inbox' }} onclick={() => switchPage('inbox')}>
        <span>收件箱</span>
        {#if (snap?.inbox_open_count ?? 0) > 0}
          <span class="nav-count tabular">{snap?.inbox_open_count}</span>
        {/if}
      </button>
      <button class={{ active: page === 'pool' }} onclick={() => switchPage('pool')}>
        <span>{dict.nav.pool}</span>
      </button>
      <button class={{ active: page === 'ai' }} onclick={() => switchPage('ai')}>
        <span>{dict.nav.ai}</span>
        {#if (snap?.ai_active_count ?? 0) > 0}
          <span class="nav-count mint tabular">{snap?.ai_active_count}</span>
        {/if}
      </button>
      <button class={{ active: page === 'ledger' }} onclick={() => switchPage('ledger')}>
        <span>{dict.nav.ledger}</span>
      </button>
      <button class={{ active: page === 'history' }} onclick={() => switchPage('history')}>
        <span>{dict.nav.history}</span>
      </button>
      <button class={{ active: page === 'settings' }} onclick={() => switchPage('settings')}>
        <span>{dict.nav.settings}</span>
      </button>
    </nav>

    <div class="sidebar-foot">
      {#if active}
        <div class="mini-active">
          <div class="mini-active-label">正在专注</div>
          <div class="mini-active-title" title={active.task_title}>{active.task_title}</div>
          <div class="mini-active-row tabular">
            <span>{formatDurationCompact(liveSecs)}</span>
            <button class="btn btn-sm" onclick={async () => { await api.pauseActiveTimer(); await refreshAll(); }}>
              暂停
            </button>
          </div>
        </div>
      {/if}
      <button class="btn btn-sm btn-ghost full" onclick={() => api.showCapsule()}>
        显示桌面胶囊
      </button>
    </div>
  </aside>

  <main class="content scroll-y">
    {#if snap?.db_recovery_notice}
      <div class="alert alert-warn">{snap.db_recovery_notice}</div>
    {/if}

    {#if snap?.settlement_notice}
      <div class="alert alert-info">
        <span>
          重启/休眠保护：已结算「{snap.settlement_notice.task_title}」{Math.round(snap.settlement_notice.settled_seconds / 60)} 分钟，未计入中断时长。
        </span>
        <button class="btn btn-sm btn-ghost" onclick={async () => { await api.dismissSettlementNotice(); await refreshAll(); }}>
          知道了
        </button>
      </div>
    {/if}

    {#if page === 'today' && snap}
      <header class="page-head">
        <div>
          <h2>{dict.nav.today}</h2>
          <span class="muted tabular">
            {snap.today_date} · 已完成 {snap.today_completed_count}/{snap.today_total_count}
          </span>
        </div>
        <div class="head-actions">
          {#if snap.rest_state.active}
            <button class="btn btn-mint" onclick={async () => { await api.undoEnoughForToday(true); await refreshAll(); }}>
              撤销休息
            </button>
          {:else}
            <button class="btn btn-mint" onclick={() => (showEnoughModal = true)}>
              {dict.common.enoughForToday}
            </button>
          {/if}
        </div>
      </header>

      {#if snap.rest_state.active}
        <div class="alert alert-mint">
          <span>当前处于“今天够了”休息状态，非紧急提醒已暂停；AI 后台任务照常显示。</span>
          <button class="btn btn-sm" onclick={async () => { await api.undoEnoughForToday(false); await refreshAll(); }}>
            {dict.common.undo}
          </button>
        </div>
      {/if}

      <BudgetBar budget={snap.budget} {dict} />

      <CarryOverBanner tasks={snap.carry_over_tasks} onChanged={refreshAll} />

      <div class="card">
        <QuickAddBar
          categories={snap.categories}
          {dict}
          defaultSource="planned"
          onCreated={refreshAll}
        />
      </div>

      {#if snap.today_focus_tasks.length > 0}
        <section class="section">
          <div class="section-head">
            <h3>★ 今日重点</h3>
            <span class="muted tabular">{snap.today_focus_tasks.length}/{snap.settings.today_focus_limit} 项</span>
          </div>
          <div class="list">
            {#each snap.today_focus_tasks as task (task.id)}
              <TaskItem
                {task}
                category={catMap.get(task.category_id)}
                {dict}
                activeElapsedSeconds={active?.task_id === task.id ? liveSecs : null}
                isFocusToday={true}
                onToggleComplete={toggleComplete}
                onStartOrPause={startOrPause}
                onToggleFocus={toggleFocus}
                onEdit={(t) => (editingTask = t)}
              />
            {/each}
          </div>
        </section>
      {/if}

      <section class="section">
        <div class="section-head">
          <h3>{dict.common.planned}</h3>
          <span class="muted tabular">{plannedToday.length} 项</span>
        </div>
        <div class="list">
          {#each plannedToday as task (task.id)}
            <TaskItem
              {task}
              category={catMap.get(task.category_id)}
              {dict}
              draggable={true}
              activeElapsedSeconds={active?.task_id === task.id ? liveSecs : null}
              isFocusToday={task.is_today_focus && task.focus_date === snap.today_date}
              onToggleComplete={toggleComplete}
              onStartOrPause={startOrPause}
              onToggleFocus={toggleFocus}
              onEdit={(t) => (editingTask = t)}
              onMoveToTomorrow={(t) => moveTask(t, localDateIso(1))}
              onMoveToBacklog={(t) => moveTask(t, null)}
              onArchive={archiveTask}
              onDelete={deleteTask}
              onDragStart={(t) => (dragTaskId = t.id)}
              onDrop={(t) => handleReorderDrop(plannedToday, t)}
            />
          {:else}
            <div class="empty-card">还没有原定计划，可以上方添加或从任务池排入。</div>
          {/each}
        </div>
      </section>

      <section class="section">
        <div class="section-head">
          <h3>{dict.common.adHoc}</h3>
          <span class="muted tabular">{adHocToday.length} 项 · 不会覆盖原定计划</span>
        </div>
        <div class="list">
          {#each adHocToday as task (task.id)}
            <TaskItem
              {task}
              category={catMap.get(task.category_id)}
              {dict}
              draggable={true}
              activeElapsedSeconds={active?.task_id === task.id ? liveSecs : null}
              onToggleComplete={toggleComplete}
              onStartOrPause={startOrPause}
              onEdit={(t) => (editingTask = t)}
              onMoveToTomorrow={(t) => moveTask(t, localDateIso(1))}
              onMoveToBacklog={(t) => moveTask(t, null)}
              onArchive={archiveTask}
              onDelete={deleteTask}
              onDragStart={(t) => (dragTaskId = t.id)}
              onDrop={(t) => handleReorderDrop(adHocToday, t)}
            />
          {:else}
            <div class="empty-card">暂无临时插入事项。</div>
          {/each}
        </div>
      </section>
    {/if}

    {#if page === 'inbox' && snap}
      <header class="page-head">
        <div>
          <h2>临时想法收件箱（Inbox）</h2>
          <span class="muted">先记录下来，无需立刻决定分类、优先级或日期；不会计入今日待办数量。</span>
        </div>
      </header>

      <form class="card" onsubmit={addInbox}>
        <input class="field" placeholder="写下突然冒出的想法…" bind:value={inboxDraft} required />
        <textarea class="textarea" rows="2" placeholder="可选补充说明…" bind:value={inboxNotes}></textarea>
        <div class="form-right">
          <button type="submit" class="btn btn-primary">存入收件箱</button>
        </div>
      </form>

      <div class="list">
        {#each snap.inbox_items as item (item.id)}
          <div class="card inbox-mgr-row">
            <div>
              <strong>{item.content}</strong>
              {#if item.notes}<div class="muted">{item.notes}</div>{/if}
            </div>
            <div class="row-ops wrap">
              <button class="btn btn-sm" onclick={async () => { await api.convertInboxToTask(item.id, 'daily_plan', localDateIso(0)); await refreshAll(); }}>转为今日计划</button>
              <button class="btn btn-sm" onclick={async () => { await api.convertInboxToTask(item.id, 'task', null); await refreshAll(); }}>转入任务池</button>
              <button class="btn btn-sm" onclick={async () => { await api.convertInboxToTask(item.id, 'goal', null); await refreshAll(); }}>转为长期目标</button>
              <button class="btn btn-sm btn-ghost" onclick={async () => { await api.updateInboxStatus(item.id, 'archived'); await refreshAll(); }}>归档</button>
              <button class="btn btn-sm btn-danger" onclick={async () => { await api.deleteInboxItem(item.id); await refreshAll(); }}>删除</button>
            </div>
          </div>
        {:else}
          <div class="empty-card">收件箱是空的。</div>
        {/each}
      </div>
    {/if}

    {#if page === 'pool' && snap}
      <header class="page-head">
        <h2>{dict.nav.pool}</h2>
      </header>

      <div class="card filter-bar">
        <input
          class="field"
          placeholder={dict.common.search}
          bind:value={poolQuery}
          oninput={() => loadPool()}
        />
        <select class="select" bind:value={poolType} onchange={() => loadPool()}>
          <option value="">全部类型</option>
          <option value="task">普通待办</option>
          <option value="daily_plan">当日计划</option>
          <option value="event">固定日程</option>
          <option value="expiring_task">限时事项</option>
          <option value="goal">长期目标</option>
          <option value="recurring_task">周期事项</option>
        </select>
        <select class="select" bind:value={poolStatus} onchange={() => loadPool()}>
          <option value="">全部状态</option>
          <option value="unscheduled">待安排</option>
          <option value="todo">待开始</option>
          <option value="in_progress">进行中</option>
          <option value="paused">已暂停</option>
          <option value="waiting">等待中</option>
          <option value="completed">已完成</option>
          <option value="archived">已归档</option>
        </select>
        <select class="select" bind:value={poolCategory} onchange={() => loadPool()}>
          <option value="">全部分类</option>
          {#each snap.categories as c}
            <option value={c.id}>{c.name}</option>
          {/each}
        </select>
        <select class="select" bind:value={poolSource} onchange={() => loadPool()}>
          <option value="">全部来源</option>
          <option value="planned">原定计划</option>
          <option value="ad_hoc">临时插入</option>
        </select>
        <select class="select" bind:value={poolExec} onchange={() => loadPool()}>
          <option value="">全部执行方式</option>
          <option value="human">自己执行</option>
          <option value="ai">AI 后台</option>
        </select>
        <label class="inline-check">
          <input type="checkbox" bind:checked={poolTopLevelOnly} onchange={() => loadPool()} />
          仅顶层
        </label>
        <label class="inline-check">
          <input type="checkbox" bind:checked={poolShowArchived} onchange={() => loadPool()} />
          含归档
        </label>
        <label class="inline-check">
          <input type="checkbox" bind:checked={poolShowDeleted} onchange={() => loadPool()} />
          含回收站
        </label>
      </div>

      <div class="card">
        <QuickAddBar
          categories={snap.categories}
          {dict}
          defaultToToday={false}
          defaultSource="planned"
          onCreated={refreshAll}
        />
      </div>

      <div class="list">
        {#each poolTasks as task (task.id)}
          {#if task.deleted_at}
            <div class="trash-row">
              <span>{task.title} <small class="muted">（回收站）</small></span>
              <div class="row-ops">
                <button class="btn btn-sm" onclick={async () => { await api.restoreTask(task.id); await refreshAll(); }}>
                  恢复
                </button>
                <button class="btn btn-sm btn-danger" onclick={async () => { await api.purgeTask(task.id); await refreshAll(); }}>
                  彻底删除
                </button>
              </div>
            </div>
          {:else}
            <TaskItem
              {task}
              category={catMap.get(task.category_id)}
              {dict}
              draggable={true}
              activeElapsedSeconds={active?.task_id === task.id ? liveSecs : null}
              subtaskCount={snap.subtask_counts[task.id] ?? null}
              isFocusToday={task.is_today_focus && task.focus_date === snap.today_date}
              onToggleComplete={toggleComplete}
              onStartOrPause={startOrPause}
              onToggleFocus={toggleFocus}
              onExpandSubtasks={toggleExpandSubtasks}
              onEdit={(t) => (editingTask = t)}
              onMoveToToday={(t) => moveTask(t, localDateIso(0))}
              onMoveToTomorrow={(t) => moveTask(t, localDateIso(1))}
              onMoveToBacklog={task.planned_date ? (t) => moveTask(t, null) : undefined}
              onArchive={task.status === 'archived'
                ? async (t) => { await api.restoreTask(t.id); await refreshAll(); }
                : archiveTask}
              onDelete={deleteTask}
              onDragStart={(t) => (dragTaskId = t.id)}
              onDrop={(t) => handleReorderDrop(poolTasks, t)}
            />
            {#if expandedParentId === task.id}
              <div class="subtask-drawer">
                {#each expandedSubtasks as sub (sub.id)}
                  <TaskItem
                    task={sub}
                    category={catMap.get(sub.category_id)}
                    {dict}
                    compact={true}
                    onToggleComplete={toggleComplete}
                    onStartOrPause={startOrPause}
                    onEdit={(t) => (editingTask = t)}
                    onMoveToToday={(t) => moveTask(t, localDateIso(0))}
                    onDelete={deleteTask}
                  />
                {:else}
                  <div class="muted">暂无子任务，可从下方拆解添加（子任务不会自动涌入今日计划）。</div>
                {/each}
                <form class="subtask-form" onsubmit={addSubtask}>
                  <input class="field" placeholder="添加子任务…" bind:value={newSubtaskTitle} />
                  <button type="submit" class="btn btn-sm btn-primary">添加</button>
                </form>
              </div>
            {/if}
            <div class="pool-sub-hint">
              <button class="text-op" onclick={() => toggleExpandSubtasks(task)}>
                {expandedParentId === task.id ? '收起子任务' : '管理子任务 / 拆解步骤'}
              </button>
            </div>
          {/if}
        {:else}
          <div class="empty-card">没有匹配筛选条件的任务。</div>
        {/each}
      </div>

      <div class="card cat-manager">
        <h3>分类管理</h3>
        <div class="cat-chips">
          {#each snap.categories as c (c.id)}
            <span class="cat-item">
              <i style:background={c.color}></i>
              {c.name}
              {#if !c.is_default}
                <button class="mini-del" onclick={() => removeCategory(c)} title="删除自定义分类">×</button>
              {/if}
            </span>
          {/each}
        </div>
        <form class="cat-form" onsubmit={addCategory}>
          <input class="field" placeholder="新分类名称" bind:value={newCatName} />
          <input type="color" class="color-pick" bind:value={newCatColor} />
          <button class="btn btn-primary btn-sm" type="submit">添加分类</button>
        </form>
      </div>
    {/if}

    {#if page === 'ai' && snap}
      <header class="page-head">
        <div>
          <h2>{dict.nav.ai}</h2>
          <span class="muted">AI 任务可并行追踪，其运行时长不会自动计入个人专注时间。</span>
        </div>
      </header>

      <form class="card ai-form" onsubmit={createAi}>
        <input class="field" placeholder="任务名称（如：重构存档系统）" bind:value={aiTitle} required />
        <input class="field" placeholder="代理名称（如：Codex / Gemini / Local Agent）" bind:value={aiAgent} required />
        <input class="field" placeholder="项目名称" bind:value={aiProject} />
        <select class="select" bind:value={aiStatus}>
          <option value="queued">排队中</option>
          <option value="running">执行中</option>
          <option value="waiting_confirm">等待确认</option>
          <option value="completed">已完成</option>
          <option value="failed">失败</option>
        </select>
        <input class="field span-2" placeholder="可选：项目本地路径" bind:value={aiPath} />
        <input class="field span-2" placeholder="可选：结果说明或备注" bind:value={aiNote} />
        <div class="span-2 form-right">
          <button type="submit" class="btn btn-primary">记录 AI 任务</button>
        </div>
      </form>

      <div class="list">
        {#each snap.ai_tasks as ai (ai.id)}
          <div class="ai-card">
            <div class="ai-card-top">
              <div>
                <strong>{ai.title}</strong>
                <div class="ai-tags">
                  <span class="chip chip-lavender">{ai.agent_name}</span>
                  {#if ai.project_name}
                    <span class="chip chip-muted">{ai.project_name}</span>
                  {/if}
                  <span class="muted tabular">更新 {formatDateTimeShort(ai.updated_at)}</span>
                </div>
              </div>
              <div class="row-ops">
                <select
                  class="select compact-select"
                  value={ai.status}
                  onchange={async (e) => {
                    const v = (e.currentTarget as HTMLSelectElement).value as AiTaskStatus;
                    await api.updateAiTask({ id: ai.id, status: v });
                    await refreshAll();
                  }}
                >
                  <option value="queued">排队中</option>
                  <option value="running">执行中</option>
                  <option value="waiting_confirm">等待确认</option>
                  <option value="completed">已完成</option>
                  <option value="failed">失败</option>
                </select>
                <button class="btn btn-sm" onclick={() => (editingAi = { ...ai })}>编辑</button>
                <button class="btn btn-sm btn-danger" onclick={async () => { await api.deleteAiTask(ai.id); await refreshAll(); }}>
                  删除
                </button>
              </div>
            </div>
            {#if ai.project_path || ai.result_note || ai.result_url}
              <div class="ai-extra">
                {#if ai.project_path}<div>路径：<code>{ai.project_path}</code></div>{/if}
                {#if ai.result_note}<div>说明：{ai.result_note}</div>{/if}
                {#if ai.result_url}<div>链接：<code>{ai.result_url}</code></div>{/if}
              </div>
            {/if}
          </div>
        {:else}
          <div class="empty-card">{dict.empty.ai}</div>
        {/each}
      </div>
    {/if}

    {#if page === 'ledger' && snap}
      <header class="page-head">
        <h2>{dict.nav.ledger}</h2>
        <div class="seg-tabs">
          <button class={{ selected: ledgerRange === 'today' }} onclick={() => { ledgerRange = 'today'; loadLedger(); }}>今日</button>
          <button class={{ selected: ledgerRange === 'week' }} onclick={() => { ledgerRange = 'week'; loadLedger(); }}>本周</button>
          <button class={{ selected: ledgerRange === 'month' }} onclick={() => { ledgerRange = 'month'; loadLedger(); }}>近 30 天</button>
        </div>
      </header>

      {#if ledger}
        <div class="kpi-grid tabular">
          <div class="kpi">
            <span>专注总计</span>
            <strong>{formatSecondsShort(ledger.total_seconds)}</strong>
          </div>
          <div class="kpi">
            <span>原定计划</span>
            <strong class="lav">{formatSecondsShort(ledger.planned_seconds)}</strong>
          </div>
          <div class="kpi">
            <span>临时事项</span>
            <strong class="mint">{formatSecondsShort(ledger.ad_hoc_seconds)}</strong>
          </div>
          <div class="kpi">
            <span>预计总计</span>
            <strong>{formatMinutesLabel(ledger.estimated_minutes)}</strong>
          </div>
          <div class="kpi">
            <span>完成任务</span>
            <strong>{ledger.completed_task_count}</strong>
          </div>
          <div class="kpi">
            <span>AI 完成</span>
            <strong class="mint">{ledger.ai_completed_count}</strong>
          </div>
        </div>

        <div class="card">
          <h3>实际投入与预计对比</h3>
          <BarChart points={ledger.daily_points} />
        </div>

        <div class="card">
          <h3>分类时间分布</h3>
          <div class="cat-bars">
            {#each ledger.by_category as stat (stat.category_id)}
              {@const pct = ledger.total_seconds > 0 ? (stat.total_seconds / ledger.total_seconds) * 100 : 0}
              <div class="bar-row">
                <span class="bar-name">{stat.category_name}</span>
                <div class="bar-track">
                  <div class="bar-fill" style:width="{pct}%" style:background={stat.color}></div>
                </div>
                <span class="bar-val tabular">{formatSecondsShort(stat.total_seconds)}</span>
              </div>
            {:else}
              <div class="muted">当前时间范围内暂无专注记录。</div>
            {/each}
          </div>
        </div>

        <div class="card">
          <h3>专注时间明细与手动补录</h3>
          <form class="manual-form" onsubmit={addManualEntry}>
            <select class="select" bind:value={manualTaskId}>
              {#each snap.today_tasks as t}
                <option value={t.id}>{t.title}</option>
              {/each}
            </select>
            <input type="datetime-local" class="field" bind:value={manualStart} required />
            <input type="datetime-local" class="field" bind:value={manualEnd} required />
            <input class="field" placeholder="备注（可选）" bind:value={manualNote} />
            <button type="submit" class="btn btn-primary btn-sm">补录</button>
          </form>

          <div class="entries">
            {#each ledger.time_entries as e (e.id)}
              <div class="entry-row tabular">
                <span class="entry-title">{e.task_title}</span>
                <span class="chip {e.plan_source === 'planned' ? 'chip-lavender' : 'chip-mint'}">
                  {e.plan_source === 'planned' ? '原定' : '临时'}
                </span>
                <span class="muted">{formatDateTimeShort(e.started_at)}</span>
                <strong>{formatSecondsShort(e.duration_seconds)}</strong>
                {#if e.is_manual}<span class="chip chip-muted">手动</span>{/if}
                <button class="text-op" onclick={() => {
                  editingEntry = e;
                  editEntryMins = String(Math.round(e.duration_seconds / 60));
                  editEntryNote = e.note;
                }}>修正</button>
                <button class="text-op del" onclick={async () => { await api.deleteTimeEntry(e.id); await refreshAll(); }}>删除</button>
              </div>
            {:else}
              <div class="muted">暂无明细记录。</div>
            {/each}
          </div>
        </div>

        <div class="card">
          <div class="section-head">
            <h3>前台应用使用统计（独立展示，不自动判定专注）</h3>
            <span class="chip chip-muted">
              {snap.settings.app_usage_tracking_enabled ? '已开启（仅记录进程名）' : '默认关闭'}
            </span>
          </div>
          {#if ledger.app_usage.length > 0}
            <div class="cat-bars">
              {#each ledger.app_usage as u (u.app_name)}
                {@const pct = ledger.app_usage_total_seconds > 0 ? (u.total_seconds / ledger.app_usage_total_seconds) * 100 : 0}
                <div class="bar-row">
                  <span class="bar-name">{u.app_name}</span>
                  <div class="bar-track">
                    <div class="bar-fill" style:width="{pct}%" style:background="var(--accent-lavender)"></div>
                  </div>
                  <span class="bar-val tabular">{formatSecondsShort(u.total_seconds)}</span>
                </div>
              {/each}
            </div>
          {:else}
            <div class="muted">暂无本地前台应用记录。可在“设置 → 隐私与活动监测”中按需开启或清空。</div>
          {/if}
        </div>
      {/if}
    {/if}

    {#if page === 'history'}
      <header class="page-head">
        <h2>{dict.nav.history}</h2>
      </header>

      <div class="card">
        <h3>已完成任务 ({completedTasks.length})</h3>
        <div class="history-list">
          {#each completedTasks as t (t.id)}
            <div class="history-row">
              <span>{t.title}</span>
              <span class="muted tabular">{formatDateTimeShort(t.completed_at)} · {formatSecondsShort(t.actual_seconds)}</span>
            </div>
          {:else}
            <div class="muted">暂无已完成任务。</div>
          {/each}
        </div>
      </div>

      <div class="card">
        <h3>计划变化历史</h3>
        <div class="history-list">
          {#each planChanges as p (p.id)}
            <div class="history-row">
              <span>{p.summary}</span>
              <span class="muted tabular">{formatDateTimeShort(p.created_at)}</span>
            </div>
          {:else}
            <div class="muted">暂无变化记录。</div>
          {/each}
        </div>
      </div>
    {/if}

    {#if page === 'settings' && draftSettings}
      <header class="page-head">
        <h2>{dict.nav.settings}</h2>
        <button class="btn btn-primary" onclick={saveSettingsNow}>保存设置</button>
      </header>

      <div class="settings-grid">
        <div class="card setting-card">
          <h3>外观与语言</h3>
          <label>
            <span>主题</span>
            <select class="select" bind:value={draftSettings.theme} onchange={() => draftSettings && applyDocumentTheme(draftSettings.theme)}>
              <option value="system">跟随系统</option>
              <option value="light">浅色</option>
              <option value="dark">深色</option>
            </select>
          </label>
          <label>
            <span>语言（预留多语言）</span>
            <select class="select" bind:value={draftSettings.locale}>
              <option value="zh-CN">简体中文</option>
              <option value="en-US">English</option>
              <option value="ja-JP">日本語</option>
            </select>
          </label>
        </div>

        <div class="card setting-card">
          <h3>桌面胶囊与窗口</h3>
          <label>
            <span>透明度（{Math.round(draftSettings.capsule_opacity * 100)}%）</span>
            <input type="range" min="0.45" max="1" step="0.01" bind:value={draftSettings.capsule_opacity} />
          </label>
          <label class="inline-check">
            <input type="checkbox" bind:checked={draftSettings.capsule_always_on_top} />
            胶囊始终置顶
          </label>
          <label class="inline-check">
            <input type="checkbox" bind:checked={draftSettings.capsule_collapsed} />
            折叠迷你模式
          </label>
          <label class="inline-check">
            <input type="checkbox" bind:checked={draftSettings.capsule_hide_in_fullscreen} />
            全屏应用运行时自动隐藏
          </label>
          <label class="inline-check">
            <input type="checkbox" bind:checked={draftSettings.launch_at_startup} />
            开机自动启动（Windows HKCU Run）
          </label>
        </div>

        <div class="card setting-card">
          <h3>全局快捷键</h3>
          <label>
            <span>展开/收起面板</span>
            <input class="field" bind:value={draftSettings.shortcuts.toggle_panel} />
          </label>
          <label>
            <span>快速添加任务</span>
            <input class="field" bind:value={draftSettings.shortcuts.quick_add} />
          </label>
          <label>
            <span>暂停/恢复当前任务</span>
            <input class="field" bind:value={draftSettings.shortcuts.toggle_pause} />
          </label>
          <label>
            <span>找回思路</span>
            <input class="field" bind:value={draftSettings.shortcuts.recover_thought} />
          </label>
          {#if shortcutConflicts.length > 0}
            <div class="alert alert-warn">
              {#each shortcutConflicts as c}
                <div>{c}</div>
              {/each}
            </div>
          {/if}
        </div>

        <div class="card setting-card">
          <h3>每日时间预算</h3>
          <label>
            <span>计算模式</span>
            <select class="select" bind:value={draftSettings.budget.mode}>
              <option value="duration">每日可投入时长</option>
              <option value="end_time">计划结束工作时间</option>
            </select>
          </label>
          {#if draftSettings.budget.mode === 'duration'}
            <label>
              <span>每日可用时间（分钟）</span>
              <input type="number" min="0" max="1440" class="field" bind:value={draftSettings.budget.daily_minutes} />
            </label>
          {:else}
            <label>
              <span>计划结束时间（HH:MM）</span>
              <input type="time" class="field" bind:value={draftSettings.budget.work_end_time} />
            </label>
          {/if}
          <label>
            <span>今日重点任务上限（1–10 项）</span>
            <input type="number" min="1" max="10" class="field" bind:value={draftSettings.today_focus_limit} />
          </label>
          <label class="inline-check">
            <input type="checkbox" bind:checked={draftSettings.daily_checkin_prompt_enabled} />
            每日首次打开显示“今天准备做什么？”
          </label>
        </div>

        <div class="card setting-card">
          <h3>渐进式提醒（Adaptive Reminder）</h3>
          <label class="inline-check">
            <input type="checkbox" bind:checked={draftSettings.reminders.enabled} />
            启用提醒系统
          </label>
          <label class="inline-check">
            <input type="checkbox" bind:checked={draftSettings.reminders.dnd} />
            勿扰模式
          </label>
          <div class="row-ops">
            <button type="button" class="btn btn-sm" onclick={() => pauseReminders(30)}>暂停 30 分钟</button>
            <button type="button" class="btn btn-sm" onclick={() => pauseReminders(60)}>暂停 1 小时</button>
            <button type="button" class="btn btn-sm btn-ghost" onclick={resumeReminders}>恢复提醒</button>
          </div>
          <label>
            <span>普通提醒间隔（分钟，最小 30）</span>
            <input type="number" min="30" max="240" class="field" bind:value={draftSettings.reminders.interval_minutes} />
          </label>
          <label>
            <span>冷却时间（分钟，最小 10）</span>
            <input type="number" min="10" max="240" class="field" bind:value={draftSettings.reminders.cooldown_minutes} />
          </label>
          <label class="inline-check">
            <input type="checkbox" bind:checked={draftSettings.reminders.suppress_in_fullscreen} />
            全屏时隐藏非紧急提醒
          </label>
        </div>

        <div class="card setting-card">
          <h3>隐私与前台应用监测</h3>
          <p class="muted small-note">
            默认关闭。开启后仅记录前台进程的可执行文件名（如 Code.exe）和停留时长；绝不记录键盘输入、不截屏、不读取文件内容或浏览器 URL、不上传任何数据。
          </p>
          <div class="row-ops">
            {#if draftSettings.app_usage_tracking_enabled}
              <button type="button" class="btn btn-sm" onclick={() => {
                if (draftSettings) draftSettings.app_usage_tracking_enabled = false;
              }}>关闭监测</button>
            {:else}
              <button type="button" class="btn btn-sm btn-mint" onclick={() => (showUsageConsentModal = true)}>
                了解范围并开启…
              </button>
            {/if}
            <button type="button" class="btn btn-sm btn-danger" onclick={async () => {
              const n = await api.clearAppUsage();
              notify(`已彻底删除 ${n} 条应用活动记录`);
            }}>彻底删除活动记录</button>
          </div>
        </div>

        <div class="card setting-card span-2">
          <h3>数据与备份</h3>
          <div class="paths muted">
            <div>数据库：<code>{dataPaths[0]}</code></div>
            <div>备份目录：<code>{dataPaths[1]}</code></div>
          </div>
          <div class="row-ops wrap">
            <button type="button" class="btn btn-sm" onclick={exportJson}>导出 JSON 备份</button>
            <button type="button" class="btn btn-sm" onclick={exportMd}>导出 Markdown</button>
            <button type="button" class="btn btn-sm" onclick={importJson}>导入 JSON 备份</button>
            <button type="button" class="btn btn-sm btn-primary" onclick={manualBackup}>立即备份 SQLite</button>
            <button type="button" class="btn btn-sm btn-mint" onclick={async () => {
              const r = await api.importRealSeedTasks();
              await refreshAll();
              notify(`幂等导入完成：新增 ${r.inserted} 项，跳过已存在 ${r.skipped_existing} 项`);
            }}>补齐示例初始任务</button>
          </div>
          {#if backups.length > 0}
            <div class="backup-list">
              {#each backups.slice(0, 6) as bk}
                <div class="backup-row">
                  <code>{bk.split(/[\\/]/).pop()}</code>
                  <button type="button" class="btn btn-sm" onclick={() => restoreBackup(bk)}>恢复此备份</button>
                </div>
              {/each}
            </div>
          {/if}
        </div>

        <div class="card setting-card span-2">
          <h3>可选桌宠模式（接口预留，默认关闭）</h3>
          <div class="pet-row">
            <label class="inline-check">
              <input type="checkbox" bind:checked={draftSettings.pet.enabled} />
              启用桌宠接口
            </label>
            <select class="select compact-select" bind:value={draftSettings.pet.skin} onchange={validatePet}>
              <option value="none">无桌宠（默认）</option>
              <option value="amiya_desi">Amiya_desi</option>
              <option value="lyra">Lyra / 栖弦</option>
            </select>
            <input class="field" placeholder="本地资源目录（包含 manifest.json 与 PNG/Sprite Sheet）" bind:value={draftSettings.pet.custom_asset_dir} />
            <button type="button" class="btn btn-sm" onclick={pickPetAssetDir}>选择目录</button>
            <button type="button" class="btn btn-sm" onclick={validatePet}>校验</button>
          </div>
          {#if petStatus && !petStatus.available}
            <div class="muted small-note">{petStatus.reason}</div>
          {/if}
        </div>
      </div>

      <PetSlot pet={draftSettings.pet} />
    {/if}
  </main>
</div>

{#if editingTask && snap}
  <TaskEditor
    task={editingTask}
    categories={snap.categories}
    {dict}
    onClose={() => (editingTask = null)}
    onSaved={refreshAll}
  />
{/if}

{#if showEnoughModal && snap}
  <EnoughModal
    unfinishedTasks={unfinishedToday}
    aiActiveCount={snap.ai_active_count}
    onClose={() => (showEnoughModal = false)}
    onDone={refreshAll}
  />
{/if}

{#if editingAi}
  <!-- svelte-ignore a11y_click_events_have_key_events a11y_no_static_element_interactions -->
  <div class="backdrop" onclick={() => (editingAi = null)}>
    <form class="modal" onclick={(e) => e.stopPropagation()} onsubmit={saveAiEdit}>
      <h3>编辑 AI 后台任务</h3>
      <input class="field" bind:value={editingAi.title} required />
      <input class="field" bind:value={editingAi.agent_name} required />
      <input class="field" bind:value={editingAi.project_name} placeholder="项目名称" />
      <input class="field" bind:value={editingAi.project_path} placeholder="项目路径（可选）" />
      <input class="field" bind:value={editingAi.result_url} placeholder="结果链接（可选）" />
      <textarea class="textarea" rows="3" bind:value={editingAi.result_note} placeholder="结果说明或备注"></textarea>
      <div class="row-ops right">
        <button type="button" class="btn btn-ghost" onclick={() => (editingAi = null)}>取消</button>
        <button type="submit" class="btn btn-primary">保存</button>
      </div>
    </form>
  </div>
{/if}

{#if editingEntry}
  <!-- svelte-ignore a11y_click_events_have_key_events a11y_no_static_element_interactions -->
  <div class="backdrop" onclick={() => (editingEntry = null)}>
    <form class="modal" onclick={(e) => e.stopPropagation()} onsubmit={saveEntryEdit}>
      <h3>修正时间记录</h3>
      <label>
        <span>时长（分钟）</span>
        <input type="number" min="0" class="field" bind:value={editEntryMins} />
      </label>
      <label>
        <span>备注</span>
        <input class="field" bind:value={editEntryNote} />
      </label>
      <div class="row-ops right">
        <button type="button" class="btn btn-ghost" onclick={() => (editingEntry = null)}>取消</button>
        <button type="submit" class="btn btn-primary">保存</button>
      </div>
    </form>
  </div>
{/if}

{#if showUsageConsentModal && draftSettings}
  <!-- svelte-ignore a11y_click_events_have_key_events a11y_no_static_element_interactions -->
  <div class="backdrop" onclick={() => (showUsageConsentModal = false)}>
    <div class="modal" onclick={(e) => e.stopPropagation()}>
      <h3>前台应用使用监测说明</h3>
      <ul class="privacy-list">
        <li>仅在本地 SQLite 中记录前台窗口所属进程名（如 Code.exe）与停留时长</li>
        <li>不记录键盘输入、不截屏、不收集文件内容、不记录浏览器页面内容或 URL</li>
        <li>不向任何服务器上传数据</li>
        <li>可随时在设置中关闭，或一键彻底删除所有活动记录</li>
      </ul>
      <div class="row-ops right">
        <button class="btn btn-ghost" onclick={() => (showUsageConsentModal = false)}>保持关闭</button>
        <button class="btn btn-mint" onclick={async () => {
          if (draftSettings) {
            draftSettings.app_usage_tracking_enabled = true;
            await saveSettingsNow();
          }
          showUsageConsentModal = false;
        }}>我已了解，开启监测</button>
      </div>
    </div>
  </div>
{/if}

{#if showCheckinModal && checkin}
  <!-- svelte-ignore a11y_click_events_have_key_events a11y_no_static_element_interactions -->
  <div class="backdrop" onclick={async () => { await api.dismissDailyCheckin(); showCheckinModal = false; }}>
    <div class="modal checkin-modal" onclick={(e) => e.stopPropagation()} role="dialog" aria-modal="true" tabindex="-1">
      <h3>今天准备做什么？</h3>
      <p class="muted small-note">非强制规划，可以随时跳过直接开始工作。</p>
      {#if checkin.needs_reschedule_tasks.length > 0}
        <div class="checkin-sec">
          <strong>昨日/跨日待重新安排（{checkin.needs_reschedule_tasks.length}）</strong>
          {#each checkin.needs_reschedule_tasks as t (t.id)}
            <div class="backup-row">
              <span>{t.title} <small class="muted">({t.planned_date})</small></span>
              <button class="btn btn-sm" onclick={async () => { await moveTask(t, localDateIso(0)); checkin = await api.getDailyCheckin(); }}>排到今天</button>
            </div>
          {/each}
        </div>
      {/if}
      {#if checkin.today_scheduled_tasks.length > 0}
        <div class="checkin-sec">
          <strong>今日已安排（{checkin.today_scheduled_tasks.length}）</strong>
          {#each checkin.today_scheduled_tasks as t (t.id)}
            <div class="backup-row">
              <span>{t.title}</span>
              <button class="btn btn-sm" onclick={async () => { await toggleFocus(t); checkin = await api.getDailyCheckin(); }}>
                {t.is_today_focus && t.focus_date === checkin?.today_date ? '★ 已设重点' : '设为重点'}
              </button>
            </div>
          {/each}
        </div>
      {/if}
      {#if checkin.pool_candidates.length > 0}
        <div class="checkin-sec">
          <strong>从长期任务池挑选</strong>
          {#each checkin.pool_candidates.slice(0, 5) as t (t.id)}
            <div class="backup-row">
              <span>{t.title}</span>
              <button class="btn btn-sm" onclick={async () => { await moveTask(t, localDateIso(0)); checkin = await api.getDailyCheckin(); }}>今天做</button>
            </div>
          {/each}
        </div>
      {/if}
      <div class="row-ops right">
        <button class="btn btn-primary" onclick={async () => { await api.dismissDailyCheckin(); showCheckinModal = false; await refreshAll(); }}>
          跳过规划，直接开始
        </button>
      </div>
    </div>
  </div>
{/if}

{#if toast}
  <div class="toast">{toast}</div>
{/if}

<style>
  .shell {
    display: grid;
    grid-template-columns: 204px 1fr;
    width: 100vw;
    height: 100vh;
    background: var(--bg-canvas);
  }

  .sidebar {
    display: flex;
    flex-direction: column;
    gap: 14px;
    padding: 16px 12px;
    border-right: 1px solid var(--border-hairline);
    background: var(--bg-surface);
  }

  .brand {
    display: flex;
    align-items: center;
    gap: 9px;
    padding: 2px 6px;
  }

  .logo {
    width: 26px;
    height: 26px;
    border-radius: 8px;
    background: linear-gradient(135deg, var(--accent-lavender), var(--accent-mint));
  }

  .brand-name {
    font-size: 14px;
    font-weight: 700;
    line-height: 1.15;
  }

  .brand-sub {
    font-size: 11px;
    color: var(--text-muted);
  }

  .nav {
    display: flex;
    flex-direction: column;
    gap: 3px;
    flex: 1;
  }

  .nav button {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 7px 10px;
    border-radius: 8px;
    font-size: 13px;
    color: var(--text-secondary);
    text-align: left;
    transition: background 130ms ease, color 130ms ease;
  }

  .nav button:hover {
    background: var(--bg-hover);
    color: var(--text-primary);
  }

  .nav button.active {
    background: var(--bg-active);
    color: var(--accent-lavender);
    font-weight: 600;
  }

  .nav-count {
    font-size: 11px;
    padding: 0 6px;
    border-radius: 999px;
    background: var(--bg-surface-subtle);
    color: var(--text-secondary);
  }

  .nav-count.mint {
    background: var(--accent-mint-soft);
    color: var(--accent-mint);
  }

  .sidebar-foot {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .mini-active {
    padding: 8px 9px;
    border-radius: 10px;
    background: var(--accent-lavender-soft);
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .mini-active-label {
    font-size: 10.5px;
    color: var(--accent-lavender);
    font-weight: 600;
  }

  .mini-active-title {
    font-size: 12px;
    font-weight: 600;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .mini-active-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    font-size: 12px;
    font-weight: 600;
  }

  .full {
    width: 100%;
  }

  .content {
    padding: 20px 24px 36px;
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .page-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    flex-wrap: wrap;
  }

  .page-head h2 {
    margin: 0;
    font-size: 19px;
    font-weight: 700;
  }

  .card {
    background: var(--bg-surface-solid);
    border: 1px solid var(--border-hairline);
    border-radius: 12px;
    padding: 13px 14px;
    box-shadow: var(--shadow-card);
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .card h3 {
    margin: 0;
    font-size: 13.5px;
    font-weight: 600;
  }

  .section {
    display: flex;
    flex-direction: column;
    gap: 7px;
  }

  .section-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }

  .section-head h3 {
    margin: 0;
    font-size: 13.5px;
    font-weight: 600;
  }

  .list {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .empty-card {
    padding: 18px;
    border-radius: 10px;
    border: 1px dashed var(--border-strong);
    text-align: center;
    color: var(--text-muted);
    font-size: 12.5px;
  }

  .muted {
    color: var(--text-muted);
    font-size: 12px;
  }

  .alert {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    padding: 8px 12px;
    border-radius: 9px;
    font-size: 12px;
  }

  .alert-warn {
    background: var(--accent-amber-soft);
    color: var(--accent-amber);
  }

  .alert-info {
    background: var(--accent-lavender-soft);
    color: var(--text-primary);
  }

  .alert-mint {
    background: var(--accent-mint-soft);
    color: var(--accent-mint);
  }

  .filter-bar {
    display: grid;
    grid-template-columns: 1.5fr repeat(4, 1fr) auto auto;
    align-items: center;
    gap: 7px;
  }

  .inline-check {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
    color: var(--text-primary);
    white-space: nowrap;
  }

  .trash-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 8px 12px;
    border-radius: 9px;
    background: var(--bg-surface-solid);
    border: 1px solid var(--border-hairline);
  }

  .row-ops {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .row-ops.wrap {
    flex-wrap: wrap;
  }

  .row-ops.right {
    justify-content: flex-end;
  }

  .cat-chips {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }

  .cat-item {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 3px 9px;
    border-radius: 999px;
    background: var(--bg-surface-subtle);
    font-size: 12px;
  }

  .cat-item i {
    width: 8px;
    height: 8px;
    border-radius: 999px;
  }

  .mini-del {
    color: var(--text-muted);
    font-size: 13px;
    line-height: 1;
  }

  .cat-form {
    display: flex;
    align-items: center;
    gap: 8px;
    max-width: 360px;
  }

  .color-pick {
    width: 34px;
    height: 30px;
    border: none;
    background: transparent;
    padding: 0;
  }

  .ai-form {
    display: grid;
    grid-template-columns: repeat(4, 1fr);
    gap: 8px;
  }

  .span-2 {
    grid-column: span 2;
  }

  .form-right {
    display: flex;
    justify-content: flex-end;
  }

  .ai-card {
    background: var(--bg-surface-solid);
    border: 1px solid var(--border-hairline);
    border-radius: 10px;
    padding: 11px 13px;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .ai-card-top {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 10px;
  }

  .ai-tags {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 5px;
    margin-top: 4px;
  }

  .compact-select {
    width: auto;
    padding: 4px 7px;
    font-size: 12px;
  }

  .ai-extra {
    font-size: 12px;
    color: var(--text-secondary);
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .seg-tabs {
    display: flex;
    gap: 4px;
    background: var(--bg-surface-subtle);
    padding: 3px;
    border-radius: 9px;
  }

  .seg-tabs button {
    padding: 4px 10px;
    border-radius: 7px;
    font-size: 12px;
    color: var(--text-secondary);
  }

  .seg-tabs button.selected {
    background: var(--bg-surface-solid);
    color: var(--text-primary);
    font-weight: 600;
  }

  .kpi-grid {
    display: grid;
    grid-template-columns: repeat(6, 1fr);
    gap: 8px;
  }

  .kpi {
    background: var(--bg-surface-solid);
    border: 1px solid var(--border-hairline);
    border-radius: 10px;
    padding: 10px 12px;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .kpi span {
    font-size: 11px;
    color: var(--text-muted);
  }

  .kpi strong {
    font-size: 17px;
    font-weight: 700;
  }

  .kpi strong.lav {
    color: var(--accent-lavender);
  }

  .kpi strong.mint {
    color: var(--accent-mint);
  }

  .cat-bars {
    display: flex;
    flex-direction: column;
    gap: 7px;
  }

  .bar-row {
    display: grid;
    grid-template-columns: 110px 1fr 64px;
    align-items: center;
    gap: 10px;
    font-size: 12.5px;
  }

  .bar-name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .bar-track {
    height: 8px;
    border-radius: 999px;
    background: var(--bg-surface-subtle);
    overflow: hidden;
  }

  .bar-fill {
    height: 100%;
    border-radius: 999px;
  }

  .bar-val {
    text-align: right;
    color: var(--text-secondary);
  }

  .manual-form {
    display: grid;
    grid-template-columns: 1.2fr 1fr 1fr 1fr auto;
    gap: 7px;
    align-items: center;
  }

  .entries,
  .history-list {
    display: flex;
    flex-direction: column;
    gap: 5px;
  }

  .entry-row,
  .history-row {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 8px;
    border-radius: 7px;
    background: var(--bg-surface-subtle);
    font-size: 12px;
  }

  .entry-title,
  .history-row > span:first-child {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .text-op {
    font-size: 11.5px;
    color: var(--text-secondary);
    padding: 2px 6px;
    border-radius: 5px;
  }

  .text-op:hover {
    background: var(--bg-hover);
  }

  .text-op.del:hover {
    color: var(--accent-rose);
  }

  .settings-grid {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 12px;
  }

  .setting-card label:not(.inline-check) {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 12px;
    color: var(--text-secondary);
  }

  .small-note {
    margin: 0;
    line-height: 1.5;
  }

  .paths {
    font-size: 11.5px;
    display: flex;
    flex-direction: column;
    gap: 2px;
    word-break: break-all;
  }

  .backup-list {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .backup-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 5px 8px;
    border-radius: 7px;
    background: var(--bg-surface-subtle);
    font-size: 12px;
  }

  .pet-row {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }

  .pet-row .field {
    flex: 1;
    min-width: 220px;
  }

  .backdrop {
    position: fixed;
    inset: 0;
    z-index: 70;
    background: rgba(15, 18, 28, 0.36);
    backdrop-filter: blur(4px);
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 16px;
  }

  .modal {
    width: min(440px, 100%);
    background: var(--bg-surface-solid);
    border: 1px solid var(--border-strong);
    border-radius: 14px;
    padding: 16px;
    display: flex;
    flex-direction: column;
    gap: 9px;
    box-shadow: var(--shadow-popup);
  }

  .modal h3 {
    margin: 0;
    font-size: 15px;
  }

  .privacy-list {
    margin: 0;
    padding-left: 18px;
    font-size: 12.5px;
    color: var(--text-secondary);
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .toast {
    position: fixed;
    bottom: 18px;
    right: 22px;
    z-index: 80;
    padding: 8px 14px;
    border-radius: 10px;
    background: var(--text-primary);
    color: var(--bg-surface-solid);
    font-size: 12.5px;
    box-shadow: var(--shadow-popup);
  }

  .subtask-drawer {
    margin: -2px 0 4px 22px;
    padding: 8px 10px;
    border-left: 2px solid var(--accent-lavender-soft);
    display: flex;
    flex-direction: column;
    gap: 5px;
  }

  .subtask-form {
    display: flex;
    gap: 6px;
  }

  .pool-sub-hint {
    margin: -4px 0 2px 26px;
  }

  .inbox-mgr-row {
    flex-direction: row;
    align-items: center;
    justify-content: space-between;
  }

  .checkin-modal {
    width: min(500px, 100%);
    max-height: 84vh;
    overflow-y: auto;
  }

  .checkin-sec {
    display: flex;
    flex-direction: column;
    gap: 5px;
    font-size: 12.5px;
  }

  @media (max-width: 980px) {
    .filter-bar,
    .ai-form,
    .kpi-grid,
    .settings-grid,
    .manual-form {
      grid-template-columns: 1fr 1fr;
    }
  }
</style>
