# Import an atlas mesh

The app and the native tests use the same Rust mesh catalogue. A build discovers
`apps/web/packs/*/models.json` in `(order, folder)` order. `order: 0` is reserved for
the original catalogue and its global picking IDs. Additional packs use local
IDs. For example, put the following `models.json` in a new pack:

```json
{
  "schema": 1,
  "order": 10,
  "sources": [{
    "catalog": "parts.json",
    "credit": "ATTRIBUTION.md",
    "detail": true,
    "models": [
      {"slot":37, "layer":5, "file":"wall.mesh", "primary":true}
    ]
  }]
}
```

List the upstream licence, creator, source URL and adaptations in the credit
file. Use a unique slot from 37 through 60 for each file. A source may supply
several layers, with one file per layer. `visible_as` can map a source layer
to an existing visibility switch. `primary` includes the geometry wherever
that layer is visible. A `pack.json` alongside this manifest can also supply
display text, selectors, named groups and tissue settings.

`parts.json` is an ordered array of records with `id` (globally unique),
`name`, `conceptId`, `bounds` (two XYZ triples in metres), `layer`,
`vertexCount` and `indexCount`. X increases to the subject's left, Y upwards
and Z towards the front. Use the same `id` across releases to preserve saved
selections.

The `.mesh` file is a gzip stream. Store all vertices of the layer in
catalogue order, followed by all triangle indices in that same order.
The 24-byte little-endian vertex is three `f32` positions, four `i16`
normalised values (normal XYZ, tendon mask), then `u32` picking ID. The
picking ID is the part's 1-based position in **this source catalogue**
across all layers. Indices are `u32`, zero-based within this mesh file.
`surface` optionally names a gzip stream of four bytes per vertex:
ambient visibility, fat mask, contact and a zero spare byte. The default
record is `[255,0,0,0]`.

## Files, regions and priorities

A model is one slot: one bit in the app's visibility masks. Its geometry can be one file or
several, one per body region. Both forms are valid, and an old manifest still builds.

```json
{"slot":16, "layer":0, "primary":true, "files":[
  {"file":"detail/skeletal-trunk.mesh", "region":"trunk", "priority":0,
   "bytes":812345, "sha256":"…", "inflated":"…"},
  {"file":"detail/skeletal-hand.mesh", "region":"hand", "priority":2,
   "surface":{"file":"detail/skeletal-hand.surface", "bytes":1234, "sha256":"…", "inflated":"…"}}
]}
```

- Give a model either `file` or `files`, not both.
- In a split model every catalogue part has a `region`, and each region has exactly one file.
  A file holds its parts in catalogue order. Its indices start at 0 within that file.
- Regions: `head` (with neck), `trunk`, `heart`, `arm`, `hand`, `leg`, `foot`, and `body` for an
  undivided model.
- `priority` 0 loads first. Compare it across all models of the current view. An undivided model has 1.
- `composites` lists the files that carry their own part table (OCS1): slots 61 to 63.
- `bytes` is the download size. `sha256` covers the shipped file, `inflated` its unpacked content.
  `oculum-import manifest apps/web` writes all three. The build fails if a size is wrong,
  `cargo test` fails if a digest is.

In Rust:

| Item | Use |
|---|---|
| `FILES` | Every mesh download with `slot`, `region`, `priority`, sizes and part table |
| `Model::files()` | The files of one slot |
| `File::layout()` | Byte ranges and draw ranges of one file on its own |
| `Model::join()` | All files of a slot as one buffer, for a loader that draws a slot at once |
| `Asset::verify()` | Whether a downloaded buffer, packed or unpacked, is the file this build expects |
| `COMPOSITES`, `asset(path)` | Slots 61 to 63, and look-up by path |

Run `cargo test -p oculum-mesh` to check the imported vertex ranges, part
IDs, indices and sidecars. `scripts/web.sh build` packages the assets. New
files load on demand; rebuild the optional survey meshes when changing the
original part order. The loader does not include add-on geometry in a
survey unless it has explicitly been baked into that survey.

## Composing a view

The geometry pack contains examples of `mesh_groups` (named sets of stable
part IDs), `mesh_views` (cameras in metres) and `tissues` (material rules).
For a system camera, use its system key or `key:female` for an alternative
framing. `include` lists group keys to add, `hide` lists individual IDs to
omit until highlighted, and `min_width` reserves the specified width in
metres on portrait displays. A `mesh_overlaps` row names one `whole` and one
`detail` part. Rendering prefers the whole unless the detail is selected.

For a close-up within an organ, see `apps/web/packs/zoom-lung/pack.json`.
An `atlas_organ_rails` section with `requires_group` applies to a selection
containing every member of that group. A row with `to: "station"` opens the
`mesh_stations` record with the same key. `groups` are combined, optionally
filtered to the listed numeric `layers`. `angles` are yaw and pitch in
radians. `half` is the camera's vertical half-extent. The default centre is
the centre of the combined bounds. Keep titles and study text in `text/en.json`.

Run `python3 scripts/survey.py` after changing the primary geometry, and
`python3 scripts/survey.py --context` when the `lung:context` membership or
geometry changes. Copy the verified `.mesh` outputs from `.tmp/survey/` to
`apps/web/anatomy/` and run `python3 scripts/gen_blocks_manifest.py`.
