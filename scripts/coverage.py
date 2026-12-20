"""Offline mesh audit. Run python3 scripts/coverage.py > docs/easyanat/coverage.md."""
from collections import Counter, defaultdict
import gzip
import json
import math
from pathlib import Path
import re
import struct


ROOT = Path(__file__).resolve().parents[1]
DATA = ROOT / "apps/web/anatomy"
COMMON = ("skeletal muscular connective arterial venous cardiac nervous respiratory "
          "digestive urinary endocrine lymphatic sensory reproductive").split()
EXTRAS = {16: "dermatomes", 17: "territories", 18: "female", 19: "ear", 20: "pelvis"}
CHILD_PACKS = {"Eye and ear": "ear", "Urinary": "pelvis"}

# Dedicated file correspondence, not a classification of every mesh in the file.
LAYERS = {
    "Skeleton": "skeletal", "Muscles": "muscular", "Heart": "cardiac",
    "Arteries": "arterial", "Veins": "venous", "Nerves": "peripheral",
    "Brain and spinal cord": "nervous", "Eye and ear": "sensory",
    "Dermatomes": "dermatomes", "Sensory territories": "territories",
    "Respiratory": "respiratory", "Digestive": "digestive", "Urinary": "urinary",
    "Genital": "reproductive", "Female genital": "female", "Endocrine": "endocrine",
    "Lymphatic": "lymphatic", "Joints": "connective",
}

# Word-bounded expressions for selected, anatomically specific badge comparisons.
# Use the indicated file only: e.g. cerebral ventricles are not heart cavities.
GROUPS = {
    "Heart": {
        "Cavities": r"^(left|right) (atrium|ventricle)$",
        "Papillary muscles": "papillary muscle", "Valves": "leaflet",
    },
    "Eye and ear": {
        "Lacrimal apparatus": "lacrimal|nasolacrimal",
        "Ear": "auditory tube|tympanic membrane|cochlear nerve|cochlear nucleus|vestibulocochlear nerve",
        "Eye": "eyeball|cornea|iris|sclera|retina|vitreous|zonular",
    },
    "Dermatomes": {
        "Trigeminal V1–V3": "V[1-3]", "Cervical C2–C8": "C[2-8]",
        "Thoracic T1–T12": "T([1-9]|1[0-2])", "Lumbar L1–L5": "L[1-5]",
        "Sacral S1–S5": "S([1-3]|4-S5)$",
    },
    "Sensory territories": {
        "Head and neck": "auricular|occipital|mandibular|maxillary|ophthalmic|supraclavicular|cervical",
        "Upper limb": "axillary|arm|forearm|median|musculocutaneous|radial|ulnar",
        "Trunk and perineum": "intercostal|genitofemoral|ilio-inguinal|iliohypogastric|clunial|posterior rami|pudendal",
        "Lower limb": "tibial|fibular|femoral|thigh|plantar|obturator|saphenous|sural",
    },
    "Respiratory": {
        "Nasal cartilages": "cartilage", "Segmental bronchi": "segmental bronchus",
        "Main and lobar bronchi": "(main|intermediate|lobar) bronchus",
        "Pleura": "pleura", "Lobes and segments": "(lobe|segment) of (left|right) lung",
    },
    "Digestive": {
        "Salivary glands": "parotid|submandibular|sublingual",
        "Oesophagus and stomach": "oesophagus|stomach",
        "Liver and segments": "liver",
    },
    "Urinary": {"Bladder": "urinary bladder", "Renal pelvis": "renal pelvis"},
    "Genital": {"Vas deferens": "ductus deferens", "Seminal vesicle": "seminal gland"},
    "Female genital": {
        "Uterus, tubes, ovaries": "(body|cervix|fundus|isthmus) of uterus|uterine tube|^(left|right) ovary",
        "Vagina": "^vagina$",
        "Perineal muscles": "bulbospongiosus|sphincter|ischiocavernosus|levator ani|perineal",
        "Vulva and clitoris": "clitoris|vestibule|orifice|labium|mons pubis",
        "Bladder, urethra, ureters": "bladder|urethra|ureter",
        "Sigmoid colon": "sigmoid colon", "Rectum and anal canal": "rectum|anal canal",
        "Arteries": "artery|arteries", "Veins": "veins?",
        "Ligaments": "^(left|right) .*ligament",
        "Peritoneum and pouches": "peritoneum|pouch|broad ligament",
        "Bony pelvis": "hip bone|sacrum|coccyx",
    },
    "Endocrine": {"Adrenal gland": "suprarenal gland"},
    "Lymphatic": {"Spleen, thymus, tonsils": "spleen|thymus|tonsil"},
}

# Separate from badge comparisons: search across all anatomy files, excluding patches.
PROBES = {
    "Skeleton / tooth": ["femur", "vertebra l3|third lumbar vertebra", "tooth", "enamel|dentine|dentin|cementum", "dental pulp"],
    "Muscles": ["diaphragm", "supraspinatus", "vastus intermedius", "pronator quadratus"],
    "Heart and vessels": ["ophthalmic artery", "sinoatrial node|atrioventricular node"],
    "CNS / orbit": ["cavernous sinus", "lens", "optic nerve", "white matter", "optic canal"],
    "CNS / hearing": ["auditory tube", "tympanic membrane", "vestibular nerve", "vestibulocochlear nerve",
                      "cochlear nerve", "cochlear nucleus", "cochlea", "organ of corti|stereocilia"],
    "PNS": ["brachial plexus", "median nerve", "sciatic nerve", "dermatome", "myotome", "cutaneous territory"],
    "PNS / relations": ["axilla|cubital fossa|carpal tunnel", "femoral triangle|popliteal fossa|tarsal tunnel"],
    "Respiratory": ["vocal fold", "pulmonary alveolus|alveolar sac|alveolar-capillary barrier"],
    "Digestive": ["pancreas", "hepatic lobule|hepatocyte|hepatic sinusoid"],
    "Urogenital": ["kidney", "renal pelvis", "nephron|renal corpuscle", "uterus|ovary|vagina|vulva|clitoris"],
    "Endocrine": ["pituitary gland", "adenohypophysis|neurohypophysis"],
}


def load(name):
    return json.loads((DATA / name).read_text(encoding="utf-8"))


def verify_extra(data, part, pick, offset, index_start):
    """Validate all XYZ extrema, vertex ownership and triangle references."""
    end = offset + part["vertexCount"]
    vertices = memoryview(data)[24 * offset:24 * end]
    points = []
    for x, y, z, owner in struct.iter_unpack("<3f8xI", vertices):
        if owner != pick or not all(map(math.isfinite, (x, y, z))):
            raise ValueError(f"Bad vertex in {part['id']}")
        points.append((x, y, z))
    for axis, coords in enumerate(zip(*points)):
        low, high = (row[axis] for row in part["bounds"])
        # extras.py rounds vertices to 5 decimals, bounds to 6, in metres.
        if not (low < high and abs(min(coords) - low) <= 6e-6 and abs(max(coords) - high) <= 6e-6):
            raise ValueError(f"Bounds mismatch in {part['id']} axis {axis}")
    indices = memoryview(data)[index_start:index_start + 4 * part["indexCount"]]
    if any(not offset <= v < end for v, in struct.iter_unpack("<I", indices)):
        raise ValueError(f"Triangle crosses part boundary in {part['id']}")


def verify(folder, parts, files, base):
    """Check gzip integrity, packed sizes and picking IDs at both ends of each span."""
    packs = defaultdict(list)
    for i, part in enumerate(parts, base + 1):
        key = files[part["layer"]]
        packs[key].append((i, part))
    for key, entries in packs.items():
        path = folder / (key + ".mesh")
        with gzip.open(path) as stream:
            data = stream.read()
        vertex_bytes = 24 * sum(p["vertexCount"] for _, p in entries)
        offset = indices = 0
        for i, part in entries:
            n, m = part["vertexCount"], part["indexCount"]
            if n < 3 or m < 3 or m % 3:
                raise ValueError(part["id"])
            if key in EXTRAS.values():
                verify_extra(data, part, i, offset, vertex_bytes + 4 * indices)
            for vertex in (offset, offset + n - 1):
                if struct.unpack_from("<I", data, vertex * 24 + 20)[0] != i:
                    raise ValueError(f"{path}: unexpected picking ID for {part['id']}")
            offset += n
            indices += m
        if len(data) != offset * 24 + indices * 4:
            raise ValueError(f"{path}: catalog size mismatch")
        del data
    return {key: [part for _, part in entries] for key, entries in packs.items()}


def reference():
    text = (ROOT / "docs/easyanat/3d-atlas.md").read_text(encoding="utf-8")
    table = text.split("| Layer switch |")[1].split("\n\n")[0]
    layers = {}
    for name, description in re.findall(r"^\| (.*?) \| (.*?) \|$", table, re.M):
        layers[name] = {k: int(v) for k, v in re.findall(r"([^;]+?) (\d+)(?:; |$)", description)}
    if layers.keys() != LAYERS.keys() or any(not v for k, v in layers.items() if k != "Skeleton"):
        raise ValueError("Review layer mappings against 3d-atlas.md")
    return layers


def labels(parts):
    return {" ".join(p["name"].casefold().split()) for p in parts}


def count(parts, pattern):
    match = re.compile(r"\b(?:" + pattern + r")\b", re.I).search
    return sum(bool(match(p["name"])) for p in parts)


def whole_labels(parts, pattern):
    match = re.compile(r"(?:left |right )?(?:" + pattern + r")(?: \([ivx]+\))?", re.I).fullmatch
    return sum(bool(match(p["name"])) for p in parts)


def check_extras(packs, ref, urinary):
    if set(packs) != set(EXTRAS.values()):
        raise ValueError("Incomplete supplemental catalog")
    sources = load("extras/sources.json")
    layers = {key: name for name, key in {**LAYERS, **CHILD_PACKS}.items()}
    for key, parts in packs.items():
        layer = layers[key]
        names = labels(parts)
        if key in CHILD_PACKS.values():
            allowed = {f"{side} {name.casefold()}" for side in ("left", "right")
                       for name in sources[key]["include"]}
            if names != allowed:
                raise ValueError(f"Unexpected bilateral selection for {key}")
        elif GROUPS[layer].keys() != ref[layer].keys():
            raise ValueError(f"Review supplemental labels for {layer}")
        if len(names) != len(parts):
            raise ValueError(f"Duplicate labels in {key}")
        for part in parts:
            if sum(count([part], expr) for expr in GROUPS[layer].values()) != 1:
                raise ValueError(f"Ambiguous or missing badge for {part['name']}")
            side, _, name = part["name"].partition(" ")
            if side not in ("Left", "Right"):
                if key != "female":
                    raise ValueError(f"Unsided map: {part['name']}")
                continue
            opposite = "Right" if side == "Left" else "Left"
            midpoint = sum(row[0] for row in part["bounds"]) / 2
            if (f"{opposite} {name}".casefold() not in names
                    or midpoint * (1 if side == "Left" else -1) <= 0):
                raise ValueError(f"Missing pair or reversed side: {part['name']}")
    base = {p["name"]: p for p in urinary}
    for part in packs["pelvis"]:
        side = part["name"].split()[0]
        lo, hi = part["bounds"]
        for organ in ("kidney", "ureter"):
            other = base[f"{side} {organ}"]
            low, high = other["bounds"]
            if any(max(a, b) >= min(c, d) for a, b, c, d in zip(lo, low, hi, high)):
                raise ValueError(f"Disjoint bounds: {part['id']} and {other['id']}")


def dimensions(parts):
    axes = [zip(*(p["bounds"][i] for p in parts)) for i in (0, 1)]
    return " × ".join(f"{1000 * (max(hi) - min(lo)):.1f}" for lo, hi in zip(*axes))


def main():
    ref = reference()
    catalog = load("catalog.json")
    bp, concepts = catalog["parts"], catalog["concepts"]
    za, mr = load("detail/catalog.json"), load("mr-eye.json")
    extras = load("extras/catalog.json")
    base = len(bp) + len(za) + len(mr)
    all_parts = bp + za + mr + extras
    if len({p["id"] for p in all_parts}) != len(all_parts):
        raise ValueError("Duplicate part ID")
    b = verify(DATA, bp, COMMON + ["integumentary"], 0)
    z = verify(DATA / "detail", za, COMMON + ["attachments", "peripheral"], len(bp))
    verify(DATA, mr, {9: "mr-eye"}, len(bp) + len(za))
    supplemental = verify(DATA / "extras", extras, EXTRAS, base)
    check_extras(supplemental, ref, b["urinary"])
    detail = [p for k, parts in z.items() if k != "attachments" for p in parts]
    anatomy = detail + extras
    z.update(supplemental)
    links = {(c["id"], i) for c in concepts for i in c["elements"]}
    if any(not 0 <= i < len(bp) for _, i in links):
        raise ValueError("Invalid FMA element index")
    verified = sum(k in z or k in b for k in LAYERS.values())
    print(f"""# Packaged anatomy vs Easy Anat

**{verified} of {len(ref)} documented layer switches have a corresponding mesh pack**
({sum(k in z and k not in supplemental for k in LAYERS.values())} detail, {sum(k in supplemental for k in LAYERS.values())} supplemental and one BP urinary base).
Two more supplemental packs contribute to existing switches. **Ear is partial:
{len(z['ear'])} records versus a badge of {ref['Eye and ear']['Ear']}; both cochleae are excluded.**
This measures available geometry, not working controls, complete layers or scene parity.
The [desktop inventory](3d-atlas.md) counts 323 navigation paths, including repeated
views. It supplies no object manifest against which to compute scene completeness.

Regenerate offline from the repository root with Python 3:

```sh
python3 scripts/coverage.py > docs/easyanat/coverage.md
```

## Layer evidence

Rows count catalog records in the indicated `.mesh` files under
[BodyParts3D](../../apps/web/anatomy/ATTRIBUTION.md) (BP) and
[Z-Anatomy detail](../../apps/web/anatomy/detail/DETAIL.md) including
[supplemental packs](../../apps/web/anatomy/extras/README.md) (ZA).
The script checks unique part IDs, gzip decoding, triangle counts, unpacked length
and first/last picking IDs per vertex span. A dash means no corresponding file.
BP nervous includes peripheral nerves too; it is listed once. Connective includes
joint-associated tissues. The sensory file alone does not establish ear coverage.

| Reference switch | Pack | BP | ZA |
|---|---|---:|---:|""")
    badge_parts = {}
    for name in ref:
        key = LAYERS[name]
        path = f"extras/{key}" if key in supplemental else key
        layer_parts = z.get(key, [])
        if name in CHILD_PACKS:
            child = CHILD_PACKS[name]
            path += f" + extras/{child}"
            layer_parts = layer_parts + supplemental[child]
        badge_parts[name] = layer_parts + (b[key] if key == "urinary" else [])
        print(f"| {name} | {path} | {len(b.get(key, [])) or '—'} | {len(layer_parts) or '—'} |")
    print(f"""
BP has **{len(bp):,}** meshes including {len(b['integumentary'])} integumentary records.
ZA has **{len(anatomy):,}** anatomical and map meshes ({len(detail):,} detail + {len(extras)} supplemental) plus **{len(z['attachments']):,}** attachment
patches. Layer 14 means skin-related anatomy in BP but attachments in ZA.
MR-Eye adds {len(mr)} surfaces in its own coordinate system ({len(labels(mr))} labels repeated
across two templates); its layer 9 is not urinary. [Voxel derivatives](../../apps/web/anatomy/voxels/README.md)
and [CT](../../apps/web/anatomy/volumes/README.md) are not additional atlas parts.

## Supplemental geometry and relationships

The combined catalog has {len(all_parts):,} records in BP → detail → MR-Eye → extras order.
For extras, every vertex has the expected one-based picking ID and finite XYZ;
every triangle indexes its own part. Measured part extrema agree with catalog
bounds within 0.006 mm (packing precision). Dimensions below are the union of
part bounds in model axes, not measurements of individual organs.

| Layer | Pack | IDs | Vertices | Triangles | X × Y × Z (mm) | Sided pairs |
|---:|---|---|---:|---:|---|---:|""")
    for layer, key in EXTRAS.items():
        parts = supplemental[key]
        ids = [base + i for i, p in enumerate(extras, 1) if p["layer"] == layer]
        if ids != list(range(ids[0], ids[-1] + 1)):
            raise ValueError(f"Noncontiguous IDs: {key}")
        print(f"| {layer} | {key} | {ids[0]}–{ids[-1]} | "
              f"{sum(p['vertexCount'] for p in parts):,} | "
              f"{sum(p['indexCount'] for p in parts)//3:,} | {dimensions(parts)} | "
              f"{count(parts, '^Left')} |")
    targets = {s.replace("cutaneous territory of ", "") for s in labels(z["territories"])}
    matched = targets & labels(z["peripheral"])
    female = labels(z["female"])
    ureters = ", ".join(p["id"] for p in b["urinary"] if p["name"].endswith(" ureter"))
    print(f"""
Every sided label has an opposite-side counterpart and the expected bounding-box
midpoint sign (left +X, right −X). S4–S5 is one combined surface per side.
Dermatomes and named nerve territories are separate maps, not myotomes.
Removing “cutaneous territory of” yields **{len(matched)} of {len(targets)}** exact same-side
peripheral-pack label matches. The {len(targets - matched)} unmatched labels may describe branches,
groups or synonyms. A label match is not an explicit innervation edge.

The female pelvic pack includes adjacent anatomy: {len(female & labels(detail))} labels recur in detail and
{len(female & labels(bp))} in BP ({len(female & labels(detail) & labels(bp))} in both). Retain separate model instances;
these overlaps do not establish spatial registration.

The ear and renal pelvis labels match the bilateral [source allowlists](../../apps/web/anatomy/extras/sources.json).
The six ear pairs are auditory tubes, tympanic membranes, cochlear nerves,
vestibulocochlear nerves (VIII), and anterior and posterior cochlear nuclei.
**Neither cochlea is included.** The nerves and nuclei are distinct from the
sensory organs; the badge difference alone cannot establish reference membership.

`extras/pelvis` contains only the left and right renal pelves. Each bounding box
overlaps the same-side BP kidney and ureter boxes on all three axes. The BP
ureters ({ureters}) already include collecting-system geometry according
to the [pack notes](../../apps/web/anatomy/extras/README.md). The new surfaces
are separately selectable; box overlap proves neither registration nor continuity.

## Selected child badges

These are word-bounded filters on the listed ZA packs and BP urinary base.
The script includes aliases (e.g. suprarenal for adrenal) and counts components
(e.g. valve leaflets and salivary ducts). Equal counts do not verify membership.
Regional partitions such as muscle groups lack authoritative membership in the
catalogs. For extras, each record matches exactly one inferred group. We assign
supraclavicular territories to head and neck, clunial territories to trunk and
perineum, the broad ligament to peritoneal folds, the perineal body to the
perineal muscle group and the external urethral orifice to vulvar anatomy.
These are grouping conventions, not verified reference memberships.
Unchecked badges are unknown, not missing. Never sum UI badges as entities.

| Switch | Group | Badge | Pack hits | Difference |
|---|---|---:|---:|---:|""")
    diffs = Counter()
    for layer, patterns in GROUPS.items():
        for group, badge in ref[layer].items():
            if group not in patterns and layer not in ("Genital", "Endocrine", "Urinary"):
                continue
            hits = count(badge_parts[layer], patterns.get(group, re.escape(group)))
            diffs[hits == badge] += 1
            print(f"| {layer} | {group} | {badge} | {hits} | {hits-badge:+d} |")
    print(f"""
Of {sum(map(len, ref.values()))} documented numeric badges, **{sum(diffs.values())}** were scored:
**{diffs[True]}** numerical matches and **{diffs[False]}** {'difference' if diffs[False] == 1 else 'differences'}.

## Cross-pack checks for scene topics

Cells show **whole label / containing phrase** counts across all body packs except
patches. Whole labels allow a leading side and trailing Roman nerve number.
Phrase hits also include branches and supporting structures: the ZA kidney hits
are intrarenal arteries and veins. Zero means no matching label, not necessarily absent
geometry: a foramen can be part of a bone, a tunnel a space between structures.

| Topic | Label probe | BP | ZA |
|---|---|---:|---:|""")
    results = Counter()
    for topic, patterns in PROBES.items():
        for pattern in patterns:
            x, y = count(bp, pattern), count(anatomy, pattern)
            results[bool(x), bool(y)] += 1
            print(f"| {topic} | {pattern.replace('|', ' or ')} | "
                  f"{whole_labels(bp, pattern)} / {x} | {whole_labels(anatomy, pattern)} / {y} |")
    print(f"""
Phrase matches: **{results[True, True]}** both, **{results[True, False]}** BP only,
**{results[False, True]}** ZA only, **{results[False, False]}** neither. These are selected
terms, not a sample from which to estimate overall coverage.
ZA stores {count(z['nervous'], 'lens')} lens records in `nervous`. Word boundaries prevent
“cochlear nerve” from matching “cochlea”. Territory names containing
a nerve name raise phrase counts without adding nerve meshes.

## Overlap and anatomical relationships

After case and whitespace normalization, retaining side, BP has {len(labels(bp)):,}
distinct labels and ZA anatomy {len(labels(anatomy)):,}; **{len(labels(bp) & labels(anatomy)):,}**
are shared. These are candidate duplicates, not equivalences. Synonyms, Roman
numerals, segmentation and different coordinate frames preclude a unique anatomy
total by addition or name subtraction.

BP parts carry {len({p['conceptId'] for p in bp}):,} distinct direct concept IDs.
The {len(concepts):,} FMA concepts have {len(links):,} distinct concept–element links to
{len({i for _, i in links}):,} BP records. The flattened membership lists do not distinguish
IS-A from PART-OF or encode innervation, blood supply or spatial adjacency.
ZA's `conceptId` is a source tag, not a crosswalk to those indices.

| FMA concept | BP members | Examples (up to three) |
|---|---:|---|""")
    for c in concepts:
        if c["name"] in ("heart", "kidney", "left optic nerve", "spinal cord", "left eyeball"):
            members = [bp[i] for i in c["elements"]]
            examples = "; ".join(f"{p['name']} ({p['id']})" for p in members[:3])
            print(f"| {c['name']} ({c['id']}) | {len(members)} | {examples} |")
    patches = defaultdict(list)
    for part in z["attachments"]:
        kind, target = part["name"].split(" · ", 1)
        patches[kind].append({"name": target})
    origins, insertions = labels(patches["Origin"]), labels(patches["Insertion"])
    muscles = labels(z["muscular"])
    print(f"""
The spinal cord example shows why membership is insufficient evidence of a whole
organ. The left optic nerve has multiple mesh IDs for one sided concept.

For [attachments](muscles.md), {len(patches['Origin'])} origin and {len(patches['Insertion'])} insertion
patches name {len(origins | insertions)} distinct targets after stripping the role prefix.
{len(origins & insertions)} targets have both roles; {len((origins | insertions) & muscles)} match a ZA muscle-pack
label exactly after normalization, including {len(origins & insertions & muscles)} with both roles.
Repeated patches are not extra muscles. Target strings do not supply a bone ID,
validate attachment sites or demonstrate movement or nerve–muscle relationships.""")


if __name__ == "__main__":
    main()
