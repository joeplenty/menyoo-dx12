//! Opt-in story-mode suppressors. The main tick identifies the item; only the
//! VISE script fiber performs inventory operations. Fitting and redraw logic
//! adapted from ACDevkit/Kerosene, see LICENSE-Kerosene.
use super::*;
use std::sync::OnceLock;
use std::time::{Duration, Instant};
type Id = [u64; 2];
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
struct Fit {
    gun: u32,
    part: u32,
    name: &'static str,
    slot: u32,
    needs: u32,
    barrel: u32,
    root: u32,
    body: u32,
}
include!("fit_table.rs");

type Held = (u32, u64, u64);
static REDRAWING: AtomicBool = AtomicBool::new(false);
static CANCEL: AtomicBool = AtomicBool::new(false);
static TRANSITION: AtomicBool = AtomicBool::new(false);
static STOPPING: AtomicBool = AtomicBool::new(false);
pub(crate) fn needs_tick() -> bool {
    enabled() != 0
        || MANUAL.load(Ordering::Acquire)
        || CANCEL.load(Ordering::Acquire)
        || PREVIEW.load(Ordering::Relaxed) > 0
}
#[derive(Default, Copy, Clone, Debug)]
struct Item {
    id: Id,
    hash: u32,
    slot: u32,
    on: bool,
    kids: u32,
}
#[derive(Clone, Copy, Debug, PartialEq)]
enum Plan {
    Add,
    Wear(Id),
    Clear(Id),
    Check(Id),
}
type R<T> = Result<T, u32>;
fn choose(gun: u32, parts: &[Item]) -> R<Fit> {
    TABLE
        .iter()
        .filter(|f| f.gun == gun)
        .min_by_key(|f| {
            parts
                .iter()
                .filter(|p| p.slot == f.slot && p.hash == f.part)
                .map(|p| if p.on { 0 } else { 1 })
                .min()
                .unwrap_or(2)
        })
        .copied()
        .ok_or(2)
}
fn plan(f: Fit, parts: &[Item]) -> R<Plan> {
    if f.needs != 0
        && !parts
            .iter()
            .any(|p| p.on && p.slot == f.barrel && p.hash == f.needs)
    {
        return Err(13);
    }
    // Equivalent copies in one slot are common after a loadout refresh.
    // Prefer the fitted item and never remove its children to make room.
    let Some(p) = parts
        .iter()
        .filter(|p| p.hash == f.part && p.slot == f.slot)
        .min_by_key(|p| (!p.on, p.id))
    else {
        return Ok(Plan::Add);
    };
    if !p.on {
        return Ok(Plan::Wear(p.id));
    }
    if let Some(other) = parts
        .iter()
        .find(|q| q.slot == f.slot && q.on && q.id != p.id)
    {
        if other.kids != 0 {
            return Err(25);
        }
        if other.hash == p.hash {
            return Err(39);
        }
        return Ok(Plan::Clear(other.id));
    }
    Ok(Plan::Check(p.id))
}
fn is_copy(p: &Item, gun: u32) -> bool {
    // Kerosene 0.15.5 gun_locker.h. A trunk copy must never receive this change.
    p.hash == gun && matches!(p.slot, 0x7A78C04D | 0x1D2757A5 | 0x2AE8F328)
}
fn carried(items: &[Item], gun: u32, hand: Option<Id>) -> R<Item> {
    let eligible = items.iter().filter(|p| is_copy(p, gun));
    if let Some(raw) = hand {
        // The engine and the script inventory can order 32-bit words
        // differently. Treat two different matching candidates as ambiguous.
        let alt = raw.map(|x| x.rotate_left(32));
        let mut matches = eligible.clone().filter(|p| p.id == raw || p.id == alt);
        let Some(found) = matches.next() else {
            return Err(40);
        };
        return if matches.any(|p| p.id != found.id) {
            Err(37)
        } else {
            Ok(*found)
        };
    }
    let mut worn = eligible.clone().filter(|p| p.on);
    if let Some(p) = worn.next() {
        return if worn.any(|q| q.id != p.id) {
            Err(37)
        } else {
            Ok(*p)
        };
    }
    let mut copies = eligible;
    let p = *copies.next().ok_or(6u32)?;
    if copies.any(|q| q.id != p.id) {
        return Err(37);
    }
    Ok(p)
}

fn read_hand_id(base: u64, r: &RvaTable, ped: u64) -> Option<Id> {
    if base <= 0x10000 || ped <= 0x10000 || r.fn_get_ped_wep_guid_at_attach == 0 {
        return None;
    }
    // Same native read as hook::force_equip_weapon_in_hand, without equipping
    // or rebuilding the inventory. Attach point 0 is the active hand.
    let get: extern "system" fn(u64, *mut [u8; 16], i32, u8) -> u8 =
        unsafe { std::mem::transmute((base + r.fn_get_ped_wep_guid_at_attach) as usize) };
    #[repr(align(16))]
    struct Raw([u8; 16]);
    let mut raw = Raw([0; 16]);
    if get(ped, &mut raw.0, 0, 0) == 0 {
        return None;
    }
    let id = [
        u64::from_le_bytes(raw.0[..8].try_into().unwrap()),
        u64::from_le_bytes(raw.0[8..].try_into().unwrap()),
    ];
    (id != [0; 2] && id != [u64::MAX; 2]).then_some(id)
}

// Kerosene gun_base.h: a standard and a variant may both be fitted.
// The single fitted standard takes precedence, regardless of iteration order.
fn select_body(roots: &[Item], f: Fit) -> R<Item> {
    let mut slot = roots.iter().filter(|p| p.slot == f.root);
    let mut standard = slot.clone().filter(|p| p.hash == f.body);
    let mut equipped = standard.clone().filter(|p| p.on);
    if let Some(body) = equipped.next() {
        return if equipped.next().is_none() {
            Ok(*body)
        } else {
            Err(7)
        };
    }
    let body = *standard.next().ok_or(12u32)?;
    if standard.next().is_some() {
        return Err(7);
    }
    // A conflicting variant may hide every part fitted to an inactive body.
    if slot.any(|p| p.id != body.id) || body.kids == 0 {
        return Err(12);
    }
    Ok(body)
}

// When the inventory lists more than one standard body, only a unique
// owner offered by the engine or one uniquely active mount may break the tie.
fn body_for(
    roots: &[Item],
    f: Fit,
    find: impl FnOnce(&[Id]) -> Option<usize>,
    mut children: impl FnMut(Item) -> R<Vec<Item>>,
) -> R<Item> {
    match select_body(roots, f) {
        Err(7) => {}
        other => return other,
    }
    let mut bodies: Vec<Item> = roots
        .iter()
        .copied()
        .filter(|q| q.slot == f.root && q.hash == f.body)
        .collect();
    if bodies.iter().any(|q| q.on) {
        bodies.retain(|q| q.on);
    }
    if bodies.len() > 16 || bodies.is_empty() {
        return Err(38);
    }
    if !bodies[0].on
        && roots
            .iter()
            .any(|q| q.slot == f.root && q.hash != f.body && q.on)
    {
        return Err(12);
    }
    let ids: Vec<_> = bodies.iter().map(|q| q.id).collect();
    if let Some(i) = find(&ids) {
        return bodies.get(i).copied().ok_or(38);
    }
    let mut any_active = None;
    let mut target = None;
    let mut any_count = 0;
    let mut target_count = 0;
    for q in bodies {
        if q.kids == 0 {
            continue;
        }
        let parts = children(q)?;
        if parts.iter().any(|v| v.on) {
            any_count += 1;
            any_active = Some(q);
            if parts.iter().any(|v| v.on && v.slot == f.slot) {
                target_count += 1;
                target = Some(q);
            }
        }
    }
    if target_count == 1 {
        return target.ok_or(38);
    }
    if any_count == 1 {
        return any_active.ok_or(38);
    }
    Err(38)
}

static ENABLED: AtomicU32 = AtomicU32::new(0);
// Keep a short-lived read-only snapshot while the attachments page is visible.
// A one-shot choice is bound to that exact hand, then checked again on the main tick.
static PREVIEW: AtomicU32 = AtomicU32::new(0);
static HELD: Mutex<Option<(Held, Instant)>> = Mutex::new(None);
static MANUAL: AtomicBool = AtomicBool::new(false);
fn snapshot() -> Option<Held> {
    let (key, at) = (*HELD.try_lock().ok()?)?;
    (key.1 != 0 && at.elapsed() < Duration::from_secs(1)).then_some(key)
}
pub(crate) fn options() -> impl Iterator<Item = (u32, u32, &'static str)> {
    PREVIEW.store(5, Ordering::Relaxed);
    let model = snapshot().map(|key| key.0);
    TABLE
        .iter()
        .filter(move |f| Some(f.gun) == model)
        .map(|f| (f.gun, f.part, f.name))
}
pub(crate) fn fit_once(gun: u32, part: u32) {
    let Ok(mut pending) = ACTIVE.try_lock() else {
        return;
    };
    if enabled() != 0
        || REDRAWING.load(Ordering::Acquire)
        || TRANSITION.load(Ordering::Acquire)
        || STOPPING.load(Ordering::Acquire)
        || CANCEL.load(Ordering::Acquire)
        || crate::coop::is_active()
        || pending.as_ref().is_some_and(|j| !j.done)
    {
        return;
    }
    let Some(key) = snapshot().filter(|k| k.0 == gun) else {
        STATUS.store(24, Ordering::Release);
        return;
    };
    let Some(&f) = TABLE.iter().find(|f| f.gun == gun && f.part == part) else {
        STATUS.store(2, Ordering::Release);
        return;
    };
    let mut j = Job::new(key, f);
    j.manual = true;
    j.message(17);
    *pending = Some(j);
    MANUAL.store(true, Ordering::Release);
}

static STATUS: AtomicU32 = AtomicU32::new(0);
static ACTIVE: Mutex<Option<Job>> = Mutex::new(None);
pub(crate) fn enabled() -> u32 {
    ENABLED.load(Ordering::Acquire)
}
pub(crate) fn set_enabled(on: bool) {
    // Never wait on a script native from the menu thread.
    CANCEL.store(true, Ordering::Release);
    MANUAL.store(false, Ordering::Release);
    ENABLED.store(on.into(), Ordering::Release);
    STATUS.store(0, Ordering::Release);
    if let Ok(mut pending) = ACTIVE.try_lock() {
        *pending = None;
        CANCEL.store(false, Ordering::Release);
    }
}
pub(crate) fn status() -> &'static str {
    if crate::coop::is_active() {
        return "Story mode only";
    }
    match STATUS.load(Ordering::Acquire) {
        1 | 6 => "Draw a weapon",
        2 => "No compatible part",
        3 | 10 | 16 | 20 | 32 => "Fitting...",
        5 => "Fitted",
        7 | 37 | 38 | 39 | 40 => "Ambiguous item",
        8 => "Inventory unavailable",
        9 => "VISE required",
        12 => "Standard body required",
        13 => "6-inch barrel required",
        15 | 27 => "Timed out",
        17 | 18 | 29 => "Waiting for inventory",
        19 | 24 | 35 => "Weapon changed",
        25 => "Mount in use",
        28 => "No matching slot",
        30 | 42 => "Unsupported build",
        33 => "Story mode only",
        36 => "Fitted, redraw weapon",
        26 => "VISE did not respond",
        41 => "Mission inventory",
        0 if enabled() == 0 => "Choose a suppressor",
        0 => "Checking weapon",
        _ => "Fit rejected",
    }
}
struct Job {
    manual: bool,
    key: Held,
    start: Instant,
    time: Instant,
    last: (u32, u32),
    owner: Option<(u32, Id, Id)>,
    fit: Fit,
    hand: Option<Id>,
    script_hand: Option<Id>,
    copies: bool,
    redraw: Option<Id>,
    base: u64,
    added: bool,
    wear: bool,
    clear: bool,
    check: Option<Id>,
    done: bool,
    age: u32,
}
impl Job {
    fn new(key: (u32, u64, u64), fit: Fit) -> Self {
        let now = Instant::now();
        Self {
            manual: false,
            key,
            start: now,
            time: now,
            last: (99, 0),
            owner: None,
            fit,
            hand: None,
            script_hand: None,
            copies: false,
            redraw: None,
            base: 0,
            added: false,
            wear: false,
            clear: false,
            check: None,
            done: false,
            age: 0,
        }
    }
    fn expired(&self) -> bool {
        self.start.elapsed() > Duration::from_secs(12)
    }
    fn message(&mut self, n: u32) {
        STATUS.store(n, Ordering::Release);
        self.last = (n, self.fit.part);
    }
    fn stop(&mut self, n: u32) {
        self.done = true;
        if self.manual {
            MANUAL.store(false, Ordering::Release);
        }
        self.message(n);
    }
    fn authorized(&self) -> bool {
        (if self.manual {
            MANUAL.load(Ordering::Acquire)
        } else {
            enabled() != 0
        }) && !CANCEL.load(Ordering::Acquire)
            && !TRANSITION.load(Ordering::Acquire)
            && !STOPPING.load(Ordering::Acquire)
            && !crate::coop::is_active()
            && !is_game_paused()
    }
}

// VISE's bundled ViceHook SDK. Its natives are valid only on the script fiber.
struct Api {
    init: extern "C" fn(u64),
    push: extern "C" fn(u64),
    call: extern "C" fn() -> *const u64,
    wait: extern "C" fn(u32),
    register: extern "C" fn(usize, extern "C" fn()),
    unregister: extern "C" fn(usize),
    module: usize,
}
static SDK: OnceLock<Api> = OnceLock::new();
static REGISTERED: Mutex<bool> = Mutex::new(false);

pub(crate) fn start() {
    STOPPING.store(false, Ordering::Release);
}
pub(crate) fn shutdown() {
    STOPPING.store(true, Ordering::Release);
    set_enabled(false);
    let mut registered = REGISTERED.lock().unwrap_or_else(|e| e.into_inner());
    if *registered
        && let Some(api) = SDK.get()
        && let Some(live) = load()
        && live.register as usize == api.register as usize
    {
        (live.unregister)(api.module);
    }
    *registered = false;
    REDRAWING.store(false, Ordering::Release);
}
fn ensure_sdk() -> bool {
    let Ok(mut registered) = REGISTERED.try_lock() else {
        return false;
    };
    if STOPPING.load(Ordering::Acquire) {
        return false;
    }
    if *registered {
        return true;
    }
    let Some(live) = load() else { return false };
    let addr = live.register as usize;
    let api = SDK.get_or_init(|| live);
    if api.register as usize != addr {
        return false;
    }
    (api.register)(api.module, fiber);
    *registered = true;
    true
}
fn load() -> Option<Api> {
    use windows_sys::Win32::System::LibraryLoader::*;
    unsafe {
        let h = GetModuleHandleW(windows_sys::core::w!("ViceHook.dll"));
        if h.is_null() || GetModuleHandleW(windows_sys::core::w!("vise_core.dll")).is_null() {
            return None;
        }
        let mut module = std::ptr::null_mut();
        if GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
            fiber as *const () as *const u16,
            &mut module,
        ) == 0
        {
            return None;
        }
        macro_rules! api {
            ($name:literal) => {
                std::mem::transmute(GetProcAddress(h, concat!($name, "\0").as_ptr())?)
            };
        }
        Some(Api {
            init: api!("nativeInit"),
            push: api!("nativePush64"),
            call: api!("nativeCall"),
            wait: api!("scriptWait"),
            register: api!("scriptRegister"),
            unregister: api!("scriptUnregister"),
            module: module as usize,
        })
    }
}
#[repr(align(16))]
struct Buf([u64; 32]);
impl Buf {
    fn guid(id: Id) -> Self {
        let mut b = Self([0; 32]);
        b.0[..2].copy_from_slice(&id);
        b
    }
    fn ptr(&mut self) -> u64 {
        self.0.as_mut_ptr() as u64
    }
    fn id(&self) -> Id {
        [self.0[0], self.0[1]]
    }
    fn item(&self) -> R<Item> {
        let p = Item {
            id: self.id(),
            hash: self.0[2] as u32,
            slot: (self.0[4] >> 32) as u32,
            on: self.0[5] as u8 != 0,
            kids: self.0[7] as u32,
        };
        if p.id == [0, 0] || p.kids > 8192 {
            return Err(8);
        }
        Ok(p)
    }
    fn parent(&self) -> Id {
        [
            (self.0[2] >> 32) | (self.0[3] << 32),
            (self.0[3] >> 32) | (self.0[4] << 32),
        ]
    }
}
impl Api {
    fn invoke(&self, h: u64, args: &[u64]) -> *const u64 {
        (self.init)(h);
        for a in args {
            (self.push)(*a)
        }
        (self.call)()
    }
    fn checked(&self, h: u64, args: &[u64]) -> Option<u32> {
        let ret = self.invoke(h, args);
        if ret.is_null() {
            None
        } else {
            Some(unsafe { ret.read_unaligned() as u32 })
        }
    }
    fn n(&self, h: u64, args: &[u64]) -> u32 {
        let ret = self.invoke(h, args);
        if ret.is_null() {
            0
        } else {
            unsafe { *ret as u32 }
        }
    }
    fn pair(&self, h: u64, args: &[u64]) -> [u64; 2] {
        let ret = self.invoke(h, args);
        // VISE sdk/compat/vicehook/{types,nativecaller}.h: Entity and Vector3
        // return two consecutive VM cells, valid until the next invocation.
        if ret.is_null() {
            [0; 2]
        } else {
            unsafe { ret.cast::<[u64; 2]>().read_unaligned() }
        }
    }
    fn record(&self, inv: u64, id: Id) -> R<Buf> {
        let mut g = Buf::guid(id);
        let mut b = Buf([0; 32]);
        if self.n(0x3B546F7668FF1710, &[inv, g.ptr(), b.ptr(), 0]) == 0 || b.id() != id {
            return Err(8);
        }
        Ok(b)
    }
    fn child(&self, inv: u64, id: Id, i: u32) -> R<Item> {
        let mut g = Buf::guid(id);
        let mut b = Buf([0; 32]);
        if self.n(0xD4C7C4BB3265B7A0, &[inv, g.ptr(), i as u64, b.ptr()]) == 0 || b.parent() != id {
            return Err(8);
        }
        b.item()
    }
    fn children(&self, inv: u64, p: Item) -> R<Vec<Item>> {
        if p.kids > 512 {
            return Err(8);
        }
        let mut seen = std::collections::BTreeMap::new();
        let mut rows = Vec::new();
        for i in 0..p.kids {
            let c = self.child(inv, p.id, i)?;
            let signature = (c.hash, c.slot, c.on, c.kids);
            if let Some(old) = seen.insert(c.id, signature) {
                if old != signature {
                    return Err(8);
                }
                continue;
            }
            rows.push(c);
        }
        Ok(rows)
    }
    fn character(&self, inv: u64, ped: [u64; 2]) -> R<Item> {
        let mut z = Buf([0; 32]);
        let mut g = Buf([0; 32]);
        if self.n(
            0xE7A37576779202C1,
            &[inv, z.ptr(), 0x350BCC77, 0x3DABBFA7, g.ptr()],
        ) == 0
        {
            return Err(8);
        }
        let mut r = self.record(inv, g.id())?;
        for _ in 0..12 {
            if r.parent() == [0, 0] {
                break;
            }
            r = self.record(inv, r.parent())?;
        }
        let body = if self.n(0x8B7745B99260A055, &ped) != 0 {
            0x28B9713F
        } else {
            0xF31883A7
        };
        for ch in self
            .children(inv, r.item()?)?
            .into_iter()
            .filter(|c| c.hash == 0x4F31C2D3)
        {
            let stuff = self.children(inv, ch)?;
            if let Some(w) = stuff.iter().find(|x| x.hash == 0x350BCC77) {
                for i in 0..w.kids {
                    let h = self.child(inv, w.id, i)?.hash;
                    if h == body {
                        return Ok(ch);
                    }
                    if h == 0x28B9713F || h == 0xF31883A7 {
                        break;
                    }
                }
            }
        }
        Err(18)
    }
    fn current(&self, ped: [u64; 2]) -> u32 {
        let mut b = Buf([0; 32]);
        self.n(0x465FE2ABC5781BB4, &[ped[0], ped[1], b.ptr(), 0, 0]);
        b.0[0] as u32
    }
    // weapons::heldGuid, Kerosene 0.15.5. VISE returns this GUID in inventory
    // order, unlike the attachment-point fallback. It must match both cells.
    fn current_guid(&self, ped: Id) -> Option<Id> {
        let mut out = Buf([0; 32]);
        if self.n(0xC498B5E24B6DE1D7, &[ped[0], ped[1], out.ptr()]) == 0 {
            return None;
        }
        let id = out.id();
        (id != [0; 2] && id != [u64::MAX; 2]).then_some(id)
    }
    fn equip(&self, inv: u64, id: Id, slot: u32) {
        let mut g = Buf::guid(id);
        self.n(
            0x7AD89F2F8CBCEE1D,
            &[inv, g.ptr(), (slot != 0) as u64, slot as u64],
        );
    }
}

#[derive(Clone, Copy, Debug, Default)]
#[repr(C)]
struct Booking {
    code: i32,
    offered: u32,
    route: u32,
    tx: u32,
    first: i32,
    failed_check: u32,
    host_lock: u32,
}
const _: () = assert!(size_of::<Booking>() == 28);

#[cfg(all(target_os = "windows", target_arch = "x86_64", target_env = "msvc"))]
unsafe extern "C" {
    fn menyoo_fit_owner(
        base: u64,
        ped: *const u64,
        slot: u32,
        part: u32,
        pairs: *const u64,
        count: u32,
    ) -> i32;
    fn menyoo_fit_booking(
        base: u64,
        ped: *const u64,
        inv: u32,
        owner: *const u64,
        slot: u32,
        part: u32,
        occupied: u32,
        out: *mut Booking,
    );
}

fn offered_body(base: u64, ped: Id, f: Fit, ids: &[Id]) -> Option<usize> {
    if base <= 0x10000
        || ped == [0; 2]
        || ids.len() > 16
        || ids.is_empty()
        || crate::coop::is_active()
    {
        return None;
    }
    #[cfg(all(target_os = "windows", target_arch = "x86_64", target_env = "msvc"))]
    {
        let i = unsafe {
            menyoo_fit_owner(
                base,
                ped.as_ptr(),
                f.slot,
                f.part,
                ids.as_ptr().cast(),
                ids.len() as u32,
            )
        };
        return usize::try_from(i).ok().filter(|i| *i < ids.len());
    }
    #[allow(unreachable_code)]
    None
}

fn book_part(base: u64, ped: Id, inv: u32, owner: Id, f: Fit, occupied: bool) -> Booking {
    let mut result = Booking {
        code: -3,
        ..Default::default()
    };
    if base <= 0x10000
        || ped == [0; 2]
        || owner == [0; 2]
        || matches!(inv, 0 | u32::MAX)
        || f.part == 0
        || f.slot == 0
        || crate::coop::is_active()
    {
        return result;
    }
    #[cfg(all(target_os = "windows", target_arch = "x86_64", target_env = "msvc"))]
    // All inputs are owned by this call. The adapter has no retained pointers.
    unsafe {
        menyoo_fit_booking(
            base,
            ped.as_ptr(),
            inv,
            owner.as_ptr(),
            f.slot,
            f.part,
            occupied.into(),
            &mut result,
        );
    }
    result
}

fn process(a: &Api, j: &mut Job, cache: &mut Option<(u64, [u64; 2], u64, Id)>) -> R<()> {
    let base = j.base;
    process_with(a, j, cache, |ped, inv, owner, f, occupied| {
        book_part(base, ped, inv, owner, f, occupied)
    })
}
fn process_with(
    a: &Api,
    j: &mut Job,
    cache: &mut Option<(u64, [u64; 2], u64, Id)>,
    mut book: impl FnMut(Id, u32, Id, Fit, bool) -> Booking,
) -> R<()> {
    if crate::coop::is_active() {
        j.stop(33);
        return Ok(());
    }
    let ped = a.pair(0x6471F11FF69D8A77, &[]);
    if ped == [0; 2] || a.current(ped) != j.key.0 {
        return Err(19);
    }
    let inv = a.n(0x5C09919CEC2DCB5D, &ped) as u64;
    if inv == 0 || inv == u32::MAX as u64 {
        return Err(8);
    }
    if (0xC0000006..=0xC0000008).contains(&inv) {
        return Err(41);
    }
    let exact = a.current_guid(ped);
    if let Some(previous) = j.script_hand {
        // Do not fall back to a different copy after a partial transaction.
        if exact.is_none() {
            return Err(40);
        }
        if j.owner.is_some() && exact != Some(previous) {
            return Err(24);
        }
    }
    // Once native identity was available, even a pending locker lookup
    // must not downgrade to an attachment guess on the next script frame.
    j.script_hand = exact;
    let ch = match *cache {
        Some((i, p, k, id)) if (i, p, k) == (inv, ped, j.key.2) => a.record(inv, id)?.item()?,
        _ => {
            let c = a.character(inv, ped)?;
            *cache = Some((inv, ped, j.key.2, c.id));
            c
        }
    };
    if ch.hash != 0x4F31C2D3 {
        return Err(18);
    }
    // Only visit this character's lockers. Never walk the whole wardrobe or
    // modify a guessed copy when a just-drawn gun's inventory row is late.
    let mut guns = Vec::new();
    for locker in a
        .children(inv, ch)?
        .into_iter()
        .filter(|p| p.hash == 0x7A2BBA25)
    {
        if guns.len() + locker.kids as usize > 512 {
            return Err(8);
        }
        guns.extend(a.children(inv, locker)?);
    }
    j.copies |= guns.iter().filter(|p| p.hash == j.key.0).count() > 1;
    let gun = if let Some(id) = exact {
        guns.iter()
            .find(|p| is_copy(p, j.key.0) && p.id == id)
            .copied()
            .ok_or(40u32)?
    } else {
        carried(&guns, j.key.0, j.hand)?
    };
    let roots = a.children(inv, gun)?;
    let body = body_for(
        &roots,
        j.fit,
        |ids| offered_body(j.base, ped, j.fit, ids),
        |q| a.children(inv, q),
    )?;
    let identity = (inv as u32, gun.id, body.id);
    if j.owner.is_some_and(|v| v != identity) {
        j.stop(19);
        return Ok(());
    }
    j.owner = Some(identity);
    let parts = a.children(inv, body)?;
    // For an unmarked, sole standard root require independent evidence of an
    // active child. Never fill an inactive body based on its hash alone.
    if !body.on && !parts.iter().any(|p| p.on) {
        return Err(12);
    }
    if !j.manual && !j.added && !j.wear && j.check.is_none() {
        j.fit = choose(j.key.0, &parts)?
    }
    let f = j.fit;
    // Do not replace a mount that itself holds attachments.
    if parts
        .iter()
        .any(|p| p.slot == f.slot && p.on && p.hash != f.part && p.kids != 0)
    {
        return Err(25);
    }
    let action = plan(f, &parts)?;
    if !matches!(action, Plan::Check(_)) {
        j.check = None
    }
    if j.expired() {
        return Err(27);
    }
    if a.current(ped) != f.gun || !j.authorized() {
        return Err(19);
    }
    if let Some(id) = j.script_hand
        && a.current_guid(ped) != Some(id)
    {
        return Err(40);
    }
    match action {
        Plan::Add => {
            if !j.added {
                // Stay on the same VISE fiber as the exact held item lookup.
                // Recheck actor and inventory before submitting. A queue receipt
                // never advances directly to equip; a fresh child must appear.
                if a.pair(0x6471F11FF69D8A77, &[]) != ped
                    || a.n(0x5C09919CEC2DCB5D, &ped) as u64 != inv
                {
                    j.stop(24);
                    return Ok(());
                }
                let occupied = parts.iter().any(|p| p.slot == f.slot);
                j.message(3);
                let b = book(ped, inv as u32, body.id, f, occupied);
                tracing::debug!(
                    code = b.code,
                    route = b.route,
                    first = b.first,
                    check = b.failed_check,
                    "Suppressor fitting"
                );
                match b.code {
                    0 => {
                        j.added = true;
                        j.time = Instant::now();
                        j.message(32)
                    }
                    1 if j.time.elapsed() < Duration::from_secs(2) => j.message(29),
                    1 => j.stop(29),
                    5 => j.stop(28),
                    -1 | -2 => j.stop(8),
                    -3 if b.route == 2 => j.stop(42),
                    -3 => j.stop(30),
                    -4 => j.stop(31),
                    _ => j.stop(4),
                }
            } else if j.time.elapsed() > Duration::from_secs(4) {
                j.stop(15)
            }
        }
        Plan::Wear(id) => {
            if !j.wear {
                a.equip(inv, id, f.slot);
                j.wear = true;
                j.time = Instant::now();
                j.message(10);
            } else if j.time.elapsed() > Duration::from_secs(2) {
                j.stop(11)
            }
        }
        Plan::Clear(id) => {
            if !j.clear {
                a.equip(inv, id, 0);
                j.clear = true;
                j.time = Instant::now();
                j.message(20);
            } else if j.time.elapsed() > Duration::from_secs(2) {
                j.stop(14)
            }
        }
        Plan::Check(id) => {
            if j.check != Some(id) {
                j.check = Some(id);
                j.time = Instant::now();
                j.message(16);
                if (j.wear || j.added || j.clear) && !j.copies {
                    a.n(
                        0xAB6883F352096D4D,
                        &[ped[0], ped[1], f.gun as u64, 1, 0, 0, 0, 0],
                    );
                }
            } else if j.time.elapsed() > Duration::from_millis(350) {
                let rec = a.record(inv, id)?;
                let part = rec.item()?;
                if rec.parent() == body.id && part.on && part.hash == f.part && part.slot == f.slot
                {
                    if j.wear || j.added || j.clear {
                        if j.copies {
                            // A hash-only redraw can pick a different gun. Use
                            // only this exact inventory item, never its siblings.
                            if j.hand.or(j.script_hand).is_some()
                                && safe_to_redraw(a, ped, f.gun)
                                && a.current(ped) == f.gun
                            {
                                let mut g = Buf::guid(gun.id);
                                a.n(
                                    0xC2A86DC7ED046A01,
                                    &[ped[0], ped[1], g.ptr(), 1, 0, 0, 0, 0],
                                );
                            }
                            j.stop(36);
                            return Ok(());
                        }
                        j.redraw = Some(ped);
                    }
                    j.stop(5)
                } else {
                    j.stop(11)
                }
            }
        }
    }
    Ok(())
}
// Kerosene weaponmods.cpp redraw. The two script-frame yields must happen
// outside ACTIVE. A new weapon choice or actor change always wins.
const UNARMED: u32 = 0x5595784F;
fn safe_to_redraw(a: &Api, ped: Id, gun: u32) -> bool {
    !STOPPING.load(Ordering::Acquire)
        && !crate::coop::is_active()
        && !TRANSITION.load(Ordering::Acquire)
        && !CANCEL.load(Ordering::Acquire)
        && !is_game_paused()
        && a.pair(0x6471F11FF69D8A77, &[]) == ped
        && a.checked(0x20D007B80AB8D37F, &[]) == Some(0)
        && a.checked(0xAD6886E212DF34E0, &[]) == Some(0)
        && a.checked(0xE2DA35F466854298, &[ped[0], ped[1], 1, 0, 0]) == Some(0)
        && a.checked(0x32F80E5ECB9E97D7, &ped) == Some(0)
        && a.checked(0x770BD74372134FD0, &[ped[0], ped[1], gun as u64, 0, 0]) == Some(1)
}

fn redraw(a: &Api, ped: Id, gun: u32) -> &'static str {
    if !safe_to_redraw(a, ped, gun) || a.current(ped) != gun {
        return "skipped";
    }
    a.n(
        0xAB6883F352096D4D,
        &[ped[0], ped[1], UNARMED as u64, 1, 0, 0, 0, 0],
    );
    (a.wait)(0);
    (a.wait)(0);
    if !safe_to_redraw(a, ped, gun) || a.current(ped) != UNARMED {
        return "cancelled";
    }
    a.n(
        0xAB6883F352096D4D,
        &[ped[0], ped[1], gun as u64, 1, 0, 0, 0, 0],
    );
    (a.wait)(0);
    if safe_to_redraw(a, ped, gun) && a.current(ped) == gun {
        "held"
    } else {
        "unconfirmed"
    }
}

extern "C" fn fiber() {
    let a = SDK.get().unwrap();
    let mut cache = None;
    loop {
        (a.wait)(150);
        if (enabled() == 0 && !MANUAL.load(Ordering::Acquire))
            || is_game_paused()
            || TRANSITION.load(Ordering::Acquire)
            || CANCEL.load(Ordering::Acquire)
            || STOPPING.load(Ordering::Acquire)
            || crate::coop::is_active()
        {
            cache = None;
            continue;
        }
        let mut refresh = None;
        if let Ok(mut lock) = ACTIVE.try_lock()
            && let Some(j) = lock.as_mut()
            && !j.done
            && j.age > 0
        {
            j.age = 0;
            if j.expired() {
                cache = None;
                j.stop(27);
                continue;
            }
            if let Err(n) = process(a, j, &mut cache) {
                cache = None;
                if j.time.elapsed() > Duration::from_secs(4)
                    || matches!(n, 7 | 12 | 13 | 24 | 25 | 27 | 38 | 39 | 41)
                {
                    j.stop(n)
                } else {
                    j.message(n)
                }
            }
            if let Some(ped) = j.redraw.take() {
                REDRAWING.store(true, Ordering::Release);
                refresh = Some((ped, j.fit));
            }
        }
        if let Some((ped, f)) = refresh {
            if redraw(a, ped, f.gun) != "held" {
                let _ = STATUS.compare_exchange(5, 36, Ordering::AcqRel, Ordering::Relaxed);
            }
            REDRAWING.store(false, Ordering::Release);
        }
    }
}
pub(crate) fn step(base: u64, r: &RvaTable) {
    let _ = PREVIEW.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_sub(1));
    let loading = crate::coop::is_active()
        || is_game_paused()
        || is_world_transition_or_loading_live(base, r);
    TRANSITION.store(loading, Ordering::Release);
    if loading || CANCEL.load(Ordering::Acquire) {
        if let Ok(mut seen) = HELD.try_lock() {
            *seen = None;
        }
        if let Ok(mut lock) = ACTIVE.try_lock() {
            if let Some(j) = lock.as_mut()
                && !j.done
            {
                j.stop(35);
            }
            *lock = None;
            CANCEL.store(false, Ordering::Release);
        }
        return;
    }
    if REDRAWING.load(Ordering::Acquire) {
        return;
    }
    let Some(ped) = read_local_ped(base, r) else {
        if let Ok(mut seen) = HELD.try_lock() {
            *seen = None;
        }
        if let Ok(mut lock) = ACTIVE.try_lock() {
            if let Some(j) = lock.as_mut()
                && !j.done
            {
                j.stop(24)
            }
            *lock = None;
        }
        return;
    };
    let cur = read_local_player_active_weapon_hash(base, r);
    let sel = read_ped_selected_weapon_hash(base, r, ped);
    let held = held_object_for_suppressor(base, r, ped).unwrap_or(0);
    let hands = get_active_weapon_mgr_and_cur(base, r)
        .map(|(mgr, _)| suppressor_hands(base, r, mgr))
        .unwrap_or_default();
    static GUNS: OnceLock<Vec<u32>> = OnceLock::new();
    let guns = GUNS.get_or_init(|| {
        let mut v: Vec<_> = TABLE.iter().map(|f| f.gun).collect();
        v.sort_unstable();
        v.dedup();
        v
    });
    let (hash, obj, _) = choose_hand(guns, cur, sel, held, &hands);
    let key = (hash, obj, ped);
    let Ok(mut lock) = ACTIVE.try_lock() else {
        return;
    };
    if REDRAWING.load(Ordering::Acquire) {
        return;
    }
    if let Ok(mut seen) = HELD.try_lock() {
        if seen.is_some_and(|(old, _)| old != key) {
            STATUS.store(0, Ordering::Release);
        }
        *seen = Some((key, Instant::now()));
    }
    if let Some(j) = lock.as_mut()
        && j.key != key
    {
        if !j.done && j.manual {
            j.stop(24);
        }
        *lock = None;
    }
    if lock.as_ref().is_some_and(|j| j.done) {
        return;
    }
    if lock.is_none() {
        if enabled() == 0 {
            return;
        }
        let Ok(f) = choose(hash, &[]) else {
            STATUS.store(
                if hash == 0 || hash == 0x5595784F {
                    1
                } else {
                    2
                },
                Ordering::Release,
            );
            return;
        };
        if obj == 0 {
            STATUS.store(1, Ordering::Release);
            return;
        }
        let mut j = Job::new(key, f);
        j.message(17);
        *lock = Some(j);
        return;
    }
    if !ensure_sdk() {
        lock.as_mut().unwrap().stop(9);
        return;
    }
    let j = lock.as_mut().unwrap();
    if j.expired() {
        j.stop(27);
        return;
    }
    if j.last.0 == 17 && j.time.elapsed() > Duration::from_secs(5) {
        j.stop(26);
        return;
    }
    if j.script_hand.is_none() {
        let hand = if cur == hash && obj != 0 {
            read_hand_id(base, r, ped)
        } else {
            None
        };
        if j.hand.is_some() && j.hand != hand {
            if hand.is_some() {
                j.stop(24);
            } else {
                j.age = 0;
                j.message(19);
            }
            return;
        }
        j.hand = hand;
    }
    j.base = base;
    j.age = 1;
}

fn held_object_for_suppressor(base: u64, rvas: &RvaTable, ped: u64) -> Option<u64> {
    if rvas.fn_get_ped_held_weapon_obj == 0 {
        return None;
    }
    let ph = get_entity_script_handle(base, rvas, ped)?;
    let get_held: extern "system" fn(*const trainer::ScriptHandle) -> u64 =
        unsafe { std::mem::transmute((base + rvas.fn_get_ped_held_weapon_obj) as usize) };
    let obj = get_held(&ph);
    (obj > 0x10000).then_some(obj)
}

// Match the same two hand slots used by the existing back-weapon visibility feature.
fn suppressor_hands(base: u64, r: &RvaTable, mgr: u64) -> Vec<(u32, u64)> {
    let mut out = Vec::with_capacity(2);
    if mgr <= 0x10000 || r.fn_resolve_slot_weapon_obj == 0 || r.fn_resolve_wep_from_slot == 0 {
        return out;
    }
    let Some(arr) =
        trainer::safe_read::<u64>((mgr + r.wep_mgr_array) as usize).filter(|p| *p > 0x10000)
    else {
        return out;
    };
    let cnt = trainer::safe_read::<u16>((mgr + r.wep_mgr_count) as usize)
        .unwrap_or(0)
        .min(64);
    let resolve: extern "system" fn(u64, u64) -> u64 =
        unsafe { std::mem::transmute((base + r.fn_resolve_slot_weapon_obj) as usize) };
    let weapon: extern "system" fn(u64) -> u64 =
        unsafe { std::mem::transmute((base + r.fn_resolve_wep_from_slot) as usize) };
    for ap in 0..=1u64 {
        if let Some(i) =
            trainer::safe_read::<u8>((mgr + r.wep_mgr_active_slot + 0x88 + ap) as usize)
            && u16::from(i) < cnt
            && let Some(slot) = trainer::safe_read::<u64>((arr + u64::from(i) * 8) as usize)
                .filter(|p| *p > 0x10000)
            && let Some(owner) = trainer::safe_read::<u64>(slot as usize).filter(|p| *p > 0x10000)
        {
            let obj = resolve(slot + 0x80, owner);
            if obj <= 0x10000 {
                continue;
            }
            let w = weapon(slot);
            let hash = if w > 0x10000 {
                trainer::safe_read::<u64>((w + r.wep_item_info_off) as usize)
                    .filter(|p| *p > 0x10000)
                    .and_then(|p| trainer::safe_read::<u32>((p + r.item_info_hash) as usize))
                    .unwrap_or(0)
            } else {
                0
            };
            if !out.contains(&(hash, obj)) {
                out.push((hash, obj));
            }
        }
    }
    out
}
fn choose_hand(
    guns: &[u32],
    cur: u32,
    sel: u32,
    direct: u64,
    hands: &[(u32, u64)],
) -> (u32, u64, &'static str) {
    let hash = [cur, sel]
        .into_iter()
        .find(|h| *h != 0 && guns.contains(h))
        .unwrap_or(0);
    let mut matching = hands
        .iter()
        .copied()
        .filter(|&(h, o)| h != 0 && h == hash && o > 0x10000);
    if let Some((h, o)) = matching.next() {
        if matching.any(|(_, other)| other != o) {
            return (h, 0, "ambiguous");
        }
        return (h, o, "slot");
    }
    if direct > 0x10000 {
        if let Some(&(h, o)) = hands
            .iter()
            .find(|&&(h, o)| o == direct && guns.contains(&h))
        {
            return (h, o, "held-slot");
        }
        if hash != 0 {
            return (hash, direct, "held");
        }
    }
    if let [(h, o)] = hands
        && *o > 0x10000
    {
        if *h != 0 && guns.contains(h) {
            return (*h, *o, "single-hand");
        }
        if *h == 0 && hash != 0 {
            return (hash, *o, "selected-hand");
        }
    }
    (
        if hash != 0 {
            hash
        } else if sel != 0 {
            sel
        } else {
            cur
        },
        0,
        "unresolved",
    )
}
#[test]
fn auto_suppressor_hand_selection() {
    assert_eq!(
        choose_hand(&[1], 0, 1, 0, &[(1, 90000)]),
        (1, 90000, "slot")
    );
    assert_eq!(
        choose_hand(&[1], 0, 0, 0, &[(1, 90000)]),
        (1, 90000, "single-hand")
    );
    assert_eq!(choose_hand(&[1], 0, 1, 90000, &[]), (1, 90000, "held"));
    assert_eq!(choose_hand(&[1], 1, 1, 0, &[(2, 90000)]).1, 0);
    assert_eq!(choose_hand(&[1], 1, 1, 0, &[]).1, 0);
    assert_eq!(
        choose_hand(&[1], 1, 1, 90000, &[(1, 90000), (1, 90100)]).1,
        0
    );
    assert_eq!(
        choose_hand(&[1], 1, 1, 0, &[(1, 90000), (1, 90000)]).1,
        90000
    );
}
#[cfg(test)]
#[path = "fit_tests.rs"]
mod fit_tests;

#[cfg(test)]
mod menyoo_fit_guards {
    use super::*;

    #[test]
    fn body_selection_uses_fitted_standard() {
        let f = choose(0x62315124, &[]).unwrap();
        let body = Item {
            id: [1, 1],
            hash: f.body,
            slot: f.root,
            on: true,
            kids: 0,
        };
        let variant = Item {
            id: [2, 2],
            hash: 0x79E5735B,
            ..body
        };
        let inactive = Item {
            on: false,
            kids: 2,
            ..body
        };
        assert_eq!(select_body(&[variant, body], f).unwrap().id, body.id);
        assert_eq!(select_body(&[body, variant], f).unwrap().id, body.id);
        assert_eq!(select_body(&[variant, inactive], f).unwrap_err(), 12);
        assert_eq!(
            select_body(
                &[
                    inactive,
                    Item {
                        id: [3, 3],
                        ..inactive
                    }
                ],
                f
            )
            .unwrap_err(),
            7
        );
        assert_eq!(
            select_body(&[body, Item { id: [3, 3], ..body }], f).unwrap_err(),
            7
        );
        assert_eq!(
            select_body(
                &[Item {
                    kids: 0,
                    ..inactive
                }],
                f
            )
            .unwrap_err(),
            12
        );
        assert_eq!(select_body(&[body], f).unwrap().id, body.id);
    }

    #[test]
    fn booking_deadline() {
        let f = choose(0x62315124, &[]).unwrap();
        let mut j = Job::new((f.gun, 1234, 5678), f);
        j.time -= Duration::from_secs(1);
        assert!(!j.expired());
        j.start -= Duration::from_secs(13);
        assert!(j.expired());
    }
}
