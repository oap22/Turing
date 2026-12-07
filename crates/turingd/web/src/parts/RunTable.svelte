<script lang="ts">
  import { variantColorMap } from '../format';
  import { classifyRunCategory, stateOrder, store } from '../store.svelte';
  import type { BatchSummary, RunSummary, StatusFilter } from '../types';
  import RunRow from './RunRow.svelte';
  import { onMount } from 'svelte';

  let filterInput: HTMLInputElement | null = $state(null);

  interface FlatItem {
    kind: 'batch' | 'run';
    key: string;
    batch?: BatchSummary;
    run?: RunSummary;
    variantColor?: string;
    indented?: boolean;
  }

  function matchesText(r: RunSummary, raw: string): boolean {
    const q = raw.trim();
    if (!q) return true;
    for (const tok of q.split(/\s+/)) {
      const idx = tok.indexOf(':');
      if (idx > 0) {
        const k = tok.slice(0, idx).toLowerCase();
        const v = tok.slice(idx + 1).toLowerCase();
        if (k === 'variant' && !r.variant.toLowerCase().includes(v)) return false;
        if (k === 'seed' && String(r.seed ?? '') !== v) return false;
        if (k === 'state' && !r.state.toLowerCase().includes(v)) return false;
        if (k === 'issue' && !(r.issue ?? '').toLowerCase().includes(v)) return false;
      } else {
        const l = tok.toLowerCase();
        const hay = `${r.name} ${r.variant} ${r.state} ${r.issue ?? ''} ${r.job_folder}`.toLowerCase();
        if (!hay.includes(l)) return false;
      }
    }
    return true;
  }

  function matchesStatus(r: RunSummary, sf: StatusFilter): boolean {
    if (sf === 'all') return true;
    const { cat } = classifyRunCategory(r);
    if (sf === 'running') return cat === 'running';
    if (sf === 'danger') return cat === 'danger';
    if (sf === 'done') return cat === 'done';
    return true;
  }

  let counts = $derived.by(() => {
    let all = 0;
    let running = 0;
    let danger = 0;
    let done = 0;
    for (const r of Object.values(store.runs)) {
      if (r.is_past_attempt) continue;
      all++;
      const { cat } = classifyRunCategory(r);
      if (cat === 'running') running++;
      else if (cat === 'danger') danger++;
      else if (cat === 'done') done++;
    }
    return { all, running, danger, done };
  });

  let flatData = $derived.by(() => {
    const items: FlatItem[] = [];
    const visibleRunIds: string[] = [];
    const allRuns = Object.values(store.runs);
    const hasFilter = store.filterText.trim().length > 0 || store.statusFilter !== 'all';

    for (const batch of store.batches) {
      const batchRuns = allRuns.filter(
        (r) =>
          r.batch_id === batch.id &&
          !r.is_past_attempt &&
          matchesStatus(r, store.statusFilter) &&
          matchesText(r, store.filterText)
      );
      if (hasFilter && batchRuns.length === 0) continue;

      const colorMap = variantColorMap(
        allRuns.filter((r) => r.batch_id === batch.id).map((r) => r.variant),
        store.theme === 'light' ? 'paper' : 'dark'
      );

      items.push({ kind: 'batch', key: `b:${batch.id}`, batch });

      const expanded = hasFilter || !!store.expandedBatches[batch.id];
      if (!expanded) continue;

      const sorted = [...batchRuns].sort((a, b) => {
        const ca = classifyRunCategory(a).cat;
        const cb = classifyRunCategory(b).cat;
        const rank = (c: string) => (c === 'danger' ? 0 : c === 'running' ? 1 : c === 'queued' ? 2 : 3);
        const rc = rank(ca) - rank(cb);
        if (rc !== 0) return rc;
        const sc = stateOrder(a.state) - stateOrder(b.state);
        if (sc !== 0) return sc;
        if (a.state === 'queued' && b.state === 'queued') {
          return (a.queue_pos ?? 9999) - (b.queue_pos ?? 9999);
        }
        return (b.started_at ?? 0) - (a.started_at ?? 0);
      });

      for (const r of sorted) {
        items.push({
          kind: 'run',
          key: `r:${r.id}`,
          run: r,
          variantColor: colorMap.get(r.variant) ?? '#6B9BF2',
          indented: false,
        });
        visibleRunIds.push(r.id);

        if (store.expandedAttempts[r.id] && r.attempts && r.attempts.length > 0) {
          for (const att of r.attempts) {
            const pastRun = store.runs[att.run_id];
            if (pastRun) {
              items.push({
                kind: 'run',
                key: `r:${pastRun.id}`,
                run: pastRun,
                variantColor: colorMap.get(pastRun.variant) ?? '#6B9BF2',
                indented: true,
              });
              visibleRunIds.push(pastRun.id);
            }
          }
        }
      }
    }

    return { items, visibleRunIds };
  });

  onMount(() => {
    const onMove = (e: Event) => {
      const delta = (e as CustomEvent<number>).detail;
      const ids = flatData.visibleRunIds;
      if (ids.length === 0) return;
      const curIdx = store.selectedRunId ? ids.indexOf(store.selectedRunId) : -1;
      const nextIdx =
        curIdx < 0 ? 0 : Math.max(0, Math.min(ids.length - 1, curIdx + delta));
      store.selectRun(ids[nextIdx]);
    };
    const onFocusFilter = () => {
      filterInput?.focus();
      filterInput?.select();
    };
    window.addEventListener('rv-move-row', onMove);
    window.addEventListener('rv-focus-filter', onFocusFilter);
    return () => {
      window.removeEventListener('rv-move-row', onMove);
      window.removeEventListener('rv-focus-filter', onFocusFilter);
    };
  });
</script>

<aside class="pane-left" class:drawer-open={store.drawerOpen}>
  <div class="sidebar-top">
    <input
      bind:this={filterInput}
      type="search"
      placeholder="Search runs..."
      value={store.filterText}
      oninput={(e) => (store.filterText = (e.target as HTMLInputElement).value)}
    />

    <!-- Clean 4-way segmented status filter -->
    <div class="sidebar-seg">
      <button
        class:active={store.statusFilter === 'all'}
        onpointerdown={() => (store.statusFilter = 'all')}
        title={`All runs (${counts.all})`}
      >All</button>
      <button
        class:active={store.statusFilter === 'running'}
        onpointerdown={() => (store.statusFilter = 'running')}
        title={`Active / Running (${counts.running})`}
      >
        <span class="dot-sm" style="background:var(--real)"></span>
        <span class="mono">{counts.running}</span>
      </button>
      <button
        class:active={store.statusFilter === 'danger'}
        onpointerdown={() => (store.statusFilter = 'danger')}
        title={`Issues / Stalled / Failed (${counts.danger})`}
      >
        <span class="dot-sm" style="background:var(--error)"></span>
        <span class="mono">{counts.danger}</span>
      </button>
      <button
        class:active={store.statusFilter === 'done'}
        onpointerdown={() => (store.statusFilter = 'done')}
        title={`Completed (${counts.done})`}
      >
        <span class="dot-sm" style="background:var(--ok)"></span>
        <span class="mono">{counts.done}</span>
      </button>
    </div>
  </div>

  <div class="table-scroll">
    {#if flatData.items.length === 0}
      <div style="padding:28px 16px;color:var(--fog);font-size:12.5px;text-align:center">
        No matching runs
      </div>
    {:else}
      {#each flatData.items as item (item.key)}
        {#if item.kind === 'batch' && item.batch}
          {@const b = item.batch}
          <!-- svelte-ignore a11y_no_static_element_interactions -->
          <div class="batch-hdr" onpointerdown={() => store.toggleBatch(b.id)}>
            <span style="font-size:10px;width:10px;opacity:0.7">
              {store.expandedBatches[b.id] ? '▾' : '▸'}
            </span>
            <span class="batch-hdr-name">{b.job_folder}</span>
            <button
              class="batch-compare-btn"
              onpointerdown={(e) => {
                e.stopPropagation();
                store.pinWholeBatch(b.id);
              }}
            >compare</button>
            <span class="mono" style="font-size:11px;opacity:0.75">{b.done_count}/{b.total_count}</span>
          </div>
        {:else if item.kind === 'run' && item.run}
          <RunRow
            run={item.run}
            variantColor={item.variantColor ?? '#6B9BF2'}
            indented={!!item.indented}
          />
        {/if}
      {/each}
    {/if}
  </div>
</aside>
