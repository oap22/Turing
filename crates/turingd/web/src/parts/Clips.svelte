<script lang="ts">
  import { clipMp4Url, clipUrl } from '../api';
  import { formatBytes, formatStep } from '../format';
  import { isClipReady, prefetchClip, prefetchSliderNeighbors } from '../prefetch';
  import { store } from '../store.svelte';
  import type { ClipMeta, RunSummary } from '../types';
  import StepSlider from './StepSlider.svelte';

  interface Props {
    run: RunSummary;
    clips: ClipMeta[];
    showAllTabs?: boolean;
  }

  let { run, clips, showAllTabs = false }: Props = $props();

  let convertingMp4 = $state<string | null>(null);

  // Merge full clips list with instant boot-snapshot latest clips so t=0 switching NEVER blanks!
  let effectiveClips = $derived.by((): ClipMeta[] => {
    if (clips.length > 0) return clips;
    const instant: ClipMeta[] = [];
    if (run.latest_open_loop) instant.push(run.latest_open_loop);
    if (run.latest_eval_video) instant.push(run.latest_eval_video);
    return instant;
  });

  let allSteps = $derived.by(() => {
    const s = new Set<number>();
    for (const c of effectiveClips) s.add(c.step);
    return Array.from(s).sort((a, b) => a - b);
  });

  let sliderIdx = $derived.by(() => {
    if (allSteps.length === 0) return 0;
    if (store.clipLive || store.clipSliderStep == null) return allSteps.length - 1;
    let best = 0;
    for (let i = 0; i < allSteps.length; i++) {
      if (allSteps[i] <= store.clipSliderStep) best = i;
    }
    return best;
  });

  let targetStep = $derived(allSteps[sliderIdx] ?? null);

  function nearestClip(tag: string, step: number | null): ClipMeta | null {
    if (step == null) return null;
    let best: ClipMeta | null = null;
    for (const c of effectiveClips) {
      if (c.tag === tag && c.step <= step && (!best || c.step > best.step)) best = c;
    }
    if (!best) {
      for (const c of effectiveClips) {
        if (c.tag === tag && (!best || c.step < best.step)) best = c;
      }
    }
    return best;
  }

  let primaryTag = $derived(
    store.clipTab === 1
      ? 'open_loop'
      : store.clipTab === 2
        ? 'eval_open_loop'
        : store.clipTab === 3
          ? 'eval_video'
          : 'train_video'
  );
  let primaryClip = $derived(nearestClip(primaryTag, targetStep));
  let secondaryClip = $derived(store.clipTab === 1 ? nearestClip('eval_video', targetStep) : null);

  // Instant streaming URL: if already decoded, it swaps in 0 ms; if not yet cached, browser streams
  // frame 1 in ~30 ms instead of blocking on img.decode() of all 64 frames of a 2.9 MB GIF!
  let primaryUrl = $derived(
    primaryClip ? clipUrl(run.id, primaryClip.tag, primaryClip.step, primaryClip.v) : null
  );
  let secondaryUrl = $derived(
    secondaryClip ? clipUrl(run.id, secondaryClip.tag, secondaryClip.step, secondaryClip.v) : null
  );

  // Prefetch adjacent slider steps in the background so scrubbing is 0 ms instant!
  $effect(() => {
    if (effectiveClips.length > 0 && allSteps.length > 1) {
      prefetchSliderNeighbors(
        run.id,
        effectiveClips,
        allSteps,
        sliderIdx,
        store.clipTab === 1 ? ['open_loop', 'eval_video'] : [primaryTag]
      );
    }
    if (primaryUrl && !isClipReady(primaryUrl)) prefetchClip(primaryUrl);
    if (secondaryUrl && !isClipReady(secondaryUrl)) prefetchClip(secondaryUrl);
  });

  function onSliderSelect(idx: number, live: boolean) {
    store.clipLive = live;
    store.clipSliderStep = live ? null : (allSteps[idx] ?? null);
  }

  async function downloadMp4(clip: ClipMeta) {
    if (!store.ffmpegOk) return;
    const key = `${clip.tag}:${clip.step}`;
    convertingMp4 = key;
    try {
      const url = clipMp4Url(run.id, clip.tag, clip.step);
      const resp = await fetch(url);
      if (!resp.ok) {
        store.addToast('amber', `MP4 conversion failed (${resp.status})`);
        return;
      }
      const blob = await resp.blob();
      const objUrl = URL.createObjectURL(blob);
      const a = document.createElement('a');
      a.href = objUrl;
      a.download = `${run.name}_${clip.tag}_${String(clip.step).padStart(8, '0')}.mp4`;
      document.body.appendChild(a);
      a.click();
      document.body.removeChild(a);
      window.setTimeout(() => URL.revokeObjectURL(objUrl), 1000);
    } catch {
      store.addToast('amber', 'MP4 download failed');
    } finally {
      if (convertingMp4 === key) convertingMp4 = null;
    }
  }

  $effect(() => {
    const onStep = (e: Event) => {
      const delta = (e as CustomEvent<number>).detail;
      if (allSteps.length === 0) return;
      const next = Math.max(0, Math.min(allSteps.length - 1, sliderIdx + delta));
      onSliderSelect(next, next === allSteps.length - 1);
    };
    window.addEventListener('rv-step-slider', onStep);
    return () => window.removeEventListener('rv-step-slider', onStep);
  });
</script>

<section class="clips-card">
  <div style="display:flex;align-items:center;justify-content:space-between;margin-bottom:10px;gap:10px;flex-wrap:wrap">
    {#if showAllTabs}
      <div style="display:flex;gap:5px;flex-wrap:wrap">
        <button class:active={store.clipTab === 1} onpointerdown={() => (store.clipTab = 1)}>
          1 Dream vs real + eval
        </button>
        <button class:active={store.clipTab === 2} onpointerdown={() => (store.clipTab = 2)}>
          2 Eval open loop
        </button>
        <button class:active={store.clipTab === 3} onpointerdown={() => (store.clipTab = 3)}>
          3 Eval game
        </button>
        <button class:active={store.clipTab === 4} onpointerdown={() => (store.clipTab = 4)}>
          4 Train game
        </button>
      </div>
    {:else}
      <span class="section-title">Dream vs real & eval game</span>
    {/if}

    {#if primaryClip}
      <div style="display:flex;align-items:center;gap:6px;font-size:11px;color:var(--fog)">
        <span class="mono">step {formatStep(primaryClip.step)} · {formatBytes(primaryClip.bytes)}</span>
        <a
          href={clipUrl(run.id, primaryClip.tag, primaryClip.step, primaryClip.v, true)}
          download
          style="text-decoration:none"
        ><button style="font-size:11px;padding:2px 8px">GIF</button></a>
        <button
          style="font-size:11px;padding:2px 8px"
          disabled={!store.ffmpegOk || convertingMp4 === `${primaryClip.tag}:${primaryClip.step}`}
          onpointerdown={() => primaryClip && downloadMp4(primaryClip)}
        >
          {convertingMp4 === `${primaryClip.tag}:${primaryClip.step}` ? 'converting...' : 'MP4'}
        </button>
      </div>
    {/if}
  </div>

  {#if effectiveClips.length === 0}
    <div style="height:192px;background:#000;border:1px solid var(--rule);display:flex;align-items:center;justify-content:center;color:var(--fog);font-size:12px">
      {#if run.state === 'training' || run.state === 'starting'}
        First dream clip due at step 5k (logged every 5000 steps)
      {:else}
        No clips available for this run yet
      {/if}
    </div>
  {:else}
    <div class="clips-stage">
      <!-- Primary clip -->
      <div class="clip-box-wrap">
        {#if primaryTag === 'open_loop' || primaryTag === 'eval_open_loop'}
          <div class="dream-strip-frame">
            <div class="dream-row-labels" style="height:192px">
              <span style="color:var(--real)">real</span>
              <span style="color:var(--dream)">dream</span>
              <span style="color:var(--error)">error</span>
            </div>
            <div
              class="clip-img-holder"
              style="width:{primaryTag === 'open_loop' ? 384 : 64}px;height:192px"
            >
              {#if primaryUrl}
                <img
                  src={primaryUrl}
                  alt={`${run.name} ${primaryTag}`}
                  width={primaryTag === 'open_loop' ? 384 : 64}
                  height={192}
                />
              {/if}
            </div>
          </div>
          <div class="clip-caption">
            <span>frames 1–5 reconstruct · from frame 6 model imagines from actions alone</span>
          </div>
        {:else}
          <div class="dream-strip-frame">
            <div class="clip-img-holder" style="width:192px;height:192px">
              {#if primaryUrl}
                <img src={primaryUrl} alt={`${run.name} ${primaryTag}`} width={192} height={192} />
              {/if}
            </div>
          </div>
          <div class="clip-caption">
            <span>{primaryTag === 'eval_video' ? 'eval game (3x pixel scale)' : 'train episode (3x pixel scale)'}</span>
          </div>
        {/if}
      </div>

      <!-- Secondary eval_video beside open_loop on tab 1 -->
      {#if store.clipTab === 1}
        <div class="clip-box-wrap">
          <div class="dream-strip-frame">
            <div class="clip-img-holder" style="width:192px;height:192px">
              {#if secondaryUrl}
                <img src={secondaryUrl} alt={`${run.name} eval_video`} width={192} height={192} />
              {:else}
                <span style="color:var(--fog);font-size:11px">eval clip due at 10k</span>
              {/if}
            </div>
          </div>
          <div class="clip-caption">
            <span>eval game {#if secondaryClip}(step {formatStep(secondaryClip.step)}){/if}</span>
            {#if secondaryClip}
              <span style="display:inline-flex;gap:4px">
                <a
                  href={clipUrl(run.id, secondaryClip.tag, secondaryClip.step, secondaryClip.v, true)}
                  download
                  style="text-decoration:none"
                ><button style="font-size:10px;padding:1px 6px">GIF</button></a>
                <button
                  style="font-size:10px;padding:1px 6px"
                  disabled={!store.ffmpegOk || convertingMp4 === `${secondaryClip.tag}:${secondaryClip.step}`}
                  onpointerdown={() => secondaryClip && downloadMp4(secondaryClip)}
                >{convertingMp4 === `${secondaryClip.tag}:${secondaryClip.step}` ? '...' : 'MP4'}</button>
              </span>
            {/if}
          </div>
        </div>
      {/if}
    </div>

    <StepSlider
      steps={allSteps}
      selectedIdx={sliderIdx}
      isLive={store.clipLive}
      onSelect={onSliderSelect}
      label="Rewind clips & graphs"
    />
  {/if}
</section>
