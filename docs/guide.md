# hwdash — dashboard de rendimiento en una Orange Pi

> Guía técnica y registro histórico. Los nombres de host, usuarios y direcciones
> se sustituyeron por ejemplos; no representan una instalación pública.
> Para empezar, consulta el [README](../README.md). Para compilar y firmar
> paquetes, consulta [releases](releases.md), que describe el flujo actual.

Dashboard a pantalla completa (1024 × 600) que muestra en tiempo real la CPU,
la GPU, la RAM y la VRAM de un equipo Windows, macOS o Linux de la red local.
Corre en una Orange Pi Zero 3 con Armbian Minimal, Cage y Chromium en modo
kiosco, sin entorno de escritorio.

Arquitectura completa, con diagramas Mermaid (equipos y puertos, crates,
flujo de una muestra, estados y despliegue): **[ARCHITECTURE.md](ARCHITECTURE.md)**.

```
 Equipos monitorizados (LAN)                   Orange Pi Zero 3
┌──────────────────────────────┐              ┌────────────────────────────────────────┐
│ hwdash-agent  :9123          │  GET 1/s     │ hwdash-server  127.0.0.1:8080          │
│  Windows · Linux · macOS     │◄─────────────┤  ├ un colector por equipo (timeout     │
│  CPU, GPU, RAM, disco,       │  JSON común  │  │   800 ms, sin peticiones solapadas)  │
│  contenedores, Frigate       │─────────────►│  ├ historial de 15 min en memoria      │
└──────────────────────────────┘   + token    │  ├ /api/stream (SSE)  /api/state …     │
                                              │  └ frontend Preact (mismo origen)      │
                                              │            ▲                           │
                                              │ Cage + Chromium --kiosk  (tty1, HDMI)  │
                                              └────────────────────────────────────────┘
```

- **`crates/protocol`**: formato común de las muestras (`schema = 1`).
- **`crates/agent`**: `hwdash-agent`, que se instala en cada equipo monitorizado.
- **`crates/server`**: `hwdash-server` (Rust + Axum), que corre en la Pi. Consulta
  al agente, guarda el historial y sirve el frontend y la API bajo el mismo origen.
- **`web/`**: frontend con Preact, TypeScript y Vite.
- **`deploy/`**: units de systemd, kiosco, PAM, instaladores del agente (Windows, Linux, macOS).

---

## 1. Fuentes de métricas: comparación

Fuentes consultadas: documentación de NVML, del kernel (amdgpu, k10temp,
powercap) y de Microsoft DirectX, el código de LibreHardwareMonitor
(`HttpServer.cs`, `MainForm.cs`) y los README de windows_exporter, macmon,
Stats y Glances, además del aviso INTEL‑SA‑00389. Lo que no se pudo confirmar
en una fuente primaria está marcado con **(sin verificar)**.

### Windows

| Opción | CPU uso / temp / W | GPU uso / temp / W | RAM | VRAM | Permisos | Sin sesión gráfica | Dependencias / licencia |
|---|---|---|---|---|---|---|---|
| **PDH / contadores de rendimiento** (`Processor`, `GPU Engine`, `GPU Adapter Memory`) + `GlobalMemoryStatusEx` | ✔ / ✘ / ✘ | ✔ (por motor, WDDM ≥ 2.0) / ✘ / ✘ | ✔ | usada ✔ | usuario | ✔ | Nativo. Es la misma fuente que el Administrador de tareas (VidSch/VidMm). |
| **D3DKMTQueryAdapterInfo** (WDDM ≥ 2.4) | — | — / ✔ / sólo como **ratio de TDP**, no W | — | — | usuario | ✔ | Nativo. Depende del driver. Lo usa windows_exporter. |
| **NVML** (`nvml.dll` del driver) | — | ✔ / ✔ / ✔ (mW) | — | ✔ | usuario | ✔ (sesión 0) | Incluido en el driver NVIDIA (propietario). Crate `nvml-wrapper` MIT/Apache, carga dinámica. |
| **AMD ADLX** | — | métricas de rendimiento **(sin verificar campo a campo)** | — | total ✔ | usuario | (sin verificar) | SDK de AMD. Requiere driver Adrenalin y Windows 10+. |
| **Intel IGCL / Level Zero Sysman** | — | (sin verificar) | — | (sin verificar) | — | — | SDK de Intel. |
| **LibreHardwareMonitor** (servidor web `/data.json`) | ✔ / ✔ / ✔ | ✔ / ✔ / ✔ (NVIDIA, AMD, Intel) | ✔ | ✔ | **administrador** + driver de kernel **PawnIO** (desde v0.9.5; antes WinRing0) | ✘: es una app WinForms que arranca al **iniciar sesión** | MPL‑2.0. Servidor web desactivado por defecto, puerto 8085, Basic auth opcional. JSON con `RawValue` numérico. |
| **HWiNFO** (memoria compartida) | ✔ / ✔ / ✔ | ✔ / ✔ / ✔ | ✔ | ✔ | administrador + driver propio | ✘ (app abierta) | Freeware propietario. El límite de la memoria compartida en la versión gratuita está **(sin verificar)** porque la web devuelve 403. |
| **windows_exporter** (colector `gpu`) | ✔ / ✘ / ✘ | ✔ (contador de tiempo) / ✔ / ratio | ✔ | ✔ | servicio | ✔ | MIT. Formato Prometheus en `:9182/metrics`. No da temperatura de CPU. |

En Windows **no hay ninguna API de usuario que entregue la temperatura y la
potencia de la CPU** (Ryzen: SMU; Intel: MSR). Hace falta un driver de kernel,
y LibreHardwareMonitor es la opción libre que lo incluye.

### macOS

| Opción | CPU uso / temp / W | GPU uso / temp / W | RAM | VRAM | Permisos | Sin sesión | Licencia |
|---|---|---|---|---|---|---|---|
| **Mach** (`host_processor_info`, `host_statistics64`) | ✔ / ✘ / ✘ | — | ✔ | — | usuario | ✔ | Nativo (lo usa `sysinfo`). |
| **IORegistry `IOAccelerator` → `PerformanceStatistics`** | — | ✔ (`Device Utilization %`) / ✘ / ✘ | — | memoria GPU en uso | usuario | ✔ | API pública de IOKit, pero claves **no documentadas (sin verificar)**. |
| **`powermetrics`** | ✘ / sólo presión térmica / ✔ (estimada) | residencia ✔ / ✘ / ✔ (estimada) | — | — | **root** | ✔ (LaunchDaemon) | Incluido en macOS. Los valores de potencia son "estimated". |
| **IOReport + sensores HID** (macmon, Stats) | ✔ / ✔ / ✔ | ✔ / ✔ / ✔ | ✔ | — | usuario | ✔ | MIT, pero usa **APIs privadas**. Según macmon, macOS 27 rompió la potencia de CPU sin un entitlement privado. |
| **Metal** `hasUnifiedMemory`, `recommendedMaxWorkingSetSize` | — | — | — | presupuesto GPU | usuario | ✔ | Público. Sirve para detectar la memoria unificada. |

### Linux

| Opción | CPU uso / temp / W | GPU uso / temp / W | RAM | VRAM | Permisos | Sin sesión | Licencia |
|---|---|---|---|---|---|---|---|
| **/proc/stat, /proc/meminfo** | ✔ / — / — | — | ✔ | — | usuario | ✔ | Kernel. |
| **hwmon** `k10temp` (Tctl/Tccd), `coretemp` | — / ✔ / — | — | — | — | usuario | ✔ | Kernel. Los docs listan hasta Zen 3; Zen 5 **(sin verificar)**. |
| **powercap RAPL** `energy_uj` | — / — / ✔ (derivada) | — | — | — | **root** desde CVE‑2020‑8694 (Platypus) | ✔ | Kernel. Soporte de AMD en powercap **(sin verificar la versión)**. |
| **amdgpu sysfs** | — | `gpu_busy_percent` / `temp1_input` (m°C) / `power1_average` o `power1_input` (µW) | — | `mem_info_vram_used/total` | usuario | ✔ | Kernel (documentado). En APUs la potencia incluye la CPU. |
| **NVML** (`libnvidia-ml.so.1`) | — | ✔ / ✔ / ✔ | — | ✔ | usuario | ✔ | Driver propietario. |
| **Intel i915/xe** | — | uso vía perf PMU (CAP_PERFMON) / hwmon xe **(sin verificar)** | — | — | — | ✔ | Kernel. |
| **Glances** (REST) / **node_exporter** / **Netdata** | ✔ / ✔ / parcial | GPU parcial (sobre todo NVIDIA) | ✔ | parcial | usuario | ✔ | LGPL‑3 / Apache‑2.0 / GPL‑3. Son agentes pesados para este fin. |

### Limitaciones por hardware

- **Apple Silicon**: no hay VRAM separada (memoria unificada). La temperatura
  sólo está disponible por APIs privadas, y la potencia es una estimación
  (`powermetrics`, root). El dashboard muestra «Unificada» en VRAM y «—» en
  las temperaturas.
- **NVIDIA**: NVML da uso, temperatura, potencia y VRAM en GeForce, en Windows
  y en Linux, sin sesión gráfica. Si una función no está soportada en un
  modelo concreto, ese campo queda en `null`.
- **AMD**: en Linux, sysfs lo da todo sin privilegios. En Windows hace falta
  ADLX o LibreHardwareMonitor. Ojo con los Ryzen con iGPU (como el 9600X):
  LHM ve dos GPU, y el agente prioriza la dedicada.
- **Intel**: las iGPU no tienen VRAM (usan memoria compartida). En Linux, el
  uso de GPU requiere perf/CAP_PERFMON.
- **CPU (temperatura y potencia)**: en Windows hace falta un driver de kernel
  (LHM/HWiNFO), en Linux root para RAPL, y en macOS APIs privadas o root.

## 2. Decisión

**Un agente propio en cada equipo, que combina en local las APIs del sistema
con una librería existente cuando no hay otra opción.** En Windows, la
temperatura y la potencia de CPU salen de LibreHardwareMonitorLib, embebida en
un helper sin ventana, más el driver PawnIO. La Pi consulta al agente
(*pull*).

Por qué:

1. **Un único contrato en la LAN.** La Pi sólo entiende el formato común. Cada
   plataforma normaliza en origen, así que añadir macOS o Linux no toca ni el
   servidor ni el frontend.
2. **Las fuentes de terceros no quedan expuestas.** LHM se usa como librería
   dentro de un proceso hijo, comunicado por stdin/stdout. No se abre ningún
   puerto extra y no hace falta su app, que además arranca sólo al iniciar
   sesión.
3. **Cada fuente cubre lo suyo.** NVML ya da lo de la GPU NVIDIA sin admin y
   sin sesión. LHM sólo añade lo que nadie más ofrece (temperatura y potencia
   de CPU) y, si falla, el helper se relanza con espera exponencial. Mientras
   tanto, la muestra llega igual con `null` en esos campos.
4. **Pull desde la Pi**: el servicio de la Pi puede escuchar sólo en
   localhost, la desconexión se detecta sola (timeout o conexión rechazada) y
   el agente no guarda estado. Con push, la Pi tendría que abrir un puerto en
   la LAN.
5. Se descartó Prometheus/windows_exporter porque no da temperatura de CPU y
   la potencia de GPU llega como ratio de TDP. Glances y Netdata son demasiado
   pesados para dar 10 números por segundo.

### Formato común (`schema = 1`)

`GET http://<equipo>:9123/v1/sample` (con `Authorization: Bearer <token>` si
se configura un token):

```json
{
  "schema": 1,
  "host": { "name": "PC-EJEMPLO", "os": "windows", "os_version": "Windows 11 Pro", "agent": "hwdash-agent/0.1.0" },
  "captured_at_ms": 1795017499877,
  "cpu":  { "name": "AMD Ryzen 5 9600X", "usage_pct": 23.4, "temp_c": 61.3, "power_w": 48.2 },
  "gpus": [{
    "name": "NVIDIA GeForce RTX 5070 Ti", "vendor": "nvidia",
    "usage_pct": 87, "temp_c": 58, "power_w": 231.5,
    "vram": { "used_bytes": 6442450944, "total_bytes": 17094934528 }
  }],
  "memory": { "used_bytes": 17179869184, "total_bytes": 34359738368, "unified": false },
  "sources": { "cpu.usage_pct": "sysinfo", "cpu.temp_c": "lhm", "gpu": "nvml", "memory": "sysinfo" }
}
```

Reglas:

- Las unidades van en el nombre del campo (`_pct`, `_c`, `_w`, `_bytes`).
- Una métrica ausente es `null`, nunca `0`, y el dashboard la muestra como «—».
- `memory.unified = true` y `gpus[].vram = null` indican memoria unificada.
- `gpus[0]` es la GPU principal. `sources` indica la procedencia de cada
  métrica, para poder diagnosticar.
- El servidor sanea los valores imposibles: NaN pasa a `null`, el uso se
  limita a 0–100 y una temperatura de 0 °C pasa a `null`.

Cualquier fuente que hable este JSON (por ejemplo, un script que adapte otra
herramienta) sirve como origen sin cambiar la Pi.

## 3. Prueba rápida en modo simulado

Requisitos: Rust estable actual y Node.js 24 LTS (la versión de CI).

```sh
cd web && npm ci && npm run build && cd ..
cargo run -p hwdash-server -- --mock cycle
# abre http://127.0.0.1:8080 con la ventana a 1024×600
```

Escenarios (`--mock <escenario>` o `[source] kind="mock"`; `server` muestra la vista de servidor con contenedores y Frigate):

| Escenario | Qué prueba |
|---|---|
| `full` | PC Windows (Ryzen + RTX): todas las métricas |
| `partial` | Sin LHM y con GPU AMD: «—» en temperatura y potencia de CPU, potencia de GPU y VRAM usada |
| `unified` | Mac con Apple Silicon: VRAM «Unificada» |
| `flaky` | El equipo deja de responder 10 s de cada 30 s (provoca el timeout real) |
| `cycle` | Rota cada 15 s: full → partial → unified → desconectado → … |

Para desarrollar el frontend con recarga en caliente, usa `npm run dev` en
`web/` (redirige `/api` a `127.0.0.1:8080`).

## 4. Equipo emisor: Windows

La instalación es automática y repetible en cualquier PC x64. No hace falta
abrir LibreHardwareMonitor ni instalar .NET.

| Componente | Qué es | Por qué |
|---|---|---|
| `hwdash-agent.exe` | Servicio Rust: uso de CPU y RAM (sysinfo), GPU NVIDIA (NVML). | Es lo que consulta la Pi. |
| `hwdash-sensors.exe` | Helper C# con **LibreHardwareMonitorLib 0.9.6** (MPL‑2.0), autocontenido (.NET 10 embebido, 38 MB). El agente lo lanza como proceso hijo y le pide una lectura por stdin/stdout. | Temperatura y potencia de CPU, y GPU AMD/Intel, sin la app de LHM ni iniciar sesión. |
| **PawnIO 2.2.0** | Driver de kernel firmado que usa LHM para leer el SMU/MSR de la CPU. | Sin él, LHM devuelve 0 en los sensores de CPU y el dashboard muestra «—». |

### 4.1 Instalar en un equipo

Genera el paquete en el host de compilación con `./scripts/build-release.sh --platforms windows`, que produce
`dist/hwdash-agent-windows.zip`. Después elige una de estas vías:

- **Manual:** copia el zip al PC, descomprímelo y haz doble clic en
  `install.cmd`, que pide permisos de administrador.
- **Por SSH desde el Mac:** el PC necesita OpenSSH Server y un usuario
  administrador.
  ```sh
  ./scripts/deploy-windows.sh pc-ejemplo            # token generado automáticamente
  ./scripts/deploy-windows.sh usuario@192.168.1.50 -Token "mi-token"
  ```

`install-agent.ps1` es idempotente (también sirve para actualizar) y hace lo
siguiente:

1. **PawnIO**: si falta o es más antiguo que 2.2.0, ejecuta
   `PawnIO_setup.exe -install -silent`.
   - Si hay un `PawnIO_setup.exe` junto al script, lo usa (instalación sin
     Internet); si no, lo descarga de GitHub.
   - En ambos casos **verifica el SHA256 fijado** (`1F519A22…3032`, el mismo
     fijado por el instalador). Si no coincide, aborta.
   - El código 3010 significa «instalado, reinicia».
2. Copia los dos `.exe` a `C:\Program Files\hwdash`.
3. **Token**: usa `-Token`, reutiliza el anterior o genera uno aleatorio. Lo
   guarda en `C:\ProgramData\hwdash\agent.token`; esa carpeta sólo la leen
   SYSTEM y Administradores. El servicio lo lee con `--token-file`, así que no
   aparece en `sc qc`.
4. Crea el servicio `hwdash-agent` (LocalSystem, automático, **sin iniciar
   sesión**) con reinicio automático en caso de fallo.
5. Crea la regla de firewall TCP 9123 **sólo para la subred local**.
6. Arranca el servicio, pide una muestra e informa qué métricas llegan.
   Indica la URL y la ubicación del token que hay que transferir de forma privada al servidor.

Opciones: `-Port`, `-Token`, `-SkipPawnIO`, `-NoFirewall`, `-InstallDir`.

Logs: `C:\ProgramData\hwdash\install.log` y `agent.log`.

Para desinstalar, usa `uninstall-agent.ps1` (`-Purge` borra también el token
y los logs). PawnIO se deja instalado porque otras herramientas pueden usarlo,
y se quita desde Configuración → Aplicaciones.

Recomendaciones:

- Reserva la IP del PC en el router.
- Deja la red de Windows como **Privada**.
- Al suspender o apagar, el dashboard muestra «Equipo desconectado». Al
  despertar, el servicio sigue corriendo y la captura se reanuda sola.

Diagnóstico: `hwdash-agent.exe --once` imprime una muestra, y
`hwdash-sensors.exe --once` el árbol de sensores de LHM. Si la app
LibreHardwareMonitor ya está instalada y abierta, puedes usarla en lugar del
helper con `--lhm-url http://127.0.0.1:8085/data.json`.

Opciones del agente (también por variables de entorno `HWDASH_*`):

- conexión: `--listen`, `--token`, `--token-file`, `--interval-ms`;
- fuentes de sensores: `--sensors-helper <ruta|off>`, `--lhm-url <url|off>`,
  `--lhm-user`, `--lhm-password`, `--no-nvml`;
- diagnóstico y logs: `--once`, `--log-file`.

### 4.2 Actualizar todos los equipos con un comando

```sh
cp deploy/hosts.example.conf deploy/hosts.local.conf
# Edita deploy/hosts.local.conf antes de desplegar.
./scripts/update-agents.sh                    # todos los de deploy/hosts.local.conf
./scripts/update-agents.sh --no-build --only minipc,macmini
```

1. **Comprueba y compila:** `verify.sh --linux --windows` y
   `build-release.sh --sign`. El build lleva el commit (`git describe`) dentro de los
   binarios y **firma** cada paquete. El manifiesto, con el SHA256 de cada
   fichero, se firma con `ssh-keygen -Y sign` (espacio de nombres
   `hwdash-release`) y la clave `~/.config/hwdash/release_key` del Mac que
   compila. La pública va en `deploy/release_signers`.
2. **Actualiza en paralelo** cada equipo de `deploy/hosts.local.conf`:
   - **Linux, macOS y Pi:** copia el paquete a `~/hwdash-agent-install` (en la
     Pi, `~/hwdash-install`) y ejecuta
     `sudo -n /usr/local/lib/hwdash/hwdash-update <esa carpeta>`.
   - **Windows:** `deploy-windows.sh`, con una sesión SSH de administrador.
3. **Resume** qué compilación ve la Pi de cada equipo. La pantalla también
   muestra «Agente desactualizado» si un agente no coincide con el servidor.

**`hwdash-update`** (`deploy/common/`, root, en `/usr/local/lib/hwdash`) es
lo único que se puede ejecutar sin contraseña:

- **Regla de sudoers:** la crea el instalador la primera vez (instalación
  manual con `sudo`), para el usuario que lo ejecutó (`--update-user`,
  `--no-auto-update`), y se valida con `visudo -c`. Sólo admite la carpeta de
  staging fija:

  ```
  usuario ALL=(root) NOPASSWD: /usr/local/lib/hwdash/hwdash-update /home/usuario/hwdash-agent-install
  ```
- **Qué hace con la carpeta,** que escribe el usuario y por eso no es de
  fiar:
  - la copia a un directorio de root antes de verificar nada;
  - exige que la firma sea de una clave de `/etc/hwdash/release_signers` y que
    cada fichero tenga su SHA256;
  - borra lo que no está listado, rechaza enlaces simbólicos y rutas raras, y
    comprueba la plataforma.
- **Vuelta atrás:** guarda el binario actual y ejecuta el instalador del
  paquete. Si éste falla, incluida su verificación final, restaura el binario
  anterior y reinicia el servicio. `install-agent.ps1` hace lo mismo en
  Windows.
- **Al actualizar** (`HWDASH_UPDATING=1`), los instaladores no tocan sudoers
  ni ejecutan `apt`.

**Primera vez en cada equipo** (crea la regla y el actualizador):

```sh
ssh -t minipc  'sudo ~/hwdash-agent-install/install-agent.sh'
ssh -t macmini 'sudo ~/hwdash-agent-install/install-agent.sh'
ssh -t orangepi@192.168.1.60 'cd ~/hwdash-install && sudo ./deploy/install.sh'
```

**La clave privada equivale a poder instalar como root en todos los equipos.**
Debe guardarse fuera del repositorio con permisos 0600. Para protegerla con contraseña:
`ssh-keygen -p -f ~/.config/hwdash/release_key`. Para rotarla: genera otra,
pon su pública en `deploy/release_signers` y publica una vez con la antigua.

## 5. Orange Pi Zero 3: arranque directo en el dashboard

1. Graba **Armbian Minimal basado en Debian**. Verificado con
   `Armbian_community_26.11.0-trunk.130_Orangepizero3_trixie_current_6.18.63_minimal.img.xz`
   (Debian 13, kernel 6.18). Para la Zero 3 Armbian sólo publica
   compilaciones de comunidad; la última está en
   `https://dl.armbian.com/orangepizero3/Trixie_current_minimal`. Evita las
   imágenes basadas en Ubuntu, porque allí Chromium es un snap. Evita también
   la imagen Debian 11 de Orange Pi: no trae Cage y su Mesa 20.3 no maneja la
   Mali‑G31. Para que el primer inicio sea desatendido (Wi‑Fi, usuario y
   zona horaria sin teclado), añade a `/root/.not_logged_in_yet` de la imagen
   las variables `PRESET_*` de
   [Armbian autoconfig](https://docs.armbian.com/user-guide/autoconfig/).
2. En el Mac, ejecuta `./scripts/build-release.sh`, cópialo a la Pi e instálalo:
   ```sh
   scp -r dist/pi usuario@orangepi:~/hwdash
   ssh usuario@orangepi 'sudo ~/hwdash/deploy/install.sh'
   ```
   El script instala `cage`, `chromium`, `curl`, `wlr-randr`, Mesa y las
   fuentes, y después copia el binario y el frontend. También instala un tema
   de cursor transparente (las pantallas táctiles USB se registran como
   puntero y Cage pintaba la flecha en el centro) y una política de Chromium
   que desactiva el traductor. Crea el usuario de sistema
   `hwdash-kiosk`, instala las units, habilita ambos servicios y fija
   `graphical.target`. No sobrescribe una configuración existente; si se
   vuelve a ejecutar, reinicia los servicios para aplicar la versión nueva.
3. Configura el origen **sin recompilar**:
   ```sh
   sudoedit /etc/hwdash/server.toml   # [[sources]] url = "http://192.168.1.50:9123" (uno por equipo)
   sudoedit /etc/hwdash/server.env    # HWDASH_SOURCE_TOKEN=un-token-largo (la variable de token_env)
   sudo systemctl restart hwdash-server
   ```
4. `sudo reboot`. Al arrancar, `hwdash-server` escucha en `127.0.0.1:8080` y
   `hwdash-kiosk` abre Cage en tty1 con una sesión logind (`PAMName`), sin
   inicio de sesión manual. Chromium arranca en `--kiosk` en cuanto
   `/api/health` responde.

| Unit | Qué hace |
|---|---|
| `hwdash-server.service` | Servicio Rust. `DynamicUser`, sandbox estricto, `Restart=always`, 96 MB máx. |
| `hwdash-kiosk.service` | `cage -d -- kiosk-session` en tty1 como `hwdash-kiosk`. Sustituye a `getty@tty1`. Si Chromium muere, systemd lo relanza. |
| `/etc/pam.d/hwdash-kiosk` | Sesión `pam_systemd` (la que propone la wiki de Cage). |

**Pantalla 1024 × 600.** Cage usa el modo preferido que anuncia el EDID. Si
el panel no anuncia 1024 × 600, prueba en este orden:

1. `/etc/hwdash/kiosk.env`: `HWDASH_OUTPUT=HDMI-A-1` y `HWDASH_MODE=1024x600`
   (usa `wlr-randr --mode` y, si falla, `--custom-mode`). Mira el nombre de la
   salida con `journalctl -u hwdash-kiosk`.
2. Parámetro del kernel en `/boot/armbianEnv.txt`:
   `extraargs=video=HDMI-A-1:1024x600@60` **(sin verificar en esta placa)**.

**Diagnóstico:**

- Ver el estado y los logs: `systemctl status hwdash-server hwdash-kiosk`,
  `journalctl -u hwdash-kiosk -b`.
- Ver el estado del origen: `curl -s 127.0.0.1:8080/api/state | head -c 400`.
- Si la pantalla queda negra o Chromium falla por la GPU, añade
  `HWDASH_CHROMIUM_FLAGS=--disable-gpu` en `kiosk.env`.
- `kiosk.env` trae `WLR_RENDERER=pixman`: con el renderizador GLES de Cage
  sobre panfrost quedaban restos de píxeles al encogerse las barras. Chromium
  sigue usando la GPU para su contenido y el consumo es el mismo.
- La placa no tiene reloj con batería: la hora llega por NTP unos segundos
  después de arrancar. El servicio usa tiempos monotónicos, así que no afecta
  al gráfico.
- Reserva en el router la IP de la Pi si quieres entrar por SSH siempre en la
  misma dirección: tras reinstalar, el DHCP le dio otra.

## 6. macOS y Linux

El agente compila y corre en los tres sistemas. En **Linux** lee todas las
métricas en CPUs AMD/Intel y GPUs AMD/NVIDIA. En **macOS** (Apple Silicon)
lee todo salvo una temperatura de GPU separada, que el chip no expone. Lo que
falte llega como `null` y la Pi lo muestra como «—». Para ampliarlo basta con
añadir lectores en `crates/agent/src/`: el formato y la Pi no cambian.

### macOS

**Instalación** (probado en un Mac mini M2 Pro con macOS 27.2, sin monitor).
`build-release.sh`, ejecutado en un Mac, deja en `dist/macos/` el binario
(para la arquitectura de ese Mac) y el instalador:

```sh
scp -r dist/macos usuario@mac:~/hwdash-agent-install
ssh -t usuario@mac 'sudo ~/hwdash-agent-install/install-agent.sh'
# opciones: --port 9123 --token-file F --no-firewall
# quitarlo:  sudo ./install-agent.sh --uninstall [--purge]
```

El instalador es idempotente:

1. Instala el binario en `/usr/local/bin`.
2. Toma el token como el de Linux y lo guarda en
   `/Library/Application Support/hwdash/agent.token` (0600 root).
3. Genera `/Library/LaunchDaemons/com.hwdash.agent.plist` (`RunAtLoad`,
   `KeepAlive`, log en `/Library/Logs/hwdash-agent.log`). Corre como root
   porque `powermetrics` lo exige. Arranca sin iniciar sesión.
4. Si el firewall de macOS está activo, permite conexiones entrantes al
   binario. La regla va ligada a su firma, así que se rehace en cada
   instalación.
5. Pide una muestra y dice qué métricas llegan.

**Fuentes** (`crates/agent/src/macos.rs`):

| Métrica | Origen | Root |
|---|---|---|
| CPU uso, RAM | sysinfo (Mach) | no |
| Temperatura | sensores HID vía `sysinfo` (feature `component`). En Apple Silicon, máximo de «PMU tdie*» (die del SoC); se descartan lecturas imposibles como los −9201 °C de «PMU tdev*» en M5. | no |
| CPU y GPU potencia | `powermetrics --samplers cpu_power,gpu_power -i 1000 -f plist -b 0`, hijo de larga vida (mW → W). Se relanza con espera si muere. | **sí** |
| GPU uso | IORegistry `IOAccelerator` → `PerformanceStatistics` → «Device Utilization %» (FFI directa a IOKit) | no |
| GPU nombre | «<CPU> GPU», p. ej. «Apple M2 Pro GPU» | no |

- **Temperatura de GPU:** Apple Silicon sólo expone la temperatura del SoC,
  compartido por CPU y GPU. Se muestra como temperatura de CPU y la de GPU
  queda en «—». En Macs Intel y M1 hay sensores «GPU …» propios, que sí se
  usan.
- **Ejecutado a mano como usuario** (`hwdash-agent --once`): todo salvo la
  potencia, que queda en `null` con un aviso.
- **Respecto a la decisión inicial:** las temperaturas se leen por los
  sensores HID, a través de `sysinfo`, que los encapsula y mantiene. No hay
  FFI propia a APIs privadas. IOReport se descartó: según macmon, macOS 27
  rompió la potencia de CPU por esa vía.

### Linux

**Instalación** (systemd; probado en Ubuntu 26.04 x86_64). `build-release.sh`
genera `dist/linux-x86_64/` y `dist/linux-arm64/` con el binario, la unit y el
instalador:

```sh
scp -r dist/linux-x86_64 usuario@equipo:~/hwdash-agent-install
ssh -t usuario@equipo 'sudo ~/hwdash-agent-install/install-agent.sh'
# opciones: --port 9123 --token-file F --allow-from 192.168.1.0/24 --no-firewall
# quitarlo:  sudo ./install-agent.sh --uninstall [--purge]
```

El instalador es idempotente:

1. Crea el usuario de sistema `hwdash-agent` (grupos `video`/`render`).
2. Instala la unit con sandbox estricto. No corre como root: un
   `ExecStartPre=+agent-prestart` da lectura del contador RAPL sólo a ese
   grupo (desde el CVE‑2020‑8694 es exclusivo de root).
3. Toma el token de `--token-file`, de `./agent.token` junto al script (lo
   borra tras usarlo), de una instalación previa o lo genera. Lo guarda en
   `/etc/hwdash/agent.token` (0640 root:hwdash-agent).
4. Con ufw o firewalld activos, abre el puerto sólo a la subred de la ruta
   por defecto.
5. Pide una muestra y dice qué métricas llegan.

**Fuentes** (`crates/agent/src/sysfs.rs`, sin dependencias):

| Métrica | Origen |
|---|---|
| CPU uso, RAM | sysinfo (`/proc`) |
| CPU temperatura | hwmon: `zenpower`/`k10temp` (`Tdie` o `Tctl`), `coretemp` (`Package id 0`) |
| CPU potencia | delta de `/sys/class/powercap/intel-rapl:N/energy_uj` (paquetes; también en AMD) |
| GPU NVIDIA | NVML, si está el driver propietario |
| GPU AMD | `/sys/class/drm/cardN/device`: `gpu_busy_percent`, `mem_info_vram_*`; hwmon `edge` y `power1_average`/`power1_input` |
| Nombre GPU AMD | `pci.ids` («Cezanne [Radeon Vega Series / …]» → «AMD Radeon Vega Series») |

- **APUs:** si la GPU principal es AMD con ≤ 2 GiB de VRAM, se considera
  integrada. Se marca `memory.unified = true` y no se muestra la VRAM
  reservada (la Vega del 5560U tiene 128 MiB y usa la RAM). Una dGPU antigua
  de 2 GiB se vería como «Unificada».
- **APUs, potencia:** la potencia de su GPU es el `PPT` del SoC completo, no
  sólo la de la GPU.
- **Rendimiento:** la lectura de sysfs va en un hilo bloqueante con timeout de
  500 ms, y nunca se solapa (una GPU despertando de runtime suspend puede
  tardar).
- **Uso de GPU = motor gráfico (GFX).** No incluye la decodificación de vídeo
  (VCN), igual que `nvidia-smi` o el «3D» del Administrador de tareas. En
  APUs Cezanne, `vcn_busy_percent` y `gpu_metrics` dan 0 para el VCN, y
  medirlo por `/proc/<pid>/fdinfo` exigiría `CAP_SYS_PTRACE`. Con Frigate, la
  decodificación aparece en su panel («GPU vídeo», que mide el propio Frigate).
- **Pendiente:** GPU Intel (i915/xe no exponen el uso en sysfs) y el reparto
  temperatura/potencia en equipos con varias GPUs AMD.

#### Servidores con contenedores (vista «Servidor»)

`sudo ./install-agent.sh --docker [--frigate frigate]` convierte la vista del
equipo en la de un servidor: resumen (CPU, RAM, disco, contenedores),
contenedores y, opcionalmente, Frigate.

- **Acceso a Docker sin ser root.** El agente nunca toca
  `/var/run/docker.sock`, que equivale a root.
  - `--docker` levanta `hwdash-socket-proxy`
    ([wollomatic/socket-proxy](https://github.com/wollomatic/socket-proxy)
    1.13.2; compose en `deploy/linux/docker-socket-proxy.compose.yaml`).
  - Escucha sólo en `127.0.0.1:2375` y únicamente permite
    `GET /containers/json`.
  - Bloquea `inspect`, que expone las variables de entorno con contraseñas, y
    también `logs`, `export`, `/version` y cualquier escritura. El instalador
    comprueba que `/version` dé 403.
  - El contenedor del proxy corre como `65534:docker`, `read_only`, sin
    capacidades y con 32 MB.
- **Métricas por contenedor sin privilegios:**
  - CPU (% de un núcleo, como `docker stats`) y memoria (`memory.current −
    inactive_file`) salen de cgroups v2.
  - La red sale de `/proc/<pid>/net/dev` de su netns, salvo con
    `network_mode: host`, donde no hay red propia y se muestra «—».
  - Estado, salud y tiempo en marcha salen del texto de Docker («Up 4 weeks
    (healthy)»).
- **Frigate:** `--frigate <contenedor>` lee `GET /api/stats` de su API
  interna (puerto 5000, sin autenticación). Su IP se toma de la lista de
  Docker, así que sobrevive a recrear el contenedor. También acepta una URL.
  Muestra fps por cámara y de detección, inferencia de cada detector, «GPU
  vídeo» y disco de grabaciones.
- **Tiempos:** lista y Frigate se consultan cada 5 s y los cgroups cada 1 s,
  en una tarea de fondo con timeouts. El muestreo sólo lee la última foto.
- **Disco del equipo:** en Linux se calcula con `statvfs`, igual que `df` y
  Frigate (no cuenta el 5 % reservado de ext4).
- **En pantalla:**
  - los contenedores con problemas (`unhealthy`, reiniciando, muertos o que
    salieron con error) suben arriba en rojo; los reiniciados hace menos de
    10 min o iniciándose, en amarillo; los que terminaron con código 0, en
    gris;
  - caben 11 filas; si hay más, se añade «y N más (M con problemas)»;
  - el mini gráfico de 60 s de cada contenedor lo acumula el navegador, así
    que tras recargar tarda 60 s en llenarse.
- **Reinstalar:** sin opciones, conserva puerto, Docker y Frigate. Se
  desactivan con `--no-docker` y `--no-frigate`. `--uninstall` también baja
  el proxy.

## 7. Configuración del servidor

`/etc/hwdash/server.toml` (también se puede pasar por CLI o `HWDASH_*`):

| Clave | Por defecto | Descripción |
|---|---|---|
| `listen` | `127.0.0.1:8080` | Sólo localhost. |
| `static_dir` | `web/dist` | Frontend compilado. |
| `interval_ms` | `1000` | Periodo de captura. |
| `timeout_ms` | `800` | Timeout por petición (conexión y respuesta). |
| `stale_after_ms` | `3000` | Sin datos durante este tiempo se muestra «Equipo desconectado». |
| `history_seconds` | `900` | Historial en memoria (gráfico principal y de cada contenedor). La pantalla elige 1, 5 o 15 min dentro de él. |
| `rotate_seconds` | `0` | Con varios equipos, pasar al siguiente cada N s. 0 = sólo al tocar. |
| `[[sources]]` | `mock` | Un bloque por equipo, en orden de pantalla. `kind = "agent"` con `url` y `token_env` (o `token`), o `kind = "mock"` con `scenario`. |
| `[source]` | — | Forma antigua para un solo equipo. Sigue valiendo y va el primero. |

`token_env` es el nombre de una variable de entorno con el token, definida en
`/etc/hwdash/server.env` (0600, sólo root) para que el token no quede en el
TOML, que es legible por todos. Si la variable no existe, el servicio no
arranca (es casi siempre una errata). Si existe pero está vacía, consulta sin
token.

**La pantalla: «Torre de cronometraje».**

Diseño hecho con [Impeccable](https://impeccable.style) (modo *Operate*;
`PRODUCT.md`, contrato de dirección en `.impeccable/surfaces/`, sistema visual
en `DESIGN.md`). Toma de los gráficos de cronometraje de retransmisión la
tipografía condensada (Barlow Condensed y Barlow, servidas desde la Pi), el
fondo casi negro tintado de azul y un gesto: **la clasificación por gravedad**.

- **Torre (izquierda, 300 px):** hora y botón «Apagar» arriba; después una
  fila por equipo, ordenadas con lo crítico primero, luego lo que pide
  atención, luego lo que está bien, y los desconectados («FUERA», en gris) al
  fondo. Cada fila lleva la posición, el color del equipo, el nombre y una
  cifra: el uso de CPU, o el valor del aviso más grave (p. ej. «92 °C»), o,
  si es un contenedor, la marca de gravedad y cuántos avisos tiene.
  - Cuando el orden cambia, cada fila se desplaza una vez desde su posición
    anterior (240 ms; nada se mueve si el orden no cambia).
  - Debajo, **Avisos**: cada uno con su equipo y su valor. Tocarlo selecciona
    el equipo y, si es un contenedor, abre su detalle.
- **Panel del equipo (derecha):** cabecera con nombre, sistema y estado (EN
  VIVO, CONECTANDO, DESCONECTADO · hace N s, SERVICIO SIN RESPUESTA), y la
  **barra de sectores** (CPU, GPU, memoria, disco o contenedores). Debajo,
  la vista de PC (uso, temperatura y potencia de CPU y GPU, RAM, VRAM y
  gráfico) o la de servidor (resumen y pestañas Contenedores / Frigate).
- **Avisos** (`web/src/attention.ts`):

  | Qué | Atención | Crítico |
  |---|---|---|
  | Temperatura de CPU | ≥ 85 °C | ≥ 95 °C |
  | Temperatura de GPU | ≥ 83 °C | ≥ 90 °C |
  | Disco del sistema y grabaciones de Frigate | ≥ 85 % | ≥ 95 % |
  | Contenedor | reiniciado hace < 10 min o iniciándose | unhealthy, reiniciando, muerto o salió con error |

- **Accesibilidad:** contraste AA o más en todo el texto; el estado nunca va
  sólo por color (crítico es un cuadrado relleno, atención uno hueco, y
  siempre hay cifra o palabra); un equipo desconectado se muestra en neutro,
  no en rojo, porque no es un aviso.

**Pantalla táctil:**

El panel táctil (WCH `USB2IIC_CTP_CONTROL`) es **de un solo dedo**, sin
multitáctil. El sistema lo trata como un ratón absoluto: cada toque es un clic
en esa posición. No hay gestos del sistema, así que el deslizamiento se
detecta con eventos de puntero. Los botones miden al menos 64 × 40 px
(≈ 1 cm).

- **Cambiar de equipo:** tocar su fila en la torre, o deslizar el dedo a
  izquierda o derecha (≥ 90 px en horizontal) para pasar al siguiente o
  anterior en el orden de la configuración.
- **Ventana del gráfico:** botones de 1, 5 y 15 min. El servidor guarda 15
  min (`history_seconds = 900`) de cada equipo.
- **Detalle de contenedor** (vista de servidor): al tocar su fila se ven CPU,
  RAM y red con su valor actual y un gráfico de 1, 5 o 15 min, que sale de
  `GET /api/sources/{id}/containers/{nombre}`.
- **Cámara de Frigate:** en la pestaña Frigate, al tocar una cámara se ve su
  última imagen, refrescada cada 2 s.
  - La pide la Pi (`/api/sources/{id}/frigate/{cámara}/latest.jpg`) al agente
    (`/v1/frigate/{cámara}/latest.jpg`, con el token), y éste a la API interna
    de Frigate.
  - Sólo se sirven cámaras que Frigate ha listado, y la Pi rechaza nombres que
    no sean `[A-Za-z0-9_-]`.
  - Las imágenes viajan por la LAN en HTTP, como las métricas.
- **Cierre del detalle:** «Cerrar» o, sin tocar nada, a los 2 min. Con un
  detalle abierto, deslizar no cambia de equipo.
- **Apagar la pantalla:** el botón «Apagar» hace `POST /api/screen/off`.
  `screen-daemon` (en la sesión del kiosco) desactiva la salida HDMI con
  `wlr-randr` (Cage 0.2 no implementa `wlr-output-power-management`) y, con
  la salida apagada, lee directamente el dispositivo táctil
  (`/dev/input/eventN`, grupo `input`). El primer toque, o un
  `POST /api/screen/on` (por ejemplo, desde otro programa), la enciende. Si
  el script termina, deja la pantalla encendida. Registro:
  `journalctl -t hwdash-screen`. `kiosk.env` admite `HWDASH_OUTPUT` y
  `HWDASH_TOUCH_DEVICE`.
- Con `rotate_seconds > 0` rota solo, y cualquier cambio manual reinicia la
  cuenta.

Overrides: `--source-url 192.168.1.50:9123` y `--mock cycle` (sustituyen la
lista por un único equipo), `HWDASH_SOURCE_TOKEN` (para el primer agente sin
`token` ni `token_env`), `--listen` y `--static-dir`.

**Comportamiento del bucle de captura:**

- Hay una petición por tick y la siguiente no sale hasta que la anterior
  termina o expira (`MissedTickBehavior::Delay`), así que nunca hay peticiones
  solapadas.
- Cada fallo deja un punto `null` en el historial, que el gráfico dibuja como
  un hueco sombreado. Tras `stale_after_ms` sin éxito, el estado pasa a
  `disconnected`, y la última lectura se conserva y se muestra atenuada con la
  etiqueta «Desactualizado».
- La primera respuesta válida vuelve a `connected` sin intervención.
- Los tiempos son monotónicos, porque la Pi no tiene RTC y su reloj salta al
  sincronizar por NTP.

**API (mismo origen):**

- `GET /api/stream`: SSE. Envía un evento `snapshot`
  (`{server_time_ms, rotate_seconds, sources: [...]}`, con el historial de cada
  equipo) y después un `update` por tick y equipo, con su `id` (posición en la
  lista).
- `GET /api/state`: el mismo snapshot en JSON.
- `GET /api/health`: devuelve `ok`.

## 8. Verificación

### Primera versión pública 0.1.0 (2026-11-27)

La release `v0.1.0` se publicó desde el commit `d0a79d8`, en un repositorio
nuevo sin historial operativo privado:

- [CI nativa aprobada](https://github.com/kev95p/hwdash/actions/runs/46100458175)
  en Linux, Windows y macOS. Incluye tests, Clippy, frontend, helper C# y
  parseo de instaladores en Windows PowerShell 5.1.
- [Compilación de paquetes aprobada](https://github.com/kev95p/hwdash/actions/runs/46100458253)
  en runners ARM64 nativos Linux/macOS: servidor Pi, agentes Linux x64/ARM64,
  Windows x64, macOS ARM64 y GL.iNet/OpenWrt ARM64.
- Siete archivos de paquetes revisados (seis tar.gz y el zip Windows), con
  checksums verificados, avisos de licencia incluidos, BOM/CRLF conservados y
  sin archivos de configuración privada. Gitleaks sin hallazgos en el historial
  nuevo y en los scripts/configuraciones de los artefactos.
- `python3 scripts/check-licenses.py`: 200 versiones resueltas cubiertas por
  el inventario revisado; 112 textos de licencia/avisos incluidos. NuGet y el
  runtime del helper se fijan para mantener esa correspondencia.
- Las pruebas que crean nombres RAPL con `:` se ejecutan en Unix: Windows no
  admite esos nombres de directorio. El resto de la suite nativa Windows pasó.

La publicación no desplegó ni reinició equipos y no añade pruebas nuevas de
sensores en hardware real. Los paquetes iniciales no están firmados y se
instalan manualmente; no son actualizaciones autorizadas para `hwdash-update`.


### Preparación pública (2026-11-27)

Verificación local en macOS; sin despliegues, reinicios ni pruebas nuevas en
hardware monitorizado:

- `./scripts/verify.sh --windows --linux`: 55 tests Rust, Clippy nativo y
  cruzado Windows/Linux y build TypeScript/Vite correctos.
- `cargo fmt --all --check` y Clippy Windows con `--all-targets`: correctos.
- `python3 scripts/check-distribution.py`: seis pruebas aisladas correctas.
  Incluyen inventarios inválidos, selección de plataforma, composición de
  paquetes, firma con una clave efímera y rechazo de alteraciones antes de SSH.
- ShellCheck 0.11.0 sin avisos en instaladores/scripts; cinco diagramas Mermaid
  parseados y configuración YAML validada. Enlaces Markdown locales comprobados.
- Compilaciones reales sin firma mediante `build-release.sh`: macOS ARM64,
  Linux x86_64 y ARM64, servidor Pi ARM64, Windows x64 con helper .NET 10 y
  OpenWrt ARM64/musl. No se probaron estos instaladores en equipos reales.
- Captura de la demo `full` en el navegador de Orca a 1024 × 600, sin scroll
  horizontal ni vertical, con datos ficticios. No valida el renderizado de la Pi.
- Gitleaks 8.24.2: sin hallazgos en los 17 commits de las referencias locales,
  el código preparado y los logs de las cuatro ejecuciones de Actions. Los
  heads remotos consultados pertenecen al historial escaneado; no había
  artefactos remotos. Esto no certifica ausencia de secretos ni elimina los
  datos personales conservados en commits anteriores.

En aquella fase de preparación quedaban por ejecutar los workflows en GitHub y
completar los avisos de redistribución. La sección de la primera versión pública
registra la verificación posterior y [publicación](publication.md) describe cómo
repetir el proceso para próximas versiones.


### Integración continua

`.github/workflows/ci.yml` ejecuta en cada push y pull request:

- **Linux:** `cargo fmt --check`, `scripts/verify.sh --windows` (tests,
  clippy para Linux y para las ramas `cfg(windows)` del agente, compilación de
  la web), shellcheck de los instaladores y scripts, y la comprobación del BOM
  de los `.ps1`.
- **macOS:** tests y clippy nativos, también en pull requests.
- **Windows:** tests y clippy nativos, publicación del helper C# y parseo de
  instaladores con Windows PowerShell 5.1.
- **Distribución:** pruebas aisladas de inventarios, selección de plataformas,
  firmas, hashes y composición de paquetes, sin Docker ni SSH reales.

El workflow manual **Paquetes** compila artefactos sin firma. No despliega ni
publica releases. Para firma local y distribución, consulta [releases](releases.md).

### Flujo reproducible de agentes

Las instrucciones del proyecto están en `AGENTS.md` y las skills compartidas en
`.agents/skills/`: `hwdash-verification`, `hwdash-diagnostics`, `webapp-testing`
y `frontend-design`. Las dos últimas proceden de `anthropics/skills` y conservan
sus licencias. Están instaladas en el repositorio, sin instalación global.

El diseño de la pantalla usa la skill **Impeccable** (`.claude/skills/impeccable`,
Apache-2.0, origen y versión en `ORIGIN.txt`; enlazada también en
`.agents/skills/impeccable`). Está instalada sin hooks. Su CLI descarga un
binario verificado por SHA256; ejecútala con `DO_NOT_TRACK=1`. Contexto del
producto en `PRODUCT.md`, sistema visual en `DESIGN.md` y contrato de
dirección en `.impeccable/surfaces/`. Las carpetas de trabajo
(`.impeccable/mocks`, `review`, `questions`, `tmp`) no se versionan.

Si está disponible, CodeGraph se consulta antes de explorar código y se
sincroniza después de editar. CodeGraph es opcional; no es necesario para compilar. Para preparar un clon:

```sh
# Opcional: codegraph init -y
# Opcional: git config core.hooksPath .githooks
npm --prefix web ci
./scripts/verify.sh
# Si se modificó el agente, valida también cfg(windows):
./scripts/verify.sh --windows
```

Los hooks de Git actualizan el índice después de merge/pull y rebase/amend;
el de Claude lo actualiza tras editar. `orca.yaml` lo inicializa en cada nuevo
worktree. El índice no se versiona. Los roles y criterios del flujo `ship`
están en la sección «Harness» de `AGENTS.md`; invócalo con `/ship <tarea>`.
Las comprobaciones visuales y las de hardware se documentan por separado según
`hwdash-verification`; los checks locales no despliegan ni reinician equipos.

Validación de esta configuración (2026-11-18, Mac): `./scripts/verify.sh` pasó
los 23 tests, Clippy y el build del frontend. Se validaron las cuatro skills,
se ejecutaron los hooks de Git y Claude y se comprobó la configuración YAML de
Orca. CodeGraph se inicializó y respondió a una consulta MCP. En esta validación
no se creó un worktree nuevo ni se hicieron pruebas visuales o en hardware real.

### Qué se verificó (macOS 27.2, Apple M5 Pro, 24 GB; Docker arm64)

- **Compilación y tests**: `cargo test --workspace` pasa 23 tests (31 tras añadir Linux y varios equipos) (formato,
  parser de LHM con un árbol de Ryzen + iGPU + RTX y valores con coma decimal,
  fusión NVML/LHM, configuración y estados del colector). `cargo clippy` queda
  sin avisos, tanto en macOS como para `x86_64-pc-windows-msvc`. El frontend
  pasa `tsc` y `vite build`.
- **Vista a 1024 × 600** (Chromium headless 159 vía Playwright), sin scroll ni
  elementos fuera de la ventana y sin errores de consola, en todos estos
  estados:
  - todas las métricas presentes;
  - métricas ausentes («—»);
  - memoria unificada;
  - **desconexión**: «Equipo desconectado · última lectura hace N s», tarjetas
    «Desactualizado» atenuadas y hueco en el gráfico;
  - **reconexión**: vuelve a «En vivo» y el gráfico continúa tras el hueco;
  - valores extremos: 100 %, 575 W, 128 GB y nombres largos.
- **Camino real agente → servidor por HTTP**, con el agente corriendo en este Mac:
  - sin token devuelve 401;
  - con el proceso congelado (`SIGSTOP`, que acepta TCP pero no responde,
    como un PC suspendido) salta el timeout y pasa a `disconnected` en ~3 s;
  - con `SIGCONT` vuelve a `connected`;
  - con el proceso muerto da «no se pudo conectar»;
  - al reiniciarlo, reconecta solo.
- **Agente en macOS** (M5 Pro): reporta CPU y RAM con `unified: true`. La GPU
  y las temperaturas llegan como `null`.
- **Agente en Linux**, en un contenedor Debian 13 arm64: reporta CPU y RAM.
- **Artefactos de despliegue**:
  - `hwdash-server` aarch64 (glibc de Debian 12) y `hwdash-agent.exe` x86‑64
    compilados con `scripts/build-release.sh`.
  - `install.sh` ejecutado en Debian 13 arm64: instala cage 0.2.0,
    chromium 156 y wlr-randr, y crea el usuario y los ficheros.
  - `systemd-analyze verify` sin errores en las dos units de la Pi.
  - El servidor instalado sirve el frontend y la API.
  - Los `.ps1` parsean sin errores en PowerShell 7.

### Qué se verificó en el PC real (Windows 11 Pro 26300, Ryzen 5 9600X, RTX 5070 Ti, 32 GB)

- **Instalación desatendida por SSH** con `./scripts/deploy-windows.sh pc-ejemplo`:
  - PawnIO 2.2.0 se descargó, el SHA256 y la firma (namazso) eran válidos y se
    instaló en silencio, sin pedir reinicio;
  - se instalaron los binarios, se generó el token y se crearon el servicio
    (LocalSystem, automático) y la regla de firewall;
  - la verificación final mostró CPU 52.8 °C / 51.3 W y GPU 40 °C / 41.9 W.
- **Procesos:** `hwdash-agent.exe` y su hijo `hwdash-sensors.exe` corren como
  SYSTEM. El token no aparece en la línea de comandos del servicio.
- **Desde otro equipo de la LAN** (192.168.1.20 → 192.168.1.50:9123): sin token
  devuelve 401; con token devuelve la muestra completa (`cpu.temp_c` y
  `cpu.power_w` desde LHM, GPU desde NVML).
- **Recuperación:** con `taskkill /F` del agente, el helper termina solo (sin
  huérfanos) y el SCM relanza el servicio en ~5 s.
- **Dashboard con datos reales por la LAN:** todas las métricas a 1024 × 600.
  Al detener el servicio aparece «Equipo desconectado» con «Desactualizado» y
  un hueco en el gráfico; al iniciarlo vuelve a «En vivo».
- **GPU (NVML):** coincide con `nvidia-smi`. El agente elige la RTX frente al
  adaptador «Virtual Display Driver».
- **Error encontrado y corregido:** Windows PowerShell 5.1 lee los `.ps1` sin
  BOM como ANSI, y el script no parseaba. Ahora se guardan como UTF-8 con BOM
  (`.editorconfig`), y `build-release.sh` y `deploy-windows.sh` lo comprueban.

### Qué se verificó en la Orange Pi real (Zero 3, 4 GB, panel HDMI 1024 × 600 con táctil USB)

- **Sistema:** Armbian community 26.11.0-trunk.130, trixie, kernel
  6.18.63-current-sunxi64. Se reinstaló a distancia, escribiendo la imagen
  sobre la SD desde la propia Pi, con autoconfig de primer arranque.
- **Pantalla:** el panel anuncia 1024 × 600 como modo preferido y Cage lo usa
  sin tocar `kiosk.env`. Las capturas se hicieron con `grim` sobre la sesión
  real de Cage.
- **GPU:** el driver `panfrost` carga la Mali‑G31 y el proceso GPU de Chromium
  156 usa `/dev/dri/renderD128`.
- **Arranque:** tras `systemctl reboot`, SSH vuelve en 60 s, y el kiosco y la
  conexión con el PC en 63 s, sin inicio de sesión. Cage obtiene el seat0 vía
  logind desde la unit (`PAMName`).
- **Consumo con datos cada segundo:** unos 15–19 % de CPU en total (cuatro
  núcleos), unos 500 MB de RAM usada en todo el sistema y 55 °C en el SoC.
  `hwdash-server` ocupa 3,4 MB.
- **Datos reales del PC:** se muestran todas las métricas, también con la GPU
  al 100 % y 300 W. Al detener el agente en el PC aparece «Equipo
  desconectado» con hueco en el gráfico; al arrancarlo vuelve a «En vivo»
  (unos 20 s, lo que tarda en abrir LibreHardwareMonitor).
- **Errores encontrados en la placa y corregidos:**
  - el binario compilado sobre Debian 12 no corría en Debian 11; ahora se
    compila con glibc 2.31 (`rust:1-bullseye`);
  - el «GB» de la RAM se cortaba con DejaVu Sans; el total va ahora en una
    segunda línea;
  - aparecían la ventana de traducción de Chromium y la flecha del cursor;
  - quedaban restos de píxeles en las barras con el renderizador GLES de Cage.

### Qué se verificó con varios equipos (2026-11-18)

- **Mini PC Beelink, Ubuntu 26.04.1 x86_64, Ryzen 5 5560U + Vega, 16 GB.**
  - El usuario ejecutó `install-agent.sh` con sudo. El servicio corre como
    `hwdash-agent` (no root) con 6,7 MB de RSS.
  - El token quedó en `/etc/hwdash/agent.token` (0640 root:hwdash-agent) y se
    borró la copia temporal.
  - Muestra: CPU 57–60 °C (`k10temp` Tctl) y 3–4 W (RAPL, legible gracias a
    `agent-prestart`). GPU «AMD Radeon Vega Series» con uso, 55–57 °C y 3–4 W
    (PPT), y memoria unificada.
  - Antes de instalar, con `--once` como usuario normal, la potencia de CPU
    salía `null` con el aviso de permisos esperado.
- **Orange Pi con dos `[[sources]]`** (PC Windows y mini PC, tokens por
  `token_env`): los dos aparecen `connected` en `/api/state`.
- **Pantalla real** (capturas con `grim`, rotación temporal de 6 s en `/run`):
  alterna PC ↔ mini PC, cada uno con su gráfico. La lista de otros equipos
  cabe con DejaVu Sans.
- **Playwright local** (Chromium a 1024 × 600, tres equipos simulados
  `full`/`flaky`/`unified`; sin DejaVu Sans):
  - tocar recorre 0 → 1 → 2 → 0;
  - `rotate_seconds = 5` rota;
  - el equipo `flaky` caído sale en rojo en la lista y como «Equipo
    desconectado» cuando es el actual;
  - sin scroll ni errores de consola.
- **No probado en la pantalla real:** el toque físico en el táctil. Se probó
  con clics en Playwright y con la rotación en la Pi.

### Qué se verificó con el Mac mini (M2 Pro, macOS 27.2, 16 GB, sin monitor)

- **Antes de instalar:** `--once` como usuario en el Mac mini y en un MacBook
  Pro M5 Pro (macOS 27.2.1) da temperatura del SoC (34,6 °C y 49,7 °C), uso
  de GPU y memoria unificada. La potencia queda en `null` con aviso.
- **Instalación:** el usuario ejecutó `install-agent.sh` con sudo. Resultado:
  - el LaunchDaemon queda en `running` como root, con `powermetrics` como hijo;
  - el agente ocupa 8,7 MB de RSS;
  - la copia temporal del token se borró.
- **Desde la LAN (Mac → 192.168.1.52:9123, firewall de macOS activo):** CPU
  34,6 °C y 0,26 W, GPU 0,07 W (powermetrics), uso de GPU por IOAccelerator
  y memoria unificada.
- **Orange Pi con tres `[[sources]]`:** los tres equipos `connected`. Se
  capturaron la pantalla real con la lista de los otros dos equipos (DejaVu
  Sans) y la vista del Mac mini (Playwright a través de un túnel SSH a la Pi,
  sin tocar su configuración).

### Qué se verificó con la vista de servidor (Beelink, 2026-11-18)

- **Proxy** (`hwdash-socket-proxy`, red del host, 127.0.0.1:2375):
  - `GET /containers/json` con y sin versión y con `?all=1` → 200;
  - `/containers/frigate/json`, `/containers/frigate/logs`, `/version` y
    `/containers/jsonX` → 403;
  - `POST /containers/frigate/restart` → 405.
- **Agente instalado** por el usuario con
  `install-agent.sh --docker --frigate frigate`:
  - en el servicio (usuario `hwdash-agent`, sandbox de systemd) lee 12
    contenedores con CPU, RAM y red, y Frigate (3 cámaras, Coral 7,8 ms,
    grabaciones 178 de 915 GiB);
  - RAPL sigue funcionando;
  - el disco coincide al byte con `df -B1 /`.
- **Pantalla** (Playwright con DejaVu Sans copiada de la Pi, a 1024 × 600, a
  través de un túnel SSH al servidor de la Pi): vista de servidor con los
  datos reales, 11 filas y «y 2 más», sin scroll ni errores.
- **Escenario simulado `server`** (13 contenedores, uno alterna a
  `unhealthy`, uno salió con error): los problemas suben arriba y el resumen
  dice «N con problemas».

### Qué se verificó de la navegación táctil (2026-11-18)

- **Táctil:** el panel expone sólo `ABS_X`/`ABS_Y` (0–2048) y `BTN_TOUCH`, sin
  `ABS_MT_*` ni `INPUT_PROP_DIRECT`, así que es de un dedo y llega como ratón
  absoluto.
- **Playwright** (DejaVu Sans, 1024 × 600, escenarios `server` y `full`):
  - tocar un equipo lo muestra;
  - deslizar 400 px cambia de equipo, pero no con un detalle abierto;
  - un toque en el fondo no cambia nada;
  - el detalle de contenedor muestra los tres gráficos y el selector;
  - la vista de cámara usa el SVG simulado;
  - «15 min» en el gráfico del PC;
  - sin scroll ni errores.
- **En la Pi real:** `history_seconds = 900` en los tres equipos;
  `GET /api/sources/1/containers/frigate` → 200;
  `GET /api/sources/1/frigate/patio/latest.jpg` → JPEG real de 59 KB a través
  del agente del Beelink. Nombres con `../` → 400 y equipo inexistente → 404.
- **Pendiente:** probar a mano en el panel, con el dedo, el deslizamiento y el
  tamaño de los botones.

### Alta de la Raspberry Pi 5 (2026-11-19)

- **Equipo:** `ssh rpi`, `192.168.1.53`, Debian 13 ARM64, 8 GB de RAM.
- **Instalación real:** paquete `linux-arm64`, build `fb5e909`, firma y
  SHA256 verificados. Servicio `hwdash-agent` instalado con `--docker`;
  proxy limitado a `GET /containers/json`, resto bloqueado.
- **Desde la Orange Pi:** muestra autenticada recibida con CPU, RAM, disco
  y cuatro contenedores en marcha: Pi-hole, dnscrypt-proxy, Proton Mail
  Bridge y el propio proxy. Sin token devuelve HTTP 401.
- **Sin lectura:** temperatura y potencia de CPU, GPU y memoria por
  contenedor. No se consideran ceros válidos.
- **Diagnóstico de temperatura y potencia:** el sensor `cpu_thermal`
  devuelve aproximadamente 48–50 °C en `hwmon0/temp1_input`, también
  legible por el usuario `hwdash-agent`. El descubrimiento del agente sólo
  reconoce `zenpower`, `k10temp` y `coretemp`, por lo que lo descarta.
  No hay zonas RAPL en `/sys/class/powercap`; `vcgencmd pmic_read_adc` sí
  devuelve corriente y voltaje de los raíles, incluso ejecutado como
  `hwdash-agent`. Falta integrar esa fuente y definir su alcance: un raíl
  no representa por sí solo el consumo completo de la placa. El colector
  recibe ambos campos como `null`; el problema está en la adquisición del
  agente, antes del dashboard.
- **Actualizaciones:** registrada como `rpi` en `deploy/hosts.local.conf`, con
  paquete `linux-arm64` y staging `hwdash-agent-install`.
- **Colector real:** alta aplicada en la Orange Pi; `/api/state` devuelve
  cuatro equipos y `raspberry-pi-ejemplo` en estado `connected`, con sus
  cuatro contenedores en marcha. No se ha validado en el panel.

### Soporte de sensores Raspberry Pi (2026-11-19)

- **Temperatura:** el agente reconoce `cpu_thermal` en hwmon y, como
  alternativa, las zonas `cpu-thermal`. No toma la temperatura del NVMe ni
  la de `rp1_adc` como temperatura de CPU.
- **Potencia en Pi 5:** consulta `/usr/bin/vcgencmd pmic_read_adc` y calcula
  `VDD_CORE_A × VDD_CORE_V` de una misma respuesta. Se publica en
  `cpu.power_w`, con fuente `rpi-pmic-vdd-core`: representa sólo ese raíl,
  no toda la placa ni la potencia tomada del enchufe. Referencia:
  [documentación de Raspberry Pi sobre el PMIC](https://www.raspberrypi.com/documentation/computers/os.html#pmic_read_adc).
- **Fallos:** timeout de 300 ms con cancelación del proceso hijo. Comando
  ausente, error, datos incompletos, duplicados o no finitos dejan la
  potencia en `null`; nunca se conserva una lectura anterior como actual.
- **Checks:** `./scripts/verify.sh --windows --linux` completado (tests,
  Clippy nativo/Windows/Linux y build web). En Docker `rust:1-bullseye`,
  Linux ARM64: 26 tests del agente aprobados y binario release compilado.
  Incluye fixtures de temperatura de la Pi real, lectura del PMIC, errores
  y proceso colgado. Los cinco diagramas Mermaid validan su sintaxis.
- **Paquete:** `fa2d96b-dirty-rpi`, manifiesto firmado y firma verificada.
  Desplegado con `hwdash-update` en la Raspberry, conservando token y Docker.
- **Verificación real tras desplegar:** cinco muestras consecutivas de
  `/api/state` en la Orange Pi: Raspberry `connected`, temperatura entre
  45,2 y 47,4 °C, potencia VDD_CORE entre 0,50 y 0,53 W y cuatro contenedores.
  Fuentes `cpu.temp_c = sysfs` y `cpu.power_w = rpi-pmic-vdd-core`.
  Sin cambios de UI; no se ha comprobado visualmente en el panel.

### Alta del VPS remoto por Tailscale (2026-11-19)

- **Equipo:** `ssh vps-ejemplo`, Ubuntu 24.04 x86_64, virtualización KVM,
  IP privada `100.64.0.10`. La Orange Pi llega por el router `192.168.1.1`;
  no necesita instalar un cliente Tailscale propio.
- **Instalación real:** paquete firmado `linux-x86_64`, build `fb5e909`,
  firma y SHA256 verificados. Agente instalado con `--docker --no-firewall`,
  servicio activo y habilitado, proxy limitado a `GET /containers/json`.
- **Acceso:** se conserva UFW con denegación entrante por defecto y acceso
  permitido por `tailscale0`; regla explícita de bloqueo de 9123/tcp en
  `ens3`, IPv4 e IPv6, antes de las demás reglas. Desde la Orange Pi, el
  agente responde por Tailscale; la conexión a 9123 por la IP pública
  agota el timeout. Sin token, la API privada devuelve HTTP 401.
- **Métricas:** tres muestras autenticadas consecutivas desde la Orange Pi
  con CPU, RAM, disco y seis contenedores: tres en marcha (Traefik, sitio
  personal y proxy) y tres detenidos. La memoria por contenedor sí llega
  en los contenedores en marcha.
- **Sensores físicos:** hwmon y powercap vacíos; temperatura, potencia y
  GPU quedan sin dato en este VPS. No se han instalado sensores ni drivers.
- **Actualizaciones:** registrado como `vps-ejemplo` en
  `deploy/hosts.local.conf`, staging `hwdash-agent-install`.
- **Colector real:** alta aplicada; tres muestras consecutivas de
  `/api/state` con cinco equipos y `vps-895615c3` en estado `connected`,
  recibiendo CPU, RAM, disco y seis contenedores. No se ha probado el panel.

### Red por equipo (2026-11-20)

- **Muestra común:** campo opcional `network` con `rx_bytes_per_s` y
  `tx_bytes_per_s`. Es compatible con schema 1: los agentes anteriores no
  lo envían y la UI muestra «—». No se altera la red por contenedor.
- **Medición:** diferencias de contadores de `sysinfo` divididas entre el
  tiempo monotónico real. Se suman las interfaces físicas: en Linux,
  aquellas con enlace `device` en sysfs (incluye la NIC virtio del VPS);
  en macOS, `enN`; en Windows, los adaptadores que expone sysinfo,
  descartando nombres de túneles y adaptadores virtuales conocidos. No se
  suman loopback, bridges de Docker, veth ni Tailscale a la NIC del host.
  En un enlace agregado, medir las NIC miembro evita sumar también el
  bridge o el bond.
- **Ausencia y reinicios:** primera lectura y nuevas interfaces necesitan
  una segunda muestra para calcular tasas. Un contador reiniciado no
  produce un pico; una interfaz retirada no conserva tráfico antiguo.
  «0 B/s» es una medición de reposo; «—» indica falta de lectura. La E/S
  usa el lector bloqueante con timeout de 500 ms y mutex sin solapes.
- **Pantalla:** franja «Red» con Descarga/Subida en PC y servidor, unidades
  B/s, KB/s, MB/s o GB/s (base 1024). En PC queda bajo RAM/VRAM; en servidor,
  antes de las pestañas. La tabla muestra hasta seis contenedores y una
  fila «y N más» cuando hay más de siete, para conservar 1024 × 600 sin
  recortes. Al desconectar, las últimas tasas se atenúan con el resto de
  la muestra y el estado indica «Desconectado».
- **Verificación:** `./scripts/verify.sh --windows --linux` aprobado;
  workspace probado también en Linux ARM64 dentro de Docker. Pruebas de
  intervalo variable, suma de interfaces, altas/bajas, reinicio de
  contadores y tráfico cero; protocolo tolera muestras antiguas y sanea
  tasas negativas/no finitas. Agente temporal en el Mac, limitado a
  loopback, entregó tasas reales de red con fuente `sysinfo`.
- **Visual:** navegador de Orca a 1024 × 600, con DejaVu Sans leída de la
  Orange Pi y cargada expresamente: PC, servidor, memoria unificada, campo
  ausente, cero, desconexión y extremos (100 %, 300/350 W y 1023 GB/s).
  Franja de red sin desbordamientos; sin errores de consola. Capturas en
  `/tmp/hwdash-network-review/`. Detector Impeccable sin hallazgos y revisión
  visual independiente con disposición `ship` para esta ampliación;
  sistema visual existente conservado sin cambiar sus tokens.
- **Paquetes:** compilados para Pi, Windows, Linux ARM64/x86_64 y macOS;
  firmas y SHA256 comprobados en los cuatro paquetes Unix. Los instaladores
  PowerShell del paquete Windows conservan BOM y CRLF; ese paquete usa el
  procedimiento de despliegue Windows, sin manifiesto firmado.
- **Despliegue real:** `scripts/update-agents.sh --no-build` completado en
  Orange Pi, PC Windows, Beelink, Mac mini, Raspberry Pi y VPS remoto.
  Todos usan `fa2d96b-dirty`. Tres consultas consecutivas a `/api/state`
  en la Pi muestran los cinco hosts `connected`, con descarga y subida
  numéricas y fuente `network = sysinfo`. También se comprobó que el VPS
  sigue exigiendo token por Tailscale (HTTP 401 sin él) y que 9123 público
  sigue bloqueado.
- **Panel real pendiente:** la captura con `grim` requiere la contraseña
  de sudo en la Orange Pi y no se pudo obtener. La validación visual fue
  local en Orca a 1024 × 600; la recepción de métricas sí se comprobó en
  todo el hardware real tras desplegar.

### Router GL.iNet y clientes LAN (2026-11-20)

- **Equipo:** `ssh router`, GL-MT5000 (Brume 3), OpenWrt 21.02-SNAPSHOT,
  kernel 5.4.281, ARM64/musl, LAN `192.168.1.1`. No tiene systemd; se prepara
  un servicio procd y binario estático `dist/openwrt-arm64` sin NVML.
- **Datos:** `--router` consulta únicamente `gl-clients list` y
  `network.interface.wan status` por ubus, en paralelo, con timeout de
  300 ms por consulta y cancelación del hijo. No invoca métodos de control,
  DPI ni cambios de UCI. Añade un campo opcional `router` a schema 1 con
  estado WAN y clientes en línea (hasta 256), nombre/IP y tasas B/s.
  `clients = null` indica error; `[]`, ningún cliente conectado.
- **Tasas:** son `rx`/`tx` del firmware, como en su interfaz de clientes
  (descarga/subida en B/s). No se derivan de `total_rx`/`total_tx`, que se
  actualizan con otra cadencia. Se contrastó el uso de esos campos en el
  bundle de la UI del equipo; no se copia código del fabricante al repo.
  Referencia: [clientes GL.iNet](https://docs.gl-inet.com/router/en/4/interface_guide/clients/).
  La medición se limita al tráfico que observa el router; tráfico LAN
  conmutado directamente y ciertas rutas aceleradas pueden quedar fuera.
  No se ha desactivado la aceleración para recoger estas lecturas.
- **Pantalla:** vista propia, priorizando clientes conectados y quién
  consume más ahora (orden por descarga + subida). Seis dispositivos por
  página, con nombre, IP y ambas tasas; controles Anterior/Siguiente para
  verlos todos. Resumen de clientes y tasas agregadas, enlace WAN,
  temperatura del SoC y memoria. WAN sin enlace y error de consulta generan
  avisos; el router desconectado conserva su estado neutro y datos atenuados.
  El enlace WAN activo no se presenta como una prueba de Internet extremo
  a extremo. Campos ausentes no se convierten en ceros.
- **Temperatura:** hwmon `soc_thermal`, excluyendo `mcusys_thermal` y
  `eth2p5g_thermal` como temperatura de CPU. No se inventa potencia.
- **Instalación preparada:** `deploy/openwrt/install-agent.sh` y servicio
  procd. Escucha sólo en la IP LAN explícita, token root 0600. El agente
  corre como root para leer las APIs locales de ubus. No modifica firewall,
  DNS, interfaces ni paquetes del firmware; sólo gestiona su propio servicio.
  `--uninstall` lo retira conservando `/etc/hwdash`.
- **Actualizaciones:** `scripts/deploy-openwrt.sh router`, integrado en
  `update-agents.sh` para `openwrt-arm64`. Verifica firma OpenSSH y SHA256
  en el Mac antes de enviar por SSH de root, y los SHA256 otra vez en el
  router. Dropbear no soporta `ssh-keygen -Y`; no se usa ni se debilita
  `hwdash-update`, cuyo flujo de seguridad para los otros equipos permanece.
  Si falla la verificación de arranque, el instalador restaura el binario
  anterior cuando existe.
- **Verificación real de sólo lectura:** binario musl ejecutado en `/tmp`
  con `--once --router`, retirado al terminar. CPU 7,2 %, temperatura
  59,9 °C, WAN activa y 21 clientes con tasas válidas; sumas observadas
  527845 B/s de descarga y 42619 B/s de subida. Esta prueba precedió a la
  instalación del servicio y no alteró servicios de la red.
- **Checks:** `verify.sh --windows --linux` aprobado, scripts revisados
  con `bash -n`/`sh -n`, binario ARM64 estático y firmas/SHA256 de los
  paquetes OpenWrt y Pi verificados. Pruebas de tasas del firmware,
  exclusión de clientes offline, datos inválidos, cero y ausencia, y sensor
  MediaTek. Vista validada en Orca con seis equipos, a 1024 × 600 y DejaVu
  Sans real: 21 clientes en cuatro páginas, nombres/tasas extremos,
  consulta fallida, cero clientes, WAN caída y router desconectado; sin
  scroll ni errores de consola. Detector sin hallazgos; revisión visual
  independiente aprobada (`ship`). Capturas en `/tmp/hwdash-router-review/`.
- **Despliegue real:** paquetes del router y de la Orange Pi instalados;
  servicio procd activo y habilitado, escuchando sólo en `192.168.1.1:9123`.
  Alta del colector aplicada con sudo por el usuario: tres muestras
  consecutivas de `/api/state` con seis equipos, GL-MT5000 `connected`,
  WAN activa y 21 clientes, todos con descarga/subida numéricas. Temperatura
  del SoC entre 59,6 y 59,7 °C. No se reinició el router ni se modificaron
  servicios de red, firewall o DNS. Vista comprobada en el navegador local;
  sin captura del panel físico tras desplegar.
- **Incidencia de autenticación corregida:** BusyBox no incluía `od` y
  la primera instalación creó un token vacío; se detuvo el agente y se
  sustituyó por un token aleatorio válido. El instalador usa ahora
  `hexdump`, valida longitud y escribe de forma atómica; además comprueba
  tanto acceso autenticado como HTTP 401 sin token. El agente rechaza
  arrancar si un token configurado está vacío, en lugar de desactivar la
  autenticación. Regresión cubierta por tests y comprobada en el router
  con un fichero vacío temporal. Token real root 0600; recepción de los
  21 clientes con autenticación y HTTP 401 sin token verificados desde la Pi.
  Tras esta corrección pasaron de nuevo `verify.sh --windows --linux` y
  33 tests del agente ARM64 musl; el paquete corregido está firmado y
  desplegado en el router.

### Qué se verificó de la actualización con un comando (2026-11-18)

- **`scripts/update-agents.sh`:** compiló y firmó la build `fb5507a` y
  actualizó en paralelo la Pi, el PC Windows, el Beelink y el Mac mini sin
  pedir contraseñas. La Pi vio después los tres agentes `connected` con
  `fb5507a`, igual que su propio servidor.
- **`hwdash-update` en la Pi, desde la cuenta normal:**
  - una actualización legítima → instalada;
  - un fichero modificado tras firmar → «SHA256 distinto»;
  - un paquete sin `manifest.sig` → rechazado;
  - un paquete firmado con otra clave → «firma inválida»;
  - otra carpeta como argumento → sudo pide contraseña;
  - un paquete firmado con un `hwdash-server` roto → la verificación del
    instalador falla, se restaura el binario anterior y el servidor sigue
    activo con la build previa.
- **Error encontrado en Windows:** al reinstalar, `Protect-DataDir`
  (`icacls … /T`) dejaba los ficheros de `C:\ProgramData\hwdash` sin ninguna
  entrada de permisos y `Start-Transcript` fallaba. Corregido: sólo se protege
  la carpeta y los ficheros heredan (`/reset`). La reinstalación lo reparó en
  el PC.

### Qué se verificó del rediseño «Torre de cronometraje» (2026-11-19)

- **Proceso de Impeccable:**
  - `PRODUCT.md` con las respuestas del usuario;
  - tirada de dirección (`seed:3272ff937e3f4a05`) y página de decisión, en la
    que el usuario eligió la torre;
  - contrato de dirección en `.impeccable/surfaces/`;
  - construcción guiada por el código, sin bocetos previos;
  - detector sin hallazgos en `web/src`;
  - `DESIGN.md` y `.impeccable/design.json` escritos por el documentador.
- **Revisión final independiente:**
  - primera ronda: «fix», con 6 correcciones;
  - segunda ronda: 5 resueltas, «Conectando…» en ámbar parcial y un problema
    de veracidad («Todo en orden» con el servicio caído);
  - tercera ronda (con la captura de la pantalla real de la Pi): los puntos
    abiertos, resueltos y sin regresiones, con disposición «ship» (cubre las
    correcciones puntuadas, no una revisión nueva de toda la superficie).
- **Capturas a 1024 × 600** con las fuentes servidas (Playwright, datos
  simulados):
  - vistas de PC, servidor, Frigate, cámara, detalle de contenedor, Mac con
    memoria unificada y equipo fuera;
  - temperatura alta y disco lleno (escenario `alerts`);
  - «Todo en orden», «Conectando…» y «Servicio sin respuesta»;
  - sin desbordes ni errores de consola;
  - los tres nombres reales de equipo caben en la torre.
- **Contraste AA en todo el texto:** el mínimo es 5.7:1 en la fila
  seleccionada.
- **Fallo encontrado y corregido en el servidor:** el apagado ordenado
  esperaba a que se cerraran los flujos SSE, que nunca terminan, así que
  `systemctl restart hwdash-server` podía colgarse hasta que systemd lo
  matase. Ahora los SSE se cierran al apagar y el servidor termina al instante
  con clientes conectados.
- **Apagado de pantalla en la Pi real** (`cafe42d`):
  - `POST /api/screen/off` deja el conector HDMI en `Off disabled` y
    `POST /api/screen/on` lo devuelve a `On enabled`;
  - el registro sale en `journalctl -t hwdash-screen`;
  - fallo encontrado: `head -c 1` sobre evdev falla con EINVAL y la pantalla
    se volvía a encender sola; ahora se usa `dd`.
- **Pendiente en el hardware:** probar el toque físico para encenderla y
  comprobar si el panel apaga la retroiluminación.

### Qué falta comprobar en el hardware real

- **Windows**: comportamiento tras suspender y reanudar el PC, y la
  instalación en un equipo sin conexión a Internet (con `PawnIO_setup.exe`
  junto al script).
- **Varios equipos**: el cambio de equipo tocando el panel táctil real.
- **Orange Pi Zero 3**: corte de luz real (desenchufar) en lugar de
  `systemctl reboot`, y funcionamiento continuado durante días.
- **Legibilidad a distancia**: los tamaños (112 px para el uso, 48 px para la
  temperatura y la potencia) se eligieron para 1024 × 600, pero conviene
  verlos en la pantalla real.

## 9. Estructura

```
crates/protocol/   formato común + saneado
crates/agent/      hwdash-agent: sysinfo, NVML, helper/LHM, servicio de Windows
sensors/           hwdash-sensors: helper C# con LibreHardwareMonitorLib (Windows)
crates/server/     hwdash-server: config, fuentes (agente/mock), colector, SSE
web/               Preact + TS + Vite
deploy/pi/         units systemd, PAM, kiosk-session, install.sh, configs
deploy/windows/    install.cmd, install-agent.ps1 (PawnIO + servicio), uninstall-agent.ps1
deploy/macos/      install-agent.sh (LaunchDaemon)
deploy/linux/      unit del agente
scripts/           build-release.sh (Docker: Pi aarch64, Windows .exe, helper .NET, zip)
                   deploy-windows.sh <host> (instala por SSH)
```
