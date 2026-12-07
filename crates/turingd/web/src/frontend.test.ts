import { describe, expect, it } from 'vitest';
import { buildCsv, renderFigureSvg } from './chartExport';
import {
  formatCTIso,
  formatDuration,
  formatEta,
  formatNum,
  formatSigned,
  formatStep,
  MINUS,
  stripSeedFromName,
} from './format';
import { computeVariantBands, decodeSeriesBin, filterLogLines, niceTicks, smoothSeries } from './math';

describe('formatters', () => {
  it('formats Central Time ISO with CT offset', () => {
    // 2026-12-06T18:00:00-06:00 -> 1796601600
    const iso = formatCTIso(1796601600);
    expect(iso).toMatch(/^2026-12-06T\d\d:\d\d:\d\d-06:00$/);
  });

  it('uses true Unicode minus sign for negative numbers and steps', () => {
    expect(formatNum(-20.7, 1)).toBe(`${MINUS}20.7`);
    expect(formatSigned(-5.2, 1)).toBe(`${MINUS}5.2`);
    expect(formatSigned(8.1, 1)).toBe('+8.1');
    expect(formatStep(0)).toBe('0');
    expect(formatStep(50000)).toBe('50k');
    expect(formatStep(1000000)).toBe('1M');
    expect(formatStep(1500000)).toBe('1.5M');
  });

  it('formats durations, ETAs, and strips seed suffix', () => {
    expect(formatDuration(45)).toBe('45s');
    expect(formatDuration(3060)).toBe('51m');
    expect(formatDuration(4680)).toBe('1h 18m');
    expect(formatEta(4680)).toBe('~1h 18m');
    expect(formatEta(null)).toBe('-');
    expect(stripSeedFromName('gh434a_100k_s10')).toBe('gh434a_100k');
  });
});

describe('math: binary decode, smoothing, variant bands, nice ticks', () => {
  it('decodes aligned Float64 binary series with zero copy', () => {
    const hdrObj = {
      n: 3,
      times_estimated: false,
      step_offset: 0,
      time_offset: 24,
      keys: [{ key: 'episode/eval_score', n: 3, offset: 48 }],
      clips: [{ tag: 'open_loop', step: 5000, v: 100, bytes: 1234, w: 384, h: 192 }],
    };
    const hdrBytes = new TextEncoder().encode(JSON.stringify(hdrObj));
    const pad = (8 - ((4 + hdrBytes.length) % 8)) % 8;
    const paddedLen = hdrBytes.length + pad;
    const total = 4 + paddedLen + 72;
    const buf = new ArrayBuffer(total);
    new DataView(buf).setUint32(0, paddedLen, true);
    new Uint8Array(buf, 4, hdrBytes.length).set(hdrBytes);
    for (let i = 0; i < pad; i++) new Uint8Array(buf)[4 + hdrBytes.length + i] = 32;

    const floats = new Float64Array(buf, 4 + paddedLen, 9);
    floats.set([0, 10000, 20000, 1000, 1200, 1400, -21, -15, NaN]);

    const decoded = decodeSeriesBin(buf);
    expect(decoded.n).toBe(3);
    expect(Array.from(decoded.steps)).toEqual([0, 10000, 20000]);
    expect(Array.from(decoded.times)).toEqual([1000, 1200, 1400]);
    expect(decoded.series['episode/eval_score'][0]).toBe(-21);
    expect(decoded.series['episode/eval_score'][1]).toBe(-15);
    expect(Number.isNaN(decoded.series['episode/eval_score'][2])).toBe(true);
    expect(decoded.clips.length).toBe(1);
  });

  it('smooths with bias-corrected EMA while preserving NaN gaps', () => {
    const out = smoothSeries([10, Number.NaN, 20], 0.5);
    expect(out[0]).toBeCloseTo(10, 6);
    expect(Number.isNaN(out[1])).toBe(true);
    // bias-corrected second step: (10*0.5 + 20*0.5) / (0.5*0.5 + 0.5) = 15 / 0.75? Wait:
    // acc0 = 5, den0 = 0.5 -> 10; acc1 = 5*0.5 + 20*0.5 = 12.5, den1 = 0.5*0.5 + 0.5 = 0.75 -> 16.6667
    expect(out[2]).toBeCloseTo(16.6667, 3);
  });

  it('computes variant bands stopping mean at last shared step and band only where >=2 seeds', () => {
    const groups = computeVariantBands(
      [
        {
          runId: 'b10',
          runName: 'bundle_s10',
          group: 'bundle',
          steps: [0, 10000, 20000, 30000],
          values: [-21, -10, 0, 10],
        },
        {
          runId: 'b11',
          runName: 'bundle_s11',
          group: 'bundle',
          steps: [0, 10000, 20000],
          values: [-21, -14, -4],
        },
      ],
      0
    );
    expect(groups.length).toBe(1);
    const g = groups[0];
    expect(g.seedCount).toBe(2);
    // Mean must stop at step 20000 (last step BOTH seeds reached)
    expect(g.meanSteps).toEqual([0, 10000, 20000]);
    expect(g.meanValues).toEqual([-21, -12, -2]);
    // Band exists only where >=2 seeds have data (not at 30000)
    expect(g.bandSteps).toEqual([0, 10000, 20000]);
    expect(g.bandMin).toEqual([-21, -14, -4]);
    expect(g.bandMax).toEqual([-21, -10, 0]);
    expect(g.finalMean).toBeCloseTo(3.0, 5); // mean of 10 and -4
    expect(g.finalMin).toBe(-4);
    expect(g.finalMax).toBe(10);
    expect(g.bestMax).toBe(10);
  });

  it('buckets training metrics to nearest 5000 steps', () => {
    const groups = computeVariantBands(
      [
        { runId: 'r1', runName: 'r1', group: 'carry', steps: [5264, 10264], values: [100, 50] },
        { runId: 'r2', runName: 'r2', group: 'carry', steps: [4900, 10100], values: [80, 30] },
      ],
      5000
    );
    expect(groups[0].meanSteps).toEqual([5000, 10000]);
    expect(groups[0].meanValues).toEqual([90, 40]);
  });

  it('generates nice ticks with 5% padding and filters logs', () => {
    const nt = niceTicks(0, 400000, 8);
    expect(nt.min).toBeLessThan(0);
    expect(nt.max).toBeGreaterThan(400000);
    expect(nt.ticks).toContain(0);
    expect(nt.ticks).toContain(200000);
    expect(filterLogLines(['alpha', 'Beta Error', 'gamma'], 'error')).toEqual(['Beta Error']);
  });
});

describe('chart exports: SVG paper style and CSV', () => {
  it('renders deterministic paper-style SVG with DejaVu Sans text and no frame on legend', () => {
    const svg = renderFigureSvg({
      title: 'atari_pong',
      xLabel: 'env steps',
      yLabel: 'eval score (mean over eval episodes)',
      xIsStep: true,
      baseline: { value: -20.7, label: 'random −20.7' },
      series: [
        {
          label: 'bundle (mean of 2 seeds)',
          color: '#1f5fbf',
          width: 3,
          xs: [0, 100000, 200000],
          ys: [-21, -15, -5],
        },
      ],
    });
    expect(svg).toContain('<svg ');
    expect(svg).toContain('fill="#ffffff"');
    expect(svg).toContain('font-family="DejaVu Sans, sans-serif"');
    expect(svg).toContain('atari_pong');
    expect(svg).toContain('bundle (mean of 2 seeds)');
    expect(svg).toContain('random −20.7');
    expect(svg).toContain('stroke-dasharray="5.6,2.4"');
  });

  it('connects sparse eval points across null/NaN gaps in SVG export', () => {
    const svg = renderFigureSvg({
      title: 'eval score',
      xLabel: 'env steps',
      yLabel: 'eval score',
      xIsStep: true,
      series: [
        {
          label: 'eval',
          color: '#1f5fbf',
          width: 2.3,
          xs: [0, 500, 1000, 1500, 10000, 10500, 20000],
          ys: [null, -21, null, null, -15, null, -5],
        },
      ],
    });
    // Must produce ONE connected M ... L ... L ... path (not disconnected M segments!)
    const pathMatch = svg.match(/<path d="([^"]+)"/);
    expect(pathMatch).not.toBeNull();
    const d = pathMatch![1];
    expect((d.match(/M/g) ?? []).length).toBe(1);
    expect((d.match(/L/g) ?? []).length).toBe(2);
  });

  it('builds CSV with step, CT wall_time, and metric columns', () => {
    const csv = buildCsv(
      [0, 10000],
      [1796601600, 1796601800],
      [{ name: 'bundle_s10', values: [-21, -12.5] }]
    );
    const lines = csv.trim().split('\n');
    expect(lines.length).toBe(3);
    expect(lines[0]).toBe('step,wall_time,bundle_s10');
    expect(lines[1]).toContain('-06:00,-21');
    expect(lines[2]).toContain('-06:00,-12.5');
  });
});
