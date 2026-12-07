import type { ClipMeta, DecodedRunSeries } from './types';

export interface SeriesBinHeader {
  n: number;
  times_estimated: boolean;
  step_offset: number;
  time_offset: number;
  keys: { key: string; n: number; offset: number }[];
  clips: ClipMeta[];
}

/**
 * Decode `/api/runs/<id>/series.bin` with zero copying of the Float64 payload.
 * Format: [u32 LE padded_header_len][UTF-8 JSON header][Float64 LE arrays aligned to 8 bytes].
 */
export function decodeSeriesBin(buf: ArrayBuffer): DecodedRunSeries {
  const view = new DataView(buf);
  const headerLen = view.getUint32(0, true);
  const headerBytes = new Uint8Array(buf, 4, headerLen);
  const headerText = new TextDecoder().decode(headerBytes);
  const hdr: SeriesBinHeader = JSON.parse(headerText);
  const base = 4 + headerLen;

  const steps = new Float64Array(buf, base + hdr.step_offset, hdr.n);
  const times = new Float64Array(buf, base + hdr.time_offset, hdr.n);
  const series: Record<string, Float64Array> = {};
  for (const k of hdr.keys) {
    series[k.key] = new Float64Array(buf, base + k.offset, k.n);
  }
  return {
    n: hdr.n,
    times_estimated: hdr.times_estimated,
    steps,
    times,
    series,
    clips: hdr.clips ?? [],
  };
}

/**
 * Exponential moving average smoothing with bias correction (TensorBoard style).
 * Preserves NaN gaps without polluting surrounding points.
 */
export function smoothSeries(vals: ArrayLike<number>, weight: number): Float64Array {
  const n = vals.length;
  const out = new Float64Array(n);
  if (weight <= 0) {
    for (let i = 0; i < n; i++) out[i] = vals[i];
    return out;
  }
  let acc = 0;
  let denom = 0;
  for (let i = 0; i < n; i++) {
    const v = vals[i];
    if (!Number.isFinite(v)) {
      out[i] = Number.NaN;
      continue;
    }
    acc = acc * weight + v * (1 - weight);
    denom = denom * weight + (1 - weight);
    out[i] = acc / denom;
  }
  return out;
}

export interface CompareSeedInput {
  runId: string;
  runName: string;
  group: string;
  steps: Float64Array | number[];
  values: Float64Array | number[];
}

export interface VariantBandGroup {
  group: string;
  seedCount: number;
  seeds: { runId: string; runName: string; steps: number[]; values: number[] }[];
  meanSteps: number[];
  meanValues: number[];
  bandSteps: number[];
  bandMin: number[];
  bandMax: number[];
  finalMean: number | null;
  finalSd: number | null;
  finalMin: number | null;
  finalMax: number | null;
  bestMax: number | null;
}

/**
 * Compute compare-view per-seed curves, bold mean (stopping at the last step
 * EVERY seed in the group has reached), and min-max band (only where >=2 seeds exist).
 * Eval metrics align directly on step; training metrics bucket to nearest 5000 steps.
 */
export function computeVariantBands(
  inputs: CompareSeedInput[],
  bucketSize: number // 0 for exact eval steps, 5000 for training metrics
): VariantBandGroup[] {
  const byGroup = new Map<string, CompareSeedInput[]>();
  for (const inp of inputs) {
    let arr = byGroup.get(inp.group);
    if (!arr) {
      arr = [];
      byGroup.set(inp.group, arr);
    }
    arr.push(inp);
  }

  const groups = Array.from(byGroup.keys()).sort();
  const results: VariantBandGroup[] = [];

  for (const group of groups) {
    const members = byGroup.get(group)!;
    const seedCurves: { runId: string; runName: string; map: Map<number, number>; steps: number[]; values: number[]; lastStep: number }[] = [];

    for (const m of members) {
      const mMap = new Map<number, number>();
      const sArr: number[] = [];
      const vArr: number[] = [];
      for (let i = 0; i < m.steps.length; i++) {
        const v = m.values[i];
        if (!Number.isFinite(v)) continue;
        const rawStep = m.steps[i];
        const step = bucketSize > 0 ? Math.round(rawStep / bucketSize) * bucketSize : rawStep;
        mMap.set(step, v);
      }
      const sortedSteps = Array.from(mMap.keys()).sort((a, b) => a - b);
      for (const s of sortedSteps) {
        sArr.push(s);
        vArr.push(mMap.get(s)!);
      }
      if (sArr.length > 0) {
        seedCurves.push({
          runId: m.runId,
          runName: m.runName,
          map: mMap,
          steps: sArr,
          values: vArr,
          lastStep: sArr[sArr.length - 1],
        });
      }
    }

    if (seedCurves.length === 0) {
      results.push({
        group,
        seedCount: 0,
        seeds: [],
        meanSteps: [],
        meanValues: [],
        bandSteps: [],
        bandMin: [],
        bandMax: [],
        finalMean: null,
        finalSd: null,
        finalMin: null,
        finalMax: null,
        bestMax: null,
      });
      continue;
    }

    // Union of all steps across seeds
    const allStepsSet = new Set<number>();
    let sharedEndStep = Infinity;
    for (const sc of seedCurves) {
      if (sc.lastStep < sharedEndStep) sharedEndStep = sc.lastStep;
      for (const s of sc.steps) allStepsSet.add(s);
    }
    const allSteps = Array.from(allStepsSet).sort((a, b) => a - b);

    const meanSteps: number[] = [];
    const meanValues: number[] = [];
    const bandSteps: number[] = [];
    const bandMin: number[] = [];
    const bandMax: number[] = [];

    for (const step of allSteps) {
      const vals: number[] = [];
      for (const sc of seedCurves) {
        const v = sc.map.get(step);
        if (v !== undefined) vals.push(v);
      }
      if (vals.length === 0) continue;

      // Min-max band wherever >= 2 seeds have data
      if (vals.length >= 2) {
        let lo = vals[0];
        let hi = vals[0];
        for (let i = 1; i < vals.length; i++) {
          if (vals[i] < lo) lo = vals[i];
          if (vals[i] > hi) hi = vals[i];
        }
        bandSteps.push(step);
        bandMin.push(lo);
        bandMax.push(hi);
      }

      // Bold mean stops at last step EVERY seed has reached (and requires all seeds present at step, or >=1 if single seed)
      if (step <= sharedEndStep && vals.length === seedCurves.length) {
        let sum = 0;
        for (const v of vals) sum += v;
        meanSteps.push(step);
        meanValues.push(sum / vals.length);
      }
    }

    // Final stats across seeds (using each seed's last available finite value)
    const finals = seedCurves.map((sc) => sc.values[sc.values.length - 1]);
    const finalMean = finals.reduce((a, b) => a + b, 0) / finals.length;
    const finalMin = Math.min(...finals);
    const finalMax = Math.max(...finals);
    const variance =
      finals.length > 1
        ? finals.reduce((acc, x) => acc + (x - finalMean) ** 2, 0) / (finals.length - 1)
        : 0;
    const finalSd = finals.length > 1 ? Math.sqrt(variance) : null;
    let bestMax = -Infinity;
    for (const sc of seedCurves) {
      for (const v of sc.values) {
        if (v > bestMax) bestMax = v;
      }
    }

    results.push({
      group,
      seedCount: seedCurves.length,
      seeds: seedCurves.map((sc) => ({
        runId: sc.runId,
        runName: sc.runName,
        steps: sc.steps,
        values: sc.values,
      })),
      meanSteps,
      meanValues,
      bandSteps,
      bandMin,
      bandMax,
      finalMean,
      finalSd,
      finalMin,
      finalMax,
      bestMax: Number.isFinite(bestMax) ? bestMax : null,
    });
  }

  return results;
}

/**
 * Compute matplotlib-style "nice" tick values (1, 2, 2.5, 5 * 10^n) with 5% data padding.
 */
export function niceTicks(minVal: number, maxVal: number, targetCount = 6): { min: number; max: number; ticks: number[] } {
  if (!Number.isFinite(minVal) || !Number.isFinite(maxVal)) {
    return { min: 0, max: 1, ticks: [0, 0.5, 1] };
  }
  let lo = minVal;
  let hi = maxVal;
  if (lo === hi) {
    const d = Math.abs(lo) > 0 ? Math.abs(lo) * 0.1 : 1;
    lo -= d;
    hi += d;
  }
  const span = hi - lo;
  const pad = span * 0.05;
  const pLo = lo - pad;
  const pHi = hi + pad;
  const rawStep = (pHi - pLo) / Math.max(2, targetCount - 1);
  const mag = Math.pow(10, Math.floor(Math.log10(rawStep)));
  const norm = rawStep / mag;
  let stepMult = 1;
  if (norm <= 1.0) stepMult = 1;
  else if (norm <= 2.0) stepMult = 2;
  else if (norm <= 2.5) stepMult = 2.5;
  else if (norm <= 5.0) stepMult = 5;
  else stepMult = 10;
  const step = stepMult * mag;

  const first = Math.ceil(pLo / step) * step;
  const ticks: number[] = [];
  for (let v = first; v <= pHi + step * 1e-6; v += step) {
    const clean = Math.abs(v) < step * 1e-9 ? 0 : Number(v.toPrecision(10));
    ticks.push(clean);
    if (ticks.length > 20) break;
  }
  return { min: pLo, max: pHi, ticks };
}

export function filterLogLines(lines: string[], query: string): string[] {
  const q = query.trim().toLowerCase();
  if (!q) return lines;
  return lines.filter((l) => l.toLowerCase().includes(q));
}
