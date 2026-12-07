<script lang="ts">
  import { onMount } from 'svelte';
  import { store } from '../store.svelte';

  onMount(() => {
    let rafId = 0;
    let last = performance.now();
    let frames = 0;
    let fpsWindowStart = last;
    const frameTimes: { t: number; dt: number }[] = [];

    const tick = (now: number) => {
      if (!document.hidden) {
        const dt = now - last;
        frames++;
        frameTimes.push({ t: now, dt });
        while (frameTimes.length > 0 && now - frameTimes[0].t > 10_000) {
          frameTimes.shift();
        }
        if (now - fpsWindowStart >= 500) {
          store.fpsNow = Math.round((frames * 1000) / (now - fpsWindowStart));
          frames = 0;
          fpsWindowStart = now;
          let worst = 0;
          for (const f of frameTimes) {
            if (f.dt > worst) worst = f.dt;
          }
          store.worstFrameMs = Math.round(worst * 10) / 10;
        }
      }
      last = now;
      rafId = requestAnimationFrame(tick);
    };
    rafId = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(rafId);
  });
</script>

{#if store.perfOpen}
  <div class="perf-overlay mono">
    <div style="display:flex;justify-content:space-between;margin-bottom:5px">
      <span style="font-weight:560">Perf overlay (p)</span>
      <button style="padding:0 4px;font-size:10px" onpointerdown={() => (store.perfOpen = false)}>×</button>
    </div>
    <div style="display:grid;grid-template-columns:1fr auto;gap:3px 12px;color:var(--fog)">
      <span>FPS</span>
      <span style:color={store.fpsNow >= 55 ? 'var(--ok)' : 'var(--real)'}>{store.fpsNow}</span>
      <span>Worst frame (10s)</span>
      <span style:color={store.worstFrameMs <= 32 ? 'var(--ok)' : 'var(--error)'}>{store.worstFrameMs} ms</span>
      <span>WS message age</span>
      <span style="color:var(--foam)">{store.lastWsAgeMs} ms</span>
      <span>WS msgs/sec</span>
      <span style="color:var(--foam)">{store.msgsPerSec}</span>
      <span>Last run select</span>
      <span style:color={store.lastSelectMs <= 50 ? 'var(--ok)' : store.lastSelectMs <= 150 ? 'var(--real)' : 'var(--error)'}>
        {store.lastSelectMs} ms
      </span>
      <span>WS seq</span>
      <span style="color:var(--foam)">{store.lastSeq}</span>
    </div>
  </div>
{/if}
