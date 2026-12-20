#!/usr/bin/env python3
"""Bake independent regional model files, using numpy and scipy.

python3 scripts/regions.py --open assets/open --out apps/web/packs/regional
Source acquisition, licence and the distinction between cropped specimens and
original reconstructions are documented in the regional pack's SOURCES.md.
Authoring coordinates are millimetres. Converted to metres only at export.
"""
import argparse
import csv
import gzip
import hashlib
import json
import struct
import zipfile
from pathlib import Path

import numpy as np
from scipy.interpolate import CubicSpline
from scipy.ndimage import gaussian_filter


def unit(v):
    return v / np.maximum(np.linalg.norm(v, axis=-1, keepdims=True), 1e-14)


def grid(x, y, z, flip=False):
    p = np.stack(np.broadcast_arrays(x, y, z), axis=-1)
    m, n = p.shape[:2]
    a = np.arange(m*n).reshape(m, n)[:-1, :-1].ravel()
    f = np.concatenate((np.stack((a, a+1, a+n+1), 1), np.stack((a, a+n+1, a+n), 1)))
    return p.reshape(-1, 3), f[:, ::-1] if flip else f


def join(meshes):
    vertices, faces, offset = [], [], 0
    for v, f in meshes:
        vertices.append(v)
        faces.append(f+offset)
        offset += len(v)
    return np.concatenate(vertices), np.concatenate(faces)


def tube(line, radii, count=10):
    line = np.asarray(line)
    axis = unit(np.gradient(line, axis=0))
    e = np.eye(3)[np.argmin(np.max(abs(axis), axis=0))]
    u = unit(np.cross(axis, e))
    v = np.cross(axis, u)
    a = np.linspace(0, 2*np.pi, count+1)[None, :, None]
    offset = u[:, None]*np.cos(a)+v[:, None]*np.sin(a)
    points = line[:, None]+np.asarray(radii)[:, None, None]*offset
    return grid(*points.transpose(2, 0, 1))


def ball(origin, axes):
    u, v = np.meshgrid(np.linspace(0, 2*np.pi, 49), np.linspace(-np.pi/2, np.pi/2, 26))
    p, f = grid(np.cos(u)*np.cos(v), np.sin(u)*np.cos(v), np.sin(v))
    return p*axes+origin, f


def glb(folder, suffix):
    manifest = list(csv.DictReader((folder/"raw.manifest.csv").read_text().splitlines()))
    path = next(folder.glob(f"*{suffix}.glb"))
    raw = path.read_bytes()
    assert hashlib.sha256(raw).hexdigest() == next(r["sha256"] for r in manifest if r["path"] == path.name)
    magic, version, length, n = struct.unpack_from("<4sIII", raw)
    assert (magic, version, length) == (b"glTF", 2, len(raw))
    model = json.loads(raw[20:20+n])
    assert all(not {"scale","translation","rotation","matrix"}.intersection(node) for node in model["nodes"])
    def array(i):
        a = model["accessors"][i]
        view = model["bufferViews"][a["bufferView"]]
        start = 28+n+view.get("byteOffset",0)+a.get("byteOffset",0)
        components = {"SCALAR":1,"VEC3":3}[a["type"]]
        dtype = np.dtype({5123:"<u2",5125:"<u4",5126:"<f4"}[a["componentType"]])
        step = view.get("byteStride", components*dtype.itemsize)
        return np.ndarray((a["count"], components),dtype,raw,start,(step,dtype.itemsize))
    meshes = {}
    for m in model["meshes"]:
        part, = m["primitives"]
        xyz = array(part["attributes"]["POSITION"]).astype(float)*1000
        idx = array(part["indices"]).reshape(-1,3).astype(int)
        meshes[m["name"]] = xyz, idx
    return meshes


def bp_skin(root):
    folder = root/"bodyparts3d-4.0/source/dbcls-latest"
    archive = folder/"isa_BP3D_4.0_obj_99.zip"
    with zipfile.ZipFile(archive) as z:
        text = z.read("isa_BP3D_4.0_obj_99/FJ2810.obj").decode().splitlines()
    xyz = np.array([l.split()[1:] for l in text if l.startswith("v ")],float)
    f = np.array([[int(t.split("/")[0])-1 for t in l.split()[1:]] for l in text if l.startswith("f ")])
    return xyz[:,[0,2,1]]*[1,1,-1]+[0,78.1112,-100], f


def crop(mesh, mask):
    p, f = mesh
    f = f[mask[f].all(1)]
    keep, remap = np.unique(f, return_inverse=True)
    return p[keep], remap.reshape(-1,3)


def hand(root):
    p, f = bp_skin(root)
    hand = crop((p,f), (p[:,0]>195)&(p[:,1]<891)&(p[:,1]>700))
    yield "hand", "Left hand surface", "FMA7163", hand
    # Rotate into the distal index phalanx frame. +Y follows the phalanx,
    # and +Z looks at the nail. Keep the centre near its atlas location.
    mid = [306.,747.,79.]
    along = unit(np.array([0.22,-0.54,0.812]))
    across = unit(np.cross(along,[0,-0.8,-0.52]))
    local = (p-mid)@np.stack([across,along,np.cross(across,along)]).T
    u, v, w = local.T
    tip, tris = crop((local,f), (u>-12)&(u<15)&(v>-16)&(v<29)&(abs(w)<16))
    yield "tip", "Left index fingertip", "FMA7163", (tip+mid,tris)
    # Sample the dorsal surface by vertical ray/triangle intersection. This
    # fits the plate to the actual pad and avoids a floating nail.
    x, y = np.meshgrid(np.linspace(-1,1,55),np.linspace(0,1,72))
    yy = -3+20*y+(1.45-3.1*y)*x*x
    xx = 1.65 + (5.55-0.8*(2*y-1)**4)*x
    zz = np.full(x.shape,-np.inf)
    for a,b,c in tip[tris]:
        r, s = b-a, c-a
        det = r[0]*s[1]-r[1]*s[0]
        if abs(det)<1e-8: continue
        i = ((xx-a[0])*s[1]-(yy-a[1])*s[0])/det
        j = ((yy-a[1])*r[0]-(xx-a[0])*r[1])/det
        valid = (i>=-1e-6)&(j>=-1e-6)&(i+j<=1.000001)
        zz[valid] = np.maximum(zz[valid],(a[2]+i*r[2]+j*s[2])[valid])
    assert np.isfinite(zz).all(), "nail template extends past the source surface"
    zz = gaussian_filter(zz,2)
    def plate(offset,scale):
        return grid(xx+mid[0], yy+mid[1], zz+offset+scale*(1-x*x)+mid[2])
    yield "plate", "Nail plate", "Illustration", plate(0.39,0.42)
    yield "bed", "Nail bed", "Illustration", plate(0.05,0.16)
    matrix = plate(0.46,0.44)
    yield "lunula", "Lunula", "Illustration", crop(matrix, (y<0.24*(1-x*x)).ravel())
    yield "edge", "Free edge of nail", "Illustration", crop(matrix, (y>0.906-0.036*x*x).ravel())


def lids(side):
    # Paired surfaces fitted to the corneal bounding boxes in detail/catalog.
    # Positive local X is nasal. Rows follow the lid margin toward the orbital rim.
    sign = 1 if side == "R" else -1
    prefix = "Right" if sign==1 else "Left"
    rng = np.random.default_rng(413)
    def xyz(x,y,z):
        return np.stack(np.broadcast_arrays(-31.175*sign+sign*x,1591.395+y,63.4+z),-1)
    def rim(x,upper):
        u=np.clip(x/12.55,-1.,1.)
        curve=np.maximum(0,1-u*u)**0.78
        return -0.75-0.64*u+curve*(5.32-0.47*u if upper else -3.69-0.15*u)
    def height(x,y):
        r2=x*x+y*y
        z=13.0-0.0025*r2+1.15*np.tanh((x-15.)/4.5)
        for r,origin in [(14.3,0.),(8.82,6.93)]:
            front=origin+np.sqrt(np.maximum(0.,r*r-r2))
            z=np.logaddexp(z*2.7,front*2.7)/2.7
        return z
    for upper in [True,False]:
        label = "upper" if upper else "lower"
        vdir = 1 if upper else -1
        x,t=np.meshgrid(np.linspace(-45.,45.,301),np.linspace(0,1,75))
        y0=rim(x,upper)
        dist=t**1.62*34.
        y=y0+vdir*dist
        z=height(x,y)
        z+=np.exp(-(x/14.)**4)*(0.36*np.exp(-((dist-1.6)/1.5)**2)-
              (1.07 if upper else 0.39)*np.exp(-((dist-5.4+0.006*x*x)/0.82)**2))
        z-=0.29*np.exp(-dist*dist/0.11)*np.clip((12.55-abs(x))/1.85,0,1)
        y-=vdir*0.08*np.clip((abs(x)-12.33)/0.38,0,1)
        mesh=grid(*xyz(x,y,z).transpose(2,0,1),flip=sign*vdir<0)
        yield f"{label}-{side}",f"{prefix} {label} eyelid","Illustration",mesh
        def edge(x):
            y=rim(x,upper)
            return xyz(x,y,height(x,y)-0.25)
        edge_pts=edge(np.linspace(-12.55,12.55,118))
        yield f"rim-{label}-{side}",f"{prefix} {label} lid margin","Illustration",tube(edge_pts,np.full(len(edge_pts),0.17))
        strands=[]
        for row in range(2 if upper else 1):
            for base in np.linspace(-12.33,10.03,76 if upper else 54):
                xb=base+rng.uniform(-0.09,0.09)
                root=edge(xb)+[0,vdir*(0.24+0.22*row),0.28+0.45*row]
                t=np.linspace(0.,1.,10)
                length=rng.uniform(3.9,7.1) if upper else rng.uniform(1.7,3.8)
                length*=1-0.58*(abs(xb+1.85)/12.)**2
                sweep=(xb/16.-0.21+rng.normal(0,0.12))*sign
                path=root+length*np.stack([t*sweep,vdir*(0.31*t+0.61*t*t),0.94*t-0.47*t*t],1)
                strands.append(tube(path,rng.uniform(0.038,0.072)*(1-0.94*t),6))
        yield f"lash-{label}-{side}",f"{prefix} {label} eyelashes","Illustration",join(strands)
    yield f"corner-{side}",f"{prefix} lacrimal caruncle","Illustration",ball(xyz(11.65,-1.21,10.8),[1.61,0.87,1.45])


def thorax():
    # Schematic right-sided ascent between azygos vein and descending aorta,
    # crossing left in the mid thorax and arching into the left venous angle.
    line=np.array([[-6,1106,-23],[-6,1132,-24],[-5,1170,-26],[-4,1210,-31],
                   [-4,1255,-35],[-2,1291,-39],[4,1322,-42],[12,1345,-38],
                   [16,1385,-24],[19,1421,-12],[24,1440,-6],[34,1442,-4],
                   [39,1425,0],[29,1412,9]])
    t=np.linspace(0,len(line)-1,215)
    yield "duct","Thoracic duct","Illustration",tube(CubicSpline(np.arange(len(line)),line)(t),1.65+0.12*np.cos(17*t),18)
    yield "cistern","Cisterna chyli","Illustration",ball([-6,1106,-23],[3.3,12,3.1])
    for i,side in enumerate([-1,1]):
        v=np.linspace(0.,1.,42)
        path=np.stack([-6+side*(17*v+1.7*np.sin(5*v)),1100-32*v,-23+7*v],1)
        yield f"trunk-{i}",("Right" if side<0 else "Left")+" lumbar lymphatic trunk","Illustration",tube(path,1.3-0.35*v)


def fascia():
    # Fascial envelopes are open inferiorly. Omit part of the anterior leaf
    # on the right so the kidney and its position inside the space stay visible.
    for side in (-1,1):
        label="Right" if side<0 else "Left"
        for anterior in (True,False):
            a,b = (0.,np.pi) if anterior else (-np.pi,0.)
            u,v=np.meshgrid(np.linspace(a,b,95),np.linspace(-1.07,1.5,102))
            x=(58+43*np.cos(v)*np.cos(u)+7*np.sin(v))*side
            y=(1105 if side<0 else 1124)+78*np.sin(v)
            z=(-12 if side<0 else -22)+36*np.cos(v)*np.sin(u)+1.2*np.sin(4*u+v)
            p,f=grid(x,y,z,flip=side>0)
            if anterior and side<0:
                p,f=crop((p,f),((u<0.75)|(u>2.65)|(v>0.91)).ravel())
            region="anterior" if anterior else "posterior"
            yield f"{region}-{label[0]}",f"{label} {region} renal fascia","Illustration",(p,f)


def bake(out, stem, layer, parts):
    vs, indices, catalog = [], [], []
    start = 0
    for index,(key,name,concept,(xyz,tri)) in enumerate(parts,1):
        # Merge seam duplicates within a structure only. Preserve local IDs.
        pos,inverse=np.unique(np.round(xyz,5),axis=0,return_inverse=True)
        tri=inverse.ravel()[tri]
        def face_normal(f):
            a,b,c=pos[f].transpose(1,0,2)
            return np.cross(b-a,c-a)
        tri=tri[np.linalg.norm(face_normal(tri),axis=1)>1e-9]
        # Some two-sided HRA sheets repeat a triangle with reversed winding.
        # The studio renders both faces; a second copy cancels its normal.
        _,first=np.unique(np.sort(tri,axis=1),axis=0,return_index=True)
        tri=tri[np.sort(first)]
        normals=np.zeros_like(pos)
        directions=face_normal(tri)
        for i in range(3):np.add.at(normals,tri[:,i],directions)
        keep,remap=np.unique(tri,return_inverse=True)
        for orphan in keep[np.linalg.norm(normals[keep],axis=1)<1e-12]:
            faces=directions[(tri==orphan).any(1)]
            normals[orphan]=faces[np.argmax(np.linalg.norm(faces,axis=1))]
        n=unit(normals[keep])
        pos=(pos[keep]/1000).astype("<f4")
        assert np.isfinite(pos).all() and len(pos)>2 and np.isfinite(n).all()
        assert np.all(np.linalg.norm(n,axis=1)>0.9), key
        vertices=np.zeros(len(pos),dtype=[('xyz','<f4',3),('n','<i2',4),('id','<u4')])
        vertices['xyz']=pos
        vertices['n'][:,:3]=np.rint(n*32767)
        vertices['id']=index
        vs.append(vertices.tobytes())
        indices.append((start+remap).astype('<u4').tobytes())
        start+=len(pos)
        catalog.append(dict(id="REG-"+key,name=name,conceptId=concept,layer=layer,
                            bounds=np.stack([pos.min(0),pos.max(0)]).astype(float).round(8).tolist(),
                            vertexCount=len(pos),indexCount=tri.size))
    blob = gzip.compress(b''.join(vs+indices), compresslevel=9,mtime=0)
    (out/(stem+'.mesh')).write_bytes(blob)
    (out/(stem+'.json')).write_text(json.dumps(catalog,indent=2,ensure_ascii=False)+'\n')
    print(stem,len(catalog),'parts',start,'vertices',len(blob),'bytes')


def main():
    args=argparse.ArgumentParser(description=__doc__)
    args.add_argument('--open',type=Path,required=True)
    args.add_argument('--out',type=Path,required=True)
    opt=args.parse_args()
    opt.out.mkdir(exist_ok=True,parents=True)
    root=opt.open/'hra-regions'
    skin=glb(root/'skin-male/v1.4','-skin')['VH_M_skin']
    face=crop(skin,(skin[0][:,1]>680)&(skin[0][:,2]>-25))
    bake(opt.out,'skin',14,[('face','Facial skin','UBERON:0002097',(face[0]+[0,819,-20],face[1])),*hand(opt.open)])
    bake(opt.out,'lids',12,[*lids('R'),*lids('L')])
    bake(opt.out,'fascia',2,fascia())
    bake(opt.out,'lymph',11,thorax())
    gland=glb(root/'mammary-gland-female-left/v1.1','-l')
    parts=[]
    for key,label,ontology in [('mammary_lobes','Mammary lobes','UBERON:0018140'),
        ('main_lactiferous_ducts','Lactiferous ducts','UBERON:0015134'),
        ('main_lactiferous_sinuses','Lactiferous sinuses','FMA:58088'),
        ('suspensory_ligaments','Suspensory ligaments of breast','FMA:73119')]:
        p,f=gland['VH_F_'+key+'_L']
        parts.append((key,label,ontology,(p+[0,859,44],f)))
    bake(opt.out,'mammary',13,parts)


if __name__ == '__main__':
    main()
