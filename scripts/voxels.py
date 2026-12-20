"""Offline: python3 scripts/voxels.py (NumPy). See anatomy/voxels/README.md."""
import gzip
import json
from pathlib import Path
import struct

import numpy as np

ROOT = Path(__file__).resolve().parents[1] / 'apps/web/anatomy'
OUT = ROOT / 'voxels'
LAYERS = ('skeletal muscular connective arterial venous cardiac nervous respiratory '
          'digestive urinary endocrine lymphatic sensory reproductive attachments peripheral').split()

# Origin in mm, cube counts (+x patient left, +y superior, +z anterior), pitch, layers.
REGIONS = {
    'abdomen': ((-168, 760, -132), (84, 128, 72), 4, range(16)),
    'thorax': ((-168, 1104, -144), (84, 88, 72), 4, range(16)),
    'lungs': ((-156, 1110, -135), (104, 110, 90), 3, (3, 4, 7)),
    'brain': ((-102, 1500, -126), (102, 120, 114), 2, (0, 3, 4, 6, 12, 15)),
    'knee': ((8, 320, -116), (76, 120, 84), 2, (0, 1, 2, 3, 4, 15)),
    'skeleton': ((-352, -8, -160), (88, 224, 40), 8, (0,)),
}


def voxelize(tri, shape):
    """Scan ray crossings along X. Preserve thin/open tissues with surface samples."""
    nx, ny, nz = shape
    shell = np.zeros((nz, ny, nx), dtype=bool)
    crossings = np.zeros((nz, ny, nx+1), dtype=np.uint8)
    for batch in np.array_split(tri, 1 + len(tri)//16384):
        a, b, c = batch.transpose(1, 0, 2)
        u, v = b-a, c-a
        # Sample a triangular lattice at <= one voxel edge spacing.
        n = np.maximum(1, np.ceil(np.abs(batch - batch[:, [1, 2, 0]]).max((1, 2))).astype(int))
        for size in np.unique(n):
            mask = n == size
            i, j = np.tril_indices(size+1)
            samples = (a[mask, None] + u[mask, None]*(i-j)[:, None]/size
                       + v[mask, None]*j[:, None]/size)
            pts = np.floor(samples.reshape(-1, 3)).astype(int)
            x, y, z = pts[((pts >= 0) & (pts < shape)).all(1)].T
            shell[z, y, x] = True

        lo = np.maximum(0, np.ceil(batch.min(1)[:, 1:] - .5).astype(int))
        hi = np.minimum(shape[1:], np.floor(batch.max(1)[:, 1:] - .5).astype(int)+1)
        extent = (hi-lo).clip(min=0)
        count = extent.prod(1)
        idx = np.repeat(np.arange(len(a)), count)
        offsets = np.arange(len(idx)) - (count.cumsum()-count)[idx]
        y = lo[idx, 0] + offsets % extent[idx, 0]
        z = lo[idx, 1] + offsets // extent[idx, 0]
        dy, dz = y+.5-a[idx, 1], z+.5-a[idx, 2]
        det = u[idx, 1]*v[idx, 2]-u[idx, 2]*v[idx, 1]
        with np.errstate(divide='ignore', invalid='ignore'):
            s = (dy*v[idx, 2]-dz*v[idx, 1])/det
            t = (dz*u[idx, 1]-dy*u[idx, 2])/det
            hit = (s >= 0) & (t >= 0) & (s+t <= 1)
            depth = a[idx, 0] + s*u[idx, 0]+t*v[idx, 0]
        x = np.floor(depth[hit]+.5).clip(0, nx).astype(int)
        np.add.at(crossings, (z[hit], y[hit], x), 1)
    inside = crossings.cumsum(axis=2, dtype=np.uint8) % 2
    solid = shell | ((inside[:, :, :-1] == 1) & (inside[:, :, -1:] == 0))
    edges = np.diff(solid, axis=2, prepend=False, append=False)
    z, y, x = np.nonzero(edges)
    return np.column_stack((x[::2], y[::2], z[::2], x[1::2]-x[::2])).astype('u1')


def main():
    OUT.mkdir(exist_ok=True)
    base = json.loads((ROOT/'catalog.json').read_text())['parts']
    detail = json.loads((ROOT/'detail/catalog.json').read_text())
    regions = {name: [] for name in REGIONS}
    for layer, system in enumerate(LAYERS):
        if layer == 14:
            continue
        # Retain BodyParts3D cerebral white matter and urinary system.
        original = layer in (6, 9)
        directory = ROOT if original else ROOT/'detail'
        parts = [p for p in (base if original else detail) if p['layer'] == layer]
        raw = gzip.decompress((directory/(system+'.mesh')).read_bytes())
        nv = sum(p['vertexCount'] for p in parts)
        vertices = np.frombuffer(raw, '<f4', nv*6).reshape(nv, 6)
        faces = np.frombuffer(raw, '<u4', offset=nv*24)
        offset = 0
        for p in parts:
            indices = faces[offset:offset+p['indexCount']]
            offset += len(indices)
            part = int(vertices.view('<u4')[indices[0], 5])
            assert (base[part-1] if original else detail[part-len(base)-1]) == p
            if layer == 7 and ('lobe of' in p['name'] or p['name'] == 'Pleura'):
                continue  # retain individual bronchopulmonary segments
            lower, upper = np.array(p['bounds'])*1000
            for name, (origin, shape, pitch, layers) in REGIONS.items():
                if layer not in layers or (upper < origin).any() or (lower >= np.add(origin, np.multiply(shape, pitch))).any():
                    continue
                tri = (vertices[indices, :3].reshape(-1, 3, 3).astype(float)*1000-origin)/pitch
                # Keep intersections beyond either X boundary for correct parity
                # when a closed part extends out of the regional crop.
                tri = tri[((tri.max(1)[:, 1:] >= 0) & (tri.min(1)[:, 1:] < shape[1:])).all(1)]
                if len(tri):
                    runs = voxelize(tri, shape)
                    if len(runs):
                        regions[name].append((int(runs[:, 3].sum()), part, runs))
        assert offset == len(faces)
        print(system, flush=True)
    for name, pieces in regions.items():
        _, shape, pitch, _ = REGIONS[name]
        with (OUT/(name+'.vox')).open('wb') as f:
            f.write(bytes((*shape, pitch)))
            # Smaller structures overwrite larger ones at intersections.
            for _, part, runs in sorted(pieces, reverse=True):
                f.write(struct.pack('<HI', part, len(runs)))
                f.write(runs.tobytes())
            print(name, len(pieces), f.tell())


if __name__ == '__main__':
    main()
