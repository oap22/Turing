<script lang="ts">
  import { formatStep } from '../format';
  import { onDestroy } from 'svelte';

  interface Props {
    steps: number[];
    selectedIdx: number;
    isLive: boolean;
    onSelect: (idx: number, live: boolean) => void;
    label?: string;
  }

  let { steps, selectedIdx, isLive, onSelect, label = 'Rewind time' }: Props = $props();
  let curStep = $derived(steps[selectedIdx] ?? null);
  let playing = $state(false);
  let playTimer: number | null = null;

  function stopPlay() {
    playing = false;
    if (playTimer !== null) {
      clearInterval(playTimer);
      playTimer = null;
    }
  }

  function togglePlay() {
    if (playing) {
      stopPlay();
      return;
    }
    if (steps.length <= 1) return;
    // If already at the end, rewind to step 0 and play forward!
    let idx = selectedIdx >= steps.length - 1 ? 0 : selectedIdx;
    onSelect(idx, false);
    playing = true;
    playTimer = window.setInterval(() => {
      idx++;
      if (idx >= steps.length - 1) {
        onSelect(steps.length - 1, true);
        stopPlay();
      } else {
        onSelect(idx, false);
      }
    }, 350);
  }

  onDestroy(() => stopPlay());
</script>

<div class="slider-row">
  <span style="color:var(--fog);font-size:12px;font-weight:500">{label}</span>
  <button
    class:active={playing}
    style="padding:2px 8px;font-size:11px;min-width:56px"
    disabled={steps.length <= 1}
    onpointerdown={togglePlay}
    title="Play/pause time rewind across clips and graphs"
  >
    {playing ? '⏸ pause' : '▶ play'}
  </button>
  <button
    style="padding:2px 6px;font-size:11px"
    disabled={selectedIdx <= 0}
    onpointerdown={() => {
      stopPlay();
      onSelect(Math.max(0, selectedIdx - 1), false);
    }}
    title="Step backward ([)"
  >[</button>
  <div class="slider-track-wrap">
    <input
      type="range"
      min={0}
      max={Math.max(0, steps.length - 1)}
      value={selectedIdx}
      disabled={steps.length <= 1}
      oninput={(e) => {
        stopPlay();
        const idx = Number((e.target as HTMLInputElement).value);
        onSelect(idx, idx === steps.length - 1);
      }}
    />
  </div>
  <button
    style="padding:2px 6px;font-size:11px"
    disabled={selectedIdx >= steps.length - 1}
    onpointerdown={() => {
      stopPlay();
      const next = Math.min(steps.length - 1, selectedIdx + 1);
      onSelect(next, next === steps.length - 1);
    }}
    title="Step forward (])"
  >]</button>
  <span class="mono" style="min-width:68px;text-align:right;font-size:12px;color:{isLive ? 'var(--foam)' : 'var(--live)'}">
    {curStep != null ? `step ${formatStep(curStep)}` : '-'}
  </span>
  <button
    class:active={isLive}
    style="font-size:11px;padding:2px 8px"
    onpointerdown={() => {
      stopPlay();
      onSelect(Math.max(0, steps.length - 1), true);
    }}
    title="Jump back to live (L)"
  >
    live
  </button>
</div>
