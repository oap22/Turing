import { clipUrl, fetchRunSeries, postAckEvents, seriesCache } from './api';
import { formatSigned, formatStep } from './format';
import { prefetchClip } from './prefetch';
import type {
  ActivityFeedItem,
  BatchSummary,
  BootSnapshot,
  ChartSurface,
  ClipMeta,
  DecodedRunSeries,
  DetailTab,
  EventItem,
  ProcSample,
  RunSummary,
  SmoothLevel,
  StatusFilter,
  SysColumnar,
  SystemSample,
  ThemeMode,
  ViewMode,
  XAxisMode,
} from './types';

export interface ToastItem {
  id: number;
  sev: string;
  text: string;
  runId: string | null;
}

export type SortCol = 'state' | 'name' | 'progress' | 'eval' | 'fps' | 'eta';

const STATE_RANK: Record<string, number> = {
  training: 0,
  starting: 1,
  retrying: 2,
  scoring: 3,
  failed: 4,
  interrupted: 5,
  refused: 6,
  queued: 7,
  'done-warn': 8,
  'done-clean': 9,
  done: 9,
  unknown: 10,
};

export function stateOrder(s: string): number {
  if (s.startsWith('scoring')) return 3;
  return STATE_RANK[s] ?? 10;
}

export type RunCategory = 'done' | 'running' | 'danger' | 'queued';

/**
 * Owen's 3-colour status model:
 * - green  ('done'):    completed cleanly (no red health)
 * - yellow ('running'): training / starting / scoring (and no red health/stall)
 * - red    ('danger'):  failed, interrupted, refused, retrying, stalled, or any red health flag
 * - grey   ('queued'):  waiting in queue
 */
export function classifyRunCategory(r: RunSummary): {
  cat: RunCategory;
  dangerLabel: string | null;
} {
  const redFlag = r.health.find((h) => h.sev === 'red');
  if (r.state === 'failed') return { cat: 'danger', dangerLabel: r.exit_train != null ? `exit ${r.exit_train}` : 'failed' };
  if (r.state === 'interrupted') return { cat: 'danger', dangerLabel: 'interrupted' };
  if (r.state === 'refused') return { cat: 'danger', dangerLabel: 'refused' };
  if (r.state === 'retrying') return { cat: 'danger', dangerLabel: 'retrying' };
  if (redFlag) {
    const lbl =
      redFlag.code === 'stalled'
        ? 'stalled'
        : redFlag.code === 'nan_train' || redFlag.code === 'nan_other'
          ? 'NaN'
          : redFlag.code === 'grad_scale'
            ? 'grad collapse'
            : redFlag.code === 'process_died'
              ? 'died'
              : 'error';
    return { cat: 'danger', dangerLabel: lbl };
  }
  if (r.state === 'training' || r.state === 'starting' || r.state.startsWith('scoring')) {
    const amberStall = r.health.find((h) => h.code === 'stalled' || h.code === 'scoring_stalled');
    if (amberStall) return { cat: 'danger', dangerLabel: 'slow / stalled' };
    return { cat: 'running', dangerLabel: null };
  }
  if (r.state.startsWith('done')) {
    return { cat: 'done', dangerLabel: null };
  }
  return { cat: 'queued', dangerLabel: null };
}

function loadSavedTheme(): ThemeMode {
  try {
    const v = localStorage.getItem('rv_theme');
    if (v === 'light' || v === 'dark') return v;
  } catch {}
  return 'dark';
}

function loadSavedSurface(): ChartSurface {
  try {
    const v = localStorage.getItem('rv_chart_surface');
    if (v === 'paper' || v === 'dark') return v;
  } catch {}
  return loadSavedTheme() === 'light' ? 'paper' : 'dark';
}

export class AppStore {
  // Core server data
  batches = $state<BatchSummary[]>([]);
  runs = $state<Record<string, RunSummary>>({});
  sysCurrent = $state<SystemSample | null>(null);
  sysRecent = $state<SysColumnar>({
    ts: [],
    gpu_util: [],
    gpu_mem_used_mb: [],
    gpu_mem_total_mb: [],
    gpu_power_w: [],
    gpu_temp_c: [],
    gpu_clock_mhz: [],
    gpu_glitch: [],
    cpu_pct: [],
    ram_used_gb: [],
    ram_total_gb: [],
    disk_free_gb: [],
  });
  events = $state<EventItem[]>([]);
  liveFeed = $state<ActivityFeedItem[]>([]);
  toasts = $state<ToastItem[]>([]);
  ffmpegOk = $state(true);

  // Version counters
  seriesVersion = $state(0);
  sysVersion = $state(0);
  logVersion = $state(0);

  // Active series & proc state
  activeSeries = $state<DecodedRunSeries | null>(null);
  procLatest = $state<Record<string, ProcSample>>({});
  liveLogLines = $state<Record<string, string[]>>({});

  // Connection & perf
  lastSeq = $state(0);
  connState = $state<'ok' | 'amber' | 'red'>('amber');
  lastMsgAt = $state(Date.now());
  serverClockOffsetMs = $state(0);
  tabHidden = $state(false);
  perfOpen = $state(false);
  fpsNow = $state(60);
  worstFrameMs = $state(0);
  lastWsAgeMs = $state(0);
  msgsPerSec = $state(0);
  lastSelectMs = $state(0);

  // Navigation & selection
  view = $state<ViewMode>('runs');
  detailTab = $state<DetailTab>('overview');
  selectedRunId = $state<string | null>(null);
  pinnedIds = $state<string[]>([]);
  expandedBatches = $state<Record<string, boolean>>({});
  expandedAttempts = $state<Record<string, boolean>>({});
  drawerOpen = $state(false);

  // Sidebar filter & sort
  statusFilter = $state<StatusFilter>('all');
  filterText = $state('');
  sortCol = $state<SortCol>('state');
  sortAsc = $state(true);

  // Chart & clip controls (rewind slider controls BOTH clips AND graphs!)
  theme = $state<ThemeMode>(loadSavedTheme());
  chartSurface = $state<ChartSurface>(loadSavedSurface());
  xMode = $state<XAxisMode>('step');
  smooth = $state<SmoothLevel>(0);
  logY = $state(false);
  showBand = $state(false);
  compareGroupBy = $state<'variant' | 'name'>('variant');
  clipTab = $state<1 | 2 | 3 | 4>(1);
  clipLive = $state(true);
  clipSliderStep = $state<number | null>(null);
  activeLogTab = $state<'train' | 'post' | 'queue' | 'console'>('train');

  // Drawers & modals
  configOpen = $state(false);
  eventsOpen = $state(false);
  helpOpen = $state(false);
  focusedChartId = $state<string | null>(null);

  private wsSubCallback: ((runId: string | null, log: string) => void) | null = null;
  private toastId = 1;
  private feedId = 1;
  private msgCounter = 0;
  private bootPrefetched = false;

  setWsSubCallback(cb: (runId: string | null, log: string) => void) {
    this.wsSubCallback = cb;
  }

  pushFeed(sev: ActivityFeedItem['sev'], title: string, detail: string, runId: string | null = null) {
    const item: ActivityFeedItem = {
      id: this.feedId++,
      ts: Date.now() / 1000,
      sev,
      title,
      detail,
      runId,
    };
    this.liveFeed = [item, ...this.liveFeed.slice(0, 79)];
  }

  applySnapshot(snap: BootSnapshot) {
    this.lastSeq = snap.seq;
    this.ffmpegOk = snap.ffmpeg_ok;
    this.serverClockOffsetMs = snap.server_time * 1000 - Date.now();
    this.batches = snap.batches;

    const map: Record<string, RunSummary> = {};
    for (const r of snap.runs) {
      map[r.id] = r;
    }
    this.runs = map;

    if (snap.sys_current) this.sysCurrent = snap.sys_current;
    if (snap.sys_recent) this.sysRecent = snap.sys_recent;
    this.events = snap.events ?? [];
    this.sysVersion++;

    // Seed live activity feed from recent events on first boot
    if (this.liveFeed.length === 0 && this.events.length > 0) {
      this.liveFeed = [...this.events]
        .reverse()
        .slice(0, 40)
        .map((ev) => ({
          id: this.feedId++,
          ts: ev.ts,
          sev: ev.sev === 'red' ? 'danger' : ev.sev === 'amber' ? 'running' : 'info',
          title: ev.kind.replace(/_/g, ' '),
          detail: ev.text,
          runId: ev.run_id,
        }));
    }

    if (Object.keys(this.expandedBatches).length === 0 && snap.batches.length > 0) {
      this.expandedBatches = { [snap.batches[0].id]: true };
    }

    if (!this.selectedRunId) {
      this.readHash();
    }
    if (!this.selectedRunId || !this.runs[this.selectedRunId]) {
      const first = this.pickDefaultRun();
      if (first) this.selectRun(first, false);
    } else {
      this.loadSelectedSeries(this.selectedRunId);
    }

    this.updateTitleAndFavicon();

    // Proactively prefetch active batch's series & latest clips in background so switching runs is INSTANT!
    if (!this.bootPrefetched) {
      this.bootPrefetched = true;
      window.setTimeout(() => this.prefetchActiveBatch(), 120);
    }
  }

  private async prefetchActiveBatch() {
    const topBatch = this.batches[0];
    if (!topBatch) return;
    const candidates = Object.values(this.runs)
      .filter((r) => r.batch_id === topBatch.id && !r.is_past_attempt && r.state !== 'queued')
      .sort((a, b) => stateOrder(a.state) - stateOrder(b.state))
      .slice(0, 8);

    // Warm eval_video (tiny ~30 KB) and series.bin (~15 KB) first, then open_loop GIFs sequentially
    for (const r of candidates) {
      if (r.id === this.selectedRunId) continue;
      const data = await fetchRunSeries(r.id);
      const ev = r.latest_eval_video ?? data?.clips.filter((c) => c.tag === 'eval_video').at(-1);
      if (ev) prefetchClip(clipUrl(r.id, ev.tag, ev.step, ev.v));
    }
    // Prefetch latest open_loop for top 4 active/done runs so clicking them swaps at 0 ms!
    for (const r of candidates.slice(0, 4)) {
      const ol = r.latest_open_loop ?? seriesCache.get(r.id)?.clips.filter((c) => c.tag === 'open_loop').at(-1);
      if (ol) await prefetchClip(clipUrl(r.id, ol.tag, ol.step, ol.v));
    }
  }

  private pickDefaultRun(): string | null {
    const topBatch = this.batches[0];
    if (!topBatch) return null;
    const list = Object.values(this.runs).filter(
      (r) => r.batch_id === topBatch.id && !r.is_past_attempt
    );
    list.sort((a, b) => stateOrder(a.state) - stateOrder(b.state) || (b.started_at ?? 0) - (a.started_at ?? 0));
    return list[0]?.id ?? null;
  }

  selectRun(runId: string, recordTiming = true) {
    const t0 = performance.now();
    this.selectedRunId = runId;
    this.clipLive = true;
    this.clipSliderStep = null;
    this.drawerOpen = false;

    const r = this.runs[runId];
    if (r && !this.expandedBatches[r.batch_id]) {
      this.expandedBatches = { ...this.expandedBatches, [r.batch_id]: true };
    }

    const cached = seriesCache.get(runId);
    this.activeSeries = cached ?? null;
    this.seriesVersion++;
    this.writeHash();
    this.wsSubCallback?.(runId, this.activeLogTab);

    if (recordTiming) {
      requestAnimationFrame(() => {
        this.lastSelectMs = Math.round((performance.now() - t0) * 10) / 10;
      });
    }

    if (!cached) {
      this.loadSelectedSeries(runId, recordTiming ? t0 : undefined);
    }
  }

  async loadSelectedSeries(runId: string, startT0?: number) {
    const data = await fetchRunSeries(runId);
    if (this.selectedRunId === runId && data) {
      this.activeSeries = data;
      this.seriesVersion++;
      if (startT0 !== undefined) {
        requestAnimationFrame(() => {
          this.lastSelectMs = Math.round((performance.now() - startT0) * 10) / 10;
        });
      }
    }
  }

  setLogTab(tab: 'train' | 'post' | 'queue' | 'console') {
    this.activeLogTab = tab;
    if (this.selectedRunId) {
      this.wsSubCallback?.(this.selectedRunId, tab);
    }
  }

  togglePin(runId: string) {
    if (this.pinnedIds.includes(runId)) {
      this.pinnedIds = this.pinnedIds.filter((id) => id !== runId);
    } else {
      this.pinnedIds = [...this.pinnedIds, runId];
    }
    this.writeHash();
  }

  pinWholeBatch(batchId: string) {
    const ids = Object.values(this.runs)
      .filter((r) => r.batch_id === batchId && !r.is_past_attempt && !r.canary)
      .map((r) => r.id);
    this.pinnedIds = ids;
    this.view = 'compare';
    this.writeHash();
  }

  clearPins() {
    this.pinnedIds = [];
    this.writeHash();
  }

  setView(v: ViewMode) {
    this.view = v;
    this.writeHash();
  }

  toggleBatch(batchId: string) {
    this.expandedBatches = {
      ...this.expandedBatches,
      [batchId]: !this.expandedBatches[batchId],
    };
  }

  toggleAttempts(runId: string) {
    this.expandedAttempts = {
      ...this.expandedAttempts,
      [runId]: !this.expandedAttempts[runId],
    };
  }

  toggleSurface() {
    this.chartSurface = this.chartSurface === 'dark' ? 'paper' : 'dark';
    try {
      localStorage.setItem('rv_chart_surface', this.chartSurface);
    } catch {}
  }

  cycleSmooth() {
    this.smooth = this.smooth === 0 ? 0.6 : this.smooth === 0.6 ? 0.9 : 0;
  }

  toggleXAxis() {
    this.xMode = this.xMode === 'step' ? 'time' : 'step';
  }

  toggleLogY() {
    this.logY = !this.logY;
  }

  toggleBand() {
    this.showBand = !this.showBand;
  }

  setSort(col: SortCol) {
    if (this.sortCol === col) {
      this.sortAsc = !this.sortAsc;
    } else {
      this.sortCol = col;
      this.sortAsc = col === 'state' || col === 'name' || col === 'eta';
    }
  }

  ackEvents() {
    this.events = this.events.map((e) => ({ ...e, ack: true }));
    postAckEvents();
    this.updateTitleAndFavicon();
  }

  addToast(sev: string, text: string, runId: string | null = null) {
    const id = this.toastId++;
    this.toasts = [...this.toasts.slice(-4), { id, sev, text, runId }];
    window.setTimeout(() => {
      this.toasts = this.toasts.filter((t) => t.id !== id);
    }, 5000);
  }

  dismissToast(id: number) {
    this.toasts = this.toasts.filter((t) => t.id !== id);
  }

  onWsMessage(msg: any) {
    this.lastMsgAt = Date.now();
    this.connState = 'ok';
    this.msgCounter++;
    if (typeof msg.srv_ms === 'number') {
      const age = Date.now() - msg.srv_ms + this.serverClockOffsetMs;
      this.lastWsAgeMs = Math.max(0, Math.round(age));
    }
    if (typeof msg.seq === 'number' && msg.seq > this.lastSeq) {
      this.lastSeq = msg.seq;
    }

    switch (msg.t) {
      case 'sys': {
        const s = msg as SystemSample;
        this.sysCurrent = s;
        const r = this.sysRecent;
        r.ts.push(s.ts);
        r.gpu_util.push(s.gpu_util);
        r.gpu_mem_used_mb.push(s.gpu_mem_used_mb);
        r.gpu_mem_total_mb.push(s.gpu_mem_total_mb);
        r.gpu_power_w.push(s.gpu_power_w);
        r.gpu_temp_c.push(s.gpu_temp_c);
        r.gpu_clock_mhz.push(s.gpu_clock_mhz);
        r.gpu_glitch.push(s.gpu_glitch);
        r.cpu_pct.push(s.cpu_pct);
        r.ram_used_gb.push(s.ram_used_gb);
        r.ram_total_gb.push(s.ram_total_gb);
        r.disk_free_gb.push(s.disk_free_gb);
        if (r.ts.length > 600) {
          r.ts.shift();
          r.gpu_util.shift();
          r.gpu_mem_used_mb.shift();
          r.gpu_mem_total_mb.shift();
          r.gpu_power_w.shift();
          r.gpu_temp_c.shift();
          r.gpu_clock_mhz.shift();
          r.gpu_glitch.shift();
          r.cpu_pct.shift();
          r.ram_used_gb.shift();
          r.ram_total_gb.shift();
          r.disk_free_gb.shift();
        }
        this.sysVersion++;
        break;
      }
      case 'run': {
        const updated = msg as RunSummary;
        const prev = this.runs[updated.id];
        this.runs[updated.id] = updated;
        if (prev && prev.state !== updated.state) {
          const sev = updated.state.startsWith('done')
            ? 'ok'
            : updated.state === 'failed' || updated.state === 'interrupted'
              ? 'danger'
              : 'running';
          this.pushFeed(sev, updated.name, `state changed: ${prev.state} → ${updated.state}`, updated.id);
        }
        this.updateTitleAndFavicon();
        break;
      }
      case 'batch': {
        const b = msg as BatchSummary;
        const idx = this.batches.findIndex((x) => x.id === b.id);
        if (idx >= 0) this.batches[idx] = b;
        else this.batches = [b, ...this.batches];
        this.updateTitleAndFavicon();
        break;
      }
      case 'pt': {
        const runId: string = msg.id;
        const step: number = msg.step;
        const wall: number = msg.wall;
        const vals: Record<string, number | null> = msg.v ?? {};
        const r = this.runs[runId];
        if (vals['episode/eval_score'] != null) {
          this.pushFeed(
            'running',
            r?.name ?? runId,
            `eval at step ${formatStep(step)}: score ${formatSigned(vals['episode/eval_score'], 1)}`,
            runId
          );
        } else if (vals['train/opt/loss'] != null) {
          this.pushFeed(
            'info',
            r?.name ?? runId,
            `step ${formatStep(step)} · loss ${vals['train/opt/loss']?.toFixed(1)} · fps ${vals['fps/fps']?.toFixed(0) ?? '-'}`,
            runId
          );
        }
        const cached = seriesCache.get(runId);
        if (cached) {
          appendPointToSeries(cached, step, wall, vals);
          if (this.selectedRunId === runId) {
            this.activeSeries = cached;
            this.seriesVersion++;
          }
        }
        break;
      }
      case 'clip': {
        const runId: string = msg.id;
        const cm: ClipMeta = {
          tag: msg.tag,
          step: msg.step,
          v: msg.v,
          bytes: msg.bytes,
          w: msg.w ?? 0,
          h: msg.h ?? 0,
        };
        const r = this.runs[runId];
        if (r) {
          if (cm.tag === 'open_loop') r.latest_open_loop = cm;
          if (cm.tag === 'eval_video') r.latest_eval_video = cm;
        }
        if (cm.tag === 'open_loop' || cm.tag === 'eval_video') {
          prefetchClip(clipUrl(runId, cm.tag, cm.step, cm.v));
          this.pushFeed('info', r?.name ?? runId, `new ${cm.tag} clip at step ${formatStep(cm.step)}`, runId);
        }
        const cached = seriesCache.get(runId);
        if (cached) {
          const existsIdx = cached.clips.findIndex((c) => c.tag === cm.tag && c.step === cm.step);
          if (existsIdx >= 0) cached.clips[existsIdx] = cm;
          else cached.clips.push(cm);
          if (this.selectedRunId === runId) {
            this.seriesVersion++;
          }
        }
        break;
      }
      case 'log': {
        const key = `${msg.id}:${msg.file}`;
        const lines: string[] = msg.lines ?? [];
        const prev = this.liveLogLines[key] ?? [];
        const merged = prev.concat(lines);
        this.liveLogLines[key] = merged.length > 5000 ? merged.slice(merged.length - 5000) : merged;
        this.logVersion++;
        break;
      }
      case 'proc': {
        const ps = msg as ProcSample;
        this.procLatest[ps.run_id] = ps;
        break;
      }
      case 'ev': {
        const ev = msg as EventItem;
        if (!this.events.some((e) => e.id === ev.id)) {
          this.events = [...this.events.slice(-199), ev];
          this.addToast(ev.sev, ev.text, ev.run_id);
          this.pushFeed(
            ev.sev === 'red' ? 'danger' : ev.sev === 'amber' ? 'running' : 'info',
            ev.kind.replace(/_/g, ' '),
            ev.text,
            ev.run_id
          );
          this.updateTitleAndFavicon();
        }
        break;
      }
    }
  }

  sampleMsgsPerSec() {
    this.msgsPerSec = this.msgCounter;
    this.msgCounter = 0;
  }

  updateTitleAndFavicon() {
    if (typeof document === 'undefined') return;
    let running = 0;
    let danger = 0;
    for (const r of Object.values(this.runs)) {
      if (r.is_past_attempt) continue;
      const { cat } = classifyRunCategory(r);
      if (cat === 'running') running++;
      else if (cat === 'danger') danger++;
    }
    const unackRed = this.events.some((e) => !e.ack && e.sev === 'red');
    const parts: string[] = [];
    if (running > 0) parts.push(`${running}\u25B6`);
    if (danger > 0) parts.push(`${danger}\u2717`);
    document.title = parts.length > 0 ? `(${parts.join(' ')}) Run Viewer` : 'Run Viewer';

    const link = document.getElementById('rv-favicon') as HTMLLinkElement | null;
    if (link) {
      const color = unackRed || danger > 0 ? '%23FF5C7A' : running > 0 ? '%23F2B84B' : '%235FD39A';
      link.href = `data:image/svg+xml,<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 16 16'><circle cx='8' cy='8' r='6' fill='${color}'/></svg>`;
    }
  }

  toggleTheme() {
    this.theme = this.theme === 'dark' ? 'light' : 'dark';
    this.chartSurface = this.theme === 'light' ? 'paper' : 'dark';
    if (typeof document !== 'undefined') {
      document.documentElement.dataset.theme = this.theme;
    }
    try {
      localStorage.setItem('rv_theme', this.theme);
      localStorage.setItem('rv_chart_surface', this.chartSurface);
    } catch {}
  }

  readHash() {
    if (typeof location === 'undefined') return;
    const h = location.hash.replace(/^#/, '');
    if (!h) return;
    const p = new URLSearchParams(h);
    const v = p.get('view');
    if (v === 'runs' || v === 'compare' || v === 'system') this.view = v;
    const r = p.get('run');
    if (r && this.runs[r]) this.selectedRunId = r;
    const pins = p.get('pins');
    if (pins) {
      this.pinnedIds = pins.split(',').filter((id) => Boolean(this.runs[id]));
    }
  }

  writeHash() {
    if (typeof history === 'undefined') return;
    const p = new URLSearchParams();
    p.set('view', this.view);
    if (this.selectedRunId) p.set('run', this.selectedRunId);
    if (this.pinnedIds.length > 0) p.set('pins', this.pinnedIds.join(','));
    const next = `#${p.toString()}`;
    if (location.hash !== next) {
      history.replaceState(null, '', next);
    }
  }
}

function appendPointToSeries(
  data: DecodedRunSeries,
  step: number,
  wall: number,
  vals: Record<string, number | null>
) {
  const n = data.n;
  const lastStep = n > 0 ? data.steps[n - 1] : -1;
  if (step === lastStep && n > 0) {
    data.times[n - 1] = wall;
    for (const [k, v] of Object.entries(vals)) {
      let col = data.series[k];
      if (!col) {
        col = new Float64Array(n).fill(Number.NaN);
        data.series[k] = col;
      }
      col[n - 1] = v === null ? Number.NaN : v;
    }
    return;
  }
  const nextN = n + 1;
  const newSteps = new Float64Array(nextN);
  newSteps.set(data.steps);
  newSteps[n] = step;
  data.steps = newSteps;

  const newTimes = new Float64Array(nextN);
  newTimes.set(data.times);
  newTimes[n] = wall;
  data.times = newTimes;

  for (const k of Object.keys(data.series)) {
    const old = data.series[k];
    const next = new Float64Array(nextN);
    next.set(old);
    next[n] = Number.NaN;
    data.series[k] = next;
  }
  for (const [k, v] of Object.entries(vals)) {
    let col = data.series[k];
    if (!col) {
      col = new Float64Array(nextN).fill(Number.NaN);
      data.series[k] = col;
    }
    col[n] = v === null ? Number.NaN : v;
  }
  data.n = nextN;
}

export const store = new AppStore();
