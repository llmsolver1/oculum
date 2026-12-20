"""Offline navigation and capture ledger. See --help; writes only to stdout."""
import argparse
from collections import Counter, defaultdict
from functools import cache
import hashlib
import json
from pathlib import Path
import re


ROOT = Path(__file__).resolve().parents[1]
DOC = ROOT / "docs/easyanat"
REF = ROOT / ".tmp/reference"
SRC = ROOT / "crates/oculum/src"
BODY = "body"
TREE = "body/tree"
SYSTEMS = "body/systems"
MUSCLE = "body/muscles"
REGIONS = MUSCLE + "/regions"
MOVE = MUSCLE + "/movement"
MENU = "body/menu"
PHONE = "body/phone"
LEARN = "body/learning"
SEP = " → "
ROWS = {}
EXPECTED = {}


def check(ok, message):
    if not ok:
        raise ValueError(message)


@cache
def source(module):
    return (SRC / (module + ".rs")).read_text()


def table(document, start, end="\0"):
    text = (DOC / (document + ".md")).read_text().split(start, 1)[1].split(end, 1)[0]
    for line in text.splitlines():
        if line.startswith("| "):
            yield [x.strip() for x in line.strip("|").split("|")]


def slug(path):
    return re.sub("[^a-z0-9]+", "-", path.lower()).strip("-")


def evidence(module, label, *, pattern=None, partial=False, path=None, after=""):
    """Require a source match even for curated aliases. Never search the entire repo."""
    text = source(module)
    start = text.find(after)
    if start < 0:
        return None
    hit = re.compile(pattern or re.escape(f'"{label}"')).search(text, start)
    if hit:
        return ("partial" if partial else "code", path or label, module + ".rs")


def add(section, path, match=None):
    key = slug(path)
    check(key not in ROWS, f"Duplicate path or ID: {path}")
    status, local, file = match or ("gap", None, None)
    ROWS[key] = dict(id=key, section=section, path=path, static=status, oculum=local,
                     source=file, reference=[], qa=[])
    return key


def shot(key, name):
    filename = f"desktop/{name}.jpg"
    check(filename not in EXPECTED, filename)
    EXPECTED[filename] = key


def organ_menu():
    """Follow Item constructors by nesting, regardless of whitespace or inline groups."""
    text = source(SYSTEMS)
    arrays = dict(re.findall(r"const\s+(\w+)\s*:\s*&\[Item\]\s*=\s*&\[(.*?)\];", text, re.S))
    cranial = re.search(r"fn cranial_nerves\b[^{]*\{(.*?)\}", text, re.S)[1]
    menus = re.search(r"const SYSTEM_MENUS\s*:[^=]+=\s*\[(.*?)\];", text, re.S)[1]
    result = {}
    pages = defaultdict(list)
    for group, title in illustrated_pages():
        pages[group].append(title)
    groups = list(pages)

    def walk(body, parent):
        # Ignore comments and quoted matching rules (some contain unpaired parentheses).
        tokens = re.findall(r'//[^\n]*|"(?:\\.|[^"\\])*"|\w+|[()]', body)
        tokens = [t for t in tokens if not t.startswith("//")]
        path = list(parent)
        groups_at = []
        depth = 0
        for i, token in enumerate(tokens):
            if token == "(":
                depth += 1
            elif token == ")":
                depth -= 1
                if groups_at and groups_at[-1] == depth:
                    groups_at.pop()
                    path.pop()
            elif token == "Group":
                groups_at.append(depth)
                path.append(json.loads(tokens[i + 2]))
            elif token in arrays:
                walk(arrays[token], path)
            elif token == "cranial_nerves":
                # The caller's Scene argument supplies the group-specific overview.
                walk(cranial, path)
            elif token in ("Scene", "Eye", "Illustration"):
                if token == "Illustration":
                    group = groups[int(tokens[i + 2])]
                    check(group in path, f"Unexpected illustration group {group} in {path}")
                    label = pages[group][int(tokens[i + 3])]
                else:
                    label = json.loads(tokens[i + 2])
                # systems::short_label and the few descriptive overview buttons.
                short = label
                if label.endswith(" overview") or label.startswith("Overview ·") or label in {
                    "Upper limb arteries", "Lower limb arteries", "Upper limb nerves", "Lower limb nerves"
                }:
                    short = "Overview"
                elif path[-1] in ("Cranial nerves", "Brainstem and cranial nerves"):
                    short = label.split(" · ")[0]
                key = tuple(s.casefold() for s in [*path, short])
                check(key not in result, f"Duplicate system destination {key}")
                result[key] = (token, SEP.join([*path[1:], label]))
        check(depth == 0 and not groups_at, f"Unbalanced menu in {parent}")

    for system, name in zip(("Heart and vessels", "CNS", "PNS", "Respiratory",
                             "Digestive", "Urogenital", "Endocrine"),
                            re.findall(r"\w+", menus), strict=True):
        walk(arrays[name], [system])
    return result


# Explicit prior-build paths only. Never infer matches from scene index or a bare leaf.
PRIOR_TITLES = {
    "Brain/Blood supply": "Brain blood supply",
    "Brainstem and cranial nerves/Overview": "Brainstem overview",
    "Cavernous sinus/Roof and oculomotor triangle": "Roof · oculomotor nerve",
    "Orbit and eye movements/Muscles": "Eye muscles",
    "Orbit and eye movements/Vessels": "Orbital vessels",
    "Ear and hearing/From ear canal to cochlea": "Hearing overview",
    "Ear and hearing/Ear canal and eardrum": "Right eardrum",
    "Lobule and alveolus/Air and blood": "Air and blood · lung",
    "Intestinal wall/Whole loop": "Whole loop · jejunum",
    "Liver and pancreas/Liver, stomach, pancreas and vessels": "Liver, stomach and vessels",
    "Hepatic lobule/Portal tract": "Portal tract · vessels and ducts",
    "Hepatic lobule/Blood flow": "Blood flow · hepatic vessels",
    "Genital": "Genital · male",
    "Ear and hearing/Cochlea/Cochlear innervation": "Cochlear innervation",
}


@cache
def illustrated_pages():
    """Resolve the actual slices in micro::pages, including both Lobules."""
    groups = re.findall(r'"([^"]+)"', re.search(
        r"const GROUPS\s*:.*?=\s*\[(.*?)\];", source("body/micro"), re.S)[1])
    pages = {}
    slices = re.findall(r"(\d+|_)\s*=>\s*&?(\w+)::PAGES(?:\[(\d*)\.\.(\d*)\])?",
                        source("body/micro").split("fn pages", 1)[1].split("}", 1)[0])
    for i, (index, name, start, end) in enumerate(slices):
        group = groups[i if index == "_" else int(index)]
        selection = slice(int(start or 0), int(end) if end else None)
        module = "body/micro/" + name
        block = re.search(r"const PAGES\s*:.*?=\s*&\[(.*?)\];", source(module), re.S)[1]
        for title in re.findall(r'"([^"]+)"', block)[selection]:
            pages[group, title] = evidence(module, title, after="const PAGES", partial=True,
                                           path=f"Illustrated sections → {group} → {title}")
    check(len(pages) == 40, "Review micro::pages against the illustrated section inventory")
    return pages


def atlas_match(parts, organs):
    system, *parents, leaf = parts
    kind, local = organs.get(tuple(s.casefold() for s in parts), (None, None))
    if kind == "Illustration" or (system == "Skeleton" and parents and (parents[0], leaf) in illustrated_pages()):
        return illustrated_pages()[parents[0], leaf]
    if parts == [system, "Overview"]:
        return evidence(BODY, system, path=system + " → Overview")
    if system == "Skeleton":
        if leaf == "Overview":
            leaf = ("Joints overview" if len(parents) == 1 else parents[-1] +
                    (" joints" if parents[0] == "Joints" else " overview"))
        elif parents[0] == "Joints":
            leaf = {"Spine": "Spinal joints", "Pelvis": "Pelvic joints"}.get(leaf, leaf)
        return evidence(TREE, leaf, partial=parents[0] == "Tooth structure")
    if system == "Muscles":
        if not parents:
            return evidence(MUSCLE, leaf)
        if parents[0] == "Movements":
            return evidence(MOVE, leaf)
        pattern = rf'"{parents[0]}",\s*&\[(?:(?!\n        \],)[\s\S])*?"{leaf}"'
        return evidence(REGIONS, leaf, pattern=pattern)
    if not kind:
        return None
    partial = (parents and parents[-1] in {"Openings", "Myotomes", "Lobule and alveolus",
               "Hepatic lobule", "Intestinal wall"}) or leaf in {
                   "Gaze", "Roof and oculomotor triangle", "From ear canal to cochlea",
                   "Ear canal and eardrum", "Liver, stomach, pancreas and vessels"}
    return ("partial" if partial else "code", local, SYSTEMS + ".rs")


def atlas():
    text = (DOC / "3d-atlas.md").read_text().split("## System and scene directory")[1]
    organs = organ_menu()
    tree = source(BODY).split("fn system_tree", 1)[1]
    for branch in ("tree::skeleton", "muscles::tree", "systems::menu"):
        check(branch in tree, f"Check shared system tree dispatch: {branch}")
    for system, size, body in re.findall(r"### (.*?) — (\d+)\n(.*?)(?=\n##)", text, re.S):
        menus = re.findall(r"^\| (.*?) \| (\d+) \| (.*?) \|$", body, re.M)
        if system == "Endocrine":
            menus = [("Direct", size, body.split("direct: ")[1].strip().rstrip("."))]
        before = len(ROWS)
        for menu, count, choices in menus:
            start = len(ROWS)
            for item in choices.split("; "):
                parent = [system] + ([] if menu == "Direct" else [menu])
                if item.startswith("**"):
                    group, names = item.split(SEP)
                    parent.append(group.strip("*"))
                    leaves = names.split(", ")
                else:
                    leaves = [item]
                for leaf in leaves:
                    parts = parent + [leaf]
                    key = add("3D · " + system, SEP.join(parts), atlas_match(parts, organs))
                    item = organs.get(tuple(s.casefold() for s in parts))
                    if item:
                        ROWS[key]["item"] = item[0]
                    if (ROWS[key]["source"] or "").startswith("body/micro/"):
                        ROWS[key]["illustration"] = dict(group=menu, title=leaf)
                    if parts == [system, "Overview"]:
                        shot(key, "skeleton" if system == "Skeleton" else system.replace(" ", "-"))
            check(len(ROWS) - start == int(count), menu)
        check(len(ROWS) - before == int(size), system)
    check(len(ROWS) == 323, "3D directory changed")
    mapped = [(r["illustration"]["group"], r["illustration"]["title"])
              for r in ROWS.values() if "illustration" in r]
    check(len(mapped) == len(set(mapped)) and set(mapped) == illustrated_pages().keys(),
          "Illustrations must each resolve to exactly one atlas path")
    shot("skeleton-bones-by-region-spine", "tree-Spine")
    shot("cns-orbit-and-eye-movements-eye-in-section", "eye-section")


def layers():
    for layer, groups in table("3d-atlas", "| Layer switch", "## Working"):
        path = "Layers → " + layer
        add("Layer switches", path, evidence(TREE, layer, after="for layer in ORDER") or evidence(BODY, layer))
        if layer == "Skeleton":
            continue
        for group in groups.split("; "):
            name = re.sub(r" \d+$", "", group)
            code = evidence(TREE, name, after="const AREAS:")
            if layer in {"Dermatomes", "Sensory territories", "Female genital"}:
                code = None  # tree::category falls back to generic regions.
            add("Layer groups", path + SEP + name, code)


def muscles():
    directory = (DOC / "muscles.md").read_text().split("## Implementation notes")[0]
    views = {}
    for scenes, options in re.findall(r'((?:"[^"]+"\s*(?:\|\s*)?)+)=> &\[(.*?)\]', source(REGIONS)):
        for scene in re.findall('"([^"]+)"', scenes):
            views[scene] = re.findall('"([^"]+)"', options)
    main = {}
    for section in directory.split("\n## "):
        branch = section.splitlines()[0].split(" — ")[0]
        for line in section.splitlines():
            if not line.startswith("| `"):
                continue
            filename, name, *cells = line.strip("|").split(" | ")
            stem = filename.strip("` ")[0:-4]
            if not re.match(r"\d\d-", stem) or stem == "00-menu":
                name = re.sub(r" \(\d\)$", "", name)
                root = name == "Muscles root"
                label = "Muscles" if root else name.split(SEP)[-1]
                module = BODY if root else MUSCLE if stem[:2] in {
                    "01", "32", "34", "40", "43"} else REGIONS
                key = add("Menu states", "Menu → Muscles" + ("" if root else SEP + name),
                          evidence(module, label, pattern=f'"{label}(?: [›(]|")'))
            else:
                prefix = "Muscles" if branch == "Direct choices" else "Muscles → " + branch
                path = prefix + SEP + (name.split(SEP)[0] if branch == "Movements" else name)
                key = slug(path)
                check(key in ROWS and key not in main.values(), path)
                main[stem[:2]] = key
                if len(cells) >= 3 and " / " in cells[1]:
                    scene = path.split(SEP)[-1]
                    for i, option in enumerate(cells[1].split(";")[0].split(" / ")):
                        code = None
                        if option in views.get(scene, []):
                            code = evidence(REGIONS, option, pattern=rf'"{scene}"(?=\s*(?:\||=>))')
                        view = add("Muscle views", path + SEP + option, code)
                        if i == 0:
                            ROWS[view]["shared"] = "desktop/muscles/" + stem + ".jpg"
            shot(key, "muscles/" + stem)
    check(len(main) == 48, "Muscle destinations changed")
    shot("menu-muscles", "muscle-menu")
    shot("muscles-head-and-neck-eye-medial", "muscles/16a-medial")
    for stem, title, match in [
        ("10b-origin", "Attachments → Vastus intermedius origin", evidence(MUSCLE, "Attachments", partial=True)),
        ("10c-insertion", "Attachments → Pronator quadratus insertion", evidence(MUSCLE, "Attachments", partial=True)),
        ("16b-labels-off", "Head and neck → Eye → Medial → Labels off", evidence(MUSCLE, "Labels")),
    ]:
        shot(add("Muscle views", "Muscles → " + title, match), "muscles/" + stem)


def movements():
    rust = source(MOVE)
    groups = re.findall('"([^"]+)"', rust.split("const GROUPS:")[1].split("];")[0])
    motions = re.findall(r'\(\s*(\d+),\s*"([^"]+)"', rust.split("const MOTIONS:")[1].split("];")[0])
    paths = {}
    for line in (DOC / "movements.md").read_text().splitlines():
        if line.startswith("### "):
            joint = line[4:]
        if not re.search(r"\| `\d\d-", line):
            continue
        title, stem, *cells = line.strip("| ").split(" | ")
        stem = stem.strip("`")
        n = int(stem[:2])
        category, motion = title.split(SEP) if n <= 6 else (joint, title)
        path = "Muscles → Movements → " + category + SEP + motion
        check(slug(path.rsplit(SEP, 1)[0]) in ROWS, path)
        paths[n] = path
        label = motion.split(" (")[0]
        group = str(groups.index(category))
        code = None
        if (group, label) in motions:
            code = evidence(MOVE, label, pattern=rf'\(\s*{group},\s*"{label}"')
        tab = add("Motion tabs", path, code)
        shot(tab, "movements/" + stem)
        if n in (1, 4, 7, 13, 18, 22, 28, 32):
            parent = slug(path.rsplit(SEP, 1)[0])
            ROWS[tab]["shared"] = next(f for f, key in EXPECTED.items() if key == parent)
            if code and next(name for g, name in motions if g == group) == label:
                ROWS[tab]["default_for"] = parent
        if 7 <= n <= 12:
            continue
        kind = "phase" if n <= 6 else "chapter"
        for i, topic in enumerate(cells[-1].split("; "), 1):
            # A common joint scrubber is not evidence for a specific chapter.
            local = None
            if n <= 6:
                labels = {
                    1: ["Initial contact", "Loading response", "Midstance", "Terminal stance",
                        "Pre-swing", "Initial swing", "Mid-swing", "Terminal swing"],
                    2: ["Contact", None, None, "Recovery", None],
                    3: ["Countermovement", "Take-off", "Flight", "Landing", None],
                    4: ["Descent", "Bottom position", "Ascent"],
                    5: [None, "Descent", "Bottom position", "Ascent", None],
                    6: [None, "Descent", "Bottom position", "Ascent"],
                }[n][i - 1]
                if labels and code:
                    local = evidence(MOVE, labels, partial=True)
            key = add("Motion steps", f"{path} → {kind} {i:02} · {topic}", local)
            if kind == "chapter" and i == 1:
                # The same JPEG documents both the tab and the first chapter.
                ROWS[key]["shared"] = f"desktop/movements/{stem}.jpg"
            else:
                shot(key, f"movements/{n:02}-{kind}-{i:02}")
    check(len(paths) == 35, "Motion directory changed")
    shot(slug(paths[22]), "learning-movement")
    for stem, label in [("01-walking-playing", "Play"), ("06-both-sides", "Both sides"),
                        ("13-palm-up", "Palm up"), ("13-neutral", "Neutral"),
                        ("13-palm-down", "Palm down"), ("17-expanded", "Grip comparison"),
                        ("22-all-muscles", "All muscles"), ("22-expanded", "Going further")]:
        path = paths[int(stem[:2])] + SEP + label
        shot(add("Motion controls", path, evidence(MOVE, label)), "movements/" + stem)


def choices(section, parent, names):
    for name in names.split("; "):
        add(section, parent + SEP + name)


def workspace():
    for path, module, label, files in [
        ("Explore → 3D view", BODY, "3D view", ""),
        ("Explore → Slice view", BODY, "Slice view", "explore-slice"),
        ("Menu → Skeleton → Bones by region", TREE, "Bones by region", "tree-Bones regions"),
        ("Menu → Layers", TREE, "Layers", "layers tree-Layers"),
        ("Menu → Layers → Muscles expanded", BODY, "Muscles", "tree-scopes"),
        ("Menu → Search for a scene", BODY, "Search for a scene", "search"),
        ("Scene tools", BODY, "Scene tools", "tools"),
        ("Scene tools → Dissect", MENU, "Dissect", ""),
        ("Scene tools → Recentre", MENU, "Recentre on the front view", ""),
        ("Scene bar → Add", BODY, "Add", "tree-add"),
        ("Scene bar → Compare", BODY, "Compare", "compare"),
        ("Scene bar → Structures", BODY, "Structures in the scene", "structure-list tree-structures"),
        ("Scene bar → Layer dropdown", BODY, "Structures in the scene", "tree-layer-dropdown"),
        ("Light theme", BODY, "Switch to light mode", "light"),
        ("Inspector → Femur", BODY, "Isolate the bone", "bone-inspector"),
        ("Inspector → Femur → Landmarks", BODY, "Landmarks in colour", "landmarks"),
        ("Inspector → Isolate", BODY, "Isolate", "isolation"),
        ("Inspector → L3", BODY, "Isolate the bone", ""),
        ("Inspector → Delete", BODY, "Delete", ""),
        ("Inspector → Hidden list", BODY, "Undo", ""),
        ("Inspector → Right scapula → Fractures", BODY, "Scapula fractures", "learning-pathology"),
        ("Other", BODY, "Other", ""),
        ("Other → Credits and licences", MENU, "Credits and licences", ""),
        ("Offline", MENU, "Offline", ""),
        ("Sign in", MENU, "Sign in", ""),
        ("Library", BODY, "Library", ""),
        ("Library → Search", "body/library", "Search the anatomy library", ""),
        ("Library → Scapula → Card", "body/library", "3D MODEL", ""),
        ("Library → Scapula → Views", "body/library", "View in 3D", "imaging-library-views"),
        ("Library → Scapula → Related structures", "body/library", "RELATED ANATOMY", ""),
    ]:
        partial = path.startswith(("Inspector → Femur", "Inspector → L3", "Library → Scapula",
                                   "Menu → Layers →", "Scene bar → Layer"))
        match = evidence(module, label, partial=partial)
        key = add("Workspace", path, match)
        for file in files.split():
            shot(key, file)
    for scope in ("Scene", "Region", "Whole body"):
        shot(add("Workspace", "Layers → Scope → " + scope, evidence(TREE, scope)),
             "tree-" + scope.replace(" ", "-"))
    choices("Workspace", "Library → Available view", "3D; Osteology; Dissection; Slice; Radiograph")
    choices("Workspace", "Library → Scapula → Card",
            "Clinical pearls; Applied anatomy; Fractures; Pitfalls; Associated injuries; Imaging; Landmarks; References")
    choices("Workspace", "Library → Scapula → Views", "Left 3D; Right 3D; Imaging search; Bassett; PA radiograph")
    choices("Workspace", "Scene tools", "Report an error; Scene quiz")
    for plane in ("Axial", "Coronal", "Sagittal"):
        key = add("Workspace", "Explore → Slice view → " + plane, evidence("body/slice", plane))
        if plane == "Axial":
            ROWS[key]["shared"] = "desktop/explore-slice.jpg"
    choices("Workspace", "Other → Credits and licences", "Model attribution; Imaging sources")
    choices("Workspace", "CNS → Orbit and eye movements → Gaze",
            "Primary; Elevation; Depression; Abduction; Adduction; Elevation in abduction; "
            "Elevation in adduction; Depression in abduction; Depression in adduction; Intorsion; Extorsion")


def study_catalog():
    """Keep the per-modality driver identities separate from the displayed captions."""
    catalog = {}
    counts = Counter()

    def register(group, title, label, *, prior_label=None, **details):
        index = counts[group]
        counts[group] += 1
        check((group, title) not in catalog, f"Ambiguous local study: {group}/{title}")
        catalog[group, title] = dict(group=group, index=index, title=title, label=label,
                                     prior_label=prior_label or label, source=module + ".rs", **details)

    module = "body/volumes/points"
    text = source(module)
    for m in re.finditer(r'title:\s*"([^"]+)"', text):
        register("ct", m[1], f"CT · {m[1]} ▾")
    module = "body/scans"
    text = source(module)
    for m in re.finditer(r'name:\s*"([^"]+)"[^}]*?landmarks:\s*&\[\s*\("([^"]+)"', text):
        register("mri", m[1], f"{m[1]} MRI", prior_label=f"MRI · {m[2]}")
    module = "body/radiograph/collection"
    text = source(module)
    for m in re.finditer(r'region:\s*"([^"]+)",\s*projection:\s*"([^"]+)",\s*file:\s*"([^"]+)"', text):
        region, view, file = m.groups()
        area = "Cervical" if file in ("flexion", "extension") else region
        prior = "Lumbar · Lateral" if file == "lumbar" else f"{area} · {view}"
        label = {"chest": "Chest radiograph, posteroanterior view",
                 "lumbar": "Lumbar spine, lateral view",
                 "flexion": "Cervical spine, flexion", "extension": "Cervical spine, extension"
                 }.get(file, f"{region} radiograph, {view} view")
        register("xray", f"{region} {view}", label, prior_label=prior, region=region, projection=view)
    module = "body/archive/catalog"
    text = source(module)
    for m in re.finditer(r'plate!\(\s*(\d+),\s*"([^"]+)",\s*"([^"]+)"', text):
        register("plates", m[3], f"{m[2].upper()} / FIG. {m[1]}", number=m[1])
    check(counts == {"ct": 13, "mri": 3, "xray": 11, "plates": 48},
          f"Check imaging catalog against scripts/imaging.mjs: {counts}")
    return catalog


def imaging(catalog):
    def study_row(section, path, group, title, description, partial=True):
        entry = catalog[group, title]
        key = add(section, path, ("partial" if partial else "code", description, entry["source"]))
        ROWS[key]["study"] = entry

    layout = "body/imaging"
    add("Imaging", "Imaging", evidence(layout, "Imaging"))
    add("Imaging", "Imaging → Search", evidence(layout, "Search for a structure", partial=True))
    for tab in ("CT", "MRI", "Chest X-ray", "Normal exams", "Real sections"):
        add("Imaging", "Imaging → " + tab, evidence(layout, tab, after="const TABS",
            partial=True, path={"Normal exams": "Normal exams → Knee MRI",
                                "Real sections": "Real sections → selected axial cuts"}.get(tab)))
    for region, *_ in table("imaging", "| Region → exam", "### MRI"):
        # Separate CT crops are not a single contrast-enhanced CAP study.
        if region in ("CAP", "Parenchyma"):
            label = "Thorax" if region == "Parenchyma" else "Abdomen & pelvis"
            study_row("Imaging", "Imaging → CT → " + region, "ct", label, "CT crop → " + label)
        else:
            add("Imaging", "Imaging → CT → " + region)
    add("Imaging", "Imaging → Real sections → Axial",
        evidence("body/sections", "Selected axial cryosections", pattern=r"AXIAL\s*·\s*CRYOSECTION", partial=True))
    choices("Imaging", "Imaging → Real sections", "Coronal; Sagittal; Fusion")
    choices("Imaging", "Imaging → Real sections → Fusion", "Blend; Curtain; Toggle")
    choices("Imaging", "Imaging → MRI → Brain → T1", "Structures; Subdivisions; Tracts; Territories")
    for region in ("CT → Facial skeleton → Cone beam CT", "CT → Facial skeleton → Micro-CT",
                   "CT → Brain → Circle of Willis", "CT → Lower limb CTA", "MRI → Brain → TOF angio"):
        add("Imaging", "Imaging → " + region + " → 3D view")
    for region in ("Head", "Neck", "Thorax", "Abdomen", "Pelvis", "Thighs", "Knees", "Legs", "Feet"):
        label = "Chest" if region == "Thorax" else region
        add("Imaging", "Imaging → Real sections → Go to → " + region,
            evidence("body/sections/plates", label, pattern=rf'region:\s*"{label}"', partial=True))
    choices("Imaging", "Imaging → Real sections → Fusion", "CT; T1 MRI; T2 MRI")
    study_row("Imaging", "Imaging → MRI → Brain → T1", "mri", "Brain", "MRI → Brain (OASIS T1 template)")
    choices("Imaging", "Imaging → MRI", "Brain → TOF angio; Spine; Knee; Sequences")
    choices("Imaging", "Imaging → MRI → Sequences",
            "T1; T1 gadolinium; T2; FLAIR; Diffusion; ADC; SWI; TOF; The 3-step method")
    for view in ("PA", "Lateral"):
        study_row("Imaging", "Imaging → Chest X-ray → " + view, "xray", "Chest " + view,
                  "Chest X-ray → Chest → " + view, partial=False)
        add("Imaging", f"Imaging → Chest X-ray → {view} → Fissures")
        add("Imaging", f"Imaging → Chest X-ray → {view} → Quiz",
            evidence("body/radiograph", "Quiz", partial=True))
    for region, mri, ct, _ in table("imaging", "| Region | MRI |", "## Structure"):
        for name, count in (("MRI", mri), ("CT arthrography", ct)):
            if (region, name) == ("Knee", "MRI"):
                add("Normal exams", "Imaging → Normal exams → Knee → MRI",
                    evidence("body/exams", "Knee MRI", partial=True, path="Knee MRI (teaching specimen)"))
            elif (region, name) == ("Hip", "MRI"):
                study_row("Normal exams", "Imaging → Normal exams → Hip → MRI", "mri", "Right hip",
                          "MRI → Right hip (separate study outside Normal exams)")
            elif count != "—":
                add("Normal exams", f"Imaging → Normal exams → {region} → {name}")
    add("Regional scenes", "Other → Imaging / 3D",
        evidence(MENU, "Imaging / 3D", partial=True, path="Other → Imaging / 3D (MR-Eye)"))
    for region, count, topics in table("imaging", "| Region | Scenes |", "In [Deep nuclei]"):
        check(len(topics.split(", ")) == int(count), region)
        for topic in topics.split(", "):
            local = {"Left girdle": "Left shoulder", "great vessels": "Heart & great vessels",
                     "heart chambers": "Heart & great vessels", "Cervical": "Cervical spine",
                     "thoracic": "Thoracolumbar spine", "lumbosacral": "Thoracolumbar spine",
                     "hips": "Left hip", "renal compartments": "Kidneys & upper abdomen",
                     "renal hila": "Kidneys & upper abdomen"}.get(topic)
            path = f"Other → Imaging / 3D → {region} → {topic}"
            if local:
                study_row("Regional scenes", path, "ct", local, "CT crop only → " + local)
            else:
                add("Regional scenes", path)
    choices("Regional scenes", "Other → Imaging / 3D → Brain → Deep nuclei",
            "About; Quiz; Reconstruction; Anatomical model")
    add("Dissection", "Other → Dissection",
        evidence(MENU, "Dissection · historical atlas", partial=True, path="Other → Dissection · historical atlas (Gray)"))
    choices("Dissection", "Other → Dissection",
            "Labelled; All; Head and neck; Upper limb; Thorax; Abdomen and pelvis; Lower limb; "
            "Back and spine; Bassett 35-1; Bassett 3-6; Bassett 35-1 → Quiz; Bassett 35-1 → Numbered drawing")
    for name, _ in table("imaging", "| Filter | Plates", "Use the displayed"):
        add("Dissection", "Other → Dissection → Filter → " + name.split("]")[0][1:])
    for stem, key in {
        "ct-cap": "ct-cap", "mri-brain": "mri-brain-t1", "mri-sequences": "mri-sequences-t1",
        "xray-pa": "chest-x-ray-pa", "normal-exams": "normal-exams", "normal-knee": "normal-exams-knee-mri",
        "real-sections": "real-sections", "fusion": "real-sections-fusion-ct",
    }.items():
        shot("imaging-" + key, "imaging-" + stem)
    for stem, key in {
        "scenes-index": "imaging-3d", "scenes-deep-nuclei": "imaging-3d-brain-deep-nuclei",
        "dissection-index": "dissection", "dissection-skull": "dissection-bassett-35-1",
        "dissection-brainstem": "dissection-bassett-3-6",
    }.items():
        shot("other-" + key, "imaging-" + stem)


def study():
    pixel = "Other → Vue Pixel"
    add("Voxels", pixel, evidence(MENU, "Voxel anatomy"))
    for model, _ in table("learning", "| Model | Direct link", "Use **Peel**"):
        local = "Left knee" if model == "Knee" else model
        add("Voxels", pixel + SEP + model, evidence("body/voxels", local, partial=True))
    for tool in ("Explore", "Dig", "Cut", "Tour"):
        add("Voxels", pixel + SEP + tool, evidence("body/voxels/ui", "Inspect" if tool == "Explore" else tool))
    zoom = pixel + " → Skeleton → 1 mm zoom"
    shot(add("Voxels", zoom), "learning-pixel-skeleton")
    choices("Voxels", zoom, "Head and neck; Chest; Lumbar spine and pelvis")
    for side in ("Left", "Right"):
        choices("Voxels", zoom + SEP + side, "Shoulder and arm; Forearm and hand; Hip and thigh; Leg and foot")
    add("Voxels", pixel + " → Skeleton → Fractures")
    cut = add("Voxels", pixel + " → Knee → Cut", evidence("body/voxels/ui", "Cut", partial=True))
    shot(cut, "imaging-pixel-knee")
    shot(cut, "learning-pixel")

    # Expand the orientation/depth shorthand in learning.md, not the Cartesian
    # product of every bone and every possible orientation.
    plates = {
        "Bones": "Scapula:anterior/posterior/lateral; Clavicle:superior/inferior; Humerus:anterior/posterior; "
                 "Forearm bones:anterior/posterior; Hip bone:lateral/medial; Femur:anterior/posterior; "
                 "Leg bones:anterior/posterior; Tibial plateau:superior; Talus and calcaneus:lateral/medial; "
                 "C1:superior; C5:superior; C2:left lateral; T8:left lateral; L3:superior/left lateral; Sacrum:anterior/posterior",
        "Muscles": "Shoulder and axilla:anterior 1/anterior 2; Shoulder:posterior; Arm:anterior/posterior; "
                   "Forearm:anterior 1/anterior 2/posterior 1/posterior 2; Hip and thigh:anterior 1/anterior 2/lateral; "
                   "Buttock and thigh:posterior 1/posterior 2; Leg with dorsal foot:anterior; "
                   "Leg:lateral/posterior 1/posterior 2; Sole",
        "Arteries": "Shoulder and arm:anterior; Forearm and hand:anterior; Hip and thigh:anterior; "
                    "Leg and foot:anterior; Knee and leg:posterior",
        "Nerves": "Shoulder and arm:anterior; Forearm and hand:anterior; Thigh and lumbar plexus:anterior; "
                  "Buttock and sacral plexus:posterior; Leg and foot:posterior/anterior",
        "Brain": "Left lateral; Right medial; Axial basal nuclei and internal capsule; Axial midbrain and hippocampi; "
                 "Coronal anterior commissure and basal nuclei; Coronal thalamus and hippocampi; "
                 "Sagittal basal nuclei hippocampus and amygdala",
    }
    add("Plate controls", "Other → Plates", evidence(MENU, "Plates", partial=True))
    for system, groups in plates.items():
        for item in groups.split("; "):
            name, _, orientations = item.partition(":")
            for orientation in orientations.split("/"):
                label = (name + " " + orientation).strip()
                local = {("Bones", "Scapula"): "Left arm bones", ("Bones", "Humerus"): "Left arm bones",
                         ("Bones", "Forearm bones"): "Left arm bones", ("Bones", "Femur"): "Left leg bones",
                         ("Bones", "Leg bones"): "Left leg bones", ("Muscles", "Hip and thigh"): "Anterior thigh",
                         ("Arteries", "Shoulder and arm"): "Left arm arteries",
                         ("Nerves", "Shoulder and arm"): "Left arm nerves"}.get((system, name))
                match = evidence("body/plates", local or label, partial=bool(local),
                                 pattern=rf'plate\(\s*"[^"]+",\s*"{local or label}"')
                add("Plates", f"Other → Plates → {system} → {label}", match)
    for name, label in [("Discover", "Show labels"), ("Hidden names", "Hide labels")]:
        add("Plate controls", "Other → Plates → " + name, evidence("body/plates", label, partial=True))
    choices("Plate controls", "Other → Plates → Brain",
            "Discover; Name it; Find it; Lobes; Gyri; Sulci; Essential; Detailed; MRI; Labels")
    shot("other-plates-bones-scapula-anterior", "learning-bone-plate")
    shot("other-plates-brain-left-lateral", "learning-brain-plate")
    shot("other-plates-brain-axial-basal-nuclei-and-internal-capsule", "imaging-brain-plate")


def quiz():
    root = "Other → Quiz"
    anatomy = root + " → Anatomy"
    imaging = root + " → Imaging"
    add("Quiz", root, evidence(MENU, "Quiz"))
    add("Quiz", anatomy, evidence(MENU, "Quiz"))
    add("Quiz", imaging, evidence(MENU, "Imaging quiz", partial=True, path="Other → Imaging quiz (orbital MRI)"))
    for title, label in [("Path", "Path"), ("Daily", "Daily"), ("Timed", "Timed"),
                         ("Free play", "Free practice"), ("Free play → Point to it", "Point to it"),
                         ("Free play → Type it", "Type it"), ("Path → Discover", "Discover"),
                         ("Path → Practise", "Practise · Name it"), ("Path → Master", "Master · Point to it"),
                         ("Path → Unit test", "Unit test")]:
        add("Quiz", anatomy + SEP + title, evidence(LEARN, label, partial=True))
    for stem, suffix in [("path", "anatomy-path"), ("daily", "anatomy-daily"),
                         ("timed", "anatomy-timed"), ("free", "anatomy-free-play"), ("imaging", "imaging-path")]:
        shot("other-quiz-" + suffix, "learning-quiz-" + stem)
    choices("Quiz", imaging, "Path; Free play; Free play → Name it; Free play → Find it")
    units = {
        "Foundations": "Major bones; Upper limb; Lower limb; Thorax and spine; Individual vertebrae; Skull",
        "Muscles": "Upper limb; Thigh and hip; Leg and foot; Trunk; Head and neck",
        "Bone detail": "Shoulder to arm; Elbow to hand; Pelvis to femur; Knee to foot; Spine and thorax; Joints and ligaments",
        "Vessels and nerves": "Heart and central vessels; Limb vessels; Head/neck vessels; Limb and trunk nerves",
        "Neuro and organs": "Brain; Cranial nerves and senses; Thoracic and abdominal contents; Urinary/endocrine/lymphatic structures",
    }
    # Closest local units by subject, never by ordinal or equal lesson counts.
    aliases = {
        "Foundations": [None, "Upper limb skeleton", "Pelvis & lower limb", "Rib cage", "Vertebral column", "Skull & face"],
        "Muscles": ["Shoulder & arm muscles", "Hip, thigh & leg muscles", "Hip, thigh & leg muscles",
                    "Trunk & pelvic floor", "Head & neck muscles"],
        "Bone detail": ["Upper limb joints", "Upper limb joints", "Hip, knee & ankle joints",
                        "Hip, knee & ankle joints", "Spine & pelvic ring", "Upper limb joints"],
        "Vessels and nerves": ["Heart & central vessels", "Arterial routes", "Head & neck circulation", "Peripheral nerve routes"],
        "Neuro and organs": ["Brain & spinal cord", "Cranial nerves & senses", "Breathing & lung segments",
                             "Urinary & reproductive systems"],
    }
    local_units = (SRC / "body/learning/path.txt").read_text().splitlines()
    for group, topics in units.items():
        for title, local in zip(topics.split("; "), aliases[group], strict=True):
            match = next((("partial", line[3:], "body/learning/path.txt")
                          for line in local_units
                          if line.startswith("#") and line[3:] == local), None)
            add("Anatomy units", anatomy + " → Path → " + group + SEP + title, match)
    choices("Quiz groups", anatomy + " → Free play",
            "Head/neck; Spine/back; Thorax/abdomen; Shoulder/arm/elbow; Forearm/wrist/hand; Pelvis/hip; "
            "Thigh/knee; Leg/ankle/foot; Whole skeleton; Arteries; Veins; Nerves; Brain/spinal cord; "
            "Eye/ear; Respiratory; Digestive; Urinary/genital; Endocrine; Lymphatic; Joints/ligaments")
    choices("Quiz groups", anatomy + " → Timed",
            "Bones; Bony landmarks; Muscles; Heart/vessels; Nervous system; Organs; Joints")
    for section, lessons, topics in table("learning", "| Section | Lessons", "**Free play**"):
        topics = topics.replace("three knee MRI units covering hard tissues, stabilizers and neurovascular/muscle anatomy",
                                "knee MRI hard tissues; knee MRI stabilizers; knee MRI neurovascular/muscle anatomy")
        check(len(topics.split("; ")) * 4 == int(lessons), section)
        choices("Imaging units", imaging + " → Path → " + section, topics)
    free = imaging + " → Free play"
    choices("Quiz groups", free, "CT; T1 MRI; TOF angiography; Spine MRI; Knee MRI; Shuffle all")
    choices("Quiz groups", free + " → CT",
            "CAP; Skeleton; Lung parenchyma; Cone beam CT; Micro-CT; Ear; Circle of Willis; Contrast CT; Lower-limb CTA")
    choices("Quiz groups", free + " → CT → CAP",
            "Airways; Lung segments; Heart/mediastinum; Arteries; Veins; Digestive tract; Hepatopancreatic and splenic anatomy; "
            "Kidneys/pelvis; Glands; Bones; Spine; Muscles")


def phone():
    add("Workspace", "Menu → Systems", evidence(PHONE, "Systems"))
    add("Workspace", "Guide → Tap a bone")
    add("Workspace", "Guide → Test yourself with quizzes")
    add("Workspace", "Choose language")
    for width in (320, 375):
        for state, key in {
            "home": "skeleton-overview", "systems": "menu-systems", "tools": "scene-tools",
            "muscle-menu": "menu-muscles", "muscles": "muscles-overview", "slice": "explore-slice-view",
            "last": "guide-tap-a-bone" if width == 375 else "skeleton-overview",
        }.items():
            EXPECTED[f"iphone-se/easyanat/{width}-{state}.jpg"] = key


def digest(path):
    data = path.read_bytes()
    jpeg = data.startswith(b"\xff\xd8\xff") and data.endswith(b"\xff\xd9")
    png = data.startswith(b"\x89PNG\r\n\x1a\n") and data.endswith(b"IEND\xaeB`\x82")
    webp = data.startswith(b"RIFF") and data[8:12] == b"WEBP"
    check(len(data) > 64 and (jpeg or png or webp), f"Invalid or truncated screenshot: {path}")
    return hashlib.sha256(data).hexdigest()


def sweep_targets(rows):
    """Exact (group, title) pairs emitted by body/review.rs and its module helpers."""
    targets = {}

    def bind(group, title, *keys):
        pair = (group, title)
        check(pair not in targets, f"Ambiguous review mapping: {pair}")
        targets[pair] = keys

    layer_titles = {"Skeleton": "Bones", "Joints": "Connective tissue",
                    "Brain and spinal cord": "Nerves & brain", "Nerves": "Peripheral nerves",
                    "Eye and ear": "Special senses", "Genital": "Reproductive"}
    with_views = {r["path"].rsplit(SEP, 1)[0] for r in rows.values()
                  if r["section"] == "Muscle views" and r["source"] == REGIONS + ".rs"}
    for key, row in rows.items():
        section, local = row["section"], row["oculum"]
        if not local or "illustration" in row:
            continue
        parts = row["path"].split(SEP)
        if section.startswith("3D · "):
            system = parts[0]
            if parts[1:] == ["Overview"]:
                bind("overview", system, key)
            elif system == "Skeleton":
                bind("skeleton", local, key)
            elif system == "Muscles":
                if parts[1] == "Attachments":
                    bind("muscles", "Attachments", key)
                elif parts[1] != "Movements" and row["path"] not in with_views:
                    # The review title omits Arm/Forearm/Thigh/Leg disclosures.
                    bind("muscles", f"{parts[1]} / {local}", key)
            elif row.get("item") == "Scene":
                bind("systems", " / ".join([system, *local.split(SEP)]), key)
                previous = PRIOR_TITLES.get("/".join(parts[1:]))
                if previous:
                    # The prior menu placed Cochlear innervation directly under Ear and hearing.
                    parent = parts[:-1]
                    if previous == "Cochlear innervation":
                        parent = parent[:-1]
                    bind("systems", " / ".join([*parent, previous]), key)
        elif section == "Muscle views" and row["source"] == REGIONS + ".rs":
            parent = slug(SEP.join(parts[:-1]))
            # Only the documented default view is also the parent scene.
            keys = (key, parent) if "shared" in row else (key,)
            bind("muscles", f"{parts[1]} / {parts[-2]} / {local}", *keys)
        elif section == "Motion tabs":
            for pose in ("start", "mid", "end"):
                keys = [key]
                if pose == "start" and "default_for" in row:
                    keys.append(row["default_for"])
                bind("movements", f"{parts[-2]} / {local} / {pose}", *keys)
        elif section == "Layer switches":
            bind("layers", layer_titles.get(parts[-1], parts[-1]), key)
    for title, key in [("Right femur", "inspector-femur-landmarks"), ("Vertebra L3", "inspector-l3")]:
        if key in rows:
            bind("landmarks", title, key)
    return targets


def sweep_image(scene, folder, blocked):
    """Validate the individual review.mjs capture, not the aggregate passed count."""
    gpu = scene["gpu"]
    index = scene["index"]
    check(scene["error"] is None and gpu["error"] is None and gpu["index"] == index,
          "GPU error or index mismatch")
    w, h = gpu["size"]
    ids, pixels = gpu["ids"], gpu["pixels"]
    check(all(type(n) is int for n in (w, h, pixels, gpu["expected"], gpu["invalid"]))
          and gpu["invalid"] == 0 and 0 < len(ids) <= gpu["expected"]
          and ids == sorted(set(ids)) and all(type(i) is int and i > 0 for i in ids)
          and len(ids) <= pixels <= w * h, "Invalid GPU IDs or pixel count")
    x, y, right, bottom = gpu["bounds"]
    check(0 <= x <= right < w and 0 <= y <= bottom < h
          and pixels <= (right - x + 1) * (bottom - y + 1), "Invalid GPU bounds")
    name = scene["screenshot"]
    stem = f"{index:04}-{scene['group']}-{slug(scene['title'])}"
    check(name in (stem + ".jpg", stem + ".png") and Path(name).name == name,
          "Screenshot does not match scene")
    sha = digest(folder / name)
    check(sha == scene["sha256"] and sha not in blocked, "Mismatched or reference image")


def attach_sweep(data, file, blocked):
    sweep = json.loads(file.read_text())
    scenes = sweep["scenes"]
    targets = sweep_targets(ROWS)
    pairs = Counter((s["group"], s["title"]) for s in scenes)
    prior = ("systems", "CNS / Brain / Brain blood supply") in pairs
    provenance = "prior build" if prior else "build unspecified"
    counts = Counter()
    skipped = []
    unmapped = []
    by_group = defaultdict(Counter)
    for row in data["rows"]:
        row["gpu_captures"] = []
    for index, scene in enumerate(scenes):
        pair = scene["group"], scene["title"]
        status = scene["status"]
        if status in ("pending", "failed"):
            counts[status] += 1
            continue
        try:
            check(status == "passed" and index == scene["index"], "Unexpected status or index")
            sweep_image(scene, file.parent, blocked)
        except (KeyError, OSError, TypeError, ValueError) as error:
            counts["rejected"] += 1
            skipped.append(dict(index=index, reason=str(error)))
            continue
        # Two catalogs expose a Right femur. Both inspect that named landmark
        # target; retain both independent records without inferring the mesh pack.
        if pair not in targets or (pairs[pair] != 1 and pair != ("landmarks", "Right femur")):
            counts["unmapped"] += 1
            by_group[pair[0]]["unmapped"] += 1
            unmapped.append(dict(index=index, group=pair[0], title=pair[1], screenshot=scene["screenshot"]))
            continue
        counts["mapped"] += 1
        by_group[pair[0]]["mapped"] += 1
        for key in targets[pair]:
            row = ROWS[key]
            renamed = pair[0] == "systems" and pair[1] != " / ".join(
                [row["path"].split(SEP)[0], *row["oculum"].split(SEP)])
            row["gpu_captures"].append(dict(scene, provenance=provenance, prior_title=renamed))
    data["sweep"] = dict(file=str(file), viewport=sweep["viewport"], url=sweep["url"],
                         counts={k: counts[k] for k in ("mapped", "unmapped", "rejected", "failed", "pending")},
                         provenance=provenance, by_group=by_group, unmapped=unmapped, rejected=skipped)


def imaging_capture(record, entry, folder, image_hashes):
    """Validate the driver's recorded label and image measurements, not clinical content."""
    for field in ("index", "number", "region", "projection"):
        if field in entry:
            check(record[field] == entry[field], f"Study {field} mismatch")
    # Resumed manifests can keep a legacy selector while observing the new caption.
    # Require both to belong to this exact study, not merely to be nonempty.
    labels = {entry["label"], entry["prior_label"]}
    if entry["group"] == "ct":
        labels.add(entry["title"])  # visible header, distinct from the selector's aria-label
    check(record["label"] in labels and record["observed"] in labels, "Unexpected study label")
    stats = record["stats"]
    check(stats["varied"] > 1800 and stats["edges"] > 400, "Insufficient image variation")
    fingerprint = stats["imageHash"]
    check(re.fullmatch("[0-9a-f]{64}", fingerprint) and image_hashes[fingerprint] == 1,
          "Invalid or repeated image sample")
    name = f"{entry['group']}-{entry['index']:02}-{slug(entry['title'])}.png"
    check(record["screenshot"] == name, "Unexpected study filename")
    return folder / name


def attach_supplement(data, kind, file, blocked):
    manifest = json.loads(file.read_text())
    studies = kind == "imaging"
    records = manifest["scenes"] if studies else manifest
    check(isinstance(records, list), f"Expected a list of {kind} records")
    entries = data["studies"] if studies else [r["illustration"] for r in data["rows"] if "illustration" in r]
    targets = {(e["group"], e["title"]): e for e in entries}
    pairs = Counter((r["group"], r["title"]) for r in records)
    image_hashes = Counter((r.get("stats") or {}).get("imageHash")
                           for r in records if r["status"] == "passed")
    rejected = []
    seen = set()
    for record in records:
        pair = record["group"], record["title"]
        entry = targets.get(pair)
        try:
            check(entry is not None and pairs[pair] == 1, "Unknown or ambiguous group/title")
            status = record["status"]
            if status == "failed" or (studies and status == "pending"):
                entry["status"] = status
                if record.get("error"):
                    entry["error"] = record["error"].splitlines()[0]
                continue
            check(status == "passed" and not record.get("error"), "Invalid capture status")
            if studies:
                path = imaging_capture(record, entry, file.parent, image_hashes)
            else:
                path = Path(record["screenshot"])
                check(not path.is_absolute() and ".." not in path.parts, "Expected repo-relative screenshot")
                path = ROOT / path
            sha = digest(path)
            check(sha not in blocked and sha not in seen, "Reference or reused screenshot")
            if studies:
                check(sha == record["sha256"], "Study SHA-256 mismatch")
                entry.update(observed=record["observed"], manifest_label=record["label"])
                entry["prior_caption"] = (entry["prior_label"] != entry["label"]
                                          and record["observed"] == entry["prior_label"])
            seen.add(sha)
            entry.update(status="passed", screenshot=record["screenshot"], sha256=sha)
        except (KeyError, OSError, TypeError, ValueError) as error:
            if entry is not None:
                entry["status"] = "rejected"
            rejected.append(dict(group=pair[0], title=pair[1], reason=str(error)))
    counts = Counter(e.get("status", "missing") for e in entries)
    data[kind] = dict(file=str(file), counts=dict(counts), rejected=rejected)
    if studies:
        data[kind].update(viewport=manifest.get("viewport"), url=manifest.get("url"),
                          errors=manifest.get("errors", []))


def captures(qa_files, catalog, sweep=None, imaging_file=None, illustration_file=None):
    local, missing, unknown = [], [], []
    blocked, seen = set(), set()
    files = sorted(p for p in REF.rglob("*") if p.suffix.lower() in {".jpg", ".jpeg", ".png", ".webp"})
    for path in files:
        rel = path.relative_to(REF).as_posix()
        sha = digest(path)
        if rel.startswith("iphone-se/oculum/"):
            # Observations belong to these frames, not to future same-name retakes.
            state = next((name for name, hashes in {
                "last": ("9062b682621f", "019e886a1f0b"), "eye": ("a0f8d079387f", "578857b3f29c"),
                "home": ("1944609243ab", "aeae34cb5cd2"), "slice": ("df8261c3d6ee", "030922da6edd"),
                "systems": ("624e260b52ed", "a6439a3cf008"),
            }.items() if sha[:12] in hashes), None)
            note = {"last": "Startup failure", "eye": "Preparing eye; no model yet",
                    "home": "Controls; empty canvas", "slice": "Axial controls and skeleton",
                    "systems": "Systems drawer over skeleton"}.get(state, "Unclassified")
            local.append(dict(screenshot=rel, observation=note, sha256=sha))
            if state in {"last", "home", "eye"}:
                blocked.add(sha)
            continue
        blocked.add(sha)
        if rel in EXPECTED:
            ROWS[EXPECTED[rel]]["reference"].append(rel)
        else:
            unknown.append(rel)
    for file, key in EXPECTED.items():
        check(key in ROWS, f"No row for {file}: {key}")
        if file not in ROWS[key]["reference"]:
            missing.append(file)
    for row in ROWS.values():
        if "shared" in row and row["shared"] not in missing:
            check(row["shared"] in EXPECTED, row["shared"])
            row["reference"].append(row["shared"])
    for qa_file in qa_files:
        entries = json.loads(qa_file.read_text())
        check(isinstance(entries, list), "Expected an array of QA records")
        for record in entries:
            key = record["id"]
            status = record["status"]
            check(key in ROWS, f"Unknown QA id: {key}")
            check(status in ("pass", "fail", "blocked"), f"Invalid QA status for {key}")
            image = record.get("screenshot")
            check(image or status != "pass", f"Missing screenshot for {key}")
            result = dict(status=status, screenshot=image, note=record.get("note", ""))
            if image:
                sha = digest(ROOT / image)
                result["sha256"] = sha
                if status == "pass":
                    check(sha not in blocked, f"Reference or incomplete capture: {image}")
                    check(sha not in seen, f"Reused pass screenshot: {image}")
                    seen.add(sha)
            ROWS[key]["qa"].append(result)
    data = dict(rows=list(ROWS.values()), oculum_captures=local, missing=missing, unassigned=unknown,
                studies=list(catalog.values()))
    if sweep:
        attach_sweep(data, sweep, blocked)
    if imaging_file:
        attach_supplement(data, "imaging", imaging_file, blocked)
    if illustration_file:
        attach_supplement(data, "illustrations", illustration_file, blocked)
    return data


def cell(value):
    return str(value).replace("|", r"\|").replace("\n", " ").replace("<", "&lt;")


def supplemental_report(data):
    print("""
## Supplemental OCULUM studies and illustrations

These are local resources, separate from the reference inventory and individual QA.
Study captures use [imaging.mjs](../../scripts/imaging.mjs) pointer navigation, observed
labels and image variation checks. The importer checks catalog identity, recorded
measurements and screenshot hashes. Illustration captures use the supplied pass status,
exact group and title, and a local image file. Neither establishes visual parity.
Only a captured local item is linked from a corresponding reference row. A CT crop is
not the paired reconstruction; Gray figures are not Bassett plates. Shared studies
count once here. Study filenames are relative to the manifest; illustration paths
are repo-relative.""")
    for kind in ("imaging", "illustrations"):
        if kind in data:
            run = data[kind]
            counts = ", ".join(f"{n} {state}" for state, n in sorted(run["counts"].items()))
            print(f"\n`--{kind} {cell(run['file'])}`: {counts}.")
            if run["rejected"] or run.get("errors"):
                print(f"{len(run['rejected'])} rejected records; {len(run.get('errors', []))} driver errors. See `--json`.")
    print("""
The shared [Imaging workspace](../../crates/oculum/src/body/imaging.rs) now has CT,
MRI, Chest X-ray, Normal exams and Real sections tabs. Gray figures open from
Other → Dissection. The 75-study manifest covers CT, MRI, films and Gray figures,
not the knee teaching exam or the separate cryosections. Resumed runs can reuse
prior-build captures. The recorded label is shown separately from the current
title or selector. Matching text alone does not date a capture.

| Local catalog | Study | Current title / selector | Observed in capture | Supplemental capture |
|---|---|---|---|---|""")
    for entry in data["studies"]:
        group = entry["group"]
        name = {"ct": "CT", "mri": "MRI", "xray": "X-ray", "plates": "Gray"}[group]
        url = f"../../crates/oculum/src/{entry['source']}"
        capture = entry.get("status", "—")
        observed = "—"
        if capture == "passed":
            capture = f"`{entry['screenshot']}`"
            observed = cell(entry["observed"]) + (" (prior caption)" if entry["prior_caption"] else "")
        elif entry.get("error"):
            capture += " · " + cell(entry["error"])
        anchor = f"study-{group}-{entry['index']}"
        print(f'| <a id="{anchor}"></a>{name} | [{entry["title"]}]({url}) | {entry["label"]} | {observed} | {capture} |')


def report(data):
    sections = defaultdict(list)
    photos = set(data["unassigned"])
    results = Counter()
    for row in data["rows"]:
        sections[row["section"]].append(row)
        photos.update(row["reference"])
        results.update(item["status"] for item in row["qa"])
    desktops = sum(p.startswith("desktop/") for p in photos)
    scenes = [row for row in data["rows"] if row["section"].startswith("3D · ")]
    scene_counts = Counter(row["static"] for row in scenes)
    sweep = data.get("sweep")
    gpu_heading = f"GPU captures ({sweep['provenance']})" if sweep else ""
    supplements = "imaging" in data or "illustrations" in data
    totals = Counter(entry["group"] for entry in data["studies"])
    highlights = []
    if sweep:
        counts = sweep["counts"]
        highlights.append(f"- {gpu_heading}: {counts['mapped']} mapped, {counts['unmapped']} unmapped.")
    if "imaging" in data:
        counts = data["imaging"]["counts"]
        highlights.append(f"- Imaging manifest: {counts.get('passed', 0)} of {len(data['studies'])} studies passed, "
                          f"{counts.get('failed', 0)} failed.")
    highlights.append(f"- Separate reviewer QA: {results['pass']} passed, {results['fail']} failed, {results['blocked']} blocked.")
    summary = "\n".join(highlights)
    print(f"""# Easy Anat navigation and screen evidence

**{desktops} desktop and {len(photos) - desktops} phone reference captures.**
The {len(data['oculum_captures'])} archived OCULUM phone images are listed separately below.

{summary}

The [3D directory](3d-atlas.md) has 323 selectable paths under Explore → 3D view:
**{scene_counts['code']} code matches, {scene_counts['partial']} partial matches and {scene_counts['gap']} unmatched paths** in the static inventory.
Of the partial matches, **{sum('illustration' in row for row in scenes)} are illustrated sections**, not full 3D scenes.
{sum(bool(r['reference']) for r in scenes)} of the 323 paths have assigned reference photos.
The separate local catalog contains {totals['ct']} CT studies, {totals['mri']} MRI studies,
{totals['xray']} X-rays and {totals['plates']} historical Gray figures.
The [48 muscle destinations](muscles.md) are included once in those 323.
[Motion tabs and steps](movements.md), disclosures, layer switches, [imaging](imaging.md)
and [learning](learning.md) have separate rows. A row is a named path or state, not necessarily
a distinct page. The counts in the other inventories alone do not identify individual
library entries, dissection plates or unnamed lesson nodes. No permutations of filters,
camera positions or slider values are inferred.

- **Reference**: actual file under `.tmp/reference/` (bare names under `desktop/`).
  A photo records a moment, possibly loading. Documented default muscle views, first
  motion tabs and first chapters can share a JPEG with their parent. These files count
  once in the headline. A dash means no assigned local capture.
- **Static**: `code` links to a corresponding local label, rule or handler; `partial` links
  to a related or narrower option. Follow the reference hierarchy unless a local label
  or route is given. Links are source evidence only, not rendering or equivalence checks.
  `gap` means no specific static match identified. General viewers and outbound links
  do not cover all their subjects. A chapter needs more than a generic scrubber.
- **OCULUM QA**: only the supplied result for that exact ID. A dash means unverified.
  No pass propagates to sibling paths, subviews, other captures or viewport sizes.
  The generator checks local image signatures and rejects duplicate pass images;
  the reviewer is responsible for identifying and judging the screen.

## Summary

| Inventory | Rows | Photographed rows | Code | Partial | Gap | Rows with a QA pass |""" +
          (f" Rows with {gpu_heading} |" if sweep else ""))
    print("|---|---:|---:|---:|---:|---:|---:|" + ("---:|" if sweep else ""))
    for name, rows in sections.items():
        count = Counter(r["static"] for r in rows)
        pictured = sum(bool(r["reference"]) for r in rows)
        passed = sum(any(q["status"] == "pass" for q in r["qa"]) for r in rows)
        gpu = f" {sum(bool(r['gpu_captures']) for r in rows)} |" if sweep else ""
        print(f"| {name} | {len(rows)} | {pictured} | {count['code']} | {count['partial']} | {count['gap']} | {passed} |{gpu}")
    if sweep:
        counts = sweep["counts"]
        viewport = sweep["viewport"]
        covered = sum(bool(r["gpu_captures"]) for r in data["rows"])
        renamed = sum(c["prior_title"] for r in scenes for c in r["gpu_captures"])
        print(f"""
## Direct {gpu_heading}

`--sweep {cell(sweep['file'])}` · {viewport['width']} × {viewport['height']}.
**{counts['mapped'] + counts['unmapped']} validated captures**: {counts['mapped']} mapped to {covered} rows;
{counts['unmapped']} valid but unmapped, {counts['rejected']} rejected,
{counts['failed']} failed, {counts['pending']} pending.
{sum(bool(r['gpu_captures']) for r in scenes)} of the 323 system paths have associated captures,
including {renamed} mapped using earlier titles.

The [driver](../../scripts/review.mjs) commands the [Rust scene loader](../../crates/oculum/src/body/review.rs)
directly. A filename means the loader reported a nonempty GPU ID buffer without unexpected
IDs and the screenshot matched its recorded SHA-256. These captures do **not** verify the
current build, click path, visual quality or parity with Easy Anat. The shared
[system tree](../../crates/oculum/src/body.rs) uses [skeleton](../../crates/oculum/src/body/tree.rs),
[muscle](../../crates/oculum/src/body/muscles.rs) and [organ](../../crates/oculum/src/body/systems.rs)
menus. Mappings use group and path, including explicit earlier titles shown beside
changed entries. Earlier titles may cover only part of the current topic.
Default muscle views share a capture with their scene. A category shares its first
motion's start pose, never an inferred chapter or phase. Both right-femur landmark
records are retained. Filenames are relative to the sweep manifest.

| Loader group | Mapped captures | No specific reference match |
|---|---:|---:|""")
        for group, stats in sweep["by_group"].items():
            print(f"| {cell(group)} | {stats['mapped']} | {stats['unmapped']} |")
        if sweep["unmapped"]:
            print("\n<details><summary>Unmapped captures (no reference credit)</summary>\n")
            print("| Group | Recorded title | File |\n|---|---|---|")
            for item in sweep["unmapped"]:
                print(f"| {cell(item['group'])} | {cell(item['title'])} | `{item['screenshot']}` |")
            print("\n</details>")
    supplemental_report(data)
    print("""
## Archived OCULUM phone captures

Observations about these files, independent of the QA column. The phone `.txt`
sidecars can differ from the JPEGs: Easy Anat `320-last.jpg` shows a skeleton
while its text mentions guide step 2; `375-last.jpg` shows step 1.

| File under `.tmp/reference/` | Captured state |
|---|---|""")
    for item in data["oculum_captures"]:
        print(f"| `{item['screenshot']}` | {item['observation']} |")
    for key in ("missing", "unassigned"):
        if data[key]:
            print(f"\n## {key.title()} reference files\n")
            for name in data[key]:
                print(f"- `{name}`")
    print("""
## Regeneration

Run `python3 scripts/screens.py --json` for IDs, paths and filenames. Generate with
`python3 scripts/screens.py > docs/easyanat/screens.md` or add `--qa results.json`
before the redirect for reviewed runs. QA uses an array of objects with `id`,
`status` (`pass`, `fail`, `blocked`), `screenshot` (required for pass; repo-relative
or absolute) and optional `note` for viewport, revision or findings. Repeat `--qa`
for additional batches. Use the same input files to reproduce the QA columns.
Optional local captures: `--sweep .tmp/review/results.json`, `--imaging .tmp/imaging/manifest.json` and
`--illustrations .tmp/illustrations/results.json`.

The script parses the atlas, muscle, motion, layer and selected study tables;
prose routes, filename associations and local aliases are curated in
[`scripts/screens.py`](../../scripts/screens.py). Source links point into `crates/oculum/src/`.
See [preset limits](organ-system-coverage.md), [mesh audit](coverage.md) and
[desktop comparison](comparison.md) for limitations and historical observations.""")
    for name, rows in sections.items():
        print(f"\n## {name}\n")
        print("| Reference path or state | Reference | Static OCULUM | OCULUM QA |" +
              (f" {gpu_heading} |" if sweep else "") + (" Supplemental only |" if supplements else ""))
        print("|---|---|---|---|" + "---|" * (bool(sweep) + supplements))
        for row in rows:
            photos = "<br>".join(f"`{s.removeprefix('desktop/')}`" for s in row["reference"])
            static = "gap"
            if row["source"]:
                url = f"../../crates/oculum/src/{row['source']}"
                static = f"[{row['static']}]({url}) · {row['oculum']}"
            qa = []
            for result in row["qa"]:
                status = result["status"]
                if result["screenshot"]:
                    status += f" `{cell(result['screenshot'])}`"
                if result["note"]:
                    status += " · " + cell(result["note"])
                qa.append(status)
            line = f"| {row['path']} | {photos or '—'} | {static} | {'<br>'.join(qa) or '—'} |"
            if sweep:
                images = "<br>".join((cell(s["title"]) + " · " if s["prior_title"] else "") +
                                     f"`{s['screenshot']}`" for s in row["gpu_captures"])
                line += f" {images or '—'} |"
            if supplements:
                item = row.get("study") or row.get("illustration")
                extra = "—"
                if item and item.get("status") == "passed":
                    if "study" in row:
                        extra = f"[{item['title']}](#study-{item['group']}-{item['index']})"
                    else:
                        extra = f"Illustration `{cell(item['screenshot'])}`"
                elif item and "status" in item:
                    extra = item["status"]
                line += f" {extra} |"
            print(line)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--json", action="store_true", help="emit a JSON object with rows and archive metadata")
    parser.add_argument("--sweep", type=Path, help="review.mjs results.json with adjacent GPU screenshots")
    parser.add_argument("--imaging", type=Path, help="imaging.mjs manifest.json with adjacent study screenshots")
    parser.add_argument("--illustrations", type=Path, help="JSON array: group, title, repo-relative screenshot, status (passed/failed)")
    parser.add_argument("--qa", type=Path, action="append", default=[],
                        help='JSON array of {"id":"skeleton-overview","status":"pass",'
                             '"screenshot":".tmp/qa/home.png","note":"desktop"}; fail/blocked may omit image')
    args = parser.parse_args()
    atlas()
    layers()
    muscles()
    movements()
    workspace()
    catalog = study_catalog()
    imaging(catalog)
    study()
    quiz()
    phone()
    data = captures(args.qa, catalog, args.sweep, args.imaging, args.illustrations)
    if args.json:
        print(json.dumps(data, ensure_ascii=False, indent=2))
    else:
        report(data)


if __name__ == "__main__":
    main()
