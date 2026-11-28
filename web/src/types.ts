// Espejo de crates/protocol (formato común, schema 1) y de la API del servidor.

export type Os = 'windows' | 'macos' | 'linux' | 'other';
export type GpuVendor = 'nvidia' | 'amd' | 'intel' | 'apple' | 'unknown';

export interface MemUsage {
  used_bytes: number | null;
  total_bytes: number | null;
}

export interface Sample {
  schema: number;
  host: { name: string; os: Os; os_version: string | null; agent: string | null };
  captured_at_ms: number;
  cpu: { name: string | null; usage_pct: number | null; temp_c: number | null; power_w: number | null };
  gpus: Array<{
    name: string | null;
    vendor: GpuVendor;
    usage_pct: number | null;
    temp_c: number | null;
    power_w: number | null;
    vram: MemUsage | null;
  }>;
  memory: { used_bytes: number | null; total_bytes: number | null; unified: boolean };
  /** Tráfico del host en las interfaces físicas, sin loopback ni túneles. */
  network?: { rx_bytes_per_s: number | null; tx_bytes_per_s: number | null } | null;
  router?: { wan_up: boolean | null; clients: RouterClient[] | null } | null;
  sources?: Record<string, string>;
  /** Disco del sistema. */
  disk?: MemUsage | null;
  /** Presente sólo si el agente consulta Docker: activa la vista de servidor. */
  containers?: Container[] | null;
  frigate?: FrigateStats | null;
}

export interface RouterClient {
  id: string;
  name: string;
  ip: string | null;
  rx_bytes_per_s: number | null;
  tx_bytes_per_s: number | null;
}

export type ContainerState = 'running' | 'restarting' | 'paused' | 'created' | 'exited' | 'dead' | 'removing' | 'other';

export interface Container {
  name: string;
  state: ContainerState;
  health: 'healthy' | 'unhealthy' | 'starting' | null;
  uptime_s: number | null;
  exit_code: number | null;
  /** % de un núcleo, como `docker stats`. */
  cpu_pct: number | null;
  mem_bytes: number | null;
  net_rx_bytes_per_s: number | null;
  net_tx_bytes_per_s: number | null;
}

export interface FrigateStats {
  cameras: Array<{ name: string; camera_fps: number | null; detection_fps: number | null; skipped_fps: number | null }>;
  detectors: Array<{ name: string; inference_ms: number | null }>;
  gpu_pct: number | null;
  recordings: MemUsage | null;
}

export type LinkStatus = 'connecting' | 'connected' | 'disconnected';

export interface HistoryPoint {
  t_ms: number;
  cpu: number | null;
  gpu: number | null;
}

export interface Latest {
  sample: Sample;
  received_at_ms: number;
}

/** Estado de un equipo. `id` es su posición en la configuración. */
export interface Snapshot {
  id: number;
  status: LinkStatus;
  server_time_ms: number;
  latest: Latest | null;
  last_error: string | null;
  history: HistoryPoint[];
  source: { kind: string; label: string };
  interval_ms: number;
  stale_after_ms: number;
  history_seconds: number;
}

export interface Update {
  id: number;
  status: LinkStatus;
  server_time_ms: number;
  latest: Latest | null;
  last_error: string | null;
  point: HistoryPoint;
}

/** `GET /api/state` y primer evento SSE: todos los equipos. */
export interface HubSnapshot {
  /** Compilación (commit) del servidor; `dev` si no se compiló con build-release. */
  build?: string;
  server_time_ms: number;
  /** Pasar al siguiente equipo cada N s; 0 = sólo al tocar. */
  rotate_seconds: number;
  sources: Snapshot[];
}
