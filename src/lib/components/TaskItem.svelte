<script lang="ts">
  import type { Category, Task } from '../types';
  import type { Dictionary } from '../i18n';
  import {
    formatDurationCompact,
    formatEstimateRange,
    formatMinutesLabel,
    formatTimeClock,
    taskTypeLabel,
    timeStateLabel,
  } from '../utils/format';
  import CategoryBadge from './CategoryBadge.svelte';

  let {
    task,
    category,
    dict,
    activeElapsedSeconds = null,
    subtaskCount = null,
    isFocusToday = false,
    compact = false,
    draggable = false,
    onToggleComplete,
    onStartOrPause,
    onToggleFocus,
    onExpandSubtasks,
    onEdit,
    onMoveToToday,
    onMoveToTomorrow,
    onMoveToBacklog,
    onArchive,
    onDelete,
    onDragStart,
    onDragOver,
    onDrop,
  }: {
    task: Task;
    category: Category | undefined;
    dict: Dictionary;
    activeElapsedSeconds?: number | null;
    subtaskCount?: [number, number] | null;
    isFocusToday?: boolean;
    compact?: boolean;
    draggable?: boolean;
    onToggleComplete: (task: Task) => void;
    onStartOrPause: (task: Task) => void;
    onToggleFocus?: (task: Task) => void;
    onExpandSubtasks?: (task: Task) => void;
    onEdit: (task: Task) => void;
    onMoveToToday?: (task: Task) => void;
    onMoveToTomorrow?: (task: Task) => void;
    onMoveToBacklog?: (task: Task) => void;
    onArchive?: (task: Task) => void;
    onDelete?: (task: Task) => void;
    onDragStart?: (task: Task) => void;
    onDragOver?: (e: DragEvent, task: Task) => void;
    onDrop?: (task: Task) => void;
  } = $props();

  const isRunning = $derived(task.status === 'in_progress');
  const isDone = $derived(task.status === 'completed');
  const liveSecs = $derived(activeElapsedSeconds ?? task.actual_seconds);
  const isOverrun = $derived(
    task.estimated_minutes !== null &&
      task.estimated_minutes > 0 &&
      liveSecs > (task.estimated_minutes_max ?? task.estimated_minutes) * 60,
  );
  const tsText = $derived(
    task.time_state !== 'not_started' && task.time_state !== 'active_window'
      ? timeStateLabel(task.time_state)
      : '',
  );
  const estLabel = $derived(formatEstimateRange(task.estimated_minutes, task.estimated_minutes_max));
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  class={['task-row', { compact, running: isRunning, done: isDone, overrun: isOverrun && isRunning }]}
  {draggable}
  ondragstart={() => onDragStart?.(task)}
  ondragover={(e) => {
    if (draggable) {
      e.preventDefault();
      onDragOver?.(e, task);
    }
  }}
  ondrop={(e) => {
    if (draggable) {
      e.preventDefault();
      onDrop?.(task);
    }
  }}
>
  <button
    class={['check', { checked: isDone }]}
    aria-label={isDone ? '标为未完成' : '标为已完成'}
    onclick={() => onToggleComplete(task)}
  >
    {#if isDone}
      <svg viewBox="0 0 12 12" width="10" height="10" fill="none">
        <path d="M2.2 6.3 4.8 8.9 9.8 3.3" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" />
      </svg>
    {/if}
  </button>

  <div class="main-col">
    <div class="title-line">
      <button class="title-btn" onclick={() => onEdit(task)} title={task.title}>
        {task.title}
      </button>
      {#if task.reminder_muted}
        <span class="mute-dot" title="已静默提醒">静</span>
      {/if}
      {#if subtaskCount && subtaskCount[1] > 0 && onExpandSubtasks}
        <button class="sub-chip tabular" onclick={() => onExpandSubtasks(task)} title="查看子任务">
          {subtaskCount[0]}/{subtaskCount[1]}
        </button>
      {/if}
    </div>
    <div class="meta-line">
      <CategoryBadge {category} />
      {#if task.task_type !== 'task' && task.task_type !== 'daily_plan'}
        <span class="chip chip-muted">{taskTypeLabel(task.task_type)}</span>
      {/if}
      {#if tsText}
        <span
          class={[
            'chip',
            task.time_state === 'overdue' || task.time_state === 'starting_soon'
              ? 'chip-amber'
              : 'chip-muted',
          ]}
        >
          {tsText}
        </span>
      {/if}
      {#if !compact}
        <span class="chip {task.plan_source === 'planned' ? 'chip-lavender' : 'chip-mint'}">
          {task.plan_source === 'planned' ? dict.common.planned : dict.common.adHoc}
        </span>
      {/if}
      {#if task.priority === 'high'}
        <span class="chip chip-amber">{dict.priority.high}</span>
      {/if}
      {#if task.scheduled_start}
        <span class="meta-text tabular">{formatTimeClock(task.scheduled_start)}</span>
      {:else if task.due_at}
        <span class="meta-text tabular">{formatTimeClock(task.due_at)}</span>
      {/if}
      {#if liveSecs > 0 || estLabel}
        <span class={['meta-text tabular', { 'over-text': isOverrun }]}>
          {#if isRunning}
            {formatDurationCompact(liveSecs)}
          {:else if liveSecs > 0}
            {formatMinutesLabel(liveSecs / 60)}
          {/if}
          {#if estLabel}{#if liveSecs > 0} / {/if}{estLabel}{/if}
        </span>
      {/if}
    </div>
  </div>

  <div class="ops">
    {#if onToggleFocus && !isDone && task.execution_type === 'human'}
      <button
        class={['icon-btn star-btn', { starred: isFocusToday }]}
        title={isFocusToday ? '取消今日重点' : '设为今日重点'}
        aria-label={isFocusToday ? '取消今日重点' : '设为今日重点'}
        onclick={() => onToggleFocus(task)}
      >
        {isFocusToday ? '★' : '☆'}
      </button>
    {/if}

    {#if task.execution_type === 'human' && !isDone}
      <button
        class={['icon-btn play-btn', { active: isRunning }]}
        title={isRunning ? '暂停计时' : '开始计时'}
        aria-label={isRunning ? '暂停计时' : '开始计时'}
        onclick={() => onStartOrPause(task)}
      >
        {#if isRunning}
          <svg viewBox="0 0 16 16" width="13" height="13" fill="currentColor">
            <rect x="3.5" y="3" width="3.2" height="10" rx="1" />
            <rect x="9.3" y="3" width="3.2" height="10" rx="1" />
          </svg>
        {:else}
          <svg viewBox="0 0 16 16" width="13" height="13" fill="currentColor">
            <path d="M4.2 3.1c0-.7.8-1.1 1.4-.7l7.3 4.9c.5.3.5 1.1 0 1.4l-7.3 4.9c-.6.4-1.4 0-1.4-.7V3.1Z" />
          </svg>
        {/if}
      </button>
    {/if}

    {#if onMoveToToday && !compact}
      <button class="text-op" onclick={() => onMoveToToday(task)} title="排到今天">今</button>
    {/if}
    {#if onMoveToTomorrow && !isDone}
      <button class="text-op" onclick={() => onMoveToTomorrow(task)} title="移到明天">明</button>
    {/if}
    {#if onMoveToBacklog && !isDone && !compact}
      <button class="text-op" onclick={() => onMoveToBacklog(task)} title="移回任务池">池</button>
    {/if}
    {#if !compact && onArchive}
      <button class="text-op" onclick={() => onArchive(task)} title={dict.common.archive}>归</button>
    {/if}
    {#if !compact && onDelete}
      <button class="text-op del" onclick={() => onDelete(task)} title={dict.common.delete}>删</button>
    {/if}
  </div>
</div>

<style>
  .task-row {
    display: flex;
    align-items: flex-start;
    gap: 8px;
    padding: 8px 10px;
    border-radius: 10px;
    background: var(--bg-surface-solid);
    border: 1px solid var(--border-hairline);
    transition:
      border-color 140ms ease,
      background 140ms ease;
  }

  .task-row:hover {
    border-color: var(--border-strong);
  }

  .task-row.compact {
    padding: 6px 8px;
    border-radius: 9px;
  }

  .task-row.running {
    border-color: var(--accent-lavender);
    background: var(--accent-lavender-soft);
  }

  .task-row.overrun {
    border-color: var(--accent-amber);
    background: var(--accent-amber-soft);
  }

  .task-row.done {
    opacity: 0.62;
  }

  .check {
    width: 17px;
    height: 17px;
    margin-top: 2px;
    border-radius: 50%;
    border: 1.5px solid var(--border-strong);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
    color: #fff;
  }

  .check:hover {
    border-color: var(--accent-mint);
  }

  .check.checked {
    background: var(--accent-mint);
    border-color: var(--accent-mint);
  }

  :global([data-theme='dark']) .check.checked {
    color: #10241d;
  }

  .main-col {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .title-line {
    display: flex;
    align-items: center;
    gap: 5px;
    min-width: 0;
  }

  .title-btn {
    text-align: left;
    font-size: 13px;
    font-weight: 500;
    color: var(--text-primary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .task-row.done .title-btn {
    text-decoration: line-through;
    color: var(--text-muted);
  }

  .mute-dot {
    font-size: 10px;
    color: var(--text-muted);
    background: var(--bg-surface-subtle);
    border-radius: 4px;
    padding: 0 3px;
  }

  .sub-chip {
    font-size: 10.5px;
    padding: 0 5px;
    border-radius: 999px;
    background: var(--accent-lavender-soft);
    color: var(--accent-lavender);
    font-weight: 600;
    flex-shrink: 0;
  }

  .meta-line {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px;
  }

  .meta-text {
    font-size: 11px;
    color: var(--text-muted);
  }

  .over-text {
    color: var(--accent-amber);
    font-weight: 600;
  }

  .ops {
    display: flex;
    align-items: center;
    gap: 2px;
    flex-shrink: 0;
  }

  .star-btn {
    font-size: 13px;
    color: var(--text-muted);
  }

  .star-btn.starred {
    color: var(--accent-amber);
  }

  .play-btn.active {
    color: var(--accent-lavender);
    background: var(--accent-lavender-soft);
  }

  .text-op {
    font-size: 11px;
    color: var(--text-muted);
    padding: 3px 5px;
    border-radius: 5px;
  }

  .text-op:hover {
    background: var(--bg-hover);
    color: var(--text-primary);
  }

  .text-op.del:hover {
    background: var(--accent-rose-soft);
    color: var(--accent-rose);
  }
</style>
