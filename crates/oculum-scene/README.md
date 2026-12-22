# oculum-scene

A rigged mesh scene: anatomy, implants and instruments that move, drawn with physically based
materials. The browser worker and the native preview tool use the same code and shaders.

| File | Holds |
|---|---|
| `format.rs` | `Scene`: parts, materials, joints, packed vertices. Read and write `.osc` files |
| `script.rs` | `Script`: the steps of a guide. `Script::frame` turns (step, time) into a `Frame` |
| `math.rs` | Vectors, quaternions, rigid transforms |
| `presets.rs` | Material values by key |
| `gpu/` | The renderer (feature `gpu`) |

## Conventions
- Units are millimetres. X points to the subject's left, Y up (proximal), Z to the front.
- In a right limb seen from the front, medial is +X.
- Triangles are counter-clockwise seen from outside. Every part is a closed surface.
- Vertices are stored in the rest pose. `joints` and `weights` move them.
- Procedural detail uses the **rest** position, so texture never slides when tissue moves.
- Time is in seconds and comes from the caller. Nothing here reads a clock.

## Rules for a scene
1. One set of numbers drives cuts, guides, implants and text. Never type a plane twice.
2. A part that is cut is stored as pieces that touch. A step hides or moves pieces.
3. Moving tissue is weighted between joints, so it stays attached at both ends.
4. `oculum-bake check` must pass: closed parts, no tissue outside the skin, tools in contact,
   every labelled part visible.

## Drawing
```rust
let renderer = Renderer::new(&device, &queue);          // returns at once
let mut gpu = renderer.upload(&device, &queue, &scene, &quality);
while gpu.feed(&queue, &scene, 1 << 20) < 1. {}         // a piece per call; spread it over frames

// Each tick:
renderer.poll(&device, &queue);                         // one piece of start-up or compiling
let frame = script.frame(&scene, step, time, None);
let view = View { camera: frame.camera.orbit(yaw, pitch, zoom, pan), ..view };
if let Some(mut job) = renderer.begin(&device, &gpu, &frame, &view) {
    while !job.step(&device, &queue).finished() {}      // or one step per tick
    let picture = job.output();
}
```
- **Nothing blocks.** `begin` returns `None` until the scene is uploaded and the shaders this
  picture needs are compiled. In the browser all pipelines use the asynchronous constructor.
- **`View::slice`** splits the work: `triangles` limits passes that only draw depth, `pixels` limits
  shaded tiles. Drop the job to cancel. `None` draws everything in one submission, which is
  cheaper in total. Both give the same picture.
- **One job at a time.** A new job stops the one before it (`Progress::stopped`). Its output texture
  is a different one, so the last finished picture stays valid until the next `begin`.
- **Still pictures.** When the pose, camera and size stay the same, pass `sample: 1, 2, 3 …`. Each
  adds a picture with other sub-pixel, shadow and occlusion offsets to an average. About 16 are enough.
  A changed view starts again by itself. `sample: 0` skips this work.
- **Labels.** With `ids: true`, `job.take_ids()` gives the id picture a little later.
  `IdMap::spots` finds an anchor per label, `Anchor` follows it while the scene moves, and
  `IdMap::pick` answers taps. See-through parts are ignored there.
- **Quality** is one struct: `Quality::DESKTOP`, `Quality::PHONE`, `Quality::LIGHT`, or your own.
- `fov` is vertical. In portrait, move the camera back to fit a wide subject.

## How a picture is made
1. Shadow map from the key light, fitted to what the camera sees.
2. Normals and depth at half size, then horizon-based ambient occlusion.
3. Depth, then shading with 4 samples per pixel, then the backdrop, then see-through parts from
   back to front (each writes its depth first, so only its nearest surface shows).
4. Diffusion of received light through tissue, at half size.
5. Glow, tone curve, grain, display encoding.

The studio is fixed to the camera: orbiting is like turning the subject in front of the lamps.
It is drawn and blurred for reflections once at start-up, as are the noise volumes.

`gpu/shaders/surface/` has one file per `Surface`. Each defines `detail`, which returns colour,
roughness and the slope of the relief at a rest position. Use `flow`, `cells`, `blobs` and `fibres`;
they fade out by themselves when a pattern becomes smaller than a pixel. `oculum-wgslcheck`
validates every combination.

What baked vertex values do: `open` darkens crevices, `thick` lets light through thin parts,
`wear` is cartilage loss, the dense rim of sawn bone, or blood on any other tissue.
