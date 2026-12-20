# MRI teaching volumes

These are adaptations of two public datasets under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). The license applies to the imaging data separately from the software. The authors do not endorse this viewer.

* **Brain** — B. B. Avants and N. J. Tustison, [OASIS30 – Generated with ANTs for MICCAI 2012](https://www.templateflow.org/templates/OASIS30ANTs/), via TemplateFlow ([license and references](https://github.com/templateflow/tpl-OASIS30ANTs/blob/master/template_description.json)). A real T1-weighted **average**, not an individual exam. Only the skull-stripped `tpl-OASIS30ANTs_res-1_desc-brain_T1w.nii.gz` was used for intensity. Landmarks were manually placed and checked against `desc-tissues6_dseg` tissue classes; these are approximate points, not structure segmentations.
* **Abdomen and right hip/thigh** — Jakob Wasserthal and Tugba Akinci D'Antonoli, University Hospital of Basel, [TotalSegmentator MRI dataset v3.0.0](https://doi.org/10.5281/zenodo.22688334), [associated paper](https://doi.org/10.1148/radiol.241613). Two separate public studies from the start of `TotalsegmentatorMRI_dataset_v300.zip`. Landmarks are interior points of the supplied segmentations. No pulse sequence or diagnosis is inferred. The right hip study covers only part of the pelvis.

## Adaptations and verification

Run `python3 scripts/scans.py` at the repository root with NumPy, SciPy and nibabel. It verifies source SHA-256 digests, reads only the needed ZIP prefix via HTTP Range, checks mask alignment and landmark membership, and exports **only grayscale samples**. No NIfTI headers, original filenames, participant tables, demographic or acquisition metadata are embedded. The brain is cropped to its nonzero bounding box. Body scans are smoothed and downsampled in-plane, preserving axial slice counts. Intensities are scaled and clipped to 8 bits for teaching; these are not quantitative measurements.

Axes run right to left, anterior to posterior and superior to inferior, first axis fastest. Reformat aspect ratios account for slice spacing. The hip grid has a slight native tilt. Other planes have lower through-slice detail on the body scans.

| File | Dimensions | Approx. spacing (mm) | Encoding |
|---|---|---|---|
| `brain.bin` | 133 × 170 × 129 | 1 × 1 × 1 | Each row: byte offset, byte length, that many intensity bytes; zero elsewhere |
| `abdomen.bin` | 192 × 144 × 41 | 1.98 × 1.98 × 6 | Raw bytes |
| `hip.bin` | 160 × 160 × 54 | 1.5 × 1.5 × 7 | Raw bytes |

SHA-256 of the adapted files:

```
ca19833731a730fa22be6d2cd1e756daeb3fee5be6c1c928ad28adbe3e4790ed  abdomen.bin
16041f92068b3240634d3d16b26f1c22eb943f6d89d40bf5f4c0fd19ea3f60f2  brain.bin
4d77bcd1820db6683ef512fd9c0a9d2ad3e3643b8b5160fa9d13cbe6016ff735  hip.bin
```
