<script lang="ts">
  import type { DailyBudgetSummary } from '../types';
  import type { Dictionary } from '../i18n';
  import { formatMinutesLabel } from '../utils/format';

  let {
    budget,
    dict,
    compact = false,
  }: {
    budget: DailyBudgetSummary;
    dict: Dictionary;
    compact?: boolean;
  } = $props();

  const totalDemand = $derived(budget.planned_remaining_minutes + budget.ad_hoc_remaining_minutes);
  const avail = $derived(Math.max(1, budget.remaining_available_minutes));
  const plannedPct = $derived(
    Math.min(100, (budget.planned_remaining_minutes / Math.max(avail, totalDemand)) * 100),
  );
  const adHocPct = $derived(
    Math.min(
      100 - plannedPct,
      (budget.ad_hoc_remaining_minutes / Math.max(avail, totalDemand)) * 100,
    ),
  );
</script>

<div class={['budget-wrap', { compact }]}>
  <div class="budget-bar" role="progressbar" aria-valuemin="0" aria-valuemax={Math.max(avail, totalDemand)} aria-valuenow={totalDemand}>
    <div class="seg planned" style:width="{plannedPct}%"></div>
    <div class="seg adhoc" style:width="{adHocPct}%"></div>
  </div>
  <div class="budget-meta tabular">
    <span>{dict.budget.plannedRemain} <strong>{formatMinutesLabel(budget.planned_remaining_minutes)}</strong></span>
    <span>{dict.budget.adHocRemain} <strong>{formatMinutesLabel(budget.ad_hoc_remaining_minutes)}</strong></span>
    <span>{dict.budget.actualToday} <strong>{formatMinutesLabel(budget.actual_today_seconds / 60)}</strong></span>
    <span>{dict.budget.available} <strong>{formatMinutesLabel(budget.remaining_available_minutes)}</strong></span>
  </div>
  {#if budget.is_over_budget}
    <div class="over-note">
      {dict.budget.overHint} {formatMinutesLabel(budget.over_budget_minutes)}，可按需顺延或挪回任务池
    </div>
  {/if}
</div>

<style>
  .budget-wrap {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 10px 12px;
    border-radius: 10px;
    background: var(--bg-surface-subtle);
    border: 1px solid var(--border-hairline);
  }

  .budget-wrap.compact {
    padding: 8px 10px;
    gap: 5px;
  }

  .budget-bar {
    display: flex;
    width: 100%;
    height: 6px;
    border-radius: 999px;
    overflow: hidden;
    background: var(--border-hairline);
  }

  .seg {
    height: 100%;
    transition: width 220ms ease;
  }

  .seg.planned {
    background: var(--accent-lavender);
  }

  .seg.adhoc {
    background: var(--accent-mint);
  }

  .budget-meta {
    display: flex;
    flex-wrap: wrap;
    gap: 6px 10px;
    font-size: 11px;
    color: var(--text-secondary);
  }

  .budget-meta strong {
    color: var(--text-primary);
    font-weight: 600;
  }

  .over-note {
    font-size: 11px;
    color: var(--accent-amber);
  }
</style>
