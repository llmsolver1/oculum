#!/usr/bin/env bash
# Makes the small pictures of the lists again.
#   scripts/lists.sh [PNG_DIR]            after a change of a model
#   scripts/lists.sh --lists [PNG_DIR]    after a change of a list or a colour: compiles the app
set -euo pipefail
cd "$(dirname "$0")/.."
if [ "${1-}" = --lists ]; then
  shift
  OCULUM_WRITE=1 cargo test -q -p oculum --lib the_recipe_of_the_pictures
fi
cargo run -q --release -p oculum-lists -- "$@"
