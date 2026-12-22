# oculum-scene

A rigged mesh scene: anatomy, implants and instruments that move, drawn with physically based
materials. The browser worker and the native preview tool use the same code and shaders.

| File | Holds |
|---|---|
| `format.rs` | `Scene`: parts, materials, joints, packed vertices. Read and write `.osc` files |
| `script.rs` | `Script`: the steps of a guide. `Script::frame` turns (step, time) into a `Frame` |
| `math.rs` | Vectors, quaternions, rigid transforms |
| `presets.rs` | Material values by key |
| `spray.rs` | Bone chips and droplets thrown from a tool |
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

## Movement
- **Joints.** A `Key` turns a joint about its pivot and shifts it. `stretch: [x, y, z]` first scales it about
  the pivot, along the joint's own axes (`Joint::axes`; the scene axes when left out). Children inherit
  everything. For a wall that thickens as it squeezes, tie its outer surface to one joint and its inner
  surface to another that shrinks more. A scene can have 64 joints.
- **Poses.** `Frame::joints` holds one `Affine` per joint. Use `apply` for points, `normal` for normals,
  `direction` for tangents and `undo` to go back to the rest pose. Tissue between joints blends without
  losing volume at a bend.
- **Flow.** `Step::flow` gives `(time, mm)` keys for parts with `Surface::Blood` or `Surface::Fluid`: how far the
  pattern has travelled along the tangents. It rests while the value rests. In a loop it must travel a whole number of
  `FLOW_PERIOD` (20 mm), or it jumps at the restart; `Script::problems` reports that. Blood gets ripples only above
  about 90 mm/s (`Frame::pace`), and is calm below.
- **Camera.** `Step::shots` moves the camera through `(t, eye, target, fov)`: smooth, at rest at both ends, never
  past a key. Two equal shots hold it still. Orbit, pan and zoom apply on top of `Frame::camera`; do not use
  `Step::camera` for drawing.
- **Fades.** `Step::fades` dissolves shown parts and brings them back, eased between `(time, opacity)` keys.
  Give the parts of one layer the same keys: pieces of one material with one opacity are drawn as a single
  layer. A fading part takes its shadow and occlusion with it, and keeps its own colour on the way. Only the parts in
  `Step::ghost` look like clear glass; `Frame::glass` tells the two apart.
- **Sprays.** `Step::sprays` throws `bone-dust` or `drops` from a point on a joint, `rate` pieces a second between
  `from` and `to`. Each piece follows from the time alone. They are lit but throw no shadow; at most 512 at once.
  For a saw, throw from the bone at the mouth of the cut: pieces from the tip of the blade stay inside the bone.

## Drawing
```rust
let renderer = Renderer::new(&device, &queue);          // returns at once
let mut gpu = renderer.upload(&device, &queue, &scene, &quality);
while gpu.feed(&queue, &scene, 1 << 20) < 1. {}         // a piece per call; spread it over frames
let canvas = Canvas::new(&device, width, height);       // yours: picture, depth, running average

// Each tick:
renderer.poll(&device, &queue);                         // one piece of start-up or compiling
let frame = script.frame(&scene, step, time, None);
let view = View { camera: frame.camera.orbit(yaw, pitch, zoom, pan), slice, ..view };
if let Some(mut job) = renderer.begin(&device, &gpu, &frame, &view, &canvas) {
    while !job.step(&device, &queue).finished() {}      // or a few steps per tick
}
renderer.warp(&device, &queue, &canvas, &camera_now, &surface_view, format);
```
- **Nothing blocks.** `begin` returns `None` until the scene is uploaded and the shaders this
  picture needs are compiled. In the browser all pipelines use the asynchronous constructor.
- **A canvas changes only in the last step of a job.** Drop a job at any time; the canvas still
  shows the whole picture before it. One job runs at a time: a new one stops the old one
  (`Progress::stopped`).
- **`View::slice`** limits each step: `triangles` for passes that only draw depth, `pixels` for
  shaded tiles (filters take four times as many, because they are cheap). `None` does everything
  in one step, which costs less in total. Both give the same picture.
- **Cost of a step.** `job.pieces()` lists what is left, the next step first: pass, pixels,
  triangles, samples. Each pass has its own rate per pixel and per triangle. Learn it from
  `Queue::on_submitted_work_done`, or from `job.take_times()` on a device with
  `Features::TIMESTAMP_QUERY`, then choose `slice` to fit the time you have.
- **Refining.** With `refine: true` a job adds one sample with other sub-pixel, shadow and
  occlusion offsets to the average in its canvas. `Canvas::SAMPLES` (16) counts as finished. The
  average starts over by itself when pose, camera, highlight or size changes, so keep one canvas
  for each phase of a repeating movement and refine them in turn. `settle()` then frees two
  thirds of the memory; `bytes()` tells how much is used. The shadow map is not drawn again while
  nothing moves.
- **Warping.** `warp` shows a canvas from another camera in one pass: rays follow the stored depth, so
  near parts move more than far ones. Places that were hidden take the colour beside them. It suits
  the turn between two pictures, up to about 10°. Movement of the anatomy itself is not followed.
- **Depth.** `canvas.depth()` is the distance in mm along the view, at half size. See-through parts and
  overlay lines are not in it.
- **Labels.** With `ids: true`, `job.take_ids()` gives the id picture a little later.
  `IdMap::spots` finds an anchor per label, `Anchor` follows it while the scene moves, and
  `IdMap::pick` answers taps. See-through parts are ignored there.
- **Quality** is one struct: `Quality::DESKTOP`, `Quality::PHONE`, `Quality::LIGHT`, or your own.
  `Quality::FILM` is the cheapest way to a finished average; one sample of it is too noisy to show.
- `fov` is vertical. In portrait, move the camera back to fit a wide subject.

## How a picture is made
1. Shadow map from the key light, fitted to what the camera sees.
2. Normals and depth at half size, then horizon-based ambient occlusion. Parts under half opacity
   are left out of steps 1 and 2.
3. Depth, then shading with 4 samples per pixel, then the backdrop, then see-through parts from
   back to front. Pieces of one material form one layer that shows only its nearest surface.
4. Diffusion of received light through tissue, at half size.
5. Glow, tone curve, grain, display encoding.

The studio is fixed to the camera: orbiting is like turning the subject in front of the lamps.
It is drawn and blurred for reflections once at start-up, as are the noise volumes.

`gpu/shaders/surface/` has one file per `Surface`. Each defines `detail`, which returns colour,
roughness and the slope of the relief at a rest position. Use `flow`, `cells`, `blobs` and `fibres`;
they fade out by themselves when a pattern becomes smaller than a pixel. For fibres, compare with
`r.fx` (the pixel across the fibres), not `r.px`, or they turn into stripes at a flat angle. `oculum-wgslcheck`
validates every combination.

What baked vertex values do: `open` darkens crevices, `thick` lets light through thin parts,
`wear` depends on the surface: cartilage loss; the dense rim of sawn bone; white tendon sheet on muscle; the firm
ring of a valve leaflet; the cut edge of a vessel; foam on moving blood; blood on any other tissue, where on skin small
values are only moisture next to a wound.
