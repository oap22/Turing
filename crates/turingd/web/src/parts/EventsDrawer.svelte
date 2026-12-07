<script lang="ts">
  import { formatCTShort } from '../format';
  import { store } from '../store.svelte';

  let canNotify = $derived(typeof Notification !== 'undefined' && window.isSecureContext);
  let notifyEnabled = $state(false);

  function toggleNotify() {
    if (!canNotify) return;
    if (Notification.permission === 'granted') {
      notifyEnabled = !notifyEnabled;
    } else {
      Notification.requestPermission().then((p) => {
        notifyEnabled = p === 'granted';
      });
    }
  }
</script>

{#if store.eventsOpen}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="drawer-backdrop" onpointerdown={() => (store.eventsOpen = false)}>
    <div class="drawer-panel" onpointerdown={(e) => e.stopPropagation()}>
      <div class="section-bar">
        <span class="section-title">Events ({store.events.length})</span>
        <div style="display:flex;gap:6px">
          {#if canNotify}
            <button class:active={notifyEnabled} onpointerdown={toggleNotify}>
              {notifyEnabled ? 'desktop alerts on' : 'desktop alerts'}
            </button>
          {/if}
          <button onpointerdown={() => store.ackEvents()}>acknowledge all</button>
          <button onpointerdown={() => (store.eventsOpen = false)}>Esc</button>
        </div>
      </div>

      <div class="drawer-body">
        {#if store.events.length === 0}
          <div style="color:var(--fog)">No events recorded yet.</div>
        {:else}
          {#each [...store.events].reverse() as ev (ev.id)}
            <!-- svelte-ignore a11y_no_static_element_interactions -->
            <div
              style="padding:7px 8px;border-bottom:1px solid var(--rule);cursor:{ev.run_id ? 'pointer' : 'default'};opacity:{ev.ack ? 0.65 : 1}"
              onpointerdown={() => {
                if (ev.run_id && store.runs[ev.run_id]) {
                  store.selectRun(ev.run_id);
                  store.setView('runs');
                  store.eventsOpen = false;
                }
              }}
            >
              <div style="display:flex;align-items:center;gap:8px;font-size:11px">
                <span
                  class="mono"
                  style="color:{ev.sev === 'red' ? 'var(--error)' : ev.sev === 'amber' ? 'var(--real)' : 'var(--live)'}"
                >● {ev.kind}</span>
                <span class="mono" style="margin-left:auto;color:var(--fog)">{formatCTShort(ev.ts)}</span>
              </div>
              <div style="margin-top:2px;font-size:12px">{ev.text}</div>
            </div>
          {/each}
        {/if}
      </div>
    </div>
  </div>
{/if}
