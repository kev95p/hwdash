#!/bin/sh
# Instala el paquete musl en OpenWrt; ejecutar como root por SSH.
# No instala paquetes ni modifica firewall, DNS o interfaces.
set -eu
umask 077
cd "$(dirname "$0")"
LISTEN_ARG=
UNINSTALL=0
while [ $# -gt 0 ]; do
    case "$1" in
        --listen)
            [ $# -ge 2 ] || { echo 'Falta IP:puerto para --listen.' >&2; exit 2; }
            LISTEN_ARG=$2; shift 2 ;;
        --uninstall) UNINSTALL=1; shift ;;
        --help|-h) echo 'Uso: install-agent.sh [--listen IP_PRIVADA:PUERTO | --uninstall]'; exit 0 ;;
        *) echo "Opción desconocida: $1" >&2; exit 2 ;;
    esac
done
[ "$(id -u)" = 0 ] || { echo 'Ejecuta como root.' >&2; exit 1; }
[ -f /etc/openwrt_release ] || { echo 'Este paquete requiere OpenWrt.' >&2; exit 1; }
[ "$(uname -m)" = aarch64 ] || { echo 'Este paquete requiere ARM64.' >&2; exit 1; }
if [ "$UNINSTALL" = 1 ]; then
    /etc/init.d/hwdash-agent stop
    /etc/init.d/hwdash-agent disable
    rm -f /etc/init.d/hwdash-agent /usr/local/bin/hwdash-agent
    echo 'Agente retirado; se conserva /etc/hwdash.'
    exit 0
fi
# Conservar configuración previa; en instalaciones nuevas sólo loopback.
LISTEN=127.0.0.1:9123
# shellcheck source=/dev/null
[ ! -f /etc/hwdash/openwrt.env ] || . /etc/hwdash/openwrt.env
[ -z "$LISTEN_ARG" ] || LISTEN=$LISTEN_ARG
# Admitir únicamente IPv4 privada/loopback y puertos válidos, sin sintaxis shell.
printf '%s\n' "$LISTEN" | awk -F '[:.]' '
    NF != 5 { exit 1 }
    { for (i=1; i<=5; i++) if ($i !~ /^[0-9]+$/) exit 1 }
    { for (i=1; i<=4; i++) if ($i > 255) exit 1 }
    $5 < 1 || $5 > 65535 { exit 1 }
    !($1 == 127 || $1 == 10 || ($1 == 192 && $2 == 168) || ($1 == 172 && $2 >= 16 && $2 <= 31)) { exit 1 }
' || { echo 'LISTEN debe ser una IPv4 privada explícita y un puerto válido.' >&2; exit 1; }
LISTEN_IP=${LISTEN%:*}
ip -4 addr show | awk -v wanted="$LISTEN_IP" '$1 == "inet" { split($2, a, "/"); if (a[1] == wanted) found=1 } END { exit !found }' || {
    echo 'La IP de LISTEN no está asignada a este equipo.' >&2; exit 1;
}
[ -x ./hwdash-agent ] && [ -f ./hwdash-agent.init ] || { echo 'Paquete incompleto.' >&2; exit 1; }
./hwdash-agent --version >/dev/null
mkdir -p /usr/local/bin /etc/hwdash
chmod 755 /usr/local/bin /etc/hwdash
TOKEN=
if [ -f /etc/hwdash/agent.token ]; then TOKEN=$(tr -d ' \r\n' < /etc/hwdash/agent.token); fi
if [ "${#TOKEN}" -lt 16 ]; then
    # BusyBox del router no incluye od. No usar una tubería que oculte fallos.
    TOKEN=$(hexdump -v -n 24 -e '1/1 "%02x"' /dev/urandom)
    [ "${#TOKEN}" -eq 48 ] || { echo 'No se pudo generar un token válido.' >&2; exit 1; }
    case "$TOKEN" in *[!0-9a-f]*) echo 'Token aleatorio inválido.' >&2; exit 1 ;; esac
fi
[ "${#TOKEN}" -ge 16 ] || { echo 'Token vacío o demasiado corto.' >&2; exit 1; }
TOKEN_TMP=$(mktemp /etc/hwdash/token.XXXXXX)
printf '%s\n' "$TOKEN" > "$TOKEN_TMP"
chmod 600 "$TOKEN_TMP"
mv "$TOKEN_TMP" /etc/hwdash/agent.token
chmod 600 /etc/hwdash/agent.token
printf 'LISTEN=%s\n' "$LISTEN" > /etc/hwdash/openwrt.env
chmod 600 /etc/hwdash/openwrt.env
# Configuración generada en el router durante la instalación.
# shellcheck source=/dev/null
. /etc/hwdash/openwrt.env
BACKUP=
if [ -f /usr/local/bin/hwdash-agent ]; then
    BACKUP=/usr/local/bin/hwdash-agent.prev
    cp -p /usr/local/bin/hwdash-agent "$BACKUP"
fi
cp ./hwdash-agent /usr/local/bin/hwdash-agent.new
chmod 755 /usr/local/bin/hwdash-agent.new
mv /usr/local/bin/hwdash-agent.new /usr/local/bin/hwdash-agent
cp ./hwdash-agent.init /etc/init.d/hwdash-agent
chmod 755 /etc/init.d/hwdash-agent
/etc/init.d/hwdash-agent enable
/etc/init.d/hwdash-agent restart
HEADER=$(mktemp /tmp/hwdash-header.XXXXXX)
trap 'rm -f "$HEADER"' EXIT INT TERM
printf 'Authorization: Bearer %s\n' "$(cat /etc/hwdash/agent.token)" > "$HEADER"
i=0
while [ "$i" -lt 15 ]; do
    if curl -fsS --max-time 2 -H "@$HEADER" "http://$LISTEN/v1/sample" >/dev/null 2>&1; then
        STATUS=$(curl -s --max-time 2 -o /dev/null -w '%{http_code}' "http://$LISTEN/v1/sample" || true)
        if [ "$STATUS" = 401 ]; then
            echo 'Agente OpenWrt activo; muestra autenticada y rechazo sin token verificados.'
            exit 0
        fi
    fi
    i=$((i+1)); sleep 1
done
if [ -n "$BACKUP" ]; then
    cp -p "$BACKUP" /usr/local/bin/hwdash-agent
    /etc/init.d/hwdash-agent restart
fi
echo 'Falló la verificación; se restauró el binario anterior si existía.' >&2
exit 1
