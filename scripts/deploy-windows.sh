#!/usr/bin/env bash
# Instala o actualiza hwdash-agent en un equipo Windows por SSH.
#   ./scripts/deploy-windows.sh <host-ssh> [argumentos de install-agent.ps1]
# Ejemplos:
#   ./scripts/deploy-windows.sh pc-ejemplo
#   ./scripts/deploy-windows.sh usuario@192.168.1.50 -Token "mi-token"
# Requisitos en Windows: OpenSSH Server y un usuario administrador (las
# sesiones SSH de administradores ya van elevadas).
# Genera antes los binarios con ./scripts/build-release.sh.
set -euo pipefail
cd "$(dirname "$0")/.."
host="${1:?uso: $0 <host-ssh> [args de install-agent.ps1]}"
shift
[ -f dist/windows/hwdash-sensors.exe ] || { echo "Falta dist/windows: ejecuta ./scripts/build-release.sh"; exit 1; }

# Asegurar que el paquete a copiar es el actual (los .ps1 deben llevar BOM).
head -c3 dist/windows/install-agent.ps1 | od -An -tx1 | grep -q "ef  *bb  *bf" || { echo "dist/windows desactualizado: ejecuta build-release.sh"; exit 1; }

remote_dir='hwdash-install'
echo "==> copiando paquete a $host:~/$remote_dir"
# Expansión en el cliente a propósito: se envía la ruta ya construida.
# shellcheck disable=SC2029
ssh "$host" "if exist %USERPROFILE%\\$remote_dir rmdir /s /q %USERPROFILE%\\$remote_dir"
scp -q -r dist/windows "$host:$remote_dir"

echo "==> ejecutando el instalador"
# shellcheck disable=SC2029
ssh "$host" "powershell -NoProfile -ExecutionPolicy Bypass -File %USERPROFILE%\\$remote_dir\\install-agent.ps1 $*"
