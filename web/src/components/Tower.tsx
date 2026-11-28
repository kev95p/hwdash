import { useLayoutEffect, useRef } from 'preact/hooks';
import type { Alert, Standing } from '../attention';
import { fmtInt } from '../format';
import type { Machine } from '../useStream';

/** Color de «escudería» de cada equipo, por su posición en la configuración. */
export const HOST_COLORS = ['#2dd4bf', '#f472b6', '#a3e635', '#818cf8'];
export function hostColor(id: number): string {
  return HOST_COLORS[id % HOST_COLORS.length];
}

/** Nombre corto de un equipo: el del agente o, si nunca respondió, su URL. */
export function machineName(m: Machine): string {
  const host = m.latest?.sample.host.name;
  if (host) return host;
  try {
    return new URL(m.source.label).hostname || `Equipo ${m.id + 1}`;
  } catch {
    return `Equipo ${m.id + 1}`;
  }
}

// Medidas de styles.css: cabecera 56, fila de equipo 60, cabecera de avisos
// ~54 (relleno incluido), fila de aviso 50. Pantalla fija de 600 px de alto.
const HEAD = 56;
const STANDING = 60;
const NOTICES_HEAD = 54;
const NOTICE = 50;

/** Filas de aviso que caben enteras bajo los equipos. */
function alertRowsFor(hosts: number): number {
  return Math.max(1, Math.floor((600 - HEAD - hosts * STANDING - NOTICES_HEAD) / NOTICE));
}

interface Props {
  /** Si el servicio de la Pi responde (sin él, todo está FUERA). */
  serviceOk: boolean;
  standings: Standing[];
  selectedId: number | null;
  clock: number;
  onSelect: (id: number) => void;
  onAlert: (a: Alert) => void;
  onScreenOff: () => void;
}

export function Tower({ serviceOk, standings, selectedId, clock, onSelect, onAlert, onScreenOff }: Props) {
  // Orden global por gravedad (estable: dentro de un nivel, el de la torre),
  // para que lo que se oculta en «y N más» sea siempre lo menos grave.
  const alerts = standings
    .flatMap((s) => s.alerts)
    .sort((a, b) => Number(a.level === 'warn') - Number(b.level === 'warn'));
  // «Todo en orden» sólo si hay algún equipo del que se sepa algo.
  const known = standings.some((s) => !s.out);
  const max = alertRowsFor(standings.length);
  const shown = alerts.length > max ? alerts.slice(0, max - 1) : alerts;
  const hidden = alerts.length - shown.length;
  const time = new Date(clock).toLocaleTimeString('es', { hour: '2-digit', minute: '2-digit' });

  // El único movimiento del mundo: cuando la clasificación cambia, cada fila
  // se desplaza una vez desde su posición anterior (FLIP), para que se vea
  // quién sube a P1. Nada se mueve mientras el orden no cambie.
  const rows = useRef(new Map<number, HTMLElement>());
  const tops = useRef(new Map<number, number>());
  useLayoutEffect(() => {
    const reduce = window.matchMedia?.('(prefers-reduced-motion: reduce)').matches;
    const next = new Map<number, number>();
    rows.current.forEach((el, id) => {
      const top = el.offsetTop;
      next.set(id, top);
      const before = tops.current.get(id);
      if (!reduce && before !== undefined && before !== top) {
        el.animate([{ transform: `translateY(${before - top}px)` }, { transform: 'translateY(0)' }], {
          duration: 240,
          easing: 'cubic-bezier(0.16, 1, 0.3, 1)',
        });
      }
    });
    tops.current = next;
  });

  return (
    <nav class="tower" aria-label="Equipos">
      <header class="tower-head">
        <span class="tower-clock">{time}</span>
        <button type="button" class="power" aria-label="Apagar la pantalla" onClick={onScreenOff}>
          <svg viewBox="0 0 24 24" aria-hidden="true">
            <path d="M12 3.5v8" />
            <path d="M6.6 7a7.5 7.5 0 1 0 10.8 0" />
          </svg>
          <span>Apagar</span>
        </button>
      </header>

      <ol class="standings">
        {standings.map((s, i) => {
          const m = s.machine;
          const sample = m.latest?.sample;
          const top = s.alerts[0];
          // Columna corta, como el intervalo en una torre: una cifra (uso,
          // temperatura, disco) o, si el aviso es un contenedor, la marca de
          // gravedad y cuántos avisos tiene; el detalle está en «Avisos».
          // Conectando todavía no es FUERA: no se sabe nada aún.
          const value = s.out ? (
            m.status === 'connecting' && serviceOk ? '—' : 'FUERA'
          ) : top?.container ? (
            <span class="standing-flag">
              <span class={`mark ${s.level}`} aria-label={s.level === 'crit' ? 'crítico' : 'atención'} />
              {s.alerts.length}
            </span>
          ) : top ? (
            top.value
          ) : (
            `${fmtInt(sample?.cpu.usage_pct)}%`
          );
          const cls = s.out ? 'out' : s.level;
          return (
            <li
              key={m.id}
              ref={(el) => {
                if (el) rows.current.set(m.id, el);
                else rows.current.delete(m.id);
              }}
            >
              <button
                type="button"
                class={`standing ${cls}${m.id === selectedId ? ' selected' : ''}`}
                aria-current={m.id === selectedId ? 'true' : undefined}
                onClick={() => onSelect(m.id)}
              >
                <span class="pos">{i + 1}</span>
                <span class="team" style={{ background: hostColor(m.id) }} />
                <span class="standing-name">{machineName(m)}</span>
                <span class="standing-value">{value}</span>
              </button>
            </li>
          );
        })}
      </ol>

      <section class="notices" aria-label="Avisos">
        <h2 class="notices-head">
          Avisos<span class="notices-count">{alerts.length || ''}</span>
        </h2>
        {alerts.length === 0 ? (
          <p class="all-clear">{known ? 'Todo en orden' : 'Sin datos de ningún equipo'}</p>
        ) : (
          <ul>
            {shown.map((a) => (
              <li key={`${a.machineId}-${a.label}`}>
                <button type="button" class={`notice ${a.level}`} onClick={() => onAlert(a)}>
                  <span class={`mark ${a.level}`} aria-label={a.level === 'crit' ? 'crítico' : 'atención'} />
                  <span class="team" style={{ background: hostColor(a.machineId) }} />
                  <span class="notice-label">{a.label}</span>
                  <span class="notice-value">{a.value}</span>
                </button>
              </li>
            ))}
            {hidden > 0 && <li class="notice-more">y {hidden} más</li>}
          </ul>
        )}
      </section>
    </nav>
  );
}
