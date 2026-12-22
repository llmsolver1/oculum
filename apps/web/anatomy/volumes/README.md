# Multiplanar CT collection

The 13 CT crops and the landmark coordinates in `crates/oculum/src/body/volumes/points.rs`
are adaptations of **Jakob Wasserthal, University Hospital Basel (2023),
[Small subset of TotalSegmentator Dataset, v2.0.1](https://doi.org/10.5281/zenodo.10047263)**.
Source and derivatives: [Creative Commons Attribution 4.0 International](https://creativecommons.org/licenses/by/4.0/),
which permits sharing and adaptation, including commercial redistribution, with
credit, a license link and indication of changes. [Zenodo license record](https://zenodo.org/api/records/10047263)
(`metadata.license.id = cc-by-4.0`). Retain this notice when redistributing.
Methods: Wasserthal et al., [TotalSegmentator](https://doi.org/10.1148/ryai.230024).

Source: `Totalsegmentator_dataset_small_v201.zip` (Zenodo MD5
`6b5524af4b15e6ba06ef2d700c0c73e0`). [SHA256SUMS](SHA256SUMS) pairs each
original `ct.nii.gz` with its derivative. Keys below are public archive
locators. No demographics, acquisition identifiers, NIfTI headers, source
coordinates, facial surfaces or dataset metadata tables are embedded.

| Study | Archive key | Asset |
|---|---|---|
| Abdomen & pelvis | s1366 | abdomen.bin |
| Thorax | s0310 | thorax.ctz |
| Heart & great vessels | s1164 | heart.ctz |
| Rib cage | s0407 | ribs.ctz |
| Cervical spine | s1388 | neck.ctz |
| Thoracolumbar spine | s0011 | spine.ctz |
| Left shoulder | s1206 | shoulder.ctz |
| Right upper arm and elbow | s0903 | arm.ctz |
| Kidneys & upper abdomen | s1127 | renal.ctz |
| Bony pelvis | s1358 | pelvis.ctz |
| Hip replacement | s0573 | implant.ctz |
| Left hip | s1399 | hip.ctz |
| Thighs & fixation | s0358 | thighs.ctz |

Rebuild with
`oculum-import volumes <downloads> apps/web crates/oculum/src/body/volumes/points.rs`.
It downloads only the parts of the ZIP that are needed (420 MB of 3.2 GB) and pins
SHA-256 for the central directory and for the ranges containing the scans and
their `segmentations/*.nii.gz`.
It verifies 1.5 mm isotropic RAS orientation, crops the specified index ranges,
then reverses all axes. The output is unsigned bytes, x fastest, right to left,
anterior to posterior, superior to inferior. Dimensions are in `points.rs`.
`abdomen.bin` is raw and built in. Each `.ctz` is one zlib stream fetched on
selection. To check the distributed assets from here, run
`sha256sum --ignore-missing -c SHA256SUMS` with GNU coreutils.

Intensity codes 0, 32, 192, 255 correspond to −1024, −160, 320, 1832 HU
with linear interpolation between knots, rounding and clipping. Each landmark
is a voxel farthest from the outside of its cropped source mask (restricted
to the distal portion for the elbow reference). Some scans include implants,
contrast or artifacts. These are approximate educational references, not
diagnostic measurements.
