"""Fingerprint the delivered atlas, including its generated Rune modules."""
import base64
import hashlib
import json
from pathlib import Path
import sys

out = Path(sys.argv[1])
worker = Path("apps/web/sw.js").read_text()

# Only publish current project assets on incremental builds. Old shader names
# must not linger in offline.txt after a pack is renamed or removed.
for family in ("anatomy", "packs"):
    for path in (out / family).rglob("*"):
        source = Path("apps/web") / path.relative_to(out)
        if path.is_file() and not source.is_file():
            path.unlink()


def digest(path):
    with (out / path).open("rb") as stream:
        return base64.b64encode(hashlib.file_digest(stream, "sha256").digest()).decode()


paths = {"index.html", "app.js", "app_bg.wasm", "first.wasm", "first.js", "render.js", "vision.js"}
paths.update(p.name for p in out.glob("Inter-*.ttf"))
if (out / "spell.wasm").is_file():
    paths.add("spell.wasm")
for folder, extensions in [
    ("snippets", {".js"}),
    ("anatomy", {".mesh", ".surface", ".idx", ".gray", ".ctz", ".bin", ".vox", ".rgb",
                 ".png", ".jpg", ".jpeg", ".webp", ".avif", ".json", ".md", ".tsv", ""}),
    ("packs", {".mesh", ".surface", ".md", ".json", ".wgsl", ".jpg"}),
]:
    for path in (out / folder).rglob("*"):
        if path.is_file() and path.suffix in extensions:
            paths.add(path.relative_to(out).as_posix())

paths = sorted(paths)
(out / "offline.txt").write_text("\n".join(paths) + "\n")
hashes = {path: digest(path) for path in paths + ["offline.txt"]}
build = "web-" + hashlib.sha256((worker + json.dumps(hashes)).encode()).hexdigest()[:20]
page = out / "index.html"
page.write_text(page.read_text().replace("__BUILD_ID__", build)
                .replace("__WASM_BYTES__", str((out / "app_bg.wasm").stat().st_size)))
hashes["index.html"] = digest("index.html")
(out / "sw.js").write_text(worker.replace("__FILE_HASHES__", json.dumps(hashes, separators=(",", ":"))))
(out / "version.json").write_text(json.dumps({"build": build}) + "\n")
