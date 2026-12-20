# Additional anatomy meshes · CC BY-SA 4.0

The five `.mesh` files and `catalog.json` are adaptations distributed under
[Creative Commons Attribution–ShareAlike 4.0 International](https://creativecommons.org/licenses/by-sa/4.0/),
separate from the application licence.

* [Z-Anatomy · The libre 3D atlas of anatomy](https://github.com/Z-Anatomy/Models-of-human-anatomy),
  Gauthier Kervyn and contributors, CC BY-SA 4.0.
* [BodyParts3D](https://dbarchive.biosciencedbc.jp/en/bodyparts3d/lic.html),
  © The Database Center for Life Science, Kousaku Okubo,
  [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/).
* Cranial Nerves and Foramina, University of Dundee · CAHID,
  [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/), credited by
  [Z-Anatomy](https://docs.google.com/document/d/1peWW_7IiVgTTAwcI_auv38YSJ6qGWRuTMxzzhkRpXIk/edit).
* [Easy Anat · 3D model and reuse terms](https://easyanat.com/credits):
  corrections, splitting, colouring and optimisation of Z-Anatomy meshes, CC BY-SA 4.0.
  Easy Anat also credits Andreassen et al. (2023), [Visible Human Female · University
  of Denver](https://doi.org/10.56902/COB.vh.2022.0), Alavi & Asseln (2026),
  [BoneHub](https://doi.org/10.57967/hf/10464), and Schlehlein et al. (2022),
  [HuBMAP Human Reference Atlas v1.2](https://humanatlas.io/3d-reference-library)
  for anatomical sections, skeleton and female pelvis, all CC BY 4.0.

[Source GLBs and SHA-256 digests](sources.json) correspond to the
[public asset manifest](https://easyanat.com/assets/versions-public-DIXuAJCV.js).
Every included node has a matching `extras.za` label. Only these system meshes
were imported, including adjacent pelvic anatomy in the female model. OCULUM
decoded Draco, rounded positions, normalised and packed normals, adapted side
labels, assigned picking IDs and repacked triangles. No endorsement is implied.

Run `python3 scripts/extras.py /path/to/cache` from the repository root with
NumPy and DracoPy installed. Append `catalog.json` after the base, detail and
MR-Eye catalogs in that order. Each gzip stream contains all 24-byte vertices
followed by pack-local little-endian uint32 indices, as in `detail/`.

| Layer | File | Parts | One-based picking IDs |
|---|---|---:|---|
| 16 | `dermatomes.mesh` | 62 | 5922–5983 |
| 17 | `territories.mesh` | 72 | 5984–6055 |
| 18 | `female.mesh` | 83 | 6056–6138 |
| 19 | `ear.mesh` | 12 | 6139–6150 |
| 20 | `pelvis.mesh` | 2 | 6151–6152 |

The last two packs use explicit bilateral allowlists in `sources.json`. The hearing
pack includes auditory tubes, tympanic membranes, cochlear nerves, CN VIII trunks
and anterior and posterior cochlear nuclei. The actual cochleae are excluded:
Z-Anatomy cites a noncommercial inner-ear reference. The separate enlarged hearing
demonstration is not registered to this body.

`pelvis.mesh` contains only the two independently segmented **renal pelves**
(`voie_urinaire`), excluding the kidney models (`rein`) with a noncommercial
reference. These are separately selectable, higher-resolution surfaces. The
base BodyParts3D ureters `FJ3144` and `FJ3146` already include collecting-system
geometry in a slightly different registration. Hide the corresponding base
ureter when inspecting a renal pelvis to avoid overlapping surfaces.
