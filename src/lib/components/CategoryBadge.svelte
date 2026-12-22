<script lang="ts">
  import type { Category } from '../types';

  let { category }: { category: Category | undefined } = $props();
</script>

{#if category}
  <span class="cat-badge" style:--cat-color={category.color}>
    <span class="cat-dot"></span>
    <span class="cat-name">{category.name}</span>
  </span>
{/if}

<style>
  .cat-badge {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-size: 11px;
    color: var(--text-secondary);
    padding: 1px 6px;
    border-radius: 999px;
    background: var(--bg-surface-subtle);
    white-space: nowrap;
  }

  .cat-dot {
    width: 6px;
    height: 6px;
    border-radius: 999px;
    background: var(--cat-color);
    flex-shrink: 0;
  }
</style>
