"""Rebuild Open Knee(s) teaching stacks with numpy and nibabel.

Run `python3 scripts/exams.py` or pass a directory of original NIfTIs.
Source, attribution and license: apps/web/anatomy/exams/README.md.
"""
import hashlib
import re
import sys
from pathlib import Path
from urllib.request import urlopen

import nibabel as nib
import numpy as np

OUT = Path(__file__).resolve().parents[1] / "apps/web/anatomy/exams"
ROOT = "http://archive.simtk.org/oks/MRI_JointMech/mri/mri-oks003/"
STACKS = [
    ("axial", "LPS", 22, "2f2fb3c60ebeb99923a6673cb365daa1435406473f9f7c689a23515f59fae01a"),
    ("coronal", "LIP", 25, "17d650a195d7a6ab3d4c520e2adde73f17db51fef19ca5bcb48189b7f225596a"),
    ("sagittal", "PIR", 25, "1dc5177b42f465755be9596bc1a0e2fcd21ba1ad6fe1c03c5d3a593d5b55a88b"),
]


def sources():
    if len(sys.argv) > 1:
        for path in Path(sys.argv[1]).glob("*.nii"):
            yield path.read_bytes()
    else:
        with urlopen(ROOT, timeout=60) as index:
            names = sorted(re.findall(r'href="([0-9.]+\.nii)"', index.read().decode()))
        # Last three acquisitions are the native-plane soft tissue series.
        for name in names[-3:]:
            with urlopen(ROOT + name, timeout=240) as response:
                yield response.read()


def build():
    remaining = {digest: (name, axes, mid) for name, axes, mid, digest in STACKS}
    for data in sources():
        spec = remaining.pop(hashlib.sha256(data).hexdigest(), None)
        if not spec:
            continue
        name, axes, mid = spec
        image = nib.Nifti1Image.from_bytes(data)
        assert "".join(nib.aff2axcodes(image.affine)) == axes
        raw = image.get_fdata(dtype=np.float32).T
        # Superior first in axial, right first in sagittal.
        step = 1 if name == "coronal" else -1
        stack = raw[mid + step * np.arange(-17, 18)]
        if name == "axial":
            stack = stack.transpose(0, 2, 1)
        assert stack.shape == (35, 512, 432)
        # Preserve native in-plane scale. Suppress the low-level background
        # noise and use the same display window across all slices.
        pixels = np.clip(np.rint((stack[:, 16:-16] - 140) * 0.065), 0, 255).astype("u1")
        square = np.pad(pixels, ((0, 0), (0, 0), (24, 24)))
        if name == "axial":
            square = square.transpose(0, 2, 1)
        (OUT / f"{name}.bin").write_bytes(square.tobytes())
    if remaining:
        raise ValueError(f"Missing or changed sources: {list(remaining.values())}")


if __name__ == "__main__":
    build()
