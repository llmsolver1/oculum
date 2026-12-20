# Voxel study volumes · CC BY-SA 4.0

OCULUM cropped, sampled and scan-filled the [detailed meshes](../detail/DETAIL.md)
and [BodyParts3D](../ATTRIBUTION.md) nervous and urinary layers into labelled
blocks. These educational approximations are not clinical scans. Fine structures
can merge, and open meshes can leave gaps.

Z-Anatomy, Gauthier Kervyn and contributors; BodyParts3D © The Database
Center for Life Science, Kousaku Okubo (CC BY 4.0); Cranial Nerves and Foramina,
University of Dundee · CAHID (CC BY 4.0); mesh adaptations by Easy Anat.
The derived volumes are distributed under [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/).
See the linked credits for original sources and changes.

Run `python3 scripts/voxels.py` with NumPy from the repository root, offline.
Each file starts with four bytes (width, height, depth, mm per voxel).
Records to EOF: little-endian u16 one-based combined catalogue ID, u32 run
count, then four bytes per run (x, y, z, length along x). Overlaps are retained
so underlying parts can be revealed independently.
