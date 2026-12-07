<script lang="ts">
  import { clipUrl, fetchRunSeries, workerCall } from '../api';
  import type { ExportBand } from '../chartExport';
  import {
    DARK_VARIANT_COLORS,
    formatSigned,
    formatStep,
    PAPER_VARIANT_COLORS,
    RANDOM_BASELINES,
    stripSeedFromName,
  } from '../format';
  import {
    computeVariantBands,
    smoothSeries,
    type CompareSeedInput,
    type VariantBandGroup,
  } from '../math';
  import Chart, { type ChartSeriesInput } from '../parts/Chart.svelte';
  import StepSlider from '../parts/StepSlider.svelte';
  import { store } from '../store.svelte';
  import type { ClipMeta, DecodedRunSeries, RunSummary } from '../types';

  let seriesMap = $state<Record<string, DecodedRunSeries>>({});
  let selectedMetric = $state<string>('episode/eval_score');
  let cmpTab = $state<'curves' | 'clips'>('curves');
  let clipTag = $state<'open_loop' | 'eval_video'>('open_loop');
  let sharedSliderIdx = $state(0);
  let sharedLive = $state(true);
  let bandGroups = $state<VariantBandGroup[]>([]);

  const METRIC_OPTS = [
    { key: 'episode/eval_score', title: 'eval score', yLabel: 'eval score (mean over eval episodes)', bucket: 0 },
    { key: 'episode/eval_win_rate', title: 'eval win rate', yLabel: 'win rate', bucket: 0 },
    { key: 'train/opt/loss', title: 'total loss', yLabel: 'total loss', bucket: 5000 },
    { key: 'train/loss/image', title: 'image loss', yLabel: 'image loss', bucket: 5000 },
    { key: 'train/loss/dyn', title: 'dynamics KL loss', yLabel: 'KL loss', bucket: 5000 },
    { key: 'fps/fps', title: 'throughput (fps)', yLabel: 'env frames/s', bucket: 5000 },
  ];

  // If nothing is pinned, default to showing the top batch's non-canary runs
  let activeRunIds = $derived.by(() => {
    if (store.pinnedIds.length > 0) return store.pinnedIds.filter((id) => Boolean(store.runs[id]));
    const topBatch = store.batches[0];
    if (!topBatch) return [];
    return Object.values(store.runs)
      .filter((r) => r.batch_id === topBatch.id && !r.is_past_attempt && !r.canary)
      .map((r) => r.id);
  });

  let activeRuns = $derived(activeRunIds.map((id) => store.runs[id]).filter(Boolean) as RunSummary[]);

  // Fetch binary series for every active run in parallel
  $effect(() => {
    const ids = activeRunIds;
    let cancelled = false;
    Promise.all(ids.map((id) => fetchRunSeries(id).then((d) => [id, d] as const))).then((pairs) => {
      if (cancelled) return;
      const next: Record<string, DecodedRunSeries> = {};
      for (const [id, d] of pairs) {
        if (d) next[id] = d;
      }
      seriesMap = next;
    });
    return () => {
      cancelled = true;
    };
  });

  let metricSpec = $derived(METRIC_OPTS.find((m) => m.key === selectedMetric) ?? METRIC_OPTS[0]);

  // Compute variant bands in Web Worker (off main thread, Rule 13)
  $effect(() => {
    const runs = activeRuns;
    const smap = seriesMap;
    const mSpec = metricSpec;
    const grpMode = store.compareGroupBy;
    const sm = store.smooth;
    const _v = store.seriesVersion;

    const inputs: CompareSeedInput[] = [];
    for (const r of runs) {
      const d = smap[r.id];
      if (!d || !d.series[mSpec.key]) continue;
      const vals = sm > 0 ? smoothSeries(d.series[mSpec.key], sm) : d.series[mSpec.key];
      inputs.push({
        runId: r.id,
        runName: r.name,
        group: grpMode === 'variant' ? r.variant : stripSeedFromName(r.name),
        steps: d.steps,
        values: vals,
      });
    }

    let cancelled = false;
    workerCall<VariantBandGroup[]>('bands', { inputs, bucketSize: mSpec.bucket })
      .then((res) => {
        if (!cancelled) bandGroups = res;
      })
      .catch(() => {
        if (!cancelled) bandGroups = computeVariantBands(inputs, mSpec.bucket);
      });
    return () => {
      cancelled = true;
    };
  });

  // Build aligned uPlot series + bands from `bandGroups`
  let chartData = $derived.by(() => {
    const stepSet = new Set<number>();
    for (const g of bandGroups) {
      for (const s of g.seeds) for (const x of s.steps) stepSet.add(x);
      for (const x of g.meanSteps) stepSet.add(x);
    }
    const xs = Array.from(stepSet).sort((a, b) => a - b);
    const stepToIdx = new Map<number, number>();
    xs.forEach((x, i) => stepToIdx.set(x, i));

    const series: ChartSeriesInput[] = [];
    const bands: ExportBand[] = [];
    const capped = bandGroups.slice(0, 6);

    capped.forEach((g, gIdx) => {
      const darkCol = DARK_VARIANT_COLORS[gIdx % DARK_VARIANT_COLORS.length];
      const paperCol = PAPER_VARIANT_COLORS[gIdx % PAPER_VARIANT_COLORS.length];
      const activeCol = store.chartSurface === 'paper' ? paperCol : darkCol;

      if (store.showBand && g.bandSteps.length >= 2) {
        bands.push({
          color: activeCol,
          xs: g.bandSteps,
          lo: g.bandMin,
          hi: g.bandMax,
        });
      }

      // Thin seed lines (1.5 px at 40% opacity)
      for (const sc of g.seeds) {
        const col = new Array<number | null>(xs.length).fill(null);
        for (let i = 0; i < sc.steps.length; i++) {
          const idx = stepToIdx.get(sc.steps[i]);
          if (idx !== undefined) col[idx] = sc.values[i];
        }
        series.push({
          label: sc.runName,
          color: darkCol,
          paperColor: paperCol,
          width: 1.5,
          alpha: 0.4,
          inLegend: false,
          values: col,
        });
      }

      // Bold mean line (3 px)
      const meanCol = new Array<number | null>(xs.length).fill(null);
      for (let i = 0; i < g.meanSteps.length; i++) {
        const idx = stepToIdx.get(g.meanSteps[i]);
        if (idx !== undefined) meanCol[idx] = g.meanValues[i];
      }
      series.push({
        label: `${g.group} (mean of ${g.seedCount} seed${g.seedCount === 1 ? '' : 's'})`,
        color: darkCol,
        paperColor: paperCol,
        width: 3.0,
        alpha: 1,
        inLegend: true,
        values: meanCol,
      });
    });

    return { xs, series, bands, extraGroupsDropped: Math.max(0, bandGroups.length - 6) };
  });

  let taskName = $derived(activeRuns.find((r) => r.task)?.task ?? 'atari_pong');
  let baseline = $derived.by(() => {
    if (selectedMetric !== 'episode/eval_score') return null;
    const v = RANDOM_BASELINES[taskName];
    return v !== undefined ? { value: v, label: `random ${formatSigned(v, 1)}` } : null;
  });

  // Shared clip slider across pinned runs
  let sharedSteps = $derived.by(() => {
    const s = new Set<number>();
    for (const r of activeRuns.slice(0, 8)) {
      const d = seriesMap[r.id];
      if (!d) continue;
      for (const c of d.clips) {
        if (c.tag === clipTag) s.add(c.step);
      }
    }
    return Array.from(s).sort((a, b) => a - b);
  });

  let effectiveSliderIdx = $derived(
    sharedSteps.length === 0
      ? 0
      : sharedLive
        ? sharedSteps.length - 1
        : Math.min(sharedSliderIdx, sharedSteps.length - 1)
  );
  let sharedTargetStep = $derived(sharedSteps[effectiveSliderIdx] ?? null);

  function nearestRunClip(runId: string, tag: string, step: number | null): ClipMeta | null {
    if (step == null) return null;
    const d = seriesMap[runId];
    if (!d) return null;
    let best: ClipMeta | null = null;
    for (const c of d.clips) {
      if (c.tag === tag && c.step <= step && (!best || c.step > best.step)) best = c;
    }
    return best;
  }
</script>

<div class="sys-page fade-in">
  <div style="display:flex;align-items:center;justify-content:space-between;flex-wrap:wrap;gap:12px">
    <div style="display:flex;align-items:center;gap:12px;flex-wrap:wrap">
      <span style="font-size:20px;font-weight:560;letter-spacing:-0.02em">Compare ({activeRuns.length})</span>
      <nav class="seg-pill-group">
        <button class:active={cmpTab === 'curves'} onpointerdown={() => (cmpTab = 'curves')}>Curves & Table</button>
        <button class:active={cmpTab === 'clips'} onpointerdown={() => (cmpTab = 'clips')}>Side-by-Side Clips</button>
      </nav>
      <select
        style="background:var(--surface);border:1px solid var(--rule);border-radius:8px;padding:5px 10px;font-size:12px"
        onchange={(e) => {
          const val = (e.target as HTMLSelectElement).value;
          if (val) store.pinWholeBatch(val);
        }}
      >
        <option value="">Pick batch...</option>
        {#each store.batches as b}
          <option value={b.id}>{b.job_folder}{b.subpath ? ` / ${b.subpath}` : ''} ({b.total_count})</option>
        {/each}
      </select>
      {#if store.pinnedIds.length > 0}
        <button onpointerdown={() => store.clearPins()}>Clear pins</button>
      {/if}
    </div>

    {#if cmpTab === 'curves'}
      <div style="display:flex;align-items:center;gap:6px;flex-wrap:wrap">
        <div class="seg-pill-group">
          {#each METRIC_OPTS as opt}
            <button
              class:active={selectedMetric === opt.key}
              onpointerdown={() => (selectedMetric = opt.key)}
            >{opt.title}</button>
          {/each}
        </div>
        <button
          class:active={store.compareGroupBy === 'name'}
          onpointerdown={() =>
            (store.compareGroupBy = store.compareGroupBy === 'variant' ? 'name' : 'variant')
          }
        >Group: {store.compareGroupBy === 'variant' ? 'Variant' : 'Name'}</button>
        <button class:active={store.showBand} onpointerdown={() => store.toggleBand()}>Band</button>
        <button onpointerdown={() => store.cycleSmooth()}>Smooth: {store.smooth === 0 ? 'Off' : store.smooth}</button>
        <button class:active={store.chartSurface === 'paper'} onpointerdown={() => store.toggleSurface()}>
          {store.chartSurface === 'paper' ? 'Paper' : 'Dark'}
        </button>
      </div>
    {/if}
  </div>

  {#if chartData.extraGroupsDropped > 0}
    <div style="padding:10px 14px;background:rgba(229,169,59,0.1);border:1px solid var(--rule);border-radius:10px;font-size:12px;color:var(--real)">
      More than 6 groups selected ({bandGroups.length}). Showing the first 6 with the checked palette; pin fewer runs to compare others.
    </div>
  {/if}

  {#key cmpTab}
    <div class="fade-in" style="display:flex;flex-direction:column;gap:18px">
      {#if cmpTab === 'curves'}
        {#if chartData.xs.length > 0}
          <Chart
            chartId="compare_main"
            entityName={activeRuns[0]?.batch_id ?? 'compare'}
            metricName={selectedMetric}
            title={selectedMetric === 'episode/eval_score' ? taskName : metricSpec.title}
            xLabel="env steps"
            yLabel={metricSpec.yLabel}
            xValues={chartData.xs}
            xIsStep={true}
            logY={store.logY}
            series={chartData.series}
            bands={chartData.bands}
            {baseline}
            rewindStep={sharedLive ? null : sharedTargetStep}
            heightClass="tall"
          />
        {:else}
          <div class="card" style="color:var(--fog)">
            Pin runs in Runs view or select a batch above to compare curves.
          </div>
        {/if}

        {#if bandGroups.length > 0}
          <section class="card" style="padding:12px 16px">
            <table class="cmp-table mono">
              <thead>
                <tr>
                  <th>{store.compareGroupBy === 'variant' ? 'Variant' : 'Group'}</th>
                  <th>Seeds (done / total)</th>
                  <th>Final mean</th>
                  <th>SD</th>
                  <th>Min</th>
                  <th>Max</th>
                  <th>Best</th>
                </tr>
              </thead>
              <tbody>
                {#each bandGroups as g, idx}
                  {@const col = (store.chartSurface === 'paper' ? PAPER_VARIANT_COLORS : DARK_VARIANT_COLORS)[idx % 6]}
                  {@const doneCount = g.seeds.filter((s) => store.runs[s.runId]?.state.startsWith('done')).length}
                  <tr>
                    <td style="display:flex;align-items:center;gap:8px;font-family:var(--font-sans)">
                      <span class="dot-sm" style="background:{col}"></span>
                      <span>{g.group}</span>
                    </td>
                    <td>{doneCount} / {g.seedCount}</td>
                    <td>{formatSigned(g.finalMean, 2)}</td>
                    <td>{g.finalSd != null ? formatSigned(g.finalSd, 2).replace('+', '') : '-'}</td>
                    <td>{formatSigned(g.finalMin, 2)}</td>
                    <td>{formatSigned(g.finalMax, 2)}</td>
                    <td style="font-weight:540">{formatSigned(g.bestMax, 2)}</td>
                  </tr>
                {/each}
              </tbody>
            </table>
          </section>
        {/if}

      {:else}
        <section class="card">
          <div style="display:flex;align-items:center;justify-content:space-between;margin-bottom:12px">
            <span class="section-title">Side-by-side clips (up to 8 runs)</span>
            <div class="seg-pill-group">
              <button class:active={clipTag === 'open_loop'} onpointerdown={() => (clipTag = 'open_loop')}>
                Open loop
              </button>
              <button class:active={clipTag === 'eval_video'} onpointerdown={() => (clipTag = 'eval_video')}>
                Eval game
              </button>
            </div>
          </div>

          {#if sharedSteps.length > 0}
            <StepSlider
              steps={sharedSteps}
              selectedIdx={effectiveSliderIdx}
              isLive={sharedLive}
              onSelect={(idx, live) => {
                sharedSliderIdx = idx;
                sharedLive = live;
              }}
            />
            <div style="display:flex;flex-wrap:wrap;gap:14px;margin-top:14px">
              {#each activeRuns.slice(0, 8) as r}
                {@const c = nearestRunClip(r.id, clipTag, sharedTargetStep)}
                <div style="border:1px solid var(--rule);border-radius:10px;overflow:hidden;background:#0B0C0E">
                  <div style="padding:5px 10px;background:var(--trench);font-size:11.5px;display:flex;justify-content:space-between;gap:8px">
                    <span>{r.name}</span>
                    <span class="mono" style="color:var(--fog)">{c ? formatStep(c.step) : '-'}</span>
                  </div>
                  {#if c}
                    <img
                      src={clipUrl(r.id, c.tag, c.step, c.v)}
                      alt={`${r.name} ${c.tag}`}
                      width={clipTag === 'open_loop' ? 384 : 192}
                      height={192}
                      style="image-rendering:pixelated;display:block"
                    />
                  {:else}
                    <div style="width:{clipTag === 'open_loop' ? 384 : 192}px;height:192px;display:flex;align-items:center;justify-content:center;color:var(--fog);font-size:11.5px">
                      no clip
                    </div>
                  {/if}
                </div>
              {/each}
            </div>
          {:else}
            <div style="color:var(--fog);font-size:12.5px">No clips indexed for the selected runs.</div>
          {/if}
        </section>
      {/if}
    </div>
  {/key}
</div>
