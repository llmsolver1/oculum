"""Rebuild the CC BY-SA 4.0 anatomy extras; see anatomy/extras/README.md."""
import gzip
import hashlib
import json
from pathlib import Path
import struct
import sys
import urllib.request
from urllib.parse import urlsplit

import DracoPy
import numpy as np


root = Path('apps/web/anatomy')
out = root / 'extras'
sources = json.loads((out / 'sources.json').read_text())


def title(name):
    if name.endswith(('.l', '.r')):
        side = 'Left' if name.endswith('.l') else 'Right'
        return f'{side} {name[0].lower()}{name[1:-2]}'
    return name


def pack(cache, layer, stem, first_id):
    source = sources[stem]
    path = cache / Path(urlsplit(source['url']).path).name
    data = path.read_bytes() if path.exists() else urllib.request.urlopen(source['url']).read()
    if hashlib.sha256(data).hexdigest() != source['sha256']:
        raise ValueError(f'Unverified source: {path}')
    if not path.exists():
        path.write_bytes(data)
    length = struct.unpack_from('<I', data, 12)[0]
    doc = json.loads(data[20:20+length])
    # Mixed-source GLBs: only import the reviewed bilateral structures.
    allowed = {f'{name}.{side}' for name in source.get('include', []) for side in 'lr'}
    vertices, indices, parts = [], [], []
    offset = 0
    for i in doc['scenes'][doc['scene']]['nodes']:
        node = doc['nodes'][i]
        # These pinned exports are flat, in model coordinates, with one mesh per part.
        assert set(node) == {'extras', 'mesh', 'name'}
        name = node['extras']['za']
        assert name == node['name'].removesuffix('.001')
        if 'include' in source and name not in allowed:
            continue
        primitive, = doc['meshes'][node['mesh']]['primitives']
        ext = primitive['extensions']['KHR_draco_mesh_compression']
        view = doc['bufferViews'][ext['bufferView']]
        start = 28 + length + view.get('byteOffset', 0)
        mesh = DracoPy.decode(data[start:start+view['byteLength']])
        xyz = mesh.points.astype(float)
        normals = mesh.normals.astype(float)
        normals /= np.linalg.norm(normals, axis=1, keepdims=True)
        faces = mesh.faces.astype('<u4')
        assert faces.max() < len(xyz) and np.isfinite(xyz).all() and np.isfinite(normals).all()

        # Match pack-detail.py: position, packed normal with zero mask, global pick ID.
        v = np.zeros((len(xyz), 6), dtype='<f4')
        v[:, :3] = xyz.round(5)
        v.view('<i2')[:, 6:9] = np.rint(normals * 32767)
        v.view('<u4')[:, 5] = first_id + len(parts)
        vertices.append(v.tobytes())
        indices.append((faces + offset).tobytes())
        offset += len(xyz)
        parts.append(dict(id=f'ZA-X-{layer}-{i}', name=title(name),
                          conceptId='Z-Anatomy', layer=layer,
                          bounds=[xyz.min(0).round(6).tolist(), xyz.max(0).round(6).tolist()],
                          vertexCount=len(xyz), indexCount=faces.size))
    if 'include' in source and sorted(p['name'] for p in parts) != sorted(map(title, allowed)):
        raise ValueError(f'Unexpected selection in {stem}')
    packed = gzip.compress(b''.join(vertices + indices), compresslevel=5, mtime=0)
    (out / f'{stem}.mesh').write_bytes(packed)
    print(stem, len(parts), first_id, len(packed))
    return parts


def main(cache):
    cache.mkdir(parents=True, exist_ok=True)
    base = len(json.loads((root / 'catalog.json').read_text())['parts'])
    base += len(json.loads((root / 'detail/catalog.json').read_text()))
    base += len(json.loads((root / 'mr-eye.json').read_text()))
    parts = []
    for layer, stem in [(16, 'dermatomes'), (17, 'territories'), (18, 'female'),
                        (19, 'ear'), (20, 'pelvis')]:
        parts.extend(pack(cache, layer, stem, base + len(parts) + 1))
    (out / 'catalog.json').write_text(json.dumps(parts, separators=(',', ':')))


if __name__ == '__main__':
    main(Path(sys.argv[1]))
