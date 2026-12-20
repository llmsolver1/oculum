"""Rebuild the CC BY-SA 4.0 detail packs. Python, numpy and DracoPy; see DETAIL.md."""
from pathlib import Path
import gzip
import hashlib
import json
import re
import struct
import sys
import urllib.request

import DracoPy
import numpy as np

cache = Path(sys.argv[1])
cache.mkdir(exist_ok=True, parents=True)
out = Path('apps/web/anatomy/detail')
out.mkdir(exist_ok=True, parents=True)
sources = [
    ('squelette', 'squelette_v2', '81f4c86764'),
    ('muscles', 'muscles_corps', 'a03d716801'),
    ('articulations', 'systemes/sys_articulations', 'fa1f47e12f'),
    ('arteres', 'systemes/sys_arteres', '6446061445'),
    ('veines', 'systemes/sys_veines', '9fe0a138b8'),
    ('coeur', 'systemes/sys_coeur', '7b534a56bd'),
    ('encephale', 'systemes/sys_encephale', '6d51b6753b'),
    ('respiratoire', 'systemes/sys_respiratoire', '20cc3bfde1'),
    ('digestif', 'systemes/sys_digestif', '3c3d5cfd3a'),
    None,  # Retain the separately licensed BodyParts3D urinary layer.
    ('endocrine', 'systemes/sys_endocrine', 'e26c954c10'),
    ('lymphatique', 'systemes/sys_lymphatique', '68a9d49589'),
    ('sens', 'systemes/sys_sens', '8bf326a61e'),
    ('genital', 'systemes/sys_genital', '6205ec0acf'),
    ('attachments', 'insertions_corps', 'bb5b5c689e'),
    ('nerfs', 'systemes/sys_nerfs', '5981cadec6'),
]
layers = 'skeletal muscular connective arterial venous cardiac nervous respiratory digestive urinary endocrine lymphatic sensory reproductive attachments peripheral'.split()
original = json.loads((out.parent/'catalog.json').read_text())
parts = []
manifest = {}


def matrix(node):
    """glTF column-major TRS, including mirrored instances and nested nodes."""
    if 'matrix' in node:
        return np.array(node['matrix']).reshape(4, 4).T
    r = np.eye(4)
    q = np.array(node.get('rotation', [0, 0, 0, 1]))
    x, y, z, w = q/np.linalg.norm(q)
    r[:3, :3] = np.array([
        [1-2*(y*y+z*z), 2*(x*y-z*w), 2*(x*z+y*w)],
        [2*(x*y+z*w), 1-2*(x*x+z*z), 2*(y*z-x*w)],
        [2*(x*z-y*w), 2*(y*z+x*w), 1-2*(x*x+y*y)],
    ]) * node.get('scale', [1, 1, 1])
    r[:3, 3] = node.get('translation', [0, 0, 0])
    return r


def nodes(doc, indices, parent):
    for i in indices:
        node = doc['nodes'][i]
        transform = parent @ matrix(node)
        if 'mesh' in node:
            yield i, node, transform
        yield from nodes(doc, node.get('children', []), transform)


def title(raw):
    if raw.startswith('Z|'):
        _, kind, muscle, side, *_ = raw.split('|')
        return ('Origin' if kind == 'origine' else 'Insertion') + ' · ' + {'l':'Left ', 'r':'Right '}.get(side,'') + muscle
    name = re.sub(r'\.\d+$', '', raw.strip())
    if name.endswith(('.r', '.l')):
        side = 'Right' if name.endswith('.r') else 'Left'
        name = side + ' ' + re.sub(r'^\((.*)\)$', r'\1', name[:-2]).lower()
    return re.sub(r'\(([ivx]+)\)', lambda m: m[0].upper(), name)


def pack(layer, source):
    local, stem, rev = source
    url = f'https://easyanat.com/assets/lod/{stem}.glb?v={rev}'
    path = cache / f'{local}.glb'
    if not path.exists():
        urllib.request.urlretrieve(url, path)
    data = path.read_bytes()
    magic, version, size, length = struct.unpack_from('<4sIII', data)
    assert magic == b'glTF' and version == 2 and len(data) == size
    doc = json.loads(data[20:20+length])
    manifest[layers[layer]] = dict(url=url, sha256=hashlib.sha256(data).hexdigest())
    verts, indices = [], []
    offset = 0
    for i, node, transform in nodes(doc, doc['scenes'][doc['scene']]['nodes'], np.eye(4)):
        name = title(node['name'])
        if layer == 12 and not re.search('lacrimal|eyeball|cornea|iris|sclera|retina|vitreous|zonular', name, re.I):
            continue
        if name.endswith('.g') or re.search('white matter|vestibule|cochlea|semicircular canal|labyrinth', name, re.I):
            continue
        for primitive in doc['meshes'][node['mesh']]['primitives']:
            ext = primitive['extensions']['KHR_draco_mesh_compression']
            view = doc['bufferViews'][ext['bufferView']]
            begin = 28+length+view.get('byteOffset', 0)
            mesh = DracoPy.decode(data[begin:begin+view['byteLength']])
            xyz = mesh.points @ transform[:3, :3].T + transform[:3, 3]
            norm = mesh.normals @ np.linalg.inv(transform[:3, :3])
            norm /= np.maximum(np.linalg.norm(norm, axis=1, keepdims=True), 1e-8)
            faces = mesh.faces.astype('<u4')
            if np.linalg.det(transform[:3, :3]) < 0:
                faces = faces[:, ::-1]
            assert faces.max() < len(xyz) and np.isfinite(xyz).all() and np.isfinite(norm).all()
            if len(faces) < 2:
                continue
            # Vertices retain model coordinates to 10 microns. Normal.w carries the
            # muscle insertion paint, not a per-tissue constant.
            v = np.zeros((len(xyz), 6), dtype='<f4')
            v[:, :3] = xyz.round(5)
            v.view('<i2')[:, 6:9] = np.rint(norm*32767)
            if layer == 1 and mesh.colors is not None:
                scale = 255 if mesh.colors.dtype.itemsize == 1 else 65535
                v.view('<i2')[:, 9] = np.rint(mesh.colors[:, 0].astype(float)*32767/scale)
            v.view('<u4')[:, 5] = len(original['parts']) + len(parts) + 1
            verts.append(v.tobytes())
            indices.append((faces+offset).tobytes())
            offset += len(xyz)
            parts.append(dict(id=f'ZA-{layer}-{i}', name=name, conceptId='Z-Anatomy',
                              bounds=[xyz.min(0).round(6).tolist(), xyz.max(0).round(6).tolist()],
                              layer=layer, vertexCount=len(xyz), indexCount=faces.size))
    packed = gzip.compress(b''.join(verts+indices), compresslevel=5, mtime=0)
    (out / (layers[layer]+'.mesh')).write_bytes(packed)
    print(layers[layer], len(verts), offset, len(packed), flush=True)


for i, source in enumerate(sources):
    if source:
        pack(i, source)
(out/'catalog.json').write_text(json.dumps(parts, separators=(',', ':')))
(out/'sources.json').write_text(json.dumps(manifest, indent=2)+'\n')
