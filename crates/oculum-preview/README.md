# oculum-preview

Renders scenes to PNG with the renderer the browser uses. Native only; it needs a Vulkan driver.
Without a GPU, point `VK_ICD_FILENAMES` at the SwiftShader driver that ships with Chrome.

```
oculum-preview shot  SCENE.osc SCRIPT.json STEP TIME WxH OUT.png
oculum-preview sheet SCENE.osc SCRIPT.json WxH OUT.png          every step at its `still` time
oculum-preview materials OUT.png                                every material preset
oculum-preview test  NAME STEP TIME WxH OUT.png                 built-in scenes: tissue, bone, bend, materials
oculum-preview shaders DIR                                      every shader module, to try in a browser
```

`STEP` is a key or a number, `TIME` is seconds or `still`. Options:

| Option | Meaning |
|---|---|
| `--yaw DEG --pitch DEG --zoom LOG` | Orbit, as in the app |
| `--pan-x F --pan-y F` | Move the picture, in fractions of its height |
| `--label KEY` | Mark a label |
| `--exposure STOPS` | Brightness |
| `--samples N` | Average N pictures, as the app does at rest |
| `--phone`, `--light` | Lower quality levels |
| `--slices` | Draw in bounded steps; the picture must not change |
| `--warp DEG` | Show the picture warped to a camera turned by this much |
| `--ids` | Print where each label can point |
| `--times` | Print the GPU time of each pass. On a software driver only the proportions mean anything |
