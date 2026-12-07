<script lang="ts">
  import { fetchRunConfig, fetchRunProc, fetchSysHistory } from '../api';
  import {
    copyText,
    formatCTShort,
    formatDuration,
    formatEta,
    formatNum,
    formatSigned,
    formatStep,
    RANDOM_BASELINES,
  } from '../format';
  import { smoothSeries } from '../math';
  import { classifyRunCategory, store } from '../store.svelte';
  import type { ProcSample, RunConfigPayload, RunSummary, SysColumnar } from '../types';
  import Chart, { type ChartSeriesInput } from './Chart.svelte';
  import Clips from './Clips.svelte';
  import StepSlider from './StepSlider.svelte';
  import type { Component } from 'svelte';

  let LogViewComp = $state<Component<{ runId: string }> | null>(null);
  $effect(() => {
    if (store.detailTab === 'logs' && !LogViewComp) {
      import('./LogView.svelte').then((m) => (LogViewComp = m.default));
    }
  });

  interface Props {
    run: RunSummary;
  }

  let { run }: Props = $props();

  let metricSearch = $state('');
  let selectedExtraKey = $state<string | null>(null);
  let allMetricsOpen = $state(false);
  let runSys = $state<SysColumnar | null>(null);
  let runProcs = $state<ProcSample[]>([]);
  let runCfg = $state<RunConfigPayload | null>(null);
  let copiedMsg = $state<string | null>(null);

  function doCopy(label: string, text: string) {
    copyText(text);
    copiedMsg = label;
    window.setTimeout(() => {
      if (copiedMsg === label) copiedMsg = null;
    }, 1500);
  }

  $effect(() => {
    if (store.detailTab !== 'machine') return;
    const rid = run.id;
    const start = run.trainer_started_at ?? run.started_at;
    const end = run.train_ended_at ?? run.ended_at ?? Date.now() / 1000;
    let cancelled = false;
    runSys = null;
    runProcs = [];
    runCfg = null;
    if (start && end > start + 2) {
      fetchSysHistory(start, end).then((d) => {
        if (!cancelled && d && d.ts.length > 1) runSys = d;
      });
      fetchRunProc(rid, start, end).then((p) => {
        if (!cancelled) runProcs = p;
      });
    }
    fetchRunConfig(rid).then((c) => {
      if (!cancelled) runCfg = c;
    });
    return () => {
      cancelled = true;
    };
  });

  let decoded = $derived(store.activeSeries);
  let catInfo = $derived(classifyRunCategory(run));
  let statusColor = $derived(
    catInfo.cat === 'done'
      ? 'var(--ok)'
      : catInfo.cat === 'running'
        ? 'var(--real)'
        : catInfo.cat === 'danger'
          ? 'var(--error)'
          : 'var(--fog)'
  );

  let xArr = $derived.by(() => {
    if (!decoded) return new Float64Array(0);
    return store.xMode === 'step' ? decoded.steps : decoded.times;
  });

  let xLabel = $derived(
    store.xMode === 'step'
      ? 'env steps'
      : decoded?.times_estimated
        ? 'wall time (CT, estimated)'
        : 'wall time (CT)'
  );

  function col(key: string): Float64Array {
    if (!decoded || !decoded.series[key]) return new Float64Array(0);
    return store.smooth > 0 ? smoothSeries(decoded.series[key], store.smooth) : decoded.series[key];
  }

  let baseline = $derived.by(() => {
    const t = run.task;
    if (!t || RANDOM_BASELINES[t] === undefined) return null;
    const v = RANDOM_BASELINES[t];
    return { value: v, label: `random ${formatSigned(v, 1)}` };
  });

  let pct = $derived(
    run.state.startsWith('done')
      ? 100
      : run.total_steps > 0
        ? Math.min(100, Math.round((run.step / run.total_steps) * 100))
        : 0
  );
  let elapsed = $derived(
    run.total_seconds ??
      run.train_seconds ??
      (run.started_at ? Math.max(0, Date.now() / 1000 - run.started_at) : null)
  );
  let pinned = $derived(store.pinnedIds.includes(run.id));
  let procNow = $derived(store.procLatest[run.id] ?? runProcs[runProcs.length - 1] ?? null);

  let chartRewindSteps = $derived.by(() => {
    if (decoded && decoded.clips.length > 0) {
      const s = new Set<number>();
      for (const c of decoded.clips) s.add(c.step);
      return Array.from(s).sort((a, b) => a - b);
    }
    if (decoded && decoded.n > 0) {
      return Array.from(decoded.steps);
    }
    return [];
  });

  let chartSliderIdx = $derived.by(() => {
    if (chartRewindSteps.length === 0) return 0;
    if (store.clipLive || store.clipSliderStep == null) return chartRewindSteps.length - 1;
    let best = 0;
    for (let i = 0; i < chartRewindSteps.length; i++) {
      if (chartRewindSteps[i] <= store.clipSliderStep) best = i;
    }
    return best;
  });

  let activeRewindStep = $derived(
    store.clipLive ? null : (store.clipSliderStep ?? null)
  );

  // Calm, neutral-friendly chart series colours (paperColor uses exact Matplotlib house palette!)
  let evalSeries = $derived.by((): ChartSeriesInput[] => {
    const out: ChartSeriesInput[] = [];
    if (decoded?.series['episode/score']) {
      out.push({
        label: 'train game',
        color: '#E5A93B',
        paperColor: '#8a8a8a',
        width: 1.2,
        alpha: 0.22,
        values: col('episode/score'),
      });
    }
    if (decoded?.series['episode/eval_score']) {
      out.push({
        label: 'eval score',
        color: '#6B9BF2',
        paperColor: '#1f5fbf',
        width: 2.3,
        values: col('episode/eval_score'),
      });
    }
    return out;
  });

  let winRateSeries = $derived.by((): ChartSeriesInput[] => {
    const out: ChartSeriesInput[] = [];
    if (decoded?.series['episode/win_rate']) {
      out.push({ label: 'train win', color: '#8C919E', paperColor: '#8a8a8a', width: 1.2, alpha: 0.35, values: col('episode/win_rate') });
    }
    if (decoded?.series['episode/eval_win_rate']) {
      out.push({ label: 'eval win', color: '#4CC38A', paperColor: '#00b894', width: 2.3, values: col('episode/eval_win_rate') });
    }
    return out;
  });

  let totalLossSeries = $derived.by((): ChartSeriesInput[] => {
    if (!decoded?.series['train/opt/loss']) return [];
    return [{ label: 'total loss', color: '#9B8AFB', paperColor: '#1f5fbf', width: 2.3, values: col('train/opt/loss') }];
  });

  let wmSeries = $derived.by((): ChartSeriesInput[] => {
    const out: ChartSeriesInput[] = [];
    if (decoded?.series['train/loss/dyn']) out.push({ label: 'dyn', color: '#6B9BF2', paperColor: '#1f5fbf', width: 2.0, values: col('train/loss/dyn') });
    if (decoded?.series['train/loss/rep']) out.push({ label: 'rep', color: '#4CC38A', paperColor: '#00b894', width: 1.8, dashed: true, values: col('train/loss/rep') });
    if (decoded?.series['train/loss/image']) out.push({ label: 'image', color: '#E5A93B', paperColor: '#f47230', width: 2.0, values: col('train/loss/image') });
    return out;
  });

  let acSeries = $derived.by((): ChartSeriesInput[] => {
    const out: ChartSeriesInput[] = [];
    if (decoded?.series['train/loss/policy']) out.push({ label: 'policy', color: '#6B9BF2', paperColor: '#1f5fbf', width: 2.0, values: col('train/loss/policy') });
    if (decoded?.series['train/loss/value']) out.push({ label: 'value', color: '#E5A93B', paperColor: '#f47230', width: 2.0, values: col('train/loss/value') });
    if (decoded?.series['train/action_entropy']) out.push({ label: 'entropy', color: '#4CC38A', paperColor: '#00b894', width: 2.0, values: col('train/action_entropy') });
    return out;
  });

  let fpsSeries = $derived.by((): ChartSeriesInput[] => {
    if (!decoded?.series['fps/fps']) return [];
    return [{ label: 'fps', color: '#6B9BF2', paperColor: '#1f5fbf', width: 2.0, values: col('fps/fps') }];
  });

  let groupedExtraKeys = $derived.by(() => {
    if (!decoded) return [];
    const q = metricSearch.trim().toLowerCase();
    const groups = new Map<string, string[]>();
    for (const k of Object.keys(decoded.series).sort()) {
      if (q && !k.toLowerCase().includes(q)) continue;
      const prefix = k.includes('/') ? k.split('/').slice(0, 2).join('/') : 'other';
      let arr = groups.get(prefix);
      if (!arr) { arr = []; groups.set(prefix, arr); }
      arr.push(k);
    }
    return Array.from(groups.entries());
  });
</script>

<main class="pane-right">
  <!-- Calm, Airy Run Header -->
  <header class="detail-hdr">
    <div class="detail-title-row">
      <span class="detail-run-name">{run.name}</span>
      <span class="state-pill mono" style="color:{statusColor}">
        <span class="dot-sm" style="background:{statusColor}"></span>
        {run.state}{#if run.state === 'failed' && run.exit_train != null} ({run.exit_train}){/if}
      </span>

      <div style="margin-left:auto;display:flex;gap:8px;flex-wrap:wrap">
        <button class:active={pinned} onpointerdown={() => store.togglePin(run.id)} title="Pin for Compare (x)">
          {pinned ? '★ Pinned' : '☆ Compare'}
        </button>
        {#if run.logdir}
          <button onpointerdown={() => run.logdir && doCopy('logdir', run.logdir)}>
            {copiedMsg === 'logdir' ? 'Copied' : 'Copy path'}
          </button>
        {/if}
        {#if run.tmux_session}
          <button onpointerdown={() => run.tmux_session && doCopy('tmux', `tmux attach -t ${run.tmux_session}`)}>
            {copiedMsg === 'tmux' ? 'Copied' : 'Copy tmux'}
          </button>
        {/if}
      </div>
    </div>

    <div class="detail-subtitle">
      <span>{run.variant}</span>
      <span>·</span>
      <span>seed <span class="mono">{run.seed ?? '-'}</span></span>
      {#if run.issue}<span>·</span><span>{run.issue}</span>{/if}
      {#if run.started_at}<span>·</span><span class="mono">started {formatCTShort(run.started_at)}</span>{/if}
      {#each run.health as h}
        <span
          class="mono"
          style="font-size:11px;padding:1px 8px;border-radius:999px;background:{h.sev === 'red' ? 'rgba(229,107,111,0.14)' : 'rgba(229,169,59,0.14)'};color:{h.sev === 'red' ? 'var(--error)' : 'var(--real)'}"
        >
          {h.msg}{#if h.count != null} ({h.count}){/if}
        </span>
      {/each}
    </div>
  </header>

  <!-- Clean 6-Tab Pill Bar -->
  <div class="detail-tabs-wrap">
    <nav class="seg-pill-group">
      <button class:active={store.detailTab === 'overview'} onpointerdown={() => (store.detailTab = 'overview')}>
        Overview
      </button>
      <button class:active={store.detailTab === 'metrics'} onpointerdown={() => (store.detailTab = 'metrics')}>
        Metrics
      </button>
      <button class:active={store.detailTab === 'losses'} onpointerdown={() => (store.detailTab = 'losses')}>
        Losses
      </button>
      <button class:active={store.detailTab === 'clips'} onpointerdown={() => (store.detailTab = 'clips')}>
        Clips
      </button>
      <button class:active={store.detailTab === 'logs'} onpointerdown={() => (store.detailTab = 'logs')}>
        Logs
      </button>
      <button class:active={store.detailTab === 'machine'} onpointerdown={() => (store.detailTab = 'machine')}>
        System & Config
      </button>
    </nav>

    {#if store.detailTab === 'overview' || store.detailTab === 'metrics' || store.detailTab === 'losses'}
      <div style="display:flex;gap:6px;align-items:center">
        <button style="font-size:11.5px;padding:4px 9px" onpointerdown={() => store.toggleXAxis()}>
          X: {store.xMode === 'step' ? 'Steps' : 'Time CT'}
        </button>
        <button style="font-size:11.5px;padding:4px 9px" onpointerdown={() => store.cycleSmooth()}>
          Smooth: {store.smooth === 0 ? 'Off' : store.smooth}
        </button>
        <button style="font-size:11.5px;padding:4px 9px" class:active={store.logY} onpointerdown={() => store.toggleLogY()}>
          Log Y
        </button>
        <button
          style="font-size:11.5px;padding:4px 9px"
          class:active={store.chartSurface === 'paper'}
          onpointerdown={() => store.toggleSurface()}
        >{store.chartSurface === 'paper' ? 'Paper' : 'Dark'}</button>
      </div>
    {/if}
  </div>

  <!-- Smoothly Animated Tab Content -->
  <div class="detail-body">
    {#key `${run.id}:${store.detailTab}`}
      <div class="fade-in" style="display:flex;flex-direction:column;gap:20px;flex:1;min-height:0">
        {#if store.detailTab === 'overview'}
          <!-- 4 Clean KPI Cards -->
          <div class="kpi-cards">
            <div class="kpi-card">
              <span class="kpi-label">Progress</span>
              <span class="kpi-val mono">{pct}%</span>
              <span class="kpi-sub mono">{formatStep(run.step)} / {formatStep(run.total_steps)} steps</span>
              <div class="prog-track">
                <div class="prog-fill" style="width:{pct}%;background:{statusColor}"></div>
              </div>
            </div>
            <div class="kpi-card">
              <span class="kpi-label">Eval Score</span>
              <span class="kpi-val mono">
                {run.eval_score != null ? formatSigned(run.eval_score, 1) : '-'}
              </span>
              <span class="kpi-sub mono">
                {run.eval_best != null ? `Best ${formatSigned(run.eval_best, 1)}` : 'Waiting for eval'}
              </span>
            </div>
            <div class="kpi-card">
              <span class="kpi-label">Throughput</span>
              <span class="kpi-val mono live-num">
                {run.fps_now != null ? `${formatNum(run.fps_now, 0)}` : run.fps_avg != null ? `${formatNum(run.fps_avg, 0)}` : '-'}
                <span style="font-size:12px;color:var(--fog);font-weight:400"> fps</span>
              </span>
              <span class="kpi-sub mono">
                {run.fps_avg != null ? `Median ${formatNum(run.fps_avg, 0)} fps` : 'Env frames / sec'}
              </span>
            </div>
            <div class="kpi-card">
              <span class="kpi-label">{catInfo.cat === 'running' ? 'Elapsed & ETA' : 'Total Duration'}</span>
              <span class="kpi-val mono live-num">{formatDuration(elapsed)}</span>
              <span class="kpi-sub mono">
                {#if catInfo.cat === 'running' && run.eta_secs != null}
                  ETA {formatEta(run.eta_secs)}
                {:else if run.ended_at}
                  Finished {formatCTShort(run.ended_at)}
                {:else}
                  {run.state}
                {/if}
              </span>
            </div>
          </div>

          <Clips {run} clips={decoded?.clips ?? []} showAllTabs={false} />

          {#if decoded && decoded.n > 0}
            <Chart
              chartId="eval_score"
              entityName={run.name}
              metricName="episode-eval_score"
              title="Eval score"
              {xLabel}
              yLabel="eval score"
              xValues={xArr}
              stepValues={decoded.steps}
              timesForCsv={decoded.times}
              xIsStep={store.xMode === 'step'}
              logY={store.logY}
              series={evalSeries}
              {baseline}
              rewindStep={activeRewindStep}
              syncKey="run-overview"
              heightClass="tall"
            />
          {/if}

        {:else if store.detailTab === 'metrics'}
          {#if chartRewindSteps.length > 1}
            <StepSlider
              steps={chartRewindSteps}
              selectedIdx={chartSliderIdx}
              isLive={store.clipLive}
              onSelect={(idx, live) => {
                store.clipLive = live;
                store.clipSliderStep = live ? null : (chartRewindSteps[idx] ?? null);
              }}
              label="Rewind time"
            />
          {/if}

          {#if decoded && decoded.n > 0}
            <Chart
              chartId="eval_score"
              entityName={run.name}
              metricName="episode-eval_score"
              title="Eval score"
              {xLabel}
              yLabel="eval score"
              xValues={xArr}
              stepValues={decoded.steps}
              timesForCsv={decoded.times}
              xIsStep={store.xMode === 'step'}
              logY={store.logY}
              series={evalSeries}
              {baseline}
              rewindStep={activeRewindStep}
              syncKey="run-metrics"
              heightClass="tall"
            />
            <div class="charts-grid-2">
              <Chart
                chartId="win_rate"
                entityName={run.name}
                metricName="episode-eval_win_rate"
                title="Win rate"
                {xLabel}
                yLabel="win rate"
                xValues={xArr}
                stepValues={decoded.steps}
                timesForCsv={decoded.times}
                xIsStep={store.xMode === 'step'}
                logY={false}
                series={winRateSeries}
                rewindStep={activeRewindStep}
                syncKey="run-metrics"
              />
              <Chart
                chartId="fps"
                entityName={run.name}
                metricName="fps-fps"
                title="Throughput (fps)"
                {xLabel}
                yLabel="env frames/s"
                xValues={xArr}
                stepValues={decoded.steps}
                timesForCsv={decoded.times}
                xIsStep={store.xMode === 'step'}
                logY={false}
                series={fpsSeries}
                rewindStep={activeRewindStep}
                syncKey="run-metrics"
              />
            </div>
          {:else}
            <div class="card" style="color:var(--fog)">No metrics logged yet for this run.</div>
          {/if}

        {:else if store.detailTab === 'losses'}
          {#if chartRewindSteps.length > 1}
            <StepSlider
              steps={chartRewindSteps}
              selectedIdx={chartSliderIdx}
              isLive={store.clipLive}
              onSelect={(idx, live) => {
                store.clipLive = live;
                store.clipSliderStep = live ? null : (chartRewindSteps[idx] ?? null);
              }}
              label="Rewind time"
            />
          {/if}

          {#if decoded && decoded.n > 0}
            <div class="charts-grid-2">
              <Chart
                chartId="total_loss"
                entityName={run.name}
                metricName="train-opt-loss"
                title="Total loss"
                {xLabel}
                yLabel="loss"
                xValues={xArr}
                stepValues={decoded.steps}
                timesForCsv={decoded.times}
                xIsStep={store.xMode === 'step'}
                logY={store.logY}
                series={totalLossSeries}
                rewindStep={activeRewindStep}
                syncKey="run-losses"
              />
              <Chart
                chartId="world_model"
                entityName={run.name}
                metricName="train-loss-world_model"
                title="World model losses"
                {xLabel}
                yLabel="loss"
                xValues={xArr}
                stepValues={decoded.steps}
                timesForCsv={decoded.times}
                xIsStep={store.xMode === 'step'}
                logY={store.logY}
                series={wmSeries}
                rewindStep={activeRewindStep}
                syncKey="run-losses"
              />
              <Chart
                chartId="actor_critic"
                entityName={run.name}
                metricName="train-actor_critic"
                title="Actor-critic"
                {xLabel}
                yLabel="value"
                xValues={xArr}
                stepValues={decoded.steps}
                timesForCsv={decoded.times}
                xIsStep={store.xMode === 'step'}
                logY={store.logY}
                series={acSeries}
                rewindStep={activeRewindStep}
                syncKey="run-losses"
              />
            </div>

            <div class="card">
              <div style="display:flex;align-items:center;justify-content:space-between;gap:8px">
                <span class="section-title">All logged metrics ({Object.keys(decoded.series).length})</span>
                <button onpointerdown={() => (allMetricsOpen = !allMetricsOpen)}>
                  {allMetricsOpen ? 'Hide' : 'Browse keys'}
                </button>
              </div>
              {#if allMetricsOpen}
                <div style="margin-top:12px">
                  <input
                    type="search"
                    placeholder="Filter metric keys..."
                    style="width:280px;margin-bottom:12px"
                    value={metricSearch}
                    oninput={(e) => (metricSearch = (e.target as HTMLInputElement).value)}
                  />
                  <div style="display:flex;flex-wrap:wrap;gap:16px;max-height:210px;overflow-y:auto">
                    {#each groupedExtraKeys as [prefix, keys]}
                      <div style="min-width:200px">
                        <div style="font-size:11px;color:var(--fog);margin-bottom:4px">{prefix}</div>
                        <div style="display:flex;flex-direction:column;gap:2px">
                          {#each keys as k}
                            <button
                              class:active={selectedExtraKey === k}
                              style="text-align:left;border:none;padding:3px 7px;font-size:11.5px"
                              class="mono"
                              onpointerdown={() => (selectedExtraKey = k)}
                            >{k}</button>
                          {/each}
                        </div>
                      </div>
                    {/each}
                  </div>
                  {#if selectedExtraKey && decoded.series[selectedExtraKey]}
                    <div style="margin-top:14px">
                      <Chart
                        chartId={`extra_${selectedExtraKey}`}
                        entityName={run.name}
                        metricName={selectedExtraKey}
                        title={selectedExtraKey}
                        {xLabel}
                        yLabel={selectedExtraKey}
                        xValues={xArr}
                        stepValues={decoded.steps}
                        timesForCsv={decoded.times}
                        xIsStep={store.xMode === 'step'}
                        logY={store.logY}
                        series={[{ label: selectedExtraKey, color: '#6B9BF2', paperColor: '#1f5fbf', width: 2.2, values: col(selectedExtraKey) }]}
                        rewindStep={activeRewindStep}
                      />
                    </div>
                  {/if}
                </div>
              {/if}
            </div>
          {:else}
            <div class="card" style="color:var(--fog)">No training losses logged yet.</div>
          {/if}

        {:else if store.detailTab === 'clips'}
          <Clips {run} clips={decoded?.clips ?? []} showAllTabs={true} />

        {:else if store.detailTab === 'logs'}
          {#if LogViewComp}<LogViewComp runId={run.id} />{/if}

        {:else if store.detailTab === 'machine'}
          <div class="card">
            <div style="display:flex;justify-content:space-between;align-items:center;margin-bottom:14px;flex-wrap:wrap;gap:8px">
              <span class="section-title">Machine & Process during this run</span>
              <span class="mono" style="font-size:12px;color:var(--fog)">
                {#if procNow}
                  PID {procNow.pid} · CPU {formatNum(procNow.cpu_pct, 0)}% · RAM {(procNow.rss_anon_mb / 1024).toFixed(2)} GB · {procNow.threads} threads
                {:else if run.gpu_agg}
                  GPU mean {formatNum(run.gpu_agg.util_mean, 0)}% · shared ~{formatNum(run.gpu_agg.avg_sharing ?? 1, 1)} runs · {formatNum(run.gpu_agg.power_mean_w, 0)} W{#if run.gpu_agg.energy_wh != null} · ~{formatNum(run.gpu_agg.energy_wh, 1)} Wh{/if}
                {:else}
                  No daemon samples recorded for this run's window
                {/if}
              </span>
            </div>

            {#if runSys && runSys.ts.length > 1}
              <div class="charts-grid-2">
                <Chart
                  chartId="run_gpu_util"
                  entityName={run.name}
                  metricName="sys-gpu_util"
                  title="GPU utilization (%)"
                  xLabel="time (CT)"
                  yLabel="%"
                  xValues={runSys.ts}
                  xIsStep={false}
                  heightClass="sys-h"
                  series={[{ label: 'GPU %', color: '#6B9BF2', paperColor: '#1f5fbf', width: 1.8, values: runSys.gpu_util.map((v, i) => runSys!.gpu_glitch[i] ? null : v) }]}
                  syncKey="run-sys"
                />
                <Chart
                  chartId="run_gpu_mem"
                  entityName={run.name}
                  metricName="sys-gpu_mem"
                  title="GPU memory (GB)"
                  xLabel="time (CT)"
                  yLabel="GB"
                  xValues={runSys.ts}
                  xIsStep={false}
                  heightClass="sys-h"
                  series={[{ label: 'VRAM GB', color: '#9B8AFB', paperColor: '#00b894', width: 1.8, values: runSys.gpu_mem_used_mb.map((v, i) => (v == null || runSys!.gpu_glitch[i]) ? null : v / 1024) }]}
                  syncKey="run-sys"
                />
              </div>
            {/if}
          </div>

          <div class="card">
            <div style="display:flex;justify-content:space-between;align-items:center;margin-bottom:12px;flex-wrap:wrap;gap:8px">
              <span class="section-title">Hydra overrides & metadata</span>
              <div style="display:flex;gap:8px">
                {#if run.logdir}
                  <button onpointerdown={() => run.logdir && doCopy('tb', `tensorboard --logdir ${run.logdir}`)}>
                    {copiedMsg === 'tb' ? 'Copied' : 'TensorBoard cmd'}
                  </button>
                {/if}
                <button onpointerdown={() => (store.configOpen = true)}>Full config & diff</button>
              </div>
            </div>
            <div class="mono" style="font-size:12px;color:var(--fog);margin-bottom:12px">
              commit {run.code_sha ?? '-'} · attempt {run.attempt} · {run.logdir ?? '-'}
            </div>
            {#if runCfg && runCfg.overrides.length > 0}
              <div class="mono" style="background:var(--log-bg);border:1px solid var(--rule);border-radius:10px;padding:12px 14px;font-size:12px;line-height:1.6">
                {#each runCfg.overrides as ov}
                  <div>{ov}</div>
                {/each}
              </div>
            {:else}
              <div style="color:var(--fog);font-size:12.5px">No overrides file found.</div>
            {/if}
          </div>
        {/if}
      </div>
    {/key}
  </div>
</main>
