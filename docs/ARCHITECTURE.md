# Arquitectura de hwdash

Referencia rápida de cómo encajan las piezas. El *porqué* de cada decisión
está en la [guía técnica](guide.md) (secciones 1, 2 y 6) y las reglas para
trabajar en el código, en [AGENTS.md](../AGENTS.md). Si cambias la
arquitectura, actualiza estos diagramas en el mismo cambio.

## 1. Despliegue: equipos, servicios y puertos

Modelo *pull*: la Orange Pi pregunta a cada agente una vez por segundo. Los
agentes no conocen a la Pi ni guardan estado entre peticiones (sólo la
última muestra en caché).

```mermaid
flowchart LR
  subgraph PC["PC Windows 11"]
    direction TB
    WA["hwdash-agent.exe<br/>servicio LocalSystem<br/>:9123"]
    WS["hwdash-sensors.exe<br/>C# + LibreHardwareMonitorLib"]
    PAWN[("driver PawnIO")]
    NVML[("NVML · driver NVIDIA")]
    WA -- "stdin/stdout<br/>una línea JSON por lectura" --> WS
    WS --> PAWN
    WA --> NVML
  end

  subgraph BEE["Servidor Linux · Ubuntu"]
    direction TB
    LA["hwdash-agent<br/>systemd, usuario hwdash-agent<br/>:9123"]
    SYS[("sysfs: hwmon, RAPL, amdgpu<br/>cgroups v2, /proc/pid/net")]
    PROXY["hwdash-socket-proxy<br/>127.0.0.1:2375<br/>sólo GET /containers/json"]
    DOCK[("dockerd<br/>/var/run/docker.sock")]
    FRI["Frigate<br/>API interna :5000"]
    LA --> SYS
    LA -- "lista de contenedores" --> PROXY
    PROXY --> DOCK
    LA -- "/api/stats, latest.jpg" --> FRI
  end

  subgraph MAC["Mac · macOS"]
    direction TB
    MA["hwdash-agent<br/>LaunchDaemon root<br/>:9123"]
    PM["powermetrics<br/>proceso hijo"]
    HID[("sensores HID, IOAccelerator")]
    MA --> PM
    MA --> HID
  end

  subgraph RPI["Raspberry Pi 5 · Debian 13 ARM64"]
    direction TB
    RA["hwdash-agent<br/>systemd, usuario hwdash-agent<br/>:9123"]
    RTHERM[("sysfs: cpu_thermal / cpu-thermal")]
    RPMIC["vcgencmd pmic_read_adc<br/>VDD_CORE: A × V<br/>timeout 300 ms"]
    RPROXY["hwdash-socket-proxy<br/>127.0.0.1:2375<br/>sólo GET /containers/json"]
    RDOCK[("dockerd<br/>contenedores del usuario")]
    RA -- "lista de contenedores" --> RPROXY
    RA --> RTHERM
    RA --> RPMIC
    RPROXY --> RDOCK
  end

  subgraph VPS["VPS · Ubuntu 24.04 x86_64"]
    direction TB
    VA["hwdash-agent<br/>systemd, usuario hwdash-agent<br/>100.64.0.10:9123 por Tailscale"]
    VPROXY["hwdash-socket-proxy<br/>127.0.0.1:2375<br/>sólo GET /containers/json"]
    VDOCK[("dockerd<br/>aplicaciones")]
    VA --> VPROXY --> VDOCK
  end

  ROUTER["GL.iNet GL-MT5000 · OpenWrt<br/>192.168.1.1 · ruta a Tailscale"]
  ROUTER_AGENT["hwdash-agent ARM64 musl estático<br/>procd, root, 192.168.1.1:9123"]
  CLIENTS["ubus · sólo list/status<br/>clientes GL.iNet y enlace WAN"]
  ROUTER_AGENT --> CLIENTS

  subgraph PI["Orange Pi Zero 3"]
    direction TB
    SRV["hwdash-server<br/>systemd DynamicUser<br/>127.0.0.1:8080"]
    KIOSK["Chromium --kiosk<br/>sobre Cage en tty1"]
    PANEL[/"panel HDMI 1024×600<br/>táctil USB de un dedo"/]
    KIOSK -- "SSE /api/stream<br/>/api/sources/…" --> SRV
    KIOSK --> PANEL
  end

  SRV -- "GET /v1/sample<br/>Bearer token, timeout 800 ms" --> WA
  SRV -- "GET /v1/sample" --> LA
  SRV -- "GET /v1/sample" --> MA
  SRV -- "GET /v1/sample" --> RA
  SRV -- "GET /v1/sample" --> ROUTER
  SRV -- "GET /v1/sample" --> ROUTER_AGENT
  ROUTER -- "GET /v1/sample por Tailscale" --> VA
  SRV -- "GET /v1/frigate/cámara/latest.jpg" --> LA
```

- **Tokens:** cada agente tiene el suyo, legible sólo por root o el
  servicio. En la Pi están en `/etc/hwdash/server.env` (0600) y el TOML los
  referencia con `token_env`.
- **Raspberry Pi:** agente ARM64 opcional con sensores y monitoreo de contenedores Docker.
- **Red:** los agentes escuchan en `0.0.0.0:9123`, con el firewall limitado
  a la LAN o Tailscale. En el VPS, UFW bloquea explícitamente 9123/tcp en
  la interfaz pública `ens3` (IPv4 e IPv6); el acceso privado entra por
  `tailscale0`. La Orange Pi alcanza Tailscale a través del router, sin
  cliente propio. `hwdash-server` y el proxy de Docker escuchan sólo en
  `127.0.0.1`.

## 2. Código: crates y frontend

```mermaid
flowchart TB
  PROTO["crates/protocol<br/>Sample schema 1 · sanitize()"]

  subgraph AGENT["crates/agent"]
    direction TB
    MAIN_A["main.rs<br/>axum: /v1/sample, /v1/frigate/…, /healthz<br/>bucle de muestreo, token"]
    SAMPLER["sampler.rs<br/>sysinfo + fusión de fuentes + disco"]
    NV["nvml.rs<br/>Windows y Linux"]
    LHM["lhm.rs + helper.rs<br/>Windows"]
    WSVC["winsvc.rs<br/>servicio de Windows"]
    SYSFS["sysfs.rs<br/>Linux"]
    MACOS["macos.rs<br/>macOS"]
    NET["network.rs<br/>sysinfo: contadores de interfaces físicas<br/>delta de bytes / tiempo monotónico"]
    ROUTER_STATS["router.rs<br/>ubus GL.iNet, tasas por cliente y WAN<br/>timeout 300 ms por consulta"]
    DOCKER["docker.rs<br/>proxy de Docker, cgroups, Frigate"]
    MAIN_A --> SAMPLER
    MAIN_A --> WSVC
    MAIN_A --> DOCKER
    SAMPLER --> NV & LHM & SYSFS & MACOS & DOCKER
    SAMPLER --> NET
    SAMPLER --> ROUTER_STATS
  end

  subgraph SERVER["crates/server"]
    direction TB
    MAIN_S["main.rs<br/>axum: /api/state, /api/stream SSE,<br/>/api/sources/id/…, estáticos"]
    CONFIG["config.rs<br/>TOML, sources, token_env"]
    SOURCE["source.rs<br/>AgentSource HTTP · MockSource<br/>CameraFetcher"]
    COLL["collector.rs<br/>Hub con un Collector por equipo<br/>estado, historial de 15 min"]
    MAIN_S --> CONFIG
    MAIN_S --> COLL
    COLL --> SOURCE
  end

  subgraph WEB["web/ (Preact)"]
    direction TB
    APP["app.tsx<br/>topbar, navegación táctil, detalle"]
    STREAM["useStream.ts<br/>EventSource, selección, ventana"]
    VIEWS["components/<br/>ProcCard, MemTile, UsageChart: vista PC<br/>ServerView: vista servidor<br/>Details, LineChart, WindowPicker"]
    APP --> STREAM
    APP --> VIEWS
  end

  SENSORS["sensors/<br/>hwdash-sensors.exe, C# .NET 10"]

  PROTO --> SAMPLER
  PROTO --> SOURCE
  LHM -. "proceso hijo" .-> SENSORS
  STREAM -. "HTTP/SSE, mismo origen" .-> MAIN_S
  SOURCE -. "HTTP + Bearer" .-> MAIN_A
```

`crates/agent` genera `hwdash-agent`, `crates/server` genera `hwdash-server`, y
`web/` se compila a `web/dist`, que sirve `hwdash-server`. `web/src/types.ts` es el espejo en TypeScript de `crates/protocol` y de la API
del servidor. Si cambia uno, cambia el otro.

## 3. Flujo de una muestra

```mermaid
sequenceDiagram
  autonumber
  participant S as Sensores del equipo
  participant A as hwdash-agent
  participant C as Collector (Pi)
  participant H as Hub + SSE (Pi)
  participant K as Chromium (kiosco)

  loop cada 1 s, en el agente
    A->>S: leer (hilo bloqueante, timeout 500 ms)
    S-->>A: valores o null
    A->>A: sanitize() y guardar en caché
  end
  K->>H: GET /api/stream
  H-->>K: event snapshot (todos los equipos + historial)
  loop cada 1 s por equipo, sin solapes
    C->>A: GET /v1/sample (Bearer, timeout 800 ms)
    alt responde
      A-->>C: Sample (o 503 si la caché tiene más de 5 s)
      C->>C: estado connected, punto de historial
    else timeout o error
      C->>C: punto null (hueco), tras 3 s disconnected
    end
    C->>H: Update {id, status, latest, point}
    H-->>K: event update
  end
  Note over K: tocar un contenedor:<br/>GET /api/sources/id/containers/nombre<br/>tocar una cámara:<br/>GET /api/sources/id/frigate/cámara/latest.jpg<br/>(la Pi la pide al agente con el token)
```

## 4. Estados de un equipo en la pantalla

```mermaid
stateDiagram-v2
  [*] --> connecting: arranca hwdash-server
  connecting --> connected: primera muestra válida
  connecting --> disconnected: sin datos durante stale_after_ms
  connected --> connected: muestra válida
  connected --> disconnected: fallos durante stale_after_ms (3 s)
  disconnected --> connected: vuelve a responder (sin intervención)
  note right of disconnected
    se conserva la última lectura, atenuada
    «Equipo desconectado · hace N s»
    hueco sombreado en el gráfico
  end note
```

## 5. Compilación y despliegue

```mermaid
flowchart LR
  DEV["Host de compilación<br/>repositorio e inventario local"]
  UPD["scripts/update-agents.sh<br/>(un comando)"]
  VERIFY["scripts/verify.sh<br/>tests, clippy, build web"]
  BUILD["scripts/build-release.sh --sign<br/>selección de plataformas"]
  DOCKER_RS["Docker rust:1-bullseye<br/>glibc 2.31 · arm64, x86_64, Windows gnu"]
  DOTNET["Docker .NET 10 SDK<br/>hwdash-sensors.exe"]
  NATIVE["cargo build en el Mac<br/>agente macOS"]
  SIGN["sign-package.sh<br/>manifiesto SHA256 + ssh-keygen -Y sign"]
  KEY[("~/.config/hwdash/release_key<br/>clave privada, fuera del repositorio")]
  DIST[("dist/<br/>pi · windows · linux-x86_64 · linux-arm64 · macos · openwrt-arm64")]

  DEV --> UPD --> VERIFY --> BUILD
  DEV -- "compilación sin despliegue" --> BUILD
  BUILD --> DOCKER_RS & DOTNET & NATIVE --> SIGN
  KEY -.-> SIGN
  SIGN --> DIST

  subgraph HOST["Cada equipo Linux, macOS y la Pi"]
    direction TB
    STAGE["~/hwdash-agent-install<br/>o ~/hwdash-install"]
    HUP["sudo -n hwdash-update<br/>regla de sudoers con argumento fijo"]
    CHECK{"firma de release_signers<br/>y SHA256 correctos"}
    INST["instalador del paquete<br/>con verificación final"]
    BACK["restaura el binario anterior"]
    STAGE --> HUP --> CHECK
    CHECK -- "sí" --> INST
    CHECK -- "no" --> REJ["rechazado"]
    INST -- "falla" --> BACK
  end

  DIST -- "tar por SSH, en paralelo" --> STAGE
  DIST -- "deploy-windows.sh (SSH de administrador)" --> PC["PC Windows<br/>install-agent.ps1 con vuelta atrás"]
  DIST --> OW["deploy-openwrt.sh<br/>firma y SHA256 verificados en el Mac"]
  OW -- "SSH de root" --> OP["OpenWrt<br/>SHA256 + install-agent.sh<br/>servicio procd, vuelta atrás del binario"]
```

El diagrama muestra una instalación de ejemplo; las direcciones no pertenecen
a un despliegue público. El inventario real está en `deploy/hosts.local.conf`.
El build permite `--platforms` y `--no-sign`; la firma se exige al actualizar
por `hwdash-update`. Consulta [releases](releases.md).

- **Instaladores idempotentes:** al repetirlos se actualiza el binario y se
  conservan el token y las opciones (puerto, Docker, Frigate).
- **Configuración inicial:** la primera instalación de cada equipo es manual
  y con `sudo`. Es la que crea `hwdash-update` y la regla de sudoers.
