"""Snap teaching landmarks (mm, +X left, +Y superior, +Z anterior) to Z-Anatomy.

Run from the repo root after pack-detail.py; --check verifies landmarks/anchors.rs.
Coordinates refer to this atlas, not patients. Geometry checks verify surface
placement and visibility, not anatomical nomenclature.
"""
import argparse
import gzip
import json
from pathlib import Path

import numpy as np


def skeleton(detail=True, *, indexed=False):
    root = Path("apps/web/anatomy")
    parts = json.loads((root / "catalog.json").read_text())["parts"]
    base = 1
    if detail:
        root /= "detail"
        base += len(parts)
        parts = json.loads((root / "catalog.json").read_text())
    raw = gzip.decompress((root / "skeletal.mesh").read_bytes())
    offset = 0
    indices = sum(p["vertexCount"] * 24 for p in parts if p["layer"] == 0)
    for i, part in enumerate(parts):
        if part["layer"] != 0:
            continue
        n = part["vertexCount"]
        v = np.frombuffer(raw, "<f4", n * 6, offset).reshape(n, 6)
        faces = np.frombuffer(raw, "<u4", part["indexCount"], indices).reshape(-1, 3)
        faces = faces.astype(np.int32) - offset // 24
        assert faces.min() >= 0 and faces.max() < n
        indices += faces.size * 4
        offset += n * 24
        assert np.all(v[:, 5].view("<u4") == base + i)
        vertices = v[:, :3].astype(float) * 1000
        yield (part, vertices, faces) if indexed else (part, vertices)
    assert indices == len(raw)


def paired(single, bilateral):
    return {
        **single,
        **{f"{name} · {side}": (x * sign, y, z)
           for name, (x, y, z) in bilateral.items()
           for side, sign in (("L", 1), ("R", -1))},
    }


# Vertebral tilt varies considerably. Specify each level separately rather
# than scaling a copy of L3. Openings are labelled at their bony margins.
lumbar = [
    # body, upper/lower endplates, canal, pedicle, lamina, superior/inferior
    # articular processes, pars interarticularis, mammillary process
    [(0,1119,10),(0,1130,-8),(0,1103,-8),(0,1119,-27),
     (10,1115,-31),(6,1105,-42),(13,1119,-43),(12,1086,-38),(14,1103,-41),(18,1118,-55)],
    [(0,1085,15),(0,1097,-3),(0,1070,-3),(0,1086,-21),
     (10,1084,-25),(6,1072,-38),(13,1093,-35),(13,1056,-37),(15,1074,-38),(19,1089,-49)],
    [(0,1049,19),(0,1063,2),(0,1034,2),(0,1051,-17),
     (11,1051,-22),(6,1044,-36),(14,1060,-30),(15,1029,-39),(17,1044,-36),(20,1059,-44)],
    [(0,1016,17),(0,1029,0),(0,1001,0),(0,1017,-22),
     (12,1020,-25),(7,1013,-41),(17,1031,-31),(20,1000,-43),(21,1014,-39),(24,1028,-45)],
    [(0,977,9),(0,994,-10),(0,965,-10),(0,985,-28),
     (14,990,-33),(8,986,-48),(20,1003,-34),(21,970,-49),(24,986,-43),(29,1000,-46)],
]

# Endplate heights, posterior body margin (z), lamina (y,z),
# superior articular process (x,y,z).
levels = {
    "C3": (1516,1503,-16,1507,-30,20,1517,-17),
    "C4": (1500,1487,-17,1493,-29,21,1503,-18),
    "C5": (1485,1471,-18,1479,-29,21,1489,-18),
    "C6": (1468,1454,-21,1465,-33,22,1475,-22),
    "C7": (1453,1439,-26,1451,-37,20,1462,-26),
    "T1": (1443,1426,-33,1437,-44,19,1450,-32),
    "T2": (1425,1406,-40,1419,-52,16,1434,-39),
    "T3": (1404,1383,-48,1398,-61,14,1416,-48),
    "T4": (1382,1362,-56,1376,-68,14,1394,-60),
    "T5": (1358,1337,-62,1350,-75,14,1371,-67),
    "T6": (1332,1311,-63,1325,-79,13,1342,-72),
    "T7": (1305,1284,-63,1296,-79,14,1313,-76),
    "T8": (1279,1257,-61,1266,-79,14,1282,-77),
    "T9": (1251,1228,-59,1236,-74,15,1253,-72),
    "T10": (1224,1200,-52,1207,-69,14,1223,-67),
    "T11": (1195,1169,-45,1173,-61,14,1190,-57),
    "T12": (1165,1138,-36,1136,-51,14,1160,-53),
}


def vertebra(level, v):
    x, _, z = v.T
    transverse = v[x.argmax()]
    spinous = v[z.argmin()]
    if level.startswith("L"):
        body, upper, lower, rim, pedicle, lamina, sup, inf, pars, mammillary = lumbar[int(level[1:])-1]
        extra = {"Inferior articular process": inf, "Pars interarticularis": pars,
                 "Mammillary process": mammillary}
    else:
        high, low, back, ly, lz, sx, sy, sz = levels[level]
        cervical = level.startswith("C")
        center = (high + low) / 2
        depth = z.max() - (7 if cervical else 14)
        body, upper, lower = (0,center,z.max()), (0,high,depth), (0,low,depth)
        rim, lamina, sup = (0,center,back), (8,ly,lz), (sx,sy,sz)
        pedicle = (14 if cervical else 10, center+5, back-3)
        # Opposing the superior process of the next vertebra, including
        # the two transitions between regions.
        inf = {
            "C3": (21,1504,-24), "C4": (21,1490,-24), "C5": (21,1477,-25),
            "C6": (19,1463,-28), "C7": (18,1452,-34),
            "T1": (16,1431,-47), "T2": (14,1416,-51), "T3": (15,1395,-61),
            "T4": (14,1371,-69), "T5": (14,1341,-75), "T6": (12,1312,-80),
            "T7": (13,1283,-79), "T8": (15,1252,-76), "T9": (15,1223,-70),
            "T10": (13,1187,-61), "T11": (15,1157,-55), "T12": (13,1118,-46),
        }
        extra = {"Inferior articular process": inf[level]}
    return paired({
        "Vertebral body": body, "Superior endplate": upper, "Inferior endplate": lower,
        "Vertebral foramen": rim, "Spinous process": spinous,
    }, {
        "Pedicle": pedicle, "Lamina": lamina, "Transverse process": transverse,
        "Superior articular process": sup, **extra,
    })


axial = {
    "Frontal bone": paired({
        "Glabella": (0,1621,87), "Frontal squama": (0,1658,82),
        "Nasal part": (0,1605,81),
    }, {
        "Supraorbital margin": (29,1610,78), "Zygomatic process": (48,1606,61),
        "Orbital plate": (25,1606,55), "Parietal border": (39,1686,26),
    }),
    "Occipital bone": paired({
        "Basilar part": (0,1574,8), "Squamous part": (0,1634,-102),
        "Basion": (0,1562,-11), "Opisthion": (0,1557,-47),
    }, {
        "Occipital condyle": (18,1551,-19), "Lambdoid border": (34,1629,-93),
        "Mastoid border": (54,1580,-51),
    }),
    "Sphenoid bone": paired({
        "Body": (0,1582,29), "Clivus": (0,1586,3),
        "Hypophyseal fossa": (0,1594,17), "Dorsum sellae": (0,1602,9),
    }, {
        "Greater wing": (49,1601,35), "Medial pterygoid plate": (14,1561,32),
        "Lateral pterygoid plate": (28,1561,24), "Pterygoid hamulus": (15,1551,30),
    }),
    "Vomer": {"Ala · L": (5,1573,27), "Ala · R": (-5,1573,27),
              "Inferior border": (0,1557,46), "Anterior border": (0,1565,71),
              "Posterior border": (0,1565,26)},
    "Manubrium of sternum": paired({
        "Jugular notch": (0,1400,43), "Sternal angle": (0,1355,83),
    }, {"Clavicular notch": (17,1399,37), "First costal notch": (28,1386,46)}),
    "Body of sternum": paired({
        "Manubrial end": (0,1356,80), "Xiphoid end": (0,1242,103),
        "Anterior surface": (0,1290,103),
    }, {"Third costal notch": (16,1321,87), "Fourth costal notch": (18,1298,94),
        "Fifth costal notch": (23,1276,102)}),
    "Xiphoid process": {"Base": (0,1242,104), "Apex": (0,1221,106)},
    "Atlas (C1)": paired({
        "Anterior tubercle": (0,1541,3), "Facet for dens": (0,1543,-5),
        "Posterior tubercle": (0,1539,-46), "Posterior arch": (10,1543,-37),
    }, {
        "Lateral mass": (13,1542,-16), "Transverse process": (43,1540,-15),
        "Superior articular facet": (18,1549,-14), "Inferior articular facet": (20,1535,-14),
        "Transverse foramen": (27,1542,-13), "Vertebral artery groove": (19,1543,-29),
    }),
    "Axis (C2)": paired({
        "Dens": (0,1551,-9), "Anterior facet of dens": (0,1542,-3),
        "Posterior facet of dens": (0,1543,-15), "Vertebral body": (0,1524,0),
        "Inferior endplate": (0,1519,-7), "Spinous process": (0,1512,-52),
    }, {
        "Lamina": (9,1523,-33), "Transverse process": (27,1519,-13),
        "Superior articular facet": (16,1535,-11), "Inferior articular process": (18,1516,-27),
    }),
    "Sacrum": paired({
        "Promontory": (0,947,-4), "Base": (0,957,-20), "Sacral canal": (0,953,-41),
        "Median sacral crest": (0,908,-93), "Sacral hiatus": (0,882,-91),
        "Apex": (0,866,-81), "Pelvic surface": (0,924,-48),
    }, {
        "Sacral ala": (46,963,-34), "Auricular surface": (57,944,-30),
        "Superior articular process": (22,979,-39), "Sacral cornu": (9,875,-91),
    }),
    "Coccyx": paired({"Base": (0,856,-78), "Apex": (0,830,-73)},
                     {"Coccygeal cornu": (4,861,-78), "Transverse process": (17,853,-76)}),
    "Mandible": paired({"Mental protuberance": (0,1504,83), "Body": (0,1517,84)},
                       {"Head": (44,1577,8), "Neck": (45,1564,10),
                        "Coronoid process": (43,1567,46), "Mandibular notch": (43,1558,30),
                        "Ramus": (47,1541,22), "Angle": (39,1525,14)}),
}

limbs = {
    "temporal bone": {
        "Styloid process": (39,1549,1), "Mastoid process": (52,1562,-26),
        "Zygomatic process": (55,1579,45), "Mandibular fossa": (44,1578,8),
        "Squamous part": (69,1609,4), "Petrous apex": (10,1580,6),
    },
    "parietal bone": {
        "Sagittal border": (0,1705,-10), "Frontal border": (39,1669,28),
        "Occipital border": (33,1627,-89), "Squamous border": (71,1621,-8),
        "Mastoid angle": (60,1590,-51), "Frontal angle": (1,1699,23),
        "Occipital angle": (0,1655,-94), "Sphenoidal angle": (52,1624,43),
    },
    "maxilla": {
        "Frontal process": (7,1605,78), "Zygomatic process": (45,1560,59),
        "Alveolar process": (19,1544,75), "Palatine process": (7,1555,70),
        "Orbital surface": (26,1577,58), "Body": (21,1561,79),
    },
    "zygomatic bone": {
        "Frontal process": (50,1608,63), "Temporal process": (59,1571,33),
        "Maxillary border": (39,1561,62), "Lateral surface": (54,1571,58),
    },
    "palatine bone": {
        "Horizontal plate": (7,1552,49), "Perpendicular plate": (15,1572,42),
        "Pyramidal process": (26,1549,43),
    },
    "nasal bone": {"Frontal border": (3,1605,81), "Internasal border": (0,1594,93),
                   "Inferior border": (6,1575,95)},
    "lacrimal bone": {"Frontal border": (11,1598,72), "Ethmoidal border": (14,1582,63),
                      "Maxillary border": (9,1588,76)},
    "inferior nasal concha bone": {"Anterior end": (10,1563,75),
                                  "Posterior end": (13,1554,41), "Free border": (11,1555,54)},
    "calcaneus": {
        "Calcaneal tuberosity": (72,12,-68), "Sustentaculum tali": (58,54,-40),
        "Posterior talar facet": (82,61,-56), "Cuboid facet": (90,43,-23),
        "Posterior surface": (79,36,-91),
    },
    "talus": {
        "Head": (72,70,-8), "Neck": (76,74,-22), "Trochlea": (74,84,-40),
        "Posterior process": (75,62,-66), "Lateral process": (91,50,-44),
        "Lateral malleolar facet": (93,73,-43), "Medial malleolar facet": (56,74,-42),
    },
    "navicular bone": {"Navicular tuberosity": (53,58,-5), "Talar facet": (71,65,-10),
                       "Dorsal surface": (79,76,-6)},
    # Facets located against the opposing packed joint surfaces.
    "cuboid bone": {"Calcaneal facet": (95,44,-20), "Tuberosity": (95,29,-16),
                    "Dorsal surface": (96,59,-9), "Fourth metatarsal facet": (102,43,8),
                    "Fifth metatarsal facet": (108,33,-2)},
    "medial cuneiform bone": {"Navicular facet": (66,58,5), "First metatarsal facet": (72,49,27),
                              "Plantar base": (70,36,19)},
    "intermediate cuneiform bone": {"Navicular facet": (79,62,4),
                                    "Second metatarsal facet": (88,60,20),
                                    "Dorsal base": (84,71,6), "Plantar apex": (85,47,13)},
    "lateral cuneiform bone": {"Navicular facet": (90,62,-1), "Cuboid facet": (92,50,0),
                               "Third metatarsal facet": (101,52,16), "Dorsal base": (89,67,2)},
    "sesamoid bones of foot": {"Tibial sesamoid": (67,11,71), "Fibular sesamoid": (76,11,70)},
    "capitate bone": {"Head": (265,855,20), "Neck": (259,847,18), "Body": (266,838,10),
                      "Third metacarpal facet": (267,834,22), "Hamate facet": (259,842,16)},
    "hamate bone": {"Hook of hamate": (254,840,33), "Apex": (255,851,18),
                    "Body": (252,839,11), "Triquetral facet": (248,842,19)},
    "lunate bone": {"Radial facet": (256,859,16), "Capitate facet": (259,853,20),
                    "Triquetral facet": (250,851,21)},
    "scaphoid bone": {"Tubercle": (278,855,26), "Waist": (270,853,12),
                      "Proximal pole": (262,860,15), "Distal pole": (276,847,21)},
    "trapezium bone": {"Tubercle": (279,848,34), "Scaphoid facet": (279,852,24),
                       "First metacarpal facet": (287,843,27)},
    "trapezoid bone": {"Scaphoid facet": (276,845,21), "Second metacarpal facet": (278,835,19),
                       "Capitate facet": (272,841,21), "Trapezium facet": (278,842,23)},
    "pisiform bone": {"Palmar surface": (245,845,37), "Triquetral facet": (244,846,28)},
    "triquetrum bone": {"Pisiform facet": (244,846,28), "Hamate facet": (247,842,19),
                        "Lunate facet": (249,851,21)},
    "femur": {
        "Head": (76,871,15), "Neck": (101,842,5), "Greater trochanter": (135,856,-17),
        "Lesser trochanter": (88,795,-24), "Intertrochanteric line": (116,831,4),
        "Intertrochanteric crest": (115,827,-39), "Shaft": (98,641,7),
        "Linea aspera": (101,645,-24), "Popliteal surface": (79,500,-29),
        "Medial epicondyle": (32,467,-35), "Lateral epicondyle": (116,467,-30),
        "Medial condyle": (51,434,-25), "Lateral condyle": (98,434,-24),
        "Intercondylar fossa": (75,454,-37), "Patellar surface": (78,458,1),
        "Adductor tubercle": (43,478,-35),
    },
    "tibia": {
        "Medial condyle": (40,419,-33), "Lateral condyle": (114,417,-37),
        "Intercondylar eminence": (79,433,-36), "Medial plateau": (57,429,-32),
        "Lateral plateau": (99,429,-31), "Tibial tuberosity": (84,399,4),
        "Anterior border": (82,264,-4), "Shaft": (68,220,-29),
        "Medial malleolus": (55,76,-33), "Fibular notch": (93,94,-37),
        "Inferior articular surface": (78,84,-40),
        "Interosseous border": (89,255,-13),
    },
    "fibula": {"Head": (124,401,-39), "Apex": (110,418,-47), "Neck": (114,383,-33),
               "Shaft": (109,243,-40), "Lateral malleolus": (102,55,-52),
               "Talar facet": (95,73,-43)},
    "patella": {"Base": (87,464,7), "Apex": (87,424,5), "Anterior surface": (89,451,19),
                "Medial border": (63,445,10), "Lateral border": (106,445,9),
                "Medial facet": (73,446,0), "Lateral facet": (94,446,0)},
    "hip bone": {
        "Iliac crest": (99,1012,-25), "Iliac fossa": (95,962,1),
        "Anterior superior iliac spine": (120,946,56), "Posterior superior iliac spine": (46,957,-86),
        "Acetabulum": (65,867,-9), "Ischial tuberosity": (44,798,-34),
        "Pubic symphyseal surface": (3,845,33), "Superior pubic ramus": (36,855,30),
        "Inferior pubic ramus": (21,815,20),
        "Auricular surface": (52,933,-35), "Ischial spine": (44,869,-53),
        "Greater sciatic notch": (60,899,-33), "Lesser sciatic notch": (62,851,-52),
        "Pubic tubercle": (16,851,55), "Anterior inferior iliac spine": (97,905,30),
        "Gluteal surface": (134,972,19),
    },
    "humerus": {
        "Head": (148,1387,-28), "Greater tubercle": (191,1394,-26),
        "Lesser tubercle": (171,1382,-2), "Intertubercular groove": (180,1375,-11),
        "Surgical neck": (177,1353,-14), "Shaft": (197,1248,-20),
        "Medial epicondyle": (186,1106,-34), "Lateral epicondyle": (248,1110,-39),
        "Trochlea": (210,1090,-25), "Capitulum": (232,1099,-27),
        "Olecranon fossa": (214,1115,-41),
        "Medial supracondylar ridge": (199,1140,-42),
        "Lateral supracondylar ridge": (239,1140,-50),
        "Deltoid tuberosity": (214,1246,-32),
    },
    "radius": {"Head": (240,1093,-25), "Neck": (240,1075,-31),
               "Radial tuberosity": (228,1059,-29), "Shaft": (256,971,-9),
               "Styloid process": (285,856,17), "Ulnar notch": (256,869,12),
               "Interosseous border": (248,975,-13), "Scaphoid facet": (269,862,15),
               "Lunate facet": (258,861,16)},
    "ulna": {"Olecranon": (211,1111,-46), "Trochlear notch": (211,1101,-43),
             "Coronoid process": (210,1085,-20), "Shaft": (224,980,-15),
             "Head": (246,867,22), "Styloid process": (244,856,12),
             "Radial notch": (227,1085,-35), "Interosseous border": (240,983,-15),
             "Posterior border": (230,1004,-36)},
    "clavicle": {"Sternal end": (11,1397,30), "Shaft": (78,1406,23),
                 "Acromial end": (154,1420,-34), "Superior surface": (59,1414,33),
                 "Inferior surface": (71,1400,29)},
    "scapula": {
        "Acromion": (174,1412,-44), "Coracoid process": (136,1391,1),
        "Glenoid cavity": (148,1381,-25), "Spine": (110,1381,-96),
        "Medial border": (65,1340,-105), "Inferior angle": (93,1254,-101),
        "Infraspinous fossa": (95,1340,-91), "Subscapular fossa": (108,1340,-75),
        "Superior angle": (83,1410,-77), "Lateral border": (126,1309,-76),
        "Supraspinous fossa": (89,1393,-73), "Clavicular facet": (151,1414,-38),
    },
}


def digit(bone, v):
    # In this rest pose toes extend anteriorly and fingers curl anteriorly
    # and inferiorly. Fit the long axis separately, including the thumb.
    axis = np.linalg.eigh(np.cov(v.T))[1][:, -1]
    axis *= np.sign(axis[2])
    short = bone == "middle phalanx of fifth finger of foot"
    if short:  # wider than it is long
        axis = np.array([0., 0., 1.])
    t = v @ axis
    t = (t - t.min()) / np.ptp(t)
    distal = bone.startswith("distal ")
    marks = {"Base": v[t.argmin()], "Distal tuft" if distal else "Head": v[t.argmax()]}
    if not short:
        # Choose a surface vertex in a narrow mid-diaphyseal section.
        marks["Shaft"] = v[abs(t - .5).argmin()]
    if bone == "fifth metatarsal bone":
        marks["Base"] = (np.sign(v[0,0])*109,33,-3)
        marks["Tuberosity"] = v[v[:,2].argmin()]
    return marks


def targets(name, v, detail):
    side, _, bone = name.partition(" ")
    sign = -1 if side == "Right" else 1
    if not detail:
        # BodyParts3D has a different rest pose and a much coarser surface.
        if bone != "femur":
            return {}
        marks = {
            "Head": (78,898,8), "Neck": (103,868,-3),
            "Greater trochanter": (136,884,-26), "Lesser trochanter": (93,821,-41),
            "Shaft": (98,665,-6), "Medial condyle": (50,451,-25),
            "Lateral condyle": (94,451,-22),
        }
    elif name.startswith("Vertebra "):
        return vertebra(bone, v)
    elif "phalanx of" in bone or bone.endswith(("metacarpal bone", "metatarsal bone")):
        return digit(bone, v)
    elif bone.endswith(" rib") and "cartilage" not in bone:
        x, y, z = v.T
        head = v[abs(x).argmin()]
        tip = v[y.argmin()]
        if bone in ("eleventh rib", "twelfth rib"):
            return {"Head": head, "Shaft": v[z.argmin()], "Free end": tip}
        medial = v[abs(x) < 38]
        tubercle = medial[medial[:, 2].argmin()]
        return {"Head": head, "Neck": (head+tubercle)/2, "Tubercle": tubercle,
                "Shaft": v[abs(x).argmax()], "Anterior end": tip}
    elif bone in limbs:
        marks = limbs[bone]
    else:
        return axial.get(name, {})
    return {key: (sign*x, y, z) for key, (x, y, z) in marks.items()}


def sightlines(v, faces, points):
    """Sample orthographic visibility on a 22.5-degree grid and both poles.

    Intersect each viewing ray with the indexed triangles. Allow 0.1 mm
    for anchor rounding at the surface. Bits 112 and 113 are the poles.
    """
    masks = [0] * len(points)
    for bit in range(114):
        yaw = bit % 16 * np.pi / 8
        pitch = ((bit // 16 - 3) if bit < 112 else (-4 if bit == 112 else 4)) * np.pi / 8
        sy, cy = np.sin(yaw), np.cos(yaw)
        sp, cp = np.sin(pitch), np.cos(pitch)
        rotation = np.array([[cy,0,-sy], [-sp*sy,cp,-sp*cy], [cp*sy,sp,cp*cy]])
        projected = v @ rotation.T
        a, b, c = projected[faces.T]
        lo = np.minimum(np.minimum(a,b),c).T
        hi = np.maximum(np.maximum(a,b),c).T
        for n, (x,y,z) in enumerate(points @ rotation.T):
            use = ((lo[0] <= x) & (hi[0] >= x) & (lo[1] <= y) & (hi[1] >= y)
                   & (hi[2] > z + .1)).nonzero()[0]
            origin = a[use]
            dx, dy, dz = ([x,y,z] - origin).T
            ux, uy, uz = (b[use] - origin).T
            vx, vy, vz = (c[use] - origin).T
            det = ux*vy - uy*vx
            with np.errstate(divide="ignore", invalid="ignore"):
                u = (dx*vy - dy*vx) / det
                t = (dy*ux - dx*uy) / det
                blocked = ((u >= 0) & (t >= 0) & (u+t <= 1) & (u*uz + t*vz > dz+.1))
            if not blocked.any():
                masks[n] |= 1 << bit
    return masks


def generate():
    rows = []
    bones = count = 0
    worst = 0
    for detail in (True, False):
        for part, v, faces in skeleton(detail, indexed=True):
            name = part["name"]
            marks = targets(name, v, detail)
            if not marks:
                continue
            bones += 1
            rows.append(f'        "{part["id"]}" => &[ // {name}')
            assert len(marks) < 32
            seen = set()
            points = []
            used = set(faces.ravel())
            for label, point in marks.items():
                dist = np.linalg.norm(v - point, axis=1)
                index = dist.argmin()
                assert index in used, (name, label)
                assert dist[index] < (10 if detail else 16), (name, label, dist[index])
                xyz = np.rint(v[index] * 10).astype(int).tolist()
                assert tuple(xyz) not in seen, (name, label)
                seen.add(tuple(xyz))
                worst = max(worst, np.linalg.norm(v[index] - np.array(xyz)/10))
                assert worst < .087
                points.append(xyz)
                count += 1
            masks = sightlines(v, faces, np.array(points)/10)
            for label, xyz, mask in zip(marks, points, masks):
                assert mask, (name, label, xyz)
                rows.append(f'            ("{label}", {xyz}, 0x{mask:x}),')
            rows.append("        ],")
        print(f"{'Detail' if detail else 'Combined'}: verified {count} anchors on {bones} meshes; "
              f"max vertex error {worst:.5f} mm.")
    return "\n".join(rows)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--check", action="store_true", help="verify the checked-in table without writing")
    args = parser.parse_args()
    path = Path("crates/oculum/src/body/landmarks/anchors.rs")
    table = """// Generated by scripts/landmarks.py
#[rustfmt::skip]
fn anchors(id: &str) -> &'static [Anchor] {
    match id {
""" + generate() + """
        _ => &[],
    }
}
"""
    if args.check:
        if path.read_text() != table:
            raise SystemExit(f"Stale landmark table: {path}")
    else:
        path.parent.mkdir(exist_ok=True)
        path.write_text(table)
