<script lang="ts">
  import { api } from '../api';
  import type {
    Category,
    ExecutionType,
    PlanSource,
    Priority,
    Task,
    TaskStatus,
    TaskType,
  } from '../types';
  import type { Dictionary } from '../i18n';

  let {
    task,
    categories,
    dict,
    onClose,
    onSaved,
  }: {
    task: Task;
    categories: Category[];
    dict: Dictionary;
    onClose: () => void;
    onSaved: () => Promise<void> | void;
  } = $props();

  let title = $state('');
  let description = $state('');
  let categoryId = $state('');
  let priority = $state<Priority>('medium');
  let status = $state<TaskStatus>('todo');
  let taskType = $state<TaskType>('task');
  let planSource = $state<PlanSource>('planned');
  let executionType = $state<ExecutionType>('human');
  let plannedDate = $state('');
  let estMinutes = $state('');
  let estMinutesMax = $state('');
  let scheduledStart = $state('');
  let scheduledEnd = $state('');
  let deadline = $state('');
  let expiresAt = $state('');
  let recurrenceRule = $state('');
  let deferredUntil = $state('');
  let isDeferred = $state(false);
  let completionPolicy = $state('manual');
  let reminderMuted = $state(false);
  let saving = $state(false);
  let err = $state('');

  $effect(() => {
    title = task.title;
    description = task.description;
    categoryId = task.category_id;
    priority = task.priority;
    status = task.status;
    taskType = task.task_type;
    planSource = task.plan_source;
    executionType = task.execution_type;
    plannedDate = task.planned_date ?? '';
    estMinutes = task.estimated_minutes ? String(task.estimated_minutes) : '';
    estMinutesMax = task.estimated_minutes_max ? String(task.estimated_minutes_max) : '';
    scheduledStart = task.scheduled_start ? toLocalDateTimeInput(task.scheduled_start) : '';
    scheduledEnd = task.scheduled_end ? toLocalDateTimeInput(task.scheduled_end) : '';
    deadline = task.deadline ? toLocalDateTimeInput(task.deadline) : '';
    expiresAt = task.expires_at ? toLocalDateTimeInput(task.expires_at) : '';
    recurrenceRule = task.recurrence_rule ?? '';
    deferredUntil = task.deferred_until ?? '';
    isDeferred = task.is_deferred;
    completionPolicy = task.completion_policy || 'manual';
    reminderMuted = task.reminder_muted;
  });

  function toLocalDateTimeInput(rfc: string): string {
    const dt = new Date(rfc);
    if (Number.isNaN(dt.getTime())) return '';
    const pad = (n: number) => String(n).padStart(2, '0');
    return `${dt.getFullYear()}-${pad(dt.getMonth() + 1)}-${pad(dt.getDate())}T${pad(dt.getHours())}:${pad(dt.getMinutes())}`;
  }

  function toIsoOrNull(localVal: string): string | null {
    const trimmed = localVal.trim();
    if (!trimmed) return null;
    const dt = new Date(trimmed);
    return Number.isNaN(dt.getTime()) ? null : dt.toISOString();
  }

  async function save(e: SubmitEvent) {
    e.preventDefault();
    if (!title.trim() || saving) return;
    saving = true;
    err = '';
    try {
      const parsedMin = estMinutes.trim() ? Number.parseInt(estMinutes.trim(), 10) : null;
      const parsedMax = estMinutesMax.trim() ? Number.parseInt(estMinutesMax.trim(), 10) : null;
      await api.updateTask({
        id: task.id,
        title: title.trim(),
        description,
        category_id: categoryId,
        priority,
        status,
        task_type: taskType,
        plan_source: planSource,
        execution_type: executionType,
        planned_date: plannedDate.trim() ? plannedDate.trim() : null,
        estimated_minutes: parsedMin && parsedMin > 0 ? parsedMin : null,
        estimated_minutes_max: parsedMax && parsedMax > 0 ? parsedMax : null,
        scheduled_start: toIsoOrNull(scheduledStart),
        scheduled_end: toIsoOrNull(scheduledEnd),
        deadline: toIsoOrNull(deadline),
        expires_at: toIsoOrNull(expiresAt),
        recurrence_rule: recurrenceRule.trim() ? recurrenceRule.trim() : null,
        deferred_until: deferredUntil.trim() ? deferredUntil.trim() : null,
        is_deferred: isDeferred,
        completion_policy: completionPolicy,
        reminder_muted: reminderMuted,
      });
      await onSaved();
      onClose();
    } catch (e2) {
      err = String(e2);
    } finally {
      saving = false;
    }
  }
</script>

<!-- svelte-ignore a11y_click_events_have_key_events a11y_no_static_element_interactions -->
<div class="backdrop" onclick={onClose}>
  <div class="dialog" onclick={(e) => e.stopPropagation()} role="dialog" aria-modal="true" tabindex="-1">
    <div class="dialog-head">
      <h3>编辑任务</h3>
      <button class="icon-btn" onclick={onClose} aria-label={dict.common.close}>×</button>
    </div>

    <form class="form-grid" onsubmit={save}>
      <label class="span-2">
        <span>标题</span>
        <input class="field" bind:value={title} required />
      </label>

      <label class="span-2">
        <span>说明 / 目标</span>
        <textarea class="textarea" rows="3" bind:value={description}></textarea>
      </label>

      <label>
        <span>类型</span>
        <select class="select" bind:value={taskType}>
          <option value="task">普通待办</option>
          <option value="daily_plan">当日计划</option>
          <option value="event">固定日程</option>
          <option value="expiring_task">限时事项</option>
          <option value="goal">长期目标</option>
          <option value="recurring_task">周期事项</option>
        </select>
      </label>

      <label>
        <span>分类</span>
        <select class="select" bind:value={categoryId}>
          {#each categories as c}
            <option value={c.id}>{c.name}</option>
          {/each}
        </select>
      </label>

      <label>
        <span>优先级</span>
        <select class="select" bind:value={priority}>
          <option value="low">{dict.priority.low}</option>
          <option value="medium">{dict.priority.medium}</option>
          <option value="high">{dict.priority.high}</option>
        </select>
      </label>

      <label>
        <span>状态</span>
        <select class="select" bind:value={status}>
          <option value="unscheduled">{dict.status.unscheduled}</option>
          <option value="todo">{dict.status.todo}</option>
          <option value="in_progress">{dict.status.in_progress}</option>
          <option value="paused">{dict.status.paused}</option>
          <option value="waiting">{dict.status.waiting}</option>
          <option value="completed">{dict.status.completed}</option>
          <option value="archived">{dict.status.archived}</option>
        </select>
      </label>

      <label>
        <span>计划来源</span>
        <select class="select" bind:value={planSource}>
          <option value="planned">{dict.common.planned}</option>
          <option value="ad_hoc">{dict.common.adHoc}</option>
        </select>
      </label>

      <label>
        <span>计划日期</span>
        <input class="field" type="date" bind:value={plannedDate} />
      </label>

      <label>
        <span>预计时长（分）</span>
        <input class="field" type="number" min="1" max="1440" bind:value={estMinutes} placeholder="如 60" />
      </label>

      <label>
        <span>预计上限（可选）</span>
        <input class="field" type="number" min="1" max="1440" bind:value={estMinutesMax} placeholder="如 90" />
      </label>

      <label>
        <span>日程开始（可选）</span>
        <input class="field" type="datetime-local" bind:value={scheduledStart} />
      </label>

      <label>
        <span>日程结束（可选）</span>
        <input class="field" type="datetime-local" bind:value={scheduledEnd} />
      </label>

      <label>
        <span>截止时间（可选）</span>
        <input class="field" type="datetime-local" bind:value={deadline} />
      </label>

      <label>
        <span>有效期截止（可选）</span>
        <input class="field" type="datetime-local" bind:value={expiresAt} />
      </label>

      <label>
        <span>周期规则（可选）</span>
        <input class="field" bind:value={recurrenceRule} placeholder="daily / weekdays / weekly:1,3,5 / every:3d" />
      </label>

      <label>
        <span>暂缓至日期（可选）</span>
        <input class="field" type="date" bind:value={deferredUntil} />
      </label>

      <label>
        <span>执行方式</span>
        <select class="select" bind:value={executionType}>
          <option value="human">{dict.common.human}</option>
          <option value="ai">{dict.common.ai}</option>
        </select>
      </label>

      <label>
        <span>完成策略</span>
        <select class="select" bind:value={completionPolicy}>
          <option value="manual">手动确认</option>
          <option value="no_penalty_habit">无惩罚休息/习惯</option>
          <option value="confirm_after_end">结束后确认</option>
        </select>
      </label>

      <label class="check-row">
        <input type="checkbox" bind:checked={isDeferred} />
        <span>标记为已暂缓（静默提醒）</span>
      </label>

      <label class="check-row">
        <input type="checkbox" bind:checked={reminderMuted} />
        <span>关闭此任务提醒</span>
      </label>

      {#if err}
        <div class="span-2 err">{err}</div>
      {/if}

      <div class="span-2 actions">
        <button type="button" class="btn btn-ghost" onclick={onClose}>{dict.common.cancel}</button>
        <button type="submit" class="btn btn-primary" disabled={saving}>{dict.common.save}</button>
      </div>
    </form>
  </div>
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: 60;
    display: flex;
    align-items: center;
    justify-content: center;
    background: rgba(15, 18, 28, 0.36);
    backdrop-filter: blur(4px);
    padding: 12px;
  }

  .dialog {
    width: min(500px, 100%);
    max-height: 92vh;
    overflow-y: auto;
    border-radius: 14px;
    background: var(--bg-surface-solid);
    border: 1px solid var(--border-strong);
    box-shadow: var(--shadow-popup);
    padding: 14px 16px;
  }

  .dialog-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin-bottom: 10px;
  }

  .dialog-head h3 {
    margin: 0;
    font-size: 14px;
    font-weight: 600;
  }

  .form-grid {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 7px 10px;
  }

  .span-2 {
    grid-column: span 2;
  }

  label {
    display: flex;
    flex-direction: column;
    gap: 3px;
    font-size: 11.5px;
    color: var(--text-secondary);
  }

  .check-row {
    flex-direction: row;
    align-items: center;
    gap: 7px;
    color: var(--text-primary);
    margin-top: 2px;
  }

  .err {
    color: var(--accent-rose);
    font-size: 12px;
  }

  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    margin-top: 6px;
  }
</style>
