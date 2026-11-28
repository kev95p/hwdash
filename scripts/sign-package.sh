#!/usr/bin/env bash
# Escribe el manifiesto de un paquete de dist/ y lo firma con la clave de
# publicación (ssh-keygen -Y, espacio de nombres «hwdash-release»).
#
#   scripts/sign-package.sh <carpeta> <plataforma> <instalador> <binario-destino> <servicio>
#
# hwdash-update (deploy/common) sólo instala paquetes cuyo manifiesto esté
# firmado por una clave de deploy/release_signers y cuyos ficheros coincidan
# con los SHA256 listados. Clave: $HWDASH_SIGNING_KEY o
# ~/.config/hwdash/release_key (créala con: ssh-keygen -t ed25519 -C hwdash-release
# -f ~/.config/hwdash/release_key y copia la pública a deploy/release_signers).
set -euo pipefail

[ $# -eq 5 ] || { sed -n '2,12p' "$0"; exit 2; }
DIR=$1 PLATFORM=$2 INSTALLER=$3 TARGET=$4 SERVICE=$5
KEY=${HWDASH_SIGNING_KEY:-$HOME/.config/hwdash/release_key}
BUILD=${HWDASH_BUILD:-dev}

[ -f "$KEY" ] || { echo "Falta la clave de firma: $KEY. Usa --no-sign en build-release.sh para una compilación local." >&2; exit 1; }
[ -f "$DIR/$INSTALLER" ] || { echo "Falta $DIR/$INSTALLER" >&2; exit 1; }

cd "$DIR"
rm -f manifest manifest.sig
TMP=$(mktemp)
trap 'rm -f "$TMP"' EXIT
{
  echo "hwdash-package 1"
  echo "platform=$PLATFORM"
  echo "build=$BUILD"
  echo "installer=$INSTALLER"
  echo "target=$TARGET"
  echo "service=$SERVICE"
  find . -type f ! -name manifest ! -name manifest.sig | sed 's|^\./||' | LC_ALL=C sort |
    while read -r f; do
      case "$f" in *[!A-Za-z0-9._/-]*) echo "Nombre de fichero no admitido en un paquete: $f" >&2; exit 1 ;; esac
      echo "sha256 $(shasum -a 256 "$f" | cut -d' ' -f1) $f"
    done
} > "$TMP"
mv "$TMP" manifest
chmod 0644 manifest
ssh-keygen -Y sign -q -f "$KEY" -n hwdash-release manifest
echo "firmado: $DIR ($PLATFORM, build $BUILD, $(grep -c '^sha256 ' manifest) ficheros)"
