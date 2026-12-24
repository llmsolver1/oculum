# Anatomy data: sources and licences

The data licences below are separate from the code licence. Exact files, addresses and SHA-256
digests are in [detail/sources.json](detail/sources.json). `oculum-import` (in `crates/`) builds
all meshes from these files. No endorsement by the sources is implied.

| Files | Source | Licence |
|---|---|---|
| `*.mesh` and `catalog.json` in this folder, except the ones below | BodyParts3D 4.0 | CC BY 4.0 |
| `detail/` | Z-Anatomy, some parts BodyParts3D. See [detail/DETAIL.md](detail/DETAIL.md) | CC BY-SA 4.0 |
| `extras/` | BodyParts3D, HuBMAP, Z-Anatomy. See [extras/README.md](extras/README.md) | CC BY-SA 4.0 |
| `survey-*.mesh`, `respiratory-context.mesh` | reduced copies of all of the above | CC BY-SA 4.0 |
| `lists/` | small pictures of all the meshes above, drawn by `scripts/lists.sh` | CC BY-SA 4.0 |
| `../start/male.*`, `../start/female.*` | pictures of the body for the start page, drawn from the meshes above | CC BY-SA 4.0 |
| `voxels/` | block models of the meshes. See [voxels/README.md](voxels/README.md) | CC BY-SA 4.0 |
| `mr-*` | MR-Eye atlas | CC BY 4.0 |

## BodyParts3D

BodyParts3D, © The Database Center for Life Science licensed under
[CC Attribution 4.0 International](https://creativecommons.org/licenses/by/4.0/).

- [Licence](https://dbarchive.biosciencedbc.jp/en/bodyparts3d/lic.html) (updated 2025-02-27) and
  [dataset](https://dbarchive.biosciencedbc.jp/en/bodyparts3d/download.html). Comments in the OBJ files
  name an older licence, CC BY-SA 2.1 Japan; the current page supersedes it.
- N. Mitsuhashi et al. (2009), BodyParts3D: 3D structure database for anatomical concepts.
  <https://doi.org/10.1093/nar/gkn613>

Changes: moved from millimetres to metres with the feet on the floor, coarse surfaces smoothed,
triangles reduced within 0.03 to 0.8 mm, normals recomputed, packed. All 2,234 meshes are present.
Names and the 3,432 FMA concepts come from the tables of the same dataset; the grouping into
systems is ours. The model is an adult man (from MRI, refined by illustrators). It does not show every
human structure or variation, and it is not a clinical tool.

## MR-Eye

`mr-male.bin`, `mr-female.bin`, `mr-eye.mesh` and `mr-eye.json` derive from J. Barranco, A. Luyken,
H. Kebiri, P. Stachs, P. M. Gordaliza, O. Esteban, Y. Aleman, R. Sznitman, O. Stachs, S. Langner,
B. Franceschiello and M. Bach Cuadra, [MR-Eye atlas v1.0](https://doi.org/10.5281/zenodo.13325371),
[paper](https://doi.org/10.1101/2024.08.15.608051). © 2024 Medical Image Analysis Laboratory,
CHUV / UNIL and CIBM, Switzerland. CC BY 4.0. Source file `C_eye_atlas.zip`, MD5
`615ee47cb1b2ef328183a9f6bc0c3e9c`.

Changes: T1 intensities normalised and interleaved with the maximum-probability labels. The mesh
holds the surfaces of 9 labels for each sex, centred on the globe. They are population averages and
are not registered to the body. Rebuild with `oculum-import mr-eye <downloads> apps/web`.
