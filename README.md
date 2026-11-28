# hwdash

Dashboard de rendimiento en tiempo real para equipos Windows, Linux y macOS.
Muestra CPU, GPU, memoria, disco y red; también contenedores Docker, Frigate
y clientes de routers GL.iNet compatibles.

Un agente recoge las métricas en cada equipo. Un servidor consulta los agentes
y sirve la interfaz web. Puedes probarlo en tu ordenador; la instalación de
referencia usa una Orange Pi Zero 3 con Chromium en modo kiosco y panel táctil
**1024 × 600**. La interfaz está diseñada para esa resolución.

![Dashboard hwdash con datos simulados a 1024 × 600](docs/images/dashboard-simulated.png)

*Captura del simulador; no contiene métricas ni nombres de equipos reales.*

## Pruébalo sin hardware adicional

Necesitas Git, Rust estable actual y Node.js 24 LTS. Desde la raíz del clon:

```sh
npm --prefix web ci
npm --prefix web run build
cargo run -p hwdash-server -- --mock cycle --static-dir web/dist
```

Abre <http://127.0.0.1:8080> en una ventana de 1024 × 600. El simulador alterna
métricas completas, métricas ausentes, memoria unificada y desconexión.
También puedes usar `--mock server`, `--mock router` o `--mock alerts`.

## Instálalo en tu red

1. Descarga el paquete de tu plataforma en [Releases](https://github.com/kev95p/hwdash/releases)
   o [compílalo desde el código](docs/releases.md).
2. [Instala un agente](docs/installation/README.md) en cada equipo.
3. Configura el servidor con [deploy/pi/server.toml](deploy/pi/server.toml)
   y los tokens en un archivo privado. La [guía del servidor](docs/guide.md#7-configuración-del-servidor)
   explica cómo añadir varios orígenes.
4. Abre el dashboard en el navegador o sigue la
   [instalación de kiosco](docs/guide.md#5-orange-pi-zero-3-arranque-directo-en-el-dashboard).

Los paquetes generados mediante GitHub Actions se descargan como artefactos
cuando se ejecuta el workflow **Paquetes**. Son compilaciones sin firma para
instalación manual. No requieren la clave del mantenedor; las actualizaciones
privilegiadas con `hwdash-update` sí exigen una firma autorizada.

No expongas el agente ni la API del dashboard a Internet. El transporte de
referencia es HTTP en una red de confianza; usa un túnel privado o HTTPS si
necesitas atravesar otras redes. El servidor no añade autenticación de usuarios.

## Compatibilidad

| Plataforma | Agente | Notas |
|---|---|---|
| Windows x64 | Servicio + helper C# | Temperatura/potencia de CPU mediante LibreHardwareMonitor y PawnIO; NVML para NVIDIA. |
| Linux x64 / ARM64 | Servicio systemd | Sensores según hwmon, RAPL y controladores. Docker/Frigate son opcionales. |
| macOS | LaunchDaemon | Compilación nativa para la arquitectura del Mac; Apple Silicon usa memoria unificada. |
| OpenWrt ARM64 | Servicio procd | Clientes LAN mediante `gl-clients`: requiere firmware GL.iNet compatible. No representa soporte universal de OpenWrt. |
| Servidor | Rust + navegador | Kiosco verificado históricamente en Orange Pi/Armbian; puede ejecutarse desde el código en otros hosts. |

Las métricas no disponibles aparecen como «—». Los detalles y las limitaciones
por sensor están en la [comparación de fuentes](docs/guide.md#1-fuentes-de-métricas-comparación).

## Desarrollo y contribuciones

```sh
npm --prefix web ci
./scripts/verify.sh
```

Para recarga del frontend: `npm --prefix web run dev`, con el servidor simulado
funcionando en el puerto 8080. Consulta [CONTRIBUTING.md](CONTRIBUTING.md),
[arquitectura](docs/ARCHITECTURE.md), [guía de desarrollo](docs/development.md)
y [sistema visual](DESIGN.md).

No necesitas CodeGraph, Orca ni herramientas de agentes para compilar o probar.
La configuración de tu instalación va en `deploy/hosts.local.conf`, ignorado
por Git; empieza por [el ejemplo](deploy/hosts.example.conf).

## Verificación y publicación

La CI comprueba Rust, frontend, scripts y el helper de Windows. El
[registro de verificación](docs/guide.md#8-verificación) separa pruebas locales
de resultados históricos en hardware. La [lista de publicación](docs/publication.md)
recoge lo pendiente antes de cambiar la visibilidad del repositorio.

## Licencia

El código propio de hwdash se distribuye bajo [MIT](LICENSE). Las dependencias,
fuentes y skills conservan sus licencias: [avisos de terceros](THIRD_PARTY_NOTICES.md).
Para reportar vulnerabilidades, consulta [SECURITY.md](SECURITY.md).
