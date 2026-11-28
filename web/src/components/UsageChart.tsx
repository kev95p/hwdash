import type { HistoryPoint } from '../types';
import { WindowPicker, windowLabel } from './WindowPicker';

interface Props {
  points: HistoryPoint[];
  now: number;
  seconds: number;
  intervalMs: number;
  onSeconds: (s: number) => void;
}

const W = 600;
const H = 200;

/**
 * Trazo SVG con huecos: se corta la línea cuando el valor es null (equipo
 * desconectado) o cuando falta un tramo de tiempo (p. ej. el servicio se
 * reinició).
 */
function path(points: HistoryPoint[], key: 'cpu' | 'gpu', now: number, seconds: number, maxGap: number): string {
  const span = seconds * 1000;
  let d = '';
  let prevT: number | null = null;
  for (const p of points) {
    const v = p[key];
    if (v === null || v === undefined) {
      prevT = null;
      continue;
    }
    const x = ((p.t_ms - (now - span)) / span) * W;
    const y = H - (Math.min(100, Math.max(0, v)) / 100) * H;
    const cont = prevT !== null && p.t_ms - prevT <= maxGap;
    d += `${cont ? 'L' : 'M'}${x.toFixed(1)},${y.toFixed(1)}`;
    prevT = p.t_ms;
  }
  return d;
}

/** Tramos sin datos, sombreados para que el hueco se lea como desconexión. */
function gaps(points: HistoryPoint[], now: number, seconds: number): Array<[number, number]> {
  const span = seconds * 1000;
  const out: Array<[number, number]> = [];
  let start: number | null = null;
  for (const p of points) {
    const empty = p.cpu === null && p.gpu === null;
    if (empty && start === null) start = p.t_ms;
    if (!empty && start !== null) {
      out.push([start, p.t_ms]);
      start = null;
    }
  }
  if (start !== null) out.push([start, now]);
  const toX = (t: number) => Math.max(0, ((t - (now - span)) / span) * W);
  return out.map(([a, b]) => [toX(a), toX(b)]);
}

export function UsageChart({ points: all, now, seconds, intervalMs, onSeconds }: Props) {
  const maxGap = intervalMs * 2.5;
  // El servidor guarda 15 min; sólo se dibuja la ventana elegida (fuera de
  // ella las coordenadas serían negativas y el trazo invadiría la pantalla).
  const from = now - seconds * 1000;
  const points = all.filter((p) => p.t_ms >= from);
  return (
    <section class="chart">
      <header class="chart-head">
        {/* Sin leyenda: CPU y GPU ya llevan su color de serie en sus cabeceras. */}
        <h2 class="small-head" aria-label={`Uso, ${windowLabel(seconds)}`}>
          Uso
        </h2>
        <WindowPicker value={seconds} onChange={onSeconds} />
      </header>
      <div class="chart-area">
        <svg viewBox={`0 0 ${W} ${H}`} preserveAspectRatio="none" class="chart-svg">
          {gaps(points, now, seconds).map(([a, b]) => (
            <rect class="gap" x={a} y={0} width={Math.max(2, b - a)} height={H} />
          ))}
          {[0, 50, 100].map((v) => (
            <line class="grid" x1={0} x2={W} y1={H - (v / 100) * H} y2={H - (v / 100) * H} />
          ))}
          <path class="line gpu" d={path(points, 'gpu', now, seconds, maxGap)} />
          <path class="line cpu" d={path(points, 'cpu', now, seconds, maxGap)} />
        </svg>
        <div class="y-labels">
          <span>100</span>
          <span>50</span>
          <span>0</span>
        </div>
      </div>
    </section>
  );
}
