import { clipUrl, fetchRunSeries, seriesCache } from './api';
import type { ClipMeta } from './types';

const decodedClips = new Map<string, HTMLImageElement>();
const inflightClips = new Map<string, Promise<string | null>>();
let hoverTimer: number | null = null;

export function prefetchClip(url: string): Promise<string | null> {
  if (decodedClips.has(url)) return Promise.resolve(url);
  const existing = inflightClips.get(url);
  if (existing) return existing;

  const p = new Promise<string | null>((resolve) => {
    const img = new Image();
    img.decoding = 'async';
    img.onload = () => {
      const done = () => {
        // Cap in-memory decoded images to 48
        if (decodedClips.size >= 48) {
          const oldest = decodedClips.keys().next().value;
          if (oldest) decodedClips.delete(oldest);
        }
        decodedClips.set(url, img);
        inflightClips.delete(url);
        resolve(url);
      };
      if (typeof img.decode === 'function') {
        img.decode().then(done).catch(done);
      } else {
        done();
      }
    };
    img.onerror = () => {
      inflightClips.delete(url);
      resolve(null);
    };
    img.src = url;
  });
  inflightClips.set(url, p);
  return p;
}

export function isClipReady(url: string): boolean {
  return decodedClips.has(url);
}

/**
 * Rule 5: Hovering or keyboard-focusing a row for 60 ms prefetches that run's
 * full binary series and its latest open_loop & eval_video clips.
 */
export function scheduleRowPrefetch(runId: string) {
  cancelRowPrefetch();
  hoverTimer = window.setTimeout(async () => {
    hoverTimer = null;
    const data = await fetchRunSeries(runId);
    if (!data || !data.clips.length) return;
    prefetchLatestDefaultClips(runId, data.clips);
  }, 60);
}

export function cancelRowPrefetch() {
  if (hoverTimer !== null) {
    clearTimeout(hoverTimer);
    hoverTimer = null;
  }
}

export function prefetchLatestDefaultClips(runId: string, clips: ClipMeta[]) {
  for (const tag of ['open_loop', 'eval_video']) {
    let latest: ClipMeta | null = null;
    for (const c of clips) {
      if (c.tag === tag && (!latest || c.step > latest.step)) {
        latest = c;
      }
    }
    if (latest) {
      prefetchClip(clipUrl(runId, latest.tag, latest.step, latest.v));
    }
  }
}

export function prefetchSliderNeighbors(
  runId: string,
  clips: ClipMeta[],
  steps: number[],
  currentIdx: number,
  activeTags: string[]
) {
  for (const delta of [-1, 1, -2, 2]) {
    const idx = currentIdx + delta;
    if (idx < 0 || idx >= steps.length) continue;
    const step = steps[idx];
    for (const tag of activeTags) {
      let best: ClipMeta | null = null;
      for (const c of clips) {
        if (c.tag === tag && c.step <= step && (!best || c.step > best.step)) {
          best = c;
        }
      }
      if (best) {
        prefetchClip(clipUrl(runId, best.tag, best.step, best.v));
      }
    }
  }
}

export function hasSeriesCached(runId: string): boolean {
  return seriesCache.get(runId) !== undefined;
}
