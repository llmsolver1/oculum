#!/usr/bin/env bash
# Short names for the web build.
#   scripts/web.sh dev            fast build into apps/web/dist
#   scripts/web.sh build          release build, the one that is published
#   scripts/web.sh serve [port]   serve apps/web/dist on this computer (default 5199)
# OCULUM_OUT changes the folder. Other options go to scripts/build.ts.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
export PATH="$HOME/.cargo/bin:$PATH"
out=${OCULUM_OUT:-apps/web/dist}
command=${1:-dev}
shift || true
case "$command" in
  dev) exec bun scripts/build.ts dev --out "$out" "$@" ;;
  build) exec bun scripts/build.ts release --out "$out" "$@" ;;
  serve) exec cargo run --release -q -p oculum-serve -- "${1:-5199}" "$out" "${@:2}" ;;
  *) echo "usage: scripts/web.sh [dev|build|serve] [options]" >&2; exit 2 ;;
esac
