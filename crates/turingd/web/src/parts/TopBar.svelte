<script lang="ts">
  import { formatCTClock, formatCTShort, formatNum } from '../format';
  import { store } from '../store.svelte';
  import { onMount } from 'svelte';

  let nowSec = $state(Date.now() / 1000);
  let sparkCanvas: HTMLCanvasElement | null = $state(null);

  onMount(() => {
    const t = window.setInterval(() => {
      if (!document.hidden) nowSec = Date.now() / 1000;
    }, 1000);
    return () => clearInterval(t);
  });

  // Draw 60 s GPU utilization sparkline in calm slate-blue
  $effect(() => {
    const _v = store.sysVersion;
    const _t = store.theme;
    if (!sparkCanvas || store.tabHidden) return;
    const ctx = sparkCanvas.getContext('2d');
    if (!ctx) return;
    const dpr = window.devicePixelRatio || 1;
    const w = 44;
    const h = 16;
    if (sparkCanvas.width !== w * dpr || sparkCanvas.height !== h * dpr) {
      sparkCanvas.width = w * dpr;
      sparkCanvas.height = h * dpr;
    }
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, w, h);

    const utils = store.sysRecent.gpu_util;
    const glitches = store.sysRecent.gpu_glitch;
    const n = Math.min(60, utils.length);
    if (n < 2) return;
    const start = utils.length - n;

    ctx.strokeStyle = store.theme === 'light' ? '#2F6FE4' : '#6B9BF2';
    ctx.lineWidth = 1.4;
    ctx.lineJoin = 'round';
    ctx.beginPath();
    let drawing = false;
    for (let i = 0; i < n; i++) {
      const idx = start + i;
      const u = utils[idx];
      if (u == null || glitches[idx]) {
        drawing = false;
        continue;
      }
      const x = (i / (n - 1)) * w;
      const y = h - 1 - (Math.max(0, Math.min(100, u)) / 100) * (h - 2);
      if (drawing) ctx.lineTo(x, y);
      else ctx.moveTo(x, y);
      drawing = true;
    }
    ctx.stroke();
  });

  let sys = $derived(store.sysCurrent);
  let topBatch = $derived(store.batches[0] ?? null);
  let unackCount = $derived(store.events.filter((e) => !e.ack).length);
  let staleSec = $derived(Math.max(0, Math.floor((nowSec * 1000 - store.lastMsgAt) / 1000)));
  let activeCount = $derived(topBatch ? topBatch.running_count + topBatch.scoring_count : 0);
</script>

<header class="topbar">
  <!-- Left: Brand + Clean Segmented Nav -->
  <div class="tb-left">
    <button
      class="icon-btn tb-drawer-btn"
      onpointerdown={() => {
        if (store.view !== 'runs') store.setView('runs');
        store.drawerOpen = !store.drawerOpen;
      }}
      title="Show / hide the run list"
    >☰ Runs</button>
    <span class="brand-title">Run Viewer</span>
    <nav class="seg-pill-group">
      <button
        class:active={store.view === 'runs'}
        onpointerdown={() => store.setView('runs')}
      >Runs</button>
      <button
        class:active={store.view === 'compare'}
        onpointerdown={() => store.setView('compare')}
      >
        Compare{#if store.pinnedIds.length > 0}&nbsp;<span class="mono" style="opacity:0.7">{store.pinnedIds.length}</span>{/if}
      </button>
      <button
        class:active={store.view === 'system'}
        onpointerdown={() => store.setView('system')}
      >System</button>
    </nav>
  </div>

  <!-- Center: One calm hardware + queue pill (hover reveals full telemetry card) -->
  <div class="tb-center">
    <div class="tb-status-pill">
      <span class="tb-lbl">GPU</span>
      {#if sys && !sys.gpu_stale}
        <span class="mono live-num" style="font-weight:520">
          {sys.gpu_util != null ? `${Math.round(sys.gpu_util)}%` : '-'}
        </span>
        <canvas bind:this={sparkCanvas} style="width:44px;height:16px;display:block"></canvas>
        <span class="mono live-num" style="color:var(--fog)">
          {#if sys.gpu_glitch}
            -
          {:else if sys.gpu_mem_used_mb != null}
            {(sys.gpu_mem_used_mb / 1024).toFixed(0)} GB
          {:else}
            -
          {/if}
        </span>
        <span class="mono live-num" style="color:var(--fog)">
          {sys.gpu_temp_c != null ? `${Math.round(sys.gpu_temp_c)}°C` : ''}
        </span>
      {:else}
        <span class="mono" style="color:var(--real)">stale</span>
      {/if}

      <span class="tb-sep"></span>

      {#if topBatch}
        <span class="mono live-num" style="color:{activeCount > 0 ? 'var(--real)' : 'var(--fog)'}">
          {activeCount}/{topBatch.slots} active
        </span>
        {#if topBatch.paused}
          <span style="color:var(--real);font-size:11px">paused</span>
        {:else if topBatch.eta_at}
          <span class="mono" style="color:var(--fog);font-size:11.5px">ETA {formatCTShort(topBatch.eta_at)}</span>
        {/if}
      {:else}
        <span class="tb-lbl">idle</span>
      {/if}

      <!-- Smooth floating detail popover on hover -->
      {#if sys}
        <div class="tb-hover-card">
          <div style="display:flex;justify-content:space-between;align-items:center;margin-bottom:10px">
            <span style="font-weight:560;font-size:13px">Cthulhu Hardware</span>
            <span class="mono" style="font-size:11px;color:var(--fog)">
              load {formatNum(sys.load_1m, 2)} · {formatNum(sys.load_5m, 2)}
            </span>
          </div>
          <div style="display:grid;grid-template-columns:1fr 1fr;gap:8px;font-size:12px">
            <div>
              <div class="tb-lbl">GPU Power / Clock</div>
              <div class="mono" style="margin-top:2px">
                {sys.gpu_power_w != null ? `${Math.round(sys.gpu_power_w)} W` : '-'} · {sys.gpu_clock_mhz != null ? `${Math.round(sys.gpu_clock_mhz)} MHz` : '-'}
              </div>
            </div>
            <div>
              <div class="tb-lbl">VRAM</div>
              <div class="mono" style="margin-top:2px">
                {sys.gpu_mem_used_mb != null && sys.gpu_mem_total_mb != null
                  ? `${(sys.gpu_mem_used_mb / 1024).toFixed(1)} / ${(sys.gpu_mem_total_mb / 1024).toFixed(0)} GB`
                  : '-'}
              </div>
            </div>
            <div>
              <div class="tb-lbl">RAM ({Math.round(sys.cpu_pct)}% CPU)</div>
              <div class="mono" style="margin-top:2px">
                {sys.ram_used_gb.toFixed(0)} / {sys.ram_total_gb.toFixed(0)} GB
              </div>
            </div>
            <div>
              <div class="tb-lbl">Disk Free</div>
              <div class="mono" style="margin-top:2px;color:{sys.disk_free_gb < 20 ? 'var(--error)' : sys.disk_free_gb < 50 ? 'var(--real)' : 'var(--foam)'}">
                {sys.disk_free_gb.toFixed(0)} GB
              </div>
            </div>
          </div>
          {#if sys.cpu_cores.length > 0}
            <div style="margin-top:10px">
              <div class="tb-lbl">{sys.cpu_cores.length} Arm64 cores</div>
              <div class="core-grid">
                {#each sys.cpu_cores as pct, i}
                  <div class="core-bar-col" title={`core ${i}: ${Math.round(pct)}%`}>
                    <div class="core-bar-in" style="height:{Math.max(4, Math.min(100, pct))}%"></div>
                  </div>
                {/each}
              </div>
            </div>
          {/if}
        </div>
      {/if}
    </div>
  </div>

  <!-- Right: Events, Theme, Shortcuts, Clock, Live dot -->
  <div class="tb-right">
    <button
      class="icon-btn"
      onpointerdown={() => (store.eventsOpen = !store.eventsOpen)}
      title="Events (e)"
    >
      Events{#if unackCount > 0}&nbsp;<span class="mono" style="color:var(--error);font-weight:600">{unackCount}</span>{/if}
    </button>
    <button
      class="icon-btn"
      onpointerdown={() => store.toggleTheme()}
      title="Switch light / dark theme"
    >
      {store.theme === 'dark' ? 'Light' : 'Dark'}
    </button>
    <button
      class="icon-btn"
      onpointerdown={() => (store.helpOpen = !store.helpOpen)}
      title="Keyboard shortcuts (?)"
    >?</button>
    <span class="mono tb-clock" style="color:var(--fog);font-size:12px">{formatCTClock(nowSec)}</span>
    <span
      style="display:inline-flex;align-items:center;gap:5px"
      title={store.connState === 'ok' ? 'Connected live' : `Last update ${staleSec}s ago`}
    >
      <span
        class="conn-dot"
        class:conn-ok={store.connState === 'ok'}
        class:conn-amber={store.connState === 'amber'}
        class:conn-red={store.connState === 'red'}
      ></span>
    </span>
  </div>
</header>
