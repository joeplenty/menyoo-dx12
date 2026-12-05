"""Render trainer details below the existing weapon artwork. Requires Pillow.

Run from the repository root. The top 203 pixels remain unchanged, so rerunning
does not degrade the artwork. weapon-details.json is the reviewable data source.
"""
import json
from pathlib import Path
from PIL import Image, ImageDraw, ImageFont

ROOT = Path(__file__).resolve().parents[1]
CARDS = ROOT / "assets/Cards"
INK, MUTED = "#fff0d4", "#b4a58d"


def font(size, bold=False):
    return ImageFont.truetype("C:/Windows/Fonts/" + ("segoeuib.ttf" if bold else "segoeui.ttf"), size)


def lines(draw, text, size, width=320):
    result, current = [], ""
    for word in text.split():
        trial = (current + " " + word).strip()
        if current and draw.textlength(trial, font=font(size)) > width:
            result.append(current)
            current = word
        else:
            current = trial
    return result + ([current] if current else [])


def render(row):
    path = CARDS / "weapons" / row["image"]
    with Image.open(path) as original:
        assert original.size == (360, 576), path
        art = original.convert("RGB").crop((0, 0, 360, 203))
    card = Image.new("RGB", (360, 576), "#201c19")
    card.paste(art, (0, 0))
    draw = ImageDraw.Draw(card)
    y = 214
    title = (row["maker"] + " " + row["name"]).strip()
    if row["name"].lower().startswith(row["maker"].lower()):
        title = row["name"]
    for line in lines(draw, title, 21)[:2]:
        draw.text((20, y), line, font=font(21, True), fill=INK)
        y += 26
    draw.text((20, 274), row["class"].upper(), font=font(12, True), fill=MUTED)
    if row.get("source"):
        damage = row.get("damage", "Not supplied")
        label = "BASE DAMAGE" if not row["unique"] else "BASE MODEL DAMAGE"
    else:
        damage = f'{row["rating"]:g}/10' if row.get("rating") is not None else "Not supplied"
        label = "DAMAGE RATING (PACK)"
    draw.text((20, 300), label, font=font(12, True), fill=MUTED)
    draw.text((20, 318), damage, font=font(22, True), fill=INK)
    draw.text((20, 352), "ACTION / FIRE MODE", font=font(12, True), fill=MUTED)
    draw.text((20, 370), row["mode"], font=font(21, True), fill=INK)
    draw.text((20, 430), "REAL-LIFE INSPIRATION", font=font(12, True), fill=MUTED)
    for i, line in enumerate(lines(draw, row.get("realLife") or "Not supplied", 15)[:3]):
        draw.text((20, 449 + 19*i), line, font=font(15), fill=INK)
    draw.rounded_rectangle((1, 1, 358, 574), radius=18, outline="#51473e", width=2)
    card.save(path, optimize=True)


if __name__ == "__main__":
    rows = json.loads((CARDS / "weapon-details.json").read_text(encoding="utf-8"))["weapons"]
    for row in rows:
        render(row)
    print(f"Rendered {len(rows)} weapon cards without prices")
