# oculum-preview

Renders scenes to PNG with the renderer the browser uses. Native only; it needs a Vulkan driver.
Without a GPU, point `VK_ICD_FILENAMES` at the SwiftShader driver that ships with Chrome.

```
oculum-preview shot  SCENE.osc SCRIPT.json STEP TIME WxH OUT.png
oculum-preview sheet SCENE.osc SCRIPT.json WxH OUT.png          every step at its `still` time
oculum-preview materials OUT.png                                every material preset
oculum-preview test  NAME STEP TIME WxH OUT.png                 built-in scenes: tissue, bone, bend, heart-parts, fluid, dissolve, materials
oculum-preview cost [--phone | --light]                         cost of every material per pixel, plain plastic = 1
oculum-preview passes SCENE.osc SCRIPT.json STEP TIME WxH       one picture with one thing changed at a time, ms of each pass
oculum-preview reuse SCENE.osc SCRIPT.json WxH [--tile 64]      how much of the picture is new from moment to moment (no GPU needed)
oculum-preview shaders DIR                                      every shader module, to try in a browser
```

`STEP` is a key or a number, `TIME` is seconds or `still`. Several times, as in
`0,0.2,0.4`, make one picture with a cell for each, to judge a movement. Options:

| Option | Meaning |
|---|---|
| `--yaw DEG --pitch DEG --zoom LOG` | Orbit, as in the app |
| `--pan-x F --pan-y F` | Move the picture, in fractions of its height |
| `--label KEY` | Mark a label |
| `--exposure STOPS` | Brightness |
| `--samples N` | Average N pictures, as the app does at rest |
| `--phone`, `--light`, `--film` | Other quality levels |
| `--presets` | Use the current material presets instead of those in the scene file |
| `--msaa 1` | No extra samples at edges |
| `--slices` | Draw in bounded steps; the picture must not change |
| `--warp DEG` | Show the picture warped to a camera turned by this much |
| `--ids` | Print where each label can point |
| `--times` | Print the GPU time of each pass. On a software driver only the proportions mean anything |

## `film`: pictures for devices without a GPU
```
oculum-preview film SCENE.osc SCRIPT.json OUTDIR
    [--steps a,b] [--size 960x720] [--fps 12] [--samples 2] [--orbit-samples 3]
    [--quality 65] [--threads 2] [--lock FILE] [--limit N] [--few]
```
`--few` draws 18 views around a step instead of 48: every 30° at its height, and three each from above and
below at the front.
For every step it draws the motion from the step's own camera, and an orbit of 48 views at the
step's `still` time: every 15° at the step's height, every 30° from 25° higher and 20° lower.

- **It can stop at any time and go on later.** Finished pictures are kept. A step is made again only
  when its text, a part it shows, a setting or a shader has changed.
- `--limit N` makes N new pictures, then prints an estimate of time and size for the rest.
- `--lock FILE` holds the lock only while drawing, so other GPU work gets its turn between pictures.
- On SwiftShader, a file `SwiftShader.ini` in the working directory with `[Processor]` and
  `ThreadCount=3` limits its threads.

`manifest.json`, with paths relative to it:
```jsonc
{
  "schema": 1, "scene": "knee-replacement", "size": [960, 720], "depth_size": [120, 90],
  "steps": [{
    "key": "exposure", "stamp": "…",
    "camera": { "eye": [..], "target": [..], "fov": 25, "up": [0, 1, 0] },
    "motion": {
      "repeat": true,                         // false: a run that stops on its last picture
      "fps": 12,
      "pictures": [{ "file": "exposure/m000.avif", "bytes": 31000, "time": 0, "block": 0, "near": 310.5, "far": 520.1 }],
      "depth": "exposure/motion.depth.gz"
    },
    "orbit": {
      "time": 2.5,                            // the moment shown
      "pictures": [{ "file": "exposure/o+00-015.avif", "bytes": 30000, "yaw": 15, "pitch": 0, "block": 1, "near": 0, "far": 0 }],
      "depth": "exposure/orbit.depth.gz"
    }
  }]
}
```
- Pictures are AVIF stills, so any of them can be decoded alone. `createImageBitmap(blob)` does that
  off the main thread in every current browser.
- In a step whose camera moves, each picture in `motion` has its own `camera`; the step's `camera` is the one at
  `orbit.time`.
- `yaw` and `pitch` are what `Camera::orbit` takes, in degrees, from the step's `camera`.
- Moments that look the same share one file, so a loop that goes out and back needs half the pictures.
- A depth file, once inflated, is a row of blocks of `depth_size` bytes, top row first; `block` is the number of
  the picture's own. 0 is backdrop; otherwise the distance along the view is
  `near + (value - 1) / 254 * (far - near)` mm. With it a picture can be warped to angles in between.
- Load the step's first picture, then the orbit neighbours of the current angle, then the motion.
