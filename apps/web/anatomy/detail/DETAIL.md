# Detailed anatomy geometry · CC BY-SA 4.0

These derived mesh files and their catalogue are distributed under the
[Creative Commons Attribution–ShareAlike 4.0 International licence](https://creativecommons.org/licenses/by-sa/4.0/).
This licence is separate from the application source licence.

* [Z-Anatomy, the libre 3D atlas of anatomy](https://www.z-anatomy.com/),
  Gauthier Kervyn and contributors, CC BY-SA 4.0.
* BodyParts3D, © The Database Center for Life Science licensed under CC Attribution 4.0
  International, Kousaku Okubo. See also the [original attribution](../ATTRIBUTION.md).
* Cranial Nerves and Foramina, University of Dundee · CAHID, CC BY 4.0.
* Mesh corrections, partitioning, colours and optimisations by
  [Easy Anat](https://easyanat.com/credits), CC BY-SA 4.0. [Source URLs and SHA-256](sources.json).

OCULUM decoded the Draco meshes, applied node transforms, expanded reflected pairs,
reoriented triangles, packed normals, retained a muscle vertex mask, adapted labels
and separated selectable regions into GPU layers. Other rendering, movements and
interpretation are OCULUM's. No endorsement by the source institutions is implied.
The source atlas includes other components with separate licences. The kidney,
inner ear and cerebral white matter models are not part of this import.
To reproduce: `python3 scripts/pack-detail.py /path/to/cache` with numpy and DracoPy.
Then run `python3 scripts/muscle-frames.py` to derive `fibres.bin` from the packed
muscle positions. Longitudinal and fan-shaped fibre directions are illustrative
material coordinates, not measured fascicle orientations.

The three `.surface` files are OCULUM derivatives of these meshes, also CC BY-SA 4.0.
They encode estimated occlusion, epicardial fat distribution and contact at the vessel
bed for lighting. They are illustrative, not measurements from a patient.
OCULUM fitted the two open ends of the pulmonary trunk to the adjoining
surfaces and adjusted short courses of the right coronary artery and great
cardiac vein. These are illustrative corrections; anatomy varies. Starting
with the unadjusted detail export (also available at commit `33619e4`),
run `python3 -I scripts/heart-junctions.py --anatomy apps/web/anatomy --out .tmp/heart-junctions`
to generate the adjusted geometry, catalogue and lighting data. To regenerate
lighting alone run `python3 -I scripts/heart-bake.py --target za --anatomy apps/web/anatomy --out .tmp/heart-bake/za`.
