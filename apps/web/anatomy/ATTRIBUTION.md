# Anatomy data attribution

OCULUM uses the web-optimised 4.0 dataset from
[ashemag/human-atlas, revision 1c38bf3](https://github.com/ashemag/human-atlas/tree/1c38bf35c254a891200d3cedecfd57abebe83d8d/public).
OCULUM changes: separate compressed system layers, interleaved vertices with picking IDs,
reindexed FMA relationships, corrected display groupings, new shading and material colours.
Run `python3 scripts/pack-anatomy.py /path/to/cache` to reproduce the assets. The data
licence below is separate from the code licence. The additional Z-Anatomy geometry
adapted from Easy Anat is separately licensed [here](detail/DETAIL.md).

`survey-home.mesh` and `survey-systems.mesh` are lower-resolution adaptations
of these layers and the [supplemental meshes](extras/README.md), distributed
under [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/).
OCULUM simplified each structure independently and retained its picking ID.
Run `python3 scripts/survey.py` to reproduce them.
`respiratory-context.mesh` repacks the original diaphragm, upper airway and
pulmonary vessel mesh ranges under the same CC BY-SA 4.0 licence.
Reproduce it with `python3 scripts/survey.py --context`.

## MR-Eye

`mr-male.bin` and `mr-female.bin` are derived from J. Barranco, A. Luyken, H. Kebiri,
P. Stachs, P. M. Gordaliza, O. Esteban, Y. Aleman, R. Sznitman, O. Stachs, S. Langner,
B. Franceschiello and M. Bach Cuadra, [MR-Eye atlas v1.0](https://doi.org/10.5281/zenodo.13325371),
[paper](https://doi.org/10.1101/2024.08.15.608051). © 2024 Medical Image Analysis
Laboratory, CHUV / UNIL and CIBM, Switzerland. CC BY 4.0. OCULUM normalised the
T1 intensities and interleaved them with the maximum-probability labels. No individual
metadata is included. `mr-eye.mesh` contains 18 marching-cubes surfaces of the same
labels, recentered at each template's globe centroid. These are not registered to
Z-Anatomy. See `scripts/pack-mr-eye.py` (numpy, nibabel, scikit-image).

BodyParts3D, © The Database Center for Life Science licensed under CC Attribution 4.0 International.

- License: https://dbarchive.biosciencedbc.jp/en/bodyparts3d/lic.html (updated 2025-02-27)
- Dataset: https://dbarchive.biosciencedbc.jp/en/bodyparts3d/download.html
- License terms: https://creativecommons.org/licenses/by/4.0/
- Source geometry: `isa_BP3D_4.0_obj_99.zip`, BodyParts3D 4.0.
- English names and relationships: IS-A and PART-OF concept, element, and inclusion tables from the same archive.
- Publication: Mitsuhashi et al. (2009), BodyParts3D: 3D structure database for anatomical concepts. https://doi.org/10.1093/nar/gkn613

Adaptations: axes and units converted from millimeters/Z-up to meters/Y-up; translated to rest at the stage; geometry simplified using meshoptimizer with 0.2% relative error limit per structure; normals quantized to signed 16-bit; packed into binary chunks; curated display system groupings and colors. The source contains 2,234 individual OBJ meshes; all remain represented. The combined hierarchy contains 3,432 named FMA concepts, which may reference multiple meshes. Original source identity is preserved in the manifest.

Source OBJ comments mention an older CC BY-SA 2.1 Japan license. The official current database license linked above supersedes that legacy text and explicitly permits redistribution and adaptation under CC BY 4.0.

BodyParts3D represents an adult male reference anatomy based on TARO MRI and anatomical illustration refinements. It is not a complete model of every possible human anatomical structure or variation. This interface is educational and is not a clinical tool.

## Historical assets (not included in the current release)

Earlier repository revisions included female reference anatomy: Kristen Browne and Heidi Schlehlein, Human Reference Atlas / HuBMAP, *3D Reference Organ Set for Female v1.5* (2023). CC BY 4.0. Geometry adapted for this viewer.

- Source DOI: https://doi.org/10.48539/HBM352.BTSQ.586
- Dataset: https://lod.humanatlas.io/ref-organ/united-female/v1.5
- Original GLB: https://cdn.humanatlas.io/digital-objects/ref-organ/united-female/v1.5/assets/3d-vh-f-united.glb
- License: https://creativecommons.org/licenses/by/4.0/

Adaptations: translated native meter/Y-up coordinates onto the stage, coincident vertices welded and source normals averaged, geometry simplified with a 0.2% per-structure relative error bound, and normals quantized. Colors and display systems are curated for this interface. All 888 source meshes are represented, with 1,073 source nodes available as selectable individual or compound concepts.

This is a reference assembly with whole-body surface and selected organs, including female reproductive anatomy. Its skeleton and muscle coverage is partial. It is not a complete model of every human structure or a single-person scan. Eight placenta/umbilical structures are classified under Pregnancy reference and hidden by default.
