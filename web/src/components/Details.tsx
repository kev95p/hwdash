import { useEffect, useState } from 'preact/hooks';
import { DASH, fmtBytes, fmtRate, isNum } from '../format';
import type { Container, FrigateStats } from '../types';
import { NetArrow } from './Icons';
import { LineChart } from './LineChart';
import { WindowPicker, windowLabel } from './WindowPicker';

function CloseButton({ onClose }: { onClose: () => void }) {
  return (
    <button type="button" class="close" onClick={onClose} aria-label="Cerrar">
      Cerrar
    </button>
  );
}

interface CtPoint {
  t_ms: number;
  cpu: number | null;
  mem: number | null;
  rx: number | null;
  tx: number | null;
}

interface ContainerDetailProps {
  machineId: number;
  name: string;
  container: Container | undefined;
  now: number;
  intervalMs: number;
  seconds: number;
  onSeconds: (s: number) => void;
  onClose: () => void;
}

/** Detalle de un contenedor: CPU, memoria y red de los últimos 1–15 min. */
export function ContainerDetail(p: ContainerDetailProps) {
  const [points, setPoints] = useState<CtPoint[]>([]);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let alive = true;
    const load = async () => {
      try {
        const r = await fetch(`/api/sources/${p.machineId}/containers/${encodeURIComponent(p.name)}`);
        if (!r.ok) throw new Error(r.status === 404 ? 'sin historial todavía' : `HTTP ${r.status}`);
        const data: CtPoint[] = await r.json();
        if (alive) {
          setPoints(data);
          setError(null);
        }
      } catch (e) {
        if (alive) setError(String((e as Error).message ?? e));
      }
    };
    load();
    // El historial completo es pequeño (≤ 900 puntos): se vuelve a pedir.
    const id = window.setInterval(load, 3000);
    return () => {
      alive = false;
      window.clearInterval(id);
    };
  }, [p.machineId, p.name]);

  const c = p.container;
  const times = points.map((x) => x.t_ms);
  const common = { times, now: p.now, seconds: p.seconds, intervalMs: p.intervalMs };
  const HEALTH: Record<string, string> = { healthy: 'sano', unhealthy: 'no sano', starting: 'iniciando' };
  const STATE: Record<string, string> = {
    exited: c?.exit_code === 0 ? 'terminó' : `terminó con error ${c?.exit_code ?? ''}`.trim(),
    restarting: 'reiniciando',
    paused: 'pausado',
    created: 'creado',
    dead: 'muerto',
  };
  const state = !c
    ? 'ya no aparece en Docker'
    : c.state === 'running'
      ? c.health
        ? `en marcha · ${HEALTH[c.health] ?? c.health}`
        : 'en marcha'
      : (STATE[c.state] ?? c.state);

  return (
    <div class="detail">
      <header class="detail-head">
        <div class="detail-title">
          <span class="detail-name">{p.name}</span>
          <span class="detail-sub">{state}</span>
        </div>
        <WindowPicker value={p.seconds} onChange={p.onSeconds} />
        <CloseButton onClose={p.onClose} />
      </header>
      {error && points.length === 0 ? (
        <div class="detail-empty">{error}</div>
      ) : (
        <div class="detail-charts">
          <section class="metric">
            <div class="metric-now">
              <span class="card-title">CPU</span>
              <span class="metric-value">{isNum(c?.cpu_pct) ? `${c.cpu_pct < 10 ? c.cpu_pct.toFixed(1) : Math.round(c.cpu_pct)}` : DASH}</span>
              <span class="metric-unit">% de un núcleo</span>
            </div>
            <LineChart {...common} series={[{ values: points.map((x) => x.cpu), cls: 'cpu' }]} fmt={(v) => `${Math.round(v)}%`} />
          </section>
          <section class="metric">
            <div class="metric-now">
              <span class="card-title">RAM</span>
              <span class="metric-value">{fmtBytes(c?.mem_bytes)}</span>
              <span class="metric-unit">últimos {windowLabel(p.seconds)}</span>
            </div>
            <LineChart {...common} series={[{ values: points.map((x) => x.mem), cls: 'mem' }]} fmt={(v) => fmtBytes(v)} />
          </section>
          <section class="metric">
            <div class="metric-now">
              <span class="card-title">Red</span>
              <span class="metric-value net">
                <NetArrow dir="down" label="bajada" /> {fmtRate(c?.net_rx_bytes_per_s)}{' '}
                <NetArrow dir="up" label="subida" /> {fmtRate(c?.net_tx_bytes_per_s)}
              </span>
              <span class="metric-unit">bytes/s</span>
            </div>
            <LineChart
              {...common}
              series={[
                { values: points.map((x) => x.rx), cls: 'rx' },
                { values: points.map((x) => x.tx), cls: 'tx' },
              ]}
              fmt={(v) => fmtRate(v)}
            />
          </section>
        </div>
      )}
    </div>
  );
}

interface CameraViewProps {
  machineId: number;
  camera: string;
  frigate: FrigateStats | null | undefined;
  onClose: () => void;
}

/** Última imagen de una cámara de Frigate, refrescada cada 2 s. */
export function CameraView({ machineId, camera, frigate, onClose }: CameraViewProps) {
  const [src, setSrc] = useState<string | null>(null);
  const [failed, setFailed] = useState(false);

  useEffect(() => {
    let alive = true;
    const load = () => {
      // Precargar y cambiar sólo cuando la nueva imagen está lista: sin parpadeo.
      const url = `/api/sources/${machineId}/frigate/${encodeURIComponent(camera)}/latest.jpg?t=${Date.now()}`;
      const img = new Image();
      img.onload = () => {
        if (alive) {
          setSrc(url);
          setFailed(false);
        }
      };
      img.onerror = () => alive && setFailed(true);
      img.src = url;
    };
    load();
    const id = window.setInterval(load, 2000);
    return () => {
      alive = false;
      window.clearInterval(id);
    };
  }, [machineId, camera]);

  const cam = frigate?.cameras.find((c) => c.name === camera);
  return (
    <div class="detail">
      <header class="detail-head">
        <div class="detail-title">
          <span class="detail-name">{camera}</span>
          <span class="detail-sub">
            {isNum(cam?.camera_fps) ? `${cam.camera_fps.toFixed(1)} fps` : DASH} · detección{' '}
            {isNum(cam?.detection_fps) ? `${cam.detection_fps.toFixed(1)} fps` : DASH}
          </span>
        </div>
        <CloseButton onClose={onClose} />
      </header>
      <div class="camera">
        {src ? <img src={src} alt={`Cámara ${camera}`} /> : <span class="muted">{failed ? 'Sin imagen de la cámara' : 'Cargando…'}</span>}
        {src && failed && <span class="camera-stale">imagen sin actualizar</span>}
      </div>
    </div>
  );
}
