<script lang="ts">
  import { api } from '../api';
  import type { Task } from '../types';
  import { localDateIso } from '../utils/format';

  let {
    unfinishedTasks,
    aiActiveCount,
    onClose,
    onDone,
  }: {
    unfinishedTasks: Task[];
    aiActiveCount: number;
    onClose: () => void;
    onDone: () => Promise<void> | void;
  } = $props();

  let busy = $state(false);
  let choices = $state<Record<string, 'keep' | 'tomorrow' | 'backlog' | 'archive'>>({});

  async function apply() {
    busy = true;
    try {
      const tomorrow = localDateIso(1);
      for (const t of unfinishedTasks) {
        const c = choices[t.id] ?? 'keep';
        if (c === 'tomorrow') {
          await api.updateTask({ id: t.id, planned_date: tomorrow });
        } else if (c === 'backlog') {
          await api.updateTask({ id: t.id, planned_date: null });
        } else if (c === 'archive') {
          await api.updateTask({ id: t.id, status: 'archived' });
        }
      }
      await api.activateEnoughForToday();
      await onDone();
      onClose();
    } finally {
      busy = false;
    }
  }
</script>

<!-- svelte-ignore a11y_click_events_have_key_events a11y_no_static_element_interactions -->
<div class="backdrop" onclick={onClose}>
  <div class="dialog" onclick={(e) => e.stopPropagation()} role="dialog" aria-modal="true">
    <h3>今天够了</h3>
    <p class="desc">
      会暂停当前个人计时并静默非紧急提醒，切换到休息状态；你可以随时撤销。
      {#if aiActiveCount > 0}
        正在运行的 <strong>{aiActiveCount}</strong> 个 AI 后台任务会继续保持原状。
      {/if}
    </p>

    {#if unfinishedTasks.length > 0}
      <div class="list scroll-y">
        {#each unfinishedTasks as t (t.id)}
          <div class="row">
            <span class="title" title={t.title}>{t.title}</span>
            <select
              class="select small"
              value={choices[t.id] ?? 'keep'}
              onchange={(e) => {
                choices[t.id] = (e.currentTarget as HTMLSelectElement).value as
                  | 'keep'
                  | 'tomorrow'
                  | 'backlog'
                  | 'archive';
              }}
            >
              <option value="keep">保留原样</option>
              <option value="tomorrow">延期至明天</option>
              <option value="backlog">移回任务池</option>
              <option value="archive">归档</option>
            </select>
          </div>
        {/each}
      </div>
    {/if}

    <div class="actions">
      <button class="btn btn-ghost" onclick={onClose}>取消</button>
      <button class="btn btn-mint" disabled={busy} onclick={apply}>进入休息状态</button>
    </div>
  </div>
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: 65;
    display: flex;
    align-items: center;
    justify-content: center;
    background: rgba(15, 18, 28, 0.38);
    backdrop-filter: blur(4px);
    padding: 12px;
  }

  .dialog {
    width: min(420px, 100%);
    max-height: 88vh;
    display: flex;
    flex-direction: column;
    gap: 10px;
    border-radius: 14px;
    background: var(--bg-surface-solid);
    border: 1px solid var(--border-strong);
    box-shadow: var(--shadow-popup);
    padding: 16px;
  }

  h3 {
    margin: 0;
    font-size: 15px;
    color: var(--accent-mint);
  }

  .desc {
    margin: 0;
    font-size: 12.5px;
    color: var(--text-secondary);
  }

  .list {
    max-height: 240px;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .row {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 8px;
    border-radius: 8px;
    background: var(--bg-surface-subtle);
  }

  .title {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .small {
    width: 112px;
    padding: 3px 6px;
    font-size: 12px;
  }

  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }
</style>
