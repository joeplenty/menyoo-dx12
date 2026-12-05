//! Menyoo DX12 — Live Visual Preview PNG Cards (`menyooStuff/Previews/{vehicles,weapons,peds,props,weathers}/*.png`).
//!
//! Decodes real external 8-bit RGB/RGBA PNGs via `postfx::load_png_backdrop` (using the
//! workspace's existing `zlib-rs` dependency) with an in-memory thumbnail cache (zero per-frame
//! disk I/O), and supports live in-game viewport snapping to save new `.png` previews directly
//! into `menyooStuff/Previews/`.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use super::postfx::load_png_backdrop;

pub const PREVIEW_W: usize = 320;
pub const PREVIEW_H: usize = 180;
/// Portrait information cards preserve the 360x576 aspect ratio of local packs.
pub const INFO_CARD_W: usize = 320;
pub const INFO_CARD_H: usize = 512;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PreviewKind {
    Vehicle,
    Weapon,
    Ped,
    Prop,
    Weather,
}

impl PreviewKind {
    pub const fn folder(self) -> &'static str {
        match self {
            Self::Vehicle => "vehicles",
            Self::Weapon => "weapons",
            Self::Ped => "peds",
            Self::Prop => "props",
            Self::Weather => "weathers",
        }
    }

    pub const fn header_label(self) -> &'static str {
        match self {
            Self::Vehicle => "VEHICLE PREVIEW",
            Self::Weapon => "ARMORY PREVIEW",
            Self::Ped => "PED / MODEL PREVIEW",
            Self::Prop => "SPOONER PROP PREVIEW",
            Self::Weather => "WEATHER PREVIEW",
        }
    }
}

/// Descriptor for the currently highlighted menu item's floating PNG preview card.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PreviewSpec {
    pub kind: PreviewKind,
    pub title: String,
    pub subtitle: String,
    pub badge: String,
    pub exact_slug: String,
    pub hash_hex: String,
    pub category_slug: String,
}

/// Normalizes any display name (`"Apex '95 Bison 900"`, `"Bikes & Cycles"`) into a clean
/// lowercase filesystem slug (`"apex_gtr_coupe"`).
pub fn slugify(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut prev_us = true;
    for ch in s.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_us = false;
        } else if !prev_us {
            out.push('_');
            prev_us = true;
        }
    }
    while out.ends_with('_') {
        out.pop();
    }
    out
}

/// Maps Menyoo's live vehicle category label (`"Bikes & Cycles"`, `"Cars"`, `"Helicopters"`, ...)
/// + optional vehicle name hints onto the best studio preview PNG slug.
pub fn vehicle_category_slug(category: &str, name: &str) -> &'static str {
    let c = category.to_ascii_lowercase();
    let n = name.to_ascii_lowercase();
    if c.contains("bike") || c.contains("cycle") {
        return "bikes";
    }
    if c.contains("boat") || c.contains("water") {
        return "boats";
    }
    if c.contains("heli") {
        return "helicopters";
    }
    if c.contains("plane") || c.contains("air") || c.contains("jet") {
        return "planes";
    }
    if n.contains("bison")
        || n.contains("truck")
        || n.contains("pickup")
        || n.contains("rancher")
        || n.contains("sandking")
        || n.contains("yosemite")
        || n.contains("bobcat")
        || n.contains("sadler")
        || n.contains("mule")
        || n.contains("benson")
        || n.contains("phantom")
        || n.contains("hauler")
        || n.contains("packer")
        || n.contains("pounder")
        || n.contains("flatbed")
        || n.contains("caracara")
        || n.contains("kamacho")
    {
        return "trucks";
    }
    if n.contains("police")
        || n.contains("sheriff")
        || n.contains("ambulance")
        || n.contains("fire")
        || n.contains("fbi")
        || n.contains("riot")
        || n.contains("cruiser")
        || n.contains("interceptor")
    {
        return "emergency";
    }
    if n.contains("granger")
        || n.contains("cavalcade")
        || n.contains("baller")
        || n.contains("jubilee")
        || n.contains("mesa")
        || n.contains("dubsta")
        || n.contains("patriot")
        || n.contains("landstalker")
        || n.contains("gresley")
        || n.contains("serrano")
        || n.contains("van")
        || n.contains("burrito")
        || n.contains("rumpo")
        || n.contains("speedo")
    {
        return "suv";
    }
    if n.contains("gauntlet")
        || n.contains("dominator")
        || n.contains("dukes")
        || n.contains("sabre")
        || n.contains("vigero")
        || n.contains("stallion")
        || n.contains("ruiner")
        || n.contains("phoenix")
        || n.contains("buccaneer")
        || n.contains("tampa")
        || n.contains("tulip")
    {
        return "muscle";
    }
    if n.contains("cheetah")
        || n.contains("infernus")
        || n.contains("banshee")
        || n.contains("turismo")
        || n.contains("comet")
        || n.contains("coquette")
        || n.contains("zentorno")
        || n.contains("adder")
        || n.contains("osiris")
        || n.contains("entity")
        || n.contains("bullet")
        || n.contains("vacca")
        || n.contains("monroe")
    {
        return "super";
    }
    if c.contains("trailer") || c.contains("train") || c.contains("comm") {
        return "commercial";
    }
    "cars"
}

/// Maps weapon category label (`"Pistols"`, `"Assault Rifles"`, ...) to preview PNG slug.
pub fn weapon_category_slug(category: &str) -> &'static str {
    let c = category.to_ascii_lowercase();
    if c.contains("pistol") {
        "pistols"
    } else if c.contains("smg") || c.contains("machine") {
        "smgs"
    } else if c.contains("shotgun") {
        "shotguns"
    } else if c.contains("sniper") {
        "snipers"
    } else if c.contains("heavy") {
        "heavy"
    } else if c.contains("throw") {
        "throwables"
    } else if c.contains("melee") {
        "melee"
    } else {
        "rifles"
    }
}

/// Maps weather name (`"High Pressure"`, `"Thunder"`, `"Fog"`, ...) to atmospheric preview PNG slug.
pub fn weather_category_slug(name: &str) -> &'static str {
    let n = name.to_ascii_lowercase();
    if n.contains("thunder") || n.contains("storm") || n.contains("hurricane") || n.contains("squall") {
        "thunder"
    } else if n.contains("rain") || n.contains("drizzle") || n.contains("shower") || n.contains("monsoon") {
        "rain"
    } else if n.contains("fog") || n.contains("mist") || n.contains("smog") || n.contains("haze") {
        "fog"
    } else if n.contains("cloud") || n.contains("overcast") {
        "clouds"
    } else if n.contains("night") || n.contains("dusk") || n.contains("neon") || n.contains("dark") {
        "night"
    } else if n.contains("sun") || n.contains("clear") || n.contains("high pressure") || n.contains("heat") {
        "sunny"
    } else {
        "default"
    }
}

/// Bounded LRU in-memory RGBA (`0xFFRRGGBB`) thumbnail cache for `menyooStuff/Previews/*.png`.
///
/// Caches both decoded thumbnails (bounded to `MAX_ENTRIES = 64` via true LRU eviction)
/// and negative path misses (cleared on `clear()` / live preview snap) so browsing menus
/// without per-item PNGs performs zero per-frame filesystem `stat()` syscalls.
#[derive(Default)]
pub struct PreviewCache {
    entries: HashMap<PathBuf, (u64, Option<Vec<u32>>)>,
    missing: HashSet<PathBuf>,
    clock: u64,
    card_indexes: HashMap<PathBuf, HashMap<String, String>>,
}

impl PreviewCache {
    const MAX_ENTRIES: usize = 64;
    const MAX_MISSING: usize = 2048;

    pub fn clear(&mut self) {
        self.entries.clear();
        self.missing.clear();
        self.clock = 0;
        self.card_indexes.clear();
    }

    fn next_tick(&mut self) -> u64 {
        self.clock = self.clock.wrapping_add(1);
        self.clock
    }

    fn evict_lru_if_full(&mut self) {
        if self.entries.len() < Self::MAX_ENTRIES {
            return;
        }
        if let Some(oldest_key) = self
            .entries
            .iter()
            .min_by_key(|(_, (tick, _))| *tick)
            .map(|(k, _)| k.clone())
        {
            self.entries.remove(&oldest_key);
        }
    }

    /// Resolves the highest-priority existing PNG for `spec`:
    /// 1. `Previews/<folder>/<exact_slug>.png`
    /// 2. `Previews/<folder>/<hash_hex>.png`
    /// 3. `Previews/<folder>/0x<hash_hex>.png`
    /// 4. `Previews/<folder>/<category_slug>.png`
    /// 5. `Previews/<folder>/default.png`
    pub fn resolve(&mut self, stuff_dir: &Path, spec: &PreviewSpec) -> Option<&[u32]> {
        let base = stuff_dir.join("Previews").join(spec.kind.folder());
        // Decorative category artwork must not impersonate an individual item
        // (for example, a generic sniper picture beside "Claw Hammer").
        let generic_art = !matches!(spec.kind, PreviewKind::Vehicle | PreviewKind::Weapon);
        self.resolve_at(base, spec, PREVIEW_W, PREVIEW_H, generic_art)
    }

    /// Optional, pre-rendered vehicle/weapon information cards. Only exact item
    /// names or hashes match: a category image must never supply another item's stats.
    pub fn resolve_info_card(&mut self, stuff_dir: &Path, spec: &PreviewSpec) -> Option<&[u32]> {
        if !matches!(spec.kind, PreviewKind::Vehicle | PreviewKind::Weapon) {
            return None;
        }
        let base = stuff_dir.join("Cards").join(spec.kind.folder());
        self.resolve_at(base, spec, INFO_CARD_W, INFO_CARD_H, false)
    }

    /// Exact online model references have no invented performance metadata.
    /// They are bundled PNGs: there is no runtime network access.
    pub fn resolve_online_art(&mut self, stuff_dir: &Path, spec: &PreviewSpec) -> Option<&[u32]> {
        if !matches!(spec.kind, PreviewKind::Vehicle | PreviewKind::Weapon) {
            return None;
        }
        let base = stuff_dir.join("Cards/online").join(spec.kind.folder());
        self.resolve_at(base, spec, PREVIEW_W, PREVIEW_H, false)
    }

    fn resolve_at(
        &mut self,
        base: PathBuf,
        spec: &PreviewSpec,
        width: usize,
        height: usize,
        fallbacks: bool,
    ) -> Option<&[u32]> {
        let mut candidates = Vec::<PathBuf>::with_capacity(5);
        if !spec.exact_slug.is_empty() && safe_filename(&spec.exact_slug) {
            candidates.push(base.join(format!("{}.png", spec.exact_slug)));
        }
        if !spec.hash_hex.is_empty() && safe_filename(&spec.hash_hex) {
            let clean_hex = spec
                .hash_hex
                .strip_prefix("0x")
                .or_else(|| spec.hash_hex.strip_prefix("0X"))
                .unwrap_or(&spec.hash_hex);
            candidates.push(base.join(format!("{clean_hex}.png")));
            candidates.push(base.join(format!("0x{clean_hex}.png")));
        }
        if !fallbacks {
            let index = self.card_indexes.entry(base.clone()).or_insert_with(|| {
                load_card_index(&base.join("index.txt"))
            });
            if let Some(file) = index.get(&canonical_card_name(&spec.exact_slug)) {
                candidates.push(base.join(file));
            }
        }
        if fallbacks && !spec.category_slug.is_empty() && safe_filename(&spec.category_slug) {
            candidates.push(base.join(format!("{}.png", spec.category_slug)));
        }
        if fallbacks {
            candidates.push(base.join("default.png"));
        }

        let mut chosen: Option<PathBuf> = None;
        for cand in candidates {
            if let Some((_, cached)) = self.entries.get(&cand) {
                if cached.is_some() {
                    chosen = Some(cand);
                    break;
                }
                continue;
            }
            if self.missing.contains(&cand) {
                continue;
            }
            if cand.is_file() {
                chosen = Some(cand);
                break;
            }
            if self.missing.len() >= Self::MAX_MISSING {
                self.missing.clear();
            }
            self.missing.insert(cand);
        }

        let chosen = chosen?;
        let tick = self.next_tick();
        if let Some((entry_tick, _)) = self.entries.get_mut(&chosen) {
            *entry_tick = tick;
        } else {
            self.evict_lru_if_full();
            let decoded = load_png_backdrop(&chosen, width, height);
            self.entries.insert(chosen.clone(), (tick, decoded));
        }
        self.entries.get(&chosen)?.1.as_deref()
    }
}

fn safe_filename(name: &str) -> bool {
    name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

fn canonical_card_name(name: &str) -> String {
    let slug = slugify(name);
    let mut words: Vec<_> = slug.split('_').filter(|w| !w.is_empty()).collect();
    words.sort_unstable();
    words.join("_")
}

fn load_card_index(path: &Path) -> HashMap<String, String> {
    let mut index = HashMap::new();
    let mut ambiguous = HashSet::new();
    // Bounded read; the optional text index is read only once per cache reload.
    let Ok(file) = std::fs::File::open(path) else { return index; };
    use std::io::Read;
    let mut text = String::new();
    if file.take(512 * 1024).read_to_string(&mut text).is_err() { return index; }
    for line in text.lines().take(4096) {
        let Some((name, file)) = line.split_once('=') else { continue; };
        let name = canonical_card_name(name.trim());
        let file = file.trim();
        let Some(stem) = file.strip_suffix(".png") else { continue; };
        if name.is_empty() || stem.is_empty() || !safe_filename(stem) || ambiguous.contains(&name) {
            continue;
        }
        if let Some(old) = index.get(&name) {
            if old != file { index.remove(&name); ambiguous.insert(name); }
        } else {
            index.insert(name, file.to_owned());
        }
    }
    index
}

/// Encodes an RGBA8 image (`w * h * 4` bytes) to a valid compressed `.png` file using `zlib-rs`
/// (zero extra crate dependencies!). Used by live preview snapping.
pub fn write_rgba_png(path: &Path, w: u32, h: u32, rgba: &[u8]) -> std::io::Result<()> {
    if rgba.len() < (w as usize) * (h as usize) * 4 {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "RGBA buffer smaller than w*h*4",
        ));
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }

    let stride = (w as usize) * 4;
    let mut raw = Vec::with_capacity((stride + 1) * (h as usize));
    for y in 0..h as usize {
        raw.push(0u8); // Filter type 0 (None)
        raw.extend_from_slice(&rgba[y * stride..(y + 1) * stride]);
    }

    let mut compressed = vec![0u8; zlib_rs::compress_bound(raw.len())];
    let (idat, _rc) = zlib_rs::compress_slice(&mut compressed, &raw, zlib_rs::DeflateConfig::new(6));

    let mut out = Vec::with_capacity(idat.len() + 128);
    out.extend_from_slice(b"\x89PNG\r\n\x1a\n");

    let mut ihdr = [0u8; 13];
    ihdr[0..4].copy_from_slice(&w.to_be_bytes());
    ihdr[4..8].copy_from_slice(&h.to_be_bytes());
    ihdr[8] = 8; // 8-bit
    ihdr[9] = 6; // RGBA
    push_png_chunk(&mut out, b"IHDR", &ihdr);
    push_png_chunk(&mut out, b"IDAT", idat);
    push_png_chunk(&mut out, b"IEND", &[]);
    std::fs::write(path, out)
}

fn push_png_chunk(out: &mut Vec<u8>, kind: &[u8; 4], payload: &[u8]) {
    out.extend_from_slice(&(payload.len() as u32).to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(payload);
    let mut crc = 0xFFFF_FFFFu32;
    for &b in kind.iter().chain(payload.iter()) {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = if (crc & 1) != 0 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    out.extend_from_slice(&(!crc).to_be_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card_spec(kind: PreviewKind) -> PreviewSpec {
        PreviewSpec {
            kind, title: "Example".into(), subtitle: String::new(), badge: String::new(),
            exact_slug: "example".into(), hash_hex: "0011223344556677".into(),
            category_slug: "cars".into(),
        }
    }

    #[test]
    fn card_index_matches_word_order_rejects_conflicts_and_paths_and_reloads() {
        let tmp = tempfile::tempdir().unwrap();
        let folder = tmp.path().join("Cards/vehicles");
        write_rgba_png(&folder.join("card_one.png"), 1, 1, &[10, 20, 30, 255]).unwrap();
        let path = folder.join("index.txt");
        std::fs::write(&path, "Example Sports Car=card_one.png\nconflict=one.png\nconflict=two.png\nunsafe=../outside.png\n").unwrap();
        let parsed = load_card_index(&path);
        assert_eq!(parsed.len(), 1);
        let mut spec = card_spec(PreviewKind::Vehicle);
        spec.exact_slug = "sports_car_example".into();
        spec.hash_hex.clear();
        let mut cache = PreviewCache::default();
        assert_eq!(cache.resolve_info_card(tmp.path(), &spec).unwrap()[0] & 0xFFFFFF, 0x0A141E);
        std::fs::write(&path, "").unwrap();
        assert!(cache.resolve_info_card(tmp.path(), &spec).is_some());
        cache.clear();
        assert!(cache.resolve_info_card(tmp.path(), &spec).is_none());
    }

    #[test]
    fn bundled_pack_indexes_reference_existing_pngs() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/Cards");
        for (folder, expected) in [("vehicles", 1198), ("weapons", 392)] {
            let dir = root.join(folder);
            let index = load_card_index(&dir.join("index.txt"));
            assert_eq!(index.len(), expected);
            for file in index.values() {
                let bytes = std::fs::read(dir.join(file)).unwrap();
                assert!(bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
            }
        }
    }

    #[test]
    fn exact_online_art_does_not_use_a_category_placeholder() {
        let tmp = tempfile::tempdir().unwrap();
        let folder = tmp.path().join("Cards/online/weapons");
        write_rgba_png(&folder.join("cars.png"), 1, 1, &[255, 0, 0, 255]).unwrap();
        let spec = card_spec(PreviewKind::Weapon);
        let mut cache = PreviewCache::default();
        assert!(cache.resolve_online_art(tmp.path(), &spec).is_none());
        write_rgba_png(&tmp.path().join("Previews/weapons/cars.png"), 1, 1, &[255, 0, 0, 255]).unwrap();
        write_rgba_png(&tmp.path().join("Previews/weapons/default.png"), 1, 1, &[255, 0, 0, 255]).unwrap();
        assert!(cache.resolve(tmp.path(), &spec).is_none());
        write_rgba_png(&folder.join("example.png"), 1, 1, &[0, 255, 0, 255]).unwrap();
        cache.clear();
        let pixels = cache.resolve_online_art(tmp.path(), &spec).unwrap();
        assert_eq!(pixels.len(), PREVIEW_W * PREVIEW_H);
        assert_eq!(pixels[0] & 0xFFFFFF, 0x00FF00);
    }

    #[test]
    fn information_cards_are_exact_portrait_images_and_reload_after_clear() {
        let tmp = tempfile::tempdir().unwrap();
        let folder = tmp.path().join("Cards/vehicles");
        let spec = card_spec(PreviewKind::Vehicle);
        let mut cache = PreviewCache::default();
        let red = [255, 0, 0, 255];
        let blue = [0, 0, 255, 255];
        // Category/default cards cannot misrepresent an individual vehicle.
        write_rgba_png(&folder.join("cars.png"), 1, 1, &red).unwrap();
        write_rgba_png(&folder.join("default.png"), 1, 1, &red).unwrap();
        assert!(cache.resolve_info_card(tmp.path(), &spec).is_none());
        write_rgba_png(&folder.join("0x0011223344556677.png"), 1, 1, &blue).unwrap();
        cache.clear();
        let pixels = cache.resolve_info_card(tmp.path(), &spec).unwrap();
        assert_eq!(pixels.len(), INFO_CARD_W * INFO_CARD_H);
        assert_eq!(pixels[0] & 0xFFFFFF, 0x0000FF);
        write_rgba_png(&folder.join("example.png"), 1, 1, &red).unwrap();
        cache.clear();
        assert_eq!(cache.resolve_info_card(tmp.path(), &spec).unwrap()[0] & 0xFFFFFF, 0xFF0000);
        assert!(cache.resolve_info_card(tmp.path(), &card_spec(PreviewKind::Ped)).is_none());
    }

    #[test]
    fn broken_information_card_keeps_standard_preview_available() {
        let tmp = tempfile::tempdir().unwrap();
        let spec = card_spec(PreviewKind::Weapon);
        let broken = tmp.path().join("Cards/weapons/example.png");
        std::fs::create_dir_all(broken.parent().unwrap()).unwrap();
        std::fs::write(&broken, b"not a PNG").unwrap();
        write_rgba_png(&tmp.path().join("Previews/weapons/example.png"), 1, 1, &[0, 255, 0, 255]).unwrap();
        let mut cache = PreviewCache::default();
        assert!(cache.resolve_info_card(tmp.path(), &spec).is_none());
        assert_eq!(cache.resolve(tmp.path(), &spec).unwrap().len(), PREVIEW_W * PREVIEW_H);
        let mut unsafe_spec = spec;
        unsafe_spec.exact_slug = "../../outside".into();
        unsafe_spec.hash_hex.clear();
        assert!(cache.resolve_info_card(tmp.path(), &unsafe_spec).is_none());
    }

    #[test]
    fn png_encode_decode_and_preview_cache_roundtrip() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let dir = tmp.path().join("Previews").join("vehicles");
        let path = dir.join("apex_truck.png");
        let mut rgba = vec![0u8; 32 * 18 * 4];
        for i in 0..(32 * 18) {
            rgba[i * 4] = 20;
            rgba[i * 4 + 1] = 220;
            rgba[i * 4 + 2] = 245;
            rgba[i * 4 + 3] = 255;
        }
        write_rgba_png(&path, 32, 18, &rgba).expect("write png");

        let mut cache = PreviewCache::default();
        let spec = PreviewSpec {
            kind: PreviewKind::Vehicle,
            title: "Apex Truck".into(),
            subtitle: "Trucks".into(),
            badge: "TRUCKS".into(),
            exact_slug: slugify("Apex Truck"),
            hash_hex: "deadbeef".into(),
            category_slug: vehicle_category_slug("Cars", "Apex Truck").into(),
        };
        assert_eq!(spec.exact_slug, "apex_truck");
        assert_eq!(spec.category_slug, "trucks");
        let px = cache.resolve(tmp.path(), &spec).expect("decoded preview");
        assert_eq!(px.len(), PREVIEW_W * PREVIEW_H);
        let center = px[(PREVIEW_H / 2) * PREVIEW_W + (PREVIEW_W / 2)];
        assert_eq!((center >> 16) & 0xFF, 20);
        assert_eq!((center >> 8) & 0xFF, 220);
        assert_eq!(center & 0xFF, 245);
    }

    #[test]
    fn preview_cache_supports_0x_hash_negative_misses_and_true_lru() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let dir = tmp.path().join("Previews").join("vehicles");
        let rgba = vec![180u8; 8 * 8 * 4];

        // 0x-prefixed hash filename resolves when exact_slug is missing, and missing slug is cached negatively.
        let hex_path = dir.join("0x0011223344556677.png");
        write_rgba_png(&hex_path, 8, 8, &rgba).expect("write hex png");

        let mut cache = PreviewCache::default();
        let spec = PreviewSpec {
            kind: PreviewKind::Vehicle,
            title: "Test".into(),
            subtitle: "Cars".into(),
            badge: "CARS".into(),
            exact_slug: "nonexistent_slug".into(),
            hash_hex: "0011223344556677".into(),
            category_slug: "cars".into(),
        };
        assert!(cache.resolve(tmp.path(), &spec).is_some());
        assert!(cache.missing.contains(&dir.join("nonexistent_slug.png")));

        // Writing the slug file later is not seen until clear() invalidates negative misses.
        write_rgba_png(&dir.join("nonexistent_slug.png"), 8, 8, &rgba).expect("write slug png");
        assert!(cache.missing.contains(&dir.join("nonexistent_slug.png")));
        cache.clear();
        assert!(cache.missing.is_empty());

        // True LRU eviction: insert MAX_ENTRIES items, touch item 0 so item 1 is LRU, then insert one more.
        for i in 0..=PreviewCache::MAX_ENTRIES {
            let slug = format!("car_{i:03}");
            write_rgba_png(&dir.join(format!("{slug}.png")), 8, 8, &rgba).expect("write car");
        }
        let mk = |i: usize| PreviewSpec {
            kind: PreviewKind::Vehicle,
            title: String::new(),
            subtitle: String::new(),
            badge: String::new(),
            exact_slug: format!("car_{i:03}"),
            hash_hex: String::new(),
            category_slug: String::new(),
        };
        for i in 0..PreviewCache::MAX_ENTRIES {
            assert!(cache.resolve(tmp.path(), &mk(i)).is_some());
        }
        // Re-touch car_000 so car_001 becomes least-recently-used.
        assert!(cache.resolve(tmp.path(), &mk(0)).is_some());
        assert!(cache.resolve(tmp.path(), &mk(PreviewCache::MAX_ENTRIES)).is_some());
        assert_eq!(cache.entries.len(), PreviewCache::MAX_ENTRIES);
        assert!(cache.entries.contains_key(&dir.join("car_000.png")));
        assert!(!cache.entries.contains_key(&dir.join("car_001.png")));
        assert!(cache.entries.contains_key(&dir.join(format!("car_{:03}.png", PreviewCache::MAX_ENTRIES))));
    }
}
