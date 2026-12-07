<script lang="ts">
  import { onMount, type Component } from 'svelte';
  import { installKeyHandler } from './keys';
  import Toasts from './parts/Toasts.svelte';
  import TopBar from './parts/TopBar.svelte';
  import { store } from './store.svelte';
  import Runs from './views/Runs.svelte';

  let CompareView = $state<Component | null>(null);
  let SystemView = $state<Component | null>(null);
  let ConfigDrawer = $state<Component | null>(null);
  let EventsDrawer = $state<Component | null>(null);
  let HelpModal = $state<Component | null>(null);
  let PerfOverlay = $state<Component | null>(null);

  $effect(() => {
    if (store.view === 'compare' && !CompareView) {
      import('./views/Compare.svelte').then((m) => (CompareView = m.default));
    } else if (store.view === 'system' && !SystemView) {
      import('./views/System.svelte').then((m) => (SystemView = m.default));
    }
  });

  $effect(() => {
    if (store.configOpen && !ConfigDrawer) {
      import('./parts/ConfigDrawer.svelte').then((m) => (ConfigDrawer = m.default));
    }
    if (store.eventsOpen && !EventsDrawer) {
      import('./parts/EventsDrawer.svelte').then((m) => (EventsDrawer = m.default));
    }
    if (store.helpOpen && !HelpModal) {
      import('./parts/Help.svelte').then((m) => (HelpModal = m.default));
    }
    if (store.perfOpen && !PerfOverlay) {
      import('./parts/PerfOverlay.svelte').then((m) => (PerfOverlay = m.default));
    }
  });

  onMount(() => {
    document.documentElement.dataset.theme = store.theme;
    const onVis = () => {
      store.tabHidden = document.hidden;
    };
    document.addEventListener('visibilitychange', onVis);

    const onHash = () => store.readHash();
    window.addEventListener('hashchange', onHash);

    const uninstallKeys = installKeyHandler({
      moveRow: (delta) => window.dispatchEvent(new CustomEvent('rv-move-row', { detail: delta })),
      focusFilter: () => window.dispatchEvent(new CustomEvent('rv-focus-filter')),
      stepSlider: (delta) => window.dispatchEvent(new CustomEvent('rv-step-slider', { detail: delta })),
      triggerDownloadFocused: () => {
        if (store.focusedChartId) {
          window.dispatchEvent(new CustomEvent('rv-export-chart', { detail: store.focusedChartId }));
        }
      },
    });

    return () => {
      document.removeEventListener('visibilitychange', onVis);
      window.removeEventListener('hashchange', onHash);
      uninstallKeys();
    };
  });
</script>

<div id="rv-root" class:stale-dim={store.connState === 'red'} style="display:flex;flex-direction:column;height:100%">
  <TopBar />

  {#if store.view === 'runs'}
    <Runs />
  {:else if store.view === 'compare'}
    {#if CompareView}<CompareView />{/if}
  {:else}
    {#if SystemView}<SystemView />{/if}
  {/if}

  {#if ConfigDrawer}<ConfigDrawer />{/if}
  {#if EventsDrawer}<EventsDrawer />{/if}
  {#if HelpModal}<HelpModal />{/if}
  {#if PerfOverlay}<PerfOverlay />{/if}
  <Toasts />
</div>
