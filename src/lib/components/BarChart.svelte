<script lang="ts">
  import type { DailyTimePoint } from '../types';
  import { formatMinutesLabel } from '../utils/format';

  let { points }: { points: DailyTimePoint[] } = $props();

  const chartH = 128;
  const maxVal = $derived(
    Math.max(
      60,
      ...points.map((p) =>
        Math.max((p.planned_seconds + p.ad_hoc_seconds) / 60, p.estimated_minutes),
      ),
    ),
  );
  const barW = $derived(
    points.length > 0 ? Math.max(10, Math.min(34, 340 / points.length - 8)) : 20,
  );
  const svgW = $derived(Math.max(320, points.length * (barW + 14) + 32));
  const bars = $derived(
    points.map((p, idx) => {
      const plannedM = p.planned_seconds / 60;
      const adHocM = p.ad_hoc_seconds / 60;
      return {
        date: p.date,
        label: p.date.slice(5),
        x: 18 + idx * (barW + 14),
        plannedM,
        adHocM,
        estimatedM: p.estimated_minutes,
        estH: (p.estimated_minutes / maxVal) * (chartH - 16),
        pH: (plannedM / maxVal) * (chartH - 16),
        aH: (adHocM / maxVal) * (chartH - 16),
      };
    }),
  );
  const gridYs = $derived([0.5, 1].map((f) => chartH - f * (chartH - 12)));
</script>

<div class="chart-box">
  <div class="legend">
    <span><i style="background: var(--accent-lavender)"></i>原定实际</span>
    <span><i style="background: var(--accent-mint)"></i>临时实际</span>
    <span><i style="background: var(--border-strong)"></i>预计时长</span>
  </div>
  <div class="svg-scroll">
    <svg
      viewBox="0 0 {svgW} {chartH + 34}"
      width="100%"
      height={chartH + 34}
      role="img"
      aria-label="每日投入与预计时间对比图"
    >
      {#each gridYs as y}
        <line
          x1="0"
          y1={y}
          x2={svgW}
          y2={y}
          stroke="var(--border-hairline)"
          stroke-dasharray="3 3"
        />
      {/each}

      {#each bars as b (b.date)}
        <g>
          <rect
            x={b.x - 2}
            y={chartH - b.estH}
            width={barW + 4}
            height={Math.max(b.estH, 0)}
            rx="4"
            fill="var(--bg-surface-subtle)"
            stroke="var(--border-strong)"
            stroke-width="1"
          >
            <title>{b.date} 预计 {formatMinutesLabel(b.estimatedM)}</title>
          </rect>
          <rect
            x={b.x}
            y={chartH - b.pH}
            width={barW}
            height={Math.max(b.pH, 0)}
            rx="3"
            fill="var(--accent-lavender)"
          >
            <title>{b.date} 原定 {formatMinutesLabel(b.plannedM)}</title>
          </rect>
          <rect
            x={b.x}
            y={chartH - b.pH - b.aH}
            width={barW}
            height={Math.max(b.aH, 0)}
            rx="3"
            fill="var(--accent-mint)"
          >
            <title>{b.date} 临时 {formatMinutesLabel(b.aH > 0 ? b.adHocM : 0)}</title>
          </rect>
          <text
            x={b.x + barW / 2}
            y={chartH + 16}
            text-anchor="middle"
            fill="var(--text-muted)"
            font-size="10"
          >
            {b.label}
          </text>
        </g>
      {/each}
    </svg>
  </div>
</div>

<style>
  .chart-box {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .legend {
    display: flex;
    gap: 12px;
    font-size: 11px;
    color: var(--text-secondary);
  }

  .legend span {
    display: inline-flex;
    align-items: center;
    gap: 5px;
  }

  .legend i {
    display: inline-block;
    width: 8px;
    height: 8px;
    border-radius: 2px;
  }

  .svg-scroll {
    overflow-x: auto;
  }
</style>
