# Desarrollo

## Requisitos

- Rust estable actual con `clippy` y `rustfmt`.
- Node.js 24 LTS y npm; instala con `npm --prefix web ci`.
- Python 3.11 o posterior para el inventario del actualizador y los checks de scripts.
- ShellCheck para analizar scripts; Docker para paquetes Linux/Windows/OpenWrt.
- .NET SDK 10 si compilas o pruebas el helper Windows fuera de Docker.

No se fija una versión mínima de Rust compatible con todas las dependencias;
la CI usa stable. Los lockfiles Rust y npm están versionados.
CodeGraph, Orca y las skills de agentes son herramientas opcionales.

## Simulador

```sh
npm --prefix web run build
cargo run -p hwdash-server -- --mock cycle --static-dir web/dist
```

Abre <http://127.0.0.1:8080> a 1024 × 600. Para el frontend con recarga:
`npm --prefix web run dev`. Escenarios: `full`, `partial`, `unified`, `flaky`,
`cycle`, `alerts`, `server` y `router`. No necesita otros equipos ni tokens.

## Checks

```sh
cargo fmt --all --check
./scripts/verify.sh
python3 scripts/check-distribution.py
python3 scripts/check-licenses.py
shellcheck deploy/linux/install-agent.sh deploy/linux/agent-prestart \
  deploy/macos/install-agent.sh deploy/pi/install.sh deploy/pi/kiosk-session \
  deploy/common/hwdash-update deploy/openwrt/install-agent.sh \
  deploy/openwrt/hwdash-agent.init scripts/*.sh
```

Si modificas el agente, añade `./scripts/verify.sh --windows --linux` desde un
Mac con esos targets instalados. La CI añade tests nativos Windows/macOS y
compila el helper C#. Un check cruzado no sustituye una prueba real de sensores.

Los cambios visuales requieren comprobar 1024 × 600, datos extremos, métricas
nulas y desconexión. Sigue [DESIGN.md](../DESIGN.md) y distingue pruebas con
fuentes locales de las realizadas en la pantalla real.

## Configuración privada

`deploy/hosts.local.conf`, `.local/`, `*.token` y `.env` no se versionan.
El archivo `deploy/pi/server.env` es una plantilla con token vacío; nunca pongas
credenciales reales en ella. Conserva las notas operativas en `.local/`.

El [registro histórico](guide.md#8-verificación) conserva pruebas anteriores con
hosts y direcciones sustituidos por ejemplos. Las verificaciones nuevas deben
indicar fecha, comandos, resultados y limitaciones.
