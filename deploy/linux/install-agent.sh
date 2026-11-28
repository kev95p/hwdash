#!/bin/sh
# Instala (o actualiza) hwdash-agent en un equipo Linux con systemd.
# Ejecutar como root desde la carpeta del paquete (dist/linux-<arch>):
#   sudo ./install-agent.sh [--port 9123] [--token-file FICHERO] [--allow-from CIDR] [--no-firewall]
#                           [--docker | --no-docker] [--frigate CONTENEDOR|URL | --no-frigate]
#                           [--update-user USUARIO | --no-auto-update]
#   sudo ./install-agent.sh --uninstall [--purge]
# Sin opciones, una reinstalación conserva puerto, Docker y Frigate de la anterior.
#
# Pasos (idempotente, se puede repetir para actualizar):
#   1. Usuario de sistema «hwdash-agent» (sin shell) en los grupos video/render.
#   2. Binario en /usr/local/bin y script de arranque que da lectura del
#      contador de energía RAPL (potencia de CPU) sólo a ese grupo.
#   3. Token en /etc/hwdash/agent.token (0640 root:hwdash-agent): el de
#      --token-file, el de ./agent.token junto al script (se borra tras
#      usarlo), el de una instalación previa o uno nuevo aleatorio.
#   4. Unit hwdash-agent.service habilitada y en marcha.
#   5. ufw o firewalld (si están activos): puerto sólo para la subred local.
#   6. --docker: proxy de sólo lectura de la API de Docker en 127.0.0.1:2375
#      (docker-socket-proxy.compose.yaml; sólo permite listar contenedores) y
#      el agente lo usa para la vista de servidor. --frigate añade su panel.
#   7. Actualización sin contraseña: instala hwdash-update y permite a
#      --update-user (por defecto, quien ejecutó sudo) usarlo sin contraseña
#      sobre ~/hwdash-agent-install (ver scripts/update-agents.sh).
#   8. Verificación: pide una muestra y dice qué métricas llegan.
set -eu
cd "$(dirname "$0")"

UPDATE_USER=${SUDO_USER:-}
PORT=
DOCKER=
FRIGATE=
TOKEN_SRC=
ALLOW_FROM=
FIREWALL=1
UNINSTALL=0
PURGE=0
while [ $# -gt 0 ]; do
  case "$1" in
    --port) PORT=$2; shift 2 ;;
    --token-file) TOKEN_SRC=$2; shift 2 ;;
    --allow-from) ALLOW_FROM=$2; shift 2 ;;
    --no-firewall) FIREWALL=0; shift ;;
    --docker) DOCKER=1; shift ;;
    --no-docker) DOCKER=0; shift ;;
    --frigate) FRIGATE=$2; shift 2 ;;
    --no-frigate) FRIGATE=-; shift ;;
    --update-user) UPDATE_USER=$2; shift 2 ;;
    --no-auto-update) UPDATE_USER=; shift ;;
    --uninstall) UNINSTALL=1; shift ;;
    --purge) PURGE=1; shift ;;
    -h|--help) sed -n '2,26p' "$0"; exit 0 ;;
    *) echo "Opción desconocida: $1" >&2; exit 2 ;;
  esac
done

[ "$(id -u)" -eq 0 ] || { echo "Ejecuta como root (sudo)." >&2; exit 1; }
command -v systemctl >/dev/null || { echo "Hace falta systemd." >&2; exit 1; }

USER_NAME=hwdash-agent
CONF_DIR=/etc/hwdash
TOKEN_FILE=$CONF_DIR/agent.token
LIB_DIR=/usr/local/lib/hwdash
PROXY_URL=http://127.0.0.1:2375
COMPOSE=$LIB_DIR/docker-socket-proxy.compose.yaml

# Valores de la instalación anterior (agent.env) si no se pasan opciones.
# Siempre devuelve 0: con «set -e», VAR=$(prev …) abortaría en una instalación nueva.
prev() {
  [ -f "$CONF_DIR/agent.env" ] || return 0
  sed -n "s/^$1=//p" "$CONF_DIR/agent.env" | tail -1
}
if [ -z "$PORT" ]; then
  PORT=$(prev HWDASH_AGENT_LISTEN | sed -n 's/.*:\([0-9][0-9]*\)$/\1/p')
  PORT=${PORT:-9123}
fi
if [ -z "$DOCKER" ]; then
  [ -n "$(prev HWDASH_DOCKER_URL)" ] && DOCKER=1 || DOCKER=0
fi
case "$FRIGATE" in
  "") FRIGATE=$(prev HWDASH_FRIGATE) ;;
  -) FRIGATE= ;;
esac
if [ -n "$FRIGATE" ] && [ "$DOCKER" -ne 1 ] && ! echo "$FRIGATE" | grep -q '^https\?://'; then
  echo "--frigate con nombre de contenedor necesita --docker (o pasa la URL de su API)." >&2
  exit 2
fi
FW_COMMENT=hwdash-agent

step() { printf '\n==> %s\n' "$1"; }

if [ "$UNINSTALL" -eq 1 ]; then
  step "desinstalando"
  systemctl disable --now hwdash-agent.service 2>/dev/null || true
  rm -f /etc/systemd/system/hwdash-agent.service /usr/local/bin/hwdash-agent /usr/local/bin/hwdash-agent.prev \
    "$LIB_DIR/agent-prestart" "$LIB_DIR/hwdash-update" /etc/sudoers.d/hwdash-update /etc/hwdash/release_signers
  if [ -f "$COMPOSE" ] && command -v docker >/dev/null; then
    DOCKER_GID=0 docker compose -f "$COMPOSE" down >/dev/null 2>&1 || true
    rm -f "$COMPOSE"
  fi
  systemctl daemon-reload
  if command -v ufw >/dev/null; then
    ufw status numbered 2>/dev/null | grep "$FW_COMMENT" | sed -n 's/^\[ *\([0-9]*\)\].*/\1/p' | sort -rn |
      while read -r n; do ufw --force delete "$n" >/dev/null; done
  fi
  if [ "$PURGE" -eq 1 ]; then
    rm -f "$TOKEN_FILE" "$CONF_DIR/agent.env"
    userdel "$USER_NAME" 2>/dev/null || true
  fi
  echo "Hecho."
  exit 0
fi

[ -x ./hwdash-agent ] || { echo "Falta ./hwdash-agent: ejecuta desde la carpeta del paquete." >&2; exit 1; }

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

step "usuario $USER_NAME"
if ! id "$USER_NAME" >/dev/null 2>&1; then
  useradd --system --no-create-home --home-dir /nonexistent --shell /usr/sbin/nologin "$USER_NAME"
fi
for g in video render; do
  getent group "$g" >/dev/null && usermod -aG "$g" "$USER_NAME"
done

step "binario y unit"
systemctl stop hwdash-agent.service 2>/dev/null || true
install -m 0755 hwdash-agent /usr/local/bin/hwdash-agent
install -d -m 0755 "$LIB_DIR"
install -m 0755 agent-prestart "$LIB_DIR/agent-prestart"
install -m 0644 hwdash-agent.service /etc/systemd/system/hwdash-agent.service

step "actualizador"
setup_updates ./hwdash-update ./release_signers hwdash-agent-install

step "token"
install -d -m 0755 "$CONF_DIR"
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
umask 027
printf '%s\n' "$TOKEN" > "$TOKEN_FILE"
chown root:"$USER_NAME" "$TOKEN_FILE"
chmod 0640 "$TOKEN_FILE"
umask 022
if [ "$DROP_SRC" -eq 1 ]; then
  # Copia temporal del token que dejó el despliegue: no dejarla por ahí.
  rm -f "$TOKEN_SRC"
fi
cat > "$CONF_DIR/agent.env" <<EOF
# /etc/hwdash/agent.env — lo genera install-agent.sh. Tras editar:
#   sudo systemctl restart hwdash-agent
HWDASH_AGENT_LISTEN=0.0.0.0:$PORT
HWDASH_AGENT_TOKEN_FILE=$TOKEN_FILE
$([ "$DOCKER" -eq 1 ] && echo "HWDASH_DOCKER_URL=$PROXY_URL")
$([ -n "$FRIGATE" ] && echo "HWDASH_FRIGATE=$FRIGATE")
RUST_LOG=info
EOF
chmod 0644 "$CONF_DIR/agent.env"

if [ "$FIREWALL" -eq 1 ]; then
  step "firewall"
  if [ -z "$ALLOW_FROM" ]; then
    DEV=$(ip -4 route show default 2>/dev/null | awk '{for (i=1;i<NF;i++) if ($i=="dev") {print $(i+1); exit}}')
    [ -n "$DEV" ] && ALLOW_FROM=$(ip -4 route show dev "$DEV" scope link proto kernel 2>/dev/null | awk 'NR==1{print $1}')
  fi
  if command -v ufw >/dev/null && ufw status 2>/dev/null | grep -q "^Status: active"; then
    if [ -n "$ALLOW_FROM" ]; then
      ufw allow from "$ALLOW_FROM" to any port "$PORT" proto tcp comment "$FW_COMMENT" >/dev/null
      echo "ufw: $PORT/tcp permitido desde $ALLOW_FROM."
    else
      echo "ufw activo pero no se pudo deducir la subred: usa --allow-from 192.168.1.0/24." >&2
    fi
  elif command -v firewall-cmd >/dev/null && firewall-cmd --state >/dev/null 2>&1; then
    if [ -n "$ALLOW_FROM" ]; then
      firewall-cmd --permanent --add-rich-rule="rule family=ipv4 source address=$ALLOW_FROM port port=$PORT protocol=tcp accept" >/dev/null
      firewall-cmd --reload >/dev/null
      echo "firewalld: $PORT/tcp permitido desde $ALLOW_FROM."
    else
      echo "firewalld activo pero no se pudo deducir la subred: usa --allow-from." >&2
    fi
  else
    echo "Sin ufw ni firewalld activos: no se toca el firewall."
  fi
fi

if [ "$DOCKER" -eq 1 ]; then
  step "Docker: proxy de sólo lectura"
  if ! command -v docker >/dev/null || ! docker compose version >/dev/null 2>&1; then
    echo "Hace falta Docker con el plugin compose para --docker." >&2
    exit 1
  fi
  install -m 0644 docker-socket-proxy.compose.yaml "$COMPOSE"
  DOCKER_GID=$(getent group docker | cut -d: -f3)
  [ -n "$DOCKER_GID" ] || { echo "No existe el grupo docker." >&2; exit 1; }
  DOCKER_GID=$DOCKER_GID docker compose -f "$COMPOSE" up -d --quiet-pull 2>&1 | tail -2
  i=0
  until [ "$(curl -s -o /dev/null -w '%{http_code}' --max-time 2 "$PROXY_URL/containers/json")" = 200 ]; do
    i=$((i + 1))
    [ "$i" -ge 15 ] && { echo "El proxy no responde en $PROXY_URL (docker logs hwdash-socket-proxy)." >&2; exit 1; }
    sleep 1
  done
  # Comprobar que de verdad bloquea lo demás (inspect expone secretos).
  BLOCKED=$(curl -s -o /dev/null -w '%{http_code}' --max-time 2 "$PROXY_URL/version")
  [ "$BLOCKED" = 403 ] || { echo "El proxy no bloquea /version (HTTP $BLOCKED): revisa su configuración." >&2; exit 1; }
  echo "Proxy en $PROXY_URL: lista permitida, el resto bloqueado."
fi

step "servicio"
systemctl daemon-reload
systemctl enable hwdash-agent.service >/dev/null 2>&1
systemctl restart hwdash-agent.service

step "verificación"
URL="http://127.0.0.1:$PORT/v1/sample"
OK=0
i=0
while [ "$i" -lt 15 ]; do
  if BODY=$(curl -fsS --max-time 2 -H "Authorization: Bearer $TOKEN" "$URL" 2>/dev/null); then
    OK=1
    # La potencia de CPU (RAPL) necesita dos lecturas: esperar a que aparezca.
    echo "$BODY" | grep -q '"power_w":[0-9]' && break
  fi
  i=$((i + 1))
  sleep 1
done
if [ "$OK" -ne 1 ]; then
  echo "El agente no responde en $URL. Revisa: journalctl -u hwdash-agent -b" >&2
  exit 1
fi
show() { echo "$BODY" | grep -o "$1" | head -1; }
echo "Muestra recibida:"
echo "  host:        $(show '"name":"[^"]*"' | cut -d'"' -f4)"
echo "  CPU:         temp $(show '"temp_c":[^,}]*' | cut -d: -f2) °C, potencia $(show '"power_w":[^,}]*' | cut -d: -f2) W"
echo "  GPU:         $(echo "$BODY" | grep -o '"gpus":\[[^]]*' | grep -o '"name":"[^"]*"' | head -1 | cut -d'"' -f4)"
echo "  fuentes:     $(echo "$BODY" | grep -o '"sources":{[^}]*}' | cut -d'{' -f2 | tr -d '"}')"
if [ "$DOCKER" -eq 1 ]; then
  echo "  contenedores: $(echo "$BODY" | grep -o '"state":"[a-z]*"' | grep -c running) en marcha"
fi
echo "  («null» = sin dato; detalle: journalctl -u hwdash-agent -b)"

IP=$(ip -4 route get 1.1.1.1 2>/dev/null | awk '{for (i=1;i<NF;i++) if ($i=="src") {print $(i+1); exit}}')
step "listo. En la Orange Pi:"
VAR=HWDASH_TOKEN_$(hostname | tr 'a-z-' 'A-Z_')
echo "  /etc/hwdash/server.toml  ->  [[sources]] kind = \"agent\", url = \"http://${IP:-<ip>}:$PORT\", token_env = \"$VAR\""
echo "  /etc/hwdash/server.env   ->  $VAR=<token>   (sudo cat $TOKEN_FILE)"
