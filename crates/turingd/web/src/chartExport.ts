/**
 * Unified Matplotlib house-style figure renderer for PNG (2x) and vector SVG (always paper),
 * plus CSV export (SPEC sections 9.9.1 & 9.11).
 *
 * Uses one shared layout/ticks routine so PNG and SVG match the on-screen chart pixel-for-pixel
 * and match `$WM/jobs/gh395_mem_practice/out/report/batch_eval.png`.
 */

import { formatCTIso, formatFilenameStamp, formatNum, formatStep, MINUS } from './format';
import { niceTicks } from './math';
import type { ChartSurface } from './types';

export interface ExportSeries {
  label: string;
  color: string;
  width: number; // px (e.g. 2.3 single, 1.5 seed, 3.0 mean)
  alpha?: number;
  dashed?: boolean;
  inLegend?: boolean;
  xs: number[];
  ys: (number | null)[];
}

export interface ExportBand {
  color: string;
  xs: number[];
  lo: number[];
  hi: number[];
}

export interface ExportFigureSpec {
  title: string;
  xLabel: string;
  yLabel: string;
  xIsStep: boolean;
  logY?: boolean;
  baseline?: { value: number; label: string } | null;
  series: ExportSeries[];
  bands?: ExportBand[];
  width?: number;
  height?: number;
}

interface FigureLayout {
  w: number;
  h: number;
  padL: number;
  padR: number;
  padT: number;
  padB: number;
  plotW: number;
  plotH: number;
  xMin: number;
  xMax: number;
  yMin: number;
  yMax: number;
  xTicks: number[];
  yTicks: number[];
  legendCorner: 'tl' | 'tr' | 'bl' | 'br';
}

function computeLayout(spec: ExportFigureSpec): FigureLayout {
  const w = spec.width ?? 704; // 6.4 in * 110 dpi = 704 px (exact batch_eval.png size!)
  const h = spec.height ?? 462; // 4.2 in * 110 dpi = 462 px
  const padL = 62;
  const padR = 16;
  const padT = 32;
  const padB = 46;
  const plotW = w - padL - padR;
  const plotH = h - padT - padB;

  let xMin = Infinity;
  let xMax = -Infinity;
  let yMin = Infinity;
  let yMax = -Infinity;

  for (const s of spec.series) {
    for (let i = 0; i < s.xs.length; i++) {
      const x = s.xs[i];
      const y = s.ys[i];
      if (Number.isFinite(x)) {
        if (x < xMin) xMin = x;
        if (x > xMax) xMax = x;
      }
      if (y != null && Number.isFinite(y)) {
        const yv = spec.logY ? (y > 0 ? Math.log10(y) : NaN) : y;
        if (Number.isFinite(yv)) {
          if (yv < yMin) yMin = yv;
          if (yv > yMax) yMax = yv;
        }
      }
    }
  }
  if (spec.baseline && !spec.logY) {
    if (spec.baseline.value < yMin) yMin = spec.baseline.value;
    if (spec.baseline.value > yMax) yMax = spec.baseline.value;
  }
  if (!Number.isFinite(xMin)) {
    xMin = 0;
    xMax = 1;
  }
  if (!Number.isFinite(yMin)) {
    yMin = 0;
    yMax = 1;
  }

  const xt = niceTicks(xMin, xMax, 8);
  const yt = niceTicks(yMin, yMax, 6);

  // Pick emptiest corner for legend
  const cornerCounts = { tl: 0, tr: 0, bl: 0, br: 0 };
  const xMid = (xt.min + xt.max) * 0.5;
  const yMid = (yt.min + yt.max) * 0.5;
  for (const s of spec.series) {
    for (let i = 0; i < s.xs.length; i++) {
      const x = s.xs[i];
      const rawY = s.ys[i];
      if (rawY == null || !Number.isFinite(rawY)) continue;
      const y = spec.logY ? Math.log10(rawY) : rawY;
      if (!Number.isFinite(y)) continue;
      if (x < xMid && y >= yMid) cornerCounts.tl++;
      else if (x >= xMid && y >= yMid) cornerCounts.tr++;
      else if (x < xMid && y < yMid) cornerCounts.bl++;
      else cornerCounts.br++;
    }
  }
  const corners: ('tl' | 'tr' | 'bl' | 'br')[] = ['tl', 'tr', 'br', 'bl'];
  let legendCorner: 'tl' | 'tr' | 'bl' | 'br' = 'tl';
  let minCount = Infinity;
  for (const c of corners) {
    if (cornerCounts[c] < minCount) {
      minCount = cornerCounts[c];
      legendCorner = c;
    }
  }

  return {
    w,
    h,
    padL,
    padR,
    padT,
    padB,
    plotW,
    plotH,
    xMin: xt.min,
    xMax: xt.max,
    yMin: yt.min,
    yMax: yt.max,
    xTicks: xt.ticks,
    yTicks: yt.ticks,
    legendCorner,
  };
}

function fmtTickY(v: number, logY: boolean): string {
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

function fmtTickX(v: number, xIsStep: boolean): string {
  if (xIsStep) return formatStep(v);
  const d = new Date(v * 1000);
  return d.toLocaleTimeString('en-US', {
    timeZone: 'America/Chicago',
    hour12: false,
    hour: '2-digit',
    minute: '2-digit',
  });
}

function escapeXml(s: string): string {
  return s
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;');
}

/**
 * Vector SVG export — ALWAYS in exact paper report style with DejaVu Sans text kept as text.
 */
export function renderFigureSvg(spec: ExportFigureSpec): string {
  const L = computeLayout(spec);
  const sx = (x: number) => L.padL + ((x - L.xMin) / (L.xMax - L.xMin)) * L.plotW;
  const sy = (y: number) => {
    const yv = spec.logY ? Math.log10(y) : y;
    return L.padT + (1 - (yv - L.yMin) / (L.yMax - L.yMin)) * L.plotH;
  };

  const parts: string[] = [];
  parts.push(
    `<svg xmlns="http://www.w3.org/2000/svg" width="${L.w}" height="${L.h}" viewBox="0 0 ${L.w} ${L.h}">`
  );
  parts.push(`<rect width="${L.w}" height="${L.h}" fill="#ffffff"/>`);
  parts.push(
    `<defs><clipPath id="plot-clip"><rect x="${L.padL}" y="${L.padT}" width="${L.plotW}" height="${L.plotH}"/></clipPath></defs>`
  );

  // Title
  parts.push(
    `<text x="${(L.padL + L.plotW / 2).toFixed(1)}" y="20" text-anchor="middle" font-family="DejaVu Sans, sans-serif" font-size="14" fill="#333333">${escapeXml(spec.title)}</text>`
  );

  // Plot group clipped to axes
  parts.push(`<g clip-path="url(#plot-clip)">`);

  // Min-max bands
  if (spec.bands) {
    for (const b of spec.bands) {
      if (b.xs.length < 2) continue;
      const pts: string[] = [];
      for (let i = 0; i < b.xs.length; i++) {
        pts.push(`${sx(b.xs[i]).toFixed(1)},${sy(b.hi[i]).toFixed(1)}`);
      }
      for (let i = b.xs.length - 1; i >= 0; i--) {
        pts.push(`${sx(b.xs[i]).toFixed(1)},${sy(b.lo[i]).toFixed(1)}`);
      }
      parts.push(`<polygon points="${pts.join(' ')}" fill="${b.color}" fill-opacity="0.12" stroke="none"/>`);
    }
  }

  // Random baseline
  if (spec.baseline && !spec.logY) {
    const by = sy(spec.baseline.value).toFixed(1);
    parts.push(
      `<line x1="${L.padL}" y1="${by}" x2="${L.padL + L.plotW}" y2="${by}" stroke="#8a8a8a" stroke-width="1.5" stroke-dasharray="5.6,2.4"/>`
    );
  }

  // Series paths (span across null/NaN gaps to match uPlot's spanGaps: true on sparse eval metrics!)
  for (const s of spec.series) {
    let d = '';
    let ptCount = 0;
    let lastPx = 0;
    let lastPy = 0;
    for (let i = 0; i < s.xs.length; i++) {
      const y = s.ys[i];
      if (y == null || !Number.isFinite(y) || (spec.logY && y <= 0)) {
        continue;
      }
      const px = sx(s.xs[i]);
      const py = sy(y);
      d += ptCount > 0 ? ` L${px.toFixed(1)},${py.toFixed(1)}` : ` M${px.toFixed(1)},${py.toFixed(1)}`;
      lastPx = px;
      lastPy = py;
      ptCount++;
    }
    const opacity = s.alpha !== undefined && s.alpha < 1 ? ` stroke-opacity="${s.alpha}"` : '';
    const dash = s.dashed ? ` stroke-dasharray="5.6,2.4"` : '';
    if (ptCount >= 2) {
      parts.push(
        `<path d="${d.trim()}" fill="none" stroke="${s.color}" stroke-width="${s.width}" stroke-linejoin="round" stroke-linecap="round"${opacity}${dash}/>`
      );
    } else if (ptCount === 1) {
      parts.push(
        `<circle cx="${lastPx.toFixed(1)}" cy="${lastPy.toFixed(1)}" r="${Math.max(3, s.width * 1.4).toFixed(1)}" fill="${s.color}"/>`
      );
    }
  }
  parts.push(`</g>`);

  // Left and bottom spines ONLY (no top, no right), 1.2px #8a8a8a
  const x0 = L.padL;
  const x1 = L.padL + L.plotW;
  const y0 = L.padT;
  const y1 = L.padT + L.plotH;
  parts.push(
    `<line x1="${x0}" y1="${y0}" x2="${x0}" y2="${y1}" stroke="#8a8a8a" stroke-width="1.2"/>`
  );
  parts.push(
    `<line x1="${x0}" y1="${y1}" x2="${x1}" y2="${y1}" stroke="#8a8a8a" stroke-width="1.2"/>`
  );

  // Outward X ticks (5px long, 1.2px wide, 12px labels in #8a8a8a)
  for (const t of L.xTicks) {
    const px = sx(t);
    if (px < x0 - 1 || px > x1 + 1) continue;
    parts.push(
      `<line x1="${px.toFixed(1)}" y1="${y1}" x2="${px.toFixed(1)}" y2="${y1 + 5}" stroke="#8a8a8a" stroke-width="1.2"/>`
    );
    parts.push(
      `<text x="${px.toFixed(1)}" y="${y1 + 19}" text-anchor="middle" font-family="DejaVu Sans, sans-serif" font-size="12" fill="#8a8a8a">${escapeXml(fmtTickX(t, spec.xIsStep))}</text>`
    );
  }

  // Outward Y ticks
  for (const t of L.yTicks) {
    const py = L.padT + (1 - (t - L.yMin) / (L.yMax - L.yMin)) * L.plotH;
    if (py < y0 - 1 || py > y1 + 1) continue;
    parts.push(
      `<line x1="${x0 - 5}" y1="${py.toFixed(1)}" x2="${x0}" y2="${py.toFixed(1)}" stroke="#8a8a8a" stroke-width="1.2"/>`
    );
    parts.push(
      `<text x="${x0 - 9}" y="${(py + 4).toFixed(1)}" text-anchor="end" font-family="DejaVu Sans, sans-serif" font-size="12" fill="#8a8a8a">${escapeXml(fmtTickY(t, !!spec.logY))}</text>`
    );
  }

  // Axis labels (12px #333333)
  parts.push(
    `<text x="${(x0 + L.plotW / 2).toFixed(1)}" y="${L.h - 8}" text-anchor="middle" font-family="DejaVu Sans, sans-serif" font-size="12" fill="#333333">${escapeXml(spec.xLabel)}</text>`
  );
  parts.push(
    `<text x="15" y="${(y0 + L.plotH / 2).toFixed(1)}" text-anchor="middle" font-family="DejaVu Sans, sans-serif" font-size="12" fill="#333333" transform="rotate(-90 15 ${(y0 + L.plotH / 2).toFixed(1)})">${escapeXml(spec.yLabel)}</text>`
  );

  // Legend (11px, NO frame, inside axes in emptiest corner)
  const legendItems = spec.series
    .filter((s) => s.inLegend !== false && s.label)
    .map((s) => ({ label: s.label, color: s.color, width: s.width, dashed: !!s.dashed }));
  if (spec.baseline && !spec.logY) {
    legendItems.push({
      label: spec.baseline.label,
      color: '#8a8a8a',
      width: 1.5,
      dashed: true,
    });
  }
  if (legendItems.length > 0) {
    const lineH = 16;
    const sampleW = 22;
    const isRight = L.legendCorner === 'tr' || L.legendCorner === 'br';
    const isBottom = L.legendCorner === 'bl' || L.legendCorner === 'br';
    const maxLen = Math.max(...legendItems.map((it) => it.label.length));
    const estW = sampleW + 8 + maxLen * 6.5;
    const lx = isRight ? x1 - estW - 8 : x0 + 10;
    const lyStart = isBottom ? y1 - legendItems.length * lineH - 6 : y0 + 14;
    legendItems.forEach((it, idx) => {
      const ly = lyStart + idx * lineH;
      const dash = it.dashed ? ` stroke-dasharray="5.6,2.4"` : '';
      parts.push(
        `<line x1="${lx.toFixed(1)}" y1="${ly}" x2="${(lx + sampleW).toFixed(1)}" y2="${ly}" stroke="${it.color}" stroke-width="${it.width}"${dash}/>`
      );
      parts.push(
        `<text x="${(lx + sampleW + 6).toFixed(1)}" y="${ly + 4}" font-family="DejaVu Sans, sans-serif" font-size="11" fill="#333333">${escapeXml(it.label)}</text>`
      );
    });
  }

  parts.push(`</svg>`);
  return parts.join('\n');
}

/**
 * 2x PNG export rendered directly onto an off-screen canvas using the exact same layout.
 */
export function renderFigurePngBlob(
  spec: ExportFigureSpec,
  surface: ChartSurface
): Promise<Blob | null> {
  const L = computeLayout(spec);
  const scale = 2;
  const canvas = document.createElement('canvas');
  canvas.width = L.w * scale;
  canvas.height = L.h * scale;
  const ctx = canvas.getContext('2d');
  if (!ctx) return Promise.resolve(null);
  ctx.scale(scale, scale);

  const isPaper = surface === 'paper';
  const bg = isPaper ? '#ffffff' : '#1B1C21';
  const axisCol = isPaper ? '#8a8a8a' : '#8B909D';
  const textCol = isPaper ? '#333333' : '#ECEEF2';

  ctx.fillStyle = bg;
  ctx.fillRect(0, 0, L.w, L.h);

  const sx = (x: number) => L.padL + ((x - L.xMin) / (L.xMax - L.xMin)) * L.plotW;
  const sy = (y: number) => {
    const yv = spec.logY ? Math.log10(y) : y;
    return L.padT + (1 - (yv - L.yMin) / (L.yMax - L.yMin)) * L.plotH;
  };

  // Title
  ctx.font = '14px "DejaVu Sans", sans-serif';
  ctx.fillStyle = textCol;
  ctx.textAlign = 'center';
  ctx.textBaseline = 'alphabetic';
  ctx.fillText(spec.title, L.padL + L.plotW / 2, 20);

  // Clipped plot region
  ctx.save();
  ctx.beginPath();
  ctx.rect(L.padL, L.padT, L.plotW, L.plotH);
  ctx.clip();

  if (spec.bands) {
    for (const b of spec.bands) {
      if (b.xs.length < 2) continue;
      ctx.save();
      ctx.globalAlpha = 0.12;
      ctx.fillStyle = b.color;
      ctx.beginPath();
      ctx.moveTo(sx(b.xs[0]), sy(b.hi[0]));
      for (let i = 1; i < b.xs.length; i++) ctx.lineTo(sx(b.xs[i]), sy(b.hi[i]));
      for (let i = b.xs.length - 1; i >= 0; i--) ctx.lineTo(sx(b.xs[i]), sy(b.lo[i]));
      ctx.closePath();
      ctx.fill();
      ctx.restore();
    }
  }

  if (spec.baseline && !spec.logY) {
    ctx.save();
    ctx.strokeStyle = axisCol;
    ctx.lineWidth = 1.5;
    ctx.setLineDash([5.6, 2.4]);
    ctx.beginPath();
    const by = sy(spec.baseline.value);
    ctx.moveTo(L.padL, by);
    ctx.lineTo(L.padL + L.plotW, by);
    ctx.stroke();
    ctx.restore();
  }

  for (const s of spec.series) {
    ctx.save();
    ctx.strokeStyle = s.color;
    ctx.fillStyle = s.color;
    ctx.lineWidth = s.width;
    ctx.lineJoin = 'round';
    ctx.lineCap = 'round';
    if (s.alpha !== undefined) ctx.globalAlpha = s.alpha;
    if (s.dashed) ctx.setLineDash([5.6, 2.4]);
    ctx.beginPath();
    let ptCount = 0;
    let lastPx = 0;
    let lastPy = 0;
    for (let i = 0; i < s.xs.length; i++) {
      const y = s.ys[i];
      if (y == null || !Number.isFinite(y) || (spec.logY && y <= 0)) {
        continue;
      }
      const px = sx(s.xs[i]);
      const py = sy(y);
      if (ptCount > 0) ctx.lineTo(px, py);
      else ctx.moveTo(px, py);
      lastPx = px;
      lastPy = py;
      ptCount++;
    }
    if (ptCount >= 2) {
      ctx.stroke();
    } else if (ptCount === 1) {
      ctx.beginPath();
      ctx.arc(lastPx, lastPy, Math.max(3, s.width * 1.4), 0, Math.PI * 2);
      ctx.fill();
    }
    ctx.restore();
  }
  ctx.restore();

  // Spines
  const x0 = L.padL;
  const x1 = L.padL + L.plotW;
  const y0 = L.padT;
  const y1 = L.padT + L.plotH;
  ctx.strokeStyle = axisCol;
  ctx.lineWidth = 1.2;
  ctx.beginPath();
  ctx.moveTo(x0, y0);
  ctx.lineTo(x0, y1);
  ctx.lineTo(x1, y1);
  ctx.stroke();

  // Ticks
  ctx.font = '12px "DejaVu Sans", sans-serif';
  ctx.fillStyle = axisCol;
  ctx.textAlign = 'center';
  for (const t of L.xTicks) {
    const px = sx(t);
    if (px < x0 - 1 || px > x1 + 1) continue;
    ctx.beginPath();
    ctx.moveTo(px, y1);
    ctx.lineTo(px, y1 + 5);
    ctx.stroke();
    ctx.fillText(fmtTickX(t, spec.xIsStep), px, y1 + 19);
  }
  ctx.textAlign = 'right';
  for (const t of L.yTicks) {
    const py = L.padT + (1 - (t - L.yMin) / (L.yMax - L.yMin)) * L.plotH;
    if (py < y0 - 1 || py > y1 + 1) continue;
    ctx.beginPath();
    ctx.moveTo(x0 - 5, py);
    ctx.lineTo(x0, py);
    ctx.stroke();
    ctx.fillText(fmtTickY(t, !!spec.logY), x0 - 9, py + 4);
  }

  // Axis labels
  ctx.fillStyle = textCol;
  ctx.textAlign = 'center';
  ctx.fillText(spec.xLabel, x0 + L.plotW / 2, L.h - 8);
  ctx.save();
  ctx.translate(15, y0 + L.plotH / 2);
  ctx.rotate(-Math.PI / 2);
  ctx.fillText(spec.yLabel, 0, 0);
  ctx.restore();

  // Legend
  const legendItems = spec.series
    .filter((s) => s.inLegend !== false && s.label)
    .map((s) => ({ label: s.label, color: s.color, width: s.width, dashed: !!s.dashed }));
  if (spec.baseline && !spec.logY) {
    legendItems.push({ label: spec.baseline.label, color: axisCol, width: 1.5, dashed: true });
  }
  if (legendItems.length > 0) {
    ctx.font = '11px "DejaVu Sans", sans-serif';
    const lineH = 16;
    const sampleW = 22;
    const maxW = Math.max(...legendItems.map((it) => ctx.measureText(it.label).width));
    const isRight = L.legendCorner === 'tr' || L.legendCorner === 'br';
    const isBottom = L.legendCorner === 'bl' || L.legendCorner === 'br';
    const lx = isRight ? x1 - (sampleW + 8 + maxW) - 8 : x0 + 10;
    const lyStart = isBottom ? y1 - legendItems.length * lineH - 6 : y0 + 14;
    ctx.textAlign = 'left';
    legendItems.forEach((it, idx) => {
      const ly = lyStart + idx * lineH;
      ctx.save();
      ctx.strokeStyle = it.color;
      ctx.lineWidth = it.width;
      if (it.dashed) ctx.setLineDash([5.6, 2.4]);
      ctx.beginPath();
      ctx.moveTo(lx, ly);
      ctx.lineTo(lx + sampleW, ly);
      ctx.stroke();
      ctx.restore();
      ctx.fillStyle = textCol;
      ctx.fillText(it.label, lx + sampleW + 6, ly + 4);
    });
  }

  return new Promise((resolve) => canvas.toBlob((blob) => resolve(blob), 'image/png'));
}

export function buildCsv(
  steps: number[],
  times: number[] | null,
  columns: { name: string; values: (number | null)[] }[]
): string {
  const header = ['step', 'wall_time', ...columns.map((c) => csvEsc(c.name))].join(',');
  const rows: string[] = [header];
  for (let i = 0; i < steps.length; i++) {
    const wt = times && Number.isFinite(times[i]) && times[i] > 0 ? formatCTIso(times[i]) : '';
    const vals = columns.map((c) => {
      const v = c.values[i];
      return v == null || !Number.isFinite(v) ? '' : String(v);
    });
    rows.push([String(steps[i]), wt, ...vals].join(','));
  }
  return rows.join('\n') + '\n';
}

function csvEsc(s: string): string {
  if (s.includes(',') || s.includes('"') || s.includes('\n')) {
    return `"${s.replace(/"/g, '""')}"`;
  }
  return s;
}

export function exportFileName(entity: string, metric: string, ext: string): string {
  const safeEnt = entity.replace(/[^a-zA-Z0-9_-]+/g, '_');
  const safeMet = metric.replace(/\//g, '-').replace(/[^a-zA-Z0-9_-]+/g, '_');
  return `${safeEnt}_${safeMet}_${formatFilenameStamp()}.${ext}`;
}

export function triggerDownload(blob: Blob, filename: string) {
  const url = URL.createObjectURL(blob);
  const a = document.createElement('a');
  a.href = url;
  a.download = filename;
  document.body.appendChild(a);
  a.click();
  document.body.removeChild(a);
  window.setTimeout(() => URL.revokeObjectURL(url), 1000);
}
