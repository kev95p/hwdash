#!/bin/sh
# Instala hwdash en la Orange Pi (Armbian Minimal basado en Debian).
# Ejecutar como root desde la carpeta dist/pi generada por
# scripts/build-release.sh:
#   sudo ./deploy/install.sh [--update-user USUARIO | --no-auto-update]
# Instala también hwdash-update y, por defecto, permite a quien ejecutó sudo
# actualizar sin contraseña con paquetes firmados copiados a ~/hwdash-install
# (ver scripts/update-agents.sh). Al actualizar (HWDASH_UPDATING=1) no se
# ejecuta apt ni se toca sudoers.
set -eu
cd "$(dirname "$0")/.."

UPDATE_USER=${SUDO_USER:-}
while [ $# -gt 0 ]; do
  case "$1" in
    --update-user) UPDATE_USER=$2; shift 2 ;;
    --no-auto-update) UPDATE_USER=; shift ;;
    *) echo "Opción desconocida: $1" >&2; exit 2 ;;
  esac
done

[ "$(id -u)" -eq 0 ] || { echo "Ejecuta como root (sudo)."; exit 1; }
[ -x ./hwdash-server ] && [ -f ./web/index.html ] || { echo "Falta hwdash-server o web/: ejecuta desde dist/pi"; exit 1; }

if [ "${HWDASH_UPDATING:-0}" != 1 ]; then
  echo "==> paquetes"
  apt-get update
  DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
    cage chromium curl wlr-randr fonts-dejavu-core dbus-user-session libpam-systemd \
    `# Mesa: driver panfrost para la Mali-G31 (sin él, todo por software)` \
    libgl1-mesa-dri libegl-mesa0
fi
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

echo "==> binario y frontend"
install -m 0755 hwdash-server /usr/local/bin/hwdash-server
rm -rf /usr/local/share/hwdash/web
install -d /usr/local/share/hwdash /usr/local/lib/hwdash /etc/hwdash
cp -R web /usr/local/share/hwdash/web
install -m 0755 deploy/kiosk-session /usr/local/lib/hwdash/kiosk-session
install -m 0755 deploy/screen-daemon /usr/local/lib/hwdash/screen-daemon

echo "==> actualizador"
setup_updates deploy/hwdash-update deploy/release_signers hwdash-install

echo "==> kiosco: cursor invisible y Chromium sin traductor"
# Las pantallas táctiles USB se registran como puntero y Cage dibuja el
# cursor en el centro hasta el primer toque. Tema Xcursor con un cursor
# transparente de 1x1 (lo usa el servicio vía XCURSOR_THEME/XCURSOR_PATH).
C=/usr/local/share/hwdash/icons/hwdash-blank
install -d "$C/cursors"
printf '[Icon Theme]\nName=hwdash-blank\n' > "$C/index.theme"
printf '\130\143\165\162\020\000\000\000\000\000\001\000\001\000\000\000\002\000\375\377\030\000\000\000\034\000\000\000\044\000\000\000\002\000\375\377\030\000\000\000\001\000\000\000\001\000\000\000\001\000\000\000\000\000\000\000\000\000\000\000\000\000\000\000\000\000\000\000' > "$C/cursors/default"
for n in left_ptr arrow pointer text; do ln -sf default "$C/cursors/$n"; done
# Cage 0.2 no lee XCURSOR_THEME: carga el tema «default» de XCURSOR_PATH.
ln -sfn hwdash-blank /usr/local/share/hwdash/icons/default
# Política gestionada: el flag --disable-features=Translate ya no basta en
# versiones recientes de Chromium.
install -d /etc/chromium/policies/managed
install -m 0644 deploy/chromium-policy.json /etc/chromium/policies/managed/hwdash.json

echo "==> configuración (no se sobrescribe si ya existe)"
[ -f /etc/hwdash/server.toml ] || install -m 0644 deploy/server.toml /etc/hwdash/server.toml
[ -f /etc/hwdash/server.env ] || install -m 0600 deploy/server.env /etc/hwdash/server.env
[ -f /etc/hwdash/kiosk.env ] || install -m 0644 deploy/kiosk.env /etc/hwdash/kiosk.env

echo "==> usuario del kiosco"
if ! id hwdash-kiosk >/dev/null 2>&1; then
  useradd --system --create-home --home-dir /var/lib/hwdash-kiosk --shell /usr/sbin/nologin hwdash-kiosk
fi
for g in video render input; do
  getent group "$g" >/dev/null && usermod -aG "$g" hwdash-kiosk
done

echo "==> systemd"
install -m 0644 deploy/pam-hwdash-kiosk /etc/pam.d/hwdash-kiosk
install -m 0644 deploy/hwdash-server.service /etc/systemd/system/hwdash-server.service
install -m 0644 deploy/hwdash-kiosk.service /etc/systemd/system/hwdash-kiosk.service
systemctl daemon-reload
systemctl enable hwdash-server.service hwdash-kiosk.service
# Reinstalación: aplicar el binario y las units nuevas sin reiniciar la Pi.
systemctl restart hwdash-server.service
systemctl try-restart hwdash-kiosk.service
systemctl set-default graphical.target

echo "==> verificación"
# hwdash-update restaura el binario anterior si esto falla.
i=0
until curl -fsS -o /dev/null --max-time 2 http://127.0.0.1:8080/api/health; do
  i=$((i + 1))
  if [ "$i" -ge 20 ]; then
    echo "hwdash-server no responde en 127.0.0.1:8080 (journalctl -u hwdash-server -b)." >&2
    exit 1
  fi
  sleep 1
done
echo "hwdash-server responde."

echo
echo "Listo. Edita /etc/hwdash/server.toml (IP del equipo) y reinicia: sudo reboot"
echo "Logs: journalctl -u hwdash-server -u hwdash-kiosk -f"
