<script lang="ts">
  import { store } from '../store.svelte';

  export interface SparkRow {
    y: number;
    evalPts: number[];
    lossPts: number[];
  }

  interface Props {
    rows: SparkRow[];
    height: number;
  }

  let { rows, height }: Props = $props();
  let canvas: HTMLCanvasElement | null = $state(null);

  // Rule 6: ONE shared canvas per table draws every visible row's eval & loss sparklines
  $effect(() => {
    const _r = rows;
    const _h = height;
    if (!canvas || store.tabHidden) return;
    const w = 70;
    const h = Math.max(24, height);
    const dpr = window.devicePixelRatio || 1;
    if (canvas.width !== w * dpr || canvas.height !== h * dpr) {
      canvas.width = w * dpr;
      canvas.height = h * dpr;
    }
    const ctx = canvas.getContext('2d');
    if (!ctx) return;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, w, h);

    for (const row of rows) {
      drawMiniLine(ctx, row.evalPts, 1, row.y + 4, 32, 16, '#F2B84B');
      drawMiniLine(ctx, row.lossPts, 37, row.y + 4, 32, 16, '#8B93FF');
    }
  });

  function drawMiniLine(
    ctx: CanvasRenderingContext2D,
    pts: number[],
    x0: number,
    y0: number,
    w: number,
    h: number,
    color: string
  ) {
    if (!pts || pts.length < 2) return;
    let lo = Infinity;
    let hi = -Infinity;
    for (let i = 0; i < pts.length; i++) {
      const v = pts[i];
      if (v < lo) lo = v;
      if (v > hi) hi = v;
    }
    const span = hi - lo || 1;
    ctx.strokeStyle = color;
    ctx.lineWidth = 1.2;
    ctx.beginPath();
    for (let i = 0; i < pts.length; i++) {
      const x = x0 + (i / (pts.length - 1)) * w;
      const y = y0 + h - ((pts[i] - lo) / span) * h;
      if (i === 0) ctx.moveTo(x, y);
      else ctx.lineTo(x, y);
    }
    ctx.stroke();
  }
</script>

<canvas
  bind:this={canvas}
  style="position:absolute;right:8px;top:0;width:70px;height:{Math.max(24, height)}px;pointer-events:none"
></canvas>
