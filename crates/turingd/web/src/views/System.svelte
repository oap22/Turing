<script lang="ts">
  import { fetchSysHistory } from '../api';
  import {
    DARK_VARIANT_COLORS,
    formatCTShort,
    formatEta,
    formatNum,
    formatSigned,
    formatStep,
    variantColorMap,
  } from '../format';
  import Chart from '../parts/Chart.svelte';
  import { classifyRunCategory, store } from '../store.svelte';
  import type { SysColumnar } from '../types';

  type SpanOpt = { label: string; secs: number };
  const SPANS: SpanOpt[] = [
    { label: '15 min', secs: 900 },
    { label: '1 h', secs: 3600 },
    { label: '6 h', secs: 21600 },
    { label: '24 h', secs: 86400 },
    { label: '7 d', secs: 604800 },
  ];

  let spanSecs = $state(3600);
  let sysTab = $state<'live' | 'charts' | 'timeline'>('live');
  let history = $state<SysColumnar | null>(null);
  let hoveredRunId = $state<string | null>(null);

  async function loadSpan(secs: number) {
    const now = Date.now() / 1000;
    const data = await fetchSysHistory(now - secs, now);
    if (data && data.ts.length > 0) history = data;
    else history = store.sysRecent;
  }

  $effect(() => {
    const s = spanSecs;
    loadSpan(s);
    const id = window.setInterval(() => {
      if (!document.hidden && s <= 3600) loadSpan(s);
    }, 5000);
    return () => clearInterval(id);
  });

  let sys = $derived(store.sysCurrent);
  let topBatch = $derived(store.batches[0] ?? null);

  let activeSys = $derived.by(() => {
    const _v = store.sysVersion;
    if (spanSecs <= 900 && store.sysRecent.ts.length > (history?.ts.length ?? 0)) {
      return store.sysRecent;
    }
    return history ?? store.sysRecent;
  });

  let spanRange = $derived.by(() => {
    const ts = activeSys.ts;
    if (ts.length >= 2) return { from: ts[0], to: ts[ts.length - 1] };
    const now = Date.now() / 1000;
    return { from: now - spanSecs, to: now };
  });

  // Live active runs right now (for the Live Feed section!)
  let liveRunsNow = $derived.by(() => {
    return Object.values(store.runs)
      .filter((r) => !r.is_past_attempt && (classifyRunCategory(r).cat === 'running' || (classifyRunCategory(r).cat === 'danger' && r.pid != null)))
      .sort((a, b) => b.step - a.step);
  });

  let overlappingRuns = $derived.by(() => {
    const { from, to } = spanRange;
    const now = Date.now() / 1000;
    const runs = Object.values(store.runs).filter((r) => {
      if (r.is_past_attempt) return false;
      const st = r.trainer_started_at ?? r.started_at;
      if (!st) return false;
      const en = r.ended_at ?? r.train_ended_at ?? (r.state === 'training' ? now : st + 60);
      return en >= from && st <= to;
    });
    runs.sort((a, b) => (a.started_at ?? 0) - (b.started_at ?? 0));
    return runs;
  });

  let colorMap = $derived(
    variantColorMap(overlappingRuns.map((r) => r.variant), 'dark')
  );

  function maskGlitch(arr: (number | null)[], scale = 1): (number | null)[] {
    const g = activeSys.gpu_glitch;
    return arr.map((v, i) => (v == null || g[i] ? null : v * scale));
  }
</script>

<div class="sys-page fade-in">
  <!-- Clean Header + Segmented Tabs -->
  <div style="display:flex;align-items:center;justify-content:space-between;flex-wrap:wrap;gap:12px">
    <div style="display:flex;align-items:center;gap:14px;flex-wrap:wrap">
      <span style="font-size:20px;font-weight:560;letter-spacing:-0.02em">System</span>
      <nav class="seg-pill-group">
        <button class:active={sysTab === 'live'} onpointerdown={() => (sysTab = 'live')}>Live Feed</button>
        <button class:active={sysTab === 'charts'} onpointerdown={() => (sysTab = 'charts')}>Hardware Charts</button>
        <button class:active={sysTab === 'timeline'} onpointerdown={() => (sysTab = 'timeline')}>Run Timeline</button>
      </nav>
    </div>

    {#if sysTab !== 'live'}
      <div style="display:flex;align-items:center;gap:6px;flex-wrap:wrap">
        <div class="seg-pill-group">
          {#each SPANS as sp}
            <button class:active={spanSecs === sp.secs} onpointerdown={() => (spanSecs = sp.secs)}>
              {sp.label}
            </button>
          {/each}
        </div>
        <button class:active={store.chartSurface === 'paper'} onpointerdown={() => store.toggleSurface()}>
          {store.chartSurface === 'paper' ? 'Paper' : 'Dark'}
        </button>
      </div>
    {/if}
  </div>

  <!-- 1. LIVE RIGHT NOW TELEMETRY CARDS -->
  <section class="live-cards-grid">
    <div class="live-card">
      <span class="kpi-label">GPU (RTX Spark N1X)</span>
      <span class="mono live-num" style="font-size:22px;font-weight:560">
        {sys && !sys.gpu_stale && sys.gpu_util != null ? `${Math.round(sys.gpu_util)}%` : '-'}
      </span>
      <span class="mono" style="font-size:12px;color:var(--fog)">
        {#if sys && !sys.gpu_stale}
          {sys.gpu_glitch ? '-' : sys.gpu_mem_used_mb != null ? (sys.gpu_mem_used_mb / 1024).toFixed(1) : '-'} / {sys.gpu_mem_total_mb ? (sys.gpu_mem_total_mb / 1024).toFixed(0) : '32'} GB VRAM
          · {sys.gpu_power_w != null ? `${Math.round(sys.gpu_power_w)} W` : '-'}
          · {sys.gpu_temp_c != null ? `${Math.round(sys.gpu_temp_c)}°C` : '-'}
        {:else}
          GPU stale
        {/if}
      </span>
    </div>

    <div class="live-card">
      <span class="kpi-label">CPU (20-core Arm64)</span>
      <span class="mono live-num" style="font-size:22px;font-weight:560">
        {sys ? `${Math.round(sys.cpu_pct)}%` : '-'}
      </span>
      <span class="mono" style="font-size:12px;color:var(--fog)">
        load {sys ? `${formatNum(sys.load_1m, 2)} / ${formatNum(sys.load_5m, 2)} / ${formatNum(sys.load_15m, 2)}` : '-'}
      </span>
    </div>

    <div class="live-card">
      <span class="kpi-label">Memory & Swap</span>
      <span class="mono live-num" style="font-size:22px;font-weight:560">
        {sys ? `${sys.ram_used_gb.toFixed(1)} / ${sys.ram_total_gb.toFixed(0)} GB` : '-'}
      </span>
      <span class="mono" style="font-size:12px;color:var(--fog)">
        swap {sys ? `${sys.swap_used_gb.toFixed(1)} / ${sys.swap_total_gb.toFixed(0)} GB` : '-'}
      </span>
    </div>

    <div class="live-card">
      <span class="kpi-label">Disk & Active Queue</span>
      <span class="mono live-num" style="font-size:22px;font-weight:560;color:{sys && sys.disk_free_gb < 20 ? 'var(--error)' : sys && sys.disk_free_gb < 50 ? 'var(--real)' : 'var(--foam)'}">
        {sys ? `${sys.disk_free_gb.toFixed(0)} GB free` : '-'}
      </span>
      <span class="mono" style="font-size:12px;color:var(--fog)">
        {#if topBatch}
          {topBatch.running_count + topBatch.scoring_count}/{topBatch.slots} slots · {topBatch.done_count}/{topBatch.total_count} done
        {:else}
          idle
        {/if}
      </span>
    </div>
  </section>

  {#key sysTab}
    <div class="fade-in" style="display:flex;flex-direction:column;gap:18px">
      {#if sysTab === 'live'}
        <section class="live-feed-grid">
          <div class="feed-box" style="max-height:420px">
            <div class="section-bar">
              <span class="section-title">Running right now ({liveRunsNow.length})</span>
              <span style="font-size:11.5px;color:var(--fog)">Click a run to open</span>
            </div>
            <div class="feed-scroll">
              {#if liveRunsNow.length === 0}
                <div style="padding:16px 4px;color:var(--fog);font-size:12.5px">No trainers currently running.</div>
              {:else}
                <table class="cmp-table mono" style="font-size:12px">
                  <thead>
                    <tr>
                      <th>Run</th>
                      <th>Progress</th>
                      <th>Eval</th>
                      <th>FPS</th>
                      <th>ETA</th>
                    </tr>
                  </thead>
                  <tbody>
                    {#each liveRunsNow as r (r.id)}
                      {@const pct = r.total_steps > 0 ? Math.round((r.step / r.total_steps) * 100) : 0}
                      <tr
                        style="cursor:pointer"
                        onpointerdown={() => {
                          store.selectRun(r.id);
                          store.setView('runs');
                        }}
                      >
                        <td style="font-family:var(--font-sans)">
                          <span class="dot-sm" style="background:var(--real);margin-right:7px"></span>
                          {r.name}
                        </td>
                        <td>{formatStep(r.step)} ({pct}%)</td>
                        <td>{r.eval_score != null ? formatSigned(r.eval_score, 1) : '-'}</td>
                        <td>{r.fps_now != null ? formatNum(r.fps_now, 0) : '-'}</td>
                        <td style="color:var(--fog)">{formatEta(r.eta_secs)}</td>
                      </tr>
                    {/each}
                  </tbody>
                </table>
              {/if}
            </div>
          </div>

          <div class="feed-box" style="max-height:420px">
            <div class="section-bar">
              <span class="section-title">Live activity feed</span>
              <span class="mono" style="font-size:11px;color:var(--ok)">● live</span>
            </div>
            <div class="feed-scroll">
              {#if store.liveFeed.length === 0}
                <div style="padding:16px 4px;color:var(--fog);font-size:12.5px">
                  Waiting for live updates (evals, training ticks, clips, state changes)...
                </div>
              {:else}
                {#each store.liveFeed as item (item.id)}
                  <!-- svelte-ignore a11y_no_static_element_interactions -->
                  <div
                    style="padding:7px 4px;border-bottom:1px solid var(--rule);display:flex;gap:8px;align-items:baseline;cursor:{item.runId ? 'pointer' : 'default'}"
                    onpointerdown={() => {
                      if (item.runId && store.runs[item.runId]) {
                        store.selectRun(item.runId);
                        store.setView('runs');
                      }
                    }}
                  >
                    <span
                      class="dot-sm"
                      style="background:{item.sev === 'ok' ? 'var(--ok)' : item.sev === 'running' ? 'var(--real)' : item.sev === 'danger' ? 'var(--error)' : 'var(--live)'}"
                    ></span>
                    <span style="font-weight:500;font-size:12px;white-space:nowrap">{item.title}</span>
                    <span style="color:var(--fog);font-size:12px;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;flex:1">
                      {item.detail}
                    </span>
                    <span class="mono" style="font-size:11px;color:var(--fog);flex-shrink:0">
                      {formatCTShort(item.ts)}
                    </span>
                  </div>
                {/each}
              {/if}
            </div>
          </div>
        </section>

      {:else if sysTab === 'charts'}
        {#if activeSys.ts.length >= 2}
          <div class="charts-grid-2">
            <Chart
              chartId="sys_gpu_util"
              entityName="spark"
              metricName="gpu_util"
              title="GPU utilization (%)"
              xLabel="time (CT)"
              yLabel="%"
              xValues={activeSys.ts}
              xIsStep={false}
              heightClass="sys-h"
              series={[{ label: 'GPU %', color: '#6B9BF2', paperColor: '#1f5fbf', width: 1.8, values: maskGlitch(activeSys.gpu_util) }]}
              syncKey="sys-view"
            />
            <Chart
              chartId="sys_gpu_mem"
              entityName="spark"
              metricName="gpu_mem"
              title="GPU memory (GB)"
              xLabel="time (CT)"
              yLabel="GB"
              xValues={activeSys.ts}
              xIsStep={false}
              heightClass="sys-h"
              series={[{ label: 'VRAM GB', color: '#9B8AFB', paperColor: '#00b894', width: 1.8, values: maskGlitch(activeSys.gpu_mem_used_mb, 1 / 1024) }]}
              syncKey="sys-view"
            />
            <Chart
              chartId="sys_gpu_power"
              entityName="spark"
              metricName="gpu_power"
              title="GPU power (W)"
              xLabel="time (CT)"
              yLabel="W"
              xValues={activeSys.ts}
              xIsStep={false}
              heightClass="sys-h"
              series={[{ label: 'power W', color: '#E5A93B', paperColor: '#f47230', width: 1.8, values: maskGlitch(activeSys.gpu_power_w) }]}
              syncKey="sys-view"
            />
            <Chart
              chartId="sys_gpu_temp_clock"
              entityName="spark"
              metricName="gpu_temp_clock"
              title="GPU temperature (°C) & clock (MHz / 30)"
              xLabel="time (CT)"
              yLabel="°C"
              xValues={activeSys.ts}
              xIsStep={false}
              heightClass="sys-h"
              series={[
                { label: 'temp °C', color: '#E56B6F', paperColor: '#f47230', width: 1.8, values: activeSys.gpu_temp_c },
                { label: 'clock MHz/30', color: '#4CC38A', paperColor: '#008a17', width: 1.4, values: activeSys.gpu_clock_mhz.map((v) => (v == null ? null : v / 30)) },
              ]}
              syncKey="sys-view"
            />
            <Chart
              chartId="sys_cpu"
              entityName="spark"
              metricName="cpu_pct"
              title="CPU utilization (%)"
              xLabel="time (CT)"
              yLabel="%"
              xValues={activeSys.ts}
              xIsStep={false}
              heightClass="sys-h"
              series={[{ label: 'CPU %', color: '#6B9BF2', paperColor: '#1f5fbf', width: 1.8, values: activeSys.cpu_pct }]}
              syncKey="sys-view"
            />
            <Chart
              chartId="sys_ram_disk"
              entityName="spark"
              metricName="ram_swap_disk"
              title="RAM & swap (GB)"
              xLabel="time (CT)"
              yLabel="GB"
              xValues={activeSys.ts}
              xIsStep={false}
              heightClass="sys-h"
              series={[
                { label: 'RAM GB', color: '#9B8AFB', paperColor: '#1f5fbf', width: 1.8, values: activeSys.ram_used_gb },
                ...(activeSys.swap_used_gb
                  ? [{ label: 'swap GB', color: '#E5A93B', paperColor: '#f47230', width: 1.4, values: activeSys.swap_used_gb }]
                  : []),
              ]}
              syncKey="sys-view"
            />
          </div>
        {:else}
          <div class="card" style="color:var(--fog)">Collecting system samples...</div>
        {/if}

      {:else}
        <section class="card">
          <div style="display:flex;justify-content:space-between;align-items:center;margin-bottom:12px">
            <span class="section-title">Runs alive during this span ({overlappingRuns.length})</span>
            <span class="mono" style="font-size:11.5px;color:var(--fog)">
              {formatCTShort(spanRange.from)} → {formatCTShort(spanRange.to)}
            </span>
          </div>
          {#if overlappingRuns.length === 0}
            <div style="color:var(--fog);font-size:12.5px">No runs active in this time window.</div>
          {:else}
            {@const spanDur = Math.max(1, spanRange.to - spanRange.from)}
            {@const now = Date.now() / 1000}
            <div style="display:flex;flex-direction:column;gap:7px">
              {#each overlappingRuns as r (r.id)}
                {@const st = r.trainer_started_at ?? r.started_at ?? spanRange.from}
                {@const en = r.ended_at ?? r.train_ended_at ?? (r.state === 'training' ? now : st + 60)}
                {@const leftPct = Math.max(0, Math.min(100, ((st - spanRange.from) / spanDur) * 100))}
                {@const rightPct = Math.max(leftPct + 0.5, Math.min(100, ((en - spanRange.from) / spanDur) * 100))}
                {@const col = colorMap.get(r.variant) ?? DARK_VARIANT_COLORS[0]}
                <!-- svelte-ignore a11y_no_static_element_interactions -->
                <div
                  style="display:grid;grid-template-columns:200px 1fr;align-items:center;gap:12px;height:26px;padding:0 8px;border-radius:8px;cursor:pointer;background:{hoveredRunId === r.id ? 'var(--hover-bg)' : 'transparent'}"
                  onpointerenter={() => (hoveredRunId = r.id)}
                  onpointerleave={() => (hoveredRunId = null)}
                  onpointerdown={() => {
                    store.selectRun(r.id);
                    store.setView('runs');
                  }}
                >
                  <span class="mono" style="font-size:11.5px;overflow:hidden;text-overflow:ellipsis;white-space:nowrap">
                    {r.name} <span style="color:var(--fog)">({formatStep(r.step)})</span>
                  </span>
                  <div style="position:relative;height:8px;background:var(--pill-bg);border-radius:99px;overflow:hidden">
                    <div
                      style="position:absolute;left:{leftPct}%;width:{rightPct - leftPct}%;height:100%;border-radius:99px;background:{col};opacity:{hoveredRunId === r.id ? 1 : 0.82}"
                    ></div>
                  </div>
                </div>
              {/each}
            </div>
          {/if}
        </section>
      {/if}
    </div>
  {/key}
</div>
