# Knee MRI · teaching study

Adapted from **Open Knee(s): Virtual Biomechanical Representations of the Knee
Joint — MRI and Joint Mechanics Data**, Open Knee(s) Development Team,
Cleveland Clinic (PI Ahmet Erdemir, NIH/NIGMS R01GM104139).
[Source archive](https://doi.org/10.18735/4e78-1311) ·
[Project](https://simtk.org/projects/openknee) ·
[CC BY 4.0](https://creativecommons.org/licenses/by/4.0/).

The three proton-density turbo spin echo acquisitions are of the same
cadaveric left knee (archive specimen oks003). This is an anatomy teaching
sample. No clinical diagnosis or normality is asserted.

`bun scripts/import-studies.ts exams` verifies source SHA-256 digests and exports 35
consecutive slices per plane (0.352 mm in-plane, 2.8 mm spacing). Each
480 × 480 frame is windowed to 8-bit grayscale, cropped by 16 pixels at
each long-axis end and padded on the shorter axis. The files contain raw
pixels only, without headers or metadata. Each series starts at its own
selected midpoint in the viewer; slice indices are independent.
