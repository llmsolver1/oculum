"""Staged, count-preserving edits of selected Z-Anatomy heart junctions.

From the project root (NumPy and SciPy):
    python3 -I scripts/heart-junctions.py --anatomy apps/web/anatomy --out .tmp/heart-junctions

Only the existing mesh topology is used. Work in catalogue mm. The sibling
heart-bake.py handles the detail pack layout, heart selection and surface bake.
Derived data: Z-Anatomy via Easy Anat, CC BY-SA 4.0; see anatomy/detail/DETAIL.md.
"""
import argparse
import json
from pathlib import Path
import runpy
import subprocess
import sys

BAKER = Path(__file__).resolve().with_name('heart-bake.py')
hb = runpy.run_path(str(BAKER))
np = hb['np']
require = hb['require']
from scipy.sparse import coo_matrix
from scipy.sparse.csgraph import connected_components, shortest_path


def graph(m, boundary=False):
    e, count = np.unique(np.sort(hb['edges'](m['faces']), 1), axis=0, return_counts=True)
    if boundary:
        e = e[count == 2]  # edges() includes both directions
    nv = len(m['mm'])
    g = coo_matrix((np.ones(len(e)), e.T), shape=(nv, nv)).tocsr()
    return g + g.T


def components(g):
    _, labels = connected_components(g, directed=False)
    return [np.flatnonzero(labels == i) for i in np.unique(labels[g.indices])]


def rings(m):
    """Recover tube sections by graph distance from the smaller original cap."""
    g = graph(m)
    degree = np.diff(g.indptr)
    for comp in components(g):
        tips = comp[degree[comp] > 7]
        if len(tips) != 2:
            continue
        v = m['mm']
        radius = [np.linalg.norm(v[g[i].indices] - v[i], axis=1).mean() for i in tips]
        d = shortest_path(g, indices=tips[np.argmin(radius)], unweighted=True)
        sections = [np.flatnonzero(d == j) for j in range(1, int(d[comp].max()))]
        if all(len(r) == degree[tips[0]] for r in sections):
            yield np.array(sections)


def dot(a, b):
    return np.einsum('...i,...i->...', a, b)


def unit(x):
    return x / np.maximum(np.linalg.norm(x, axis=-1, keepdims=True), 1e-12)


def closest(points, target):
    """Closest point on triangle interiors or clamped edges, plus surface normal."""
    v, f = target['mm'], target['faces']
    a, b, c = v[f].transpose(1, 0, 2)
    normal = unit(np.cross(b-a, c-a))
    result, normals = [], []
    for p in points:
        q = p - normal * dot(p-a, normal)[:, None]
        inside = np.ones(len(f), bool)
        options = []
        for u, w in [(a, b), (b, c), (c, a)]:
            e = w-u
            inside &= dot(normal, np.cross(e, q-u)) >= 0
            t = (dot(p-u, e) / dot(e, e)).clip(0, 1)
            options.append(u + t[:, None]*e)
        q[~inside] = np.inf
        candidates = np.stack([q, *options])
        j, i = np.unravel_index(dot(candidates-p, candidates-p).argmin(), candidates.shape[:2])
        result.append(candidates[j, i])
        normals.append(normal[i])
    return np.array(result), np.array(normals)


def raster(meshes, center, size, scale, basis, selected):
    """Orthographic z buffer, part ID and interpolated view-space normals."""
    depth = np.full(size*size, -np.inf)
    ids = np.full(size*size, -1, int)
    normals = np.zeros((size*size, 3))
    for index, (fid, m) in enumerate(meshes.items()):
        if fid not in selected:
            continue
        pos = (m['mm'] - center) @ basis.T
        xy = pos[:, :2] * [scale, -scale] + size/2
        faces = m['faces']
        lo = np.ceil(xy[faces].min(1)).astype(int).clip(0, size)
        hi = np.floor(xy[faces].max(1)).astype(int).clip(-1, size-1)
        width, height = (hi-lo+1).clip(min=0).T
        for start in range(0, len(faces), 256):
            sl = slice(start, start+256)
            count = width[sl]*height[sl]
            if not count.any():
                continue
            ix = np.repeat(np.arange(len(count))+start, count)
            offset = np.arange(len(ix))-np.repeat(count.cumsum()-count, count)
            x = lo[ix, 0]+offset % width[ix]
            y = lo[ix, 1]+offset // width[ix]
            tri = faces[ix]
            a, b, c = xy[tri].transpose(1, 0, 2)
            bx, by = (b-a).T
            cx, cy = (c-a).T
            dx, dy = x-a[:, 0], y-a[:, 1]
            det = bx*cy - by*cx
            det[np.abs(det) < 1e-10] = np.nan
            u, w = (dx*cy-dy*cx)/det, (dy*bx-dx*by)/det
            weights = np.column_stack((1-u-w, u, w))
            z = dot(weights, pos[tri, 2])
            keep = np.flatnonzero((weights >= -1e-8).all(1))
            key = (y*size+x)[keep]
            np.maximum.at(depth, key, z[keep])
            win = z[keep] == depth[key]
            pix, vis = key[win], keep[win]
            ids[pix] = index
            normals[pix] = np.einsum('ij,ijk->ik', weights[vis], m['normals'][tri[vis]]) @ basis.T
    return depth.reshape(size, size), ids.reshape(size, size), normals.reshape(size, size, 3)


# Section indices below refer to these exact Draco exports, not a future remesh.
PINS = {
    'arterial': '6bec86aed6bf9d159dc731677d56d71fd3d2c865e0816d8604bc6e76df34d632',
    'venous': '2fdaa58b5010d723eed5833a90826a31b14d4659284dc2653b95a43aafa30a17',
    'cardiac': '260f783340f582d104e3ad1e781623035ec7949e6f98a4e0d715bf8f6d793a6a',
}
TRUNK = 'ZA-3-335'
RCA = 'ZA-3-344'
GCV = 'ZA-4-64'
RV = 'ZA-5-14'
LV = 'ZA-5-8'
BIF = 'ZA-3-59'


def protect(v, delta, target, tolerance=.02):
    """Local unilateral constraint. Allow existing overlap, reject extra inward
    motion at close contacts. A nearest-face signed distance is local only;
    it cannot establish volume containment for arbitrary open surfaces.
    """
    moving = np.flatnonzero(np.linalg.norm(delta, axis=1) > 1e-6)
    pos = v[moving]
    q, normal = closest(pos, target)
    floor = np.minimum(dot(pos-q, normal), 0)
    for _ in range(3):
        trial = pos + delta[moving]
        q, normal = closest(trial, target)
        depth = floor - dot(trial-q, normal)
        bad = (depth > tolerance) & (np.linalg.norm(trial-q, axis=1) < 5)
        if not bad.any():
            break
        delta[moving[bad]] += normal[bad]*(depth[bad, None] + tolerance)


def fit_trunk(meshes):
    """Seat the two free rims on actual RV/bifurcation triangles.
    The two targets have different topology:
    the RV has a free boundary, the bifurcation has a rounded closed end.
    """
    m = meshes[TRUNK]
    v = m['mm']
    boundary = graph(m, True)
    rims = sorted(components(boundary), key=lambda r: v[r, 1].mean())
    require(list(map(len, rims)) == [23, 23], 'Unexpected pulmonary trunk rims')
    g = graph(m)
    delta = np.zeros_like(v)
    for r, fid in zip(rims, (RV, BIF)):
        q, normal = closest(v[r], meshes[fid])
        diff = q - v[r]
        # A small inset reduces light leaks across the linear edge between
        # samples. Do not push an already embedded rim further into the target.
        if fid == RV:
            shift = diff + .12 * unit(diff)
        else:
            signed = dot(-diff, normal)
            shift = diff * np.where(signed < 0, np.clip(1-.12/np.maximum(-signed, .001), 0, .8), 1)[:, None]
            shift -= normal * np.where(signed > 0, .10, 0)[:, None]
        # Blend along the rim, then propagate a fraction one row down the tube.
        delta[r] = .86 * shift + .07 * (boundary[r][:, r] @ shift)
        adj = g[:, r]
        degree = np.diff(adj.indptr)
        row = np.setdiff1d(np.flatnonzero(degree), r)
        delta[row] = .29 * (adj[row] @ delta[r]) / degree[row, None]
    # Diffuse displacements, not positions, across the four intervening rows.
    # Single-row extensions badly stretch the short triangles behind the RV.
    delta[rims[0]] = .84*delta[rims[0]] + .08*(boundary@delta)[rims[0]]
    for _ in range(35):
        smooth = g@delta / np.diff(g.indptr)[:, None]
        smooth[np.ravel(rims)] = delta[np.ravel(rims)]
        delta = smooth
    for fid in ('ZA-3-52', 'ZA-5-7', 'ZA-5-13', 'ZA-5-1'):
        protect(v, delta, meshes[fid])
    require(np.max(np.linalg.norm(delta, axis=1)) < 3.9, 'Excessive trunk displacement')
    return v + delta, rims


# Reviewed, interior sections only. All indices run from the smaller cap.
# ID, component first ring vertex, host wall, centre section, half-width, target
# exposed fraction of the existing radius, maximum shift (mm).
COURSES = [
    (GCV, 268, RV, 16., 3., .52, .56),
    (RCA, 2362, LV, 10.5, 2.5, .61, .28),
    (RCA, 2362, RV, 15.5, 2.5, .61, .28),
]


def fit_courses(meshes):
    proposed = {k: meshes[k]['mm'].copy() for k in (GCV, RCA)}
    checks = []
    for fid, start, host, station, width, fraction, limit in COURSES:
        m = meshes[fid]
        tube, = [r for r in rings(m) if r.min() == start]
        v = m['mm']
        centers = v[tube].mean(1)
        ix = np.flatnonzero(np.abs(np.arange(len(tube))-station) < width)
        require(ix[0] > 1 and ix[-1] < len(tube)-2, 'Refuse to move a vessel attachment')
        section = tube[ix]
        center = centers[ix]
        q, n = closest(center, meshes[host])
        # Translate the whole cross-section perpendicular to the vessel. Allow
        # local compression only on the side in contact with another vessel.
        tangent = unit(centers[ix+1] - centers[ix-1])
        outward = unit(n - dot(n, tangent)[:, None] * tangent)
        radius = np.linalg.norm(v[section] - center[:, None], axis=2).mean(1)
        crest = dot(v[section] - q[:, None], n[:, None]).max(1)
        require(np.all(np.linalg.norm(center-q, axis=1) < 1.5*radius), 'Course too deep to adjust')
        window = .5 + .5*np.cos(np.pi*(ix-station)/width)
        amount = np.clip(fraction*radius - crest, 0, limit) * window
        if fid == GCV:
            # Bias away from the adjacent LAD, in the plane of the section.
            outward = unit(outward + .58*unit(np.cross(tangent, n)))
        amount[amount < .04] = 0
        proposed[fid][section] += (outward*amount[:, None])[:, None]
        checks.append((fid, host, section, q, n))
    for fid, other in [(GCV, 'ZA-3-29'), (RCA, 'ZA-4-138')]:
        v = meshes[fid]['mm']
        shift = proposed[fid] - v
        protect(v, shift, meshes[other], .005)
        proposed[fid] = v + shift
    return proposed, checks


def face_vectors(v, f):
    a, b, c = v[f].transpose(1, 0, 2)
    return np.cross(b-a, c-a)


def update(records, m, proposed):
    """Preserve artist normal offsets by rotating source normals with the local
    frame. Touch only changed positions and the normals of their incident faces.
    """
    v, f = m['mm'], m['faces']
    require(np.array_equal(m['remap'], np.arange(len(records))), 'Unexpected split vertices')
    changed = np.any(v != proposed, axis=1)
    records['pos'][changed] = proposed[changed] * .001
    new = records['pos'].astype(float)*1000
    adjacent = np.unique(f[changed[f].any(1)])
    a, b = [hb['vertex_normals'](points, f)[adjacent] for points in (v, new)]
    cross = np.cross(a, b)
    old = m['normals'][adjacent]
    # Rodrigues' shortest rotation from old to new angle-weighted normal.
    turn = np.cross(cross, old)
    rotated = old + turn + np.cross(cross, turn)/(1+dot(a, b))[:, None]
    records['normal'][adjacent, :3] = np.rint(unit(rotated)*32767).astype('<i2')


def stage(root, dest, packs, before, proposal):
    (dest/'detail').mkdir(parents=True, exist_ok=True)
    for file in ('catalog.json', 'detail/catalog.json'):
        (dest/file).write_bytes((root/file).read_bytes())
    for stem, pack in packs.items():
        file = Path('detail') / (stem+'.mesh')
        verts = pack['verts'].copy()
        for p in pack['parts']:
            fid = p['id']
            if fid in proposal:
                update(verts[slice(*p['v'])], before[fid], proposal[fid])
        if verts.tobytes() == pack['verts'].tobytes():
            (dest/file).write_bytes((root/file).read_bytes())
        else:
            hb['write_gz'](dest/file, verts.tobytes()+pack['idx'].tobytes(), 5)
    rebuilt, after = hb['load_za'](dest, .001)
    metrics = {}
    for stem, p in packs.items():
        a, b = p['verts'], rebuilt[stem]['verts']
        require(p['parts'] == rebuilt[stem]['parts'] and np.array_equal(p['idx'], rebuilt[stem]['idx']),
                f'{stem}: topology changed')
        require(np.array_equal(a['id'], b['id']) and np.array_equal(a['normal'][:, 3], b['normal'][:, 3]),
                f'{stem}: pick ID or paint changed')
        for part in p['parts']:
            fid = part['id']
            sl = slice(*part['v'])
            if fid not in proposal:
                require(a[sl].tobytes() == b[sl].tobytes(), f'{fid} changed unexpectedly')
            if fid not in before:
                continue
            src, dst = a[sl], b[sl]
            v, w = [arr['pos'].astype(float)*1000 for arr in (src, dst)]
            d = np.linalg.norm(v-w, axis=1)
            row = dict(name=before[fid]['name'], vertices=len(d), triangles=len(before[fid]['triangles']),
                       moved=int((d > 0).sum()), normals=int(np.any(src['normal'] != dst['normal'], 1).sum()),
                       max_mm=float(d.max()), rms_mm=float(np.sqrt((d*d).mean())))
            if fid in proposal:
                f = before[fid]['triangles']
                x, y = face_vectors(v, f), face_vectors(w, f)
                ratio = np.linalg.norm(y, axis=1) / np.linalg.norm(x, axis=1)
                cosine = dot(unit(x), unit(y))
                lo, hi = v.min(0), v.max(0)
                row.update(min_area_ratio=float(ratio.min()), max_area_ratio=float(ratio.max()),
                           max_face_turn_deg=float(np.degrees(np.arccos(cosine.min().clip(-1, 1)))),
                           proposed_bounds_m=[(w.min(0)/1000).tolist(), (w.max(0)/1000).tolist()],
                           beyond_old_bounds_mm=float(np.maximum(lo-w.min(0), w.max(0)-hi).clip(min=0).max()))
                require(np.max(np.abs(np.linalg.norm(dst['normal'][:, :3]/32767., axis=1)-1)) < .001,
                        f'{fid}: non-unit normals')
                require(np.isfinite(w).all() and cosine.min() > .5 and ratio.min() > .4 and ratio.max() < 2,
                        f'{fid}: local distortion {row}')
            metrics[fid] = row
    return after, metrics


def measure(before, after, rims, checks):
    result = {}
    for label, meshes in [('before', before), ('after', after)]:
        trunk = meshes[TRUNK]
        g = graph(trunk, True)
        for fid, r in zip((RV, BIF), rims):
            # Include edge interiors: a rim vertex can touch while its chord misses.
            i, j = g.nonzero()
            keep = (i < j) & np.isin(i, r)
            a, b = trunk['mm'][i[keep]], trunk['mm'][j[keep]]
            samples = np.vstack([trunk['mm'][r], *[a + t*(b-a) for t in (.25, .5, .75)]])
            q, _ = closest(samples, meshes[fid])
            d = np.linalg.norm(samples-q, axis=1)
            result.setdefault('trunk to '+fid, {})[label] = dict(
                rim_median_mm=float(np.median(d[:len(r)])), rim_max_mm=float(d[:len(r)].max()),
                sampled_median_mm=float(np.median(d)), sampled_max_mm=float(d.max()))
        for fid, host, section, q, n in checks:
            points = meshes[fid]['mm'][section]
            height = dot(points-q[:, None], n[:, None]).max(1)
            result.setdefault(fid+' over '+host, {})[label] = dict(
                crest_mm=height.tolist(), min_crest_mm=float(height.min()))
    return result


def check_neighbors(before, after):
    """Track only changed vertices, and only local contacts. This is not a
    mesh-to-mesh intersection certificate, especially near non-manifold joins.
    """
    rows = {}
    for fid, others in [(GCV, ['ZA-3-29']), (RCA, ['ZA-4-138']),
                        (TRUNK, ['ZA-3-52', 'ZA-5-7', 'ZA-5-13', 'ZA-5-1'])]:
        v, w = before[fid]['mm'], after[fid]['mm']
        moving = np.any(v != w, axis=1)
        for other in others:
            samples = []
            for points in (v[moving], w[moving]):
                q, n = closest(points, before[other])
                signed = dot(points-q, n)
                samples.append(np.where(np.linalg.norm(points-q, axis=1) < 5, np.maximum(-signed, 0), 0))
            a, b = samples
            rows[fid+' vs '+other] = dict(before_mm=float(a.max()), after_mm=float(b.max()),
                                           max_added_mm=float((b-a).clip(min=0).max()))
            require((b-a).max() < .03, f'Check {fid} contact with {other}')
    return rows


def basis(direction):
    z = unit(np.array(direction, float))
    x = unit(np.cross([0, 1, 0], z))
    return np.stack([x, np.cross(z, x), z])


def diagnostics(out, before, after):
    views = [
        ('heart', [22, 1308, 24], 158, [0, .1, 1]),
        ('trunk_rv', [28, 1328, 49], 52, [-.23, .05, 1]),
        ('trunk_fork', [31, 1345, 31], 49, [1, .32, -.3]),
        ('great_vein', [53, 1298, 61], 19, [.88, .25, .41]),
        ('right_coronary', [6, 1258, 17], 27, [-.52, -.83, -.46]),
    ]
    colors = {TRUNK: [235, 155, 88], BIF: [215, 120, 81], RCA: [246, 78, 55], GCV: [99, 166, 244]}
    palette = dict(artery=[204, 74, 59], vein=[123, 108, 183], great=[179, 115, 96])
    counts = {}
    for name, center, width, direction in views:
        images = []
        size = 576
        counts[name] = {}
        for label, meshes in [('before', before), ('after', after)]:
            _, ids, n = raster(meshes, center, size, size/width, basis(direction), meshes.keys())
            base = np.array([colors.get(k, palette.get(m['group'], [160, 137, 130]))
                             for k, m in meshes.items()] + [[0, 0, 0]])
            n = unit(n)
            n[n[:, :, 2] < 0] *= -1
            light = .4+.6*np.maximum(0, n @ unit(np.array([-.45, .6, .8])))
            image = base[ids]*light[:, :, None]
            image[ids < 0] = [22, 20, 23]
            images.append(image)
            counts[name][label] = {k: int((ids == i).sum()) for i, k in enumerate(meshes) if k in colors}
        hb['write_png'](out/(name+'.png'), np.hstack([images[0], np.zeros((size, 5, 3)), images[1]]))
    return counts


def report(out, result):
    rows = [
        '# Heart junctions: staged proposal', '',
        'Same 38-part selection as the ZA surface bake. No inserted branches, topology edits, '
        'changes to pick IDs, changes to catalogue files or edits to chamber geometry.',
        '', '## Attachment distances (mm)', '',
        'Distances are unsigned to the nearest target triangle. The sampled maximum also '
        'includes three points inside each rim edge. A small distance can be a gap or an overlap.',
        '', '| Pulmonary trunk target | Rim median, before → after | Rim maximum | Sampled maximum |',
        '|---|---:|---:|---:|']
    for key, name in [(RV, 'RV outflow'), (BIF, 'Pulmonary bifurcation')]:
        r = result['measurements']['trunk to '+key]
        cells = [f"{r['before'][k]:.3f} → {r['after'][k]:.3f}"
                 for k in ('rim_median_mm', 'rim_max_mm', 'sampled_max_mm')]
        rows.append('| '+name+' | '+' | '.join(cells)+' |')
    rows += ['', '## Coronary courses', '',
             'The following values measure the lowest crest among the reviewed cross-sections, '
             'relative to the original local wall tangent planes. Negative indicates a hidden '
             'crest on that plane. These are geometric measurements, not inferred physiology.',
             '', '| Vessel / wall | Before (mm) | After (mm) |', '|---|---:|---:|']
    for fid, _, host, *_ in COURSES:
        r = result['measurements'][fid+' over '+host]
        rows.append(f"| {fid} / {host} | {r['before']['min_crest_mm']:.3f} | {r['after']['min_crest_mm']:.3f} |")
    rows += ['', '## Validation and release limitations', '',
             'All three packs were reinflated and checked against the unchanged catalogue. '
             'Indices, pick IDs, tendon paint and unselected part records were compared bytewise. '
             'The three sidecars were regenerated from the staged mesh positions and normals; '
             'see `fields/validation.md` and `fields/heart-bake.json` for read-back checks and hashes.',
             '', 'The pulmonary rims each have 23 vertices. They remain open, with different '
             'topology from their neighbours. A small local inset reduces light leaks. This '
             'fit does not make a watertight union. The constraint against the ascending aorta, '
             'leaflets and adjacent coronary vessels uses local triangle normals at moved '
             'vertices. Existing overlaps remain and triangle interiors can still intersect.',
             '', 'No lumens were cut. The ascending aorta and SVC have rounded closed ends '
             '(terminal fan heights about 2.0 and 1.5 mm). Neither has an inner contour or a '
             'measured wall thickness. The two open pulmonary rims are anatomical junctions, '
             'not exposed cut ends. Preserve the source until lumen or continuation geometry '
             'can be registered independently.',
             '', 'Keep this as a visual review candidate. Check oblique and cut views, dynamic '
             'poses, and full-body continuations before release. The original catalogue bounds '
             'are unchanged; the table below records any overshoot. Refresh affected bounds '
             'before relying on them for precise section or culling tests. `metrics.json` '
             'includes `proposed_bounds_m` and the per-neighbour contact checks.',
             '', '## Changed parts', '',
             '| ID | Positions | Normals | Max shift mm | RMS mm | Face area ratio | Max turn | Bounds overshoot mm |',
             '|---|---:|---:|---:|---:|---:|---:|---:|']
    for fid, r in result['parts'].items():
        if r['moved']:
            rows.append(f"| {fid} | {r['moved']} | {r['normals']} | {r['max_mm']:.3f} | "
                        f"{r['rms_mm']:.3f} | {r['min_area_ratio']:.2f}–{r['max_area_ratio']:.2f} | "
                        f"{r['max_face_turn_deg']:.1f}° | {r['beyond_old_bounds_mm']:.3f} |")
    rows += ['', '## Diagnostic views', '',
             'Original on the left, proposed on the right. Identical orthographic camera '
             'and simple directional lighting, no AO, shader displacement, or post-processing. '
             'Amber: pulmonary trunk. Blue: great cardiac vein. Bright red: RCA.']
    for name in result['visible_pixels']:
        rows += ['', f'![{name}]({name}.png)']
    rows += ['', '## All selected parts', '',
             '| ID | Name | Vertices | Triangles | Positions changed | Normals changed |',
             '|---|---|---:|---:|---:|---:|']
    for fid, r in result['parts'].items():
        rows.append(f"| {fid} | {r['name']} | {r['vertices']} | {r['triangles']} | {r['moved']} | {r['normals']} |")
    rows += ['', 'Derived from Z-Anatomy via Easy Anat, CC BY-SA 4.0. See the shipped '
             '`apps/web/anatomy/detail/DETAIL.md` for source credits. Changes: local junction '
             'and course alignment, corresponding normal rotations and regenerated surface weights.']
    (out/'report.md').write_text('\n'.join(rows)+'\n')
    (out/'metrics.json').write_text(json.dumps(result, indent=2, allow_nan=False)+'\n')


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument('--anatomy', type=Path, required=True)
    parser.add_argument('--out', type=Path, required=True)
    args = parser.parse_args()
    root, out = args.anatomy.resolve(), args.out.resolve()
    require(out == BAKER.parent.parent/'.tmp/heart-junctions', 'Use .tmp/heart-junctions for staging')
    require(not out.is_relative_to(root) and not root.is_relative_to(out), 'Overlapping input and output')
    if out.exists():
        require(not any(p.is_symlink() or (p.is_file() and p.stat().st_nlink > 1)
                        for p in out.rglob('*')), 'Linked files in staging directory')
    dest = out/'anatomy'
    files = ['catalog.json', 'detail/catalog.json'] + [f'detail/{s}.mesh' for s in PINS]
    original = {f: hb['sha256']((root/f).read_bytes()) for f in files}
    for stem, pin in PINS.items():
        require(original['detail/'+stem+'.mesh'] == pin, 'Input geometry changed: '+stem)
    packs, before = hb['load_za'](root, .001)
    proposal, checks = fit_courses(before)
    proposal[TRUNK], rims = fit_trunk(before)
    after, metrics = stage(root, dest, packs, before, proposal)
    measurements = measure(before, after, rims, checks)
    neighbors = check_neighbors(before, after)
    for name, pair in measurements.items():
        if name.startswith('trunk'):
            require(pair['after']['sampled_max_mm'] < pair['before']['sampled_max_mm'], name)
        else:
            require(pair['after']['min_crest_mm'] > pair['before']['min_crest_mm'], name)
    print('Rebaking the staged geometry', flush=True)
    subprocess.run([sys.executable, '-I', str(BAKER), '--target', 'za', '--anatomy', str(dest),
                    '--out', str(out/'fields')], check=True)
    validation = json.loads((out/'fields/validation.json').read_text())
    require(validation['ok'], 'Surface validation failed')
    sizes = {}
    for stem in PINS:
        file = 'detail/'+stem+'.surface'
        (dest/file).write_bytes((out/'fields'/file).read_bytes())
        require(hb['sha256']((dest/file).read_bytes()) == validation['packs'][stem]['sha256'], file)
        mesh = 'detail/'+stem+'.mesh'
        sizes[stem] = dict(before=(root/mesh).stat().st_size, after=(dest/mesh).stat().st_size,
                           surface=(dest/file).stat().st_size)
    for f in files:
        require(original[f] == hb['sha256']((root/f).read_bytes()), f'Source changed: {f}')
        if f.endswith('.json') or f == 'detail/cardiac.mesh':
            require(original[f] == hb['sha256']((dest/f).read_bytes()), f'Unexpected change: {f}')
    print('Rendering diagnostic pairs', flush=True)
    visible = diagnostics(out, before, after)
    result = dict(inputs=original, staged=validation['inputs'], sizes=sizes, parts=metrics, neighbors=neighbors,
                  measurements=measurements, visible_pixels=visible)
    update_bounds(dest, metrics)
    report(out, result)
    print('Validated:', out/'report.md')


def update_bounds(dest, metrics):
    """Keep the original file formatting outside the corrected bounds."""
    catalog = dest/'detail/catalog.json'
    source = catalog.read_text()
    for part in json.loads(source):
        fix = metrics.get(part['id'], {})
        if fix.get('beyond_old_bounds_mm', 0) <= 0.006:
            continue
        begin = source.index('"bounds":', source.index('"id":"' + part['id'] + '"')) + len('"bounds":')
        end = source.index(']]', begin)+2
        bounds = [[round(x, 6) for x in xyz] for xyz in fix['proposed_bounds_m']]
        source = source[:begin] + json.dumps(bounds, separators=(',', ':')) + source[end:]
    catalog.write_text(source)


if __name__ == '__main__':
    main()
