<script lang="ts">
  import { api } from '../api';
  import type { Category, ParsedTaskDraft, PlanSource } from '../types';
  import type { Dictionary } from '../i18n';
  import { formatTimeClock, localDateIso } from '../utils/format';

  let {
    categories,
    dict,
    defaultToToday = true,
    defaultSource = 'ad_hoc' as PlanSource,
    inputRef = $bindable<HTMLInputElement | null>(null),
    onCreated,
    onFocusChange,
  }: {
    categories: Category[];
    dict: Dictionary;
    defaultToToday?: boolean;
    defaultSource?: PlanSource;
    inputRef?: HTMLInputElement | null;
    onCreated: () => Promise<void> | void;
    onFocusChange?: (focused: boolean) => void;
  } = $props();

  let raw = $state('');
  let planSource = $state<PlanSource>('ad_hoc');
  let draft = $state<ParsedTaskDraft | null>(null);
  let submitting = $state(false);
  let errorMsg = $state('');
  let debounceTimer: ReturnType<typeof setTimeout> | null = null;

  $effect(() => {
    planSource = defaultSource;
  });

  function scheduleParse(val: string) {
    if (debounceTimer) clearTimeout(debounceTimer);
    if (!val.trim()) {
      draft = null;
      return;
    }
    debounceTimer = setTimeout(async () => {
      try {
        draft = await api.parseQuickInput(val);
      } catch {
        draft = null;
      }
    }, 100);
  }

  async function handleSubmit(e?: SubmitEvent) {
    e?.preventDefault();
    const text = raw.trim();
    if (!text || submitting) return;
    submitting = true;
    errorMsg = '';
    try {
      const parsed = await api.parseQuickInput(text);
      if (parsed.execution_type === 'ai') {
        await api.createAiTask({
          title: parsed.title,
          agent_name: parsed.ai_agent_hint ?? 'AI',
          status: 'queued',
        });
      } else {
        const matchedCat = parsed.category_hint
          ? categories.find(
              (c) => c.name.toLowerCase() === parsed.category_hint!.toLowerCase(),
            )
          : undefined;
        await api.createTask({
          title: parsed.title,
          category_id: matchedCat?.id ?? parsed.category_hint ?? undefined,
          priority: parsed.priority ?? 'medium',
          plan_source: planSource,
          execution_type: 'human',
          planned_date: parsed.planned_date ?? (defaultToToday ? localDateIso(0) : null),
          due_at: parsed.due_at,
          estimated_minutes: parsed.estimated_minutes,
        });
      }
      raw = '';
      draft = null;
      await onCreated();
    } catch (err) {
      errorMsg = String(err);
    } finally {
      submitting = false;
    }
  }
</script>

<form class="quick-add" onsubmit={handleSubmit}>
  <div class="input-row">
    <input
      bind:this={inputRef}
      bind:value={raw}
      class="field quick-input"
      type="text"
      placeholder={dict.quickAdd.placeholder}
      aria-label={dict.quickAdd.placeholder}
      oninput={() => scheduleParse(raw)}
      onfocus={() => onFocusChange?.(true)}
      onblur={() => onFocusChange?.(false)}
      onkeydown={(e) => {
        if (e.key === 'Escape' && raw) {
          raw = '';
          draft = null;
          e.stopPropagation();
        }
      }}
    />
    <button
      type="button"
      class={['source-toggle', { planned: planSource === 'planned' }]}
      title={planSource === 'planned' ? dict.common.planned : dict.common.adHoc}
      onclick={() => (planSource = planSource === 'planned' ? 'ad_hoc' : 'planned')}
    >
      {planSource === 'planned' ? dict.quickAdd.asPlanned : dict.quickAdd.asAdHoc}
    </button>
    <button type="submit" class="btn btn-primary btn-sm" disabled={!raw.trim() || submitting}>
      {dict.common.add}
    </button>
  </div>

  {#if draft}
    <div class="preview-row">
      <span class="preview-title">{draft.title}</span>
      {#if draft.execution_type === 'ai'}
        <span class="chip chip-lavender">AI · {draft.ai_agent_hint ?? 'Agent'}</span>
      {/if}
      {#if draft.planned_date}
        <span class="chip chip-muted">{draft.planned_date}</span>
      {/if}
      {#if draft.due_at}
        <span class="chip chip-mint">{formatTimeClock(draft.due_at)}</span>
      {/if}
      {#if draft.estimated_minutes}
        <span class="chip chip-muted">{draft.estimated_minutes}m</span>
      {/if}
      {#if draft.category_hint}
        <span class="chip chip-lavender">#{draft.category_hint}</span>
      {/if}
      {#if draft.priority}
        <span class="chip chip-amber">{dict.priority[draft.priority]}</span>
      {/if}
    </div>
  {/if}

  {#if errorMsg}
    <div class="err-line">{errorMsg}</div>
  {/if}
</form>

<style>
  .quick-add {
    display: flex;
    flex-direction: column;
    gap: 5px;
  }

  .input-row {
    display: flex;
    align-items: center;
    gap: 5px;
  }

  .quick-input {
    height: 30px;
    font-size: 12.5px;
    padding: 4px 9px;
  }

  .source-toggle {
    height: 30px;
    padding: 0 8px;
    border-radius: 7px;
    font-size: 11.5px;
    font-weight: 500;
    border: 1px solid var(--border-hairline);
    background: var(--accent-mint-soft);
    color: var(--accent-mint);
    white-space: nowrap;
  }

  .source-toggle.planned {
    background: var(--accent-lavender-soft);
    color: var(--accent-lavender);
  }

  .preview-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px;
    padding: 2px 4px;
    font-size: 11px;
    color: var(--text-secondary);
  }

  .preview-title {
    color: var(--text-primary);
    font-weight: 500;
    margin-right: 2px;
  }

  .err-line {
    font-size: 11px;
    color: var(--accent-rose);
  }
</style>
