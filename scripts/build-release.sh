#!/usr/bin/env bash
# Compila paquetes sin contactar ni modificar equipos remotos.
# Uso: scripts/build-release.sh [--platforms LISTA] [--sign | --no-sign]
# LISTA: pi,windows,linux-arm64,linux-x86_64,openwrt-arm64,macos
# Por defecto: todas las plataformas disponibles en el host, sin firma.
set -euo pipefail
cd "$(dirname "$0")/.."

PLATFORMS=pi,windows,linux-arm64,linux-x86_64,openwrt-arm64
if [ "$(uname -s)" = Darwin ]; then PLATFORMS=$PLATFORMS,macos; fi
SIGN=0
while [ $# -gt 0 ]; do
  case "$1" in
    --platforms)
      [ $# -ge 2 ] && [ -n "$2" ] || { echo 'Falta la lista de plataformas.' >&2; exit 2; }
      PLATFORMS=$2; shift 2 ;;
    --sign) SIGN=1; shift ;;
    --no-sign) SIGN=0; shift ;;
    -h|--help) sed -n '2,5p' "$0"; exit 0 ;;
    *) echo "Opción desconocida: $1" >&2; exit 2 ;;
  esac
done
case "$PLATFORMS" in ,*|*,|*,,*) echo 'Lista de plataformas inválida.' >&2; exit 2 ;; esac
IFS=, read -r -a PACKAGES <<< "$PLATFORMS"
for pkg in "${PACKAGES[@]}"; do
  case "$pkg" in
    pi|windows|linux-arm64|linux-x86_64|openwrt-arm64) ;;
    macos) [ "$(uname -s)" = Darwin ] || { echo 'macos requiere compilar en macOS.' >&2; exit 2; } ;;
    *) echo "Plataforma desconocida: $pkg" >&2; exit 2 ;;
  esac
done
if [ "$SIGN" = 1 ]; then
  KEY=${HWDASH_SIGNING_KEY:-$HOME/.config/hwdash/release_key}
  SIGNERS=${HWDASH_RELEASE_SIGNERS:-deploy/release_signers}
  [ -f "$KEY" ] && [ -s "$SIGNERS" ] || { echo 'Falta la clave privada o el archivo de firmantes; consulta docs/releases.md.' >&2; exit 1; }
else
  SIGNERS=${HWDASH_RELEASE_SIGNERS:-deploy/release_signers}
fi
# Sólo comprobar Windows si se solicita ese paquete.
if [[ ",$PLATFORMS," == *,windows,* ]]; then
  for f in deploy/windows/*.ps1; do
    head -c3 "$f" | od -An -tx1 | grep -q "ef  *bb  *bf" || { echo "ERROR: $f debe guardarse como UTF-8 con BOM" >&2; exit 1; }
  done
fi
HWDASH_BUILD=${HWDASH_BUILD:-$(git describe --always --dirty --abbrev=7 2>/dev/null || echo dev)}
export HWDASH_BUILD
echo "==> build $HWDASH_BUILD ($PLATFORMS)"
mkdir -p dist
for pkg in "${PACKAGES[@]}"; do
  echo "==> $pkg"
  # Sólo limpiar el paquete solicitado; conservar las otras plataformas.
  rm -rf "dist/$pkg"
  mkdir -p "dist/$pkg"
  case "$pkg" in
    macos)
      cargo build --release --locked -p hwdash-agent
      cp target/release/hwdash-agent dist/macos/
      cp deploy/macos/* dist/macos/ ;;
    *)
      case "$pkg" in
        pi) CRATE=hwdash-server; TARGET=aarch64-unknown-linux-gnu ;;
        linux-arm64) CRATE=hwdash-agent; TARGET=aarch64-unknown-linux-gnu ;;
        linux-x86_64) CRATE=hwdash-agent; TARGET=x86_64-unknown-linux-gnu ;;
        windows) CRATE=hwdash-agent; TARGET=x86_64-pc-windows-gnu ;;
        openwrt-arm64) CRATE=hwdash-agent; TARGET=aarch64-unknown-linux-musl ;;
      esac
      docker run --rm --platform linux/arm64 \
        -v "$PWD":/src -w /src \
        -v hwdash-cargo-registry:/usr/local/cargo/registry \
        -e CARGO_TARGET_DIR=/src/target/docker -e HWDASH_BUILD -e TARGET="$TARGET" -e CRATE="$CRATE" \
        rust:1-bullseye bash -euc '
          case "$TARGET" in
            x86_64-pc-windows-gnu)
              apt-get update -qq
              apt-get install -y -qq gcc-mingw-w64-x86-64 >/dev/null ;;
            x86_64-unknown-linux-gnu)
              apt-get update -qq
              apt-get install -y -qq gcc-x86-64-linux-gnu libc6-dev-amd64-cross >/dev/null
              export CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER=x86_64-linux-gnu-gcc ;;
            aarch64-unknown-linux-musl)
              export CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_LINKER=rust-lld ;;
          esac
          rustup target add "$TARGET" >/dev/null
          cargo build --release --locked -p "$CRATE" --target "$TARGET"
        '
      case "$pkg" in
        pi)
          npm --prefix web ci --no-fund --no-audit
          npm --prefix web run build
          cp "target/docker/$TARGET/release/hwdash-server" dist/pi/
          cp -R web/dist dist/pi/web
          cp -R deploy/pi dist/pi/deploy ;;
        windows)
          docker run --rm --platform linux/arm64 \
            -v "$PWD/sensors":/src -w /src -v hwdash-nuget:/root/.nuget/packages \
            mcr.microsoft.com/dotnet/sdk:10.0 dotnet publish -p:RestoreLockedMode=true -c Release -o /src/bin/publish
          cp "target/docker/$TARGET/release/hwdash-agent.exe" dist/windows/
          cp sensors/bin/publish/hwdash-sensors.exe dist/windows/
          cp deploy/windows/* dist/windows/ ;;
        openwrt-arm64)
          cp "target/docker/$TARGET/release/hwdash-agent" dist/openwrt-arm64/
          cp deploy/openwrt/* dist/openwrt-arm64/ ;;
        linux-*)
          cp "target/docker/$TARGET/release/hwdash-agent" "dist/$pkg/"
          cp deploy/linux/* "dist/$pkg/" ;;
      esac ;;
  esac
  case "$pkg" in
    pi) UPDATE_DIR=dist/pi/deploy ;;
    linux-*|macos) UPDATE_DIR=dist/$pkg ;;
    *) UPDATE_DIR= ;;
  esac
  if [ -n "$UPDATE_DIR" ]; then
    cp deploy/common/hwdash-update "$UPDATE_DIR/hwdash-update"
    cp "$SIGNERS" "$UPDATE_DIR/release_signers"
  fi
  cp LICENSE THIRD_PARTY_NOTICES.md THIRD_PARTY_LICENSES.txt "dist/$pkg/"
  if [ "$SIGN" = 1 ] && [ "$pkg" != windows ]; then
    case "$pkg" in
      pi) PLATFORM=linux-arm64; INSTALLER=deploy/install.sh; BIN=hwdash-server; SERVICE=hwdash-server ;;
      macos) PLATFORM=macos-$(uname -m); INSTALLER=install-agent.sh; BIN=hwdash-agent; SERVICE=com.hwdash.agent ;;
      *) PLATFORM=$pkg; INSTALLER=install-agent.sh; BIN=hwdash-agent; SERVICE=hwdash-agent ;;
    esac
    scripts/sign-package.sh "dist/$pkg" "$PLATFORM" "$INSTALLER" "/usr/local/bin/$BIN" "$SERVICE"
    # Verificar también que la clave usada está autorizada por los firmantes.
    ssh-keygen -Y verify -f "$SIGNERS" -I hwdash-release -n hwdash-release \
      -s "dist/$pkg/manifest.sig" < "dist/$pkg/manifest" >/dev/null
  fi
  if [ "$pkg" = windows ]; then
    if [ "$SIGN" = 1 ]; then
      echo 'Windows: paquete sin firma Authenticode; instalación manual o por SSH.'
    fi
    rm -f dist/hwdash-agent-windows.zip
    (cd dist && zip -qr hwdash-agent-windows.zip windows)
  fi
done
if [ "$SIGN" = 0 ]; then
  echo 'Paquetes SIN FIRMA: instalación manual; hwdash-update los rechazará.'
fi
echo '==> listo en dist/'
