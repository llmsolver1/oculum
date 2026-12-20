"""Fit a rest-space fascicle frame to each muscle in the packed detail layer.

Run after pack-detail.py. No mesh or ID changes; one 32-byte record per part.
The frame is illustrative, not a measured diffusion tract.
"""
import gzip
import json
from pathlib import Path

import numpy as np

root = Path("apps/web/anatomy")
parts = json.loads((root / "detail/catalog.json").read_text())
base = len(json.loads((root / "catalog.json").read_text())["parts"]) + 1
frames = np.zeros((base + len(parts), 8), dtype="<f4")
raw = gzip.decompress((root / "detail/muscular.mesh").read_bytes())
offset = 0
for i, part in enumerate(parts):
    if part["layer"] != 1:
        continue
    name = part["name"].lower()
    n = part["vertexCount"]
    v = np.frombuffer(raw, "<f4", n * 6, offset).reshape(n, 6)
    offset += n * 24
    assert np.all(v[:, 5].view("<u4") == base + i)
    xyz = v[:, :3].astype(float)
    centre = xyz.mean(0)
    axis = np.linalg.eigh(np.cov(xyz.T))[1][:, -1]
    fan = 0
    # Broad muscles converge on a narrower attachment. Store a virtual
    # convergence point outside the surface, in the same frame as the mesh.
    side = -1 if centre[0] < 0 else 1
    if "pectoralis major" in name:
        centre = np.array([side * .204, 1.302, .028])
        axis = np.array([-side, 0., 0.])
        fan = 1
    elif "deltoid" in name:
        centre = np.array([side * .22, 1.18, -.03])
        axis = np.array([0., 1., 0.])
        fan = 1
    elif "temporalis muscle" in name:
        centre = np.array([side * .056, 1.516, .026])
        axis = np.array([0., 1., 0.])
        fan = 1
    elif "gluteus medius" in name or "gluteus minimus" in name:
        centre = np.array([side * .137, .79, -.026])
        axis = np.array([0., 1., 0.])
        fan = 1
    elif "latissimus" in name:
        centre = np.array([side * .20, 1.315, -.02])
        axis = np.array([-side * .55, -.835, 0.])
        fan = 1
    frames[base+i] = [*centre, fan, *axis, np.clip(np.ptp(xyz,axis=0).max() * 6, .28, 1.)]
out = root / "detail/fibres.bin"
out.write_bytes(frames.tobytes())
