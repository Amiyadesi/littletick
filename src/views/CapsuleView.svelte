<script lang="ts">
  import { onMount } from 'svelte';
  import { api, onSnapshotChanged } from '../lib/api';
  import type { AppSnapshot } from '../lib/types';
  import { getDict } from '../lib/i18n';
  import { applyDocumentTheme, formatDurationCompact } from '../lib/utils/format';

  let snap = $state<AppSnapshot | null>(null);
  let tickOffset = $state(0);
  let isHovered = $state(false);

  let dragging = false;
  let moved = false;
  let startScreenX = 0;
  let startScreenY = 0;
  let startOuterX = 0;
  let startOuterY = 0;

  const dict = $derived(getDict(snap?.settings.locale ?? 'zh-CN'));
  const collapsed = $derived(snap?.settings.capsule_collapsed ?? false);
  const opacity = $derived(snap?.settings.capsule_opacity ?? 0.94);
  const active = $derived(snap?.active_timer ?? null);
  const liveSeconds = $derived(active ? active.total_task_seconds + tickOffset : 0);
  const isOverrun = $derived(
    Boolean(
      active &&
        active.estimated_minutes &&
        active.estimated_minutes > 0 &&
        liveSeconds > active.estimated_minutes * 60,
    ),
  );
  const soonEvent = $derived(
    snap?.attention_tasks.find((t) => t.time_state === 'starting_soon') ?? null,
  );
  const progressRatio = $derived.by(() => {
    if (!snap || snap.today_total_count === 0) return 0;
    return Math.min(1, snap.today_completed_count / snap.today_total_count);
  });
  const ringCircumference = 2 * Math.PI * 13;
  const ringDashOffset = $derived(ringCircumference * (1 - progressRatio));

  async function refresh() {
    try {
      const next = await api.getSnapshot();
      snap = next;
      tickOffset = 0;
      applyDocumentTheme(next.settings.theme);
    } catch (err) {
      console.error('LittleTick capsule getSnapshot failed:', err);
    }
  }

  onMount(() => {
    void refresh();
    let unlisten: (() => void) | null = null;
    void onSnapshotChanged(() => void refresh()).then((fn) => (unlisten = fn));
    const mq = window.matchMedia?.('(prefers-color-scheme: dark)');
    const onThemeChange = () => {
      if (snap?.settings.theme === 'system') applyDocumentTheme('system');
    };
    mq?.addEventListener('change', onThemeChange);
    return () => {
      unlisten?.();
      mq?.removeEventListener('change', onThemeChange);
    };
  });

  // Only tick every 1s when a human task timer is actively running.
  $effect(() => {
    if (!active) return;
    const id = setInterval(() => {
      tickOffset += 1;
    }, 1000);
    return () => clearInterval(id);
  });

  async function onPointerDown(e: PointerEvent) {
    if (e.button !== 0) return;
    if ((e.target as HTMLElement).closest('button')) return;
    dragging = true;
    moved = false;
    startScreenX = e.screenX;
    startScreenY = e.screenY;
    try {
      const [ox, oy] = await api.capsuleGetOuterPosition();
      startOuterX = ox;
      startOuterY = oy;
    } catch {
      dragging = false;
      return;
    }
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
  }

  function onPointerMove(e: PointerEvent) {
    if (!dragging) return;
    const dx = e.screenX - startScreenX;
    const dy = e.screenY - startScreenY;
    if (!moved && Math.hypot(dx, dy) > 5) {
      moved = true;
    }
    if (moved) {
      const dpr = window.devicePixelRatio || 1;
      void api.capsuleDragMove(
        Math.round(startOuterX + dx * dpr),
        Math.round(startOuterY + dy * dpr),
      );
    }
  }

  async function onPointerUp() {
    if (!dragging) return;
    dragging = false;
    if (moved) {
      await api.capsuleSnapEdge();
    } else {
      await api.togglePopup(false);
    }
  }

  async function toggleCollapse(e: MouseEvent) {
    e.stopPropagation();
    await api.toggleCapsuleCollapsed();
  }

  async function openRecover(e: MouseEvent) {
    e.stopPropagation();
    await api.openPopupSection('recover');
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  class={['capsule-shell', { collapsed, overrun: isOverrun, resting: Boolean(snap?.rest_state.active), 'has-active': Boolean(active) }]}
  style:opacity
  onpointerdown={onPointerDown}
  onpointermove={onPointerMove}
  onpointerup={onPointerUp}
  onpointerenter={() => (isHovered = true)}
  onpointerleave={() => (isHovered = false)}
  role="button"
  tabindex="0"
  aria-label={dict.capsule.expand}
  onkeydown={(e) => {
    if (e.key === 'Enter' || e.key === ' ') {
      e.preventDefault();
      void api.togglePopup(false);
    }
  }}
>
  {#if collapsed}
    <div class="mini-inner">
      <span class={['mini-dot', { running: Boolean(active), rest: Boolean(snap?.rest_state.active) }]}></span>
      {#if active}
        <span class="mini-time tabular">{formatDurationCompact(liveSeconds)}</span>
      {:else if snap?.rest_state.active}
        <span class="mini-label">{dict.capsule.resting}</span>
      {:else}
        <span class="mini-time tabular">{snap?.today_remaining_count ?? 0}</span>
      {/if}
      {#if (snap?.ai_active_count ?? 0) > 0}
        <span class="ai-dot tabular" title="AI {snap?.ai_active_count}">{snap?.ai_active_count}</span>
      {/if}
    </div>
  {:else}
    <div class="ring-wrap" aria-hidden="true">
      <svg viewBox="0 0 34 34" width="34" height="34">
        <circle
          cx="17"
          cy="17"
          r="13"
          fill="none"
          stroke="var(--border-hairline)"
          stroke-width="2.6"
        />
        <circle
          cx="17"
          cy="17"
          r="13"
          fill="none"
          stroke={snap?.rest_state.active
            ? 'var(--accent-mint)'
            : isOverrun
              ? 'var(--accent-amber)'
              : 'var(--accent-lavender)'}
          stroke-width="2.6"
          stroke-linecap="round"
          stroke-dasharray={ringCircumference}
          stroke-dashoffset={ringDashOffset}
          transform="rotate(-90 17 17)"
        />
      </svg>
      <span class="ring-num tabular">{snap?.today_remaining_count ?? 0}</span>
    </div>

    <div class="info">
      <div class="top-row">
        <span class="task-title">
          {#if active}
            {active.task_title}
          {:else if snap?.rest_state.active}
            {dict.capsule.resting}
          {:else if soonEvent}
            即将：{soonEvent.title}
          {:else if snap?.suggested_next_task}
            {snap.suggested_next_task.title}
          {:else}
            {dict.capsule.noTask}
          {/if}
        </span>
      </div>
      <div class="bottom-row tabular">
        {#if active}
          <span class={['timer', { 'over-text': isOverrun }]}>{formatDurationCompact(liveSeconds)}</span>
        {:else if snap?.rest_state.active}
          <span class="subtle-mint">已暂停提醒</span>
        {:else if soonEvent}
          <span class="over-text">临近开始</span>
        {:else}
          <span class="subtle">
            {snap?.today_completed_count ?? 0}/{snap?.today_total_count ?? 0}
          </span>
        {/if}
        {#if (snap?.ai_active_count ?? 0) > 0}
          <span class="ai-pill">AI {snap?.ai_active_count}</span>
        {/if}
      </div>
    </div>
  {/if}

  {#if isHovered && !collapsed}
    <div class="hover-ops">
      <button class="mini-btn" title="找回思路 (Ctrl+Alt+R)" aria-label="找回思路" onclick={openRecover}>
        ?
      </button>
      <button
        class="mini-btn"
        title={dict.capsule.collapse}
        aria-label={dict.capsule.collapse}
        onclick={toggleCollapse}
      >
        ‹
      </button>
    </div>
  {:else if isHovered && collapsed}
    <button
      class="collapse-btn"
      title={dict.capsule.expand}
      aria-label={dict.capsule.expand}
      onclick={toggleCollapse}
    >
      ›
    </button>
  {/if}
</div>

<style>
  .capsule-shell {
    position: relative;
    width: calc(100vw - 8px);
    height: calc(100vh - 8px);
    margin: 4px;
    padding: 0 11px 0 9px;
    border-radius: 18px;
    background: var(--bg-glass-capsule);
    backdrop-filter: blur(22px) saturate(1.25);
    -webkit-backdrop-filter: blur(22px) saturate(1.25);
    border: 1px solid var(--border-strong);
    box-shadow: var(--shadow-capsule);
    display: flex;
    align-items: center;
    gap: 9px;
    user-select: none;
    cursor: grab;
    overflow: hidden;
    transition:
      border-color 180ms ease,
      background 180ms ease;
  }

  .capsule-shell:active {
    cursor: grabbing;
  }

  .capsule-shell.has-active {
    border-color: var(--accent-lavender);
  }

  .capsule-shell.overrun {
    border-color: var(--accent-amber);
  }

  .capsule-shell.resting {
    border-color: var(--accent-mint);
  }

  .capsule-shell.collapsed {
    padding: 0 10px;
    border-radius: 999px;
    justify-content: center;
    gap: 5px;
  }

  .ring-wrap {
    position: relative;
    width: 34px;
    height: 34px;
    display: flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
  }

  .ring-num {
    position: absolute;
    font-size: 12px;
    font-weight: 600;
    color: var(--text-primary);
  }

  .info {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .top-row {
    display: flex;
    align-items: center;
    gap: 4px;
    min-width: 0;
  }

  .task-title {
    font-size: 12px;
    font-weight: 600;
    color: var(--text-primary);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .bottom-row {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 11px;
  }

  .timer {
    color: var(--accent-lavender);
    font-weight: 600;
  }

  .over-text {
    color: var(--accent-amber);
    font-weight: 500;
  }

  .subtle {
    color: var(--text-muted);
  }

  .subtle-mint {
    color: var(--accent-mint);
    font-weight: 500;
  }

  .ai-pill {
    font-size: 10px;
    font-weight: 600;
    padding: 0 5px;
    border-radius: 999px;
    background: var(--accent-mint-soft);
    color: var(--accent-mint);
    line-height: 16px;
  }

  .mini-inner {
    display: flex;
    align-items: center;
    gap: 5px;
    font-size: 12px;
    font-weight: 600;
  }

  .mini-dot {
    width: 7px;
    height: 7px;
    border-radius: 999px;
    background: var(--border-strong);
  }

  .mini-dot.running {
    background: var(--accent-lavender);
  }

  .mini-dot.rest {
    background: var(--accent-mint);
  }

  .mini-label {
    font-size: 11.5px;
    color: var(--accent-mint);
  }

  .ai-dot {
    font-size: 10px;
    padding: 0 4px;
    border-radius: 999px;
    background: var(--accent-mint-soft);
    color: var(--accent-mint);
  }

  .hover-ops {
    position: absolute;
    top: 3px;
    right: 4px;
    display: flex;
    gap: 2px;
  }

  .mini-btn,
  .collapse-btn {
    width: 16px;
    height: 16px;
    border-radius: 999px;
    font-size: 11px;
    line-height: 15px;
    color: var(--text-muted);
    background: var(--bg-surface-subtle);
  }

  .collapse-btn {
    position: absolute;
    top: 3px;
    right: 4px;
  }

  .mini-btn:hover,
  .collapse-btn:hover {
    color: var(--text-primary);
  }
</style>
