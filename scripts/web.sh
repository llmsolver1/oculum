#!/usr/bin/env bash
# OCULUM web workflow wrapper (mirrors anomalyco/opencode-rune: Rust -> wasm32 -> wasm-bindgen -> static folder).
#   scripts/web.sh dev            fast unoptimized wasm build into apps/web/dist
#   scripts/web.sh build          release size build into apps/web/dist
#   scripts/web.sh speed          production speed build (requires wasm-opt)
#   scripts/web.sh serve [port]   serve apps/web/dist with the Rust oculum-serve binary (default 5199)
#   scripts/web.sh dev --watch    build + serve with Rune's reload-on-change watcher
# Extra flags after dev/build are passed straight to Rune's scripts/web-build.sh.
set -euo pipefail
root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
cd "$root"
export PATH="$HOME/.cargo/bin:$PATH"
out=${OCULUM_OUT:-apps/web/dist}
copy_page() {
  # Independent CPU survey while the main WebGPU pipelines are starting.
  cargo build --locked --profile first -p oculum-first --target wasm32-unknown-unknown
  local target
  target=$(cargo metadata --no-deps --format-version 1 | python3 -c 'import json,sys; print(json.load(sys.stdin)["target_directory"])')
  cp "$target/wasm32-unknown-unknown/first/oculum_first.wasm" "$out/first.wasm"
  cp apps/web/first.js "$out/first.js"
  cp apps/web/index.html "$out/index.html"
  cp apps/web/render.js "$out/render.js"
  cp apps/web/vision.js "$out/vision.js"
  mkdir -p "$out/anatomy"
  cp apps/web/anatomy/*.mesh apps/web/anatomy/*.json apps/web/anatomy/ATTRIBUTION.md "$out/anatomy/"
  cp -r apps/web/anatomy/detail "$out/anatomy/"
  cp -r apps/web/anatomy/extras "$out/anatomy/"
  mkdir -p "$out/anatomy/"{archive,radiograph,volumes,scans,voxels}
  cp apps/web/anatomy/mr-*.bin "$out/anatomy/"
  cp apps/web/anatomy/voxels/{*.vox,README.md} "$out/anatomy/voxels/"
  cp apps/web/anatomy/archive/{*.idx,sources.tsv,README.md} "$out/anatomy/archive/"
  cp apps/web/anatomy/radiograph/{*.gray,README.md} "$out/anatomy/radiograph/"
  cp apps/web/anatomy/volumes/{*.ctz,*.bin,README.md,SHA256SUMS} "$out/anatomy/volumes/"
  cp apps/web/anatomy/scans/{*.bin,README.md} "$out/anatomy/scans/"
  cp -r apps/web/anatomy/{sections,exams} "$out/anatomy/"
  # Optional add-ons live beside their own manifests. Built-in text is compiled by Rust.
  for module in apps/web/packs/*/models.json; do
    [[ -f "$module" ]] || continue
    mkdir -p "$out/packs"
    cp -r "$(dirname "$module")" "$out/packs/"
  done
  for directory in apps/web/packs/*/scenes; do
    [[ -d "$directory" ]] || continue
    dest="$out/packs/$(basename "$(dirname "$directory")")/scenes"
    mkdir -p "$dest"
    cp "$directory"/*.wgsl "$dest/"
  done
  for directory in apps/web/packs/*/plates; do
    [[ -d "$directory" ]] || continue
    dest="$out/packs/$(basename "$(dirname "$directory")")/plates"
    mkdir -p "$dest"
    cp "$directory"/*.jpg "$dest/"
  done
  rm -f "$out/app.d.ts" "$out/app_bg.wasm.d.ts"
  python3 scripts/cache.py "$out"
}
case "${1:-dev}" in
  dev)
    shift || true
    scripts/web-build.sh oculum-web --dev --out "$out" "$@"
    copy_page
    ;;
  build)
    shift || true
    export RUSTFLAGS="${RUSTFLAGS:-} -C target-feature=+simd128 -C link-arg=-zstack-size=2097152"
    scripts/web-build.sh oculum-web --size --out "$out" "$@"
    copy_page
    ;;
  speed)
    shift
    # Keep fat LTO, a single codegen unit and abort-on-panic from the
    # release preset, but override both size-oriented optimization passes.
    export CARGO_PROFILE_RELEASE_OPT_LEVEL=3
    export RUSTFLAGS="${RUSTFLAGS:-} -C target-feature=+simd128 -C link-arg=-zstack-size=2097152"
    scripts/web-build.sh oculum-web --size --opt-level 3 --out "$out" "$@"
    copy_page
    ;;
  serve)
    shift || true
    port="${1:-5199}"
    if [[ ! -x target/release/oculum-serve && ! -x target/debug/oculum-serve ]]; then
      echo "building oculum-serve..." >&2
      cargo build --release -p oculum-serve >&2
    fi
    if [[ -x target/release/oculum-serve ]]; then
      exec target/release/oculum-serve "$port" "$out"
    else
      exec target/debug/oculum-serve "$port" "$out"
    fi
    ;;
  *)
    echo "usage: scripts/web.sh [dev|build|speed|serve] [extra flags]" >&2
    exit 2
    ;;
esac
