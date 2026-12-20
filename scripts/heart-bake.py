"""Rebake OCULUM's BodyParts3D heart at native resolution, with a per-vertex surface sidecar.

Offline asset preparation (numpy; scipy is used when installed, else pure numpy fallbacks).
Reads the official BodyParts3D 4.0 IS-A OBJ set (zip or a folder of FJ*.obj) and the shipped
`apps/web/anatomy` catalogue and layer packs. It writes drop-in replacements for the three
BodyParts3D layer packs that hold the heart set, a patched `catalog.json`, one `.surface` sidecar
per pack, and a manifest + validation report. Nothing outside `--out` is written.

    python3 -I scripts/heart-bake.py \
        --anatomy apps/web/anatomy \
        --source assets/open/bodyparts3d-4.0/source/dbcls-latest/isa_BP3D_4.0_obj_99.zip \
        --manifest assets/open/bodyparts3d-4.0/MANIFEST.tsv \
        --out .tmp/heart-bake

For the existing Z-Anatomy close-up (sidecars only; no OBJ input):

    python3 -I scripts/heart-bake.py --target za --anatomy apps/web/anatomy \
        --out .tmp/heart-bake/za --compare-fj .tmp/heart-bake

Writes detail/{arterial,venous,cardiac}.surface under --out, plus validation.{json,md}
and preview/*.png. --compare-fj is optional and reads a completed FJ bake for comparison
only. Each sidecar is gzip(u8[V][4]) as below, in the unmodified detail pack's vertex
order. Weld within each part for computations only and scatter to ALL seam copies.
The 19 chamber/valve/muscle parts and 22 vessel parts are the only AO occluders.
ZA has open chamber walls and no cavity casts: classify outer wall by hemisphere visibility
to the exterior against just the four walls (see outer_wall). No FJ geometry enters this bake.
The source meshes are Z-Anatomy via Easy Anat, CC BY-SA 4.0; see anatomy/detail/DETAIL.md.

Source data: BodyParts3D, (c) The Database Center for Life Science licensed under CC Attribution
4.0 International. Changes: placed in the OCULUM frame, welded, renormalised, re-packed, surface
fields baked.

Heart set (144 FJ meshes, all in the first catalogue `catalog.json`)
--------------------------------------------------------------------
  cardiac.mesh  (pack 5)  23 parts: walls FJ2428/FJ2438/FJ2439, cavities FJ2422-FJ2425,
                          papillary muscles, valve leaflets and cusps.
  arterial.mesh (pack 3)  66 of its parts: 59 coronary arteries + aorta segments, pulmonary
                          trunk and pulmonary arteries.
  venous.mesh   (pack 4)  55 of its parts: 45 cardiac veins + venae cavae and the 7
                          extrapulmonary pulmonary veins.
Every other part of those packs is copied byte for byte (vertices) and re-based (indices).

Frame: BP3D 4.0 millimetres (+x left, +y posterior, +z superior) -> catalogue metres
(+x left, +y up, +z anterior), exact (docs/01-research/parity/open-data.md section 4):
    ours = (x/1000, z/1000 + 0.0781112, -y/1000 - 0.1)
This is a proper rotation (det +1), so the triangle winding is kept.

Geometry: welded at 1 um (the OBJs split vertices along patch seams; welding closes every mesh),
degenerate, duplicate and zero-area faces dropped, angle-weighted smooth normals, winding checked
against the OBJ normals (outward, CCW). Optional Taubin smoothing of the coronary arteries and
cardiac veins only (--taubin N, lambda 0.5, mu -0.53, boundary pinned); the default 0 is lossless,
so every shipped vertex still lies on a rebaked vertex. No decimation, no remeshing.

`.mesh` layout (unchanged; read by crates/oculum/src/body/gpu.rs `prepare`)
--------------------------------------------------------------------------
gzip( vertices ++ indices ), no header. The catalogue is the header:
  V = sum(vertexCount), N = sum(indexCount) over the pack's parts in catalogue order
  (pack of an FJ part = its `layer`), and the inflated size must be exactly 24*V + 4*N.
  vertex (24 bytes, little endian):
    0..12   position   f32 x3, metres, catalogue frame
    12..20  normal     snorm16 x4 (xyz unit normal * 32767, w = tendon paint, 0 here)
    20..24  pick id    u32 = global catalogue position + 1 (= index in catalog.json + 1)
  indices: u32 triangle list, pack-global (already offset by the part's first vertex);
  part k draws indices [sum(indexCount[:k]), sum(indexCount[:k+1])) with base vertex 0.
Because counts live in the catalogue, the patched `catalog.json` (vertexCount and indexCount of
the 144 rebaked parts; bounds only where the geometry moved them by > 0.01 mm, e.g. with
--taubin) must ship together with the three packs. Part order, part count, ids, names, layers
and concepts are unchanged, so no pick id moves.

`.surface` sidecar (new)
------------------------
gzip( u8[V][4] ), no header, one record per vertex of the same-named `.mesh`, in the same
order, so it can be bound 1:1 as a second vertex buffer (`Unorm8x4`, array stride 4).
Inflated size must be exactly 4*V. Channels (value/255):
  x  AO       ambient occlusion, 1 = open. Cosine-weighted hemisphere rays (--rays, default 96)
              against the heart set as the heart view draws it: walls, valves, papillary muscles,
              coronary arteries, cardiac veins and great vessels. The cavity casts and, by default,
              the descending aorta (FJ1931, FJ3427) and the infradiaphragmatic IVC (FJ3659) are not
              occluders (--ao-exclude) but still receive AO. 0.4 mm voxel grid (--voxel),
              sphere-traced. A hit at distance t occludes with weight 1 up to 1.5 mm, easing to
              0.25 at 15 mm and to 0 at 30 mm (--ao-near/--ao-far/--ao-far-weight/--ao-max).
              Two 1-ring smoothing passes, then clamped to >= --ao-floor (0.52).
  y  fat      epicardial fat weight on wall parts (FJ2428, FJ2438, FJ2439):
              1 - smoothstep(0, --fat-radius (6 mm), d), d = distance to the nearest coronary
              artery or cardiac vein surface (intramural septal branches FJ2732-FJ2736 excluded).
              Endocardial vertices get 0: a vertex is endocardial when the point 1 mm along its
              normal (--endo-probe) lies inside a cavity cast FJ2422-FJ2425 (generalised winding
              number). 0 on every other part.
  z  contact  vessels (coronary arteries, cardiac veins, great vessels):
              (1 - smoothstep(0, --contact-radius (1.5 mm), d)) * side, d = distance to the
              nearest wall surface, side = smoothstep(-0.2, 0.3, cos(normal, direction to that
              wall point)) so only the wall-facing side of a vessel is in contact and its crest
              stays clean (photoreal-heart.md 6.2 step 9).
              Walls: 1 - smoothstep(0, 1.5 mm, distance to the nearest coronary surface) (the
              vessel "foot"), epicardium only. 0 on valves, papillary muscles and cavities.
  w  spare    0.
Parts outside the heart set get (255, 0, 0, 0): AO 1, no fat, no contact.

Outputs (all under --out)
-------------------------
  anatomy/catalog.json                  patched catalogue (drop-in for apps/web/anatomy)
  anatomy/{cardiac,arterial,venous}.mesh
  anatomy/{cardiac,arterial,venous}.surface
  heart-bake.json                       inputs (sha256), parameters, per-part counts and field
                                        statistics, heart frame
  validation.json, validation.md        read-back checks against the shipped packs
"""
import argparse
import gzip
import hashlib
import json
import re
import struct
import sys
import zipfile
import zlib
from pathlib import Path

try:
    import numpy as np
except ImportError:  # `python3 -I` hides the user site; add that fixed path (never the cwd).
    import site
    sys.path.append(site.getusersitepackages())
    import numpy as np
try:
    from scipy import ndimage
    from scipy.spatial import cKDTree
except ImportError:
    ndimage = cKDTree = None

VERTEX = np.dtype([('pos', '<f4', 3), ('normal', '<i2', 4), ('id', '<u4')])
assert VERTEX.itemsize == 24
LAYER_FILES = {3: 'arterial', 4: 'venous', 5: 'cardiac'}
NEUTRAL = (255, 0, 0, 0)
MAX_OBJ_BYTES = 64 << 20


def fj(*spec):
    out = []
    for s in spec:
        if isinstance(s, tuple):
            out += [f'FJ{i}' for i in range(s[0], s[1] + 1)]
        else:
            out.append(f'FJ{s}')
    return out


GROUPS = {
    'wall': fj(2428, 2438, 2439),
    'cavity': fj((2422, 2425)),
    'papillary': fj(2418, 2419, 2429, 2430, 2437),
    'valve': fj(2417, 2420, 2421, 2426, 2427, (2431, 2436)),
    'artery': fj((2631, 2654), 2667, 2668, (2670, 2677), (2692, 2700), (2714, 2723), (2732, 2737)),
    'vein': fj((2655, 2665), (2678, 2691), (2701, 2713), 2724, 2725, (2727, 2731)),
    'great': fj(1931, 3411, 3413, 3427, 2966, 2924, 3019, 3441, 3645, 3659,
                2925, 2933, 2944, 2950, 2955, 3020, 3040),
}
# Septal branches run inside the septum: vessels for AO and contact, never a fat source.
INTRAMURAL = set(fj((2732, 2736))) | {'ZA-3-352'}
GROUP_OF = {f: g for g, ids in GROUPS.items() for f in ids}
assert len(GROUP_OF) == 144 == sum(map(len, GROUPS.values()))


def to_ours(mm):
    """BP3D 4.0 millimetres -> catalogue metres (exact, see module docstring)."""
    return np.stack([mm[:, 0] / 1000.0, mm[:, 2] / 1000.0 + 0.0781112, -mm[:, 1] / 1000.0 - 0.1], 1)


def smoothstep(a, b, x):
    t = np.clip((x - a) / (b - a), 0.0, 1.0)
    return t * t * (3.0 - 2.0 * t)


def sha256(data):
    return hashlib.sha256(data).hexdigest()


# --------------------------------------------------------------------------- source OBJ

class Source:
    """BodyParts3D OBJs from the official zip or a folder. Untrusted: parsed, never executed."""

    def __init__(self, path):
        self.path = Path(path)
        self.zip = None
        if self.path.is_file():
            self.zip = zipfile.ZipFile(self.path)
            self.members = {}
            for info in self.zip.infolist():
                m = re.search(r'(?:^|/)(FJ\d{4})\.obj$', info.filename)
                if m and not info.is_dir():
                    if m[1] in self.members:
                        raise ValueError(f'{m[1]}.obj appears twice in {self.path.name}')
                    self.members[m[1]] = info
        else:
            self.members = {p.stem: p for p in self.path.glob('FJ[0-9][0-9][0-9][0-9].obj')}

    def read(self, fid):
        item = self.members[fid]
        if self.zip:
            if item.file_size > MAX_OBJ_BYTES:
                raise ValueError(f'{fid}: member too large')
            with self.zip.open(item) as f:
                data = f.read(MAX_OBJ_BYTES + 1)
        else:
            data = item.read_bytes()
        if len(data) > MAX_OBJ_BYTES:
            raise ValueError(f'{fid}: file too large')
        return data


def parse_obj(data, fid):
    text = data.decode('latin-1')
    verts, normals, faces, header = [], [], [], {}
    for line in text.splitlines():
        if line.startswith('v '):
            verts.append(line.split()[1:4])
        elif line.startswith('vn '):
            normals.append(line.split()[1:4])
        elif line.startswith('f '):
            idx = [int(t.split('/')[0]) for t in line.split()[1:]]
            for k in range(1, len(idx) - 1):
                faces.append((idx[0], idx[k], idx[k + 1]))
        elif line.startswith('#'):
            m = re.match(r'#\s*([A-Za-z][^:]*?)\s*:\s*(.*?)\s*$', line)
            if m:
                header[m[1]] = m[2]
    v = np.array(verts, dtype=np.float64)
    f = np.array(faces, dtype=np.int64)
    if v.ndim != 2 or v.shape[1] != 3 or f.ndim != 2 or not np.isfinite(v).all():
        raise ValueError(f'{fid}: malformed OBJ')
    if (f < 1).any() or (f > len(v)).any():
        raise ValueError(f'{fid}: face index out of range (relative indices unsupported)')
    vn = np.array(normals, dtype=np.float64) if len(normals) == len(verts) else None
    if header.get('File ID', fid) != fid:
        raise ValueError(f'{fid}: header File ID is {header.get("File ID")}')
    return v, f - 1, vn, header


# --------------------------------------------------------------------------- mesh ops

def weld(v, f, quantum):
    """Merge vertices closer than `quantum` (same units as v), keep first-occurrence order,
    drop degenerate, duplicate and zero-area faces and unreferenced vertices."""
    q = np.round(v / quantum).astype(np.int64)
    _, first, inverse = np.unique(q, axis=0, return_index=True, return_inverse=True)
    inverse = inverse.reshape(-1)
    order = np.argsort(first)
    rank = np.empty_like(order)
    rank[order] = np.arange(len(order))
    remap = rank[inverse]
    v2 = v[first[order]]
    f2 = remap[f]
    stats = dict(source_vertices=len(v), source_faces=len(f), welded_vertices=len(v) - len(v2))
    ok = (f2[:, 0] != f2[:, 1]) & (f2[:, 1] != f2[:, 2]) & (f2[:, 0] != f2[:, 2])
    stats['degenerate_faces'] = int((~ok).sum())
    f2 = f2[ok]
    _, keep = np.unique(np.sort(f2, axis=1), axis=0, return_index=True)
    stats['duplicate_faces'] = len(f2) - len(keep)
    f2 = f2[np.sort(keep)]
    area = np.linalg.norm(np.cross(v2[f2[:, 1]] - v2[f2[:, 0]], v2[f2[:, 2]] - v2[f2[:, 0]]), axis=1)
    stats['zero_area_faces'] = int((area <= 1e-12).sum())
    f2 = f2[area > 1e-12]
    used = np.zeros(len(v2), bool)
    used[f2.ravel()] = True
    stats['unreferenced_vertices'] = int((~used).sum())
    new = np.cumsum(used) - 1
    return v2[used], new[f2], np.where(used[remap], new[remap], -1), first[order][used], stats


def vertex_normals(v, f):
    """Angle-weighted smooth normals."""
    p = [v[f[:, k]] for k in range(3)]
    fn = np.cross(p[1] - p[0], p[2] - p[0])
    fn /= np.maximum(np.linalg.norm(fn, axis=1, keepdims=True), 1e-30)
    n = np.zeros_like(v)
    for k in range(3):
        a = p[(k + 1) % 3] - p[k]
        b = p[(k + 2) % 3] - p[k]
        cos = (a * b).sum(1) / np.maximum(np.linalg.norm(a, axis=1) * np.linalg.norm(b, axis=1), 1e-30)
        w = fn * np.arccos(np.clip(cos, -1, 1))[:, None]
        for c in range(3):
            n[:, c] += np.bincount(f[:, k], w[:, c], len(v))
    length = np.linalg.norm(n, axis=1, keepdims=True)
    bad = length[:, 0] < 1e-20
    n /= np.maximum(length, 1e-30)
    n[bad] = (0, 0, 1)
    return n


def edges(f):
    e = np.concatenate([f[:, [0, 1]], f[:, [1, 2]], f[:, [2, 0]]])
    return np.concatenate([e, e[:, ::-1]])


def boundary_vertices(f, nv):
    e = np.sort(np.concatenate([f[:, [0, 1]], f[:, [1, 2]], f[:, [2, 0]]]), axis=1)
    key = e[:, 0] * nv + e[:, 1]
    uniq, count = np.unique(key, return_counts=True)
    b = uniq[count == 1]
    out = np.zeros(nv, bool)
    out[b // nv] = True
    out[b % nv] = True
    return out


def neighbour_mean(values, e, nv):
    """Mean of each vertex's 1-ring (face-incidence weighted), for scalars or vectors."""
    count = np.bincount(e[:, 0], minlength=nv).astype(np.float64)
    count = np.maximum(count, 1)
    if values.ndim == 1:
        return np.bincount(e[:, 0], values[e[:, 1]], nv) / count
    return np.stack([np.bincount(e[:, 0], values[e[:, 1], c], nv) for c in range(values.shape[1])], 1) / count[:, None]


def taubin(v, f, iterations, lam=0.5, mu=-0.53):
    """Taubin lambda|mu smoothing (no shrink), boundary vertices pinned."""
    if iterations <= 0:
        return v
    e = edges(f)
    fixed = boundary_vertices(f, len(v))
    v = v.copy()
    for _ in range(iterations):
        for factor in (lam, mu):
            d = neighbour_mean(v, e, len(v)) - v
            d[fixed] = 0
            v = v + factor * d
    return v


def sample_triangles(v, f, spacing):
    """Points on every triangle, no farther than `spacing` apart along the edges."""
    a, b, c = v[f[:, 0]], v[f[:, 1]], v[f[:, 2]]
    longest = np.maximum.reduce([np.linalg.norm(b - a, axis=1), np.linalg.norm(c - b, axis=1),
                                 np.linalg.norm(a - c, axis=1)])
    steps = np.clip(np.ceil(longest / spacing), 1, 256).astype(np.int64)
    out = []
    for n in np.unique(steps):
        sel = steps == n
        i, j = np.meshgrid(np.arange(n + 1), np.arange(n + 1), indexing='ij')
        keep = i + j <= n
        u, w = i[keep] / n, j[keep] / n
        pa, pb, pc = a[sel], b[sel], c[sel]
        pts = pa[:, None] * (1 - u - w)[None, :, None] + pb[:, None] * u[None, :, None] + pc[:, None] * w[None, :, None]
        out.append(pts.reshape(-1, 3))
    return np.concatenate(out) if out else np.zeros((0, 3))


# --------------------------------------------------------------------------- nearest point

class Nearest:
    """Distance to the nearest of `points`, bounded by `radius` (inf beyond). scipy KD-tree,
    else a pure-numpy cell hash."""

    def __init__(self, points, radius):
        self.points = np.asarray(points, np.float64)
        self.radius = radius
        if cKDTree is not None:
            self.tree = cKDTree(self.points)
            return
        self.tree = None
        self.cell = radius
        key = self._keys(np.floor(self.points / self.cell).astype(np.int64))
        self.order = np.argsort(key, kind='stable')
        self.sorted_keys = key[self.order]

    @staticmethod
    def _keys(ijk):
        ijk = ijk + (1 << 20)
        return (ijk[:, 0] << 42) | (ijk[:, 1] << 21) | ijk[:, 2]

    def query(self, q):
        """(distance, index): inf and -1 where nothing lies within the radius."""
        q = np.asarray(q, np.float64)
        if self.tree is not None:
            d, i = self.tree.query(q, distance_upper_bound=self.radius)
            return d, np.where(np.isfinite(d), i, -1)
        best = np.full(len(q), np.inf)
        arg = np.full(len(q), -1)
        for start in range(0, len(q), 4000):
            qs = q[start:start + 4000]
            base = np.floor(qs / self.cell).astype(np.int64)
            for offset in np.stack(np.meshgrid((-1, 0, 1), (-1, 0, 1), (-1, 0, 1)), -1).reshape(-1, 3):
                key = self._keys(base + offset)
                lo = np.searchsorted(self.sorted_keys, key, 'left')
                count = np.searchsorted(self.sorted_keys, key, 'right') - lo
                if count.sum() == 0:
                    continue
                qi = np.repeat(np.arange(len(qs)), count)
                pi = self.order[np.repeat(lo - (np.cumsum(count) - count), count) + np.arange(count.sum())]
                d = np.linalg.norm(self.points[pi] - qs[qi], axis=1)
                order = np.lexsort((d, qi))
                qi, d, pi = qi[order], d[order], pi[order]
                first = np.r_[True, qi[1:] != qi[:-1]]
                qq, dd, pp = qi[first] + start, d[first], pi[first]
                win = dd < best[qq]
                best[qq[win]] = dd[win]
                arg[qq[win]] = pp[win]
        far = best > self.radius
        best[far] = np.inf
        arg[far] = -1
        return best, arg


# --------------------------------------------------------------------------- ambient occlusion

def hemisphere(n_rays):
    """Cosine-weighted directions about +z (Fibonacci spiral), so a plain mean is the
    cosine-weighted integral."""
    k = np.arange(n_rays) + 0.5
    u = k / n_rays
    r = np.sqrt(u)
    phi = k * np.pi * (3 - np.sqrt(5))
    return np.stack([r * np.cos(phi), r * np.sin(phi), np.sqrt(1 - u)], 1)


def onb(n):
    """Branchless orthonormal basis (Duff et al. 2017) for unit normals n (m,3)."""
    s = np.where(n[:, 2] >= 0, 1.0, -1.0)
    a = -1.0 / (s + n[:, 2])
    b = n[:, 0] * n[:, 1] * a
    t1 = np.stack([1 + s * n[:, 0] ** 2 * a, s * b, -s * n[:, 0]], 1)
    t2 = np.stack([b, s + n[:, 1] ** 2 * a, -n[:, 1]], 1)
    return t1, t2


DIST_CAP = 32  # voxels; sphere-tracing steps are capped so both code paths march identically


def chessboard_distance(grid, cap=DIST_CAP):
    """Chessboard distance (voxels) from every cell to the nearest occupied one, capped at `cap`.
    scipy's chamfer transform when available, else repeated separable cube dilations; both are
    exact for this metric, so the two paths give identical results."""
    if ndimage is not None:
        d = ndimage.distance_transform_cdt(~grid, metric='chessboard')
        return np.minimum(d, cap).astype(np.uint8)
    dist = np.full(grid.shape, cap, np.uint8)
    reach = grid.copy()
    dist[reach] = 0
    for k in range(1, cap):
        for axis in range(3):
            grown = reach.copy()
            lead = [slice(None)] * 3
            tail = [slice(None)] * 3
            lead[axis], tail[axis] = slice(1, None), slice(None, -1)
            grown[tuple(lead)] |= reach[tuple(tail)]
            grown[tuple(tail)] |= reach[tuple(lead)]
            reach = grown
        dist[reach & (dist == cap)] = k
    return dist


class Occluders:
    def __init__(self, meshes, lo, hi, voxel):
        self.h = voxel
        self.lo = lo
        self.dims = np.ceil((hi - lo) / voxel).astype(np.int64) + 1
        grid = np.zeros(int(np.prod(self.dims)), bool)
        for v, f in meshes:
            pts = sample_triangles(v, f, 0.5 * voxel)
            ijk = np.floor((pts - lo) / voxel).astype(np.int64)
            grid[np.ravel_multi_index(ijk.T, self.dims)] = True
        self.grid = grid
        self.occupied = int(grid.sum())
        # Chessboard distance never exceeds the Euclidean one: a safe sphere-tracing step.
        self.dist = chessboard_distance(grid.reshape(self.dims)).ravel()

    def march(self, o, d, t_max):
        """First hit distance along each ray (inf if none within t_max)."""
        h, lo, dims = self.h, self.lo, self.dims
        m = len(o)
        hit = np.full(m, np.inf)
        alive = np.arange(m)
        t = np.zeros(m)
        while alive.size:
            p = o[alive] + d[alive] * t[alive, None]
            ijk = np.floor((p - lo) / h).astype(np.int64)
            inside = ((ijk >= 0) & (ijk < dims)).all(1)
            alive, ijk = alive[inside], ijk[inside]
            flat = np.ravel_multi_index(ijk.T, dims)
            occ = self.grid[flat]
            hit[alive[occ]] = t[alive[occ]]
            alive, flat = alive[~occ], flat[~occ]
            # The nearest occupied cube is at least (d - 1) voxels from any point of this one.
            t[alive] += np.maximum((self.dist[flat].astype(np.float64) - 1) * h, 0.5 * h)
            alive = alive[t[alive] <= t_max]
        return hit


def bake_ao(occluders, v, n, args, rng):
    """Per-vertex AO in [0, 1] (unclamped), positions/normals in mm."""
    base = hemisphere(args.rays)
    t1, t2 = onb(n)
    theta = rng.uniform(0, 2 * np.pi, len(v))
    c, s = np.cos(theta)[:, None], np.sin(theta)[:, None]
    r1, r2 = c * t1 + s * t2, -s * t1 + c * t2
    out = np.empty(len(v))
    chunk = max(1, 1_500_000 // args.rays)
    for start in range(0, len(v), chunk):
        sl = slice(start, start + chunk)
        dirs = (base[None, :, 0, None] * r1[sl, None] + base[None, :, 1, None] * r2[sl, None]
                + base[None, :, 2, None] * n[sl, None])
        origin = v[sl] + n[sl] * (args.ao_offset * occluders.h)
        o = np.repeat(origin, args.rays, 0)
        t = occluders.march(o, dirs.reshape(-1, 3), args.ao_max).reshape(-1, args.rays)
        # 1 inside the near field, easing to `ao_far_weight` at ao_far, fading out by ao_max.
        w = 1 - (1 - args.ao_far_weight) * smoothstep(args.ao_near, args.ao_far, t)
        if args.ao_max > args.ao_far:
            w = w * (1 - smoothstep(args.ao_far, args.ao_max, t))
        w[~np.isfinite(t) | (t > args.ao_max)] = 0
        out[sl] = 1 - w.mean(1)
    return out


# --------------------------------------------------------------------------- packs

def pack_parts(catalog, layer):
    return [(i, p) for i, p in enumerate(catalog['parts'])
            if p['layer'] == layer and not p['id'].startswith(('ZA-', 'MR-'))]


def read_pack(path, catalog, layer, *, detail_base=None):
    """Port of gpu.rs `prepare`: sizes from the catalogue, ranges in catalogue order."""
    if detail_base is None:
        entries = pack_parts(catalog, layer)
    else:
        entries = [(detail_base + i, p) for i, p in enumerate(catalog) if p['layer'] == layer]
    packed = path.read_bytes()
    raw = gzip.decompress(packed)
    nv = sum(p['vertexCount'] for _, p in entries)
    ni = sum(p['indexCount'] for _, p in entries)
    if len(raw) != 24 * nv + 4 * ni:
        raise ValueError(f'{path}: {len(raw)} bytes, catalogue expects {24 * nv + 4 * ni}')
    verts = np.frombuffer(raw, VERTEX, nv)
    idx = np.frombuffer(raw, '<u4', ni, 24 * nv)
    parts, v0, i0 = [], 0, 0
    for index, p in entries:
        parts.append(dict(index=index, id=p['id'], v=(v0, v0 + p['vertexCount']), i=(i0, i0 + p['indexCount'])))
        v0 += p['vertexCount']
        i0 += p['indexCount']
    return dict(verts=verts, idx=idx, parts=parts, raw_size=len(raw), gz_size=len(packed))


def write_gz(path, data, level):
    path.write_bytes(gzip.compress(data, level, mtime=0))


# --------------------------------------------------------------------------- main bake

def load_heart(source, catalog, args, log):
    index = {p['id']: i for i, p in enumerate(catalog['parts'])}
    meshes = {}
    for fid, group in GROUP_OF.items():
        if fid not in index:
            raise ValueError(f'{fid} is not in catalog.json')
        p = catalog['parts'][index[fid]]
        if p['layer'] not in LAYER_FILES:
            raise ValueError(f'{fid} is on layer {p["layer"]}, expected 3, 4 or 5')
        if fid not in source.members:
            raise ValueError(f'{fid}.obj missing from {source.path}')
        data = source.read(fid)
        v_mm, f, vn, header = parse_obj(data, fid)
        w_mm, f2, _, src_index, stats = weld(v_mm, f, args.weld_um * 1e-3)
        # Winding vs the OBJ's own vertex normals (renderer uses front_facing for caps).
        flip = False
        if vn is not None:
            p0, p1, p2 = (w_mm[f2[:, k]] for k in range(3))
            fn = np.cross(p1 - p0, p2 - p0)
            ref = vn[src_index[f2[:, 0]]] + vn[src_index[f2[:, 1]]] + vn[src_index[f2[:, 2]]]
            agree = float(((fn * ref).sum(1) > 0).mean())
            stats['winding_agrees_with_obj_normals'] = round(agree, 4)
            if agree < 0.5:
                f2 = f2[:, ::-1].copy()
                flip = True
        stats['flipped'] = flip
        if args.taubin and group in ('artery', 'vein'):
            w_mm = taubin(w_mm, f2, args.taubin)
            stats['taubin_iterations'] = args.taubin
        n = vertex_normals(w_mm, f2)
        if vn is not None:
            ref = vn[src_index]
            ref /= np.maximum(np.linalg.norm(ref, axis=1, keepdims=True), 1e-30)
            stats['normal_dot_obj_median'] = round(float(np.median((n * ref).sum(1))), 4)
        bounds = header.get('Bounds(mm)')
        meshes[fid] = dict(fid=fid, group=group, index=index[fid], layer=p['layer'], name=p['name'],
                           mm=w_mm, faces=f2, normals=n, sha256=sha256(data), stats=stats,
                           header_bounds=bounds, header_name=header.get('English name'))
        log(f'  {fid} {group:9s} {len(v_mm):6d} -> {len(w_mm):6d} verts  {len(f):6d} -> {len(f2):6d} tris'
            + ('  (flipped)' if flip else ''))
    return meshes


def winding_number(points, v, f, chunk=256):
    """Generalised winding number of closed triangle meshes (Jacobson et al. 2013):
    about 1 inside, 0 outside."""
    out = np.zeros(len(points))
    a0, b0, c0 = v[f[:, 0]], v[f[:, 1]], v[f[:, 2]]
    for s in range(0, len(points), chunk):
        p = points[s:s + chunk, None, :]
        a, b, c = a0[None] - p, b0[None] - p, c0[None] - p
        la, lb, lc = (np.linalg.norm(x, axis=2) for x in (a, b, c))
        det = np.einsum('ijk,ijk->ij', a, np.cross(b, c))
        den = (la * lb * lc + np.einsum('ijk,ijk->ij', a, b) * lc
               + np.einsum('ijk,ijk->ij', b, c) * la + np.einsum('ijk,ijk->ij', c, a) * lb)
        out[s:s + chunk] = 2 * np.arctan2(det, den).sum(1) / (4 * np.pi)
    return out


def outer_wall(walls, voxel):
    """Approximate exposed epicardium without cavity casts. Rays into chambers hit the
    opposite wall; openings can leak some rays. Require a quarter of the cosine-weighted
    hemisphere to escape. Exclude vessels, leaflets and papillary muscles from this test.
    Smooth the escape fraction once along the mesh to suppress isolated misclassifications.
    """
    points = np.concatenate([m['mm'] for m in walls])
    scene = Occluders([(m['mm'], m['faces']) for m in walls],
                      points.min(0) - 4 * voxel, points.max(0) + 4 * voxel, voxel)
    base = hemisphere(48)
    for m in walls:
        v, n = m['mm'], m['normals']
        x, y = onb(n)
        d = (x[:, None] * base[:, 0:1] + y[:, None] * base[:, 1:2] + n[:, None] * base[:, 2:3])
        hit = scene.march(np.repeat(v + 2 * voxel * n, len(base), 0), d.reshape(-1, 3), np.inf)
        escape = np.isinf(hit.reshape(len(v), -1)).mean(1)
        score = 0.5 * (escape + neighbour_mean(escape, edges(m['faces']), len(v)))
        m['outer'] = score >= 0.25


def bake_fields(meshes, args, log):
    rng = np.random.default_rng(args.seed)
    skip = {s.strip() for s in args.ao_exclude.split(',') if s.strip()}
    occ_ids = [f for f, m in meshes.items() if m['group'] != 'cavity' and f not in skip]
    allv = np.concatenate([m['mm'] for m in meshes.values()])
    lo = allv.min(0) - 4 * args.voxel
    hi = allv.max(0) + 4 * args.voxel
    log(f'voxelising {len(occ_ids)} occluders at {args.voxel} mm ...')
    occluders = Occluders([(meshes[f]['mm'], meshes[f]['faces']) for f in occ_ids], lo, hi, args.voxel)
    log(f'  grid {tuple(int(x) for x in occluders.dims)}, {occluders.occupied:,} occupied voxels,'
        f' distance field via {"scipy" if ndimage is not None else "numpy"}')
    spacing = args.sample_mm
    fat_src = [f for f, m in meshes.items() if m['group'] in ('artery', 'vein') and f not in INTRAMURAL]
    vessel_pts = np.concatenate([sample_triangles(meshes[f]['mm'], meshes[f]['faces'], spacing) for f in fat_src])
    walls = [m for m in meshes.values() if m['group'] == 'wall']
    wall_pts = np.concatenate([sample_triangles(m['mm'], m['faces'], spacing) for m in walls])
    near_vessel = Nearest(vessel_pts, max(args.fat_radius, args.contact_radius))
    near_wall = Nearest(wall_pts, args.contact_radius)
    log(f'  {len(vessel_pts):,} coronary surface samples, {len(wall_pts):,} wall samples')
    # Endocardium = wall vertices whose point 1 mm along the normal lies inside a cavity cast.
    cavities = [m for m in meshes.values() if m['group'] == 'cavity']
    if cavities:
        starts = np.cumsum([0] + [len(m['mm']) for m in cavities])
        cav_v = np.concatenate([m['mm'] for m in cavities])
        cav_f = np.concatenate([m['faces'] + s for m, s in zip(cavities, starts)])
    else:
        outer_wall(walls, args.voxel)
    for k, (fid, m) in enumerate(meshes.items()):
        v, n, faces = m['mm'], m['normals'], m['faces']
        ao = bake_ao(occluders, v, n, args, rng)
        e = edges(faces)
        for _ in range(args.ao_smooth):
            ao = 0.5 * ao + 0.5 * neighbour_mean(ao, e, len(v))
        m['ao_raw'] = ao
        ao = np.clip(ao, args.ao_floor, 1.0)
        fat = np.zeros(len(v))
        contact = np.zeros(len(v))
        if m['group'] == 'wall':
            d, _ = near_vessel.query(v)
            ok = np.flatnonzero(np.isfinite(d))
            if cavities:
                inner = winding_number(v[ok] + n[ok] * args.endo_probe, cav_v, cav_f) > 0.5
            else:
                inner = ~m['outer'][ok]
            m['endocardial_near_vessels'] = float(inner.mean()) if len(ok) else 0.0
            ok = ok[~inner]
            fat[ok] = 1 - smoothstep(0, args.fat_radius, d[ok])
            contact[ok] = 1 - smoothstep(0, args.contact_radius, d[ok])
        elif m['group'] in ('artery', 'vein', 'great'):
            d, i = near_wall.query(v)
            ok = np.flatnonzero(np.isfinite(d))
            # Wall-facing side only, so the crest of a thin vessel keeps its highlight.
            to = wall_pts[i[ok]] - v[ok]
            cos = (to * n[ok]).sum(1) / np.maximum(d[ok], 1e-9)
            side = np.where(d[ok] < args.sample_mm, 1.0, smoothstep(-0.2, 0.3, cos))
            contact[ok] = (1 - smoothstep(0, args.contact_radius, d[ok])) * side
        m['surface'] = np.stack([ao, fat, contact, np.zeros(len(v))], 1)
        if (k + 1) % 24 == 0 or k + 1 == len(meshes):
            log(f'  baked {k + 1}/{len(meshes)}')
    return occluders


def heart_frame(meshes):
    """Chamber centres from the cavity casts; axes per photoreal-heart.md section 6.2 step 5."""
    def centre(fid):
        v, f = meshes[fid]['mm'], meshes[fid]['faces']
        a = v[f[:, 0]]
        vol = np.einsum('ij,ij->i', a, np.cross(v[f[:, 1]], v[f[:, 2]])) / 6
        c = (a + v[f[:, 1]] + v[f[:, 2]]) / 4
        return (c * vol[:, None]).sum(0) / vol.sum()
    lv, rv, ra, la = (centre(f) for f in ('FJ2422', 'FJ2423', 'FJ2424', 'FJ2425'))
    x = (lv + la) / 2 - (rv + ra) / 2
    x /= np.linalg.norm(x)
    y = (la + ra) / 2 - (lv + rv) / 2
    y -= x * (x @ y)
    y /= np.linalg.norm(y)
    z = np.cross(x, y)
    wall = meshes['FJ2428']['mm']
    apex = wall[np.argmin(wall @ y)]
    m = lambda p: [round(float(c), 3) for c in p]
    return dict(units='mm in the catalogue frame (metres x 1000)', lv=m(lv), rv=m(rv), ra=m(ra), la=m(la),
                x_left=m(x), y_base=m(y), z=m(z), z_dot_anterior=round(float(z[2]), 3), apex=m(apex))


def build(args, log):
    anatomy, out = Path(args.anatomy), Path(args.out)
    (out / 'anatomy').mkdir(parents=True, exist_ok=True)
    inputs = {}
    source_path = Path(args.source)
    if source_path.is_file():
        blob = source_path.read_bytes()
        inputs['source'] = dict(path=source_path.name, bytes=len(blob), sha256=sha256(blob))
        if args.manifest:
            rows = [r.split('\t') for r in Path(args.manifest).read_text().splitlines()[1:] if r.strip()]
            expect = {Path(r[0]).name: r[2] for r in rows if len(r) >= 3}
            if expect.get(source_path.name) != inputs['source']['sha256']:
                raise ValueError(f'{source_path.name}: sha256 does not match {args.manifest}')
            inputs['source']['manifest_verified'] = True
        del blob
    catalog_raw = (anatomy / 'catalog.json').read_text()
    catalog = json.loads(catalog_raw)
    if json.dumps(catalog, separators=(',', ':')) != catalog_raw:
        raise ValueError('catalog.json does not round-trip; refusing to rewrite it')
    inputs['catalog.json'] = sha256(catalog_raw.encode())
    log('reading BodyParts3D 4.0 OBJs ...')
    meshes = load_heart(Source(source_path), catalog, args, log)
    for m in meshes.values():
        m['m'] = to_ours(m['mm'])
        # Bake in catalogue-frame millimetres so distances are isotropic and in mm.
        m['mm'] = m['m'] * 1000.0
        m['normals'] = np.stack([m['normals'][:, 0], m['normals'][:, 2], -m['normals'][:, 1]], 1)
    log('baking surface fields ...')
    bake_fields(meshes, args, log)
    frame = heart_frame(meshes)

    patched = json.loads(catalog_raw)
    by_index = {m['index']: m for m in meshes.values()}
    report = dict(inputs=inputs, parameters={k: v for k, v in vars(args).items() if k not in ('anatomy', 'source', 'manifest', 'out')},
                  transform='ours = (x/1000, z/1000 + 0.0781112, -y/1000 - 0.1)', frame=frame, packs={}, parts={})
    for layer, stem in LAYER_FILES.items():
        path = anatomy / f'{stem}.mesh'
        packed = path.read_bytes()
        inputs[f'{stem}.mesh'] = sha256(packed)
        old = read_pack(path, catalog, layer)
        verts, idx, surf = [], [], []
        base = 0
        for part in old['parts']:
            m = by_index.get(part['index'])
            if m is None:
                a, b = part['v']
                sub = old['idx'][part['i'][0]:part['i'][1]].astype(np.int64)
                if len(sub) and (sub.min() < a or sub.max() >= b):
                    raise ValueError(f'{part["id"]}: indices leave the part; cannot re-base')
                verts.append(old['verts'][a:b].tobytes())
                idx.append((sub - a + base).astype('<u4').tobytes())
                surf.append(np.tile(np.array(NEUTRAL, np.uint8), (b - a, 1)).tobytes())
                base += b - a
                continue
            nv = len(m['m'])
            rec = np.zeros(nv, VERTEX)
            rec['pos'] = m['m'].astype('<f4')
            rec['normal'][:, :3] = np.rint(np.clip(m['normals'], -1, 1) * 32767).astype('<i2')
            rec['id'] = part['index'] + 1
            verts.append(rec.tobytes())
            idx.append((m['faces'] + base).astype('<u4').tobytes())
            surf.append(np.rint(np.clip(m['surface'], 0, 1) * 255).astype(np.uint8).tobytes())
            base += nv
            entry = patched['parts'][part['index']]
            entry['vertexCount'] = nv
            entry['indexCount'] = int(m['faces'].size)
            # Keep the shipped bounds (BP3D header bounds) unless the geometry moved them.
            lo, hi = m['m'].min(0), m['m'].max(0)
            if np.abs(np.array(entry['bounds']) - [lo, hi]).max() > 1e-5:
                entry['bounds'] = [[round(float(c), 7) for c in lo], [round(float(c), 7) for c in hi]]
            s = m['surface']
            report['parts'][m['fid']] = dict(
                name=m['name'], group=m['group'], layer=layer, catalogue_index=part['index'],
                obj_sha256=m['sha256'], header_name=m['header_name'],
                shipped=dict(vertices=part['v'][1] - part['v'][0], triangles=(part['i'][1] - part['i'][0]) // 3),
                rebaked=dict(vertices=nv, triangles=len(m['faces'])), weld=m['stats'],
                ao=dict(p5=round(float(np.percentile(s[:, 0], 5)), 3), median=round(float(np.median(s[:, 0])), 3),
                        p95=round(float(np.percentile(s[:, 0], 95)), 3), at_floor=round(float((s[:, 0] <= args.ao_floor + 1e-9).mean()), 3)),
                fat=dict(over_0_1=round(float((s[:, 1] > 0.1).mean()), 3), over_0_5=round(float((s[:, 1] > 0.5).mean()), 3),
                         endocardial_share_within_radius=round(m.get('endocardial_near_vessels', 0.0), 3)),
                contact=dict(over_0_1=round(float((s[:, 2] > 0.1).mean()), 3), over_0_5=round(float((s[:, 2] > 0.5).mean()), 3)))
        raw = b''.join(verts + idx)
        write_gz(out / 'anatomy' / f'{stem}.mesh', raw, 6)
        write_gz(out / 'anatomy' / f'{stem}.surface', b''.join(surf), 9)
        log(f'{stem}.mesh: {old["raw_size"]:,} -> {len(raw):,} raw bytes')
    fields = {}
    for g in GROUPS:
        s = np.concatenate([m['surface'] for m in meshes.values() if m['group'] == g])
        fields[g] = dict(vertices=len(s), ao_median=round(float(np.median(s[:, 0])), 3),
                         ao_p95=round(float(np.percentile(s[:, 0], 95)), 3),
                         ao_at_floor=round(float((s[:, 0] <= args.ao_floor + 1e-9).mean()), 3),
                         fat_over_0_1=round(float((s[:, 1] > 0.1).mean()), 3), fat_over_0_5=round(float((s[:, 1] > 0.5).mean()), 3),
                         contact_over_0_1=round(float((s[:, 2] > 0.1).mean()), 3), contact_over_0_5=round(float((s[:, 2] > 0.5).mean()), 3))
        log(f'  {g:9s} ' + ' '.join(f'{k}={v}' for k, v in fields[g].items()))
    report['fields'] = fields
    text = json.dumps(patched, separators=(',', ':'))
    (out / 'anatomy' / 'catalog.json').write_text(text)
    for name in ('catalog.json', 'cardiac.mesh', 'arterial.mesh', 'venous.mesh',
                 'cardiac.surface', 'arterial.surface', 'venous.surface'):
        report['packs'][name] = dict(sha256=sha256((out / 'anatomy' / name).read_bytes()))
    (out / 'heart-bake.json').write_text(json.dumps(report, indent=1) + '\n')
    return meshes


# --------------------------------------------------------------------------- validation

def validate(args, log):
    anatomy, out = Path(args.anatomy), Path(args.out)
    old_cat = json.loads((anatomy / 'catalog.json').read_text())
    new_cat = json.loads((out / 'anatomy' / 'catalog.json').read_text())
    total = sum(len(x) if isinstance(x, list) else len(x['parts']) for x in (
        old_cat, json.loads((anatomy / 'detail/catalog.json').read_text()),
        json.loads((anatomy / 'mr-eye.json').read_text()), json.loads((anatomy / 'extras/catalog.json').read_text())))
    checks, rows, groups = {}, [], {}

    def check(name, ok, detail=''):
        checks[name] = dict(ok=bool(ok), detail=detail)
        log(f'  [{"ok" if ok else "FAIL"}] {name} {detail}')

    # Catalogue: only vertexCount/indexCount/bounds of heart parts may differ.
    same_len = len(old_cat['parts']) == len(new_cat['parts'])
    diffs = []
    for i, (a, b) in enumerate(zip(old_cat['parts'], new_cat['parts'])):
        for k in a:
            if a[k] != b.get(k) and not (a['id'] in GROUP_OF and k in ('vertexCount', 'indexCount', 'bounds')):
                diffs.append((i, k))
        if set(a) != set(b):
            diffs.append((i, 'keys'))
    check('catalog: same part count, order, ids, names, layers', same_len and not diffs and old_cat['concepts'] == new_cat['concepts'],
          f'{len(new_cat["parts"])} parts; unexpected diffs {diffs[:5]}')
    bbox_old_cat = []
    for layer, stem in LAYER_FILES.items():
        old = read_pack(anatomy / f'{stem}.mesh', old_cat, layer)
        new = read_pack(out / 'anatomy' / f'{stem}.mesh', new_cat, layer)  # raises on any size mismatch
        surf_gz = (out / 'anatomy' / f'{stem}.surface').read_bytes()
        surf = np.frombuffer(gzip.decompress(surf_gz), np.uint8).reshape(-1, 4)
        nv = len(new['verts'])
        check(f'{stem}: parses (inflated = 24*V + 4*N from catalogue)', True, f'V={nv:,} N={len(new["idx"]):,}')
        check(f'{stem}: same part order and count', [p['id'] for p in old['parts']] == [p['id'] for p in new['parts']],
              f'{len(new["parts"])} parts')
        check(f'{stem}.surface: one record per vertex', len(surf) == nv, f'{len(surf):,} x 4 bytes')
        bad_ids, bad_idx, bad_pass, bad_norm, bad_neutral = [], [], [], [], []
        for po, pn in zip(old['parts'], new['parts']):
            a, b = pn['v']
            ids = new['verts']['id'][a:b]
            if not (len(ids) and (ids == pn['index'] + 1).all() and 1 <= pn['index'] + 1 <= total):
                bad_ids.append(pn['id'])
            sub = new['idx'][pn['i'][0]:pn['i'][1]]
            if len(sub) % 3 or (len(sub) and (sub.min() < a or sub.max() >= b)):
                bad_idx.append(pn['id'])
            nrm = new['verts']['normal'][a:b, :3].astype(np.float64) / 32767
            if np.abs(np.linalg.norm(nrm, axis=1) - 1).max() > 1e-3:
                bad_norm.append(pn['id'])
            fid = pn['id']
            oa, ob = po['v']
            if fid not in GROUP_OF:
                same_v = old['verts'][oa:ob].tobytes() == new['verts'][a:b].tobytes()
                same_i = np.array_equal(old['idx'][po['i'][0]:po['i'][1]].astype(np.int64) - oa, sub.astype(np.int64) - a)
                if not (same_v and same_i):
                    bad_pass.append(fid)
                if not (surf[a:b] == NEUTRAL).all():
                    bad_neutral.append(fid)
                continue
            pos_new = new['verts']['pos'][a:b].astype(np.float64)
            pos_old = old['verts']['pos'][oa:ob].astype(np.float64)
            cat = np.array(old_cat['parts'][pn['index']]['bounds'])
            d_ship = np.abs(np.concatenate([pos_new.min(0) - pos_old.min(0), pos_new.max(0) - pos_old.max(0)])).max() * 1000
            d_cat = np.abs(np.concatenate([pos_new.min(0) - cat[0], pos_new.max(0) - cat[1]])).max() * 1000
            # Shipped vertices are a subset of the source: each should coincide with a rebaked one
            # (offsets above 1 mm are reported as 1 mm).
            nn, at = Nearest(pos_new * 1000, 1.0).query(pos_old * 1000)
            subset = float(np.where(np.isfinite(nn), nn, 1.0).max())
            # Shipped normals vs rebaked ones at coincident vertices (within 0.01 mm).
            ok = nn <= 0.01
            dots = np.nan
            if ok.any():
                on = old['verts']['normal'][oa:ob, :3][ok].astype(np.float64) / 32767
                nw = new['verts']['normal'][a:b, :3][at[ok]].astype(np.float64) / 32767
                dots = float(np.median((on * nw).sum(1)))
            g = GROUP_OF[fid]
            row = dict(fid=fid, group=g, pack=stem, v_old=ob - oa, v_new=b - a,
                       t_old=(po['i'][1] - po['i'][0]) // 3, t_new=(pn['i'][1] - pn['i'][0]) // 3,
                       bbox_vs_shipped_mm=round(d_ship, 4), bbox_vs_catalog_mm=round(d_cat, 4),
                       shipped_vertex_max_offset_mm=round(subset, 4), normal_dot_median=round(dots, 4))
            rows.append(row)
            gg = groups.setdefault(g, dict(parts=0, v_old=0, v_new=0, t_old=0, t_new=0))
            gg['parts'] += 1
            for k in ('v_old', 'v_new', 't_old', 't_new'):
                gg[k] += row[k]
        check(f'{stem}: every vertex id equals its part pick id (1..{total})', not bad_ids, str(bad_ids[:5]))
        check(f'{stem}: indices stay inside each part', not bad_idx, str(bad_idx[:5]))
        check(f'{stem}: normals unit length', not bad_norm, str(bad_norm[:5]))
        check(f'{stem}: non-heart parts byte-identical', not bad_pass, f'{sum(1 for p in new["parts"] if p["id"] not in GROUP_OF)} passed through {bad_pass[:5]}')
        check(f'{stem}.surface: non-heart vertices neutral (255,0,0,0)', not bad_neutral, str(bad_neutral[:5]))
        raw_new = (out / 'anatomy' / f'{stem}.mesh').read_bytes()
        groups.setdefault('_sizes', {})[stem] = dict(
            shipped_raw=old['raw_size'], shipped_gz=old['gz_size'], rebaked_raw=new['raw_size'], rebaked_gz=len(raw_new),
            surface_raw=len(surf) * 4, surface_gz=len(surf_gz))
    worst_ship = max(r['bbox_vs_shipped_mm'] for r in rows)
    worst_cat = max(r['bbox_vs_catalog_mm'] for r in rows)
    worst_sub = max(r['shipped_vertex_max_offset_mm'] for r in rows)
    check('heart parts: 144 rebaked', len(rows) == 144, str(len(rows)))
    check('heart parts: bbox within 0.5 mm of shipped vertices', worst_ship <= 0.5, f'worst {worst_ship:.4f} mm')
    check('heart parts: bbox within 0.5 mm of catalogue bounds', worst_cat <= 0.5, f'worst {worst_cat:.4f} mm')
    check('heart parts: shipped vertices lie on rebaked vertices', worst_sub <= 0.01 or args.taubin,
          f'worst offset {worst_sub:.4f} mm' + (' (Taubin on)' if args.taubin else ''))
    result = dict(checks=checks, groups=groups, parts=rows, ok=all(c['ok'] for c in checks.values()))
    (out / 'validation.json').write_text(json.dumps(result, indent=1) + '\n')
    write_markdown(out / 'validation.md', result)
    return result


def write_markdown(path, result):
    lines = ['# Heart rebake validation', '', f'Overall: **{"PASS" if result["ok"] else "FAIL"}**', '', '| check | result | detail |', '|---|---|---|']
    for name, c in result['checks'].items():
        lines.append(f'| {name} | {"ok" if c["ok"] else "FAIL"} | {c["detail"]} |')
    lines += ['', '## Sizes (bytes)', '', '| pack | shipped raw | shipped gz | rebaked raw | rebaked gz | .surface raw | .surface gz |', '|---|---:|---:|---:|---:|---:|---:|']
    for stem, s in result['groups']['_sizes'].items():
        lines.append(f'| {stem} | {s["shipped_raw"]:,} | {s["shipped_gz"]:,} | {s["rebaked_raw"]:,} | {s["rebaked_gz"]:,} | {s["surface_raw"]:,} | {s["surface_gz"]:,} |')
    lines += ['', '## Vertex and triangle counts by group', '', '| group | parts | verts shipped | verts rebaked | tris shipped | tris rebaked |', '|---|---:|---:|---:|---:|---:|']
    for g, s in result['groups'].items():
        if g != '_sizes':
            lines.append(f'| {g} | {s["parts"]} | {s["v_old"]:,} | {s["v_new"]:,} | {s["t_old"]:,} | {s["t_new"]:,} |')
    lines += ['', '## Per part', '', '| FJ | group | pack | verts | tris | bbox vs shipped (mm) | bbox vs catalogue (mm) | shipped-vertex offset (mm) | normal dot |', '|---|---|---|---:|---:|---:|---:|---:|---:|']
    for r in result['parts']:
        lines.append(f'| {r["fid"]} | {r["group"]} | {r["pack"]} | {r["v_old"]} → {r["v_new"]} | {r["t_old"]} → {r["t_new"]} | '
                     f'{r["bbox_vs_shipped_mm"]} | {r["bbox_vs_catalog_mm"]} | {r["shipped_vertex_max_offset_mm"]} | {r["normal_dot_median"]} |')
    path.write_text('\n'.join(lines) + '\n')


# --------------------------------------------------------------------------- ZA detail packs

ZA_GROUPS = {
    'wall': ['ZA-5-5', 'ZA-5-8', 'ZA-5-11', 'ZA-5-14'],
    'papillary': ['ZA-5-0', 'ZA-5-3', 'ZA-5-4', 'ZA-5-16'],
    'valve': [f'ZA-5-{i}' for i in (1, 2, 6, 7, 9, 10, 12, 13, 15, 17, 18)],
    'artery': ['ZA-3-211', 'ZA-3-344', 'ZA-3-345', 'ZA-3-29', 'ZA-3-75', 'ZA-3-352'],
    'vein': ['ZA-4-34', 'ZA-4-64', 'ZA-4-138', 'ZA-4-87', 'ZA-4-88'],
    'great': ['ZA-3-52', 'ZA-3-335', 'ZA-4-220', 'ZA-3-59',
              'ZA-4-115', 'ZA-4-120', 'ZA-4-175', 'ZA-4-181',
              'ZA-3-40', 'ZA-4-113', 'ZA-4-172'],
}
ZA_GROUP_OF = {fid: g for g, ids in ZA_GROUPS.items() for fid in ids}


def require(condition, message):
    if not condition:
        raise ValueError(message)


def load_za(root, quantum):
    catalog = json.loads((root / 'detail/catalog.json').read_text())
    base = len(json.loads((root / 'catalog.json').read_text())['parts'])
    # Explicit selection: several coronary branches and roots have no "coronary"
    # or "cardiac vein" in their name. Keep the table in sync with the atlas data.
    manifest = json.loads((root.parent / 'packs/geometry/pack.json').read_text())
    groups = {g['key']: g['parts'] for g in manifest['mesh_groups']}
    heart = next(v for v in manifest['mesh_views'] if v['key'] == 'heart')
    included = {part for k in heart['include'] for part in groups[k]}
    drawn = [p['id'] for p in catalog if p['layer'] == 5 or p['id'] in included]
    require(len(drawn) == len(ZA_GROUP_OF) and set(drawn) == set(ZA_GROUP_OF),
            'ZA heart selection changed; review ZA_GROUPS')
    packs, meshes = {}, {}
    for layer, stem in LAYER_FILES.items():
        pack = read_pack(root / 'detail' / (stem + '.mesh'), catalog, layer, detail_base=base)
        packs[stem] = pack
        for part in pack['parts']:
            fid = part['id']
            start, end = part['v']
            records = pack['verts'][start:end]
            ix = pack['idx'][slice(*part['i'])]
            require(len(records) and (records['id'] == part['index'] + 1).all(), f'{fid}: pick ID')
            require(len(ix) and len(ix) % 3 == 0 and ix.min() >= start and ix.max() < end,
                    f'{fid}: indices outside part')
            if fid not in ZA_GROUP_OF:
                continue
            v = records['pos'].astype(float) * 1000
            f = ix.astype(np.int64).reshape(-1, 3) - start
            w, faces, remap, first, stats = weld(v, f, quantum)
            require((remap >= 0).all(), f'{fid}: missing seam mapping')
            # Use the shipped rest normals, averaged at coincident vertices.
            n = np.zeros_like(w)
            np.add.at(n, remap, records['normal'][:, :3].astype(float))
            lengths = np.linalg.norm(n, axis=1, keepdims=True)
            require((lengths > 0).all(), f'{fid}: invalid normal')
            meshes[fid] = dict(group=ZA_GROUP_OF[fid], name=catalog[part['index'] - base]['name'],
                               pick=part['index'] + 1, mm=w, normals=n / lengths, faces=faces,
                               original=v, triangles=f, remap=remap, first=first, stats=stats)
    return packs, meshes


def geometry_stats(v, f):
    # Count each undirected indexed edge once within its part (including open boundaries).
    pairs = f[:, [[0, 1], [1, 2], [2, 0]]].reshape(-1, 2)
    e, count = np.unique(np.sort(pairs, axis=1), axis=0, return_counts=True)
    return dict(triangles=len(f), edges=len(e), boundary_edges=int((count == 1).sum()),
                length_mm=float(np.linalg.norm(v[e[:, 0]] - v[e[:, 1]], axis=1).sum()))


def group_stats(parts, fields):
    results = {}
    for g in GROUPS:
        ids = [fid for fid, p in parts.items() if p['group'] == g]
        if not ids:
            continue
        s = np.concatenate([fields[fid] for fid in ids]) / 255.
        n = sum(parts[fid]['edges'] for fid in ids)
        results[g] = dict(parts=len(ids), vertices=len(s), triangles=sum(parts[i]['triangles'] for i in ids),
                          edges=n, mean_edge_mm=round(sum(parts[i]['length_mm'] for i in ids) / n, 4),
                          ao_median=round(float(np.median(s[:, 0])), 4),
                          ao_p95=round(float(np.percentile(s[:, 0], 95)), 4),
                          fat_10=round(float((s[:, 1] > .1).mean()), 4),
                          fat_50=round(float((s[:, 1] > .5).mean()), 4),
                          contact_zero=round(float((s[:, 2] == 0).mean()), 4),
                          contact_10=round(float((s[:, 2] > .1).mean()), 4),
                          contact_50=round(float((s[:, 2] > .5).mean()), 4))
    return results


def fj_comparison(directory):
    root = Path(directory) / 'anatomy'
    cat = json.loads((root / 'catalog.json').read_text())
    parts, fields = {}, {}
    for layer, stem in LAYER_FILES.items():
        pack = read_pack(root / (stem + '.mesh'), cat, layer)
        data = gzip.decompress((root / (stem + '.surface')).read_bytes())
        s = np.frombuffer(data, np.uint8).reshape(len(pack['verts']), 4)
        for p in pack['parts']:
            fid = p['id']
            if fid not in GROUP_OF:
                continue
            v = pack['verts']['pos'][slice(*p['v'])].astype(float) * 1000
            f = pack['idx'][slice(*p['i'])].reshape(-1, 3) - p['v'][0]
            parts[fid] = dict(group=GROUP_OF[fid], **geometry_stats(v, f))
            fields[fid] = s[slice(*p['v'])]
    require(set(parts) == set(GROUP_OF), 'Incomplete FJ comparison')
    result = group_stats(parts, fields)
    result['matched_roots'] = group_stats({k: parts[k] for k in fj(3413, 2966, 3645)}, fields)['great']
    result['ventricles'] = group_stats({'FJ2428': parts['FJ2428']}, fields)['wall']
    result['atria'] = group_stats({k: parts[k] for k in fj(2438, 2439)}, fields)['wall']
    return result


def za_report(out, report):
    (out / 'validation.json').write_text(json.dumps(report, indent=2) + '\n')
    params, parts = report['parameters'], report['parts']
    lines = [
        '# Z-Anatomy heart sidecars — PASS', '',
        'Read back all three gzip streams against the shipped detail mesh ranges. Checked every '
        'pick ID, triangle range, sidecar length, AO floor, spare byte, seam copy, mask domain '
        'and neutral record. Both catalogues and the three mesh hashes stayed unchanged.',
        '', '| Detail pack | Parts | Vertices | Drawn | Neutral outside set | Raw bytes | Gzip bytes |',
        '|---|---:|---:|---:|---:|---:|---:|']
    for stem, p in report['packs'].items():
        lines.append(f"| {p['pack']} {stem} | {p['parts']} | {p['vertices']:,} | {p['selected']:,} | "
                     f"{p['neutral']:,} | {p['raw']:,} | {p['gzip']:,} |")
    lines += [
        '', '## Method', '',
        f"AO: {params['rays']} cosine-weighted rays per welded vertex on a {params['voxel']} mm "
        f"voxel grid, floor {params['ao_floor']}. All {len(parts)} selected parts participate. "
        f"Surface sampling: {params['sample_mm']} mm; fat radius {params['fat_radius']} mm; "
        f"wall strip and wall-facing vessel contact radius {params['contact_radius']} mm. "
        "Five coronary artery parts and five cardiac vein parts seed wall fields. The intramural "
        "septal branches (ZA-3-352) receive AO and vessel contact but do not seed epicardial fat "
        "or a wall strip. The bifurcation and pulmonary veins count as great vessels.",
        '',
        'The four chamber meshes have open boundaries and no cavity casts. A separate 48-ray '
        'test against just the four walls classifies a vertex as exposed if at least 25% of '
        'its hemisphere escapes after one smoothing pass. Inner walls and buried interfaces '
        'receive zero fat and wall contact. This is an estimate: deep folds may be excluded and '
        'openings can expose some interior vertices. The cut preview shows the classification.',
        '', '## Geometry', '',
        'Counts use the shipped ZA triangles and the full-resolution welded FJ bake. Mean edge '
        'length is the sum of unique undirected indexed edge lengths divided by their count, '
        'pooled across parts. Groups differ in anatomical coverage; the matched roots row '
        'restricts both sets to ascending aorta, pulmonary trunk and SVC.',
        '', '| Group | ZA parts | ZA triangles | ZA mm | FJ parts | FJ triangles | FJ mm |',
        '|---|---:|---:|---:|---:|---:|---:|']
    za, fj_data = report['groups'], report['fj']

    def geom(p):
        return f"{p['parts']} | {p['triangles']:,} | {p['mean_edge_mm']:.3f}" if p else '— | — | —'

    for g in [*ZA_GROUPS, 'matched_roots', 'cavity']:
        z = za.get(g)
        lines.append(f"| {g} | {geom(z)} | {geom(fj_data.get(g))} |")
    lines += ['', '## Decoded fields', '',
              'Pairs are ZA / FJ. Percentages use all original vertices of each group. '
              'The FJ columns use the 144-part bake including all 17 great-vessel segments.',
              '', '| Group | AO median | AO p95 | Fat > .1 | Fat > .5 | Contact = 0 | Contact > .1 | Contact > .5 |',
              '|---|---:|---:|---:|---:|---:|---:|---:|']
    for g, row in za.items():
        cells = [g]
        for key in ('ao_median', 'ao_p95', 'fat_10', 'fat_50', 'contact_zero', 'contact_10', 'contact_50'):
            fmt = '.3f' if key.startswith('ao') else '.1%'
            cells.append(' / '.join(format(r[key], fmt) if r else '—' for r in (row, fj_data.get(g))))
        lines.append('| ' + ' | '.join(cells) + ' |')
    lines += [
        '', 'Reference targets: intact AO floor 0.52, p95 roughly 0.85–0.95. Section median '
        '0.60–0.66 is a separate measurement. Ventricular fat > .1 / > .5: 53% / 27%; atrial '
        'fat > .1: 21%. The reference separates drape and contact shadow (about 60% zero); '
        'the single contact channel here measures proximity and facing.',
        '', '## Drawn parts and seam mapping', '',
        'Boundary edges are counted on the shipped indices, before welding. Zero boundary '
        'edges can also indicate a closed cap at an abrupt vessel end.',
        '', '| ID | Pick | Name | Vertices | Welded copy | Triangles | Boundary edges |',
        '|---|---:|---|---:|---:|---:|---:|']
    for fid, p in parts.items():
        lines.append(f"| {fid} | {p['pick']} | {p['name']} | {p['vertices']} | {p['welded']} | "
                     f"{p['triangles']} | {p['boundary_edges']} |")
    lines += ['', '## Previews', '',
              'Orthographic diagnostic views of the decoded sidecars, with no studio lighting. '
              'AO: grayscale. Masks: yellow fat, cyan contact over gray walls, red arteries, '
              'purple veins and tan roots. In the 21 mm cut, green marks exposed wall, pink '
        'marks excluded wall and gray marks other parts. The cut has no caps.',
              '', '![Front masks](preview/masks_front.png) ![Back masks](preview/masks_back.png)',
              '![Front AO](preview/ao_front.png) ![Back AO](preview/ao_back.png)',
              '![Wall classification](preview/wall_cut.png) ![Cut masks](preview/masks_cut.png)',
              '', 'Derived from Z-Anatomy via Easy Anat, CC BY-SA 4.0. See '
              '`apps/web/anatomy/detail/DETAIL.md` for credits. Changes: computed occlusion, '
              'epicardial fat and contact weights on the shipped detail geometry.']
    (out / 'validation.md').write_text('\n'.join(lines) + '\n')


def write_png(path, rgb):
    """Unfiltered 8-bit RGB PNG without a Pillow dependency."""
    def chunk(tag, data):
        return struct.pack('>I', len(data)) + tag + data + struct.pack('>I', zlib.crc32(tag + data))
    h, w, _ = rgb.shape
    header = struct.pack('>IIBBBBB', w, h, 8, 2, 0, 0, 0)
    pixels = b''.join(b'\0' + row.tobytes() for row in np.clip(rgb, 0, 255).astype(np.uint8))
    path.write_bytes(b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', header) +
                     chunk(b'IDAT', zlib.compress(pixels)) + chunk(b'IEND', b''))


def za_previews(out, meshes, fields):
    """Orthographic triangle rasterisation of the original indexed meshes and decoded bytes."""
    dest = out / 'preview'
    dest.mkdir(exist_ok=True)
    size = 768
    palette = dict(artery=[225, 75, 58], vein=[133, 95, 190], great=[203, 149, 115])
    for view in ('front', 'back', 'cut'):
        sign = -1 if view == 'back' else 1
        depth = np.full(size * size, -np.inf)
        image = np.zeros((size * size, 7))  # AO/fat/contact, wall classifier and base RGB
        for fid, m in meshes.items():
            v, f = m['original'], m['triangles']
            xy = (v[:, :2] - [22, 1308]) * [sign * 4.85, -4.85] + size / 2
            outer = m['outer'][m['remap']] if 'outer' in m else np.full(len(v), -1.)
            color = palette.get(m['group'], [170, 170, 170])
            attr = np.column_stack((fields[fid][:, :3] / 255., outer, np.tile(color, (len(v), 1))))
            # Batch projected bounding rectangles; test barycentrics at each pixel centre.
            low = np.ceil(xy[f].min(1)).astype(int).clip(0, size)
            high = np.floor(xy[f].max(1)).astype(int).clip(-1, size-1)
            width, height = (high - low + 1).clip(min=0).T
            for start in range(0, len(f), 512):
                sl = slice(start, start+512)
                counts = width[sl] * height[sl]
                ids = np.repeat(np.arange(len(counts)) + start, counts)
                offset = np.arange(len(ids)) - np.repeat(np.cumsum(counts) - counts, counts)
                x = low[ids, 0] + offset % width[ids]
                y = low[ids, 1] + offset // width[ids]
                tri = f[ids]
                a, b, c = xy[tri].transpose(1, 0, 2)
                bx, by = (b-a).T
                cx, cy = (c-a).T
                dx, dy = x-a[:, 0], y-a[:, 1]
                det = bx*cy - by*cx
                det[np.abs(det) < 1e-10] = np.nan
                u, w = (dx*cy - dy*cx)/det, (dy*bx - dx*by)/det
                weights = np.column_stack((1-u-w, u, w))
                z = sign * np.einsum('ij,ij->i', weights, v[tri, 2])
                inside = (weights >= -1e-8).all(1)
                if view == 'cut':
                    inside &= z <= 21
                key = (y*size + x)[inside]
                np.maximum.at(depth, key, z[inside])
                win = z[inside] == depth[key]
                visible = np.flatnonzero(inside)[win]
                image[key[win]] = np.einsum(
                    'ij,ijk->ik', weights[visible], attr[tri[visible]])
        ao, fat, contact, outer = np.split(image[:, :4], 4, axis=1)
        mask = image[:, 4:] * (1-fat) + [255, 215, 35] * fat
        mask = mask * (1-contact) + [0, 236, 235] * contact
        write_png(dest / f'masks_{view}.png', (mask * (.55 + .45*ao)).reshape(size, size, 3))
        if view == 'cut':
            rgb = [50, 210, 130] * outer + [220, 80, 110] * (1-outer)
            rgb[outer[:, 0] < 0] = 155
            rgb[~np.isfinite(depth)] = 0
            write_png(dest / 'wall_cut.png', (rgb * ao).reshape(size, size, 3))
        else:
            write_png(dest / f'ao_{view}.png', np.repeat(ao * 255, 3, axis=1).reshape(size, size, 3))


def za_bake(args, log):
    root, out = Path(args.anatomy).resolve(), Path(args.out).resolve()
    require(not out.is_relative_to(root) and not (out / 'detail').resolve().is_relative_to(root),
            'Choose a staging folder outside anatomy')
    files = ['catalog.json', 'detail/catalog.json'] + [f'detail/{s}.mesh' for s in LAYER_FILES.values()]
    inputs = {path: sha256((root / path).read_bytes()) for path in files}
    params = {k: v for k, v in vars(args).items()
              if k not in ('out', 'anatomy', 'compare_fj', 'validate_only', 'source', 'manifest')}
    manifest = out / 'heart-bake.json'
    if args.validate_only:
        saved = json.loads(manifest.read_text())
        require(inputs == saved['inputs'], 'Shipped inputs differ from bake')
        params = saved['parameters']
    packs, meshes = load_za(root, params['weld_um'] * 1e-3)
    if args.validate_only:
        outer_wall([m for m in meshes.values() if m['group'] == 'wall'], params['voxel'])
    else:
        bake_fields(meshes, args, log)
        (out / 'detail').mkdir(parents=True, exist_ok=True)
    sizes, parts, fields = {}, {}, {}
    for layer, stem in LAYER_FILES.items():
        pack = packs[stem]
        path = out / 'detail' / (stem + '.surface')
        nv = len(pack['verts'])
        if not args.validate_only:
            buf = np.tile(np.array(NEUTRAL, np.uint8), (nv, 1))
            for p in pack['parts']:
                m = meshes.get(p['id'])
                if m is None:
                    continue
                s = m['surface'][m['remap']]
                require(np.isfinite(s).all() and s.min() >= 0 and s.max() <= 1, p['id'])
                buf[slice(*p['v'])] = np.rint(255 * s).astype(np.uint8)
            write_gz(path, buf.tobytes(), 9)
        blob = path.read_bytes()
        raw = gzip.decompress(blob)
        require(len(raw) == 4 * nv, f'{stem}: sidecar length')
        if args.validate_only:
            require(sha256(blob) == saved['packs'][stem]['sha256'], f'{stem}: sidecar changed')
        else:
            require(raw == buf.tobytes(), f'{stem}: read-back mismatch')
        surf = np.frombuffer(raw, np.uint8).reshape(nv, 4)
        require(not surf[:, 3].any() and surf[:, 0].min() >= round(params['ao_floor'] * 255),
                f'{stem}: AO or spare')
        active = 0
        for p in pack['parts']:
            fid = p['id']
            s = surf[slice(*p['v'])]
            if fid not in meshes:
                require((s == NEUTRAL).all(), f'{fid}: non-neutral outside drawn set')
                continue
            m = meshes[fid]
            active += len(s)
            require(np.array_equal(s, s[m['first']][m['remap']]), f'{fid}: seam mismatch')
            g = m['group']
            if g == 'wall':
                require(not s[~m['outer'][m['remap']], 1:3].any(), f'{fid}: inner wall leakage')
            else:
                require(not s[:, 1].any(), f'{fid}: fat outside wall')
            if g in ('papillary', 'valve'):
                require(not s[:, 2].any(), f'{fid}: unexpected contact')
            fields[fid] = s
            parts[fid] = dict(name=m['name'], group=g, pick=m['pick'], pack=layer + 16,
                              first_vertex=p['v'][0], vertices=len(s), welded=len(m['mm']),
                              **geometry_stats(m['original'], m['triangles']))
            if g == 'wall':
                parts[fid]['exposed_vertices'] = int(m['outer'][m['remap']].sum())
        sizes[stem] = dict(pack=layer + 16, parts=len(pack['parts']), vertices=nv, selected=active,
                           neutral=nv-active, raw=len(raw), gzip=len(blob), sha256=sha256(blob))
        log(f'{path}: {active:,}/{nv:,} heart vertices; {len(raw):,} raw / {len(blob):,} gzip')
    require(all(sha256((root / path).read_bytes()) == digest for path, digest in inputs.items()),
            'Input catalogue or pack changed during bake')
    groups = group_stats(parts, fields)
    roots = ('ZA-3-52', 'ZA-3-335', 'ZA-4-220')
    groups['matched_roots'] = group_stats({fid: parts[fid] for fid in roots}, fields)['great']
    for label, ids in [('ventricles', ['ZA-5-8', 'ZA-5-14']), ('atria', ['ZA-5-5', 'ZA-5-11'])]:
        groups[label] = group_stats({fid: parts[fid] for fid in ids}, fields)['wall']
    report = dict(inputs=inputs, parameters=params, packs=sizes, parts=parts, groups=groups,
                  fj=fj_comparison(args.compare_fj) if args.compare_fj else {}, ok=True)
    if not args.validate_only:
        manifest.write_text(json.dumps(report, indent=2) + '\n')
    elif not args.compare_fj:
        report['fj'] = saved['fj']
    za_report(out, report)
    za_previews(out, meshes, fields)
    log('PASS')


def main():
    ap = argparse.ArgumentParser(description=__doc__.split('\n')[0])
    ap.add_argument('--anatomy', required=True, help='shipped apps/web/anatomy (read only)')
    ap.add_argument('--target', choices=['fj', 'za'], default='fj')
    ap.add_argument('--compare-fj', help='completed FJ bake folder for ZA comparison tables')
    ap.add_argument('--source', help='isa_BP3D_4.0_obj_99.zip or a folder of FJ*.obj')
    ap.add_argument('--manifest', help='MANIFEST.tsv holding the sha256 of --source')
    ap.add_argument('--out', required=True)
    ap.add_argument('--weld-um', type=float, default=1.0, help='weld tolerance (micrometres)')
    ap.add_argument('--taubin', type=int, default=0, help='Taubin iterations on coronary arteries/veins (0 = lossless)')
    ap.add_argument('--rays', type=int, default=96)
    ap.add_argument('--voxel', type=float, default=0.4, help='AO voxel size (mm)')
    ap.add_argument('--ao-offset', type=float, default=2.0, help='ray start offset along the normal (voxels)')
    ap.add_argument('--ao-near', type=float, default=1.5, help='full-weight occlusion distance (mm)')
    ap.add_argument('--ao-far', type=float, default=15.0, help='distance where hits weigh --ao-far-weight (mm)')
    ap.add_argument('--ao-far-weight', type=float, default=0.25)
    ap.add_argument('--ao-max', type=float, default=30.0, help='hits beyond this do not occlude (mm)')
    ap.add_argument('--ao-smooth', type=int, default=2, help='1-ring smoothing passes on AO')
    ap.add_argument('--ao-exclude', default=None,
                    help='parts that are not occluders (default: descending aorta and the IVC below the '
                         'diaphragm, which the heart view does not draw); they still receive AO')
    ap.add_argument('--ao-floor', type=float, default=0.52)
    ap.add_argument('--fat-radius', type=float, default=6.0, help='mm')
    ap.add_argument('--contact-radius', type=float, default=1.5, help='mm')
    ap.add_argument('--endo-probe', type=float, default=1.0,
                    help='mm along the normal; inside a cavity cast = endocardium (no fat, no foot)')
    ap.add_argument('--sample-mm', type=float, default=0.3, help='surface sampling for distance queries (mm)')
    ap.add_argument('--seed', type=int, default=7)
    ap.add_argument('--validate-only', action='store_true')
    ap.add_argument('--pure-numpy', action='store_true', help='ignore scipy (slower; for checking the fallbacks)')
    args = ap.parse_args()
    if args.ao_exclude is None:
        args.ao_exclude = '' if args.target == 'za' else 'FJ1931,FJ3427,FJ3659'
    if args.pure_numpy:
        global ndimage, cKDTree
        ndimage = cKDTree = None
    log = lambda s: print(s, flush=True)
    if args.target == 'za':
        if args.taubin or args.source or args.manifest:
            ap.error('ZA uses only shipped geometry; omit --source, --manifest and --taubin')
        if args.ao_exclude:
            ap.error('ZA occluders are fixed to the drawn set')
        return za_bake(args, log)
    if not args.source and not args.validate_only:
        ap.error('--source is required for FJ baking')
    if not args.validate_only:
        build(args, log)
    log('validating ...')
    result = validate(args, log)
    log('PASS' if result['ok'] else 'FAIL')
    sys.exit(0 if result['ok'] else 1)


if __name__ == '__main__':
    main()
