<script lang="ts">
  import { store } from '../store.svelte';

  const shortcuts: [string, string][] = [
    ['j / k', 'Next / previous run'],
    ['Enter / o', 'Open selected run'],
    ['/', 'Focus filter box'],
    ['x', 'Pin / unpin selected run'],
    ['c', 'Toggle Compare view'],
    ['g r', 'Go to Runs view'],
    ['g s', 'Go to System view'],
    ['1 – 4', 'Switch clip tab'],
    ['[ / ]', 'Step clip slider backward / forward'],
    ['L', 'Return clip slider to live'],
    ['t', 'Toggle x axis (env steps / wall time CT)'],
    ['s', 'Cycle EMA smoothing (off / 0.6 / 0.9)'],
    ['y', 'Toggle log y scale'],
    ['b', 'Flip charts dark / paper report style'],
    ['m', 'Toggle min-max band in Compare view'],
    ['d', 'Download focused chart (PNG)'],
    ['i', 'Open Config & overrides drawer'],
    ['e', 'Open Events drawer'],
    ['p', 'Toggle Performance overlay'],
    ['?', 'Toggle this help'],
    ['Esc', 'Close drawer or modal'],
  ];
</script>

{#if store.helpOpen}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="drawer-backdrop" style="justify-content:center;align-items:center" onpointerdown={() => (store.helpOpen = false)}>
    <div
      style="background:var(--abyss);border:1px solid var(--rule);width:440px;max-width:92vw;padding:12px 16px"
      onpointerdown={(e) => e.stopPropagation()}
    >
      <div style="display:flex;justify-content:space-between;align-items:center;margin-bottom:10px">
        <span style="font-weight:560;font-size:14px">Keyboard shortcuts</span>
        <button onpointerdown={() => (store.helpOpen = false)}>Esc</button>
      </div>
      <div style="display:grid;grid-template-columns:90px 1fr;gap:4px 12px;font-size:12px">
        {#each shortcuts as [key, desc]}
          <span class="mono" style="color:var(--live)">{key}</span>
          <span style="color:var(--foam)">{desc}</span>
        {/each}
      </div>
    </div>
  </div>
{/if}
