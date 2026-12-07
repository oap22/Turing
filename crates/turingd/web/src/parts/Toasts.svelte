<script lang="ts">
  import { store } from '../store.svelte';
</script>

{#if store.toasts.length > 0}
  <div class="toast-stack">
    {#each store.toasts as t (t.id)}
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div
        class="toast"
        class:red={t.sev === 'red'}
        class:amber={t.sev === 'amber'}
        onpointerdown={() => {
          if (t.runId && store.runs[t.runId]) {
            store.selectRun(t.runId);
            store.setView('runs');
          }
          store.dismissToast(t.id);
        }}
      >
        {t.text}
      </div>
    {/each}
  </div>
{/if}
