# AGENTS.md — trabajar en hwdash con agentes

Guía para agentes de código (Claude Code, Codex…) en este repositorio. El
README explica el *qué* y el *porqué* (comparación de fuentes, decisiones,
resultados de verificación); este fichero explica *cómo* trabajar sin romper
nada. Si algo de aquí contradice al código, manda el código: corrígelo aquí.

## CodeGraph (opcional para colaboradores)

Si CodeGraph está instalado, úsalo antes de búsquedas directas para entender,
localizar o medir el impacto de un cambio de código. No es necesario para
compilar, probar ni contribuir:

- MCP: `codegraph_explore` con `projectPath` = raíz del checkout o worktree.
- Shell: `codegraph explore "<símbolos o pregunta>"` desde esa raíz.
- Si falta `.codegraph/`, ejecuta `codegraph init -y`: está autorizado también
  en los worktrees nuevos de este proyecto.
- Después de editar código, ejecuta `codegraph sync -q`. El hook de Claude lo
  hace tras sus herramientas de edición; para cambios mediante shell, sincroniza
  explícitamente. Los hooks de Git sincronizan después de merge, pull y rebase.
- Para activar los hooks en cada clon: `git config core.hooksPath .githooks`.
- Usa búsqueda y lectura directas para Markdown, configuración, fixtures y
  lenguajes o archivos que no cubra el índice.

`orca.yaml` inicializa el índice al crear un worktree. La base de datos es local
y no se versiona; no copies `.codegraph/` entre checkouts.

## Skills del proyecto

Las skills compartidas están en `.agents/skills/`:

- `hwdash-verification`: checks locales y validación visual con mocks.
- `hwdash-diagnostics`: diagnóstico de solo lectura en la Pi y Windows.
- `webapp-testing` (Anthropic): automatización visual con Playwright.
- `impeccable` (Paul Bakaus, Apache-2.0; en `.claude/skills/impeccable`,
  enlazada en `.agents/skills/`): **la skill de diseño de la pantalla**. Úsala
  para cualquier cambio visual (`critique`, `polish`, `layout`…). Su CLI se
  ejecuta con `DO_NOT_TRACK=1` y no tiene hooks instalados: tras editar la UI,
  pasa `impeccable detect --json web/src`.
- `frontend-design` (Anthropic): apoyo general; ante conflicto manda
  `impeccable` y `DESIGN.md`.

Codex descubre `.agents/skills/`. En otros agentes, lee el `SKILL.md` pertinente
desde esa ruta si no lo descubren automáticamente. Usa `ship`, ya instalada a
nivel de usuario, cuando se invoque el flujo de planificación y revisión.

## Qué es

Diagramas de la arquitectura (Mermaid): [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).
Si cambias equipos, puertos, crates o el flujo de datos, actualízalos en el
mismo cambio y valida que Mermaid los dibuja.


Dashboard de rendimiento a pantalla completa (1024 × 600) en una Orange Pi
Zero 3. Modelo *pull*: el servidor de la Pi consulta cada segundo a un agente
que corre en el equipo monitorizado.

```
equipo (Windows/macOS/Linux)            Orange Pi Zero 3 (Armbian trixie)
hwdash-agent :9123  ── GET /v1/sample ──▶ hwdash-server 127.0.0.1:8080 ──SSE──▶ Chromium (Cage, kiosco)
  └─ hwdash-sensors.exe (solo Windows,      sirve web/dist + /api/{state,stream,health}
     C# + LibreHardwareMonitorLib)
```

## Mapa del repositorio

| Ruta | Contenido |
|---|---|
| `crates/protocol` | Formato común `Sample` (`schema = 1`) y `sanitize()`. Lo comparten agente y servidor. |
| `crates/agent` | Agente: `sampler.rs` (sysinfo + fusión), `nvml.rs` (NVIDIA), `lhm.rs` (árbol de sensores de LHM y su interpretación), `helper.rs` (proceso hijo `hwdash-sensors`), `winsvc.rs` (servicio de Windows), `sysfs.rs` (Linux: hwmon, RAPL, amdgpu), `macos.rs` (sensores HID, IOAccelerator, powermetrics), `docker.rs` (contenedores por el proxy de sólo lectura + cgroups, Frigate). |
| `crates/server` | Servidor de la Pi: `config.rs` (TOML, `[[sources]]`), `source.rs` (agente HTTP y simulador), `collector.rs` (un `Collector` por equipo dentro de un `Hub`: bucle, estados, historial), `main.rs` (axum, SSE, estáticos). |
| `web/` | Preact + TypeScript + Vite. `useStream.ts` (EventSource + watchdog), `components/` (`ServerView.tsx`: vista de servidor cuando la muestra trae `containers`), `styles.css`. |
| `sensors/` | Helper C# .NET 10 (`hwdash-sensors.exe`), protocolo de líneas por stdin/stdout. |
| `deploy/pi` | Units de systemd, PAM, `kiosk-session`, `install.sh`, configs por defecto. |
| `deploy/windows` | Instalador PowerShell (`install-agent.ps1`, `install.cmd`, `uninstall-agent.ps1`). |
| `deploy/linux` | Agente Linux: `install-agent.sh` (`--docker`, `--frigate`), unit, `agent-prestart` (permiso RAPL) y `docker-socket-proxy.compose.yaml`. |
| `deploy/macos` | Agente macOS: `install-agent.sh` (genera el LaunchDaemon y la regla del firewall). |
| `scripts/` | `build-release.sh` (todo en Docker → `dist/`), `deploy-windows.sh <host>`. |

## Comandos

```sh
# Rust (raíz del workspace)
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy -p hwdash-agent --target x86_64-pc-windows-msvc   # código cfg(windows)
cargo clippy -p hwdash-agent --target x86_64-unknown-linux-gnu --all-targets  # cfg(linux)

# Frontend
cd web && npm ci && npm run build        # build = tsc --noEmit + vite build
npm run dev                              # proxy de /api a 127.0.0.1:8080

# Todo junto en modo simulado, sin otro equipo
cargo run -p hwdash-server -- --mock cycle --static-dir web/dist
#   escenarios: full | partial | unified | flaky | cycle

# Artefactos de despliegue (Docker): dist/pi, dist/windows, zip, linux-arm64
./scripts/build-release.sh
```

Antes de dar un cambio por terminado: `./scripts/verify.sh` (tests, clippy y
`npm run build`); si tocas `crates/agent`, añade `--windows --linux`, porque
en el Mac no se compilan las ramas `cfg(windows)` ni `cfg(linux)`.

## Reglas del proyecto

- **Idioma:** la interfaz, los logs, los comentarios y el README están en
  español. Mantén ese idioma y el tono de lo que ya hay.
- **Formato común (`crates/protocol`):** los campos llevan la unidad en el
  nombre (`_pct`, `_c`, `_w`, `_bytes`). Un dato que no se puede leer es
  `null` (`None`), nunca `0`: el frontend pinta «—». Si un sensor devuelve 0
  cuando no tiene acceso (LHM sin PawnIO), fíltralo a `None` como hace
  `lhm::interpret`. Un cambio incompatible exige subir `SCHEMA_VERSION` y
  tocar agente, servidor y `web/src/types.ts` a la vez.
- **Sin solapes ni bloqueos:** el colector usa `MissedTickBehavior::Delay` y
  `tokio::time::timeout`. Cualquier E/S nueva en el camino de muestreo debe
  tener timeout. Usa tiempos monotónicos: la Pi no tiene reloj con batería.
- **Sistema visual:** `DESIGN.md` (mapa de tokens y reglas; el detalle de
  cada sección está en `.impeccable/design-full.md`) y el contrato de
  dirección «Torre de cronometraje» en `.impeccable/surfaces/` mandan sobre
  cualquier gusto propio. Nada de tarjetas flotantes, sombras, brillos,
  degradados ni glifos Unicode como iconos (iconos en SVG, en
  `web/src/components/Icons.tsx`). El estado nunca va sólo por color, y
  «desconectado» es neutro, no rojo. Los umbrales de aviso viven sólo en
  `web/src/attention.ts`.
- **Pantalla 1024 × 600 sin scroll:** valida cualquier cambio visual con
  valores extremos (100 %, 300 W, «—», memoria unificada, desconectado) y
  recuerda que la Pi usa **DejaVu Sans**, más ancha que las fuentes del Mac.
  Lo que cabe en el navegador del Mac puede no caber en la placa.
- **PowerShell:** los `.ps1` van en **UTF-8 con BOM y CRLF**
  (`.editorconfig`). Windows PowerShell 5.1 lee los ficheros sin BOM como
  ANSI y falla al parsear los acentos. `build-release.sh` y
  `deploy-windows.sh` lo comprueban; no quites esa comprobación.
- **Binarios de la Pi:** se compilan en `rust:1-bullseye` (glibc 2.31) para
  que funcionen tanto en Debian 11 como en 12/13. No subas la imagen base sin
  motivo.
- **Seguridad:** el servidor escucha en `127.0.0.1` por defecto. El agente
  exige token Bearer, y el token vive en ficheros con permisos restringidos
  (`/etc/hwdash/server.env` 0600, `C:\ProgramData\hwdash\agent.token` con ACL
  solo de SYSTEM/Administradores). **Nunca imprimas, registres ni hagas commit
  de un token**: pásalo de máquina a máquina por tubería sin mostrarlo.
- **Docker:** el agente nunca accede al socket de Docker ni se añade al
  grupo `docker` (equivale a root). Sólo usa el proxy, y no amplíes su
  `-allowGET`: `inspect` expone las variables de entorno con contraseñas.
  No imprimas líneas de comandos de contenedores (`ps`, `docker inspect`):
  pueden llevar credenciales, como las URL RTSP de Frigate.
- **Licencias:** LibreHardwareMonitorLib es MPL‑2.0 y PawnIO, GPL‑2.0. No
  copies su código fuente al repositorio; se usan como dependencia o
  instalador.
- `dist/`, `target/`, `web/dist/`, `web/node_modules/` y `sensors/bin|obj/`
  no se versionan.

## Instalaciones locales

Los equipos y destinos SSH de cada instalación viven en
`deploy/hosts.local.conf` (ignorado por Git); usa `deploy/hosts.example.conf`
como plantilla. Las notas operativas privadas pueden guardarse en `.local/`.
No presupongas hosts, usuarios, topología de red ni permisos de administración.
Pide el destino si no está definido en la configuración local.

**Diagnóstico en la Pi:**

```sh
systemctl status hwdash-server hwdash-kiosk
journalctl -u hwdash-server -u hwdash-kiosk -b
curl -s 127.0.0.1:8080/api/state | head -c 400
# Captura de la pantalla real (grim está instalado):
sudo -u hwdash-kiosk XDG_RUNTIME_DIR=/run/user/$(id -u hwdash-kiosk) WAYLAND_DISPLAY=wayland-0 grim /tmp/shot.png
# Datos simulados temporales (se pierden al reiniciar, en /run):
sudo mkdir -p /run/systemd/system/hwdash-server.service.d
printf '[Service]\nEnvironment=HWDASH_MOCK=full\n' | sudo tee /run/systemd/system/hwdash-server.service.d/mock.conf
sudo systemctl daemon-reload && sudo systemctl restart hwdash-server
```

**Desplegar cambios (todos los equipos, un comando):**

```sh
./scripts/update-agents.sh            # verify + build + firma + actualiza deploy/hosts.local.conf
./scripts/update-agents.sh --no-build --only pi,minipc
```

- Linux, macOS y la Pi: el script copia el paquete firmado a la carpeta de
  staging y ejecuta `sudo -n /usr/local/lib/hwdash/hwdash-update <staging>`.
  Sin contraseña gracias a la regla de sudoers que crea el instalador la
  primera vez. Windows usa `deploy-windows.sh`.
- **Firma:** la clave privada está en `~/.config/hwdash/release_key`, en el
  Mac del usuario. **Nunca** la copies, la imprimas ni la subas. La pública
  está en `deploy/release_signers`.
- **Si un equipo dice que sudo pide contraseña,** falta su configuración
  inicial: el usuario ejecuta una vez el instalador con `sudo` (el script
  imprime el comando exacto).
- **Equipo nuevo:** instalarlo a mano una vez (`install-agent.sh` /
  `deploy/install.sh` con sudo), añadirlo a `deploy/hosts.local.conf` y a la Pi (un
  bloque `[[sources]]` con `token_env` en `server.toml` y la variable en
  `server.env`).
- **No debilites `hwdash-update`:** la copia a un directorio de root, la
  verificación de la firma y de los SHA256, el rechazo de enlaces simbólicos y
  la regla de sudoers con argumento fijo son lo que impide que la cuenta del
  usuario se convierta en root sin contraseña.

Problemas ya resueltos en la Pi, que no hay que volver a introducir: cursor
visible por el táctil (tema Xcursor transparente, porque Cage 0.2 carga el tema
`default` de `XCURSOR_PATH`), traductor de Chromium (política gestionada) y
restos de píxeles con el renderizador GLES de Cage (`WLR_RENDERER=pixman` en
`kiosk.env`).

## Qué pedir antes de hacer

Confirma con el usuario antes de cualquier acción que cambie el sistema de
una máquina real o sea difícil de deshacer: instalar drivers (PawnIO),
servicios o reglas de firewall en el PC, reinstalar o reflashear la Pi,
`apt` en la Pi, reiniciar equipos o detener el agente. Leer estado, logs y
capturas no necesita permiso. Haz commit o push solo cuando se pida.

## Al terminar un cambio

- Di qué verificaste y dónde: tests, captura en Playwright a 1024 × 600, o
  pantalla real de la Pi. Lo no probado en hardware se marca como tal.
- Si cambian resultados medidos o el procedimiento, actualiza la sección 8
  de `docs/guide.md` («Verificación»).

## Harness

Valores para `ship` (plan → implementar → revisar → integrar con Orca), para este proyecto. Se aplican cuando se invoca ese flujo:

- planner: `claude` · `claude-opus-5-5` · `high`.
- implementer: `codex` · `gpt-6.1-terra` · `medium`.
- reviewer: `codex` · `gpt-6.1-sol` · `medium`.

El reviewer debe diferir del implementer en agente o modelo. Con `--impl claude`,
el implementer usa `claude` · `claude-opus-5-5` · `high`; el reviewer no cambia.

- Planes: `docs/plans/<slug>.md`.
- Rondas máximas de review → fix: 2.
- Worktree: `new-child` llamado `ship-<slug>`, creado por el planner.
  Plan, implementación y correcciones se guardan en commits de esa rama cuando
  el usuario haya autorizado los commits como parte de la invocación del flujo.
- Checks: `./scripts/verify.sh`; agrega `--windows` si cambia `crates/agent`.
  Para cambios visuales, sigue `hwdash-verification` además de estos checks.
- Un fallo de sandbox o una dependencia ausente es un check pendiente, nunca
  una verificación aprobada. Solicita la escalación necesaria para reintentar.
- Integración: aprobación del usuario y `--ff-only` del HEAD revisado. Si la base
  cambia, rebase y nueva verificación en el worktree antes de integrar.
- Un plan aprobado para código no autoriza despliegues, reinicios ni cambios
  del sistema en el PC o la Pi. Aplica «Qué pedir antes de hacer».
