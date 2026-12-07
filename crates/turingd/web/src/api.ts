import { decodeSeriesBin } from './math';
import type {
  BootSnapshot,
  DecodedRunSeries,
  LogChunkResponse,
  ProcSample,
  RunConfigPayload,
  SysColumnar,
} from './types';

// Worker RPC bridge (falls back gracefully in non-Worker environments)
let worker: Worker | null = null;
let rpcId = 1;
const pendingRpc = new Map<number, { resolve: (v: any) => void; reject: (e: any) => void }>();

function getWorker(): Worker | null {
  if (typeof Worker === 'undefined') return null;
  if (!worker) {
    try {
      worker = new Worker(new URL('./worker.ts', import.meta.url), { type: 'module' });
      worker.onmessage = (e: MessageEvent) => {
        const { id, ok, res, err } = e.data;
        const p = pendingRpc.get(id);
        if (!p) return;
        pendingRpc.delete(id);
        if (ok) p.resolve(res);
        else p.reject(new Error(err));
      };
    } catch {
      return null;
    }
  }
  return worker;
}

export function workerCall<T>(op: string, payload: unknown, transfer?: Transferable[]): Promise<T> {
  const w = getWorker();
  if (!w) {
    return Promise.reject(new Error('worker unavailable'));
  }
  const id = rpcId++;
  return new Promise<T>((resolve, reject) => {
    pendingRpc.set(id, { resolve, reject });
    if (transfer && transfer.length > 0) {
      w.postMessage({ id, op, payload }, transfer);
    } else {
      w.postMessage({ id, op, payload });
    }
  });
}

// Simple LRU Map (insertion order)
class SimpleLru<V> {
  private map = new Map<string, V>();
  constructor(private max: number) {}
  get(k: string): V | undefined {
    const v = this.map.get(k);
    if (v !== undefined) {
      this.map.delete(k);
      this.map.set(k, v);
    }
    return v;
  }
  set(k: string, v: V) {
    if (this.map.has(k)) this.map.delete(k);
    this.map.set(k, v);
    if (this.map.size > this.max) {
      const oldest = this.map.keys().next().value;
      if (oldest !== undefined) this.map.delete(oldest);
    }
  }
  delete(k: string) {
    this.map.delete(k);
  }
}

export const seriesCache = new SimpleLru<DecodedRunSeries>(48);
const seriesInFlight = new Map<string, Promise<DecodedRunSeries | null>>();
const configCache = new SimpleLru<RunConfigPayload>(48);

export async function fetchRunSeries(runId: string, force = false): Promise<DecodedRunSeries | null> {
  if (!force) {
    const cached = seriesCache.get(runId);
    if (cached) return cached;
    const inflight = seriesInFlight.get(runId);
    if (inflight) return inflight;
  }
  const p = (async () => {
    try {
      const resp = await fetch(`/api/runs/${encodeURIComponent(runId)}/series.bin`);
      if (!resp.ok) return null;
      const buf = await resp.arrayBuffer();
      // For buffers > 64 KB offload JSON header parse to worker, else instant inline zero-copy decode
      let decoded: DecodedRunSeries;
      if (buf.byteLength > 65536 && getWorker()) {
        try {
          decoded = await workerCall<DecodedRunSeries>('decodeSeries', buf, [buf]);
        } catch {
          decoded = decodeSeriesBin(buf);
        }
      } else {
        decoded = decodeSeriesBin(buf);
      }
      seriesCache.set(runId, decoded);
      return decoded;
    } catch {
      return null;
    } finally {
      seriesInFlight.delete(runId);
    }
  })();
  seriesInFlight.set(runId, p);
  return p;
}

export async function fetchRunConfig(runId: string): Promise<RunConfigPayload | null> {
  const cached = configCache.get(runId);
  if (cached) return cached;
  try {
    const resp = await fetch(`/api/runs/${encodeURIComponent(runId)}/config`);
    if (!resp.ok) return null;
    const data: RunConfigPayload = await resp.json();
    configCache.set(runId, data);
    return data;
  } catch {
    return null;
  }
}

export async function fetchRunLog(
  runId: string,
  file: string,
  before?: number,
  limit = 400
): Promise<LogChunkResponse> {
  const params = new URLSearchParams({ file, limit: String(limit) });
  if (before !== undefined) params.set('before', String(before));
  const resp = await fetch(`/api/runs/${encodeURIComponent(runId)}/log?${params}`);
  if (!resp.ok) {
    return { file, lines: [], next_before: 0, has_more: false, size: 0 };
  }
  return resp.json();
}

export async function fetchRunProc(
  runId: string,
  from?: number,
  to?: number
): Promise<ProcSample[]> {
  const params = new URLSearchParams();
  if (from !== undefined) params.set('from', String(from));
  if (to !== undefined) params.set('to', String(to));
  const resp = await fetch(`/api/runs/${encodeURIComponent(runId)}/proc?${params}`);
  if (!resp.ok) return [];
  return resp.json();
}

export async function fetchSysHistory(from: number, to: number): Promise<SysColumnar | null> {
  try {
    const resp = await fetch(`/api/sys?from=${from}&to=${to}`);
    if (!resp.ok) return null;
    return resp.json();
  } catch {
    return null;
  }
}

export async function fetchSnapshot(): Promise<BootSnapshot | null> {
  try {
    const resp = await fetch('/api/snapshot');
    if (!resp.ok) return null;
    return resp.json();
  } catch {
    return null;
  }
}

export function postAckEvents(): void {
  fetch('/api/events/ack', { method: 'POST' }).catch(() => {});
}

export function clipUrl(runId: string, tag: string, step: number, v?: number, dl = false): string {
  const base = `/clip/${encodeURIComponent(runId)}/${encodeURIComponent(tag)}/${step}.gif`;
  const qs: string[] = [];
  if (v !== undefined) qs.push(`v=${Math.round(v)}`);
  if (dl) qs.push('dl=1');
  return qs.length ? `${base}?${qs.join('&')}` : base;
}

export function clipMp4Url(runId: string, tag: string, step: number, scale?: number): string {
  const base = `/clip/${encodeURIComponent(runId)}/${encodeURIComponent(tag)}/${step}.mp4`;
  return scale ? `${base}?scale=${scale}` : base;
}
