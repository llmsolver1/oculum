# oculum-bake

Builds the mesh scenes of the surgical guides from open anatomical data, and checks them. Native only.

```bash
cargo run --release -p oculum-bake -- bake   SCAN BODY OUT   # knee.osc, knee.osc.gz, guide.json
cargo run --release -p oculum-bake -- script SCAN BODY OUT   # guide.json only: poses, cameras, labels
cargo run --release -p oculum-bake -- check  SCAN BODY OUT   # fails if anatomy or surgery is wrong
```
`SCAN` is the `Data` folder of the knee atlas, `BODY` the folder of exported OBJ files.
Slow steps are kept in `OCULUM_BAKE_CACHE`. When a recipe in `tissue.rs` changes, raise the number in its cache name.

## How a knee is made
| File | Does |
|---|---|
| `knee/atlas.rs` | Reads the labelled MRI, mirrors it to a right knee, smooths each label into a distance field |
| `knee/bones.rs` | Joins full-length atlas bones to the scanned joint ends |
| `knee/tissue.rs`, `band.rs` | Cartilage, menisci, ligaments, extensor mechanism, muscles, vessels, nerves, fat, skin |
| `knee/plan.rs` | The operation in numbers: axes, cuts, sizes, rotations. **The only place where a plane is defined** |
| `knee/implants.rs`, `tools.rs` | Generic implant, trials, cement, guides, saws, retractors. Built from the plan |
| `knee/rig.rs` | How everything moves: contact in flexion, patellar tracking, opening the wound |
| `knee/parts.rs` | Lists every part with its material, joints and detail |
| `knee/steps.rs` | The sixteen steps: what is shown, how it moves, camera, labels |
| `knee/check.rs` | The checks |

Shapes are distance fields (`solid.rs`, `field.rs`), so cuts are exact and pieces fit without gaps.
`surface.rs` and `emit.rs` turn them into meshes with fine triangles only where a surface bends.

## Sources
| Data | Used for | Licence |
|---|---|---|
| [SPL Knee Atlas, 2016-09](https://www.openanatomy.org/atlases/nac/knee-2016-09.zip), Surgical Planning Laboratory, Brigham and Women's Hospital | Joint surfaces, menisci, ligaments, muscles, vessels, nerves, skin | 3D Slicer licence, part B. The text ships in `apps/web/packs/zoom-knee-surgery/LICENSE-SPL.txt` |
| [Z-Anatomy](https://github.com/Z-Anatomy/Models-of-human-anatomy) | Shafts and far ends of femur, tibia and fibula | CC BY-SA 4.0 |
| BodyParts3D 4.0, (c) The Database Center for Life Science | Leg skin beyond the scan | CC BY 4.0 |

SHA-256 of `knee-2016-09.zip`: `2f61002f42843910eada3877adf4229ef845bf87cc1e422b719c930dfadc5f6a`.
The finished scene contains Z-Anatomy geometry, so `knee.osc.gz` is under CC BY-SA 4.0.

The scan is a healthy left knee, bent about 8°. It is mirrored, and the wear of the medial compartment is added.
Implants and instruments are our own generic designs. This is teaching material, not for planning or performing surgery.
