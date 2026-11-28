export const DASH = '—';

const GIB = 1024 ** 3;

export function isNum(v: number | null | undefined): v is number {
  return typeof v === 'number' && Number.isFinite(v);
}

export function fmtInt(v: number | null | undefined): string {
  return isNum(v) ? String(Math.round(v)) : DASH;
}

export function fmtPower(v: number | null | undefined): string {
  if (!isNum(v)) return DASH;
  return v < 10 ? v.toFixed(1) : String(Math.round(v));
}

export function fmtGiB(bytes: number | null | undefined): string {
  if (!isNum(bytes)) return DASH;
  const g = bytes / GIB;
  return g >= 100 ? String(Math.round(g)) : g.toFixed(1);
}

export function pctOf(used: number | null | undefined, total: number | null | undefined): number | null {
  if (!isNum(used) || !isNum(total) || total <= 0) return null;
  return Math.min(100, Math.max(0, (used / total) * 100));
}

export function fmtAge(ms: number): string {
  const s = Math.max(0, Math.round(ms / 1000));
  if (s < 60) return `${s} s`;
  const m = Math.floor(s / 60);
  if (m < 60) return `${m} min`;
  const h = Math.floor(m / 60);
  return `${h} h ${m % 60} min`;
}

export const OS_LABEL: Record<string, string> = {
  windows: 'Windows',
  macos: 'macOS',
  linux: 'Linux',
  other: 'Otro',
};

/** 2.7 GB, 278 MB, 4.1 MB (base 1024, como `docker stats`). */
export function fmtBytes(b: number | null | undefined): string {
  if (!isNum(b)) return DASH;
  const units = ['B', 'KB', 'MB', 'GB', 'TB'];
  let v = b;
  let i = 0;
  while (v >= 1024 && i < units.length - 1) {
    v /= 1024;
    i++;
  }
  return `${v >= 100 || i === 0 ? Math.round(v) : v.toFixed(1)} ${units[i]}`;
}

/** Tasa de red compacta: «3.1M», «120K», «0». La unidad (B/s) va en la cabecera. */
export function fmtRate(bps: number | null | undefined): string {
  if (!isNum(bps)) return DASH;
  if (bps < 1024) return bps < 1 ? '0' : `${Math.round(bps)}`;
  if (bps < 1024 ** 2) return `${Math.round(bps / 1024)}K`;
  const m = bps / 1024 ** 2;
  return `${m >= 10 ? Math.round(m) : m.toFixed(1)}M`;
}

/** Tiempo en marcha corto: «4 sem», «3 d», «5 h», «12 min», «30 s». */
export function fmtUptime(s: number | null | undefined): string {
  if (!isNum(s)) return DASH;
  if (s < 60) return `${Math.round(s)} s`;
  if (s < 3600) return `${Math.floor(s / 60)} min`;
  if (s < 86400) return `${Math.floor(s / 3600)} h`;
  if (s < 14 * 86400) return `${Math.floor(s / 86400)} d`;
  if (s < 60 * 86400) return `${Math.floor(s / (7 * 86400))} sem`;
  return `${Math.floor(s / (30 * 86400))} mes`;
}
