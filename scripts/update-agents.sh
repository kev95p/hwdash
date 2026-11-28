#!/usr/bin/env bash
# Actualiza hwdash en los equipos de un inventario local con un comando:
#
#   scripts/update-agents.sh [--hosts FICHERO] [--no-build] [--only pi,minipc,…]
#
#   1. Comprueba y compila una vez (verify.sh + build-release.sh, que firma
#      los paquetes con ~/.config/hwdash/release_key). --no-build usa dist/.
#   2. En paralelo, para cada equipo:
#      - Linux/macOS/Pi: copia el paquete firmado a ~/<staging> y ejecuta
#        `sudo -n /usr/local/lib/hwdash/hwdash-update ~/<staging>`, que verifica
#        la firma, instala y, si la verificación del instalador falla,
#        restaura la versión anterior. Sin contraseña gracias a la regla de
#        sudoers que crea el instalador la primera vez (instalación manual).
#      - Windows: scripts/deploy-windows.sh (vuelta atrás en install-agent.ps1).
#   3. Pregunta a la Pi qué compilación tiene cada equipo y lo resume.
#
# Logs completos de cada equipo en una carpeta temporal (se indica al final).
set -euo pipefail
cd "$(dirname "$0")/.."

BUILD_FIRST=1
ONLY=
HOSTS=${HWDASH_HOSTS_FILE:-deploy/hosts.local.conf}
while [ $# -gt 0 ]; do
  case "$1" in
    --no-build) BUILD_FIRST=0; shift ;;
    --hosts|--only)
      [ $# -ge 2 ] && [ -n "$2" ] || { echo "Falta el valor de $1." >&2; exit 2; }
      if [ "$1" = --hosts ]; then HOSTS=$2; else ONLY=",$2,"; fi
      shift 2 ;;
    -h|--help) sed -n '2,19p' "$0"; exit 0 ;;
    *) echo "Opción desconocida: $1" >&2; exit 2 ;;
  esac
done

[ -f "$HOSTS" ] || {
  echo "Falta el inventario: $HOSTS. Copia deploy/hosts.example.conf a deploy/hosts.local.conf y edítalo." >&2
  exit 2
}
# Validar TODO el inventario antes de compilar o contactar ningún equipo.
# Los campos se interpolan en rutas y comandos remotos: no admiten sintaxis shell.
python3 - "$HOSTS" <<'PY'
import re, sys
seen = set()
for number, line in enumerate(open(sys.argv[1]), 1):
    if not line.strip() or line.lstrip().startswith('#'):
        continue
    fields = line.split()
    valid = len(fields) == 4
    if valid:
        name, dest, pkg, stage = fields
        valid = bool(re.fullmatch(r'[A-Za-z0-9][A-Za-z0-9_-]*', name)) and name not in seen
        valid &= bool(re.fullmatch(r'(?:[A-Za-z0-9_][A-Za-z0-9_.-]*@)?[A-Za-z0-9][A-Za-z0-9_.-]*', dest))
        valid &= pkg in {'pi', 'windows', 'linux-x86_64', 'linux-arm64', 'macos', 'openwrt-arm64'}
        valid &= stage == '-' if pkg == 'windows' else bool(re.fullmatch(r'[A-Za-z0-9][A-Za-z0-9_-]*', stage))
        seen.add(name)
    if not valid:
        sys.exit(f'Inventario inválido en línea {number}; consulta deploy/hosts.example.conf.')
if not seen:
    sys.exit('Inventario vacío; añade al menos un equipo.')
PY

LOGDIR=$(mktemp -d "${TMPDIR:-/tmp}/hwdash-update.XXXXXX")
SSH=(ssh -o BatchMode=yes -o ConnectTimeout=10)

if [ "$BUILD_FIRST" = 1 ]; then
  echo "==> comprobaciones (verify.sh --linux --windows)"
  ./scripts/verify.sh --linux --windows > "$LOGDIR/verify.log" 2>&1 ||
    { echo "verify.sh falló: $LOGDIR/verify.log" >&2; exit 1; }
  echo "==> compilación y firma (build-release.sh)"
  ./scripts/build-release.sh --sign > "$LOGDIR/build.log" 2>&1 ||
    { echo "build-release.sh falló: $LOGDIR/build.log" >&2; exit 1; }
fi
EXPECTED=$(sed -n 's/^build=//p' dist/pi/manifest 2>/dev/null || true)
EXPECTED=${EXPECTED:-?}
echo "==> build $EXPECTED"

update_unix() { # nombre destino paquete staging
  local name=$1 dest=$2 pkg=$3 stage=$4
  if [ "$pkg" = openwrt-arm64 ]; then
    ./scripts/deploy-openwrt.sh "$dest"
    return
  fi
  [ -f "dist/$pkg/manifest.sig" ] || { echo "dist/$pkg sin firmar (¿falta la clave?)"; return 1; }
  "${SSH[@]}" "$dest" "rm -rf \"\$HOME/$stage\" && mkdir -p \"\$HOME/$stage\""
  # tar conserva permisos y no depende de cómo trate scp «dir/.».
  (cd "dist/$pkg" && COPYFILE_DISABLE=1 tar --no-xattrs -cf - .) | "${SSH[@]}" "$dest" "tar xf - -C \"\$HOME/$stage\""
  if ! "${SSH[@]}" "$dest" "sudo -n /usr/local/lib/hwdash/hwdash-update \"\$HOME/$stage\"" 2>&1; then
    echo "Si pide contraseña, falta la configuración inicial en $name: ejecuta una vez"
    echo "  ssh -t $dest 'sudo ~/$stage/$( [ "$pkg" = pi ] && echo deploy/install.sh || echo install-agent.sh)'"
    return 1
  fi
}

declare -a NAMES=()
while read -r name dest pkg stage; do
  case "$name" in "" | \#*) continue ;; esac
  [ -z "$ONLY" ] || [[ "$ONLY" == *",$name,"* ]] || continue
  NAMES+=("$name")
  (
    if [ "$pkg" = windows ]; then
      ./scripts/deploy-windows.sh "$dest"
    else
      update_unix "$name" "$dest" "$pkg" "$stage"
    fi
  ) > "$LOGDIR/$name.log" 2>&1 < /dev/null &
  echo "$!" > "$LOGDIR/$name.pid"
  echo "  · $name ($pkg) en marcha"
done < "$HOSTS"

[ "${#NAMES[@]}" -gt 0 ] || { echo "Ningún equipo seleccionado." >&2; exit 2; }

FAILED=0
echo "==> resultados"
for name in "${NAMES[@]}"; do
  if wait "$(cat "$LOGDIR/$name.pid")"; then
    printf '  %-14s OK\n' "$name"
  else
    FAILED=1
    printf '  %-14s ERROR (últimas líneas de %s):\n' "$name" "$LOGDIR/$name.log"
    tail -5 "$LOGDIR/$name.log" | sed 's/^/      /'
  fi
done

# Versión que ve la Pi de cada equipo (tras reconectar).
PI=$(awk '!/^[[:space:]]*#/ && $3 == "pi" {print $2; exit}' "$HOSTS")
if [ -n "$PI" ]; then
  echo "==> versiones vistas por la Pi (esperada: $EXPECTED)"
  # La Pi puede estar reiniciando su servidor y los agentes reconectando:
  # reintentar hasta que responda y no quede nadie «connecting» (máx. 30 s).
  STATE=
  for _ in $(seq 1 15); do
    sleep 2
    STATE=$("${SSH[@]}" "$PI" 'curl -fsS --max-time 3 http://127.0.0.1:8080/api/state' 2>/dev/null || true)
    [ -n "$STATE" ] && ! grep -q '"status":"connecting"' <<< "$STATE" && break
  done
  printf '%s' "$STATE" |
    python3 -c '
import json, sys
d = json.load(sys.stdin)
exp = sys.argv[1]
print("  %-14s %s" % ("servidor", d.get("build", "?")))
for s in d["sources"]:
    smp = (s.get("latest") or {}).get("sample") or {}
    host = smp.get("host") or {}
    agent = host.get("agent") or "?"
    build = agent.split("+", 1)[1] if "+" in agent else "(sin versión)"
    mark = "" if build == exp else "  <- distinta"
    name = (host.get("name") or s["source"]["label"])[:14]
    print("  %-14s %-12s %s%s" % (name, s["status"], build, mark))
' "$EXPECTED" || echo "  (no se pudo consultar la Pi)"
fi
echo "Logs: $LOGDIR"
exit "$FAILED"
