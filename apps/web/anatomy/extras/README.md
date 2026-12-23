# Skin maps, female pelvis, ear and renal pelvis · CC BY-SA 4.0

Distributed under [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/), separate from the
code licence. Files and SHA-256 digests: [../detail/sources.json](../detail/sources.json).

| Layer | File | Source |
|---|---|---|
| 16 | `dermatomes.mesh` | Areas drawn by OCULUM on the skin of BodyParts3D |
| 17 | `territories.mesh` | Areas drawn by OCULUM on the skin of BodyParts3D |
| 18 | `female.mesh` | HuBMAP Visible Human Female v1.1, CC BY 4.0. Levator ani and external anal sphincter: Z-Anatomy |
| 19 | `ear.mesh` | Z-Anatomy, CC BY-SA 4.0 |
| 20 | `pelvis.mesh` | BodyParts3D 4.0, CC BY 4.0: the collecting system at the top of the ureters |

* **Skin maps.** Each area starts from seed lines in `crates/oculum-import/data/skin.tsv` and takes the skin
  that is nearest along the surface. Dermatomes follow the key sensory points of the International
  Standards for Neurological Classification of Spinal Cord Injury. Both maps are schematic: real areas
  overlap and differ between people and between textbooks.
* **Female pelvis.** Kristen Browne, Heidi Schlehlein and others, HuBMAP CCF 3D Reference Object Library,
  Visible Human Female v1.1; source anatomy: Visible Human Project, U.S. National Library of Medicine.
  Moved onto our pelvis bone to bone, at its true size. Ureters and inferior mesenteric vessels end at the
  pelvic brim. External genitalia and perineal muscles are not
  shown: no open model of them was found.
* **Ear.** The cochlea and labyrinth are left out, because their original is not free for commercial use.
  The right cochlear nerve mirrors the left one for the same reason.
* **Renal pelvis.** The base ureters already contain the same geometry. Hide them to see it alone.
