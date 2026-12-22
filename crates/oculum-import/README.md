# oculum-import

Builds the anatomy files in `apps/web/anatomy` and the regional pack from their original open
datasets. It is a tool for maintainers and not part of the app.
[ATTRIBUTION.md](../../apps/web/anatomy/ATTRIBUTION.md) has the sources and licences.

## Rebuild everything

```sh
export OCULUM_IMPORT_CACHE=.tmp/import   # optional: finished parts are kept here
alias import='cargo run --release -p oculum-import --'

import build Startup.blend isa_BP3D_4.0_obj_99.zip VH_F_United.glb apps/web report.tsv
import check apps/web
import voxels apps/web
import landmarks apps/web crates/oculum/src/body/landmarks/anchors.rs
import sources apps/web
```

Run them in this order: each step reads what the ones before it wrote. `build` also makes the
overviews. The first one takes about half an hour on four cores. With the cache, a later build only repeats changed parts.

These do not depend on the meshes. They download their originals into the given folder once and
accept them only with the pinned SHA-256:

```sh
import sections  downloads/vhp  apps/web
import archive   downloads/gray apps/web crates/oculum/src/body/archive/sources.rs
import volumes   downloads/ct   apps/web crates/oculum/src/body/volumes/points.rs
import mr-eye    downloads/mr   apps/web
import regions   <hra-regions folder> isa_BP3D_4.0_obj_99.zip apps/web
```

## Correct a part

[`data/parts.tsv`](data/parts.tsv) has one line per part: id, name, recipe and, where it differs from
the original, why. The recipe language is described at the top of [`src/recipe.rs`](src/recipe.rs).

1. Change the line.
2. Look at the result, alone or with its neighbours:
   `import try <the three originals> ZA-1-511,ZA-0-57 "-0.095,0.05,-0.035,0.06" "-1.57,0" out.png`
   (centre and half height in metres, then yaw and pitch in radians).
3. Rebuild and run `check`.

`import view apps/web "=Right femur|layer:2" ...` draws parts of a finished build in the same way.

## Things to know

- **Poses differ.** Z-Anatomy started from BodyParts3D, then moved and resized most regions. A part taken
  from BodyParts3D needs its region, as in `bp3d FJ1511@hand.r`. The region table in `recipe.rs` names the
  parts that both have.
- **Names in Z-Anatomy can be wrong.** Compare position and shape with a textbook. The notes in `parts.tsv`
  record what was found.
- **Builds repeat.** The same originals and code give the same bytes. Compare two builds with `cmp` to see
  what a change in the code really changed. Raise `VERSION` in `src/pack.rs` when geometry code changes, or
  the cache returns old parts.
- **`check` is strict.** It tests sides, orientation, attachments, joints, valves, vessels, body size and
  the skin. What an original lacks is listed in `KNOWN` in `src/check.rs`, with the reason.
- **`sources` looks for strangers.** Every data file needs a licence entry in a pack, every part a line in
  `parts.tsv`. It also runs as a test. `build` refuses originals with another digest than in
  `detail/sources.json`.
- **`survey` also checks itself.** It fails if a vertex of the overview does not belong to its part.
- Detail is a distance in millimetres, set per system by `fineness` in `src/pack.rs`.
