<script lang="ts">
  import { formatSigned } from '../format';
  import { cancelRowPrefetch, scheduleRowPrefetch } from '../prefetch';
  import { classifyRunCategory, store } from '../store.svelte';
  import type { RunSummary } from '../types';

  interface Props {
    run: RunSummary;
    variantColor: string;
    indented?: boolean;
  }

  let { run, variantColor: _variantColor, indented = false }: Props = $props();

  let selected = $derived(store.selectedRunId === run.id);
  let pinned = $derived(store.pinnedIds.includes(run.id));
  let info = $derived(classifyRunCategory(run));

  let isDone = $derived(info.cat === 'done');
  let isRunning = $derived(info.cat === 'running');
  let isDanger = $derived(info.cat === 'danger');
  let isQueued = $derived(info.cat === 'queued');

  let pct = $derived(
    isDone
      ? 100
      : run.total_steps > 0
        ? Math.min(100, Math.max(0, Math.round((run.step / run.total_steps) * 100)))
        : 0
  );

  // Calm 3-colour status dot: green=done, yellow=running, red=issue, ring=queued
  let dotColor = $derived(
    isDone ? 'var(--ok)' : isRunning ? 'var(--real)' : isDanger ? 'var(--error)' : 'var(--dim)'
  );

  // One single clean right-aligned value (zero visual clutter!)
  let rightVal = $derived.by(() => {
    if (isRunning) {
      if (run.state.startsWith('scoring')) return run.scoring_stage ?? 'scoring';
      return `${pct}%`;
    }
    if (isQueued) return run.queue_pos ? `#${run.queue_pos}` : 'queued';
    if (run.eval_score != null) return formatSigned(run.eval_score, 1);
    return isDone ? 'done' : '';
  });

  let tooltip = $derived.by(() => {
    if (isQueued && run.queue_reason) return `Queued: ${run.queue_reason}`;
    if (run.health.length > 0) return run.health.map((h) => `[${h.sev}] ${h.msg}`).join('\n');
    return `${run.name} · ${run.variant} · ${run.state}`;
  });
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  class="run-row"
  class:selected
  class:dimmed={isQueued}
  style:margin-left={indented ? '20px' : '8px'}
  title={tooltip}
  onpointerdown={(e) => {
    if (e.button !== 0) return;
    store.selectRun(run.id);
  }}
  onpointerenter={() => scheduleRowPrefetch(run.id)}
  onpointerleave={() => cancelRowPrefetch()}
>
  {#if isQueued}
    <span class="status-dot-queued"></span>
  {:else}
    <span
      class="status-dot-ring"
      class:glyph-running={isRunning}
      style="background:{dotColor}"
    ></span>
  {/if}

  <div class="run-row-main">
    <span class="run-row-name">{run.name}</span>
    {#if info.dangerLabel}
      <span class="badge-danger">{info.dangerLabel}</span>
    {/if}
    {#if pinned}<span class="pin-mark" title="Pinned for Compare">★</span>{/if}
  </div>

  {#if rightVal}
    <span
      class="run-row-right mono live-num"
      style:color={isRunning ? 'var(--real)' : isDanger ? 'var(--error)' : undefined}
    >
      {rightVal}
    </span>
  {/if}
</div>
