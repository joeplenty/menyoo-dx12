"""Download reviewed public model references and convert their format to PNG.

Run only while preparing the pack; Menyoo itself never accesses the network.
No pixels are generated or retouched. Source dimensions and artwork are kept.
"""
from concurrent.futures import ThreadPoolExecutor
from io import BytesIO
import json
from pathlib import Path
import re
from urllib.request import Request, urlopen
from PIL import Image


def slug(name):
    return re.sub(r"[^a-z0-9]+", "_", name.lower()).strip("_")


def download(row, root, cache=None):
    path = root / "online" / row["kind"] / (slug(row["name"]) + ".png")
    path.parent.mkdir(parents=True, exist_ok=True)
    if not path.exists():
        if cache is not None:
            data = (cache / (slug(row["kind"] + "_" + row["name"]) + ".webp")).read_bytes()
        else:
            request = Request(row["image_url"], headers={"User-Agent": "Menyoo-Card-Pack-Builder/1.0"})
            with urlopen(request, timeout=30) as response:
                data = response.read(8 * 1024 * 1024 + 1)
        if len(data) > 8 * 1024 * 1024:
            raise ValueError("Image exceeds preparation limit")
        with Image.open(BytesIO(data)) as image:
            if image.width > 4096 or image.height > 4096:
                raise ValueError("Unexpected image dimensions")
            image.convert("RGBA").save(path, optimize=True)
    return path.name


if __name__ == "__main__":
    import argparse
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cache", type=Path, help="Use already downloaded WEBP references")
    args = parser.parse_args()
    root = Path(__file__).resolve().parents[1] / "assets" / "Cards"
    rows = [row for row in json.loads((root / "online-sources.json").read_text())
            if row.get("status", "approved") == "approved" and row.get("image_url")]
    with ThreadPoolExecutor(max_workers=6) as pool:
        results = list(pool.map(lambda row: download(row, root, args.cache), rows))
    print(f"Prepared {len(results)} online model-reference PNGs")
