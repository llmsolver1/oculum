# Skin maps, female body, ear and renal pelvis · CC BY-SA 4.0

Distributed under [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/), separate from the
code licence. Files and SHA-256 digests: [../detail/sources.json](../detail/sources.json).

| Layer | File | Source |
|---|---|---|
| 16 | `dermatomes.mesh` | Areas drawn by OCULUM on the skin of BodyParts3D |
| 17 | `territories.mesh` | Areas drawn by OCULUM on the skin of BodyParts3D |
| 18 | `female.mesh` | HuBMAP Visible Human Female v1.1, CC BY 4.0. Levator ani and external anal sphincter: Z-Anatomy. Female urethra: modelled by OCULUM |
| 19 | `ear.mesh` | Z-Anatomy, CC BY-SA 4.0 |
| 20 | `pelvis.mesh` | BodyParts3D 4.0, CC BY 4.0: the collecting system at the top of the ureters, and the abdominal part of the female ureters |
| 21 | `female-skin.mesh` | BodyParts3D 4.0, CC BY 4.0, reshaped by OCULUM |

* **Skin maps.** Each area starts from seed lines in `crates/oculum-import/data/skin.tsv` and takes the skin
  that is nearest along the surface. Dermatomes follow the key sensory points of the International
  Standards for Neurological Classification of Spinal Cord Injury. Both maps are schematic: real areas
  overlap and differ between people and between textbooks. The areas around the genital organs exist twice,
  once for each body.
* **Female pelvis.** Kristen Browne, Heidi Schlehlein and others, HuBMAP CCF 3D Reference Object Library,
  Visible Human Female v1.1; source anatomy: Visible Human Project, U.S. National Library of Medicine.
  Moved onto our pelvis bone to bone, at its true size. Ureters and inferior mesenteric vessels end at the
  pelvic brim. The original's names of the left and right round ligament are swapped; here they are put
  right. External genitalia and perineal muscles are not shown: no open model of them was found.
* **Female urethra.** No open model was found, so OCULUM made one from its textbook course: 4 cm long, from
  the bladder neck of the HuBMAP model to just in front of the vaginal opening.
* **Female ureters.** The part above the pelvic brim is BodyParts3D, the pelvic part HuBMAP. The 15 mm between
  them are a link by OCULUM.
* **Female skin.** BodyParts3D has only a man. For the female body the skin over the penis and scrotum is
  replaced by a smooth surface between the mons, the thighs and the perineum. Everything else, breasts
  included, is the original's male shape.
* **Ear.** The cochlea and labyrinth are left out, because their original is not free for commercial use.
  The right cochlear nerve mirrors the left one for the same reason.
* **Renal pelvis.** The base ureters already contain the same geometry. Hide them to see it alone.
