# Detailed anatomy · CC BY-SA 4.0

These meshes, their catalogue and the lighting data are distributed under the
[Creative Commons Attribution-ShareAlike 4.0 International licence](https://creativecommons.org/licenses/by-sa/4.0/).
It is separate from the licence of the code.

## Sources

* [Z-Anatomy, the libre 3D atlas of anatomy](https://www.z-anatomy.com/), Gauthier Kervyn and
  contributors, CC BY-SA 4.0. Built from the Blender file its authors publish on
  [GitHub](https://github.com/Z-Anatomy/Models-of-human-anatomy/tree/6271cab1422c5b7baf7ee2a16ac21695da1bb295).
* BodyParts3D, © The Database Center for Life Science, Kousaku Okubo, CC BY 4.0. Z-Anatomy is based on
  it, and we take some parts from it directly. See the [main attribution](../ATTRIBUTION.md).
* Cerebral cortex, through Z-Anatomy: [Brain for Blender](https://brainder.org/research/brain-for-blender/),
  Anderson M. Winkler, CC BY-SA 3.0.
* Cranial nerves, through Z-Anatomy: Cranial Nerves and Foramina, University of Dundee · CAHID, CC BY 4.0.

[sources.json](sources.json) has the files and their SHA-256 digests.

## Left out

Z-Anatomy also contains parts with other terms. None of them is used here:
its kidney (Lissie Cowley, CC BY-NC 4.0), its inner ear (University of Dundee, CC BY-NC-SA 4.0) and
its cerebral white matter (University of Washington, terms unclear). Kidneys, ureters and bladder
come from BodyParts3D.

## Changes

`crates/oculum-import/data/parts.tsv` lists the source of every part and why it differs from the
original, where it does. In short:

* Modifiers, mirrored copies and curves of the Blender file are evaluated. Vessels and nerves are
  tubes built from the original centre lines and radii.
* Coarse surfaces are smoothed without shrinking them, then reduced. The largest distance from an original
  point to our surface is below 0.1 mm for half of the parts, below 0.62 mm for 99% of them, and 1.1 mm at
  most (linea alba).
* Names and sides are corrected where the original has them wrong: parts of the trapezius, some muscle
  origins and insertions, the lateral ligament of the jaw joint, the bands at the ankle, and the rectum,
  which it calls sigmoid colon.
* The original's single meshes are divided where the atlas has separate parts: caecum and ascending colon,
  descending and sigmoid colon, rectum and anal canal, jejunum and ileum, quadriceps and patellar tendon,
  and the aponeurosis of the external oblique.
* Lung segments are cut from the lobes along the areas painted on them. The walls inside lie halfway between
  two areas: an approximation, since real planes follow veins and vary.
* The anterior mitral and tricuspid leaflets, the palmar interossei, the lumbricals of the foot, the vocal
  folds and the interventricular foramina come from BodyParts3D, moved with the structures around them,
  because the two datasets have different poses.
* Modelled by us from their textbook course, because no source has them: articularis genus, flexor
  retinaculum of the wrist, superior and inferior fibular retinacula, the anterior communicating artery
  between its two neighbours, and the posterior ciliary arteries around the optic nerve. The catalogue names OCULUM as their origin.
* 156 attachment patches without a usable original are the bone surface next to the original muscle, or at
  the textbook place where that muscle stops short.
* Some vessels and one tendon that stop short of their neighbour are led on to it. A round window in the
  stomach is closed.
* The pulmonary trunk is joined to the right ventricle and to its bifurcation, and the right coronary
  artery and great cardiac vein are raised by at most 0.6 mm where they dip into the wall.
* Tendon shares come from the tendon faces of the original muscles, with a soft change at the junction.
* `fibres.bin` holds one illustrative fibre direction per muscle, not measured fascicles.
* The `.surface` files hold estimated light, epicardial fat and contact for the heart, for shading only.

To rebuild: `oculum-import build <Startup.blend> <isa_BP3D_4.0_obj_99.zip> <VH_F_United.glb> apps/web report.tsv`,
then `oculum-import check apps/web`. The build is repeatable: the same originals give the same files.
