"""Slice Blender renders into native VOAD assets. Requires Pillow 10+."""

import hashlib
import json
from pathlib import Path
import struct
import sys
from PIL import Image

ROOT = Path(__file__).resolve().parents[2]
OUT = ROOT / "assets/icons"
MODELS = [
    s.split()[0]
    for s in Path(__file__).with_name("models.tsv").read_text().splitlines()
    if s.strip() and not s.startswith("#")
]
SIZES = (16, 20, 24, 32, 40, 48, 64, 96, 128, 256)


def ico(source):
    # DIB-backed 32-bit ICO with a legacy AND mask for NSIS and Explorer.
    images = []
    directory = struct.pack("<HHH", 0, 1, len(SIZES))
    offset = 6 + 16 * len(SIZES)
    for n in SIZES:
        icon = source.resize((n, n), Image.Resampling.LANCZOS).transpose(Image.Transpose.FLIP_TOP_BOTTOM)
        mask = icon.getchannel("A").point(lambda v: 255 if v == 0 else 0).convert("1")
        pixels = icon.tobytes("raw", "BGRA") + mask.tobytes("raw", "1", 4 * ((n + 31) // 32))
        data = struct.pack("<IiiHHIIiiII", 40, n, n * 2, 1, 32, 0, len(pixels), 0, 0, 0, 0) + pixels
        directory += struct.pack("<BBBBHHII", n % 256, n % 256, 0, 0, 1, 32, len(data), offset)
        images.append(data)
        offset += len(data)
    return directory + b"".join(images)


def main(folder):
    assert len(set(MODELS)) == len(MODELS)
    files = {}
    for theme in ("light", "dark"):
        dest = OUT / theme
        dest.mkdir(exist_ok=True, parents=True)
        sheet = Image.open(folder / (theme + ".png")).convert("RGBA")
        assert sheet.size == (13 * 96, ((len(MODELS) + 12) // 13) * 96)
        for i, name in enumerate(MODELS):
            x, y = i % 13 * 96, i // 13 * 96
            tile = sheet.crop((x, y, x + 96, y + 96))
            a, b, c, d = tile.getchannel("A").point(lambda p: 255 if p > 128 else 0).getbbox()
            assert a > 0 and b > 0 and c < 96 and d < 96, (name, tile.getbbox())
            out = dest / (name + ".png")
            tile.resize((32, 32), Image.Resampling.LANCZOS).save(out)
            files[theme + "/" + name + ".png"] = hashlib.sha256(out.read_bytes()).hexdigest()
    logo = Image.open(folder / "voad.png").convert("RGBA")
    logo.resize((256, 256), Image.Resampling.LANCZOS).save(OUT / "voad.png")
    (ROOT / "assets/windows/voad.ico").write_bytes(ico(logo))
    (OUT / "manifest.json").write_text(
        json.dumps({"generator": "scripts/icons/render.py", "models": MODELS, "sha256": files}, indent=2)
        + "\n"
    )
    print(f"{len(MODELS)} models in two themes, {len(SIZES)} Windows sizes")


if __name__ == "__main__":
    main(Path(sys.argv[1]))
