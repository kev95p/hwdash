#!/bin/bash
# Checks locales; no despliega ni contacta equipos monitorizados.
set -euo pipefail

windows=false
linux=false
usage() { echo "Uso: ./scripts/verify.sh [--windows] [--linux]"; }
for arg in "$@"; do
  case "$arg" in
    --windows) windows=true ;;
    --linux) linux=true ;;
    --help|-h)
      usage
      echo "Requiere dependencias del frontend instaladas con npm --prefix web ci."
      echo "--windows/--linux: Clippy de las ramas cfg(windows)/cfg(linux) del agente"
      echo "(necesitan rustup target add x86_64-pc-windows-msvc / x86_64-unknown-linux-gnu)."
      exit 0
      ;;
    *) echo "Opción desconocida: $arg" >&2; usage >&2; exit 2 ;;
  esac
done

cd "$(dirname "$0")/.."
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
if [ "$windows" = true ]; then
  cargo clippy -p hwdash-agent --target x86_64-pc-windows-msvc --locked -- -D warnings
fi
if [ "$linux" = true ]; then
  cargo clippy -p hwdash-agent --target x86_64-unknown-linux-gnu --all-targets --locked -- -D warnings
fi
npm --prefix web run build
