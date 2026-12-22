<script lang="ts">
  import { api } from '../api';
  import type { Task } from '../types';
  import { localDateIso } from '../utils/format';

  let {
    tasks,
    onChanged,
  }: {
    tasks: Task[];
    onChanged: () => Promise<void> | void;
  } = $props();

  let expanded = $state(false);
  let busy = $state(false);

  async function moveAllToday() {
    busy = true;
    try {
      const today = localDateIso(0);
      for (const t of tasks) {
        await api.updateTask({ id: t.id, planned_date: today });
      }
      await onChanged();
    } finally {
      busy = false;
    }
  }

  async function moveOne(task: Task, date: string | null) {
    await api.updateTask({ id: task.id, planned_date: date });
    await onChanged();
  }
</script>

{#if tasks.length > 0}
  <section class="banner">
    <div class="head">
      <div>
        <strong>有 {tasks.length} 项跨日未完成任务</strong>
        <span class="sub">不会自动丢弃，你可以选择结转今天、移回任务池或改期。</span>
      </div>
      <div class="head-ops">
        <button class="btn btn-sm btn-primary" disabled={busy} onclick={moveAllToday}>
          全部结转今天
        </button>
        <button class="btn btn-sm btn-ghost" onclick={() => (expanded = !expanded)}>
          {expanded ? '收起' : '逐项处理'}
        </button>
      </div>
    </div>

    {#if expanded}
      <div class="list">
        {#each tasks as t (t.id)}
          <div class="item">
            <span class="title">{t.title}</span>
            <span class="date tabular">{t.planned_date}</span>
            <button class="btn btn-sm" onclick={() => moveOne(t, localDateIso(0))}>今天</button>
            <button class="btn btn-sm btn-ghost" onclick={() => moveOne(t, null)}>任务池</button>
            <input
              type="date"
              class="date-pick"
              value={t.planned_date ?? ''}
              onchange={(e) => {
                const v = (e.currentTarget as HTMLInputElement).value;
                if (v) moveOne(t, v);
              }}
            />
          </div>
        {/each}
      </div>
    {/if}
  </section>
{/if}

<style>
  .banner {
    border-radius: 10px;
    border: 1px solid var(--accent-lavender-soft);
    background: var(--accent-lavender-soft);
    padding: 9px 12px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    flex-wrap: wrap;
  }

  .sub {
    margin-left: 8px;
    font-size: 12px;
    color: var(--text-secondary);
  }

  .head-ops {
    display: flex;
    gap: 6px;
  }

  .list {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .item {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 6px 8px;
    border-radius: 8px;
    background: var(--bg-surface-solid);
  }

  .title {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .date {
    font-size: 11px;
    color: var(--text-muted);
  }

  .date-pick {
    border: 1px solid var(--border-hairline);
    border-radius: 6px;
    background: var(--bg-surface-solid);
    padding: 2px 5px;
    font-size: 11.5px;
  }
</style>
