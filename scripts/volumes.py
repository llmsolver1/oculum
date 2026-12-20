"""Rebuild the CT teaching crops. Requires numpy, scipy and nibabel.

Run without arguments for a ranged Zenodo download, or pass the v2.0.1
small-subset zip. See apps/web/anatomy/volumes/README.md for attribution.
"""

import gzip
import hashlib
import sys
import tempfile
import urllib.request
import zipfile
import zlib
from pathlib import Path

import nibabel as nib
import numpy as np
from scipy.ndimage import distance_transform_edt

ROOT = Path(__file__).resolve().parents[1]
URL = (
    "https://zenodo.org/api/records/10047263/files/Totalsegmentator_dataset_small_v201.zip/content"
)
# Half-open ZIP ranges: each CT plus its masks, and the central directory.
RANGES = {
    "directory": (
        3241600000,
        3244617817,
        "04dc39ef884c93eca8204ddbd927daa0f0b75bc74308c8153e3bffbf20a60435",
    ),
    "s1366": (5156, 37742718, "831e59c9d031410fef105fc04091f22e87811b30a3fa83d5ff162c6f72f0457e"),
    "s0310": (
        37742768,
        50309948,
        "c38fe4c07c2047a49ee9a42c73aabe865860094afe4bcf69ecd3e886d0dfae5e",
    ),
    "s1164": (
        1592445897,
        1615282802,
        "74f338b9d71ca21f1afe921e904a469152f3fbc9f3316b9e39257dafbbc17fa1",
    ),
    "s0407": (
        870674922,
        887210670,
        "038903e34befd798f9dda21635f6785f923eadae8ef9091fa9da49475353a1be",
    ),
    "s1358": (
        1849484005,
        1862209940,
        "8126f94c316cc0622d6ad0bdb29744d98bdf515aaae26253be048f58ad65c2f6",
    ),
    "s1388": (
        1535116928,
        1592445847,
        "ffe30d11f8f543d58889737eedfa3077a1f173b5abc8a732fc9f3523aca26851",
    ),
    "s0903": (
        2705833712,
        2752411564,
        "a5277ad2ae947394a6171466e93b7b7c3bade18f19bc31ff4cc6021d41da9809",
    ),
    "s1206": (
        1720423581,
        1768092967,
        "6d27f67103d0e2b03da39a688fbb4412e9fe96db814dfae62ae820a2073c683b",
    ),
    "s0011": (
        103599834,
        151919108,
        "7592f5b122522b511c61ae84a29b65b1fd7f3894cf0e29dae2e6841083c011d5",
    ),
    "s1127": (
        1768093017,
        1804619495,
        "506d96c3b0896ae4a946a77c294c28ea38e5afc83604c383d30764cbf3b22b01",
    ),
    "s0573": (
        520718227,
        536524214,
        "0154a8d4c5620dc236faab5b7ef52ff47451c57a68b5a552c3546ccdb3a1981c",
    ),
    "s1399": (
        578203676,
        596578255,
        "97a7b23adc8a485cf6b33b2e31f8d6771d0712fa8b770727195dc96726c6029f",
    ),
    "s0358": (
        916182570,
        958383042,
        "6f927ddb32eafe49d52984a44d73267a6a181f634107e734e4ffc90732419781",
    ),
}

# Archive key, stem, title, half-open RAS bounds, window, plane, mask names.
SCANS = [
    (
        "s1366",
        "abdomen",
        "Abdomen & pelvis",
        (53, 277, 104, 268, 58, 328),
        0,
        0,
        "liver spleen stomach kidney_right kidney_left aorta vertebrae_L2 sacrum urinary_bladder lung_lower_lobe_right",
    ),
    (
        "s0310",
        "thorax",
        "Thorax",
        (2, 232, 18, 202, 0, 184),
        2,
        0,
        "lung_upper_lobe_right lung_middle_lobe_right lung_lower_lobe_right lung_upper_lobe_left lung_lower_lobe_left trachea heart aorta sternum",
    ),
    (
        "s1164",
        "heart",
        "Heart & great vessels",
        (56, 208, 64, 204, 44, 204),
        0,
        0,
        "heart aorta superior_vena_cava pulmonary_vein trachea esophagus sternum vertebrae_T6",
    ),
    (
        "s0407",
        "ribs",
        "Rib cage",
        (0, 214, 10, 202, 4, 224),
        1,
        1,
        "sternum rib_right_2 rib_left_3 rib_right_5 rib_left_7 rib_right_9 rib_left_11 vertebrae_T8",
    ),
    (
        "s1388",
        "neck",
        "Cervical spine",
        (100, 212, 80, 156, 306, 416),
        1,
        2,
        "vertebrae_C4 vertebrae_C2 vertebrae_C3 vertebrae_C5 vertebrae_C6 vertebrae_C7 vertebrae_T1 spinal_cord",
    ),
    (
        "s0011",
        "spine",
        "Thoracolumbar spine",
        (92, 212, 48, 164, 68, 424),
        1,
        2,
        "vertebrae_T12 vertebrae_T1 vertebrae_T4 vertebrae_T7 vertebrae_T10 vertebrae_L1 vertebrae_L2 vertebrae_L3 vertebrae_L4 vertebrae_L5 sacrum",
    ),
    (
        "s1206",
        "shoulder",
        "Left shoulder",
        (0, 116, 94, 226, 250, 398),
        1,
        1,
        "humerus_left scapula_left clavicula_left rib_left_2 lung_upper_lobe_left",
    ),
    (
        "s0903",
        "arm",
        "Right upper arm",
        (182, 326, 68, 222, 136, 408),
        1,
        1,
        "humerus_right scapula_right clavicula_right rib_right_4 lung_upper_lobe_right",
    ),
    (
        "s1127",
        "renal",
        "Kidneys & upper abdomen",
        (40, 224, 42, 202, 128, 276),
        0,
        1,
        "kidney_right kidney_left pancreas spleen liver stomach aorta inferior_vena_cava vertebrae_L1",
    ),
    (
        "s1358",
        "pelvis",
        "Bony pelvis",
        (0, 216, 20, 196, 0, 168),
        1,
        0,
        "hip_right hip_left sacrum vertebrae_L5 femur_right femur_left urinary_bladder gluteus_maximus_right",
    ),
    (
        "s0573",
        "implant",
        "Hip replacement",
        (4, 220, 22, 198, 64, 240),
        1,
        0,
        "femur_left hip_right hip_left sacrum vertebrae_L5 femur_right gluteus_maximus_right",
    ),
    (
        "s1399",
        "hip",
        "Left hip",
        (4, 124, 44, 200, 30, 222),
        1,
        1,
        "femur_left hip_left gluteus_maximus_left gluteus_medius_left gluteus_minimus_left iliopsoas_left",
    ),
    (
        "s0358",
        "thighs",
        "Thighs & fixation",
        (12, 244, 36, 180, 0, 194),
        1,
        0,
        "femur_left femur_right gluteus_maximus_right gluteus_maximus_left hip_left hip_right",
    ),
]


def label(mask):
    if mask.startswith("vertebrae_"):
        return mask.split("_")[1]
    words = mask.replace("clavicula", "clavicle").split("_")
    for side in ("left", "right"):
        if side in words:
            words.remove(side)
            words.insert(0, side)
    return " ".join(words).capitalize()


def fetch(file):
    for start, stop, _ in RANGES.values():
        span = f"{start}-{stop - 1}"
        req = urllib.request.Request(URL, headers={"Range": "bytes=" + span})
        with urllib.request.urlopen(req, timeout=180) as response:
            if (
                response.status != 206
                or response.headers["Content-Range"] != f"bytes {span}/3244617817"
            ):
                raise ValueError("Unexpected Zenodo byte range; supply the local ZIP")
            file.seek(start)
            file.write(response.read())


def crop(raw, bounds):
    image = nib.Nifti1Image.from_bytes(gzip.decompress(raw))
    assert np.allclose(image.affine[:3, :3], np.eye(3) * 1.5)
    slices = tuple(slice(a, b) for a, b in zip(bounds[::2], bounds[1::2]))
    assert all(s.stop <= n for s, n in zip(slices, image.shape))
    return np.asarray(image.dataobj)[slices][::-1, ::-1, ::-1].copy()


def landmark(mask):
    coords = np.nonzero(mask)
    lo = [a.min() for a in coords]
    bounds = tuple(slice(a, b.max() + 1) for a, b in zip(lo, coords))
    dist = distance_transform_edt(np.pad(mask[bounds], 1))
    point = np.array(np.unravel_index(dist.argmax(), dist.shape)) + lo - 1
    assert mask[tuple(point)] and dist.max() >= 2
    return point.tolist()


def build(file):
    for key, (start, stop, digest) in RANGES.items():
        file.seek(start)
        if hashlib.sha256(file.read(stop - start)).hexdigest() != digest:
            raise ValueError("Unexpected TotalSegmentator bytes: " + key)
    out = ROOT / "apps/web/anatomy/volumes"
    lines = [
        "// Generated by scripts/volumes.py from segmentation interiors.",
        "use super::Study;",
        "",
        "pub(super) const STUDIES: &[Study] = &[",
    ]
    hashes = []
    total = 0
    with zipfile.ZipFile(file) as archive:
        for key, stem, title, bounds, preset, plane, masks in SCANS:
            raw = archive.read(f"{key}/ct.nii.gz")
            ct = crop(raw, bounds)
            values = np.interp(ct, [-1024, -160, 320, 1832], [0, 32, 192, 255])
            data = np.rint(values).astype("u1").tobytes(order="F")
            encoded = data if stem == "abdomen" else zlib.compress(data, 9)
            name = stem + (".bin" if stem == "abdomen" else ".ctz")
            assert len(encoded) < 20_000_000
            if stem != "abdomen":
                total += len(encoded)
                assert total < 60_000_000 and zlib.decompress(encoded) == data
            print(name, len(encoded), total, flush=True)
            lines.extend(
                [
                    "    Study {",
                    f'        title: "{title}",',
                    f'        file: "{name}",',
                    f"        size: {list(ct.shape)},",
                    f"        bytes: {len(encoded)},",
                    f"        adler: {zlib.adler32(data)},",
                    f"        preset: {preset},",
                    f"        plane: {plane},",
                    "        points: &[",
                ]
            )
            for mask in masks.split():
                region = crop(archive.read(f"{key}/segmentations/{mask}.nii.gz"), bounds)
                point = landmark(region)
                point_label = {
                    ("implant", "femur_left"): "Left hip implant",
                    ("thighs", "femur_right"): "Right femoral hardware",
                }.get((stem, mask), label(mask))
                lines.append(f'            ("{point_label}", {point}),')
                if stem == "arm" and mask == "humerus_right":
                    region[:, :, :178] = 0
                    lines.append(f'            ("Distal humerus", {landmark(region)}),')
            lines.extend(["        ],", "    },"])
            hashes.extend(
                [
                    f"{hashlib.sha256(raw).hexdigest()}  {key}/ct.nii.gz",
                    f"{hashlib.sha256(encoded).hexdigest()}  {name}",
                ]
            )
            (out / name).write_bytes(encoded)
    lines.append("];")
    (out / "SHA256SUMS").write_text("\n".join(hashes) + "\n")
    (ROOT / "crates/oculum/src/body/volumes/points.rs").write_text("\n".join(lines) + "\n")


if __name__ == "__main__":
    if len(sys.argv) > 1:
        with open(sys.argv[1], "rb") as source:
            build(source)
    else:
        with tempfile.TemporaryFile() as source:
            fetch(source)
            build(source)
