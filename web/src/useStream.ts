import { useEffect, useState } from 'preact/hooks';
import type { HistoryPoint, HubSnapshot, Latest, LinkStatus, Snapshot, Update } from './types';

/** Estado de un equipo monitorizado. */
export interface Machine {
  id: number;
  status: LinkStatus;
  latest: Latest | null;
  lastError: string | null;
  history: HistoryPoint[];
  source: Snapshot['source'];
  intervalMs: number;
  historySeconds: number;
}

export interface DashState {
  /** false hasta recibir el primer snapshot. */
  ready: boolean;
  /** false si el propio servicio de la Pi no responde (SSE caído). */
  serviceOk: boolean;
  /** Reloj monotónico del servidor en el último mensaje. */
  serverTime: number;
  /** Date.now() local al recibir el último mensaje. */
  localAt: number;
  rotateSeconds: number;
  /** Compilación del servidor de la Pi. */
  serverBuild: string | null;
  machines: Machine[];
}

const initial: DashState = {
  ready: false,
  serviceOk: true,
  serverTime: 0,
  localAt: 0,
  rotateSeconds: 0,
  serverBuild: null,
  machines: [],
};

function prune(points: HistoryPoint[], now: number, seconds: number): HistoryPoint[] {
  const from = now - seconds * 1000;
  let i = 0;
  while (i < points.length && points[i].t_ms < from) i++;
  return i === 0 ? points : points.slice(i);
}

function fromSnapshot(s: Snapshot, now: number): Machine {
  return {
    id: s.id,
    status: s.status,
    latest: s.latest,
    lastError: s.last_error,
    history: prune(s.history, now, s.history_seconds),
    source: s.source,
    intervalMs: s.interval_ms,
    historySeconds: s.history_seconds,
  };
}

function applyUpdate(m: Machine, u: Update): Machine {
  const last = m.history[m.history.length - 1];
  // Puede llegar un punto ya incluido en el snapshot.
  const history = last && u.point.t_ms <= last.t_ms ? m.history : [...m.history, u.point];
  return {
    ...m,
    status: u.status,
    latest: u.latest,
    lastError: u.last_error,
    history: prune(history, u.server_time_ms, m.historySeconds),
  };
}

/**
 * Se suscribe a /api/stream (SSE). El historial de cada equipo vive en
 * memoria: el servidor envía los últimos 60 s al conectar y luego un punto
 * por tick y equipo, así que cambiar de equipo muestra su gráfico completo.
 */
export function useStream(url = '/api/stream'): DashState {
  const [state, setState] = useState<DashState>(initial);

  useEffect(() => {
    let es: EventSource | null = null;
    let lastMsg = Date.now();
    let retry: number | undefined;

    const open = () => {
      es = new EventSource(url);

      es.addEventListener('snapshot', (ev) => {
        lastMsg = Date.now();
        const s: HubSnapshot = JSON.parse((ev as MessageEvent).data);
        setState({
          ready: true,
          serviceOk: true,
          serverTime: s.server_time_ms,
          localAt: lastMsg,
          rotateSeconds: s.rotate_seconds,
          serverBuild: s.build ?? null,
          machines: s.sources.map((m) => fromSnapshot(m, s.server_time_ms)),
        });
      });

      es.addEventListener('update', (ev) => {
        lastMsg = Date.now();
        const u: Update = JSON.parse((ev as MessageEvent).data);
        setState((prev) => ({
          ...prev,
          serviceOk: true,
          serverTime: Math.max(prev.serverTime, u.server_time_ms),
          localAt: lastMsg,
          machines: prev.machines.map((m) => (m.id === u.id ? applyUpdate(m, u) : m)),
        }));
      });

      // EventSource reintenta solo; si el navegador lo cierra del todo
      // (p. ej. HTTP 5xx), lo reabrimos nosotros.
      es.onerror = () => {
        setState((p) => (p.serviceOk ? { ...p, serviceOk: false } : p));
        if (es && es.readyState === EventSource.CLOSED) {
          es.close();
          retry = window.setTimeout(open, 2000);
        }
      };
    };

    open();

    // Vigilancia: si no llega nada en varios intervalos, el servicio está caído
    // aunque la conexión TCP siga abierta.
    const watchdog = window.setInterval(() => {
      if (Date.now() - lastMsg > 5000) {
        setState((p) => (p.serviceOk ? { ...p, serviceOk: false } : p));
      }
    }, 1000);

    return () => {
      window.clearInterval(watchdog);
      window.clearTimeout(retry);
      es?.close();
    };
  }, [url]);

  return state;
}

const SELECTED_KEY = 'hwdash.selected';

function loadSelected(): number {
  try {
    const v = Number(window.localStorage.getItem(SELECTED_KEY));
    return Number.isInteger(v) && v >= 0 ? v : 0;
  } catch {
    return 0;
  }
}

export interface Selection {
  selected: number;
  next: () => void;
  prev: () => void;
  select: (i: number) => void;
}

/**
 * Equipo mostrado. Se cambia tocando su nombre o deslizando; con
 * `rotateSeconds > 0` rota solo y cualquier cambio manual reinicia la cuenta.
 * Se recuerda en localStorage si el navegador lo permite (en el kiosco
 * incógnito, no).
 */
export function useSelection(count: number, rotateSeconds: number): Selection {
  const [selected, setSelected] = useState(loadSelected);
  const [touchedAt, setTouchedAt] = useState(0);

  const move = (f: (s: number) => number) => {
    if (count < 2) return;
    setSelected((s) => ((f(s % count) % count) + count) % count);
    setTouchedAt(Date.now());
  };

  useEffect(() => {
    if (count < 2 || rotateSeconds <= 0) return;
    const id = window.setInterval(() => setSelected((s) => (s + 1) % count), rotateSeconds * 1000);
    return () => window.clearInterval(id);
  }, [count, rotateSeconds, touchedAt]);

  useEffect(() => {
    store(SELECTED_KEY, String(selected));
  }, [selected]);

  return {
    selected: count > 0 ? selected % count : 0,
    next: () => move((s) => s + 1),
    prev: () => move((s) => s - 1),
    select: (i: number) => move(() => i),
  };
}

function store(key: string, value: string) {
  try {
    window.localStorage.setItem(key, value);
  } catch {
    /* sin almacenamiento: sólo se pierde la preferencia */
  }
}

export const WINDOWS = [60, 300, 900] as const;
const WINDOW_KEY = 'hwdash.window';

/** Ventana de los gráficos (1, 5 o 15 min), elegida con botones. */
export function useWindowSeconds(): [number, (s: number) => void] {
  const [w, setW] = useState<number>(() => {
    try {
      const v = Number(window.localStorage.getItem(WINDOW_KEY));
      return (WINDOWS as readonly number[]).includes(v) ? v : 60;
    } catch {
      return 60;
    }
  });
  return [
    w,
    (s: number) => {
      setW(s);
      store(WINDOW_KEY, String(s));
    },
  ];
}

/** Fuerza un re-render periódico (para «hace N s» cuando no llegan datos). */
export function useClock(ms = 1000): number {
  const [now, setNow] = useState(Date.now());
  useEffect(() => {
    const id = window.setInterval(() => setNow(Date.now()), ms);
    return () => window.clearInterval(id);
  }, [ms]);
  return now;
}

/**
 * ¿El agente de este equipo es de otra compilación que el servidor?
 * `host.agent` = «hwdash-agent/0.1.0+b74ee97». Sin «+build» (agente anterior
 * a esta comprobación) también cuenta como desactualizado. Con un servidor
 * de desarrollo (`dev`) o datos simulados no se avisa.
 */
export function agentOutdated(m: Machine, serverBuild: string | null): boolean {
  const agent = m.latest?.sample.host.agent;
  if (!serverBuild || serverBuild === 'dev' || m.source.kind !== 'agent' || !agent) return false;
  const match = /^hwdash-agent\/[^+]+\+(.+)$/.exec(agent);
  return !match || match[1] !== serverBuild;
}
