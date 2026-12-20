"""Rebuild the six Visible Human teaching sections (Python 3 + Pillow)."""

from hashlib import sha256
from io import BytesIO
from pathlib import Path
from urllib.request import urlopen

from PIL import Image, ImageOps

OUT = Path(__file__).resolve().parents[1] / "apps/web/anatomy/sections"
SOURCE = "https://www.nlm.nih.gov/research/visible/image/png_mri/a_vm{}.png"

# Reviewed source images only. Boxes measured on quarter-size contact sheet;
# exclude the entire acquisition strip, including the handwritten labels.
PLATES = [
    (1125, (176, 52, 336, 244), "8b34c03bb3974ca19ef9ac7fe4cd2201db305035fc9f37ac7a59a4ed9f563d43"),
    (1450, (32, 16, 480, 244), "f357fbbcc43c0195e2994d187e63094216e02a4894ad94b2adf0dce9af4ba444"),
    (1675, (48, 24, 464, 260), "7df5d927faf4fc094ac43b437e4cc75ffb610e368bba1d75cb05f144226a92a3"),
    (1950, (88, 16, 424, 228), "14167b3782a4c73a326af84de09bcdbf80a82808bed4a85ebc675628eb18b047"),
    (2300, (104, 48, 408, 192), "119b24b75dea55bf103429a53080cece2e20fe45c337a976466c3bd741e2f576"),
    (2825, (88, 72, 424, 224), "49f75d2d5f27d4261ccebd153dab72b571cc4f7091f978ab89b2edb9b40f249a"),
]


if __name__ == "__main__":
    OUT.mkdir(parents=True, exist_ok=True)
    for number, box, digest in PLATES:
        with urlopen(SOURCE.format(number), timeout=60) as response:
            data = response.read()
        if sha256(data).hexdigest() != digest:
            raise ValueError(f"Source changed: review section {number} before exporting")
        with Image.open(BytesIO(data)) as original:
            crop = original.crop(tuple(v * 4 for v in box))
            image = ImageOps.flip(crop).convert("RGB")
            (OUT / f"{number}.rgb").write_bytes(image.tobytes())
            print(number, image.size)
