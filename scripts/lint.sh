#!/usr/bin/env bash
# Clippy for every crate. The app crate still has style warnings, so only the lint groups that
# find mistakes stop it. All other crates must be free of warnings. Arguments go to cargo.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
app=(oculum oculum-web)
others=()
for manifest in crates/*/Cargo.toml; do
  name=$(sed -n 's/^name = "\(.*\)"$/\1/p' "$manifest" | head -1)
  [[ " ${app[*]} " == *" $name "* ]] || others+=(-p "$name")
done
mistakes=(-A warnings -D clippy::correctness -D clippy::suspicious)
status=0
cargo clippy "$@" --locked "${others[@]}" --all-targets --keep-going -- -D warnings || status=1
cargo clippy "$@" --locked -p oculum --all-targets -- "${mistakes[@]}" || status=1
cargo clippy "$@" --locked -p oculum-web --target wasm32-unknown-unknown -- "${mistakes[@]}" || status=1
exit $status
