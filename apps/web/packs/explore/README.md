# Adding a ladder

Use the heart in `pack.json` as a working example. A new pack lives in a sibling
folder with `pack.json` and `text/en.json`. The build embeds the metadata and
localised text. Once the first body is visible, the web app preloads the
corresponding `scenes/*.wgsl`, prioritising the selected system. All levels of
one chain share one shader. Rebuild the app to pick up changes.

1. To supply a new shader, put its WGSL in `scenes/<stem>.wgsl`. The shader key is
   `<folder>:<stem>`. The shared marcher (`crates/oculum/src/body/zoom/common.wgsl`)
   calls `sdf`, `paint` and `tint`. In `tint`, `background_ray` gives the
   current viewing direction for an optional surrounding environment.
   Declare the key in `explore_shaders`, with
   `scenes` in zero-based `sdf` scene order (one scene can use `default`) and
   `materials` mapping each name to its positive `paint` case number. Include
   the source in the pack's licence. To reuse an existing shader just reference
   its key and list its pack in `requires`.
2. Add an `explore_chains` item with a unique `key`, `organ`, `shader`, `target`
   and ordered `levels`. For example, `"target": {"layer": 7, "stems": ["lung"]}`
   offers the ladder for a respiratory structure with a title or part name
   containing a word starting with `lung`. Omit `stems` to match the layer.
   `also` lists other layer indexes, `exclude` blocks word prefixes and `priority`
   breaks ties. At equal priority a matching stem beats a whole-layer rule.
   The first level title labels the reading-card link.
3. Give each level a local key, title, body, scene name, resting `camera`
   (angles in radians, distance and look point in scene units), `dive` point,
   `span_m` and ordered `parts` with material names. For a mesh section add
   `cut` (plane is the side removed, e.g. `"-z"`) and define the chain's
   `cut_parts` selectors. Selectors append primary parts in catalogue order,
   ignoring duplicates. Each selector matches its layers and any of its rules.
4. Put prose in `text/en.json`; reference it as `"@<pack>.<item>.<field>"`.
   An optional `diagram` links to an `explore_diagrams` key. Diagram pages
   name a built-in `drawing` and list `hotspots` in marker order. A hotspot's
   key names a drawing anchor, or `at: [x, y]` specifies a point in the 640 × 420 frame.
5. Put `dive` on the visible surface of the structure the reader will visit
   next. For a section use offsets from `cut.centre` in units of `cut.half`
   along the atlas axes. For an unrelated site or change of orientation use
   `"crossfade": true` on the level being left. A `guide` defaults to a short
   dissolve between lessons. A registered `child_scale` enables a continuous
   flight in a guide as well.
   To show a child specimen in place in the parent, give the parent a
   `child_scale` between 0.01 and 1. In `sdf`, map a parent position `p` to
   `(p - parent.dive) / parent.child_scale + child.camera.look` and multiply
   the child's distance by `parent.child_scale` before taking the union. Both
   cameras follow this mapping during a flight and its reverse. See the
   retinal neuron and the embedded cardiac muscle samples.
6. To connect a branch, add `branches` with chain keys. A `mesh_entries` row
   can use `jump: [chain, level]` to open a teaching scene directly. Its
   `parts` provide the system preview. A mesh row can name a following mesh
   entry with `next`. See the regional and visual clinic packs for examples.
7. For a registered image in a guide, supply a square JPEG no larger than
   2048 × 2048 under `plates/` in its shader pack. Set `photograph` to the file
   stem, include the image licence and source, and give every part a `landmark`
   of `[x, y, radius]` in fractions of the image side from the upper left.
   The rail, image hit test, panning and magnification use these coordinates.
8. For eye routes, `sites` maps each level key to a `zoom::location::Site`.
   The orientation strip follows this value independently of the camera.
   The missing-spot example uses `choose_field` on the right-eye chart, with
   four rows in upper right, upper left, lower right, lower left order. With
   `follows_field` the positive x/y magnitudes of `dive` are reflected into
   the opposite retinal quadrant. The field signs are in slots 34–35 of the
   shared shader. The guide's `sources` text key selects its credit section.
9. Both the Rune fragment pass and the interruptible compute pass call
   `scene_colour` with the same full-image coordinates. Keep derivatives and
   fragment-only operations out of `sdf`, `paint` and `tint`. Use `T()` for
   tissue motion. Camera pan occupies slots 36–37. Slot 59 enables material
   readback for annotations. Slots 60–63 are reserved
   for full image size, first row and row count during compute rendering.
10. A numbered hypothesis can use an optional positive `mechanism` number
    on a part. Give it its own name and note. Its `material` refers to an
    anatomical part already shown in this level. The rail groups hypotheses
    separately, and bookmarks retain the number even when several hypotheses
    highlight one surface. For annotations use material IDs 1–255.
11. Anything that follows the heart or the breath reads the shared clock instead of
    `T()`: `pulse(delay)` for an arterial pressure wave, `breathing()` for the
    fill of the lungs, and slots 39 to 54 for the cardiac cycle (table at the top
    of `common.wgsl`, values from `crates/oculum-physiology`). A level can name
    the phase it shows without motion: `"still": "filling"` or `"ejection"`.

From the repository root run `cargo run -p oculum-wgslcheck` to validate all
scene sources with the marcher and `cargo test -p oculum body::zoom` to check
the chain, scene and material references. Run the full suite before shipping.
