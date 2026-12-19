//! Gives an NPC's anatomy pieces the skin texture of the NPC's own body.
//!
//! The game's female pieces exist in one version, which carries Lucia's skin, and the male piece in
//! six general tones. A MetaPed item owns a
//! list of variations, and each variation holds its mesh and its three skin assets (colour, normal,
//! material) in separate slots that the engine reads while it assembles a ped. This module appends
//! one more variation to the piece: the same mesh with the assets of the NPC's own body part.
//! Existing variations are never changed, and nothing is written to disk.

use std::sync::atomic::{AtomicU32, Ordering, fence};

const VAR_LEN: usize = 0xb8;
/// Colour, normal and material slots of a variation.
const SKIN_SLOTS: [usize; 3] = [0x10, 0x18, 0x20];
const MESH_SLOT: usize = 0x08;
/// `u32` inherited along the parent chain next to the slots.
const EXTRA_HASH: usize = 0x40;
const PARAMS_PTR: usize = 0x30;
const PARAMS_COUNT: usize = 0x38;
const PARAM_LEN: usize = 0x10;
/// Object size and vtable RVA of a parameter that holds one 64-bit asset id.
const PARAM_VALUE_LEN: usize = 0x10;
const PARAM_VTABLE_RVAS: [u64; 2] = [0x0655_b840, 0x0655_b780];
/// Parameter that tells the engine how a body part maps onto the NPC's skin layers (tan, marks).
const LAYER_MAP_PARAM: u32 = 0x8585_8f5e;
/// `category -> body zone` lookup of the engine, the code it starts with, and its two hash maps
/// (`{ buckets, bucket count, flag, entry count }`). A category that is missing gets no layers.
const ZONE_LOOKUP_RVA: u64 = 0x0087_4660;
const ZONE_LOOKUP_CODE: [u8; 26] = [
    0x84, 0xd2, 0xba, 0x10, 0x1b, 0x01, 0x00, 0xb8, 0xf8, 0x1a, 0x01, 0x00, 0x41, 0xb0, 0x05, 0x48,
    0x0f, 0x45, 0xc2, 0x48, 0x8d, 0x15, 0x26, 0x1a, 0x16, 0x0a,
];
const ZONE_MAP_RVAS: [u64; 2] = [0x0a9e_7b98, 0x0a9e_7bb0];
const NO_ZONE: u8 = 5;
/// "Nothing here" assets the game uses for hidden parts and for untextured templates.
const EMPTY_ASSETS: [u64; 6] = [
    0x1e29_578a_23d8_39f3,
    0xd228_8f45_8ac8_c7e2,
    0x700b_e8f2_9f49_a005,
    0x13b3_a5b9_16ac_7f30,
    0x62af_3351_89c5_eebe,
    0x8dc9_0d48_0524_5ed9,
];
/// `joaat("base")`.
const DEFAULT_VARIATION: u32 = 0x44e2_1c90;
const SPARE_VARIATIONS: u32 = 60;
const MAX_VARIATIONS: u32 = 512;

const ENGINE_ALLOC_RVA: u64 = 0x04d9_c140;
const ENGINE_ALLOC_CODE: [u8; 10] = [0x48, 0x89, 0xc8, 0x48, 0x89, 0xd1, 0x48, 0x89, 0xc2, 0xe9];

type LookupItem = extern "system" fn(u8, u32) -> u64;
type EngineAlloc = extern "system" fn(u64, u64) -> u64;

pub struct Engine {
    base: u64,
    lookup: LookupItem,
    /// The engine's own allocator, because the engine frees a variation list when its pack unloads.
    alloc: EngineAlloc,
}

/// Which of the body's skin assets a piece takes over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FromBody {
    Colour,
    ColourAndMaterial,
    All,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SkinMatch {
    /// Variation that carries the body's skin.
    Own(u32),
    /// The piece already has the body's skin.
    Same,
    /// Nothing was changed; the piece keeps its usual variation.
    Kept(&'static str),
}

/// Kernel-checked read of the process' own memory; a bad address fails instead of faulting.
#[cfg(windows)]
fn read_bytes(addr: u64, len: usize) -> Option<Vec<u8>> {
    use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    if addr <= 0x10000 || addr >= 0x0000_8000_0000_0000 || len == 0 || len > 1 << 20 {
        return None;
    }
    let mut buf = vec![0u8; len];
    let mut got = 0usize;
    let ok = unsafe {
        ReadProcessMemory(
            GetCurrentProcess(),
            addr as *const core::ffi::c_void,
            buf.as_mut_ptr().cast(),
            len,
            &mut got,
        )
    };
    (ok != 0 && got == len).then_some(buf)
}

#[cfg(not(windows))]
fn read_bytes(_addr: u64, _len: usize) -> Option<Vec<u8>> {
    None
}

fn u32_at(b: &[u8], o: usize) -> u32 {
    b.get(o..o + 4)
        .map_or(0, |s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn u64_at(b: &[u8], o: usize) -> u64 {
    u64::from(u32_at(b, o)) | (u64::from(u32_at(b, o + 4)) << 32)
}

fn u16_at(b: &[u8], o: usize) -> u16 {
    (u32_at(b, o & !3) >> ((o & 2) * 8)) as u16
}

/// The engine, or `None` when this is not the game build the addresses were taken from.
pub fn engine(base: u64, lookup_item_rva: u64) -> Option<Engine> {
    if base <= 0x10000 || lookup_item_rva == 0 {
        return None;
    }
    let alloc = base + ENGINE_ALLOC_RVA;
    if read_bytes(alloc, ENGINE_ALLOC_CODE.len())? != ENGINE_ALLOC_CODE {
        return None;
    }
    Some(Engine {
        base,
        lookup: unsafe { std::mem::transmute::<usize, LookupItem>((base + lookup_item_rva) as usize) },
        alloc: unsafe { std::mem::transmute::<usize, EngineAlloc>(alloc as usize) },
    })
}

struct Item {
    addr: u64,
    parent: u32,
    capacity: u32,
    count: u32,
    vars: u64,
}

fn read_item(engine: &Engine, hash: u32) -> Option<Item> {
    let addr = (engine.lookup)(0, hash);
    let raw = read_bytes(addr, 0x58)?;
    let item = Item {
        addr,
        parent: u32_at(&raw, 4),
        capacity: u32_at(&raw, 8),
        count: u32_at(&raw, 0x0c),
        vars: u64_at(&raw, 0x10),
    };
    (u32_at(&raw, 0) == hash && item.count <= MAX_VARIATIONS).then_some(item)
}

fn read_variations(item: &Item) -> Vec<Vec<u8>> {
    if item.count == 0 {
        return Vec::new();
    }
    read_bytes(item.vars, item.count as usize * VAR_LEN)
        .map(|b| b.chunks_exact(VAR_LEN).map(<[u8]>::to_vec).collect())
        .unwrap_or_default()
}

/// What the engine would use for `(item, var)`: each slot from the nearest ancestor that sets it.
#[derive(Default, Debug, PartialEq, Eq)]
struct Resolved {
    mesh: u64,
    skin: [u64; 3],
    extra: u32,
    /// `(list address, count)` of the nearest parameter list.
    params: (u64, u16),
}

fn resolve(engine: &Engine, item_hash: u32, var_hash: u32) -> Option<Resolved> {
    let mut out = Resolved::default();
    let mut found = false;
    let mut hash = item_hash;
    for _ in 0..8 {
        let Some(item) = read_item(engine, hash) else {
            break;
        };
        if let Some(var) = read_variations(&item).iter().find(|v| u32_at(v, 0) == var_hash) {
            found = true;
            if out.mesh == 0 {
                out.mesh = u64_at(var, MESH_SLOT);
            }
            for (slot, &off) in out.skin.iter_mut().zip(&SKIN_SLOTS) {
                if *slot == 0 {
                    *slot = u64_at(var, off);
                }
            }
            if out.extra == 0 {
                out.extra = u32_at(var, EXTRA_HASH);
            }
            if out.params.1 == 0 && u16_at(var, PARAMS_COUNT) != 0 {
                out.params = (u64_at(var, PARAMS_PTR), u16_at(var, PARAMS_COUNT));
            }
        }
        if item.parent == 0 || item.parent == hash {
            break;
        }
        hash = item.parent;
    }
    found.then_some(out)
}

/// The body's colour asset, where it has a real one, and what else `from_body` names. The male piece
/// has a normal map of its own, laid out for its shape.
fn pick_skin(piece: &[u64; 3], body: &[u64; 3], from_body: FromBody) -> Option<[u64; 3]> {
    let real = |asset: u64| asset != 0 && !EMPTY_ASSETS.contains(&asset);
    let of = |slot: usize, take: bool| if take && real(body[slot]) { body[slot] } else { piece[slot] };
    let (normal, material) = match from_body {
        FromBody::Colour => (false, false),
        FromBody::ColourAndMaterial => (false, true),
        FromBody::All => (true, true),
    };
    real(body[0]).then(|| [body[0], of(1, normal), of(2, material)])
}

/// Stable name for a variation with these assets (FNV-1a), never `0`.
fn variation_name(skin: &[u64; 3], layers: Option<u64>) -> u32 {
    let mut h = 0x811c_9dc5u32;
    for byte in skin.iter().copied().chain(layers).flat_map(u64::to_le_bytes) {
        h = (h ^ u32::from(byte)).wrapping_mul(0x0100_0193);
    }
    h.max(1)
}

/// `true` when a variation record holds only slots, the extra hash, flags and parameters (which are
/// copied separately): no other list that a byte copy would share with the original.
fn is_plain_record(var: &[u8]) -> bool {
    const FLAGS: [usize; 5] = [0x28, 0x58, 0x70, 0x88, 0xa0];
    var.len() == VAR_LEN
        && (0x28..VAR_LEN)
            .step_by(4)
            .all(|o| {
                FLAGS.contains(&o)
                    || o == EXTRA_HASH
                    || (PARAMS_PTR..PARAMS_PTR + 0x10).contains(&o)
                    || u32_at(var, o) == 0
            })
}

fn is_asset_param(engine: &Engine, value: &[u8]) -> bool {
    PARAM_VTABLE_RVAS.iter().any(|&rva| u64_at(value, 0) == engine.base.wrapping_add(rva))
}

/// `(key, value object)` pairs of a parameter list.
fn read_params(engine: &Engine, params: (u64, u16)) -> Vec<(u32, Vec<u8>)> {
    let (addr, count) = params;
    if count == 0 || count > 64 {
        return Vec::new();
    }
    let Some(list) = read_bytes(addr, usize::from(count) * PARAM_LEN) else {
        return Vec::new();
    };
    list.chunks_exact(PARAM_LEN)
        .filter_map(|p| Some((u32_at(p, 0), read_bytes(u64_at(p, 8), PARAM_VALUE_LEN)?)))
        .filter(|(_, value)| is_asset_param(engine, value))
        .collect()
}

/// The layer map parameter of `(item, var)`, from the nearest ancestor that has one.
fn layer_map(engine: &Engine, item_hash: u32, var_hash: u32) -> Option<Vec<u8>> {
    let mut hash = item_hash;
    for _ in 0..8 {
        let item = read_item(engine, hash)?;
        if let Some(var) = read_variations(&item).iter().find(|v| u32_at(v, 0) == var_hash) {
            let params = (u64_at(var, PARAMS_PTR), u16_at(var, PARAMS_COUNT));
            if let Some((_, value)) =
                read_params(engine, params).into_iter().find(|&(key, _)| key == LAYER_MAP_PARAM)
            {
                return (u64_at(&value, 8) != 0).then_some(value);
            }
        }
        if item.parent == 0 || item.parent == hash {
            return None;
        }
        hash = item.parent;
    }
    None
}

/// Copies a parameter list into engine memory, so the new variation owns all it points to, with
/// `layers` added. The engine searches these lists by key, so they stay in key order.
fn clone_params(engine: &Engine, params: (u64, u16), layers: Option<&[u8]>) -> Option<(u64, u16)> {
    let Some(layers) = layers else {
        return clone_plain_params(engine, params);
    };
    let mut pairs = if params.1 == 0 { Vec::new() } else { read_params(engine, params) };
    if pairs.len() != usize::from(params.1) || pairs.len() > 8 {
        return None;
    }
    pairs.retain(|&(key, _)| key != LAYER_MAP_PARAM);
    pairs.push((LAYER_MAP_PARAM, layers.to_vec()));
    pairs.sort_by_key(|&(key, _)| key);
    let mut list = Vec::with_capacity(pairs.len() * PARAM_LEN);
    for (key, value) in &pairs {
        list.extend_from_slice(&u64::from(*key).to_le_bytes());
        list.extend_from_slice(&engine_copy(engine, value)?.to_le_bytes());
    }
    Some((engine_copy(engine, &list)?, pairs.len() as u16))
}

fn clone_plain_params(engine: &Engine, params: (u64, u16)) -> Option<(u64, u16)> {
    let (addr, count) = params;
    if count == 0 || count > 8 {
        return None;
    }
    let len = usize::from(count) * PARAM_LEN;
    let mut list = read_bytes(addr, len)?;
    let mut values = Vec::with_capacity(usize::from(count));
    for param in list.chunks_exact(PARAM_LEN) {
        let value = read_bytes(u64_at(param, 8), PARAM_VALUE_LEN)?;
        if !is_asset_param(engine, &value) {
            return None;
        }
        values.push(value);
    }
    for (param, value) in list.chunks_exact_mut(PARAM_LEN).zip(&values) {
        let copy = engine_copy(engine, value)?;
        param[8..16].copy_from_slice(&copy.to_le_bytes());
    }
    Some((engine_copy(engine, &list)?, count))
}

fn engine_copy(engine: &Engine, bytes: &[u8]) -> Option<u64> {
    let addr = (engine.alloc)(8, bytes.len() as u64);
    if addr <= 0x10000 {
        return None;
    }
    unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), addr as *mut u8, bytes.len()) };
    Some(addr)
}

fn store_u32(addr: u64, value: u32) {
    unsafe { (*(addr as *const AtomicU32)).store(value, Ordering::Release) };
}

/// Appends `record` to the item. Readers take the count first and the list second, so the new list
/// is published before the new count and they always see complete records.
fn append_variation(engine: &Engine, item: &Item, record: &[u8]) -> bool {
    let end = item.count as usize * VAR_LEN;
    if item.count < item.capacity {
        unsafe {
            std::ptr::copy_nonoverlapping(record.as_ptr(), (item.vars + end as u64) as *mut u8, VAR_LEN);
        }
    } else {
        let capacity = item.count + SPARE_VARIATIONS;
        let Some(mut list) = read_bytes(item.vars, end) else {
            return false;
        };
        list.extend_from_slice(record);
        list.resize(capacity as usize * VAR_LEN, 0);
        let Some(addr) = engine_copy(engine, &list) else {
            return false;
        };
        fence(Ordering::SeqCst);
        unsafe {
            (*((item.addr + 0x10) as *const std::sync::atomic::AtomicU64)).store(addr, Ordering::SeqCst);
        }
        store_u32(item.addr + 8, capacity);
        // The old list stays allocated: another thread may still be reading it.
    }
    fence(Ordering::SeqCst);
    store_u32(item.addr + 0x0c, item.count + 1);
    true
}

/// The nearest item in the parent chain that lists `var` itself; the piece inherits its list.
fn variation_owner(engine: &Engine, item_hash: u32, var: u32) -> Option<(Item, Vec<Vec<u8>>)> {
    let mut hash = item_hash;
    for _ in 0..8 {
        let item = read_item(engine, hash)?;
        let vars = read_variations(&item);
        if vars.iter().any(|v| u32_at(v, 0) == var) {
            return Some((item, vars));
        }
        if item.parent == 0 || item.parent == hash {
            return None;
        }
        hash = item.parent;
    }
    None
}

/// Finds or creates the variation of `piece` that has the skin of `body` (`(item, variation)`).
/// With `layers` the piece also gets the body's layer map, so that tan lines continue on it.
pub fn own_skin_variation(
    engine: &Engine,
    piece: (u32, u32),
    body: (u32, u32),
    from_body: FromBody,
    layers: bool,
) -> SkinMatch {
    let Some(body_skin) = resolve(engine, body.0, body.1) else {
        return SkinMatch::Kept("body not found");
    };
    let Some(mut current) = resolve(engine, piece.0, piece.1) else {
        return SkinMatch::Kept("piece not found");
    };
    // The alternative shapes only name a colour; take relief and material from the usual shape.
    if let Some(usual) = resolve(engine, piece.0, DEFAULT_VARIATION) {
        for (slot, fallback) in current.skin.iter_mut().zip(usual.skin) {
            if *slot == 0 || EMPTY_ASSETS.contains(slot) {
                *slot = fallback;
            }
        }
    }
    if current.mesh == 0 || EMPTY_ASSETS.contains(&current.mesh) {
        return SkinMatch::Kept("piece has no mesh");
    }
    let Some(skin) = pick_skin(&current.skin, &body_skin.skin, from_body) else {
        return SkinMatch::Kept("body has no skin texture");
    };
    let map = if layers { layer_map(engine, body.0, body.1) } else { None };
    if skin == current.skin && map.is_none() {
        return SkinMatch::Same;
    }
    find_or_add_variation(engine, piece, &current, skin, map.as_deref())
}

/// Finds or creates a variation that equals `piece` as it is. Lucia's nipple piece, worn as it
/// comes, was seen without its colour on NPCs, while every added variation of it looks right.
pub fn same_skin_variation(engine: &Engine, piece: (u32, u32)) -> SkinMatch {
    match resolve(engine, piece.0, piece.1) {
        Some(current) if current.mesh != 0 && !EMPTY_ASSETS.contains(&current.mesh) => {
            find_or_add_variation(engine, piece, &current, current.skin, None)
        }
        _ => SkinMatch::Kept("piece not found"),
    }
}

/// Colour asset of `(item, variation)`, if it has a real one.
pub fn colour_asset(engine: &Engine, item: (u32, u32)) -> Option<u64> {
    resolve(engine, item.0, item.1)
        .map(|r| r.skin[0])
        .filter(|c| *c != 0 && !EMPTY_ASSETS.contains(c))
}

/// Finds or creates the variation of `piece` with the colour asset `colour` and all else its own.
pub fn coloured_variation(engine: &Engine, piece: (u32, u32), colour: u64) -> SkinMatch {
    match resolve(engine, piece.0, piece.1) {
        Some(current) if current.mesh != 0 && !EMPTY_ASSETS.contains(&current.mesh) => {
            let skin = [colour, current.skin[1], current.skin[2]];
            find_or_add_variation(engine, piece, &current, skin, None)
        }
        _ => SkinMatch::Kept("piece not found"),
    }
}

fn find_or_add_variation(
    engine: &Engine,
    piece: (u32, u32),
    current: &Resolved,
    skin: [u64; 3],
    layers: Option<&[u8]>,
) -> SkinMatch {
    let Some((item, vars)) = variation_owner(engine, piece.0, piece.1) else {
        return SkinMatch::Kept("piece not found");
    };
    let Some(template) = vars.iter().find(|v| u32_at(v, 0) == piece.1) else {
        return SkinMatch::Kept("piece not found");
    };
    let map_asset = layers.map(|value| u64_at(value, 8));
    let map_of = |var: &[u8]| {
        read_params(engine, (u64_at(var, PARAMS_PTR), u16_at(var, PARAMS_COUNT)))
            .iter()
            .find(|&&(key, _)| key == LAYER_MAP_PARAM)
            .map(|(_, value)| u64_at(value, 8))
    };
    let mut name = variation_name(&skin, map_asset);
    while let Some(taken) = vars.iter().find(|v| u32_at(v, 0) == name) {
        if SKIN_SLOTS.iter().zip(&skin).all(|(&off, &s)| u64_at(taken, off) == s)
            && u64_at(taken, MESH_SLOT) == current.mesh
            && map_of(taken) == map_asset
        {
            return SkinMatch::Own(name);
        }
        name = name.wrapping_add(1).max(1);
    }
    if !is_plain_record(template) || item.count + 1 >= MAX_VARIATIONS {
        return SkinMatch::Kept("unexpected piece layout");
    }
    let mut record = template.clone();
    record[0..4].copy_from_slice(&name.to_le_bytes());
    record[MESH_SLOT..MESH_SLOT + 8].copy_from_slice(&current.mesh.to_le_bytes());
    for (&off, asset) in SKIN_SLOTS.iter().zip(&skin) {
        record[off..off + 8].copy_from_slice(&asset.to_le_bytes());
    }
    record[EXTRA_HASH..EXTRA_HASH + 4].copy_from_slice(&current.extra.to_le_bytes());
    record[PARAMS_PTR..PARAMS_PTR + 0x10].fill(0);
    let params = clone_params(engine, current.params, layers);
    if layers.is_some() && params.is_none() {
        return SkinMatch::Kept("unexpected piece parameters");
    }
    if let Some((addr, count)) = params {
        record[PARAMS_PTR..PARAMS_PTR + 8].copy_from_slice(&addr.to_le_bytes());
        record[PARAMS_COUNT..PARAMS_COUNT + 2].copy_from_slice(&count.to_le_bytes());
        record[PARAMS_COUNT + 2..PARAMS_COUNT + 4].copy_from_slice(&count.to_le_bytes());
    }
    if append_variation(engine, &item, &record) {
        SkinMatch::Own(name)
    } else {
        SkinMatch::Kept("no memory")
    }
}

fn zone_entry(map: u64, cat: u32) -> Option<(u64, u8)> {
    let head = read_bytes(map, 0x0c)?;
    let (buckets, size) = (u64_at(&head, 0), u32_at(&head, 8));
    if size == 0 || size > 0x10000 {
        return None;
    }
    let slot = buckets + u64::from(cat % size) * 8;
    let mut node = u64_at(&read_bytes(slot, 8)?, 0);
    for _ in 0..64 {
        let raw = read_bytes(node, 0x10)?;
        if u32_at(&raw, 0) == cat {
            return Some((node, raw[4]));
        }
        node = u64_at(&raw, 8);
    }
    None
}

/// Adds `cat` with the zone of `body_cat` to one of the engine's zone maps, unless it is there.
/// Returns the zone before and after; `5` means that a category gets no skin layers.
fn link_zone(engine: &Engine, map: u64, cat: u32, body_cat: u32) -> Option<(u8, u8)> {
    let (_, zone) = zone_entry(map, body_cat)?;
    if let Some((_, own)) = zone_entry(map, cat) {
        return Some((own, own));
    }
    let head = read_bytes(map, 0x14)?;
    let (buckets, size, entries) = (u64_at(&head, 0), u32_at(&head, 8), u32_at(&head, 0x10));
    let slot = buckets + u64::from(cat % size) * 8;
    let first = u64_at(&read_bytes(slot, 8)?, 0);
    let mut node = [0u8; 0x10];
    node[0..4].copy_from_slice(&cat.to_le_bytes());
    node[4] = zone;
    node[8..16].copy_from_slice(&first.to_le_bytes());
    // The engine frees the nodes when it reloads the map, so the new one comes from its allocator.
    let addr = engine_copy(engine, &node)?;
    fence(Ordering::SeqCst);
    unsafe { (*(slot as *const std::sync::atomic::AtomicU64)).store(addr, Ordering::SeqCst) };
    store_u32(map + 0x10, entries + 1);
    Some((NO_ZONE, zone))
}

/// Makes each piece category in `links` (`(piece, body)`) get the skin layers of the body part it
/// sits on. Safe to call before every strip.
pub fn link_piece_zones(engine: &Engine, links: &[(u32, u32)]) -> Result<(), &'static str> {
    if read_bytes(engine.base + ZONE_LOOKUP_RVA, ZONE_LOOKUP_CODE.len()).as_deref()
        != Some(&ZONE_LOOKUP_CODE[..])
    {
        return Err("other game build");
    }
    for rva in ZONE_MAP_RVAS {
        for &(cat, body_cat) in links {
            let _ = link_zone(engine, engine.base + rva, cat, body_cat);
        }
    }
    Ok(())
}

/// The engine's skin layer lookups: code they start with, `{ buckets, bucket count }` of the map from
/// id to index, and the array that the index is for.
struct LayerTable {
    code_rva: u64,
    code: [u8; 16],
    map_rva: u64,
    array_rva: u64,
    stride: u64,
}
const LAYERS: LayerTable = LayerTable {
    code_rva: 0x00ec_a500,
    code: [0x44, 0x8b, 0x05, 0x69, 0xbe, 0xb0, 0x09, 0x45, 0x85, 0xc0, 0x74, 0x29, 0x89, 0xc8, 0x31, 0xd2],
    map_rva: 0x0a9d_6368,
    array_rva: 0x0a9d_7548,
    stride: 0x58,
};
const LAYER_SETS: LayerTable = LayerTable {
    code_rva: 0x0278_c020,
    code: [0x44, 0x8b, 0x05, 0x61, 0xa3, 0x24, 0x08, 0x45, 0x85, 0xc0, 0x74, 0x29, 0x89, 0xc8, 0x31, 0xd2],
    map_rva: 0x0a9d_6380,
    array_rva: 0x0a9d_7558,
    stride: 0x30,
};

/// `(id, record)` of every entry of one of the tables.
fn read_layer_table(engine: &Engine, table: &LayerTable) -> Option<Vec<(u32, Vec<u8>)>> {
    if read_bytes(engine.base + table.code_rva, 16)? != table.code {
        return None;
    }
    let map = read_bytes(engine.base + table.map_rva, 0x0c)?;
    let (buckets, size) = (u64_at(&map, 0), u32_at(&map, 8));
    let array = u64_at(&read_bytes(engine.base + table.array_rva, 8)?, 0);
    if size == 0 || size > 0x1_0000 || array <= 0x10000 {
        return None;
    }
    let heads = read_bytes(buckets, size as usize * 8)?;
    let mut out = Vec::new();
    for head in heads.chunks_exact(8) {
        let mut node = u64_at(head, 0);
        for _ in 0..256 {
            let Some(raw) = read_bytes(node, 0x10) else { break };
            if let Some(record) =
                read_bytes(array + u64::from(u32_at(&raw, 4)) * table.stride, table.stride as usize)
            {
                out.push((u32_at(&raw, 0), record));
            }
            node = u64_at(&raw, 8);
        }
    }
    out.sort_by_key(|&(id, _)| id);
    Some(out)
}

// ============================================================================
// Piece twins. The engine sorts a ped's skin layers into body zones by the zone in each layer
// record (`+0x50`), and the men's piece shows only the layers of its own zone. A twin is a copy of
// a lower-body colour layer with the piece's zone and an id of its own, added to the engine's
// layer table; a man then gets the twins of his own colour layers, each at his own opacity times
// the layer's strength where the piece joins the body, so his piece takes the colour of his lower
// body and nothing else of it (no tattoos, marks or hair).
// Records of the game are never changed: twins live in memory of Menyoo's own, and only map
// nodes are added (as `link_zone` does).
// ============================================================================

/// The lower-body layers that only colour the skin and also cover the groin, where the piece sits
/// (measured on their masks). Layers that colour only the legs stay off the piece: the body is not
/// coloured by them where the piece joins it. `0xf95e73ac` is left out: its coarse grain showed as
/// dots on the piece, and at the join its mask is weak (0.11).
pub const PIECE_COLOUR_LAYERS: [u32; 24] = [
    0x033a_dabf, 0x0858_d3da, 0x15db_95a8, 0x1ad8_89fa, 0x3167_b718, 0x361e_4085,
    0x3984_b641, 0x456e_1b5d, 0x4b9e_da61, 0x4c82_6d4d, 0x5970_2e07, 0x5f04_812c,
    0x7335_e1af, 0x7f23_d293, 0x827a_4817, 0x8291_e0c5, 0x93ad_ea7e, 0x93fd_41ad,
    0xa5c4_7afd, 0xb36c_4263, 0xb4b7_2c90, 0xc9b2_6eef, 0xdfd4_3817, 0xe7de_2406,
];
/// Strength of each layer's own mask where the piece joins the body (top centre of the lower-body
/// mask, measured from the game's mask textures). The twin covers the whole piece evenly, so its
/// opacity is the man's opacity times this: the piece then gets what the body next to it shows.
pub const PIECE_JOIN_STRENGTH: [(u32, f32); 24] = [
    (0x033a_dabf, 0.38), (0x0858_d3da, 0.08), (0x15db_95a8, 0.98), (0x1ad8_89fa, 0.22),
    (0x3167_b718, 0.47), (0x361e_4085, 0.21), (0x3984_b641, 0.05), (0x456e_1b5d, 0.98),
    (0x4b9e_da61, 0.07), (0x4c82_6d4d, 0.27), (0x5970_2e07, 0.21), (0x5f04_812c, 0.05),
    (0x7335_e1af, 0.98), (0x7f23_d293, 0.19), (0x827a_4817, 0.06), (0x8291_e0c5, 0.02),
    (0x93ad_ea7e, 0.05), (0x93fd_41ad, 0.16), (0xa5c4_7afd, 0.11), (0xb36c_4263, 0.47),
    (0xb4b7_2c90, 0.05), (0xc9b2_6eef, 0.47), (0xdfd4_3817, 0.98), (0xe7de_2406, 0.14),
];

/// Opacity in percent of the twin of `source` for a man who wears `source` at `opacity`.
pub fn piece_join_opacity(source: u32, opacity: u32) -> u32 {
    let strength = PIECE_JOIN_STRENGTH.iter().find(|e| e.0 == source).map_or(0.0, |e| e.1);
    ((opacity.min(100) as f32) * strength).round() as u32
}
/// The even tan of the whole lower body: its mask covers everything evenly. A twin takes this mask
/// in place of its own, so the piece gets the colour and opacity of the layer without its shape
/// (brief lines, leg edges), which on the piece showed as two tones.
const EVEN_MASK_LAYER: u32 = 0xdfd4_3817;
const SUBLAYER_LEN: usize = 0x80;
const SUBLAYER_MASKS: usize = 0x60;
const MASKS_LEN: usize = 0x100;
const LAYER_SUBLAYERS: usize = 0x40;
const LAYER_SUBLAYER_COUNT: usize = 0x38;
/// Lower-body form and folds, and the game's own version of it for the men's piece.
pub const BODY_FORM_LAYER: u32 = 0xeb13_a5d4;
pub const PIECE_FORM_LAYER: u32 = 0xe500_5bf5;
const PIECE_ZONE: u8 = 4;
const LOWER_ZONE: u8 = 2;
const LAYER_LEN: usize = 0x58;
const LAYER_ZONE: usize = 0x50;
const LAYER_ID: usize = 0x48;
const TWIN_BLOCK: usize = 0x1_0000;

struct TwinStore {
    array: u64,
    block: u64,
    next: u64,
    /// `(source, twin, record, sublayers of the twin, sublayers of the source)`.
    twins: Vec<(u32, u32, u64, u64, u64)>,
}

static TWINS: std::sync::Mutex<Option<TwinStore>> = std::sync::Mutex::new(None);

/// `(node, index)` of `id` in the layer map.
fn layer_node(buckets: u64, size: u32, id: u32) -> Option<(u64, u32)> {
    let mut node = u64_at(&read_bytes(buckets + u64::from(id % size) * 8, 8)?, 0);
    for _ in 0..256 {
        let raw = read_bytes(node, 0x10)?;
        if u32_at(&raw, 0) == id {
            return Some((node, u32_at(&raw, 4)));
        }
        node = u64_at(&raw, 8);
    }
    None
}

/// Whether `[block, block + TWIN_BLOCK)` can hold records the engine finds from `array`.
fn in_reach(array: u64, block: u64) -> bool {
    block > array && (block + TWIN_BLOCK as u64 - array) / (LAYER_LEN as u64) < u64::from(u32::MAX)
}

/// Memory for the twins, and where it came from. Records are found as `array + index * 0x58` with
/// a 32-bit index, so the block must lie above the array and within reach. First the engine's own
/// allocator (as for the zone map nodes); else the first free spot Windows gives within 4 GB
/// above the array. Asking for a spot that is taken only gets a refusal.
#[cfg(windows)]
fn twin_block(engine: &Engine, array: u64) -> (u64, &'static str) {
    use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEM_RESERVE, PAGE_READWRITE, VirtualAlloc};
    let own = (engine.alloc)(16, TWIN_BLOCK as u64);
    if own > 0x10000 && in_reach(array, own) {
        unsafe { std::ptr::write_bytes(own as *mut u8, 0, TWIN_BLOCK) };
        return (own, "engine");
    }
    let start = (array + 0xffff) & !0xffff;
    for i in 1..0x1_0000u64 {
        let want = start + i * 0x1_0000;
        if !in_reach(array, want) {
            break;
        }
        let got = unsafe {
            VirtualAlloc(want as *const core::ffi::c_void, TWIN_BLOCK, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE)
        } as u64;
        if got == want {
            return (got, "windows");
        }
    }
    (0, if own > 0x10000 { "engine memory out of reach, no free spot within 4 GB" } else { "no engine memory, no free spot within 4 GB" })
}

#[cfg(not(windows))]
fn twin_block(_engine: &Engine, _array: u64) -> (u64, &'static str) {
    (0, "not windows")
}

/// A free record address in the store that the 32-bit index can name.
fn twin_slot(store: &mut TwinStore) -> Option<(u64, u32)> {
    let first = store.block + (LAYER_LEN as u64 - (store.block - store.array) % LAYER_LEN as u64) % LAYER_LEN as u64;
    let addr = store.next.max(first);
    if addr + LAYER_LEN as u64 > store.block + TWIN_BLOCK as u64 {
        return None;
    }
    store.next = addr + LAYER_LEN as u64;
    let index = (addr - store.array) / LAYER_LEN as u64;
    u32::try_from(index).ok().map(|i| (addr, i))
}

fn write_record(addr: u64, record: &[u8]) {
    unsafe { std::ptr::copy_nonoverlapping(record.as_ptr(), addr as *mut u8, record.len()) };
}

/// Sublayers of `record` with the even masks of [`EVEN_MASK_LAYER`], in engine memory. Every
/// sublayer keeps its own colours and strengths; only the two mask ids of its masks object change.
fn even_sublayers(engine: &Engine, record: &[u8], masks: (u64, u64)) -> Option<u64> {
    let count = u32_at(record, LAYER_SUBLAYER_COUNT) as usize;
    let list = u64_at(record, LAYER_SUBLAYERS);
    if count == 0 || count > 8 {
        return None;
    }
    let mut entries = read_bytes(list, count * SUBLAYER_LEN)?;
    for e in entries.chunks_exact_mut(SUBLAYER_LEN) {
        let object = u64_at(e, SUBLAYER_MASKS);
        let mut copy = read_bytes(object, MASKS_LEN)?;
        copy[0..8].copy_from_slice(&masks.0.to_le_bytes());
        copy[0x60..0x68].copy_from_slice(&masks.1.to_le_bytes());
        let at = engine_copy(engine, &copy)?;
        e[SUBLAYER_MASKS..SUBLAYER_MASKS + 8].copy_from_slice(&at.to_le_bytes());
    }
    engine_copy(engine, &entries)
}

/// The two mask ids of the even tan layer.
fn even_masks(buckets: u64, size: u32, array: u64) -> Option<(u64, u64)> {
    let (_, index) = layer_node(buckets, size, EVEN_MASK_LAYER)?;
    let record = read_bytes(array + u64::from(index) * LAYER_LEN as u64, LAYER_LEN)?;
    let entry = read_bytes(u64_at(&record, LAYER_SUBLAYERS), SUBLAYER_LEN)?;
    let masks = read_bytes(u64_at(&entry, SUBLAYER_MASKS), MASKS_LEN)?;
    let pair = (u64_at(&masks, 0), u64_at(&masks, 0x60));
    (pair.0 != 0).then_some(pair)
}

/// `(source, twin)` for every colour layer of [`PIECE_COLOUR_LAYERS`] the game has, making the
/// twins that are missing. Safe to call before every strip.
pub fn piece_twins(engine: &Engine) -> Result<Vec<(u32, u32)>, &'static str> {
    if read_bytes(engine.base + LAYERS.code_rva, 16).as_deref() != Some(&LAYERS.code[..]) {
        return Err("other game build");
    }
    let map = read_bytes(engine.base + LAYERS.map_rva, 0x0c).ok_or("no layer map")?;
    let (buckets, size) = (u64_at(&map, 0), u32_at(&map, 8));
    let array = u64_at(&read_bytes(engine.base + LAYERS.array_rva, 8).ok_or("no layer array")?, 0);
    if size == 0 || size > 0x1_0000 || array <= 0x10000 || buckets <= 0x10000 {
        return Err("no layer table");
    }
    let mut guard = TWINS.lock().map_err(|_| "busy")?;
    if guard.as_ref().is_none_or(|s| s.array != array) {
        // First call, or the engine moved its records: start over with twins of a new place.
        let (block, from) = twin_block(engine, array);
        if block == 0 {
            return Err(from);
        }
        *guard = Some(TwinStore { array, block, next: block, twins: Vec::new() });
    }
    let store = guard.as_mut().ok_or("busy")?;
    let masks = even_masks(buckets, size, array).ok_or("no even mask")?;
    let mut out = Vec::new();
    for &source in &PIECE_COLOUR_LAYERS {
        let Some((_, index)) = layer_node(buckets, size, source) else { continue };
        let Some(mut record) = read_bytes(array + u64::from(index) * LAYER_LEN as u64, LAYER_LEN) else {
            continue;
        };
        if record[LAYER_ZONE] != LOWER_ZONE {
            continue;
        }
        record[LAYER_ZONE] = PIECE_ZONE;
        let source_list = u64_at(&record, LAYER_SUBLAYERS);
        let cached = store.twins.iter().find(|t| t.0 == source).copied();
        let known = cached.map(|t| (t.1, t.2));
        // The twin's own sublayers with the even masks, made again only if the source's changed.
        let list = match cached {
            Some(t) if t.4 == source_list && t.3 != 0 => t.3,
            _ => match even_sublayers(engine, &record, masks) {
                Some(list) => list,
                None => continue,
            },
        };
        record[LAYER_SUBLAYERS..LAYER_SUBLAYERS + 8].copy_from_slice(&list.to_le_bytes());
        let twin = match known {
            Some((twin, _)) => twin,
            None => {
                let mut twin = source.rotate_left(13) ^ 0x5a17_e4f1;
                while layer_node(buckets, size, twin).is_some() {
                    twin = twin.wrapping_add(1).max(1);
                }
                twin
            }
        };
        record[LAYER_ID..LAYER_ID + 4].copy_from_slice(&twin.to_le_bytes());
        // Reuse the record while it still matches its source, else write a fresh one.
        let current = known.and_then(|(_, addr)| {
            (read_bytes(addr, LAYER_LEN).as_deref() == Some(&record[..])).then_some(addr)
        });
        let addr = match current {
            Some(addr) => addr,
            None => {
                let Some((addr, _)) = twin_slot(store) else { break };
                write_record(addr, &record);
                addr
            }
        };
        let want = u32::try_from((addr - array) / LAYER_LEN as u64).map_err(|_| "out of reach")?;
        match layer_node(buckets, size, twin) {
            Some((node, index)) if index != want => store_u32(node + 4, want),
            Some(_) => {}
            None => {
                let slot = buckets + u64::from(twin % size) * 8;
                let first = u64_at(&read_bytes(slot, 8).ok_or("no bucket")?, 0);
                let mut node = [0u8; 0x10];
                node[0..4].copy_from_slice(&twin.to_le_bytes());
                node[4..8].copy_from_slice(&want.to_le_bytes());
                node[8..16].copy_from_slice(&first.to_le_bytes());
                let at = engine_copy(engine, &node).ok_or("no memory")?;
                fence(Ordering::SeqCst);
                unsafe { (*(slot as *const std::sync::atomic::AtomicU64)).store(at, Ordering::SeqCst) };
            }
        }
        store.twins.retain(|t| t.0 != source);
        store.twins.push((source, twin, addr, list, source_list));
        out.push((source, twin));
    }
    if out.is_empty() {
        return Err("no colour layers");
    }
    Ok(out)
}

/// `(layer, weight)` of a skin layer set, or `None` when `id` names no set.
pub fn layer_set_members(engine: &Engine, id: u32) -> Option<Vec<(u32, f32)>> {
    let sets = read_layer_table(engine, &LAYER_SETS)?;
    let i = sets.binary_search_by_key(&id, |s| s.0).ok()?;
    let record = &sets[i].1;
    let count = usize::from(u16_at(record, 0x10)).min(64);
    if count == 0 {
        return Some(Vec::new());
    }
    let list = read_bytes(u64_at(record, 8), count * 8)?;
    Some(list.chunks_exact(8).map(|l| (u32_at(l, 0), f32::from_bits(u32_at(l, 4)))).collect())
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::sync::Mutex;

    const BASE_VAR: u32 = 0x44e2_1c90;
    const FAKE_BASE: u64 = 0x1_0000_0000;
    static ITEMS: Mutex<Vec<(u32, u64)>> = Mutex::new(Vec::new());
    static SERIAL: Mutex<()> = Mutex::new(());

    extern "system" fn lookup(_: u8, hash: u32) -> u64 {
        ITEMS.lock().unwrap().iter().find(|i| i.0 == hash).map_or(0, |i| i.1)
    }
    extern "system" fn alloc(_: u64, size: u64) -> u64 {
        leak(vec![0xccu8; size as usize])
    }
    fn leak(v: Vec<u8>) -> u64 {
        // Eight-byte aligned, like the engine's allocator.
        let mut words = vec![0u64; v.len().div_ceil(8)];
        for (i, b) in v.iter().enumerate() {
            words[i / 8] |= u64::from(*b) << ((i % 8) * 8);
        }
        Box::leak(words.into_boxed_slice()).as_ptr() as u64
    }
    fn var(name: u32, mesh: u64, skin: [u64; 3], extra: u32, params: (u64, u16)) -> Vec<u8> {
        let mut v = vec![0u8; VAR_LEN];
        v[0..4].copy_from_slice(&name.to_le_bytes());
        v[8..16].copy_from_slice(&mesh.to_le_bytes());
        for (&o, s) in SKIN_SLOTS.iter().zip(&skin) {
            v[o..o + 8].copy_from_slice(&s.to_le_bytes());
        }
        for flag in [0x28, 0x58, 0x70, 0x88, 0xa0] {
            v[flag] = 1;
        }
        v[0x40..0x44].copy_from_slice(&extra.to_le_bytes());
        v[0x30..0x38].copy_from_slice(&params.0.to_le_bytes());
        v[0x38..0x3a].copy_from_slice(&params.1.to_le_bytes());
        v
    }
    fn add_item(hash: u32, parent: u32, vars: &[Vec<u8>]) {
        let mut raw = vec![0u8; 0x58];
        raw[0..4].copy_from_slice(&hash.to_le_bytes());
        raw[4..8].copy_from_slice(&parent.to_le_bytes());
        raw[8..12].copy_from_slice(&(vars.len() as u32).to_le_bytes());
        raw[12..16].copy_from_slice(&(vars.len() as u32).to_le_bytes());
        raw[16..24].copy_from_slice(&leak(vars.concat()).to_le_bytes());
        ITEMS.lock().unwrap().push((hash, leak(raw)));
    }

    const ROOT: u32 = 0xdc18_0dce;
    const TEMPLATE: u32 = 0x1da9_07af;
    const PIECE: u32 = 0x5ba5_864b;
    const MESH: u64 = 0xf21a_e636_6b01_84a8;
    const MESH_V2: u64 = 0x9358_853f_0685_a8d5;
    const LUCIA: [u64; 3] = [0x6847_84bd_aaf9_dd3c, 0x5091_e86d_e619_6bc3, 0x6520_8491_df90_04ae];

    /// The lower piece, its template and root as the game has them, and two bodies.
    fn setup() -> Engine {
        ITEMS.lock().unwrap().clear();
        let mut value = vec![0u8; 16];
        value[0..8].copy_from_slice(&(FAKE_BASE + PARAM_VTABLE_RVAS[0]).to_le_bytes());
        value[8..16].copy_from_slice(&0xd3dd_041a_23ed_ccb6u64.to_le_bytes());
        let mut param = vec![0u8; 16];
        param[0..4].copy_from_slice(&0x92f4_b557u32.to_le_bytes());
        param[8..16].copy_from_slice(&leak(value).to_le_bytes());
        let grey = [0xd228_8f45_8ac8_c7e2, 0x13b3_a5b9_16ac_7f30, 0x8dc9_0d48_0524_5ed9];
        add_item(
            ROOT,
            0,
            &[
                var(BASE_VAR, MESH, grey, 0xe062_2b84, (0, 0)),
                var(0x9d90_363b, MESH_V2, grey, 0xe062_2b84, (0, 0)),
            ],
        );
        add_item(
            TEMPLATE,
            ROOT,
            &[var(BASE_VAR, MESH, [0x02c1_b093_0d8c_1f3f, LUCIA[1], LUCIA[2]], 0, (leak(param), 1))],
        );
        add_item(
            PIECE,
            TEMPLATE,
            &[
                var(BASE_VAR, MESH, LUCIA, 0, (0, 0)),
                var(0x9d90_363b, 0, [LUCIA[0], 0, 0], 0, (0, 0)),
            ],
        );
        add_item(0x0100, 0, &[var(BASE_VAR, 0x974f, [0xf108_6533_87cd_fddd, 0, LUCIA[2]], 0, (0, 0))]);
        add_item(0x0200, 0, &[var(BASE_VAR, 0x974f, LUCIA, 0, (0, 0))]);
        add_item(0x0300, 0, &[var(BASE_VAR, 0x974f, [EMPTY_ASSETS[0], 0, 0], 0, (0, 0))]);
        Engine { base: FAKE_BASE, lookup, alloc }
    }

    #[test]
    fn skin_match_gives_the_piece_the_body_texture_and_keeps_its_shape() {
        let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let e = setup();
        let before = read_variations(&read_item(&e, PIECE).unwrap());
        let SkinMatch::Own(name) = own_skin_variation(&e, (PIECE, BASE_VAR), (0x0100, BASE_VAR), FromBody::All, false) else {
            panic!("no variation");
        };
        let item = read_item(&e, PIECE).unwrap();
        let after = read_variations(&item);
        assert_eq!((item.count, item.capacity), (3, 62));
        assert_eq!(after[..2], before[..], "existing versions must stay untouched");
        let base = resolve(&e, PIECE, BASE_VAR).unwrap();
        let own = resolve(&e, PIECE, name).unwrap();
        assert_eq!(own.mesh, MESH);
        assert_eq!(own.skin, [0xf108_6533_87cd_fddd, LUCIA[1], LUCIA[2]]);
        assert_eq!(own.extra, base.extra);
        // The inherited parameter is an equal but separate copy.
        assert_eq!(own.params.1, 1);
        assert_ne!(own.params.0, base.params.0);
        let (a, b) = (read_bytes(own.params.0, 16).unwrap(), read_bytes(base.params.0, 16).unwrap());
        assert_eq!(a[..8], b[..8]);
        assert_ne!(u64_at(&a, 8), u64_at(&b, 8));
        assert_eq!(read_bytes(u64_at(&a, 8), 16), read_bytes(u64_at(&b, 8), 16));
    }

    #[test]
    fn skin_match_reuses_versions_and_leaves_odd_cases_alone() {
        let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let e = setup();
        let first = own_skin_variation(&e, (PIECE, BASE_VAR), (0x0100, BASE_VAR), FromBody::All, false);
        assert_eq!(own_skin_variation(&e, (PIECE, BASE_VAR), (0x0100, BASE_VAR), FromBody::All, false), first);
        assert_eq!(read_item(&e, PIECE).unwrap().count, 3);
        // A second press sees the piece already wearing its own-skin version.
        let SkinMatch::Own(name) = first else { panic!() };
        assert_eq!(own_skin_variation(&e, (PIECE, name), (0x0100, BASE_VAR), FromBody::All, false), SkinMatch::Same);
        assert_eq!(own_skin_variation(&e, (PIECE, BASE_VAR), (0x0200, BASE_VAR), FromBody::All, false), SkinMatch::Same);
        for body in [(0x0300, BASE_VAR), (0x0999, BASE_VAR), (0x0100, 0x1234)] {
            assert!(matches!(own_skin_variation(&e, (PIECE, BASE_VAR), body, FromBody::All, false), SkinMatch::Kept(_)));
        }
        assert_eq!(read_item(&e, PIECE).unwrap().count, 3);
    }

    #[test]
    fn skin_match_keeps_each_shape_apart_for_the_same_skin() {
        let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let e = setup();
        let body = (0x0100, BASE_VAR);
        let SkinMatch::Own(v1) = own_skin_variation(&e, (PIECE, BASE_VAR), body, FromBody::All, false) else { panic!() };
        let SkinMatch::Own(v2) = own_skin_variation(&e, (PIECE, 0x9d90_363b), body, FromBody::All, false) else { panic!() };
        assert_ne!(v1, v2);
        let (a, b) = (resolve(&e, PIECE, v1).unwrap(), resolve(&e, PIECE, v2).unwrap());
        assert_eq!((a.mesh, b.mesh), (MESH, MESH_V2));
        assert_eq!(a.skin, b.skin);
        assert_eq!(b.skin, [0xf108_6533_87cd_fddd, LUCIA[1], LUCIA[2]]);
        assert_eq!(own_skin_variation(&e, (PIECE, 0x9d90_363b), body, FromBody::All, false), SkinMatch::Own(v2));
        assert_eq!(read_item(&e, PIECE).unwrap().count, 4);
    }

    #[test]
    fn skin_match_copies_a_piece_that_already_matches() {
        let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let e = setup();
        let before = resolve(&e, PIECE, BASE_VAR).unwrap();
        let SkinMatch::Own(name) = same_skin_variation(&e, (PIECE, BASE_VAR)) else {
            panic!("no variation");
        };
        assert_ne!(name, BASE_VAR);
        let copy = resolve(&e, PIECE, name).unwrap();
        assert_eq!((copy.mesh, copy.skin, copy.extra), (before.mesh, before.skin, before.extra));
        assert_eq!(same_skin_variation(&e, (PIECE, BASE_VAR)), SkinMatch::Own(name));
        assert!(matches!(same_skin_variation(&e, (0x77, BASE_VAR)), SkinMatch::Kept(_)));
    }

    #[test]
    fn skin_match_handles_the_male_piece_that_inherits_its_tones() {
        let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let e = setup();
        const SC01: u32 = 0xbcd9_9747;
        let relief = [0x7ebe_aac6_3e69_73e9, 0x2ced_923d_4808_078b];
        let shape = 0x533f_0b0f_74ee_1373;
        let params = resolve(&e, PIECE, BASE_VAR).unwrap().params;
        let tone = |name, tex| var(name, shape, [tex, relief[0], relief[1]], 0xe062_2b84, params);
        add_item(0x0695_510f, 0, &[tone(0xe9f4_717c, 0xd275), tone(SC01, 0xbce4)]);
        add_item(0x91a0_aa3b, 0x0695_510f, &[]);
        let piece = (0x91a0_aa3b, SC01);
        let SkinMatch::Own(name) = own_skin_variation(&e, piece, (0x0100, BASE_VAR), FromBody::Colour, false) else {
            panic!("no variation");
        };
        let own = resolve(&e, piece.0, name).unwrap();
        assert_eq!((own.mesh, own.extra), (shape, 0xe062_2b84));
        assert_eq!(own.skin, [0xf108_6533_87cd_fddd, relief[0], relief[1]]);
        assert_ne!(own.params.0, params.0);
        assert_eq!(read_item(&e, 0x0695_510f).unwrap().count, 3);
        assert_eq!(read_item(&e, 0x91a0_aa3b).unwrap().count, 0);
        assert_eq!(resolve(&e, piece.0, SC01).unwrap().skin[0], 0xbce4);
        assert_eq!(own_skin_variation(&e, piece, (0x0100, BASE_VAR), FromBody::Colour, false), SkinMatch::Own(name));
    }

    #[test]
    fn skin_match_grows_past_its_spare_room() {
        let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let e = setup();
        let mut names = std::collections::HashSet::new();
        for i in 0..150u32 {
            let body = 0x1_0000 + i;
            add_item(body, 0, &[var(BASE_VAR, 1, [0xabc0_0000_0000_0000 + u64::from(i), 0, 0], 0, (0, 0))]);
            let SkinMatch::Own(name) = own_skin_variation(&e, (PIECE, BASE_VAR), (body, BASE_VAR), FromBody::All, false) else {
                panic!("body {i}");
            };
            assert!(names.insert(name));
            assert_eq!(resolve(&e, PIECE, name).unwrap().skin[0], 0xabc0_0000_0000_0000 + u64::from(i));
        }
        assert_eq!(read_item(&e, PIECE).unwrap().count, 152);
    }

    fn params_of(pairs: &[(u32, u64)]) -> (u64, u16) {
        let mut list = Vec::new();
        for &(key, asset) in pairs {
            let mut value = (FAKE_BASE + PARAM_VTABLE_RVAS[1]).to_le_bytes().to_vec();
            value.extend_from_slice(&asset.to_le_bytes());
            list.extend_from_slice(&u64::from(key).to_le_bytes());
            list.extend_from_slice(&leak(value).to_le_bytes());
        }
        (leak(list), pairs.len() as u16)
    }

    #[test]
    fn skin_match_gives_the_piece_the_layer_map_of_the_body() {
        let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let e = setup();
        let map = params_of(&[(0x0edc_2fe7, 7), (LAYER_MAP_PARAM, 0x2784_8149_d532_85d4), (0xe125_85d1, 9)]);
        // The body inherits the map from its parent, past a nearer list that lacks it.
        add_item(0x0400, 0, &[var(BASE_VAR, 1, [5, 6, 7], 0, map)]);
        add_item(0x0401, 0x0400, &[var(BASE_VAR, 1, [0x55, 0, 0], 0, params_of(&[(0x0edc_2fe7, 7)]))]);
        let body = (0x0401, BASE_VAR);
        let plain = own_skin_variation(&e, (PIECE, BASE_VAR), body, FromBody::Colour, false);
        let mapped = own_skin_variation(&e, (PIECE, BASE_VAR), body, FromBody::Colour, true);
        let (SkinMatch::Own(a), SkinMatch::Own(b)) = (plain, mapped) else { panic!() };
        assert_ne!(a, b);
        assert_eq!(own_skin_variation(&e, (PIECE, BASE_VAR), body, FromBody::Colour, true), mapped);
        assert_eq!(layer_map(&e, PIECE, a), None);
        assert_eq!(u64_at(&layer_map(&e, PIECE, b).unwrap(), 8), 0x2784_8149_d532_85d4);
        let own = resolve(&e, PIECE, b).unwrap();
        assert_eq!(own.skin, [0x55, LUCIA[1], LUCIA[2]]);
        let keys: Vec<u32> = read_params(&e, own.params).iter().map(|p| p.0).collect();
        assert_eq!(keys, [LAYER_MAP_PARAM, 0x92f4_b557], "in key order, with the piece's own one");
        // A body without a map leaves the piece as it would be without layers.
        let bare = (0x0100, BASE_VAR);
        assert_eq!(
            own_skin_variation(&e, (PIECE, BASE_VAR), bare, FromBody::Colour, true),
            own_skin_variation(&e, (PIECE, BASE_VAR), bare, FromBody::Colour, false)
        );
        let with_material = own_skin_variation(&e, (PIECE, BASE_VAR), body, FromBody::ColourAndMaterial, true);
        let SkinMatch::Own(c) = with_material else { panic!() };
        assert_eq!(resolve(&e, PIECE, c).unwrap().skin, [0x55, LUCIA[1], 7]);
    }

    #[test]
    fn skin_match_recolours_a_shape_and_leaves_the_rest() {
        let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let e = setup();
        assert_eq!(colour_asset(&e, (PIECE, BASE_VAR)), Some(LUCIA[0]));
        assert_eq!(colour_asset(&e, (ROOT, BASE_VAR)), None, "grey template");
        let SkinMatch::Own(name) = coloured_variation(&e, (PIECE, BASE_VAR), 0xd275) else { panic!() };
        let (own, base) = (resolve(&e, PIECE, name).unwrap(), resolve(&e, PIECE, BASE_VAR).unwrap());
        assert_eq!((own.mesh, own.skin), (base.mesh, [0xd275, LUCIA[1], LUCIA[2]]));
        assert_eq!(coloured_variation(&e, (PIECE, BASE_VAR), 0xd275), SkinMatch::Own(name));
        assert!(matches!(coloured_variation(&e, (0x77, BASE_VAR), 1), SkinMatch::Kept(_)));
    }

    #[test]
    fn skin_match_links_a_piece_to_the_zone_of_its_body_part() {
        let _g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let e = setup();
        const LOWERS: u32 = 0x4492_5bfd;
        const PIECES: u32 = 0x2a7a_13a4;
        for size in [1u32, 10, 37] {
            let mut node = vec![0u8; 16];
            node[0..4].copy_from_slice(&LOWERS.to_le_bytes());
            node[4] = 3;
            let node = leak(node);
            let mut buckets = vec![0u8; size as usize * 8];
            let at = (LOWERS % size) as usize * 8;
            buckets[at..at + 8].copy_from_slice(&node.to_le_bytes());
            let mut map = leak(buckets).to_le_bytes().to_vec();
            map.extend_from_slice(&u64::from(size).to_le_bytes());
            map.extend_from_slice(&1u64.to_le_bytes());
            let map = leak(map);
            assert_eq!(link_zone(&e, map, PIECES, 0x1234), None, "unknown body part");
            assert_eq!(link_zone(&e, map, PIECES, LOWERS), Some((NO_ZONE, 3)));
            assert_eq!(link_zone(&e, map, PIECES, LOWERS), Some((3, 3)), "only once");
            assert_eq!(zone_entry(map, LOWERS).unwrap().1, 3);
            assert_eq!(zone_entry(map, 0x1234), None);
            assert_eq!(u32_at(&read_bytes(map, 0x18).unwrap(), 0x10), 2);
        }
        assert!(link_piece_zones(&e, &[(PIECES, LOWERS)]).is_err());
    }
}

#[cfg(test)]
mod piece_join_tests {
    use super::*;

    #[test]
    fn every_colour_layer_has_a_join_strength_and_only_those() {
        assert_eq!(PIECE_JOIN_STRENGTH.len(), PIECE_COLOUR_LAYERS.len());
        for id in PIECE_COLOUR_LAYERS {
            assert!(PIECE_JOIN_STRENGTH.iter().any(|e| e.0 == id), "{id:08x} has no strength");
        }
        assert!(!PIECE_COLOUR_LAYERS.contains(&0xf95e_73ac));
    }

    #[test]
    fn join_opacity_follows_the_body_at_the_join() {
        assert_eq!(piece_join_opacity(0x5970_2e07, 80), 17);
        assert_eq!(piece_join_opacity(0x0858_d3da, 50), 4);
        assert_eq!(piece_join_opacity(0x7f23_d293, 60), 11);
        assert_eq!(piece_join_opacity(0xdfd4_3817, 50), 49);
        assert_eq!(piece_join_opacity(0xc9b2_6eef, 60), 28);
        assert_eq!(piece_join_opacity(0xf95e_73ac, 75), 0);
        assert_eq!(piece_join_opacity(0x3167_b718, 250), 47);
    }
}
