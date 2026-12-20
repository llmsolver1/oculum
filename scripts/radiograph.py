"""Rebuild the teaching films. See apps/web/anatomy/radiograph/README.md."""

import hashlib
import io
from functools import lru_cache
from pathlib import Path
from urllib.request import Request, urlopen

from PIL import Image

OUT = Path(__file__).resolve().parents[1] / "apps/web/anatomy/radiograph"
CERVICAL = ("d/da/Cervical_XRayFlexionExtension.jpg",
            "2e06bd4b4a290b85e51bafa578281912cd4b8da62d530c8a020835c5ab932732")


@lru_cache(maxsize=1)
def download(path):
    url = "https://upload.wikimedia.org/wikipedia/commons/" + path
    request = Request(url, headers={"User-Agent": "OculumTeachingAtlas/1.0 (educational image import)"})
    with urlopen(request, timeout=60) as response:
        return response.read()


def export(name, path, digest, *, mask=None, crop=None, height=1200):
    source = download(path)
    if hashlib.sha256(source).hexdigest() != digest:
        raise ValueError(f"{name}: source changed; review pixels, licensing and landmarks")
    with Image.open(io.BytesIO(source)) as original:
        film = original.convert("L")
    if mask:
        film.paste(0, mask)
    if crop:
        film = film.crop(crop)
    height = min(height, film.height)
    size = round(film.width * height / film.height), height
    film = film.resize(size, Image.Resampling.LANCZOS)
    print(name, size)
    (OUT / f"{name}.gray").write_bytes(film.tobytes())


def main():
    export("chest", "c/c8/Chest_Xray_PA_3-8-2010.png",
           "a43431b089a6dfab031c10eceef6c821e4f326913bf9015f73f4a1f0446d2be1",
           mask=(1986, 0, 2128, 239), height=876)
    export("chest-lat", "8/8f/Normal_lateral_chest_radiograph_%28X-ray%29.jpg",
           "d22911286846412a02aa484ffb8140e46cd3f5a2aab4687b63645075fa4e793b")
    # Separate the two exposures, excluding the face, dentition and labels.
    export("flexion", *CERVICAL, crop=(490, 430, 1370, 1450))
    export("extension", *CERVICAL, crop=(1750, 430, 2630, 1450))
    export("lumbar", "3/34/Lateral_lumbar_x_ray.jpg",
           "6e5558ae3d327472b5fa827bb7c602b7baeaf91aeb611a8bd70ecf158566bd65",
           crop=(280, 100, 1770, 1770))
    export("elbow-ap", "3/36/X-ray_of_normal_elbow_by_anteroposterior_projection.jpg",
           "89cd1ca067ecfc2bf52f7b015b563043938b7801194df6cb993279ffae9dee38",
           mask=(650, 930, 820, 1050), crop=(0, 0, 849, 1080))
    export("elbow-lat", "f/f5/X-ray_of_normal_elbow_by_lateral_projection.jpg",
           "00f9e12ee716e59c709bd6beaf1a91ba52c6ea315394256979b65e40e7b35b63")
    export("hand", "e/e2/X-ray_of_normal_hand_by_dorsoplantar_projection.jpg",
           "fc625315086c915ab0170a6bcb1fc93ffc58ab1cd2bdf331ec2710ee03192b35",
           mask=(0, 0, 180, 190))
    export("hand-obl", "8/8e/X-ray_of_normal_hand_by_oblique_projection.jpg",
           "c9f8c5a86b6567bc87345bca089708ed667429e857d3e03d39d1d663ec1135a5")
    export("knee-ap", "3/35/X-ray_of_a_normal_knee_by_anteroposterior_projection.jpg",
           "12c6ea7926ce2b064208dfbb3dfa0b32212e3b966eb63b6166f5b4a210106400",
           mask=(0, 805, 120, 970))
    export("knee-lat", "0/09/X-ray_of_a_normal_knee_by_lateral_projection.jpg",
           "47d94c6770b3dfe1eef7553e8723e829dfb1b4d7e92b425c366f064d2936d64f",
           mask=(110, 1130, 260, 1280))


if __name__ == "__main__":
    main()
