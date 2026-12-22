# oculum-inspect

Finds flaws in a scene by calculation. No GPU, seconds instead of minutes. Pictures from the real renderer
(`oculum-preview`) are the last check, not the first.

```bash
oculum-inspect SCENE.osc SCRIPT.json                      # flaws of every step; exit code 1 if one is clear
oculum-inspect SCENE.osc SCRIPT.json --steps final --story  # the movement in words
oculum-inspect SCENE.osc SCRIPT.json --steps final --sketch OUT.png --fps 2 [--times 1,2.5] [--only-sketch]
```

| Rule | Says |
|---|---|
| `hovers`, `blocks` | A tool hangs in the air, or covers the middle of the picture |
| `label` | A label points at something hidden at the step's still moment |
| `pokes out` | A spot of one tissue comes through another |
| `inside out`, `cut off` | A surface is seen from behind; the model visibly ends |
| `too fast`, `standstill`, `pops`, `loop` | Movement nobody can follow, or none; parts that jump in or out; a jump at the repeat |
| `small`, `close`, `off centre` | Framing |
| `dark`, `flat`, `alike` | Light on the subject; neighbours of the same colour |
| `facets` | Corners of triangles that show on a full screen |

`!!` is a clear flaw, ` -` a hint. The sketch uses the same poses, fades and cameras as the renderer, and simple
light. It cannot judge texture, sheen or shadows.
