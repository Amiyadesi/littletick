<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { api, onFocusQuickAdd, onPopupSection, onSnapshotChanged } from '../lib/api';
  import type {
    AiTaskStatus,
    AppSnapshot,
    RecoverThoughtView,
    Task,
  } from '../lib/types';
  import { getDict } from '../lib/i18n';
  import {
    applyDocumentTheme,
    formatDateTimeShort,
    formatDurationCompact,
    localDateIso,
  } from '../lib/utils/format';
  import QuickAddBar from '../lib/components/QuickAddBar.svelte';
  import TaskItem from '../lib/components/TaskItem.svelte';
  import TaskEditor from '../lib/components/TaskEditor.svelte';
  import EnoughModal from '../lib/components/EnoughModal.svelte';

  let snap = $state<AppSnapshot | null>(null);
  let section = $state<'focus' | 'recover' | 'inbox'>('focus');
  let recover = $state<RecoverThoughtView | null>(null);
  let inboxDraft = $state('');
  let inboxFocused = $state(false);
  let tickOffset = $state(0);
  let editingTask = $state<Task | null>(null);
  let showEnoughModal = $state(false);
  let quickAddFocused = $state(false);
  let quickAddInput = $state<HTMLInputElement | null>(null);
  let localExpanded = $state<Record<string, boolean>>({});

  const dict = $derived(getDict(snap?.settings.locale ?? 'zh-CN'));
  const catMap = $derived(new Map((snap?.categories ?? []).map((c) => [c.id, c])));
  const active = $derived(snap?.active_timer ?? null);
  const liveSecs = $derived(active ? active.total_task_seconds + tickOffset : 0);

  const focusIds = $derived(new Set((snap?.today_focus_tasks ?? []).map((t) => t.id)));
  const otherToday = $derived(
    (snap?.today_tasks ?? []).filter(
      (t) =>
        t.execution_type === 'human' &&
        t.status !== 'completed' &&
        !focusIds.has(t.id) &&
        t.id !== active?.task_id,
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

  // Sync editing guard so popup never auto-closes on blur while user edits or types.
  $effect(() => {
    const editing = Boolean(editingTask) || showEnoughModal || quickAddFocused || inboxFocused;
    void api.setPopupEditingGuard(editing);
  });

  $effect(() => {
    if (!active) return;
    const id = setInterval(() => {
      tickOffset += 1;
    }, 1000);
    return () => clearInterval(id);
  });

  function isGroupOpen(key: string): boolean {
    return localExpanded[key] ?? snap?.settings.popup_groups_expanded[key] ?? false;
  }

  async function toggleGroup(key: string) {
    const next = !isGroupOpen(key);
    localExpanded = { ...localExpanded, [key]: next };
    await api.setPopupGroupExpanded(key, next);
  }

  async function refresh() {
    const next = await api.getSnapshot();
    snap = next;
    tickOffset = 0;
    applyDocumentTheme(next.settings.theme);
    if (section === 'recover') {
      recover = await api.getRecoverThought();
    }
  }

  async function switchSection(next: 'focus' | 'recover' | 'inbox') {
    section = next;
    if (next === 'recover') {
      recover = await api.getRecoverThought();
    }
  }

  onMount(() => {
    void refresh();
    let unSnap: (() => void) | null = null;
    let unFocus: (() => void) | null = null;
    let unSection: (() => void) | null = null;
    void onSnapshotChanged(() => void refresh()).then((fn) => (unSnap = fn));
    void onFocusQuickAdd(async () => {
      section = 'focus';
      await tick();
      quickAddInput?.focus();
    }).then((fn) => (unFocus = fn));
    void onPopupSection(async (sec) => {
      if (sec === 'recover' || sec === 'inbox' || sec === 'focus') {
        await switchSection(sec);
      }
    }).then((fn) => (unSection = fn));
    return () => {
      unSnap?.();
      unFocus?.();
      unSection?.();
    };
  });

  async function toggleComplete(task: Task) {
    if (task.status === 'completed') {
      await api.updateTask({ id: task.id, status: 'todo' });
    } else {
      await api.completeTask(task.id);
    }
    await refresh();
  }

  async function startOrPause(task: Task) {
    if (task.status === 'in_progress') {
      await api.pauseActiveTimer();
    } else {
      await api.startTask(task.id);
    }
    await refresh();
  }

  async function toggleFocus(task: Task) {
    try {
      const currentlyFocus =
        task.is_today_focus && task.focus_date === snap?.today_date;
      await api.setTaskTodayFocus(task.id, !currentlyFocus);
      await refresh();
    } catch {
      // Limit reached; user can adjust limit in Manager Settings.
    }
  }

  async function addInboxItem(e: SubmitEvent) {
    e.preventDefault();
    const text = inboxDraft.trim();
    if (!text) return;
    await api.createInboxItem(text, '');
    inboxDraft = '';
    await refresh();
  }

  async function toggleDnd() {
    if (!snap) return;
    const next = structuredClone(snap.settings);
    next.reminders.dnd = !next.reminders.dnd;
    await api.saveSettings(next);
    await refresh();
  }

  async function updateAiStatus(id: string, status: AiTaskStatus) {
    await api.updateAiTask({ id, status });
    await refresh();
  }

  async function onKeyDown(e: KeyboardEvent) {
    if (e.key === 'Escape' && !editingTask && !showEnoughModal) {
      await api.hidePopup();
    }
  }
</script>

<svelte:window onkeydown={onKeyDown} />

<main class="popup-shell">
  <header class="head">
    <div class="brand">
      <span class="dot"></span>
      <span class="name">LittleTick</span>
      {#if snap}
        <span class="date tabular">{snap.today_date.slice(5)}</span>
      {/if}
    </div>
    <div class="head-ops">
      <button
        class={['icon-btn', { 'dnd-on': snap?.settings.reminders.dnd }]}
        title={snap?.settings.reminders.dnd ? '关闭勿扰' : '开启勿扰'}
        aria-label="切换勿扰模式"
        onclick={toggleDnd}
      >
        <svg viewBox="0 0 16 16" width="14" height="14" fill="none" stroke="currentColor" stroke-width="1.4">
          <path d="M12.5 9.8A5 5 0 1 1 6.2 3.5a4 4 0 0 0 6.3 6.3Z" />
        </svg>
      </button>
      <button class="icon-btn" title={dict.common.openManager} aria-label={dict.common.openManager} onclick={() => api.openManager()}>
        <svg viewBox="0 0 16 16" width="14" height="14" fill="none" stroke="currentColor" stroke-width="1.4">
          <rect x="2.2" y="2.5" width="11.6" height="11" rx="2" />
          <path d="M2.2 6h11.6" />
        </svg>
      </button>
      <button class="icon-btn" title={dict.common.close} aria-label={dict.common.close} onclick={() => api.hidePopup()}>×</button>
    </div>
  </header>

  <div class="tabs" role="tablist">
    <button class={{ selected: section === 'focus' }} onclick={() => switchSection('focus')}>
      专注 ({snap?.today_remaining_count ?? 0})
    </button>
    <button class={{ selected: section === 'recover' }} onclick={() => switchSection('recover')}>
      找回思路
    </button>
    <button class={{ selected: section === 'inbox' }} onclick={() => switchSection('inbox')}>
      Inbox ({snap?.inbox_open_count ?? 0})
    </button>
  </div>

  <div class="body scroll-y">
    {#if section === 'focus' && snap}
      {#if snap.rest_state.active}
        <div class="rest-banner">
          <span>{dict.capsule.resting} · 已静默非紧急提醒</span>
          <button class="btn btn-sm" onclick={async () => { await api.undoEnoughForToday(false); await refresh(); }}>
            {dict.common.undo}
          </button>
        </div>
      {/if}

      {#if snap.active_reminder}
        <div class="reminder-bar">
          <span>{snap.active_reminder.message}</span>
          <button class="icon-btn" onclick={async () => { await api.dismissReminder(); await refresh(); }}>×</button>
        </div>
      {/if}

      {#if active}
        <div class="active-card">
          <div class="active-left">
            <span class="active-label">正在进行</span>
            <span class="active-title" title={active.task_title}>{active.task_title}</span>
          </div>
          <div class="active-right tabular">
            <span class={['active-time', { over: Boolean(active.estimated_minutes && liveSecs > active.estimated_minutes * 60) }]}>
              {formatDurationCompact(liveSecs)}
            </span>
            <button class="btn btn-sm" onclick={async () => { await api.pauseActiveTimer(); await refresh(); }}>暂停</button>
          </div>
        </div>
      {:else if snap.suggested_next_task}
        <div class="suggest-card">
          <div class="active-left">
            <span class="suggest-label">下一项建议行动</span>
            <span class="active-title" title={snap.suggested_next_task.title}>{snap.suggested_next_task.title}</span>
          </div>
          <button class="btn btn-sm btn-primary" onclick={() => snap?.suggested_next_task && startOrPause(snap.suggested_next_task)}>
            开始
          </button>
        </div>
      {/if}

      <QuickAddBar
        categories={snap.categories}
        {dict}
        bind:inputRef={quickAddInput}
        onCreated={refresh}
        onFocusChange={(f) => (quickAddFocused = f)}
      />

      {#if snap.attention_tasks.length > 0}
        <div class="section-block">
          <div class="mini-head">临近 / 到期日程 ({snap.attention_tasks.length})</div>
          {#each snap.attention_tasks as task (task.id)}
            <TaskItem
              {task}
              category={catMap.get(task.category_id)}
              {dict}
              compact={true}
              subtaskCount={snap.subtask_counts[task.id] ?? null}
              isFocusToday={focusIds.has(task.id)}
              onToggleComplete={toggleComplete}
              onStartOrPause={startOrPause}
              onToggleFocus={toggleFocus}
              onEdit={(t) => (editingTask = t)}
            />
          {/each}
        </div>
      {/if}

      {#if snap.today_focus_tasks.length > 0}
        <div class="section-block">
          <div class="mini-head">
            今日重点 ({snap.today_focus_tasks.length}/{snap.settings.today_focus_limit})
          </div>
          {#each snap.today_focus_tasks as task (task.id)}
            <TaskItem
              {task}
              category={catMap.get(task.category_id)}
              {dict}
              compact={true}
              activeElapsedSeconds={active?.task_id === task.id ? liveSecs : null}
              subtaskCount={snap.subtask_counts[task.id] ?? null}
              isFocusToday={true}
              onToggleComplete={toggleComplete}
              onStartOrPause={startOrPause}
              onToggleFocus={toggleFocus}
              onEdit={(t) => (editingTask = t)}
            />
          {/each}
        </div>
      {/if}

      <!-- Collapsible Progressive Disclosure Groups -->
      <button class="fold-head" onclick={() => toggleGroup('other_today')}>
        <span>{isGroupOpen('other_today') ? '▾' : '▸'} 今日其他任务</span>
        <span class="badge tabular">{otherToday.length}</span>
      </button>
      {#if isGroupOpen('other_today')}
        <div class="fold-body">
          {#each otherToday as task (task.id)}
            <TaskItem
              {task}
              category={catMap.get(task.category_id)}
              {dict}
              compact={true}
              subtaskCount={snap.subtask_counts[task.id] ?? null}
              isFocusToday={false}
              onToggleComplete={toggleComplete}
              onStartOrPause={startOrPause}
              onToggleFocus={toggleFocus}
              onEdit={(t) => (editingTask = t)}
            />
          {:else}
            <div class="empty-mini">暂无其他今日任务</div>
          {/each}
        </div>
      {/if}

      <button class="fold-head" onclick={() => toggleGroup('upcoming')}>
        <span>{isGroupOpen('upcoming') ? '▾' : '▸'} 近期任务</span>
        <span class="badge tabular">{snap.upcoming_tasks.length}</span>
      </button>
      {#if isGroupOpen('upcoming')}
        <div class="fold-body">
          {#each snap.upcoming_tasks as task (task.id)}
            <TaskItem
              {task}
              category={catMap.get(task.category_id)}
              {dict}
              compact={true}
              onToggleComplete={toggleComplete}
              onStartOrPause={startOrPause}
              onEdit={(t) => (editingTask = t)}
            />
          {:else}
            <div class="empty-mini">未来 7 天暂无任务</div>
          {/each}
        </div>
      {/if}

      <button class="fold-head" onclick={() => toggleGroup('pool')}>
        <span>{isGroupOpen('pool') ? '▾' : '▸'} 长期任务池</span>
        <span class="badge tabular">{snap.pool_tasks.length}</span>
      </button>
      {#if isGroupOpen('pool')}
        <div class="fold-body">
          {#each snap.pool_tasks.slice(0, 12) as task (task.id)}
            <TaskItem
              {task}
              category={catMap.get(task.category_id)}
              {dict}
              compact={true}
              subtaskCount={snap.subtask_counts[task.id] ?? null}
              onToggleComplete={toggleComplete}
              onStartOrPause={startOrPause}
              onToggleFocus={toggleFocus}
              onEdit={(t) => (editingTask = t)}
            />
          {/each}
        </div>
      {/if}

      <button class="fold-head" onclick={() => toggleGroup('waiting')}>
        <span>{isGroupOpen('waiting') ? '▾' : '▸'} 等待中</span>
        <span class="badge tabular">{snap.waiting_tasks.length}</span>
      </button>
      {#if isGroupOpen('waiting')}
        <div class="fold-body">
          {#each snap.waiting_tasks as task (task.id)}
            <TaskItem
              {task}
              category={catMap.get(task.category_id)}
              {dict}
              compact={true}
              onToggleComplete={toggleComplete}
              onStartOrPause={startOrPause}
              onEdit={(t) => (editingTask = t)}
            />
          {:else}
            <div class="empty-mini">暂无等待中任务</div>
          {/each}
        </div>
      {/if}

      <button class="fold-head" onclick={() => toggleGroup('ai')}>
        <span>{isGroupOpen('ai') ? '▾' : '▸'} AI 后台执行</span>
        <span class="badge mint tabular">{snap.ai_active_count}</span>
      </button>
      {#if isGroupOpen('ai')}
        <div class="fold-body">
          {#each snap.ai_tasks as ai (ai.id)}
            <div class="ai-row">
              <div class="ai-main">
                <div class="ai-title">{ai.title}</div>
                <div class="ai-meta">
                  <span class="chip chip-lavender">{ai.agent_name}</span>
                  <span class="chip chip-muted">{dict.aiStatus[ai.status]}</span>
                </div>
              </div>
              {#if ai.status !== 'completed'}
                <button class="btn btn-sm btn-mint" onclick={() => updateAiStatus(ai.id, 'completed')}>完成</button>
              {/if}
            </div>
          {:else}
            <div class="empty-mini">{dict.empty.ai}</div>
          {/each}
        </div>
      {/if}

      <button class="fold-head" onclick={() => toggleGroup('deferred')}>
        <span>{isGroupOpen('deferred') ? '▾' : '▸'} 已暂缓的项目</span>
        <span class="badge tabular">{snap.deferred_tasks.length}</span>
      </button>
      {#if isGroupOpen('deferred')}
        <div class="fold-body">
          {#each snap.deferred_tasks as task (task.id)}
            <TaskItem
              {task}
              category={catMap.get(task.category_id)}
              {dict}
              compact={true}
              onToggleComplete={toggleComplete}
              onStartOrPause={startOrPause}
              onEdit={(t) => (editingTask = t)}
            />
          {:else}
            <div class="empty-mini">暂无已暂缓项目</div>
          {/each}
        </div>
      {/if}

      {#if snap.carry_over_tasks.length > 0}
        <button class="carry-chip" onclick={() => api.openManager()}>
          {snap.carry_over_tasks.length} 项过去日期计划待重新安排 →
        </button>
      {/if}
    {:else if section === 'recover'}
      <div class="recover-wrap">
        <p class="recover-note">仅基于你在 LittleTick 内的记录，不使用任何监控。</p>
        {#if recover?.active_timer}
          <div class="active-card">
            <div class="active-left">
              <span class="active-label">刚才正在做</span>
              <span class="active-title">{recover.active_timer.task_title}</span>
            </div>
            <span class="active-time tabular">{formatDurationCompact(liveSecs)}</span>
          </div>
        {:else if (recover?.today_focus_tasks.length ?? 0) > 0}
          <div class="mini-head">当前无计时 · 今日重点</div>
          {#each recover?.today_focus_tasks ?? [] as t (t.id)}
            <div class="rec-row">
              <span>★ {t.title}</span>
              <button class="btn btn-sm btn-primary" onclick={() => startOrPause(t)}>开始</button>
            </div>
          {/each}
        {/if}

        {#if recover?.suggested_next_task}
          <div class="mini-head">原本计划的下一件事</div>
          <div class="rec-row">
            <span>{recover.suggested_next_task.title}</span>
            <button class="btn btn-sm" onclick={() => recover?.suggested_next_task && startOrPause(recover.suggested_next_task)}>切换</button>
          </div>
        {/if}

        <div class="mini-head">最近切换记录</div>
        {#each recover?.recent_switches ?? [] as sw (sw.id)}
          <div class="sw-row">
            <span>{sw.from_task_title ? `${sw.from_task_title} → ` : ''}{sw.to_task_title ?? ''}</span>
            <span class="muted tabular">{formatDateTimeShort(sw.switched_at)}</span>
          </div>
        {:else}
          <div class="empty-mini">暂无切换记录</div>
        {/each}

        <div class="mini-head">最近添加的任务与想法</div>
        {#each recover?.recent_tasks.slice(0, 4) ?? [] as t (t.id)}
          <div class="sw-row"><span>· {t.title}</span></div>
        {/each}
        {#each recover?.recent_inbox.slice(0, 3) ?? [] as i (i.id)}
          <div class="sw-row"><span class="muted">[Inbox] {i.content}</span></div>
        {/each}
      </div>
    {:else if section === 'inbox' && snap}
      <form class="inbox-form" onsubmit={addInboxItem}>
        <input
          class="field"
          bind:value={inboxDraft}
          placeholder="先记下来，稍后再整理…"
          onfocus={() => (inboxFocused = true)}
          onblur={() => (inboxFocused = false)}
        />
        <button type="submit" class="btn btn-primary btn-sm" disabled={!inboxDraft.trim()}>存入</button>
      </form>
      <div class="inbox-hint">Inbox 想法不会计入今日待办数量。</div>
      <div class="fold-body">
        {#each snap.inbox_items as item (item.id)}
          <div class="inbox-card">
            <div class="inbox-text">{item.content}</div>
            <div class="inbox-ops">
              <button class="btn btn-sm" onclick={async () => { await api.convertInboxToTask(item.id, 'daily_plan', localDateIso(0)); await refresh(); }}>转今日</button>
              <button class="btn btn-sm" onclick={async () => { await api.convertInboxToTask(item.id, 'task', null); await refresh(); }}>任务池</button>
              <button class="btn btn-sm" onclick={async () => { await api.convertInboxToTask(item.id, 'goal', null); await refresh(); }}>目标</button>
              <button class="btn btn-sm btn-ghost" onclick={async () => { await api.updateInboxStatus(item.id, 'archived'); await refresh(); }}>归档</button>
            </div>
          </div>
        {:else}
          <div class="empty-mini">收件箱是空的。</div>
        {/each}
      </div>
    {/if}
  </div>

  <footer class="foot">
    {#if snap?.rest_state.active}
      <button class="btn btn-sm btn-mint" onclick={async () => { await api.undoEnoughForToday(true); await refresh(); }}>
        撤销休息
      </button>
    {:else}
      <button class="btn btn-sm btn-mint" onclick={() => (showEnoughModal = true)}>
        {dict.common.enoughForToday}
      </button>
    {/if}
    <button class="btn btn-sm btn-ghost" onclick={() => api.openManager()}>
      {dict.common.openManager}
    </button>
  </footer>
</main>

{#if editingTask && snap}
  <TaskEditor
    task={editingTask}
    categories={snap.categories}
    {dict}
    onClose={() => (editingTask = null)}
    onSaved={refresh}
  />
{/if}

{#if showEnoughModal && snap}
  <EnoughModal
    unfinishedTasks={unfinishedToday}
    aiActiveCount={snap.ai_active_count}
    onClose={() => (showEnoughModal = false)}
    onDone={refresh}
  />
{/if}

<style>
  .popup-shell {
    width: calc(100vw - 8px);
    height: calc(100vh - 8px);
    margin: 4px;
    border-radius: 16px;
    background: var(--bg-glass-popup);
    backdrop-filter: blur(26px) saturate(1.25);
    -webkit-backdrop-filter: blur(26px) saturate(1.25);
    border: 1px solid var(--border-strong);
    box-shadow: var(--shadow-popup);
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }

  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 9px 12px 6px;
  }

  .brand {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .dot {
    width: 8px;
    height: 8px;
    border-radius: 999px;
    background: linear-gradient(135deg, var(--accent-lavender), var(--accent-mint));
  }

  .name {
    font-weight: 600;
    font-size: 13px;
  }

  .date {
    font-size: 11.5px;
    color: var(--text-muted);
  }

  .head-ops {
    display: flex;
    align-items: center;
    gap: 2px;
  }

  .dnd-on {
    color: var(--accent-lavender);
    background: var(--accent-lavender-soft);
  }

  .tabs {
    display: flex;
    gap: 4px;
    padding: 0 12px 6px;
    border-bottom: 1px solid var(--border-hairline);
  }

  .tabs button {
    padding: 4px 9px;
    border-radius: 7px;
    font-size: 12px;
    color: var(--text-secondary);
  }

  .tabs button.selected {
    background: var(--bg-active);
    color: var(--accent-lavender);
    font-weight: 600;
  }

  .body {
    flex: 1;
    padding: 8px 12px;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .rest-banner,
  .reminder-bar {
    padding: 6px 9px;
    border-radius: 8px;
    font-size: 11.5px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
  }

  .rest-banner {
    background: var(--accent-mint-soft);
    color: var(--accent-mint);
  }

  .reminder-bar {
    background: var(--accent-lavender-soft);
  }

  .active-card,
  .suggest-card {
    padding: 8px 10px;
    border-radius: 10px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }

  .active-card {
    background: var(--accent-lavender-soft);
    border: 1px solid rgba(139, 110, 243, 0.25);
  }

  .suggest-card {
    background: var(--bg-surface-solid);
    border: 1px solid var(--border-hairline);
  }

  .active-left {
    min-width: 0;
    display: flex;
    flex-direction: column;
  }

  .active-label {
    font-size: 10.5px;
    color: var(--accent-lavender);
    font-weight: 600;
  }

  .suggest-label {
    font-size: 10.5px;
    color: var(--accent-mint);
    font-weight: 600;
  }

  .active-title {
    font-size: 12.5px;
    font-weight: 600;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .active-right {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-shrink: 0;
  }

  .active-time {
    font-weight: 700;
    font-size: 13px;
    color: var(--accent-lavender);
  }

  .active-time.over {
    color: var(--accent-amber);
  }

  .section-block {
    display: flex;
    flex-direction: column;
    gap: 4px;
    margin-top: 2px;
  }

  .mini-head {
    font-size: 11px;
    font-weight: 600;
    color: var(--text-muted);
    padding: 2px 2px 0;
  }

  .fold-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 6px 8px;
    border-radius: 8px;
    background: var(--bg-surface-subtle);
    font-size: 12px;
    font-weight: 500;
    color: var(--text-secondary);
  }

  .fold-head:hover {
    color: var(--text-primary);
    background: var(--bg-hover);
  }

  .badge {
    font-size: 10.5px;
    padding: 0 6px;
    border-radius: 999px;
    background: var(--bg-surface-solid);
    color: var(--text-muted);
  }

  .badge.mint {
    background: var(--accent-mint-soft);
    color: var(--accent-mint);
  }

  .fold-body {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding-left: 2px;
  }

  .empty-mini {
    font-size: 11.5px;
    color: var(--text-muted);
    padding: 6px 8px;
  }

  .ai-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 7px 9px;
    border-radius: 9px;
    background: var(--bg-surface-solid);
    border: 1px solid var(--border-hairline);
  }

  .ai-main {
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 3px;
  }

  .ai-title {
    font-weight: 500;
    font-size: 12px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .ai-meta {
    display: flex;
    gap: 4px;
  }

  .carry-chip {
    text-align: left;
    padding: 6px 9px;
    border-radius: 8px;
    font-size: 11.5px;
    background: var(--accent-amber-soft);
    color: var(--accent-amber);
  }

  .recover-wrap {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .recover-note,
  .inbox-hint {
    margin: 0;
    font-size: 11px;
    color: var(--text-muted);
  }

  .rec-row,
  .sw-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
    padding: 6px 8px;
    border-radius: 8px;
    background: var(--bg-surface-solid);
    border: 1px solid var(--border-hairline);
    font-size: 12px;
  }

  .muted {
    font-size: 11px;
    color: var(--text-muted);
  }

  .inbox-form {
    display: flex;
    gap: 6px;
  }

  .inbox-card {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 8px 9px;
    border-radius: 9px;
    background: var(--bg-surface-solid);
    border: 1px solid var(--border-hairline);
  }

  .inbox-text {
    font-size: 12.5px;
  }

  .inbox-ops {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }

  .foot {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 8px 12px;
    border-top: 1px solid var(--border-hairline);
  }
</style>
