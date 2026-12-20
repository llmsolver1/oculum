"""Prepare right-orbit population templates from Barranco et al., CC BY 4.0.
Run with the path to C_eye_atlas.zip from doi:10.5281/zenodo.13325371.
"""
import gzip
import hashlib
import json
import sys
import zipfile
from pathlib import Path
import nibabel as nib
import numpy as np
from skimage.measure import marching_cubes

source = Path(sys.argv[1])
assert hashlib.md5(source.read_bytes()).hexdigest() == "615ee47cb1b2ef328183a9f6bc0c3e9c"
folder = Path("apps/web/anatomy")
base = len(json.loads((folder/'catalog.json').read_text())['parts']) + len(json.loads((folder/'detail/catalog.json').read_text()))
names = ['Lens','Globe','Optic nerve','Intraconal fat','Extraconal fat','Lateral rectus','Medial rectus','Inferior rectus','Superior rectus']
parts, vertices, triangles = [], [], []
offset = 0
with zipfile.ZipFile(source) as archive:
    for group in ("male", "female"):
        def image(name):
            data = archive.read(f"eye_atlas/{group}/{name}.nii.gz")
            return nib.Nifti1Image.from_bytes(gzip.decompress(data))
        template, labels = image("template"), image("max_prob_map")
        assert np.allclose(template.affine, labels.affine)
        assert nib.aff2axcodes(template.affine) == ("R", "A", "S")
        assert np.allclose(template.header.get_zooms(), 1)
        t1 = template.get_fdata()
        mask = labels.get_fdata()
        assert set(np.unique(mask)) == set(range(10))
        data = np.stack([np.clip(t1*255/np.percentile(t1, 99.95), 0, 255),mask],axis=-1)
        (folder/f"mr-{group}.bin").write_bytes(data.astype('u1').tobytes())
        # Atlas-local, right eye. No spatial registration with the body mesh.
        center = np.argwhere(mask == 2).mean(axis=0)
        for label, name in enumerate(names, 1):
            xyz, faces, normal, _ = marching_cubes((mask == label).astype('f4'), level=0.5)
            xyz = (xyz-center)[:,[0,2,1]] * [-0.001,0.001,0.001]
            normal = normal[:,[0,2,1]] * [-1,1,1]
            v = np.zeros((len(xyz),6),dtype='<f4')
            v[:,:3] = xyz
            v.view('<i2')[:,6:9] = np.rint(normal*32767)
            v.view('<u4')[:,5] = base + len(parts) + 1
            vertices.append(v.tobytes())
            triangles.append((faces+offset).astype('<u4').tobytes())
            offset += len(v)
            parts.append(dict(id=f'MR-{group}-{label}',name=name,conceptId=f'MR-Eye · {group}',layer=9,
                              bounds=[xyz.min(0).tolist(),xyz.max(0).tolist()],vertexCount=len(v),indexCount=faces.size))
(folder/'mr-eye.json').write_text(json.dumps(parts,indent=2)+'\n')
(folder/'mr-eye.mesh').write_bytes(gzip.compress(b''.join(vertices+triangles),mtime=0))
