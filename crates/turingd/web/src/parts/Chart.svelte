<script lang="ts">
  import uPlot from 'uplot';
  import 'uplot/dist/uPlot.min.css';
  import { onMount } from 'svelte';
  import type { ExportBand, ExportFigureSpec, ExportSeries } from '../chartExport';
  import { formatCTShort, formatNum, formatStep, MINUS } from '../format';
  import { niceTicks } from '../math';
  import { store } from '../store.svelte';

  export interface ChartSeriesInput {
    label: string;
    color: string;
    paperColor?: string;
    width?: number;
    alpha?: number;
    dashed?: boolean;
    inLegend?: boolean;
    values: (number | null)[] | Float64Array;
  }

  interface Props {
    chartId: string;
    entityName: string;
    metricName: string;
    title: string;
    xLabel?: string;
    yLabel?: string;
    xValues: number[] | Float64Array;
    /** Raw step values aligned to xValues so time-rewind works even on wall-time x-axis */
    stepValues?: number[] | Float64Array | null;
    timesForCsv?: number[] | Float64Array | null;
    xIsStep?: boolean;
    logY?: boolean;
    series: ChartSeriesInput[];
    bands?: ExportBand[];
    baseline?: { value: number; label: string } | null;
    /** When non-null, undraws/truncates the graph past this env step (while keeping full axes fixed!) */
    rewindStep?: number | null;
    syncKey?: string;
    heightClass?: '' | 'tall' | 'sys-h';
  }

  let {
    chartId,
    entityName,
    metricName,
    title,
    xLabel = 'env steps',
    yLabel = '',
    xValues,
    stepValues = null,
    timesForCsv = null,
    xIsStep = true,
    logY = false,
    series,
    bands = [],
    baseline = null,
    rewindStep = null,
    syncKey = '',
    heightClass = '',
  }: Props = $props();

  let hostEl: HTMLDivElement | null = $state(null);
  let plot: uPlot | null = null;
  let readoutText = $state('');
  let ro: ResizeObserver | null = null;
  let lastPlotState: ReturnType<typeof buildPlotState> | null = null;
  let lastStructKey = '';

  function fmtYAxis(v: number): string {
    if (!Number.isFinite(v)) return '';
    if (logY) {
      const p = Math.pow(10, v);
      if (p >= 10) return formatNum(p, 0);
      if (p >= 1) return formatNum(p, 1);
      return p.toExponential(0).replace('-', MINUS);
    }
    if (Math.abs(v) >= 1000) return formatStep(v);
    if (Number.isInteger(v)) return v < 0 ? `${MINUS}${Math.abs(v)}` : String(v);
    return formatNum(v, Math.abs(v) < 1 ? 2 : 1);
  }

  function fmtXAxis(v: number): string {
    if (!Number.isFinite(v)) return '';
    if (xIsStep) return formatStep(v);
    const d = new Date(v * 1000);
    return d.toLocaleTimeString('en-US', {
      timeZone: 'America/Chicago',
      hour12: false,
      hour: '2-digit',
      minute: '2-digit',
    });
  }

  /**
   * Build aligned data AND keep full-run axis bounds so rewinding cleanly draws/undraws
   * the curve without axes jumping around!
   */
  function buildPlotState() {
    const xs = Array.from(xValues);
    const stepsRef = stepValues ?? (xIsStep ? xValues : null);

    let xMin = Infinity;
    let xMax = -Infinity;
    let yMin = Infinity;
    let yMax = -Infinity;

    for (let i = 0; i < xs.length; i++) {
      if (Number.isFinite(xs[i])) {
        if (xs[i] < xMin) xMin = xs[i];
        if (xs[i] > xMax) xMax = xs[i];
      }
    }

    const cols: (number | null)[][] = [xs];
    // Track last visible point per series when rewound (to draw crisp active endpoint dot)
    const tipPoints: { x: number; y: number; color: string }[] = [];
    const isPaper = store.chartSurface === 'paper';

    for (const s of series) {
      const col: (number | null)[] = new Array(xs.length);
      let lastX: number | null = null;
      let lastY: number | null = null;
      for (let i = 0; i < xs.length; i++) {
        const raw = s.values[i];
        let yv: number | null = null;
        if (raw != null && Number.isFinite(raw)) {
          yv = logY ? (raw > 0 ? Math.log10(raw) : null) : raw;
        }
        // Full range always computed across ALL points so axes stay fixed during rewind
        if (yv != null && Number.isFinite(yv)) {
          if (yv < yMin) yMin = yv;
          if (yv > yMax) yMax = yv;
        }
        // If rewound, undraw points past `rewindStep`!
        const pastRewind =
          rewindStep != null && stepsRef != null && i < stepsRef.length && stepsRef[i] > rewindStep;
        if (pastRewind) {
          col[i] = null;
        } else {
          col[i] = yv;
          if (yv != null && Number.isFinite(yv)) {
            lastX = xs[i];
            lastY = yv;
          }
        }
      }
      if (rewindStep != null && lastX != null && lastY != null && s.inLegend !== false) {
        tipPoints.push({
          x: lastX,
          y: lastY,
          color: isPaper && s.paperColor ? s.paperColor : s.color,
        });
      }
      cols.push(col);
    }

    if (baseline && !logY) {
      if (baseline.value < yMin) yMin = baseline.value;
      if (baseline.value > yMax) yMax = baseline.value;
    }

    const xt = niceTicks(xMin, xMax, 6);
    const yt = niceTicks(yMin, yMax, 5);

    // Find x-axis position of rewind marker
    let rewindX: number | null = null;
    if (rewindStep != null) {
      if (xIsStep) {
        rewindX = rewindStep;
      } else if (stepsRef != null) {
        for (let i = 0; i < stepsRef.length; i++) {
          if (stepsRef[i] <= rewindStep) rewindX = xs[i];
          else break;
        }
      }
    }

    return {
      data: cols as unknown as uPlot.AlignedData,
      xs,
      xt,
      yt,
      tipPoints,
      rewindX,
    };
  }

  function buildExportSpec(forSurface: 'dark' | 'paper'): ExportFigureSpec {
    const xs = Array.from(xValues);
    const stepsRef = stepValues ?? (xIsStep ? xValues : null);
    const expSeries: ExportSeries[] = series.map((s) => ({
      label: s.label,
      color: forSurface === 'paper' && s.paperColor ? s.paperColor : s.color,
      width: s.width ?? 2.3,
      alpha: s.alpha ?? 1,
      dashed: s.dashed,
      inLegend: s.inLegend,
      xs,
      ys: Array.from(s.values, (v, i) => {
        if (rewindStep != null && stepsRef != null && stepsRef[i] > rewindStep) return null;
        return v == null || !Number.isFinite(v) ? null : v;
      }),
    }));
    return {
      title,
      xLabel,
      yLabel,
      xIsStep,
      logY,
      baseline,
      series: expSeries,
      bands,
    };
  }

  export async function doExport(kind: 'png' | 'png-paper' | 'svg' | 'csv') {
    const exp = await import('../chartExport');
    if (kind === 'svg') {
      const svg = exp.renderFigureSvg(buildExportSpec('paper'));
      exp.triggerDownload(
        new Blob([svg], { type: 'image/svg+xml;charset=utf-8' }),
        exp.exportFileName(entityName, metricName, 'svg')
      );
    } else if (kind === 'png' || kind === 'png-paper') {
      // Downloads always use the Matplotlib report look, whatever the screen theme.
      const blob = await exp.renderFigurePngBlob(buildExportSpec('paper'), 'paper');
      if (blob) {
        exp.triggerDownload(blob, exp.exportFileName(entityName, metricName, 'png'));
      }
    } else if (kind === 'csv') {
      const xs = Array.from(xValues);
      const ts = timesForCsv ? Array.from(timesForCsv) : null;
      const cols = series
        .filter((s) => s.label)
        .map((s) => ({
          name: s.label,
          values: Array.from(s.values, (v) => (v == null || !Number.isFinite(v) ? null : v)),
        }));
      const csv = exp.buildCsv(xs, ts, cols);
      exp.triggerDownload(
        new Blob([csv], { type: 'text/csv;charset=utf-8' }),
        exp.exportFileName(entityName, metricName, 'csv')
      );
    }
  }

  function rebuildPlot() {
    if (!hostEl || store.tabHidden) return;
    if (plot) {
      plot.destroy();
      plot = null;
    }
    const rect = hostEl.getBoundingClientRect();
    const w = Math.max(200, Math.floor(rect.width));
    const h = Math.max(140, Math.floor(rect.height));

    const isPaper = store.chartSurface === 'paper';
    const axisCol = isPaper ? '#8a8a8a' : '#8C919E';
    const textCol = isPaper ? '#24262B' : '#ECEEF2';
    const ps = buildPlotState();
    lastPlotState = ps;
    lastStructKey = computeStructKey();

    const uSeries: uPlot.Series[] = [{}];
    for (const s of series) {
      const col = isPaper && s.paperColor ? s.paperColor : s.color;
      uSeries.push({
        label: s.label,
        stroke: col,
        width: s.width ?? 2.3,
        alpha: s.alpha ?? 1,
        dash: s.dashed ? [5.6, 2.4] : undefined,
        points: { show: false },
        spanGaps: true,
      });
    }

    const opts: uPlot.Options = {
      width: w,
      height: h,
      padding: [10, 12, 0, 0],
      legend: { show: false },
      cursor: {
        sync: syncKey ? { key: syncKey, setSeries: false } : undefined,
        drag: { x: true, y: false, uni: 20 },
      },
      scales: {
        x: { time: false, range: () => [lastPlotState!.xt.min, lastPlotState!.xt.max] },
        y: { range: () => [lastPlotState!.yt.min, lastPlotState!.yt.max] },
      },
      axes: [
        {
          stroke: axisCol,
          font: '11px "DejaVu Sans", sans-serif',
          size: 32,
          gap: 5,
          grid: { show: false },
          ticks: { show: true, stroke: axisCol, width: 1.2, size: 5 },
          border: { show: true, stroke: axisCol, width: 1.2 },
          splits: () => lastPlotState!.xt.ticks,
          values: (_u, vals) => vals.map(fmtXAxis),
        },
        {
          stroke: axisCol,
          font: '11px "DejaVu Sans", sans-serif',
          size: 48,
          gap: 5,
          grid: { show: false },
          ticks: { show: true, stroke: axisCol, width: 1.2, size: 5 },
          border: { show: true, stroke: axisCol, width: 1.2 },
          splits: () => lastPlotState!.yt.ticks,
          values: (_u, vals) => vals.map(fmtYAxis),
        },
      ],
      series: uSeries,
      hooks: {
        draw: [
          (u) => {
            const ctx = u.ctx;
            const dpr = window.devicePixelRatio || 1;
            const { left, top, width: pw, height: ph } = u.bbox;

            ctx.save();
            ctx.beginPath();
            ctx.rect(left, top, pw, ph);
            ctx.clip();

            // 1. Optional min-max bands (12% opacity)
            if (bands.length > 0) {
              for (const b of bands) {
                if (b.xs.length < 2) continue;
                ctx.save();
                ctx.globalAlpha = 0.12;
                ctx.fillStyle = b.color;
                ctx.beginPath();
                let started = false;
                for (let i = 0; i < b.xs.length; i++) {
                  if (rewindStep != null && b.xs[i] > rewindStep) break;
                  const yv = logY ? (b.hi[i] > 0 ? Math.log10(b.hi[i]) : NaN) : b.hi[i];
                  if (!Number.isFinite(yv)) continue;
                  const px = u.valToPos(b.xs[i], 'x', true);
                  const py = u.valToPos(yv, 'y', true);
                  if (!started) { ctx.moveTo(px, py); started = true; } else ctx.lineTo(px, py);
                }
                for (let i = b.xs.length - 1; i >= 0; i--) {
                  if (rewindStep != null && b.xs[i] > rewindStep) continue;
                  const yv = logY ? (b.lo[i] > 0 ? Math.log10(b.lo[i]) : NaN) : b.lo[i];
                  if (!Number.isFinite(yv)) continue;
                  ctx.lineTo(u.valToPos(b.xs[i], 'x', true), u.valToPos(yv, 'y', true));
                }
                if (started) { ctx.closePath(); ctx.fill(); }
                ctx.restore();
              }
            }

            // 2. Random baseline dashed grey 1.5 px
            if (baseline && !logY) {
              const by = u.valToPos(baseline.value, 'y', true);
              if (by >= top && by <= top + ph) {
                ctx.save();
                ctx.strokeStyle = axisCol;
                ctx.lineWidth = 1.5 * dpr;
                ctx.setLineDash([5.6 * dpr, 2.4 * dpr]);
                ctx.beginPath();
                ctx.moveTo(left, by);
                ctx.lineTo(left + pw, by);
                ctx.stroke();
                ctx.restore();
              }
            }

            // 3. Rewind vertical playhead + glowing endpoint dots on drawn curves!
            const cur = lastPlotState!;
            if (cur.rewindX != null) {
              const mx = u.valToPos(cur.rewindX, 'x', true);
              if (mx >= left && mx <= left + pw) {
                ctx.save();
                ctx.strokeStyle = isPaper ? '#2F6FE4' : '#6B9BF2';
                ctx.globalAlpha = 0.72;
                ctx.lineWidth = 1.4 * dpr;
                ctx.setLineDash([4 * dpr, 3 * dpr]);
                ctx.beginPath();
                ctx.moveTo(mx, top);
                ctx.lineTo(mx, top + ph);
                ctx.stroke();
                ctx.restore();
              }
              for (const tip of cur.tipPoints) {
                const tx = u.valToPos(tip.x, 'x', true);
                const ty = u.valToPos(tip.y, 'y', true);
                ctx.save();
                ctx.fillStyle = tip.color;
                ctx.beginPath();
                ctx.arc(tx, ty, 3.8 * dpr, 0, Math.PI * 2);
                ctx.fill();
                ctx.restore();
              }
            }

            // 4. Matplotlib frameless legend inside axes
            const legItems = series
              .filter((s) => s.inLegend !== false && s.label)
              .map((s) => ({
                label: s.label,
                color: isPaper && s.paperColor ? s.paperColor : s.color,
                width: (s.width ?? 2.3) * dpr,
                dashed: !!s.dashed,
              }));
            if (baseline && !logY) {
              legItems.push({ label: baseline.label, color: axisCol, width: 1.5 * dpr, dashed: true });
            }
            if (legItems.length > 0 && (legItems.length > 1 || baseline)) {
              ctx.font = `${11 * dpr}px "DejaVu Sans", sans-serif`;
              const lineH = 15 * dpr;
              const sampleW = 18 * dpr;
              const lx = left + 8 * dpr;
              const ly0 = top + 12 * dpr;
              ctx.textAlign = 'left';
              ctx.textBaseline = 'middle';
              legItems.forEach((it, idx) => {
                const ly = ly0 + idx * lineH;
                ctx.save();
                ctx.strokeStyle = it.color;
                ctx.lineWidth = it.width;
                if (it.dashed) ctx.setLineDash([5.6 * dpr, 2.4 * dpr]);
                ctx.beginPath();
                ctx.moveTo(lx, ly);
                ctx.lineTo(lx + sampleW, ly);
                ctx.stroke();
                ctx.restore();
                ctx.fillStyle = textCol;
                ctx.fillText(it.label, lx + sampleW + 5 * dpr, ly);
              });
            }

            ctx.restore();
          },
        ],
        setCursor: [
          (u) => {
            const cur = lastPlotState;
            const idx = u.cursor.idx;
            if (!cur || idx == null || idx < 0 || idx >= cur.xs.length) {
              readoutText = '';
              return;
            }
            const xv = cur.xs[idx];
            const xStr = xIsStep ? formatStep(xv) : formatCTShort(xv);
            const parts: string[] = [xStr];
            for (let i = 0; i < series.length; i++) {
              if (series[i].inLegend === false) continue;
              const raw = series[i].values[idx];
              if (raw != null && Number.isFinite(raw)) {
                const lbl = series[i].label ? `${series[i].label} ` : '';
                parts.push(`${lbl}${formatNum(raw, Math.abs(raw) < 10 ? 2 : 1)}`);
              }
            }
            readoutText = parts.join('   ');
          },
        ],
      },
    };

    plot = new uPlot(opts, ps.data, hostEl);
  }

  onMount(() => {
    rebuildPlot();
    if (hostEl && typeof ResizeObserver !== 'undefined') {
      ro = new ResizeObserver(() => {
        if (!hostEl || !plot || store.tabHidden) return;
        const rect = hostEl.getBoundingClientRect();
        plot.setSize({
          width: Math.max(200, Math.floor(rect.width)),
          height: Math.max(140, Math.floor(rect.height)),
        });
      });
      ro.observe(hostEl);
    }
    if (document.fonts && document.fonts.ready) {
      document.fonts.ready.then(() => {
        if (plot && !store.tabHidden) plot.redraw();
      });
    }
    const onExportEv = (e: Event) => {
      const ce = e as CustomEvent<string>;
      if (ce.detail === chartId) doExport('png');
    };
    window.addEventListener('rv-export-chart', onExportEv);
    return () => {
      window.removeEventListener('rv-export-chart', onExportEv);
      ro?.disconnect();
      plot?.destroy();
      plot = null;
    };
  });

  function computeStructKey(): string {
    return `${series.length}|${logY ? 1 : 0}|${xIsStep ? 1 : 0}|${store.chartSurface}|${syncKey}|${baseline ? baseline.label : ''}|${series.map((s) => `${s.label}:${s.color}:${s.dashed ? 1 : 0}`).join(',')}`;
  }

  // Fast path: when structure hasn't changed (e.g. rewind scrubbing or live points), update in-place via setData (~0.2 ms)!
  $effect(() => {
    const _deps = [
      rewindStep,
      xValues,
      series,
      bands,
      baseline,
      logY,
      xIsStep,
      store.chartSurface,
      store.tabHidden,
      store.seriesVersion,
    ];
    if (store.tabHidden || !hostEl) return;
    const sk = computeStructKey();
    if (plot && sk === lastStructKey) {
      lastPlotState = buildPlotState();
      plot.setData(lastPlotState.data, true);
    } else {
      rebuildPlot();
    }
  });
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  class="chart-cell"
  class:paper={store.chartSurface === 'paper'}
  onpointerenter={() => (store.focusedChartId = chartId)}
>
  <div class="chart-top">
    <span style="font-weight:560;font-size:13px;font-family:var(--font-chart)">{title}</span>
    <!-- Direct zero-delay inline download buttons (no hidden dropdown or slow hover tooltip!) -->
    <div class="chart-dl-bar">
      <button class="chart-dl-btn" onpointerdown={() => doExport('png')}>PNG</button>
      <button class="chart-dl-btn" onpointerdown={() => doExport('svg')}>SVG</button>
      <button class="chart-dl-btn" onpointerdown={() => doExport('csv')}>CSV</button>
    </div>
  </div>

  <div class="chart-readout mono">{readoutText || '\u00A0'}</div>
  <div class="chart-canvas-host {heightClass}" bind:this={hostEl}></div>
</div>
