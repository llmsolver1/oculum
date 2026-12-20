"""Rebuild MRI teaching volumes. Requires numpy, scipy, nibabel; see scans/README.md."""
import gzip
import hashlib
import struct
import zlib
from pathlib import Path
from urllib.request import Request, urlopen

import nibabel as nib
import numpy as np
from scipy import ndimage

OUT = Path(__file__).resolve().parents[1] / "apps/web/anatomy/scans"
OASIS = "https://templateflow.s3.amazonaws.com/tpl-OASIS30ANTs/tpl-OASIS30ANTs_res-1_desc-"
BODY = "https://zenodo.org/records/22688334/files/TotalsegmentatorMRI_dataset_v300.zip"


def fetch(url, digest, length=None):
    headers = {"Range": f"bytes=0-{length-1}"} if length else {}
    with urlopen(Request(url, headers=headers), timeout=120) as response:
        data = response.read(length)
    if hashlib.sha256(data).hexdigest() != digest:
        raise ValueError(f"Unexpected source: {url}")
    return data


def volume(data):
    image = nib.as_closest_canonical(nib.Nifti1Image.from_bytes(gzip.decompress(data)))
    assert nib.aff2axcodes(image.affine) == ("R", "A", "S")
    # Screen order from right to left, anterior to posterior, superior to inferior.
    return image.get_fdata(dtype=np.float32)[::-1, ::-1, ::-1], image.affine


def brain():
    d, affine = volume(fetch(OASIS + "brain_T1w.nii.gz",
                             "3c3375b4ecc0cd89bf4336a1bc2a1b08e062f77be159f0c41565a6134a7e0184"))
    labels, grid = volume(fetch(OASIS + "tissues6_dseg.nii.gz",
                                "21b46472f8b8edd56233de1f9703a3183bcb41da968d6485e67f432e2d164639"))
    assert np.allclose(affine, grid)
    crop = np.s_[44:177, 65:235, 59:188]
    assert np.count_nonzero(d) == np.count_nonzero(d[crop])
    image = np.clip(np.rint(d[crop] * 28), 0, 255).astype("u1")
    assert image.shape == (133, 170, 129)
    # Store only the occupied span of each row. Both fields fit in one byte.
    packed = bytearray()
    for row in image.T.reshape(-1, 133):
        hits = np.flatnonzero(row)
        lo, end = (int(hits[0]), int(hits[-1])+1) if hits.size else (0, 0)
        packed.extend((lo, end-lo))
        packed.extend(row[lo:end])
    (OUT / "brain.bin").write_bytes(packed)
    for point, tissue in [
        ((59, 59, 56), 1), ((66, 44, 55), 4), ((66, 91, 97), 5),
        ((43, 125, 106), 6), ((92, 79, 40), 4), ((76, 87, 64), 3),
    ]:
        assert labels[crop][point] == tissue


def entries(data):
    # Only the first two studies of the 15 GB archive are needed. Read local
    # ZIP headers sequentially; no archive paths are extracted to disk.
    offset = 0
    while offset < len(data):
        sig, _, _, method, _, _, crc, size, _, name, extra = struct.unpack_from(
            "<4s5H3I2H", data, offset)
        assert sig == b"PK\x03\x04"
        offset += 30
        path = data[offset:offset+name].decode()
        offset += name + extra
        content = data[offset:offset+size]
        offset += size
        if path.endswith(".nii.gz"):
            assert method in (0, 8)
            if method == 8:
                content = zlib.decompress(content, -15)
            assert zlib.crc32(content) == crc
            yield path.split("/")[1], Path(path).name.split(".")[0], content


def body(files, name, size, ceiling, organs):
    image, grid = volume(files["mri"])
    scale = np.array(size) / image.shape
    assert scale[2] == 1
    blurred = ndimage.gaussian_filter(image, (1 / scale - 1) / 2)
    d = ndimage.zoom(blurred, scale, order=1, grid_mode=True, mode="nearest")
    pixels = np.clip(np.rint(d * 255 / ceiling), 0, 255).astype("u1")
    assert pixels.shape == size
    (OUT / f"{name}.bin").write_bytes(pixels.tobytes(order="F"))
    for key in organs:
        mask, affine = volume(files[key])
        assert np.allclose(grid, affine) and image.shape == mask.shape
        mask = ndimage.zoom(mask, scale, order=0, grid_mode=True, mode="nearest")
        # Pick an interior point in physical space rather than a centroid,
        # which may be outside curved organs.
        spacing = np.linalg.norm(grid[:3, :3], axis=0) / scale
        dist = ndimage.distance_transform_edt(np.pad(mask, 1), sampling=spacing)
        p = np.array(np.unravel_index(dist.argmax(), dist.shape)) - 1
        assert mask[tuple(p)] and pixels[tuple(p)]
        print(key, p.tolist())
    return pixels


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    brain()
    files = {}
    for case, key, content in entries(fetch(BODY,
            "8c58267266efd5c90e38998fdb92a7380c24fec0b575e4bb24896f3b2eb4ea99", 19831727)):
        files.setdefault(case, {})[key] = content
    body(files["s0617"], "abdomen", (192, 144, 41), 1454,
         ["liver", "kidney_right", "kidney_left", "spleen", "aorta", "stomach", "spinal_cord"])
    body(files["s0299"], "hip", (160, 160, 54), 1794,
         ["femur_right", "hip_right", "gluteus_maximus_right", "iliopsoas_right", "urinary_bladder"])
    assert sum(p.stat().st_size for p in OUT.glob("*.bin")) < 4_000_000


if __name__ == "__main__":
    main()
