<script lang="ts">
  import { fetchRunConfig } from '../api';
  import { store } from '../store.svelte';
  import type { RunConfigPayload } from '../types';

  let cfg = $state<RunConfigPayload | null>(null);
  let compareCfg = $state<RunConfigPayload | null>(null);
  let search = $state('');
  let diffOnly = $state(false);

  let selectedRun = $derived(store.selectedRunId ? store.runs[store.selectedRunId] : null);
  let diffTargetId = $derived(
    store.pinnedIds.find((id) => id !== store.selectedRunId) ?? null
  );
  let diffTargetRun = $derived(diffTargetId ? store.runs[diffTargetId] : null);

  $effect(() => {
    if (!store.configOpen || !store.selectedRunId) return;
    let cancelled = false;
    cfg = null;
    fetchRunConfig(store.selectedRunId).then((res) => {
      if (!cancelled) cfg = res;
    });
    if (diffTargetId) {
      fetchRunConfig(diffTargetId).then((res) => {
        if (!cancelled) compareCfg = res;
      });
    } else {
      compareCfg = null;
      diffOnly = false;
    }
    return () => {
      cancelled = true;
    };
  });

  function flattenObj(obj: unknown, prefix = '', out: [string, string][] = []): [string, string][] {
    if (obj === null || obj === undefined) return out;
    if (typeof obj !== 'object') {
      out.push([prefix, String(obj)]);
      return out;
    }
    if (Array.isArray(obj)) {
      out.push([prefix, JSON.stringify(obj)]);
      return out;
    }
    for (const [k, v] of Object.entries(obj as Record<string, unknown>)) {
      const next = prefix ? `${prefix}.${k}` : k;
      if (v !== null && typeof v === 'object' && !Array.isArray(v)) {
        flattenObj(v, next, out);
      } else {
        out.push([next, JSON.stringify(v)]);
      }
    }
    return out;
  }

  let flatRows = $derived.by(() => {
    if (!cfg) return [];
    const cur = new Map(flattenObj(cfg.full));
    const other = compareCfg ? new Map(flattenObj(compareCfg.full)) : null;
    const q = search.trim().toLowerCase();
    const keys = new Set<string>(cur.keys());
    if (other && diffOnly) {
      for (const k of other.keys()) keys.add(k);
    }
    const rows: { key: string; val: string; otherVal?: string; differs: boolean }[] = [];
    for (const k of Array.from(keys).sort()) {
      const v = cur.get(k) ?? '-';
      const ov = other?.get(k);
      const differs = other ? v !== (ov ?? '-') : false;
      if (diffOnly && !differs) continue;
      if (q && !k.toLowerCase().includes(q) && !v.toLowerCase().includes(q)) continue;
      rows.push({ key: k, val: v, otherVal: ov, differs });
    }
    return rows;
  });
</script>

{#if store.configOpen}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="drawer-backdrop" onpointerdown={() => (store.configOpen = false)}>
    <div class="drawer-panel" onpointerdown={(e) => e.stopPropagation()}>
      <div class="section-bar">
        <span class="section-title">Config · {selectedRun?.name ?? ''}</span>
        <div style="display:flex;gap:6px;align-items:center">
          {#if diffTargetRun}
            <button
              class:active={diffOnly}
              onpointerdown={() => (diffOnly = !diffOnly)}
              title={`Show only keys differing from pinned run ${diffTargetRun.name}`}
            >diff vs {diffTargetRun.name}</button>
          {/if}
          <button onpointerdown={() => (store.configOpen = false)}>Esc</button>
        </div>
      </div>

      <div class="drawer-body">
        {#if !cfg}
          <div style="color:var(--fog)">No Hydra config found for this run.</div>
        {:else}
          <div style="margin-bottom:12px">
            <div style="font-size:11px;color:var(--fog);margin-bottom:4px">
              Overrides (.hydra/overrides.yaml)
            </div>
            <div style="background:#0b0f1a;border:1px solid var(--rule);padding:6px 8px;font-size:11px" class="mono">
              {#if cfg.overrides.length === 0}
                <span style="color:var(--fog)">none</span>
              {:else}
                {#each cfg.overrides as ov}
                  <div>{ov}</div>
                {/each}
              {/if}
            </div>
          </div>

          <div style="display:flex;align-items:center;gap:8px;margin-bottom:8px">
            <input
              type="search"
              placeholder="search config keys or values..."
              style="flex:1"
              value={search}
              oninput={(e) => (search = (e.target as HTMLInputElement).value)}
            />
            <span class="mono" style="font-size:11px;color:var(--fog)">{flatRows.length} keys</span>
          </div>

          <table class="cmp-table mono" style="font-size:11px">
            <thead>
              <tr>
                <th>key</th>
                <th>{selectedRun?.name ?? 'value'}</th>
                {#if diffTargetRun && diffOnly}
                  <th>{diffTargetRun.name}</th>
                {/if}
              </tr>
            </thead>
            <tbody>
              {#each flatRows as row}
                <tr style:background={row.differs ? 'rgba(242, 184, 75, 0.08)' : ''}>
                  <td style="color:var(--fog)">{row.key}</td>
                  <td>{row.val}</td>
                  {#if diffTargetRun && diffOnly}
                    <td style="color:var(--real)">{row.otherVal ?? '-'}</td>
                  {/if}
                </tr>
              {/each}
            </tbody>
          </table>
        {/if}
      </div>
    </div>
  </div>
{/if}
