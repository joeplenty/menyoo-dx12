# Vehicle and weapon information cards

Optional portrait PNGs can replace the floating thumbnail for an individual
vehicle or weapon. A card can contain a picture, manufacturer, class, seats,
stats, price and variant badges: those details are part of the PNG, not values
read from or written to the game. The feature makes no additional game calls.

The bundled pack contains 600 vehicle cards and 207 weapon cards. The source
installer copies `assets/Cards` into `menyooStuff/Cards`. For manual installation,
copy that folder yourself. Turn on **Show Item Preview PNGs** to display them.

The Pulsebike picture comes from a contributor-supplied gameplay screenshot.
The 68 incomplete online model renders were withdrawn after visual review;
`online-sources.json` retains their review status so the downloader will not
reintroduce them. Further missing artwork requires clean item pictures.

Enable **Settings > Show Item Preview PNGs**, then place local cards under:

```text
menyooStuff/
  Cards/
    vehicles/<item_slug>.png
    weapons/<item_slug>.png
```

Use the item's displayed name in lowercase, replacing runs of punctuation or
spaces with one underscore (for example, `Example Sports Car` becomes
`example_sports_car.png`). Alternatively, use the item's 16-digit hexadecimal
model hash (weapons use an 8-digit item hash), with an optional `0x` prefix. Hash names are preferable when
display names are duplicated. Exact name takes precedence over hash.

Packs can also provide a UTF-8 `index.txt` in each kind's folder:

```text
example_sports_car=card_example.png
```

The index matches names without regard to word order or punctuation. Conflicting
aliases are omitted rather than choosing a potentially wrong card. Indexed
filenames must be PNG basenames, not paths. Exact slug and hash files take
precedence over the index. Indexes are cached and reload with Ctrl+F7.

`scripts/import-info-cards.py` imports existing `vehicle-cards.ini` and
`weapon-cards.ini` packs, deduplicates their PNGs, and writes these indexes.
After importing, run `scripts/update-card-aliases.py` to apply the reviewed
name corrections in `aliases.json`. The optional downloader imports approved
URL-based references only (Pillow is required for preparation only).

Use 8-bit RGB or RGBA PNGs, ideally 360x576 or 320x512. Cards render at 320x512
on the 1920x1080 UI canvas, beside the menu, with their height clamped to the
screen. Both Classic and Modern styles support them. Other aspect ratios are
resized to fit these dimensions.

Cards never fall back to a category or `default.png`, since another item's
stats could be misleading. Missing or invalid cards retain the existing
320x180 exact-item preview behavior. Decorative vehicle/weapon category art
is no longer used as a picture of the selected item. Ped, prop and weather
previews are unchanged.
Cards use the existing bounded LRU and negative-miss cache; repeated rendering
does not reread PNGs. Press **Ctrl+F7** after adding or replacing files.

See `assets/Cards/README.txt` for the bundled pack's provenance and limitations.
Card values are informational and are not verified gameplay stats.


### Weapon combat details

All 207 supplied weapon portraits omit prices. `assets/Cards/weapon-details.json`
contains the reviewable display data. Run `python scripts/render-weapon-details.py`
with Pillow and Windows Segoe UI fonts to redraw the details below the existing
artwork without changing the artwork.

The Mic Scripts [weapon data reference](https://six.mics.dev/weapons/stats)
provides base damage for matched weapons. Shotguns use damage per pellet.
Unique variants label inherited values as base-model damage; their exact damage
has not been verified. Unmatched cards retain the supplied pack's labeled /10
rating. Firing actions use documented game descriptions where available and
otherwise use the real-life counterpart, at the contributor's request. These
inferences are reference information, not measured game behavior; RPM is omitted.
Real-life inspirations are inherited by named variants of the matched base gun.
Source URLs, attribution and qualifications are kept in the metadata and this
pack's documentation rather than footer lines on each card.
