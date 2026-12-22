<script lang="ts">
  import type { PetSettings } from '../types';

  /**
   * Optional desktop pet integration slot.
   * Renders nothing by default (`enabled === false` or `skin === 'none'`).
   * Never renders low-quality placeholder art when local asset packs are absent.
   */
  let { pet }: { pet: PetSettings } = $props();
</script>

{#if pet.enabled && pet.skin !== 'none' && pet.custom_asset_dir}
  <div class="pet-slot-reserved" aria-hidden="true" data-skin={pet.skin}></div>
{/if}

<style>
  .pet-slot-reserved {
    width: 0;
    height: 0;
    pointer-events: none;
  }
</style>
