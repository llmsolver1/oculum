#!/usr/bin/env bash
# Clippy for every crate of ours, not for the vendored ones. The app and the tools that make its
# scenes still have style warnings, so only the lint groups that find mistakes stop them. All
# other crates must be free of warnings, except for the hint to write `as_chunks` where
# `chunks_exact` does the same. Arguments go to cargo.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
loose=(oculum oculum-bake oculum-inspect oculum-preview)
strict=()
for manifest in crates/*/Cargo.toml; do
  name=$(sed -n 's/^name = "\(.*\)"$/\1/p' "$manifest" | head -1)
  [[ " ${loose[*]} " == *" $name "* ]] || strict+=(-p "$name")
done
mistakes=(-A warnings -D clippy::correctness -D clippy::suspicious)
status=0
cargo clippy "$@" --locked "${strict[@]}" --all-targets --no-deps --keep-going -- -D warnings -A clippy::chunks_exact_to_as_chunks || status=1
cargo clippy "$@" --locked "${loose[@]/#/-p}" --all-targets --no-deps --keep-going -- "${mistakes[@]}" || status=1
cargo clippy "$@" --locked -p oculum-web --target wasm32-unknown-unknown --no-deps -- "${mistakes[@]}" || status=1
exit $status
