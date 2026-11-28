import { useState } from 'preact/hooks';
import type { Sample } from '../types';
import { DASH, fmtBytes, fmtInt, isNum, pctOf } from '../format';
import { THRESHOLDS, levelOf } from '../attention';
import type { Sector } from './Panes';

const PAGE_SIZE = 6;
const rate = (n: number | null | undefined) => isNum(n) ? `${fmtBytes(n)}/s` : DASH;

export function routerSectors(s: Sample): Sector[] {
  const wan = s.router?.wan_up;
  const ram = pctOf(s.memory.used_bytes, s.memory.total_bytes);
  return [
    { label: 'WAN', value: wan == null ? DASH : wan ? 'Enlace activo' : 'Sin enlace', level: wan === false ? 'warn' : 'ok' },
    { label: 'CPU', value: `${fmtInt(s.cpu.temp_c)} °C`, level: levelOf(s.cpu.temp_c, THRESHOLDS.cpuTemp) },
    { label: 'Memoria', value: `${fmtInt(ram)} %`, level: 'ok' },
  ];
}

export function RouterPane({ sample }: { sample: Sample }) {
  const [page, setPage] = useState(0);
  const clients = sample.router?.clients;
  const sorted = [...(clients ?? [])].sort((a,b) =>
    ((b.rx_bytes_per_s ?? -1) + (b.tx_bytes_per_s ?? -1)) - ((a.rx_bytes_per_s ?? -1) + (a.tx_bytes_per_s ?? -1)) || a.name.localeCompare(b.name));
  const pages = Math.max(1, Math.ceil(sorted.length / PAGE_SIZE));
  const current = Math.min(page, pages - 1);
  const sum = (key: 'rx_bytes_per_s' | 'tx_bytes_per_s') => {
    if (clients?.length === 0) return 0;
    const values = sorted.map(c=>c[key]).filter(isNum);
    return values.length && values.length === sorted.length ? values.reduce((a,b)=>a+b,0) : null;
  };
  return (
    <div class="router-body">
      <dl class="router-overview">
        <div><dt>Conectados</dt><dd>{clients == null ? DASH : clients.length}</dd></div>
        <div><dt>Descarga · clientes</dt><dd>{rate(sum('rx_bytes_per_s'))}</dd></div>
        <div><dt>Subida · clientes</dt><dd>{rate(sum('tx_bytes_per_s'))}</dd></div>
      </dl>
      <h2 class="router-title">Mayor consumo ahora</h2>
      {clients == null ? <p class="empty">No se pueden leer los clientes del router.</p> : clients.length === 0 ?
        <p class="empty">No hay clientes conectados.</p> : (
        <table class="router-table">
          <thead><tr><th>Dispositivo</th><th>IP</th><th class="num">Descarga</th><th class="num">Subida</th></tr></thead>
          <tbody>{sorted.slice(current*PAGE_SIZE,(current+1)*PAGE_SIZE).map(c=>(
            <tr key={c.id}><td title={c.name}>{c.name}</td><td>{c.ip ?? DASH}</td><td class="num">{rate(c.rx_bytes_per_s)}</td><td class="num">{rate(c.tx_bytes_per_s)}</td></tr>
          ))}</tbody>
        </table>
      )}
      <footer class="router-footer">
        <span>{clients == null ? 'Sin datos' : `${clients.length} clientes`} · {current+1}/{pages}</span>
        <button type="button" disabled={current===0} onClick={()=>setPage(current-1)}>Anterior</button>
        <button type="button" disabled={current>=pages-1} onClick={()=>setPage(current+1)}>Siguiente</button>
      </footer>
      <p class="router-note">Tráfico observado por el router; puede excluir comunicaciones directas dentro de la LAN.</p>
    </div>
  );
}
