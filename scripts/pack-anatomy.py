"""Repack the attributed BodyParts3D archive as independently loadable WebGPU layers.

Offline asset preparation only. Requires Python 3 and numpy. Run at repository root.
"""
import gzip
import json
import pathlib
import sys
import urllib.request

import numpy as np

source = 'https://raw.githubusercontent.com/ashemag/human-atlas/1c38bf35c254a891200d3cedecfd57abebe83d8d/public/'
out = pathlib.Path('apps/web/anatomy')
out.mkdir(exist_ok=True, parents=True)
cache = pathlib.Path(sys.argv[1])
cache.mkdir(exist_ok=True, parents=True)


def fetch(path):
    dest = cache / pathlib.Path(path).name
    if not dest.exists():
        urllib.request.urlretrieve(source + path, dest)
    return dest.read_bytes()


model = json.loads(fetch('models/atlas.json'))
chunks = [gzip.decompress(fetch(c['gzip'].lstrip('/'))) for c in model['chunks']]
systems = 'skeletal muscular connective arterial venous cardiac nervous respiratory digestive urinary endocrine lymphatic sensory reproductive integumentary'.split()
parts = model['parts']
ids = {p['id']: i for i, p in enumerate(parts)}
# Resolve ambiguous keyword matches (e.g. lateral ventricles are not heart chambers).
for concept in model['concepts']:
    layer = {'bone organ': 'skeletal', 'muscle organ': 'muscular'}.get(concept['name'])
    if layer:
        for element in concept['elements']:
            parts[ids[element]]['system'] = layer
for p in parts:
    name = p['name'].lower()
    if name in ('third ventricle', 'fourth ventricle', 'interventricular foramen') or \
            'lateral ventricle' in name or 'choroid plexus' in name:
        p['system'] = 'nervous'
    elif 'papillary muscle' in name:
        p['system'] = 'cardiac'
    elif 'iliotibial tract' in name or 'flexor retinaculum' in name:
        p['system'] = 'connective'
    elif 'gingiva' in name or 'hepatovenous segment' in name:
        p['system'] = 'digestive'
assert len(ids) == len(parts) == 2234
assert set(systems) == {p['system'] for p in parts}
for layer, system in enumerate(systems):
    vertices, triangles = [], []
    offset = 0
    for i, p in enumerate(parts):
        if p['system'] != system:
            continue
        data = chunks[p['chunk']]
        n = p['vertexCount']
        xyz = np.frombuffer(data, '<f4', 3*n, p['positions']).reshape(n, 3)
        normals = np.frombuffer(data, '<i2', 3*n, p['normals']).reshape(n, 3)
        idx = np.frombuffer(data, '<u4', p['indexCount'], p['indices'])
        assert idx.max() < n and len(idx) % 3 == 0
        v = np.zeros((n, 6), dtype='<f4')
        v[:, :3] = xyz
        v.view('<i2')[:, 6:9] = normals
        v.view('<u4')[:, 5] = i + 1
        vertices.append(v.tobytes())
        triangles.append((idx + offset).tobytes())
        offset += n
        p['layer'] = layer
    raw = b''.join(vertices + triangles)
    (out / (system + '.mesh')).write_bytes(gzip.compress(raw, 6, mtime=0))
    print(system, offset, len(raw))
catalog = dict(parts=[{k: p[k] for k in ('id', 'name', 'conceptId', 'bounds', 'layer', 'vertexCount', 'indexCount')} for p in parts],
               concepts=[dict(id=c['id'], name=c['name'], elements=[ids[e] for e in c['elements']]) for c in model['concepts']])
(out / 'catalog.json').write_text(json.dumps(catalog, separators=(',', ':')))
