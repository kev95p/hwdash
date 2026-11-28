#!/bin/sh
# Instala (o actualiza) hwdash-agent en macOS como LaunchDaemon: arranca al
# encender el Mac, sin iniciar sesión, y se relanza si muere.
# Ejecutar como root desde la carpeta del paquete (dist/macos):
#   sudo ./install-agent.sh [--port 9123] [--token-file FICHERO] [--no-firewall]
#                           [--update-user USUARIO | --no-auto-update]
#   sudo ./install-agent.sh --uninstall [--purge]
#
# Pasos (idempotente, se puede repetir para actualizar):
#   1. Binario en /usr/local/bin/hwdash-agent.
#   2. Token en "/Library/Application Support/hwdash/agent.token" (0600 root):
#      el de --token-file, el de ./agent.token junto al script (se borra tras
#      usarlo), el de una instalación previa o uno nuevo aleatorio.
#   3. LaunchDaemon /Library/LaunchDaemons/com.hwdash.agent.plist. Corre como
#      root porque powermetrics (potencia de CPU y GPU) lo exige.
#   4. Firewall de macOS (si está activo): permite conexiones entrantes al
#      agente. El token protege el puerto; filtra la LAN en el router si hace falta.
#   5. Actualización sin contraseña: instala hwdash-update y permite a
#      --update-user (por defecto, quien ejecutó sudo) usarlo sin contraseña
#      sobre ~/hwdash-agent-install (ver scripts/update-agents.sh).
#   6. Verificación: pide una muestra y dice qué métricas llegan.
set -eu
cd "$(dirname "$0")"

PORT=9123
UPDATE_USER=${SUDO_USER:-}
TOKEN_SRC=
FIREWALL=1
UNINSTALL=0
PURGE=0
while [ $# -gt 0 ]; do
  case "$1" in
    --port) PORT=$2; shift 2 ;;
    --token-file) TOKEN_SRC=$2; shift 2 ;;
    --no-firewall) FIREWALL=0; shift ;;
    --update-user) UPDATE_USER=$2; shift 2 ;;
    --no-auto-update) UPDATE_USER=; shift ;;
    --uninstall) UNINSTALL=1; shift ;;
    --purge) PURGE=1; shift ;;
    -h|--help) sed -n '2,23p' "$0"; exit 0 ;;
    *) echo "Opción desconocida: $1" >&2; exit 2 ;;
  esac
done

[ "$(id -u)" -eq 0 ] || { echo "Ejecuta como root (sudo)." >&2; exit 1; }

LABEL=com.hwdash.agent
BIN=/usr/local/bin/hwdash-agent
DATA_DIR="/Library/Application Support/hwdash"
TOKEN_FILE="$DATA_DIR/agent.token"
PLIST=/Library/LaunchDaemons/$LABEL.plist
LOG=/Library/Logs/hwdash-agent.log
FW=/usr/libexec/ApplicationFirewall/socketfilterfw

step() { printf '\n==> %s\n' "$1"; }

# --- Actualización sin contraseña (hwdash-update + regla de sudoers) --------
# El actualizador sólo instala paquetes firmados con la clave de
# release_signers. La regla permite a UPDATE_USER ejecutarlo sin contraseña,
# y sólo sobre su carpeta de staging. Cuando instala el propio actualizador
# (HWDASH_UPDATING=1) no se toca sudoers.
setup_updates() { # $1 = hwdash-update del paquete, $2 = release_signers, $3 = carpeta de staging en el home
  install -d -m 0755 /usr/local/lib/hwdash /etc/hwdash
  install -m 0755 "$1" /usr/local/lib/hwdash/hwdash-update
  install -m 0644 "$2" /etc/hwdash/release_signers
  [ "${HWDASH_UPDATING:-0}" = 1 ] && return 0
  if [ -z "$UPDATE_USER" ] || [ "$UPDATE_USER" = root ]; then
    rm -f /etc/sudoers.d/hwdash-update
    echo "Actualización automática: desactivada (sin usuario; usa --update-user)."
    return 0
  fi
  if [ "$(uname -s)" = Darwin ]; then
    home=$(dscl . -read "/Users/$UPDATE_USER" NFSHomeDirectory 2>/dev/null | awk '{print $2}')
  else
    home=$(getent passwd "$UPDATE_USER" | cut -d: -f6)
  fi
  [ -n "$home" ] || { echo "No existe el usuario $UPDATE_USER." >&2; exit 1; }
  rule_tmp=$(mktemp)
  printf '# hwdash: actualizar con paquetes firmados, sin contraseña (lo crea el instalador).\n%s ALL=(root) NOPASSWD: /usr/local/lib/hwdash/hwdash-update %s/%s\n' \
    "$UPDATE_USER" "$home" "$3" > "$rule_tmp"
  # Un sudoers roto deja sin sudo: validar antes de instalar.
  if /usr/sbin/visudo -cf "$rule_tmp" >/dev/null; then
    install -m 0440 "$rule_tmp" /etc/sudoers.d/hwdash-update
    chown root:0 /etc/sudoers.d/hwdash-update
    echo "Actualización automática: $UPDATE_USER puede ejecutar hwdash-update sobre $home/$3 sin contraseña."
  else
    echo "Regla de sudoers inválida; no se instala." >&2
  fi
  rm -f "$rule_tmp"
}

if [ "$UNINSTALL" -eq 1 ]; then
  step "desinstalando"
  launchctl bootout "system/$LABEL" 2>/dev/null || true
  [ -x "$FW" ] && "$FW" --remove "$BIN" >/dev/null 2>&1 || true
  rm -f "$PLIST" "$BIN" "$BIN.prev" /usr/local/lib/hwdash/hwdash-update /etc/sudoers.d/hwdash-update /etc/hwdash/release_signers
  if [ "$PURGE" -eq 1 ]; then
    rm -rf "$DATA_DIR" "$LOG"
  fi
  echo "Hecho."
  exit 0
fi

[ -x ./hwdash-agent ] || { echo "Falta ./hwdash-agent: ejecuta desde la carpeta del paquete." >&2; exit 1; }
[ "$(uname -m)" = "$(lipo -archs ./hwdash-agent 2>/dev/null || uname -m)" ] ||
  echo "Aviso: el binario es $(lipo -archs ./hwdash-agent) y este Mac $(uname -m)." >&2

step "binario"
launchctl bootout "system/$LABEL" 2>/dev/null || true
install -d -m 0755 /usr/local/bin
install -m 0755 ./hwdash-agent "$BIN"
xattr -d com.apple.quarantine "$BIN" 2>/dev/null || true

step "actualizador"
setup_updates ./hwdash-update ./release_signers hwdash-agent-install

step "token"
install -d -m 0700 -o root -g wheel "$DATA_DIR"
DROP_SRC=0
if [ -z "$TOKEN_SRC" ] && [ -s ./agent.token ]; then
  TOKEN_SRC=./agent.token
  DROP_SRC=1
fi
if [ -n "$TOKEN_SRC" ]; then
  TOKEN=$(tr -d ' \r\n' < "$TOKEN_SRC")
  echo "Usando el token de $TOKEN_SRC."
elif [ -s "$TOKEN_FILE" ]; then
  TOKEN=$(tr -d ' \r\n' < "$TOKEN_FILE")
  echo "Reutilizando el token existente."
else
  TOKEN=$(od -An -tx1 -N24 /dev/urandom | tr -d ' \n')
  echo "Token nuevo generado."
fi
[ "${#TOKEN}" -ge 16 ] || { echo "El token debe tener al menos 16 caracteres." >&2; exit 1; }
umask 077
printf '%s\n' "$TOKEN" > "$TOKEN_FILE"
umask 022
chown root:wheel "$TOKEN_FILE"
chmod 0600 "$TOKEN_FILE"
if [ "$DROP_SRC" -eq 1 ]; then
  # Copia temporal del token que dejó el despliegue: no dejarla por ahí.
  rm -f "$TOKEN_SRC"
fi

step "LaunchDaemon"
cat > "$PLIST" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<!-- Generado por install-agent.sh (hwdash). -->
<plist version="1.0">
<dict>
  <key>Label</key>
  <string>$LABEL</string>
  <key>ProgramArguments</key>
  <array>
    <string>$BIN</string>
    <string>--listen</string>
    <string>0.0.0.0:$PORT</string>
    <string>--token-file</string>
    <string>$TOKEN_FILE</string>
  </array>
  <key>RunAtLoad</key>
  <true/>
  <key>KeepAlive</key>
  <true/>
  <key>ThrottleInterval</key>
  <integer>5</integer>
  <key>ProcessType</key>
  <string>Background</string>
  <key>StandardErrorPath</key>
  <string>$LOG</string>
  <key>StandardOutPath</key>
  <string>$LOG</string>
</dict>
</plist>
EOF
chown root:wheel "$PLIST"
chmod 0644 "$PLIST"
plutil -lint "$PLIST" >/dev/null

if [ "$FIREWALL" -eq 1 ] && [ -x "$FW" ]; then
  step "firewall"
  if "$FW" --getglobalstate 2>/dev/null | grep -q "enabled"; then
    # La regla va ligada a la firma del binario: rehacerla en cada instalación.
    "$FW" --remove "$BIN" >/dev/null 2>&1 || true
    "$FW" --add "$BIN" >/dev/null
    "$FW" --unblockapp "$BIN" >/dev/null
    echo "Firewall de macOS: conexiones entrantes permitidas para $BIN."
  else
    echo "Firewall de macOS desactivado: no se toca."
  fi
fi

step "servicio"
launchctl bootstrap system "$PLIST"
launchctl enable "system/$LABEL"

step "verificación"
URL="http://127.0.0.1:$PORT/v1/sample"
OK=0
i=0
while [ "$i" -lt 15 ]; do
  if BODY=$(curl -fsS --max-time 2 -H "Authorization: Bearer $TOKEN" "$URL" 2>/dev/null); then
    OK=1
    # powermetrics tarda un par de segundos en dar la primera potencia.
    echo "$BODY" | grep -q '"power_w":[0-9]' && break
  fi
  i=$((i + 1))
  sleep 1
done
if [ "$OK" -ne 1 ]; then
  echo "El agente no responde en $URL. Revisa: tail $LOG" >&2
  exit 1
fi
show() { echo "$BODY" | grep -o "$1" | head -1; }
echo "Muestra recibida:"
echo "  host:        $(show '"name":"[^"]*"' | cut -d'"' -f4)"
echo "  CPU:         temp $(show '"temp_c":[^,}]*' | cut -d: -f2) °C, potencia $(show '"power_w":[^,}]*' | cut -d: -f2) W"
echo "  GPU:         $(echo "$BODY" | grep -o '"gpus":\[[^]]*' | grep -o '"name":"[^"]*"' | head -1 | cut -d'"' -f4)"
echo "  fuentes:     $(echo "$BODY" | grep -o '"sources":{[^}]*}' | cut -d'{' -f2 | tr -d '"}')"
echo "  («null» = sin dato; log: $LOG)"

IP=$(ipconfig getifaddr en0 2>/dev/null || ipconfig getifaddr en1 2>/dev/null || true)
NAME=$(scutil --get LocalHostName 2>/dev/null || hostname -s)
VAR=HWDASH_TOKEN_$(echo "$NAME" | tr 'a-z-' 'A-Z_')
step "listo. En la Orange Pi:"
echo "  /etc/hwdash/server.toml  ->  [[sources]] kind = \"agent\", url = \"http://${IP:-<ip>}:$PORT\", token_env = \"$VAR\""
echo "  /etc/hwdash/server.env   ->  $VAR=<token>   (sudo cat \"$TOKEN_FILE\")"
