<script lang="ts">
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import CapsuleView from './views/CapsuleView.svelte';
  import PopupView from './views/PopupView.svelte';
  import ManagerView from './views/ManagerView.svelte';

  function detectWindowMode(): 'capsule' | 'popup' | 'manager' {
    const params = new URLSearchParams(window.location.search);
    const q = params.get('view');
    if (q === 'capsule' || q === 'popup' || q === 'manager') return q;
    try {
      const label = getCurrentWindow().label;
      if (label === 'popup' || label === 'manager' || label === 'capsule') return label;
    } catch {
      // Browser fallback defaults to manager preview.
    }
    return 'manager';
  }

  const mode = detectWindowMode();
  if (mode === 'manager') {
    document.body.classList.add('mode-manager');
  }
</script>

{#if mode === 'capsule'}
  <CapsuleView />
{:else if mode === 'popup'}
  <PopupView />
{:else}
  <ManagerView />
{/if}
