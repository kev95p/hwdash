import { useRef, useState } from 'preact/hooks';
import { type Alert, standings } from './attention';
import { CameraView, ContainerDetail } from './components/Details';
import { PaneHeader, PcPane, Sectors, ServerPane, type Status, pcSectors, serverSectors } from './components/Panes';
import { Tower, machineName } from './components/Tower';
import { UsageChart } from './components/UsageChart';
import { RouterPane, routerSectors } from './components/RouterPane';
import { fmtAge } from './format';
import { type Machine, agentOutdated, useClock, useSelection, useStream, useWindowSeconds } from './useStream';

/** Panel abierto al tocar un contenedor o una cámara. */
type Detail = { kind: 'container' | 'camera'; machine: number; name: string };

/** Sin interacción, el detalle se cierra solo y vuelve el panel del equipo. */
const DETAIL_TIMEOUT_MS = 120_000;
/** Deslizamiento horizontal mínimo para cambiar de equipo. */
const SWIPE_PX = 90;

export function App() {
  const st = useStream();
  const clock = useClock(1000);
  const { selected, next, prev, select } = useSelection(st.machines.length, st.rotateSeconds);
  const [windowSec, setWindowSec] = useWindowSeconds();
  const [detail, setDetailState] = useState<Detail | null>(null);
  const detailTimer = useRef<number | undefined>(undefined);

  const setDetail = (d: Detail | null) => {
    window.clearTimeout(detailTimer.current);
    setDetailState(d);
    if (d) detailTimer.current = window.setTimeout(() => setDetailState(null), DETAIL_TIMEOUT_MS);
  };

  const m: Machine | null = st.machines[selected] ?? null;
  const order = standings(st.machines, st.serviceOk);
  const sample = m?.latest?.sample ?? null;
  const connected = st.serviceOk && m?.status === 'connected';
  const stale = sample !== null && !connected;
  const openDetail = detail && m && detail.machine === m.id ? detail : null;

  // Reloj del servidor estimado ahora mismo (para «hace N s»).
  const serverNow = st.serverTime + (clock - st.localAt);
  const age = m?.latest ? serverNow - m.latest.received_at_ms : null;

  let status: Status = { cls: 'ok', text: 'En vivo' };
  if (!st.serviceOk) status = { cls: 'down', text: 'Servicio sin respuesta' };
  else if (m?.status === 'disconnected')
    status = { cls: 'down', text: 'Desconectado', detail: age !== null ? `hace ${fmtAge(age)}` : undefined };
  else if (!m || m.status === 'connecting' || !st.ready) status = { cls: 'wait', text: 'Conectando…' };

  const badges: string[] = [];
  if (m?.source.kind === 'mock') badges.push('Simulado');
  if (m && agentOutdated(m, st.serverBuild)) badges.push('Agente desactualizado');

  const serverMode = sample?.containers != null;
  const routerMode = sample?.router != null;

  // Deslizar a izquierda/derecha cambia de equipo. El táctil llega como un
  // ratón absoluto (un solo dedo), así que se usan eventos de puntero.
  const swipe = useRef<{ x: number; y: number; t: number } | null>(null);
  const onPointerDown = (e: PointerEvent) => {
    swipe.current = { x: e.clientX, y: e.clientY, t: Date.now() };
  };
  const onPointerUp = (e: PointerEvent) => {
    const s0 = swipe.current;
    swipe.current = null;
    if (!s0 || openDetail) return;
    const dx = e.clientX - s0.x;
    const dy = e.clientY - s0.y;
    if (Math.abs(dx) >= SWIPE_PX && Math.abs(dy) < 70 && Date.now() - s0.t < 1000) {
      setDetail(null);
      if (dx < 0) next();
      else prev();
    }
  };

  const onSelect = (id: number) => {
    setDetail(null);
    select(id);
  };
  const onAlert = (a: Alert) => {
    select(a.machineId);
    setDetail(a.container ? { kind: 'container', machine: a.machineId, name: a.container } : null);
  };

  let body;
  if (openDetail && m && openDetail.kind === 'container') {
    body = (
      <ContainerDetail
        machineId={m.id}
        name={openDetail.name}
        container={sample?.containers?.find((c) => c.name === openDetail.name)}
        now={st.serverTime}
        intervalMs={m.intervalMs}
        seconds={windowSec}
        onSeconds={setWindowSec}
        onClose={() => setDetail(null)}
      />
    );
  } else if (openDetail && m) {
    body = <CameraView machineId={m.id} camera={openDetail.name} frigate={sample?.frigate} onClose={() => setDetail(null)} />;
  } else if (!sample || !m) {
    body = (
      <p class="waiting">
        {!st.serviceOk
          ? 'El servicio de la Pi no responde. Se reconecta solo.'
          : m && m.status === 'disconnected'
            ? `${machineName(m)} no responde${m.lastError ? `: ${m.lastError}` : ''}.`
            : m
              ? `Esperando la primera lectura de ${machineName(m)}…`
            : 'Esperando datos…'}
      </p>
    );
  } else if (routerMode) {
    body = <RouterPane key={m.id} sample={sample} />;
  } else if (serverMode) {
    body = (
      <ServerPane
        sample={sample}
        onContainer={(name) => setDetail({ kind: 'container', machine: m.id, name })}
        onCamera={(name) => setDetail({ kind: 'camera', machine: m.id, name })}
      />
    );
  } else {
    body = (
      <PcPane
        sample={sample}
        chart={
          <UsageChart points={m.history} now={st.serverTime} seconds={windowSec} intervalMs={m.intervalMs} onSeconds={setWindowSec} />
        }
      />
    );
  }

  return (
    <main class="dash" onPointerDown={onPointerDown} onPointerUp={onPointerUp}>
      <Tower
        serviceOk={st.serviceOk}
        standings={order}
        selectedId={m?.id ?? null}
        clock={clock}
        onSelect={onSelect}
        onAlert={onAlert}
        onScreenOff={() => {
          fetch('/api/screen/off', { method: 'POST' }).catch(() => {});
        }}
      />
      <section class={`pane${stale ? ' stale' : ''}`}>
        {m && <PaneHeader id={m.id} name={machineName(m)} sample={sample} status={status} badges={badges} />}
        {sample && !openDetail && <Sectors items={routerMode ? routerSectors(sample) : serverMode ? serverSectors(sample) : pcSectors(sample)} />}
        {body}
      </section>
    </main>
  );
}
