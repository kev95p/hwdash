import type { ComponentChildren } from 'preact';
import { useState } from 'preact/hooks';
import { type Level, THRESHOLDS, containerLevel, levelOf, worst } from '../attention';
import { DASH, OS_LABEL, fmtBytes, fmtGiB, fmtInt, fmtPower, fmtRate, fmtUptime, isNum, pctOf } from '../format';
import type { Container, FrigateStats, Sample } from '../types';
import { NetArrow } from './Icons';
import { hostColor } from './Tower';

// ---------- cabecera y sectores ----------

export interface Status {
  cls: 'ok' | 'wait' | 'down';
  text: string;
  detail?: string;
}

export function PaneHeader(props: {
  id: number;
  name: string;
  sample: Sample | null;
  status: Status;
  badges: string[];
}) {
  const { sample } = props;
  return (
    <header class="pane-head">
      <span class="team team-lg" style={{ background: hostColor(props.id) }} />
      <h1 class="pane-name">{props.name}</h1>
      {sample && <span class="pane-os">{sample.host.os_version ?? OS_LABEL[sample.host.os]}</span>}
      {props.badges.map((b) => (
        <span class="tag" key={b}>
          {b}
        </span>
      ))}
      <span class={`live ${props.status.cls}`}>
        <span class="live-dot" />
        {props.status.text}
        {props.status.detail && <span class="live-detail"> · {props.status.detail}</span>}
      </span>
    </header>
  );
}

export interface Sector {
  label: string;
  value: string;
  level: Level;
}

/** La barra de sectores: el estado de cada área del equipo, de un vistazo. */
export function Sectors({ items }: { items: Sector[] }) {
  return (
    <ol class="sectors">
      {items.map((s) => (
        <li key={s.label} class={`sector ${s.level}`}>
          <span class="sector-bar" />
          <span class="sector-label">
            {s.label} <b>{s.value}</b>
          </span>
        </li>
      ))}
    </ol>
  );
}

function Bar({ pct }: { pct: number | null }) {
  return (
    <span class="meter">
      <span class="meter-fill" style={{ width: `${pct ?? 0}%` }} />
    </span>
  );
}

// ---------- PC ----------

function Readout(props: {
  title: string;
  name?: string | null;
  usage?: number | null;
  temp?: number | null;
  power?: number | null;
  tempLevel: Level;
  series: 'cpu' | 'gpu';
}) {
  return (
    <section class={`readout ${props.series}`}>
      <h2 class="readout-head">
        <span class="series-key" />
        {props.title}
        <span class="readout-name">{props.name ?? 'No detectada'}</span>
      </h2>
      <p class="readout-big">
        {fmtInt(props.usage)}
        <span class="unit">%</span>
      </p>
      <dl class="readout-pair">
        <div class={props.tempLevel}>
          <dt>Temperatura</dt>
          <dd>
            {fmtInt(props.temp)}
            <span class="unit">°C</span>
          </dd>
        </div>
        <div>
          <dt>Potencia</dt>
          <dd>
            {fmtPower(props.power)}
            <span class="unit">W</span>
          </dd>
        </div>
      </dl>
    </section>
  );
}

function Memory(props: { title: string; used?: number | null; total?: number | null; note?: string }) {
  const pct = pctOf(props.used, props.total);
  return (
    <section class="memory">
      <h2 class="small-head">{props.title}</h2>
      {props.note ? (
        <p class="memory-note">{props.note}</p>
      ) : (
        <>
          <p class="memory-value">
            {fmtGiB(props.used)}
            <span class="unit"> GB</span>
          </p>
          <p class="memory-of">de {fmtGiB(props.total)} GB</p>
          <div class="memory-foot">
            <Bar pct={pct} />
            <span>{pct === null ? DASH : `${fmtInt(pct)} %`}</span>
          </div>
        </>
      )}
    </section>
  );
}

function HostNetwork({ sample }: { sample: Sample }) {
  const rate = (bytes: number | null | undefined) => isNum(bytes) ? `${fmtBytes(bytes)}/s` : DASH;
  return (
    <section class="host-network" aria-label="Tráfico de red del equipo">
      <h2 class="small-head">Red</h2>
      <dl>
        <div><dt>Descarga</dt><dd>{rate(sample.network?.rx_bytes_per_s)}</dd></div>
        <div><dt>Subida</dt><dd>{rate(sample.network?.tx_bytes_per_s)}</dd></div>
      </dl>
    </section>
  );
}

export function pcSectors(s: Sample): Sector[] {
  const gpu = s.gpus[0];
  const mem = pctOf(s.memory.used_bytes, s.memory.total_bytes);
  const disk = pctOf(s.disk?.used_bytes, s.disk?.total_bytes);
  const out: Sector[] = [
    { label: 'CPU', value: `${fmtInt(s.cpu.temp_c)} °C`, level: levelOf(s.cpu.temp_c, THRESHOLDS.cpuTemp) },
  ];
  if (gpu) out.push({ label: 'GPU', value: `${fmtInt(gpu.temp_c)} °C`, level: levelOf(gpu.temp_c, THRESHOLDS.gpuTemp) });
  out.push({ label: 'Memoria', value: `${fmtInt(mem)} %`, level: 'ok' });
  if (s.disk) out.push({ label: 'Disco', value: `${fmtInt(disk)} %`, level: levelOf(disk, THRESHOLDS.diskPct) });
  return out;
}

export function PcPane(props: { sample: Sample; chart: ComponentChildren }) {
  const s = props.sample;
  const gpu = s.gpus[0] ?? null;
  const unified = s.memory.unified && !gpu?.vram;
  return (
    <div class="pc-body">
      <div class="readouts">
        <Readout
          title="CPU"
          series="cpu"
          name={s.cpu.name}
          usage={s.cpu.usage_pct}
          temp={s.cpu.temp_c}
          power={s.cpu.power_w}
          tempLevel={levelOf(s.cpu.temp_c, THRESHOLDS.cpuTemp)}
        />
        <Readout
          title="GPU"
          series="gpu"
          name={gpu?.name}
          usage={gpu?.usage_pct}
          temp={gpu?.temp_c}
          power={gpu?.power_w}
          tempLevel={levelOf(gpu?.temp_c, THRESHOLDS.gpuTemp)}
        />
      </div>
      <div class="pc-foot">
        <Memory title="RAM" used={s.memory.used_bytes} total={s.memory.total_bytes} />
        {unified ? (
          <Memory title="VRAM" note={`Unificada: comparte los ${fmtGiB(s.memory.total_bytes)} GB de RAM`} />
        ) : (
          <Memory title="VRAM" used={gpu?.vram?.used_bytes} total={gpu?.vram?.total_bytes} />
        )}
        <HostNetwork sample={s} />
        {props.chart}
      </div>
    </div>
  );
}

// ---------- Servidor ----------

const RANK = { crit: 0, warn: 1, ok: 2, off: 3 } as const;

function stateLabel(c: Container): string {
  switch (c.state) {
    case 'running':
      if (c.health === 'unhealthy') return 'no sano';
      if (c.health === 'starting') return 'iniciando';
      return fmtUptime(c.uptime_s);
    case 'exited':
      return c.exit_code === 0 ? 'terminó' : `error ${c.exit_code ?? ''}`.trim();
    case 'restarting':
      return 'reiniciando';
    case 'paused':
      return 'pausado';
    case 'created':
      return 'creado';
    case 'dead':
      return 'muerto';
    default:
      return c.state;
  }
}


/** Filas que caben en la pestaña de contenedores. */
const MAX_ROWS = 7;

function Containers(props: { containers: Container[]; dockerError: boolean; onOpen: (n: string) => void }) {
  const sorted = [...props.containers].sort(
    (a, b) =>
      RANK[containerLevel(a)] - RANK[containerLevel(b)] || (b.cpu_pct ?? -1) - (a.cpu_pct ?? -1) || a.name.localeCompare(b.name),
  );
  const shown = sorted.length > MAX_ROWS ? sorted.slice(0, MAX_ROWS - 1) : sorted;
  const hidden = sorted.length - shown.length;
  if (props.containers.length === 0) {
    return (
      <p class="empty">
        {props.dockerError ? 'Docker no responde: revisa el proxy hwdash-socket-proxy en este equipo.' : 'No hay contenedores.'}
      </p>
    );
  }
  return (
    <table class="ct-table">
      <thead>
        <tr>
          <th class="ct-mark" />
          <th>Contenedor</th>
          <th class="num">CPU</th>
          <th class="num">RAM</th>
          <th class="num">
            Red <NetArrow dir="down" label="bajada" /> / <NetArrow dir="up" label="subida" />
          </th>
          <th class="num">Estado</th>
        </tr>
      </thead>
      <tbody>
        {shown.map((c) => {
          const lv = containerLevel(c);
          return (
            <tr key={c.name} class={lv} onClick={() => props.onOpen(c.name)}>
              <td class="ct-mark">
                <span class={`mark ${lv}`} />
              </td>
              <td class="ct-name">{c.name}</td>
              <td class="num strong">
                {isNum(c.cpu_pct) ? `${c.cpu_pct < 10 ? c.cpu_pct.toFixed(1) : Math.round(c.cpu_pct)}%` : DASH}
              </td>
              <td class="num">{fmtBytes(c.mem_bytes)}</td>
              <td class="num muted">
                {isNum(c.net_rx_bytes_per_s) || isNum(c.net_tx_bytes_per_s)
                  ? `${fmtRate(c.net_rx_bytes_per_s)} / ${fmtRate(c.net_tx_bytes_per_s)}`
                  : DASH}
              </td>
              <td class="num state">{stateLabel(c)}</td>
            </tr>
          );
        })}
        {hidden > 0 && (
          <tr class="ct-more">
            <td />
            <td colSpan={5}>y {hidden} más</td>
          </tr>
        )}
      </tbody>
    </table>
  );
}

function Frigate(props: { f: FrigateStats; error: boolean; onCamera: (n: string) => void }) {
  const { f } = props;
  const rec = f.recordings;
  const recPct = pctOf(rec?.used_bytes, rec?.total_bytes);
  return (
    <div class="frigate">
      {props.error && <p class="frigate-error">Frigate no responde: los datos pueden estar desactualizados.</p>}
      <table class="cam-table">
        <thead>
          <tr>
            <th>Cámara</th>
            <th class="num">Imagen</th>
            <th class="num">Detección</th>
            <th />
          </tr>
        </thead>
        <tbody>
          {f.cameras.map((c) => {
            const live = isNum(c.camera_fps) && c.camera_fps > 0;
            return (
              <tr key={c.name} class={live ? 'ok' : 'crit'} onClick={() => props.onCamera(c.name)}>
                <td class="cam-name">
                  <span class={`mark ${live ? 'ok' : 'crit'}`} />
                  {c.name}
                </td>
                <td class="num strong">{isNum(c.camera_fps) ? `${c.camera_fps.toFixed(1)} fps` : DASH}</td>
                <td class="num">{isNum(c.detection_fps) ? `${c.detection_fps.toFixed(1)} fps` : DASH}</td>
                <td class="num open">Ver imagen</td>
              </tr>
            );
          })}
        </tbody>
      </table>
      <dl class="frigate-facts">
        {f.detectors.map((d) => (
          <div key={d.name}>
            <dt>{d.name.charAt(0).toUpperCase() + d.name.slice(1)}</dt>
            <dd>{isNum(d.inference_ms) ? `${d.inference_ms.toFixed(1)} ms` : DASH}</dd>
          </div>
        ))}
        <div>
          <dt>GPU vídeo</dt>
          <dd>{isNum(f.gpu_pct) ? `${f.gpu_pct.toFixed(1)} %` : DASH}</dd>
        </div>
        <div class="frigate-rec">
          <dt>Grabaciones</dt>
          <dd>
            {fmtGiB(rec?.used_bytes)}
            <span class="unit"> / {fmtGiB(rec?.total_bytes)} GB</span>
          </dd>
          <Bar pct={recPct} />
        </div>
      </dl>
    </div>
  );
}

export function serverSectors(s: Sample): Sector[] {
  const mem = pctOf(s.memory.used_bytes, s.memory.total_bytes);
  const disk = pctOf(s.disk?.used_bytes, s.disk?.total_bytes);
  const cs = s.containers ?? [];
  const bad = cs.filter((c) => containerLevel(c) === 'crit').length;
  const ctLevel = worst(cs.map((c) => containerLevel(c)).filter((l): l is Level => l !== 'off'));
  return [
    { label: 'CPU', value: `${fmtInt(s.cpu.temp_c)} °C`, level: levelOf(s.cpu.temp_c, THRESHOLDS.cpuTemp) },
    { label: 'Memoria', value: `${fmtInt(mem)} %`, level: 'ok' },
    { label: 'Disco', value: `${fmtInt(disk)} %`, level: levelOf(disk, THRESHOLDS.diskPct) },
    // «en marcha / total»: el número también lo dice, no sólo el color.
    { label: 'Contenedores', value: `${cs.filter((c) => c.state === 'running').length}/${cs.length}`, level: bad ? 'crit' : ctLevel },
  ];
}

export function ServerPane(props: {
  sample: Sample;
  onContainer: (name: string) => void;
  onCamera: (name: string) => void;
}) {
  const s = props.sample;
  const [tab, setTab] = useState<'containers' | 'frigate'>('containers');
  const cs = s.containers ?? [];
  const frigate = s.frigate ?? null;
  const active = frigate ? tab : 'containers';
  const mem = pctOf(s.memory.used_bytes, s.memory.total_bytes);
  return (
    <div class="server-body">
      <dl class="figures">
        <div>
          <dt>CPU</dt>
          <dd>
            {fmtInt(s.cpu.usage_pct)}
            <span class="unit">%</span>
          </dd>
        </div>
        <div class={levelOf(s.cpu.temp_c, THRESHOLDS.cpuTemp)}>
          <dt>Temperatura</dt>
          <dd>
            {fmtInt(s.cpu.temp_c)}
            <span class="unit">°C</span>
          </dd>
        </div>
        <div>
          <dt>Potencia</dt>
          <dd>
            {fmtPower(s.cpu.power_w)}
            <span class="unit">W</span>
          </dd>
        </div>
        <div>
          <dt>RAM</dt>
          <dd>
            {fmtGiB(s.memory.used_bytes)}
            <span class="unit"> / {fmtGiB(s.memory.total_bytes)} GB · {fmtInt(mem)}%</span>
          </dd>
        </div>
      </dl>
      <HostNetwork sample={s} />
      <div class="tabs" role="tablist">
        <button type="button" role="tab" aria-selected={active === 'containers'} class={active === 'containers' ? 'on' : ''} onClick={() => setTab('containers')}>
          Contenedores <span class="tab-count">{cs.length}</span>
        </button>
        {frigate && (
          <button type="button" role="tab" aria-selected={active === 'frigate'} class={active === 'frigate' ? 'on' : ''} onClick={() => setTab('frigate')}>
            Frigate <span class="tab-count">{frigate.cameras.length} cámaras</span>
          </button>
        )}
      </div>
      <div class="tab-panel" role="tabpanel">
        {active === 'frigate' && frigate ? (
          <Frigate f={frigate} error={s.sources?.frigate?.startsWith('error') ?? false} onCamera={props.onCamera} />
        ) : (
          <Containers
            containers={cs}
            dockerError={s.sources?.containers?.startsWith('error') ?? false}
            onOpen={props.onContainer}
          />
        )}
      </div>
    </div>
  );
}
