import { isNum } from '../format';

export interface Series {
  values: Array<number | null>;
  cls: string;
}

interface Props {
  /** Instantes (ms monotónicos del servidor), uno por valor de cada serie. */
  times: number[];
  series: Series[];
  now: number;
  seconds: number;
  intervalMs: number;
  /** Máximo fijo del eje Y; sin él, se ajusta al máximo visible. */
  max?: number;
  /** Etiqueta del eje Y para un valor. */
  fmt: (v: number) => string;
}

const W = 600;
const H = 200;

/** Gráfico de líneas genérico con huecos donde faltan datos. */
export function LineChart({ times, series, now, seconds, intervalMs, max, fmt }: Props) {
  const span = seconds * 1000;
  const from = now - span;
  const maxGap = intervalMs * 2.5;
  let top = max ?? 0;
  if (max === undefined) {
    for (const s of series) {
      s.values.forEach((v, i) => {
        if (isNum(v) && times[i] >= from && v > top) top = v;
      });
    }
    top = top > 0 ? top * 1.15 : 1;
  }
  const path = (values: Array<number | null>) => {
    let d = '';
    let prevT: number | null = null;
    values.forEach((v, i) => {
      const t = times[i];
      if (!isNum(v) || t < from) {
        prevT = null;
        return;
      }
      const x = ((t - from) / span) * W;
      const y = H - (Math.min(top, Math.max(0, v)) / top) * H;
      d += `${prevT !== null && t - prevT <= maxGap ? 'L' : 'M'}${x.toFixed(1)},${y.toFixed(1)}`;
      prevT = t;
    });
    return d;
  };
  const hasData = series.some((s) => s.values.some((v, i) => isNum(v) && times[i] >= from));
  if (!hasData) {
    return <p class="chart-empty">Sin datos en esta ventana</p>;
  }
  return (
    <div class="chart-area">
      <svg viewBox={`0 0 ${W} ${H}`} preserveAspectRatio="none" class="chart-svg">
        {[0, 0.5, 1].map((f) => (
          <line class="grid" x1={0} x2={W} y1={H - f * H} y2={H - f * H} />
        ))}
        {series.map((s) => (
          <path class={`line ${s.cls}`} d={path(s.values)} />
        ))}
      </svg>
      <div class="y-labels">
        <span>{fmt(top)}</span>
        <span>{fmt(top / 2)}</span>
        <span>0</span>
      </div>
    </div>
  );
}
