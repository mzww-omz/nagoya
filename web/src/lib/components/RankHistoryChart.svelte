<script lang="ts">
  import type { RankHistoryPoint } from '$lib/api';
  import { formatNumber } from '$lib/format';

  let { points }: { points: RankHistoryPoint[] } = $props();

  function formatAxisTime(unix: number, shortRange: boolean): string {
    const iso = new Date(unix * 1000).toISOString();
    return shortRange ? `${iso.slice(5, 10)} ${iso.slice(11, 16)}` : iso.slice(0, 10);
  }

  const WIDTH = 320;
  const HEIGHT = 132;
  const PAD = { left: 34, right: 10, top: 10, bottom: 22 };
  const plotWidth = WIDTH - PAD.left - PAD.right;
  const plotHeight = HEIGHT - PAD.top - PAD.bottom;

  const model = $derived.by(() => {
    if (points.length === 0) return null;
    const ranks = points.map((point) => point.global_rank);
    const best = Math.min(...ranks);
    const worst = Math.max(...ranks);
    // Keep a little vertical breathing room when all ranks are equal.
    const low = Math.max(1, best - Math.max(1, Math.round((worst - best) * 0.12)));
    const high = worst + Math.max(1, Math.round((worst - best) * 0.12));
    const span = Math.max(1, high - low);
    const times = points.map((point) => point.recorded_at);
    const tMin = Math.min(...times);
    const tMax = Math.max(...times);
    const tSpan = tMax - tMin;
    const coords = points.map((point, index) => {
      const x =
        points.length === 1 || tSpan === 0
          ? PAD.left + plotWidth / 2
          : PAD.left + ((point.recorded_at - tMin) / tSpan) * plotWidth;
      const y = PAD.top + ((point.global_rank - low) / span) * plotHeight;
      return { x, y, point, index };
    });
    const line = coords.map((c) => `${c.x.toFixed(2)},${c.y.toFixed(2)}`).join(' ');
    const area = `${PAD.left},${PAD.top + plotHeight} ${line} ${
      PAD.left + plotWidth
    },${PAD.top + plotHeight}`;
    const gridRanks = [...new Set([best, Math.round((best + worst) / 2), worst])].sort(
      (a, b) => a - b
    );
    const grid = gridRanks.map((rank) => ({
      rank,
      y: PAD.top + ((rank - low) / span) * plotHeight
    }));
    return {
      coords,
      line,
      area,
      best,
      worst,
      grid,
      latest: coords[coords.length - 1],
      firstRank: points[0].global_rank,
      lastRank: points[points.length - 1].global_rank,
      firstAt: tMin,
      lastAt: tMax,
      shortRange: tMax - tMin < 2 * 86_400
    };
  });
</script>

{#if model}
  <div class="rank-history">
    <svg
      class="rank-history__chart"
      viewBox="0 0 {WIDTH} {HEIGHT}"
      role="img"
      aria-label="Global rank history: {points.length} snapshots, from rank #{formatNumber(
        model.firstRank
      )} to rank #{formatNumber(model.lastRank)}"
      data-testid="rank-history-chart"
    >
      <line
        class="rank-history__axis"
        x1={PAD.left}
        y1={PAD.top}
        x2={PAD.left}
        y2={PAD.top + plotHeight}
      />
      <line
        class="rank-history__axis"
        x1={PAD.left}
        y1={PAD.top + plotHeight}
        x2={PAD.left + plotWidth}
        y2={PAD.top + plotHeight}
      />
      {#each model.grid as gridline (gridline.rank)}
        <line
          class="rank-history__gridline"
          x1={PAD.left}
          x2={PAD.left + plotWidth}
          y1={gridline.y}
          y2={gridline.y}
        />
        <text
          class="rank-history__label"
          x={PAD.left - 5}
          y={gridline.y + 3}
          text-anchor="end">#{formatNumber(gridline.rank)}</text
        >
      {/each}
      <polygon class="rank-history__area" points={model.area} />
      <polyline class="rank-history__line" points={model.line} fill="none" />
      {#each model.coords as c (c.point.recorded_at)}
        <circle
          class="rank-history__point"
          cx={c.x}
          cy={c.y}
          r={model.coords.length > 40 ? 1.3 : 2.3}
        >
          <title>{formatAxisTime(c.point.recorded_at, model.shortRange)} · rank #{formatNumber(c.point.global_rank)} · {formatNumber(c.point.pp)}pp</title>
        </circle>
      {/each}
      {#if model.latest}
        <circle class="rank-history__latest-ring" cx={model.latest.x} cy={model.latest.y} r="4.5" />
        <circle class="rank-history__latest" cx={model.latest.x} cy={model.latest.y} r="2.4" />
      {/if}
      <text class="rank-history__date" x={PAD.left} y={HEIGHT - 6} text-anchor="start">
        {formatAxisTime(model.firstAt, model.shortRange)}
      </text>
      {#if model.lastAt !== model.firstAt}
        <text class="rank-history__date" x={PAD.left + plotWidth} y={HEIGHT - 6} text-anchor="end">
          {formatAxisTime(model.lastAt, model.shortRange)}
        </text>
      {/if}
    </svg>
    <div class="rank-history__meta">
      <span>latest <strong>#{formatNumber(model.lastRank)}</strong></span>
      <span>best <strong>#{formatNumber(model.best)}</strong></span>
      <span>{points.length} snapshot{points.length === 1 ? '' : 's'}</span>
    </div>
    <p class="field__hint">
      Recorded periodically from when collection began on this server. Earlier periods are not
      reconstructed.
    </p>
  </div>
{/if}

<style>
  .rank-history {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .rank-history__chart {
    display: block;
    width: 100%;
    height: auto;
    max-height: 170px;
  }

  .rank-history__axis {
    stroke: hsl(var(--hue) 18% 60% / 0.3);
    stroke-width: 1;
  }

  .rank-history__gridline {
    stroke: hsl(var(--hue) 18% 60% / 0.16);
    stroke-width: 1;
    stroke-dasharray: 3 4;
  }

  .rank-history__label,
  .rank-history__date {
    fill: var(--l2);
    font-family: var(--font);
    font-size: 8px;
    font-weight: 700;
  }

  .rank-history__area {
    fill: hsl(var(--hue) 54% 58% / 0.12);
  }

  .rank-history__line {
    stroke: var(--h1-soft);
    stroke-width: 1.8;
    stroke-linejoin: round;
    stroke-linecap: round;
  }

  .rank-history__point {
    fill: var(--h1-soft);
    opacity: 0.8;
  }

  .rank-history__latest-ring {
    fill: hsl(var(--hue) 54% 58% / 0.24);
  }

  .rank-history__latest {
    fill: var(--h1-soft);
  }

  .rank-history__meta {
    display: flex;
    align-items: center;
    gap: 6px 14px;
    flex-wrap: wrap;
    color: var(--l2);
    font-family: var(--font);
    font-size: 11px;
    font-weight: 600;
  }

  .rank-history__meta strong {
    color: var(--c1);
    font-family: var(--font-display);
    font-weight: 700;
  }
</style>
