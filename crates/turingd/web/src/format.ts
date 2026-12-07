// Pure formatting helpers: Central Time ("CT"), true Unicode minus, durations,
// variant palettes (paper + CVD-checked dark), and random baselines.

export const MINUS = '\u2212';

export const PAPER_VARIANT_COLORS = [
  '#1f5fbf',
  '#f47230',
  '#00b894',
  '#f2a600',
  '#ee7fac',
  '#008a17',
] as const;

// Verified WCAG AA/AAA (>= 6.69:1 vs #0E1320) & CVD Lab dE76 >= 10.0 across deuteranopia/protanopia/tritanopia
export const DARK_VARIANT_COLORS = [
  '#5B9BFF',
  '#FF8547',
  '#2EE0BC',
  '#F7C137',
  '#F27EB8',
  '#42C45B',
] as const;

export const RANDOM_BASELINES: Record<string, number> = {
  atari_pong: -20.7,
  atari_breakout: 1.7,
  atari_boxing: 0.1,
  metadrive_drive: 14.8,
  metaworld_reach: 974.5,
  metaworld_push: 23.6,
  'metaworld_pick-place': 6.0,
};

const TZ = 'America/Chicago';

const fmtTimeHMS = new Intl.DateTimeFormat('en-US', {
  timeZone: TZ,
  hour12: false,
  hour: '2-digit',
  minute: '2-digit',
  second: '2-digit',
});

const fmtTimeHM = new Intl.DateTimeFormat('en-US', {
  timeZone: TZ,
  hour12: false,
  hour: '2-digit',
  minute: '2-digit',
});

const fmtDayHM = new Intl.DateTimeFormat('en-US', {
  timeZone: TZ,
  weekday: 'short',
  hour12: false,
  hour: '2-digit',
  minute: '2-digit',
});

const fmtDateHM = new Intl.DateTimeFormat('en-US', {
  timeZone: TZ,
  month: 'short',
  day: 'numeric',
  hour12: false,
  hour: '2-digit',
  minute: '2-digit',
});

const fmtIsoParts = new Intl.DateTimeFormat('en-US', {
  timeZone: TZ,
  year: 'numeric',
  month: '2-digit',
  day: '2-digit',
  hour: '2-digit',
  minute: '2-digit',
  second: '2-digit',
  hour12: false,
  timeZoneName: 'shortOffset',
});

export function formatCTClock(epochSec: number): string {
  return `${fmtTimeHMS.format(new Date(epochSec * 1000))} CT`;
}

export function formatCTShort(epochSec: number | null | undefined): string {
  if (epochSec == null || !Number.isFinite(epochSec) || epochSec <= 0) return '-';
  const d = new Date(epochSec * 1000);
  const now = Date.now();
  const diffDays = Math.abs(now - epochSec * 1000) / 86400_000;
  if (diffDays < 0.7) {
    return `${fmtTimeHM.format(d)} CT`;
  }
  if (diffDays < 5) {
    return `${fmtDayHM.format(d)} CT`;
  }
  return `${fmtDateHM.format(d)} CT`;
}

export function formatCTIso(epochSec: number): string {
  if (!Number.isFinite(epochSec) || epochSec <= 0) return '';
  const parts = fmtIsoParts.formatToParts(new Date(epochSec * 1000));
  const get = (t: string) => parts.find((p) => p.type === t)?.value ?? '';
  const tzRaw = get('timeZoneName'); // e.g. "GMT-6" or "GMT-5"
  const m = tzRaw.match(/GMT([+-])(\d+)(?::(\d+))?/);
  const off = m
    ? `${m[1]}${m[2].padStart(2, '0')}:${(m[3] ?? '00').padStart(2, '0')}`
    : '-06:00';
  const hr = get('hour') === '24' ? '00' : get('hour');
  return `${get('year')}-${get('month')}-${get('day')}T${hr}:${get('minute')}:${get('second')}${off}`;
}

export function formatFilenameStamp(epochSec = Date.now() / 1000): string {
  const parts = fmtIsoParts.formatToParts(new Date(epochSec * 1000));
  const get = (t: string) => parts.find((p) => p.type === t)?.value ?? '';
  const hr = get('hour') === '24' ? '00' : get('hour');
  return `${get('year')}${get('month')}${get('day')}-${hr}${get('minute')}`;
}

export function formatNum(v: number | null | undefined, digits = 1): string {
  if (v == null || !Number.isFinite(v)) return '-';
  const abs = Math.abs(v);
  const s = abs.toFixed(digits);
  return v < 0 && Number(s) !== 0 ? `${MINUS}${s}` : s;
}

export function formatSigned(v: number | null | undefined, digits = 1): string {
  if (v == null || !Number.isFinite(v)) return '-';
  if (v > 0) return `+${v.toFixed(digits)}`;
  if (v < 0) return `${MINUS}${Math.abs(v).toFixed(digits)}`;
  return (0).toFixed(digits);
}

export function formatStep(step: number | null | undefined): string {
  if (step == null || !Number.isFinite(step)) return '-';
  if (step === 0) return '0';
  const sign = step < 0 ? MINUS : '';
  const a = Math.abs(step);
  if (a >= 1_000_000) {
    const m = a / 1_000_000;
    return `${sign}${Number.isInteger(m) ? m.toFixed(0) : m.toFixed(2).replace(/0+$/, '').replace(/\.$/, '')}M`;
  }
  if (a >= 1_000) {
    const k = a / 1_000;
    return `${sign}${Math.round(k)}k`;
  }
  return `${sign}${Math.round(a)}`;
}

export function formatDuration(secs: number | null | undefined): string {
  if (secs == null || !Number.isFinite(secs) || secs < 0) return '-';
  const s = Math.round(secs);
  if (s < 60) return `${s}s`;
  const m = Math.floor(s / 60);
  if (m < 60) return `${m}m`;
  const h = Math.floor(m / 60);
  const rm = m % 60;
  if (h < 24) return `${h}h ${String(rm).padStart(2, '0')}m`;
  const d = Math.floor(h / 24);
  const rh = h % 24;
  return `${d}d ${rh}h`;
}

export function formatEta(secs: number | null | undefined): string {
  if (secs == null || !Number.isFinite(secs)) return '-';
  return `~${formatDuration(secs)}`;
}

export function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
}

export function variantColorMap(
  variants: string[],
  surface: 'dark' | 'paper' = 'dark'
): Map<string, string> {
  const unique = Array.from(new Set(variants)).sort();
  const palette = surface === 'paper' ? PAPER_VARIANT_COLORS : DARK_VARIANT_COLORS;
  const map = new Map<string, string>();
  unique.forEach((v, idx) => {
    map.set(v, palette[idx % palette.length]);
  });
  return map;
}

export function stripSeedFromName(name: string): string {
  return name.replace(/_s\d+$/, '');
}

export function copyText(text: string): boolean {
  if (navigator.clipboard && window.isSecureContext) {
    navigator.clipboard.writeText(text).catch(() => {});
    return true;
  }
  const ta = document.createElement('textarea');
  ta.value = text;
  ta.style.position = 'fixed';
  ta.style.left = '-9999px';
  document.body.appendChild(ta);
  ta.select();
  let ok = false;
  try {
    ok = document.execCommand('copy');
  } catch {
    ok = false;
  }
  document.body.removeChild(ta);
  return ok;
}
