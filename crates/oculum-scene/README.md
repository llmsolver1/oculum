# oculum-scene

A rigged mesh scene: anatomy, implants and instruments that move, drawn with physically based
materials. The browser worker and the native preview tool use the same code and shaders.

| File | Holds |
|---|---|
| `format.rs` | `Scene`: parts, materials, joints, packed vertices. Read and write `.osc` files |
| `script.rs` | `Script`: the steps of a guide. `Script::frame` turns (step, time) into a `Frame` |
| `math.rs` | Vectors, quaternions, rigid transforms |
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
