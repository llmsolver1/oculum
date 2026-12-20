#!/usr/bin/env python3
"""Bake and verify the two OCS1 overview meshes from the shipped model packs.

    # Building meshoptimizer requires a C++ compiler and Python headers.
    python3 -m pip install numpy meshoptimizer==0.2.30a0
    python3 scripts/survey.py
    python3 scripts/survey.py --check    # NumPy only
    python3 scripts/survey.py --context  # full-resolution cross-system bundle

Outputs stay under .tmp/survey/. Rebuild after any model or catalogue change.
Each gzip stream contains OCS1, a u32 count, (pick ID, vertex count, index
count) u32 triples, then one vertex buffer and one global u32 index buffer.
All fields are little-endian. Source licences and credits apply to both LODs.
"""
import argparse
import ctypes
import gzip
import hashlib
import json
from pathlib import Path
import struct

import numpy as np


ROOT = Path(__file__).resolve().parents[1]
WEB = ROOT / "apps/web"
OUT = ROOT / ".tmp/survey"
VERTEX = np.dtype([("pos", "<f4", 3), ("normal", "<i2", 4), ("id", "<u4")])
OVERVIEW = {3, 4, 5, 6, 7, 8, 9, 10, 11, 14, 15}  # body.rs::OVERVIEW_MASK
BOUNDS_EPS = 6e-6  # pack-detail.py rounds vertices to 10 µm, bounds to 1 µm.


def require(ok, message):
    if not ok:
        raise ValueError(message)


def models():
    """Mirror oculum-mesh/build.rs, counting even non-primary parts for pick IDs."""
    manifests = [(json.loads(p.read_bytes()), p.parent)
                 for p in (WEB / "packs").glob("*/models.json")]
    require(sum(m["order"] == 0 for m, _ in manifests) == 1, "expected one base manifest")
    offset = 0
    for manifest, folder in sorted(manifests, key=lambda x: (x[0]["order"], x[1])):
        require(manifest["schema"] == 1, f"unknown schema: {folder}")
        builtin = manifest["order"] == 0
        root = WEB / "anatomy" if builtin else folder
        for src in manifest["sources"]:
            parts = json.loads((root / src["catalog"]).read_bytes())
            if isinstance(parts, dict):
                parts = parts["parts"]
            for model in src["models"]:
                if model.get("primary"):
                    layer = model["layer"]
                    group = {i: p for i, p in enumerate(parts, offset + 1) if p["layer"] == layer}
                    yield (root / model["file"], model.get("visible_as", layer),
                           0 if builtin else offset, group)
            offset += len(parts)


def split(groups):
    # Keep both the continuous ureters and isolated pelves available in the
    # home tier. The visible member of an overlap depends on the active subject.
    home, systems = {}, {}
    for _, layer, _, group in groups:
        for pick, part in group.items():
            require(pick not in home and pick not in systems, f"duplicate primary pick {pick}")
            dst = home if layer in OVERVIEW else systems
            dst[pick] = part
    return {"home": home, "systems": systems}


def check_part(pick, part, vertices, indices):
    name = f'{pick} ({part["id"]})'
    require(len(vertices) and len(indices) and len(indices) % 3 == 0, f"{name}: counts")
    require(np.all(vertices["id"] == pick), f"{name}: pick ID")
    require(indices.max() < len(vertices), f"{name}: index outside part")
    pos = vertices["pos"]
    lo, hi = np.array(part["bounds"])
    require(np.all(pos.min(0) >= lo - BOUNDS_EPS) and np.all(pos.max(0) <= hi + BOUNDS_EPS),
            f"{name}: non-finite position or outside catalogue bounds")
    require(np.all(np.any(vertices["normal"][:, :3], axis=1)), f"{name}: missing normal")


def source(path, base, group):
    data = gzip.decompress(path.read_bytes())
    nv = sum(p["vertexCount"] for p in group.values())
    ni = sum(p["indexCount"] for p in group.values())
    require(len(data) == nv * VERTEX.itemsize + ni * 4, f"{path}: wrong byte count")
    vertices = np.frombuffer(data, VERTEX, nv)
    indices = np.frombuffer(data, "<u4", ni, nv * VERTEX.itemsize)
    v = i = 0
    for pick, part in group.items():
        end, stop = v + part["vertexCount"], i + part["indexCount"]
        pts = vertices[v:end].copy()
        pts["id"] += base
        local = indices[i:stop] - v  # unsigned underflow also fails max check
        check_part(pick, part, pts, local)
        yield pick, pts, local
        v, i = end, stop


def simplifier():
    import meshoptimizer as meshopt

    # Version 0.2.30a0 omits this function's ctypes declaration. Without
    # size_t and float argument types the vertex-lock call has the wrong ABI.
    u = ctypes.POINTER(ctypes.c_uint)
    f = ctypes.POINTER(ctypes.c_float)
    z = ctypes.c_size_t
    fn = meshopt.simplifier.lib.meshopt_simplifyWithAttributes
    fn.argtypes = [u, u, z, f, z, z, f, z, f, z, ctypes.POINTER(ctypes.c_ubyte),
                   z, ctypes.c_float, ctypes.c_uint, f]
    fn.restype = z
    return meshopt.simplify_with_attributes


def clean(pos, faces, *, geometric=False):
    """Strip zero-area and duplicate faces, keeping original order and winding."""
    a, b, c = pos[faces].astype(np.float64).transpose(1, 0, 2)
    faces = faces[np.any(np.cross(b - a, c - a), axis=1)]
    keys = faces
    if geometric:
        # A seam can have identical positions and distinct normals/indices.
        # Deduplicate coincident triangles without welding the seam itself.
        _, ids = np.unique(pos, axis=0, return_inverse=True)
        keys = ids.reshape(-1)[faces]
    x, y, z = np.sort(keys, axis=1).astype(np.uint64).T
    _, first = np.unique((x * len(pos) + y) * len(pos) + z, return_index=True)
    return faces[np.sort(first)]


def anchors(pos, faces, layer):
    # Lock a whole triangle at each extreme. A locked point alone can still
    # disappear if every incident triangle collapses to a line. Preserve
    # intermediate sections of branching vessels and nerves as well.
    corners = np.r_[pos.argmin(0), pos.argmax(0)]
    if layer in {3, 4, 6, 15} and np.ptp(pos, axis=0).max() > 0.045:
        grid = np.floor((pos - pos.min(0)) / 0.04).astype(np.int32)
        _, samples = np.unique(grid @ [1, 128, 16384], return_index=True)
        corners = np.r_[corners, samples]
    incident = np.full(len(pos), -1, dtype=np.int32)
    np.maximum.at(incident, faces.ravel(), np.repeat(np.arange(len(faces)), 3))
    selected = incident[corners]
    lock = np.zeros(len(pos), dtype=np.uint8)
    lock[faces[selected[selected >= 0]]] = 1
    return lock


def fans(faces, n, *, validate=False):
    """Return one vertex per connected fan of faces, splitting pinched branches."""
    # Each corner belongs to its outgoing edge. Join it to the matching
    # corner of the opposite face. Unpaired edges are open boundaries.
    nxt = np.arange(faces.size).reshape(-1, 3)[:, [1, 2, 0]].ravel()
    a = faces.ravel().astype(np.int64)
    b = a[nxt]
    edge = a * n + b
    keys, first = np.unique(edge, return_index=True)
    if validate:
        require(len(first) == len(edge), "non-manifold or inconsistent edge")
    # Split off the entire surplus triangle. Otherwise an indirect path
    # through its neighbours could weld a non-manifold edge back together.
    if len(first) != len(edge):
        extra = np.ones(len(edge), dtype=bool)
        extra[first] = False
        seam = extra.reshape(-1, 3).any(axis=1)
        keep = ~seam[first // 3]
        keys, first = keys[keep], first[keep]
    reverse = (b * n + a)[first]
    j = np.searchsorted(keys, reverse).clip(max=len(keys)-1)
    paired = keys[j] == reverse
    x, y = first[paired], nxt[first[j[paired]]]
    root = np.arange(faces.size)
    while np.any(root[x] != root[y]):
        lo = np.minimum(root[x], root[y])
        hi = np.maximum(root[x], root[y])
        np.minimum.at(root, hi, lo)
        root = root[root]
    return np.unique(root, return_inverse=True)


def area2(pos, faces):
    a, b, c = pos[faces].transpose(1, 0, 2)
    return np.linalg.norm(np.cross(b - a, c - a), axis=1).sum()


def reduce_part(simplify, part, vertices, indices, home):
    pos = vertices["pos"].copy()
    faces = clean(pos, indices.reshape(-1, 3))
    require(len(faces), f'{part["id"]}: no usable source triangles')
    # Reserve the silhouette and a small-structure floor. A fixed triangle
    # ratio alone flattens narrow tubes even when both ends are retained.
    ratio = 0.05 if home else 0.03
    if part["id"] == "FJ2810":
        ratio = 0.45
    target = max(40, round(len(faces) * ratio))
    thin = part["layer"] in {3, 4, 15}
    minimum = 0.60 * area2(pos, faces) if thin else 0
    lock = anchors(pos, faces, part["layer"])
    normals = vertices["normal"][:, :3].astype(np.float32) / 32767
    out = np.empty(faces.size, dtype=np.uint32)
    while target < len(faces):
        count = simplify(out, faces.ravel(), pos, normals, [0.01] * 3, vertex_lock=lock,
                         target_index_count=3 * target, target_error=1.0)
        candidate = out[:count].reshape(-1, 3)
        if not thin or target >= 0.16 * len(faces) or area2(pos, candidate) >= minimum:
            reduced = clean(pos, candidate, geometric=True)
            if len(reduced) >= 24:
                faces = reduced
                break
        target = round(target * 1.65)
    else:
        faces = clean(pos, faces, geometric=True)
    # Only the index stream changes. Preserve source normals, muscle paint
    # (normal.w), positions and picking IDs byte for byte.
    first, remap = fans(faces, len(vertices))
    pts = vertices[faces.ravel()[first]]
    require(np.array_equal(pts["pos"].min(0), pos.min(0)) and
            np.array_equal(pts["pos"].max(0), pos.max(0)), f'{part["id"]}: lost an extremity')
    return pts, remap.astype("<u4")


def bake(groups, wanted, home, full=False):
    simplify = None if full else simplifier()
    rows, vs, ix = [], [], []
    start = 0
    for path, _, base, group in groups:
        if wanted.keys().isdisjoint(group):
            continue
        before = start
        for pick, vertices, indices in source(path, base, group):
            if pick not in wanted:
                continue
            v, i = (vertices,indices) if full else reduce_part(simplify, wanted[pick], vertices, indices, home)
            rows.append(struct.pack("<III", pick, len(v), len(i)))
            vs.append(v.tobytes())
            ix.append((i + start).astype("<u4").tobytes())
            start += len(v)
        print(f"  {path.relative_to(WEB)}: {start - before:,} vertices")
    header = struct.pack("<4sI", b"OCS1", len(rows))
    return gzip.compress(b"".join([header, *rows, *vs, *ix]), compresslevel=9, mtime=0)


def verify(blob, wanted):
    data = gzip.decompress(blob)
    magic, count = struct.unpack_from("<4sI", data)
    require(magic == b"OCS1" and 0 < count == len(wanted), "bad OCS1 header")
    records = list(struct.iter_unpack("<III", data[8:8 + 12 * count]))
    require({r[0] for r in records} == wanted.keys(), "unexpected, missing or duplicate pick IDs")
    nv, ni = sum(r[1] for r in records), sum(r[2] for r in records)
    start = 8 + count * 12
    end = start + nv * VERTEX.itemsize
    require(end + 4 * ni == len(data), "wrong OCS1 byte length")
    vertices = np.frombuffer(data, VERTEX, nv, start)
    indices = np.frombuffer(data, "<u4", ni, end)
    v = i = 0
    for pick, n, m in records:
        part = wanted[pick]
        pts, local = vertices[v:v+n], indices[i:i+m] - v
        check_part(pick, part, pts, local)
        require(m <= part["indexCount"] and m >= min(72, part["indexCount"]), f"{pick}: face count")
        bounds = np.array([pts["pos"].min(0), pts["pos"].max(0)])
        # Base BodyParts3D bounds enclose the source with up to 0.36 mm slack.
        eps = 0.0004 if part["id"].startswith("FJ") else BOUNDS_EPS
        require(np.max(np.abs(bounds - part["bounds"])) <= eps, f"{pick}: lost extent")
        require(len(np.unique(local)) == n, f"{pick}: unused vertex")
        faces = local.reshape(-1, 3)
        require(clean(pts["pos"], faces, geometric=True).size == m, f"{pick}: invalid triangle")
        first, _ = fans(faces, n, validate=True)
        require(len(first) == n, f"{pick}: disconnected vertex fan")
        v += n
        i += m
    print(f"  verified {count:,} parts, {nv:,} vertices, {ni//3:,} triangles, "
          f"{len(data):,} bytes raw, {len(blob):,} gzip, SHA256 {hashlib.sha256(blob).hexdigest()}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="validate existing files without baking")
    parser.add_argument("--context", action="store_true", help="pack the respiratory support structures")
    parser.add_argument("--only", choices=["home", "systems"], help="process just one survey")
    args = parser.parse_args()
    groups = list(models())
    if args.context:
        manifest=json.loads((WEB / "packs/geometry/pack.json").read_bytes())
        ids=set(next(g["parts"] for g in manifest["mesh_groups"] if g["key"]=="lung:context"))
        wanted={i:p for _,_,_,group in groups for i,p in group.items() if p["id"] in ids}
        require(len(wanted)==len(ids), "missing respiratory support part")
        blob=bake(groups,wanted,False,full=True)
        OUT.mkdir(parents=True,exist_ok=True)
        (OUT / "respiratory-context.mesh").write_bytes(blob)
        print(f"{len(wanted)} parts, {len(blob)} bytes")
        return
    for name, wanted in split(groups).items():
        if args.only and args.only != name:
            continue
        path = OUT / f"survey-{name}.mesh"
        print(path.relative_to(ROOT))
        blob = path.read_bytes() if args.check else bake(groups, wanted, name == "home")
        verify(blob, wanted)
        if name == "home":
            require(len(blob) < 3_000_000, "home survey exceeds the first-view budget")
        if not args.check:
            OUT.mkdir(parents=True, exist_ok=True)
            path.write_bytes(blob)


if __name__ == "__main__":
    main()
