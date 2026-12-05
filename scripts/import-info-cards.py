"""Import a portrait PNG pack and its alias INIs into Menyoo's Cards folder.

Usage: python scripts/import-info-cards.py SOURCE_ASSETS DESTINATION_CARDS
Only referenced PNGs are copied; source paths and private manifests are not copied.
"""
import configparser
import hashlib
from pathlib import Path
import re
import shutil
import sys


def canonical(name):
    return "_".join(sorted(re.findall(r"[a-z0-9]+", name.lower())))


def import_pack(source, destination):
    source = source.resolve()
    report = {}
    for singular, plural in (("vehicle", "vehicles"), ("weapon", "weapons")):
        ini = source / f"{singular}-cards.ini"
        raw = ini.read_bytes()
        cfg = configparser.ConfigParser(interpolation=None, strict=True)
        cfg.read_string(raw.decode("utf-16" if raw.startswith((b"\xff\xfe", b"\xfe\xff")) else "utf-8-sig"))
        aliases, ambiguous, copied = {}, set(), {}
        folder = destination / plural
        folder.mkdir(parents=True, exist_ok=True)
        for section in cfg.sections():
            name = canonical(section)
            relative = cfg.get(section, "Image", fallback="").replace("\\", "/")
            image = (source / relative).resolve()
            if not name or not image.is_relative_to(source) or image.suffix.lower() != ".png":
                raise ValueError(f"Invalid card entry: {section}")
            data = image.read_bytes()
            if not data.startswith(b"\x89PNG\r\n\x1a\n"):
                raise ValueError(f"Not a PNG: {image.name}")
            digest = hashlib.sha256(data).hexdigest()
            filename = f"card_{digest[:20]}.png"
            if digest not in copied:
                shutil.copyfile(image, folder / filename)
                copied[digest] = filename
            if name in aliases and aliases[name] != filename:
                ambiguous.add(name)
            aliases[name] = filename
        lines = [f"{name}={file}\n" for name, file in sorted(aliases.items()) if name not in ambiguous]
        (folder / "index.txt").write_text("".join(lines), encoding="utf-8")
        report[plural] = {"images": len(copied), "aliases": len(lines), "ambiguous": len(ambiguous)}
    return report


if __name__ == "__main__":
    import json
    if len(sys.argv) != 3:
        raise SystemExit(__doc__)
    print(json.dumps(import_pack(Path(sys.argv[1]), Path(sys.argv[2])), indent=2))
