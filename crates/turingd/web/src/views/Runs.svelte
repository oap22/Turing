<script lang="ts">
  import RunDetail from '../parts/RunDetail.svelte';
  import RunTable from '../parts/RunTable.svelte';
  import { store } from '../store.svelte';

  let selectedRun = $derived(
    store.selectedRunId ? (store.runs[store.selectedRunId] ?? null) : null
  );
</script>

<div class="workspace">
  <RunTable />
  {#if selectedRun}
    <RunDetail run={selectedRun} />
  {:else}
    <main class="pane-right" style="display:flex;align-items:center;justify-content:center;color:var(--fog)">
      Select a run on the left to inspect its curves, clips, and log.
    </main>
  {/if}
</div>
