# Vehicle card matching and coverage

The spawner builds a preview from a live display name and a 64-bit model ID.
The name can vary with the language. Saved rides use a name without an ID.
Counting image files or looking up modification names does not measure spawner coverage.

## Optional model bindings

Copy [models.txt](../config/Cards/vehicles/models.txt) into
`menyooStuff/Cards/vehicles/` for the v4.3.0 portrait pack. Keep the original
`index.txt` and `Cards/aliases.json`. Reload with Ctrl+F7. Removing models.txt and
reloading restores the usual name-based lookup.

Each line pairs a 16-digit hexadecimal model ID with a local PNG or WebP basename.
The optional 0x prefix is accepted. A dash blocks a shared title from supplying
a different vehicle's stats. For example, the stock and lifted Bison share a
name alias. Only the stock model retains the supplied portrait.

```text
0x9f29df31fb88898f=card_43c0be2eb89af3290573.png
0x6034e585c058fd02=-
```

An explicit binding skips title matching. An image named for the exact hash
still takes priority over the binding. Conflicting bindings, missing target
images and the dash allow an exact hash thumbnail in
`menyooStuff/Previews/vehicles/`. Unlisted IDs keep the original title, hash,
index and alias lookup. The supplied bindings cover 278 distinct portraits
and three blocked aliases. These mappings target the bundled v4.3.0 filenames.

## Measure an actual catalog

To audit the stock selection rules, start with the stock artwork and omit
models.txt. To measure a replacement pack, install it before the audit.

1. Use a build containing the audit code and enable **Show Item Preview PNGs**.
2. Create an empty `menyooStuff/Cards/vehicle-audit.enabled` file.
3. Open the vehicle spawner after the live catalog has loaded. Highlight a vehicle.
4. Read the new `menyooStuff/Cards/vehicle-audit-<timestamp>/` directory.

The worker takes one snapshot per preview cache. It decodes the selected
candidates in its own cache. Wait for summary.txt before reading the reports.
After a catalog refresh use Ctrl+F7 and highlight a vehicle again for a fresh
snapshot. Remove the marker and clear the cache to end recording.

- `summary.txt` counts rows and distinct portrait files separately.
- `catalog.tsv` lists live, built-in and saved rows with their resolved art.
- `portraits.tsv` includes portraits with zero matches for this snapshot.
- `selected.txt` records each distinct portrait requested by the UI once
  during this session. Scanning the catalog does not populate this file.
  A short browsing session only observes part of the menu.

Reports remain local and can contain custom saved-ride names. The audit is
off by default. No game process or input automation is needed for offline tests.

## Offline comparison

Prepare a UTF-8 TSV with a 16-digit hex ID and display name separated by a tab,
one model per line without a header. The output directory must be new.

```powershell
$stuff = 'C:\path\to\menyooStuff'
$names = (Get-Content -LiteralPath "$stuff\names.json" -Raw -Encoding UTF8 | ConvertFrom-Json).vehicles
$names.PSObject.Properties | ForEach-Object { "$($_.Name)`t$($_.Value)" } | Set-Content -Encoding utf8 names.tsv
cargo run --release --example audit_vehicle_cards -- $stuff names.tsv report
cargo test -p menyoo-dx12 --lib previews::
```

The offline example uses the same decoder and resolver. It never labels a
lookup as a live UI observation. The public v4.3.0 names table supplies 327
rows. With the unmodified pack they reference 275 unique PNGs. The live game
can supply additional or different display names.

## WebP packs and inventory cards

The preview cache accepts static lossless or lossy WebP and legacy PNG. A
single basename can be backed by either file format. For example, an existing
index entry ending in `.png` also finds its `.webp` sibling. WebP is tried
first, with fallback to PNG on missing, oversized, animated or invalid WebP.
An exact custom slug or hash still precedes a general title alias. Explicit
model bindings skip the slug, so a shared display name cannot select the
wrong portrait. Clear the cache after changing artwork.

Portrait model maps live in `Cards/<category>/models.txt`. Vehicle keys use
16 hex digits and inventory keys use 8. A thumbnail alias table under
`Previews/<category>/index.txt` can share a single image between IDs with
byte-identical artwork. The loader first checks individually named thumbnails.
These configuration files are optional. Keep each alias table together with
the art pack it belongs to.

The local audit example can scan the second category with the same reader.

```powershell
$items = (Get-Content -LiteralPath "$stuff\names.json" -Raw -Encoding UTF8 | ConvertFrom-Json).weapons
$items.PSObject.Properties | ForEach-Object { "$($_.Name)`t$($_.Value)" } | Set-Content -Encoding utf8 items.tsv
cargo run --release --example audit_vehicle_cards -- --weapons $stuff items.tsv item-report
```

The summary counts files with the same stem as one logical portrait and reports
`portrait_files`. The catalog column is now `portrait_file`. The optional
live monitor remains specific to vehicles. The PNG setting in older menu
translations controls both formats.

## Studio photos on portrait cards

An explicit ID entry in `Previews/<category>/index.txt` can also supply a
separate 16:9 image for a matching stock portrait. The renderer reads this
local file once when the selection changes. Statistics still come from the
portrait. Its seat and edition labels move to the footer. Missing artwork
falls back to the original photo. Custom layouts remain untouched.

The reference dark-grey pack uses 327 vehicle IDs and 113 inventory IDs. Duplicate
images can share a basename. The vehicle map includes three stock portraits
confirmed by live names and separates two bus variants with the same title.
The 327-row test catalog now resolves 278 portraits and 49 thumbnails.
