# Instalación

Primero [compila el paquete](../releases.md) o descarga los artefactos de una
compilación del workflow **Paquetes**. No se presupone una release pública ya
publicada. El servidor y los agentes deben usar versiones compatibles del protocolo.

## Agentes

| Sistema | Paquete | Instalación manual |
|---|---|---|
| Windows x64 | `windows` o `hwdash-agent-windows.zip` | Descomprime y ejecuta `install.cmd` como administrador. |
| Linux x64 | `linux-x86_64` | Desde el paquete: `sudo ./install-agent.sh`. |
| Linux ARM64 | `linux-arm64` | Desde el paquete: `sudo ./install-agent.sh`. |
| macOS | `macos` | Compila en la arquitectura del Mac destino; `sudo ./install-agent.sh`. |
| GL.iNet/OpenWrt ARM64 | `openwrt-arm64` | Como root, `sh ./install-agent.sh --listen 192.168.1.1:9123`, sustituyendo la IP. |

Los instaladores crean servicios y pueden modificar reglas de firewall; revisa
sus opciones antes de ejecutarlos. Windows puede instalar PawnIO; usa
`-SkipPawnIO` para omitirlo. Las instrucciones ampliadas están en la
[guía técnica](../guide.md#4-equipo-emisor-windows).

OpenWrt exige una IPv4 privada asignada al router. Sin `--listen`, una instalación
nueva escucha sólo en `127.0.0.1:9123`; una actualización conserva la configuración
existente. El instalador no cambia el firewall ni la red. Los clientes LAN
requieren `ubus gl-clients` de firmware GL.iNet compatible; no todos los routers
OpenWrt lo ofrecen. La instalación no añade paquetes: requiere `curl`, `ip`,
`hexdump` y las utilidades habituales de BusyBox.

## Servidor y pantalla

Puedes ejecutar el servidor desde código en tu ordenador, con el frontend
compilado. Para varios equipos, parte de [server.toml](../../deploy/pi/server.toml),
ajusta `static_dir` y usa `--config <archivo>`. Guarda los tokens fuera del repo
y exporta las variables indicadas por `token_env`; el archivo `server.env` lo
carga systemd en la instalación de kiosco, no el binario automáticamente.

El paquete `pi` instala servidor, interfaz y kiosco en Armbian/Debian ARM64.
Sigue la [guía del kiosco](../guide.md#5-orange-pi-zero-3-arranque-directo-en-el-dashboard).
El servidor usa loopback por defecto y la pantalla de referencia es 1024 × 600.

## Actualizaciones de una instalación propia

```sh
cp deploy/hosts.example.conf deploy/hosts.local.conf
# Edita nombres y destinos SSH antes de continuar.
./scripts/update-agents.sh --hosts deploy/hosts.local.conf --only servidor
```

Este comando verifica, compila, firma y despliega: modifica los equipos elegidos.
Necesita tu [configuración de firma](../releases.md). `--no-build` reutiliza los
paquetes ya compilados. El inventario se valida antes de compilar o contactar
hosts. Las claves y los tokens nunca deben añadirse al inventario.
