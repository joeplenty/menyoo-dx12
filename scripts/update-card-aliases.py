"""Apply reviewed display-name aliases to bundled card indexes (no image changes)."""
from pathlib import Path
import json
import re


def canonical(name):
    return "_".join(sorted(re.findall(r"[a-z0-9]+", name.lower())))


def update(root):
    groups = json.loads((root / "aliases.json").read_text(encoding="utf-8"))
    for kind, aliases in groups.items():
        path = root / kind / "index.txt"
        index = dict(line.split("=", 1) for line in path.read_text().splitlines())
        for source, target in aliases.items():
            key, target_key = canonical(source), canonical(target)
            image = index[target_key]
            if key in index and index[key] != image:
                raise ValueError(f"Conflicting alias: {source}")
            index[key] = image
        path.write_text("".join(f"{k}={v}\n" for k, v in sorted(index.items())), encoding="utf-8")
        print(f"{kind}: {len(index)} aliases")


if __name__ == "__main__":
    update(Path(__file__).resolve().parents[1] / "assets" / "Cards")
