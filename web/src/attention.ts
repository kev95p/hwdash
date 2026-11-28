// Qué pide atención y en qué orden: la lógica de la torre.
// Los umbrales viven aquí, en un solo sitio (PRODUCT.md: temperatura alta,
// contenedor con problemas, disco casi lleno).
import { fmtInt, isNum, pctOf } from './format';
import type { Container, Sample } from './types';
import type { Machine } from './useStream';

export type Level = 'crit' | 'warn' | 'ok';

export const THRESHOLDS = {
  cpuTemp: { warn: 85, crit: 95 },
  gpuTemp: { warn: 83, crit: 90 },
  diskPct: { warn: 85, crit: 95 },
};

const RANK: Record<Level, number> = { crit: 0, warn: 1, ok: 2 };

export function worst(levels: Level[]): Level {
  return levels.reduce<Level>((a, b) => (RANK[b] < RANK[a] ? b : a), 'ok');
}

export function levelOf(v: number | null | undefined, t: { warn: number; crit: number }): Level {
  if (!isNum(v)) return 'ok';
  return v >= t.crit ? 'crit' : v >= t.warn ? 'warn' : 'ok';
}

/** Gravedad de un contenedor (la misma regla en la torre y en la tabla). */
export function containerLevel(c: Container): Level | 'off' {
  if (c.state === 'running') {
    if (c.health === 'unhealthy') return 'crit';
    if (c.health === 'starting' || (isNum(c.uptime_s) && c.uptime_s < 600)) return 'warn';
    return 'ok';
  }
  if (c.state === 'restarting' || c.state === 'dead') return 'crit';
  if (c.state === 'exited') return c.exit_code === 0 ? 'off' : 'crit';
  return 'off';
}

export interface Alert {
  machineId: number;
  level: Exclude<Level, 'ok'>;
  /** Qué es: «GPU», «Disco», el nombre de un contenedor… */
  label: string;
  /** El valor que lo explica: «92 °C», «96 %», «no sano». */
  value: string;
  /** Al tocarlo se abre este detalle. */
  container?: string;
}

const STATE_WORD: Record<string, string> = {
  restarting: 'reiniciando',
  dead: 'muerto',
  exited: 'error',
};

/** Avisos de una muestra, del más grave al menos. */
export function alertsOf(machineId: number, s: Sample): Alert[] {
  const out: Alert[] = [];
  const push = (level: Level, label: string, value: string, container?: string) => {
    if (level !== 'ok') out.push({ machineId, level, label, value, container });
  };
  push(levelOf(s.cpu.temp_c, THRESHOLDS.cpuTemp), 'CPU', `${fmtInt(s.cpu.temp_c)} °C`);
  if (s.router?.wan_up === false) push('warn', 'WAN', 'sin enlace');
  if (s.router && s.router.clients == null) push('warn', 'Clientes', 'sin datos');
  const gpu = s.gpus[0];
  if (gpu) push(levelOf(gpu.temp_c, THRESHOLDS.gpuTemp), 'GPU', `${fmtInt(gpu.temp_c)} °C`);
  const disk = pctOf(s.disk?.used_bytes, s.disk?.total_bytes);
  push(levelOf(disk, THRESHOLDS.diskPct), 'Disco', `${fmtInt(disk)} %`);
  const rec = pctOf(s.frigate?.recordings?.used_bytes, s.frigate?.recordings?.total_bytes);
  push(levelOf(rec, THRESHOLDS.diskPct), 'Grabaciones', `${fmtInt(rec)} %`);
  for (const c of s.containers ?? []) {
    const lv = containerLevel(c);
    if (lv === 'crit' || lv === 'warn') {
      const value =
        c.health === 'unhealthy'
          ? 'no sano'
          : c.state === 'running'
            ? c.health === 'starting'
              ? 'iniciando'
              : 'reinició'
            : `${STATE_WORD[c.state] ?? c.state}${c.state === 'exited' && isNum(c.exit_code) ? ` ${c.exit_code}` : ''}`;
      push(lv, c.name, value, c.name);
    }
  }
  return out.sort((a, b) => RANK[a.level] - RANK[b.level]);
}

export interface Standing {
  machine: Machine;
  /** Desconectado o sin datos: va al fondo como «FUERA». */
  out: boolean;
  level: Level;
  alerts: Alert[];
}

/** Clasificación: lo crítico arriba, luego atención, luego bien; FUERA al fondo. */
export function standings(machines: Machine[], serviceOk: boolean): Standing[] {
  return machines
    .map((m) => {
      const sample = m.latest?.sample ?? null;
      const out = !serviceOk || m.status !== 'connected' || !sample;
      const alerts = sample && !out ? alertsOf(m.id, sample) : [];
      return { machine: m, out, alerts, level: worst(alerts.map((a) => a.level)) };
    })
    .sort((a, b) => Number(a.out) - Number(b.out) || RANK[a.level] - RANK[b.level] || a.machine.id - b.machine.id);
}
