<script lang="ts">
  import { fetchRunLog } from '../api';
  import { filterLogLines } from '../math';
  import { store } from '../store.svelte';

  interface Props {
    runId: string;
  }

  let { runId }: Props = $props();

  let lines = $state<string[]>([]);
  let nextBefore = $state<number>(0);
  let hasMore = $state(false);
  let loadingMore = $state(false);
  let filterText = $state('');
  let followTail = $state(true);
  let bodyEl: HTMLDivElement | null = $state(null);

  let tab = $derived(store.activeLogTab);

  // Load initial tail chunk whenever runId or log tab changes
  $effect(() => {
    const rid = runId;
    const t = tab;
    let cancelled = false;
    lines = [];
    nextBefore = 0;
    hasMore = false;
    followTail = true;
    fetchRunLog(rid, t, undefined, 400).then((res) => {
      if (cancelled) return;
      lines = res.lines;
      nextBefore = res.next_before;
      hasMore = res.has_more;
      // Clear buffered live lines for this key to prevent duplication
      store.liveLogLines[`${rid}:${t}`] = [];
      scrollToBottom();
    });
    return () => {
      cancelled = true;
    };
  });

  // Append live WS log lines as they arrive
  $effect(() => {
    const _v = store.logVersion;
    const key = `${runId}:${tab}`;
    const incoming = store.liveLogLines[key];
    if (!incoming || incoming.length === 0) return;
    const merged = lines.concat(incoming);
    lines = merged.length > 5000 ? merged.slice(merged.length - 5000) : merged;
    store.liveLogLines[key] = [];
    if (followTail) scrollToBottom();
  });

  function scrollToBottom() {
    requestAnimationFrame(() => {
      if (bodyEl) {
        bodyEl.scrollTop = bodyEl.scrollHeight;
      }
    });
  }

  async function loadOlder() {
    if (!hasMore || loadingMore || nextBefore <= 0) return;
    loadingMore = true;
    const prevHeight = bodyEl?.scrollHeight ?? 0;
    try {
      const res = await fetchRunLog(runId, tab, nextBefore, 400);
      const merged = res.lines.concat(lines);
      lines = merged.length > 5000 ? merged.slice(0, 5000) : merged;
      nextBefore = res.next_before;
      hasMore = res.has_more;
      requestAnimationFrame(() => {
        if (bodyEl) {
          bodyEl.scrollTop = bodyEl.scrollHeight - prevHeight;
        }
      });
    } finally {
      loadingMore = false;
    }
  }

  function onScroll() {
    if (!bodyEl) return;
    const atBottom = bodyEl.scrollHeight - bodyEl.scrollTop - bodyEl.clientHeight < 28;
    followTail = atBottom;
    if (bodyEl.scrollTop < 40 && hasMore && !loadingMore) {
      loadOlder();
    }
  }

  let filtered = $derived(filterLogLines(lines, filterText));

  function lineClass(l: string): string {
    if (
      l.includes('Traceback') ||
      l.includes('Error') ||
      l.includes('FAILED') ||
      l.includes('EnvWorkerDied') ||
      /\bnan\b|\binf\b/i.test(l)
    ) {
      return 'log-line-err';
    }
    if (l.includes('RETRY') || l.includes('DEAD') || l.includes('Recompiling') || l.includes('WARN')) {
      return 'log-line-warn';
    }
    if (l.startsWith('[job]') || l.startsWith('[queue]')) {
      return 'log-line-job';
    }
    return '';
  }
</script>

<section class="log-panel">
  <div class="section-bar">
    <div style="display:flex;align-items:center;gap:4px">
      <span class="section-title" style="margin-right:6px">Log</span>
      {#each (['train', 'post', 'queue', 'console'] as const) as t}
        <button class:active={tab === t} onpointerdown={() => store.setLogTab(t)}>
          {t}
        </button>
      {/each}
    </div>
    <div style="display:flex;align-items:center;gap:6px">
      {#if !followTail}
        <button
          class="active"
          style="font-size:11px;padding:1px 7px"
          onpointerdown={() => {
            followTail = true;
            scrollToBottom();
          }}
        >jump to live</button>
      {/if}
      <input
        type="search"
        placeholder="filter log..."
        style="width:170px"
        value={filterText}
        oninput={(e) => (filterText = (e.target as HTMLInputElement).value)}
      />
    </div>
  </div>

  <div class="log-body" bind:this={bodyEl} onscroll={onScroll}>
    {#if hasMore}
      <div style="text-align:center;padding:4px 0">
        <button style="font-size:11px" disabled={loadingMore} onpointerdown={loadOlder}>
          {loadingMore ? 'loading...' : 'load older lines'}
        </button>
      </div>
    {/if}
    {#if filtered.length === 0}
      <div style="color:var(--fog)">No log lines</div>
    {:else}
      {#each filtered as line}
        <div class={lineClass(line)}>{line}</div>
      {/each}
    {/if}
  </div>
</section>
