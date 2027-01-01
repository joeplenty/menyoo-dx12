//! The main tick samples the wheel and services single-item carry requests.
//! Inventory natives run on the VISE fiber. Temporary loadouts never use
//! the permanent locker transaction path.
use super::super::*;
use super::{Api, Id, Item};
#[path = "catalog.rs"]
mod catalog;
#[path = "choice.rs"]
mod choice;
#[path = "fill.rs"]
mod fill;
#[path = "grant.rs"]
mod grant;
#[path = "refit.rs"]
mod refit;
#[cfg(test)]
pub(super) fn mock_part_issue(owner: Id, slot: u32, part: u32, occupied: bool) -> i32 {
    grant::PARTS.with_borrow_mut(|v| v.push((owner, slot, part, occupied)));
    grant::REPLY.get()
}
#[path = "models.rs"]
mod models;
#[path = "stock.rs"]
mod stock;
#[path = "variant_fit.rs"]
mod variant_fit;
#[path = "variants.rs"]
mod variants;
#[path = "wire.rs"]
mod wire;
use crate::wheel_items as items;
use choice::Cursor;
#[path = "gear.rs"]
mod gear;

const SAVED: u32 = 0x7A78C04D;
const LOCKER: u32 = 0x7A2BBA25;
const LB: u16 = 0x100;
const LEFT: u16 = 4;
const RIGHT: u16 = 8;
const CIRCLE: u16 = 0x2000;
const DPAD: u16 = LEFT | RIGHT;
const QUICK: u32 = 0x2c790e9c;
const UI_PAUSE: u32 = 0x01c46ad2;
const SHOP: u32 = 0x4ce02008;

static ON: AtomicBool = AtomicBool::new(false);
static HOST_BASE: AtomicU64 = AtomicU64::new(0);
static EPOCH: AtomicU64 = AtomicU64::new(0);
// Keep getting main-thread snapshots for deferred mission draws without
// telling the vehicle controller or the workbench that L1 is still held.
static OBSERVING: AtomicBool = AtomicBool::new(false);
static POLL: AtomicBool = AtomicBool::new(false);
static BUSY: AtomicBool = AtomicBool::new(false);
static STATE: Mutex<&'static str> = Mutex::new("L1 + D-pad");
static VIEW: Mutex<Option<Hud>> = Mutex::new(None);
static VISIBLE_UNTIL: AtomicU64 = AtomicU64::new(0);
static FRAME: Mutex<Option<Frame>> = Mutex::new(None);
static FIBER_MS: AtomicU64 = AtomicU64::new(0);
static LAST_MAIN: AtomicU64 = AtomicU64::new(0);
static CAN_ADD: AtomicBool = AtomicBool::new(false);
static RAW_UNTIL: AtomicU64 = AtomicU64::new(0);
const PRESS: u64 = 0x6A8DA5B50C5DE432;
const OPEN_WHEEL: u64 = joaat_lower_const(b"INPUT_OPEN_WHEEL_MENU") as u64;
const PREVIEW: &str = "L1 Locker · Preview";
fn fiber_live() -> bool {
    let last = FIBER_MS.load(Ordering::Acquire);
    last != 0 && hook_monotonic_ms().saturating_sub(last) < 1250
}
fn log(msg: std::fmt::Arguments<'_>) {
    tracing::debug!(target: "wheel_locker", "{msg}");
}
// Sony input is captured before the proxy masks the hat. Keep the stick,
// L1, up and menu bindings intact. Only consume Down for the explicit
// empty-slot option. Expire even if VISE stops.
pub(crate) fn consumes_raw_horizontal(mask: u32) -> bool {
    enabled()
        && mask & 0x400 != 0
        && (matches!(mask & 0x3c0, 0x100 | 0x200)
            || (mask & 0x3c0 == 0x80 && CAN_ADD.load(Ordering::Acquire)))
        && mask & (0x800 | 8 | 1) == 0
        && RAW_UNTIL.load(Ordering::Acquire) > hook_monotonic_ms()
        && allowed()
}

static CLASSES: Mutex<Vec<(u32, u8)>> = Mutex::new(Vec::new());
static REFRESH_AT: AtomicU64 = AtomicU64::new(0);
fn classes_due(now: u64) -> bool {
    now >= REFRESH_AT.load(Ordering::Relaxed) && !engaged()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Hud {
    pub(crate) title: String,
    pub(crate) detail: String,
    pub(crate) hint: String,
    pub(crate) tone: u8,
    pub(crate) candidate: Option<u32>,
    pub(crate) variant: Option<&'static str>,
}
pub(crate) fn set_enabled(on: bool) {
    if ON.swap(on, Ordering::AcqRel) != on {
        EPOCH.fetch_add(1, Ordering::AcqRel);
        RAW_UNTIL.store(0, Ordering::Release);
        if let Ok(mut f) = FRAME.try_lock() {
            *f = None;
        }
        VISIBLE_UNTIL.store(0, Ordering::Release);
        if let Ok(mut s) = STATE.try_lock() {
            *s = "L1 + D-pad"
        }
    }
}
// Called after scriptUnregister. Never clear a pending transaction just
// because the user temporarily paused cheats or closed the overlay.
pub(super) fn reset_after_unload() {
    EPOCH.fetch_add(1, Ordering::AcqRel);
    for flag in [&POLL, &BUSY, &OBSERVING, &CAN_ADD] {
        flag.store(false, Ordering::Release);
    }
    for time in [
        &RAW_UNTIL,
        &FIBER_MS,
        &VISIBLE_UNTIL,
        &HOST_BASE,
        &REFRESH_AT,
    ] {
        time.store(0, Ordering::Release);
    }
    *FRAME.lock().unwrap_or_else(|e| e.into_inner()) = None;
    *VIEW.lock().unwrap_or_else(|e| e.into_inner()) = None;
}
pub(crate) fn status() -> String {
    if !enabled() {
        return "Off".into();
    }
    if !crate::config::controller_support_enabled() || crate::config::disable_pad_shortcuts() {
        return "Controller shortcuts off".into();
    }
    if super::SDK.get().is_none() || !fiber_live() {
        return "Waiting for VISE".into();
    }
    STATE.try_lock().map(|s| s.to_string()).unwrap_or_default()
}
pub(crate) fn hud_visible() -> bool {
    enabled() && VISIBLE_UNTIL.load(Ordering::Acquire) > hook_monotonic_ms()
}
pub(crate) fn hud() -> Option<Hud> {
    if !hud_visible() {
        return None;
    }
    VIEW.try_lock().ok()?.clone()
}
fn display(title: &'static str, detail: String, hint: &str, tone: u8, ms: u64) {
    if let Ok(mut s) = STATE.try_lock() {
        *s = title
    }
    if let Ok(mut view) = VIEW.try_lock() {
        *view = Some(Hud {
            title: title.into(),
            detail,
            hint: hint.into(),
            tone,
            candidate: None,
            variant: None,
        });
        VISIBLE_UNTIL.store(hook_monotonic_ms().saturating_add(ms), Ordering::Release);
    }
}
pub(super) fn enabled() -> bool {
    ON.load(Ordering::Acquire)
}
pub(super) fn engaged() -> bool {
    BUSY.load(Ordering::Acquire)
}
pub(crate) fn needs_main(tick: u64) -> bool {
    enabled()
        && (POLL.load(Ordering::Acquire)
            || engaged()
            || sony_pad().is_some_and(|b| b & LB != 0)
            || BRIDGE.pad_buttons.load(Ordering::Relaxed) & 0x400 != 0
            || OBSERVING.load(Ordering::Acquire)
            || tick % 30 == 0 && !fiber_live())
}
fn allowed() -> bool {
    enabled()
        && !WHEEL_STOPPING.load(Ordering::Acquire)
        && !crate::coop::is_active()
        && crate::WAS_FOCUSED.load(Ordering::Acquire)
        && !crate::PENDING_FOCUS_RESET.load(Ordering::Acquire)
        && !BRIDGE.menu_open.load(Ordering::Acquire)
        && crate::config::controller_support_enabled()
        && !crate::config::disable_pad_shortcuts()
        && !MANUAL_TRANS_PAD_SHIFT_MODE.load(Ordering::Acquire)
        && !is_game_paused()
}
#[cfg(test)]
pub(crate) fn using_wheel() -> bool {
    enabled()
        && (POLL.load(Ordering::Acquire)
            || engaged()
            || sony_pad().is_some_and(|b| b & LB != 0)
            || BRIDGE.pad_buttons.load(Ordering::Acquire) & 0x400 != 0)
}
fn ptr(v: u64) -> Option<u64> {
    (0x10000..0x0000_7fff_ffff_0000).contains(&v).then_some(v)
}
fn read<T: Copy>(p: u64, off: u64) -> Option<T> {
    trainer::safe_read(ptr(p)?.checked_add(off)? as usize)
}
fn address(p: u64, off: u64) -> Option<u64> {
    ptr(read(p, off)?)
}

// LMB 1.0.2.1 HUD layout and component flags. No writes or calls through UI
// pointers. Unknown layouts disable selection instead of guessing from L1.
fn visible(base: u64, table: u64, n: usize, key: u32) -> Option<bool> {
    if !(1..=4096).contains(&n) {
        return None;
    }
    let mut first = 0;
    let mut end = n;
    while first < end {
        let i = first + (end - first) / 2;
        let off = (i * 16) as u64;
        let id = read::<u32>(table, off)?;
        if id < key {
            first = i + 1;
            continue;
        }
        if id > key {
            end = i;
            continue;
        }
        let node = address(table, off + 8)?;
        let vt = address(node, 0)?;
        if read::<u64>(vt, 40)? != base.checked_add(0x04df8430)? {
            return None;
        }
        let flags = read::<u32>(node, 52)?;
        return Some(read::<u16>(node, 56)? == 0 && read::<u8>(node, 58)? == 2 && flags & 3 != 1);
    }
    Some(false)
}
fn quick_open(base: u64) -> Option<bool> {
    let mgr = address(base, 0x0999abd8)?;
    let table = address(mgr, 32)?;
    let count = read::<u16>(mgr, 40)? as usize;
    if visible(base, table, count, UI_PAUSE) == Some(true)
        || visible(base, table, count, SHOP) == Some(true)
    {
        return None;
    }
    visible(base, table, count, QUICK)
}

#[derive(Clone, Copy)]
struct Frame {
    at: Instant,
    open: bool,
    ped: u64,
    selected: u32,
}
// Vehicle carry flags may currently be patched by the drive-by option.
fn sample(base: u64, r: &RvaTable) -> Option<Frame> {
    if !allowed()
        || !r.loaded
        || r.g_is_game_paused != 0x07446278
        || r.fn_get_item_info != 0x81790
        || r.item_info_hash != 0x20
        || r.item_info_wep_ptr != 0x28
        || r.wep_data_type_off != 0x30
        || is_world_transition_or_loading_live(base, r)
    {
        return None;
    }
    for pos in [0x09848c01, 0x0abbe2e0, 0x0abbe2e1] {
        if read::<u8>(base, pos)? != 0 {
            return None;
        }
    }
    let ped = read_local_ped(base, r).and_then(ptr)?;
    let open = quick_open(base).or_else(|| {
        static LAST_HUD_ERROR: AtomicU64 = AtomicU64::new(0);
        let now = hook_monotonic_ms();
        if now.saturating_sub(LAST_HUD_ERROR.load(Ordering::Relaxed)) > 1500 {
            LAST_HUD_ERROR.store(now, Ordering::Relaxed);
            log(format_args!(
                "quick-select unavailable or shop/pause visible"
            ));
        }
        None
    })?;
    if classes_due(hook_monotonic_ms()) {
        let get = wheel_carry::resolve_wheel_item_info_fn(base, r)?;
        let mut rows = Vec::with_capacity(models::HASHES.len());
        for &hash in models::HASHES {
            let def = get(hash);
            if read::<u32>(def, r.item_info_hash) != Some(hash) {
                rows.push((hash, 0));
                continue;
            }
            let ty = address(def, r.item_info_wep_ptr).and_then(resolve_inner_weapon_info_ptr);
            let ty = match ty {
                Some(inner) => match read::<u32>(inner, r.wep_data_type_off) {
                    Some(value) => Some(wheel_carry::wheel_carry_type(
                        inner.checked_add(r.wep_data_type_off)?,
                        value,
                    )?),
                    None => None,
                },
                None => None,
            };
            if let Some((class, _)) = ty.and_then(|t| models::weapon(hash, t)) {
                rows.push((hash, class))
            } else {
                rows.push((hash, 0));
            }
        }
        let known = rows.iter().filter(|r| r.1 != 0).count();
        if known == 0 {
            return None;
        }
        let mut classes = CLASSES.try_lock().ok()?;
        if *classes != rows {
            log(format_args!("classes={known}"));
        }
        // Retry a partial live table. Never change it during a transaction.
        REFRESH_AT.store(
            if known == models::HASHES.len() {
                u64::MAX
            } else {
                hook_monotonic_ms().saturating_add(2500)
            },
            Ordering::Relaxed,
        );
        *classes = rows;
    }
    Some(Frame {
        ped,
        open,
        at: Instant::now(),
        selected: read_ped_selected_weapon_hash(base, r, ped),
    })
}
pub(crate) fn primary(base: u64, r: &RvaTable, blocked: bool) {
    let ok = !blocked && allowed();
    let ready = ok && super::ensure_sdk();
    let frame = if ready { sample(base, r) } else { None };
    if frame.is_some() {
        HOST_BASE.store(base, Ordering::Release);
    }
    let now = hook_monotonic_ms();
    let live = fiber_live();
    let pad = sony_pad()
        .map(|b| b & LB != 0)
        .unwrap_or_else(|| BRIDGE.pad_buttons.load(Ordering::Relaxed) & 0x400 != 0);
    gear::dispatch(base, r, frame, live, pad);
    if pad && now.saturating_sub(LAST_MAIN.load(Ordering::Relaxed)) > 1500 {
        LAST_MAIN.store(now, Ordering::Relaxed);
        log(format_args!(
            "main allowed={ok} sdk={ready} fiber={live} quick={:?} camera_or_menu={blocked} paused={} driveby_patch={} focus={}",
            frame.map(|f| f.open),
            is_game_paused(),
            ALL_WEAPONS_DRIVEBY_WAS_ACTIVE.load(Ordering::Relaxed),
            crate::WAS_FOCUSED.load(Ordering::Relaxed)
        ));
        if ok && (!ready || !live) {
            display(
                "Waiting for VISE",
                "Check the VISE loader and script support".into(),
                "",
                3,
                1650,
            );
        }
    }
    if let Ok(mut s) = FRAME.try_lock() {
        *s = frame;
    }
}

#[derive(Default)]
#[repr(C)]
struct Pad {
    buttons: u16,
    lt: u8,
    rt: u8,
    axes: [i16; 4],
}
const _: () = assert!(size_of::<Pad>() == 12);
struct PadApi {
    get: extern "C" fn(*mut Pad) -> i32,
    hold: Option<extern "C" fn(usize, *const u8, u32) -> i32>,
}
impl PadApi {
    fn load() -> Option<Self> {
        use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
        unsafe {
            let module = GetModuleHandleW(windows_sys::core::w!("ViceHook.dll"));
            if module.is_null() {
                return None;
            }
            let get = std::mem::transmute(GetProcAddress(module, c"getPadState".as_ptr().cast())?);
            let hold = GetProcAddress(module, c"holdGamePad".as_ptr().cast())
                .map(|p| std::mem::transmute(p));
            Some(Self { get, hold })
        }
    }
}
static PAD: OnceLock<Option<PadApi>> = OnceLock::new();
fn native_pad() -> Option<Pad> {
    let api = PAD.get_or_init(PadApi::load).as_ref()?;
    let mut pad = Pad::default();
    ((api.get)(&mut pad) != 0).then_some(pad)
}
fn bridge_mask(mask: u32) -> u16 {
    let mut result = 0;
    for (b, x) in [
        (0x40, 1),
        (0x80, 2),
        (0x400, LB),
        (0x100, LEFT),
        (0x200, RIGHT),
        (8, CIRCLE),
        (1, 0x10),
        (0x800, 0x200),
    ] {
        if mask & b != 0 {
            result |= x
        }
    }
    result
}
fn sony_pad() -> Option<u16> {
    let last = crate::RAW_HID_PAD_LAST_MS.load(Ordering::Acquire);
    if last != 0
        && crate::monotonic_ms().saturating_sub(last) <= crate::RAW_HID_STALE_MS
        && crate::RAW_HID_PAD_KIND.load(Ordering::Relaxed) == crate::PAD_KIND_PLAYSTATION
    {
        return Some(bridge_mask(crate::RAW_HID_PAD_MASK.load(Ordering::Acquire)));
    }
    None
}
fn bridge_pad() -> Option<u16> {
    BRIDGE
        .pad_connected
        .load(Ordering::Acquire)
        .then(|| bridge_mask(BRIDGE.pad_buttons.load(Ordering::Acquire)))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Owner {
    ped: Id,
    inv: u32,
    locker: Id,
    actor: u64,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Gun {
    id: Id,
    hash: u32,
    class: u8,
    name: &'static str,
    worn: bool,
}
type ResultW<T> = Result<T, &'static str>;
const INVALID: &str = "Check the locker";
const CHANGED: &str = "Weapon state changed";
const UNREAD: &str = "Cannot read attachments";
const MISMATCH: &str = "Attachments changed";
const STOP: &str = "Swap canceled";
const VERIFY: &str = "Swap unconfirmed";
const SUCCESS: &str = "Weapons swapped";
const RESTORED: &str = "Previous weapon restored";
pub(super) fn temporary(inv: u32) -> bool {
    (0xc0000006..=0xc0000008).contains(&inv)
}
// Only persistent inventories may be passed to locker/transfer natives.
fn legal(inv: u32) -> bool {
    !matches!(inv, 0 | u32::MAX) && !temporary(inv)
}
fn valid_id(id: Id) -> bool {
    id != [0, 0] && id != [u64::MAX; 2]
}

fn build_list(
    rows: &[Item],
    classes: &[(u32, u8)],
    mut carrying: impl FnMut(u32) -> Option<bool>,
) -> Vec<Gun> {
    let mut candidates = Vec::new();
    for &(hash, class) in classes {
        if !(1..=2).contains(&class) {
            continue;
        }
        let Some(name) = models::name(hash) else {
            continue;
        };
        let mut matching = rows.iter().filter(|p| p.hash == hash);
        let Some(p) = matching.next() else { continue };
        // The carry native identifies models, not copies. A second record in
        // any slot makes its reply ambiguous. Never guess which one to put away.
        if matching.next().is_some() || p.slot != SAVED || !valid_id(p.id) {
            continue;
        }
        let Some(worn) = carrying(hash) else { continue };
        candidates.push(Gun {
            id: p.id,
            hash,
            class,
            name,
            worn,
        });
    }
    candidates
}

trait Game {
    fn context(&self) -> Option<(Id, u32)>;
    fn held(&self) -> Option<(u32, Id)>;
    fn list(&self, actor: u64) -> ResultW<(Owner, Vec<Gun>)>;
    fn arriving(&self, actor: u64, _to: Gun) -> ResultW<(Owner, Vec<Gun>)> {
        self.list(actor)
    }
    fn carried(&self, g: Gun) -> Option<bool>;
    fn occupancy(&self) -> ResultW<Vec<(u32, u8)>>;
    fn confirm_room(&self, owner: Owner, occupied: &[(u32, u8)], class: u8) -> ResultW<()>;
    fn parts(&self, owner: Owner, g: Gun) -> Option<wire::Parts>;
    fn request(&self, owner: Owner, g: Gun, take: bool);
    fn draw(&self, owner: Owner, g: Gun);
}
struct Live<'a> {
    api: &'a Api,
    ped: Id,
}
impl Live<'_> {
    fn current_context(&self) -> ResultW<(Id, u32)> {
        let a = self.api;
        let ped = self.ped;
        if !allowed() {
            return Err("Check menu and input");
        }
        if !valid_id(ped) || a.pair(0x6471F11FF69D8A77, &[]) != ped {
            return Err("Switching characters");
        }
        if a.checked(0x20D007B80AB8D37F, &[])
            .ok_or("Cannot read screen state")?
            != 0
            || a.checked(0xAD6886E212DF34E0, &[])
                .ok_or("Cannot read screen state")?
                != 0
        {
            return Err("Screen transition");
        }
        if a.checked(0x18AFB44582A4E077, &ped)
            .ok_or("Cannot find character")?
            != 0
        {
            return Err("Character control unavailable");
        }
        // Firing does not change inventory ownership. A mission may keep
        // this flag high even after the weapon wheel has opened.
        let inv = a
            .checked(0x5C09919CEC2DCB5D, &ped)
            .ok_or("Cannot read inventory")?;
        if matches!(inv, 0 | u32::MAX) {
            return Err("Inventory loading");
        }
        Ok((ped, inv))
    }
    fn records(&self, actor: u64) -> ResultW<(Owner, Vec<Item>)> {
        let (ped, inv) = self.current_context()?;
        // Temporary characters need not have a wardrobe or a personal locker.
        // Represent that directly so no persistent mutation can be scheduled.
        if temporary(inv) {
            return Ok((
                Owner {
                    ped,
                    inv,
                    actor,
                    locker: [0; 2],
                },
                Vec::new(),
            ));
        }
        let a = self.api;
        let ch = a.character(inv.into(), ped).map_err(|_| INVALID)?;
        let stuff = a.children(inv.into(), ch).map_err(|_| INVALID)?;
        let mut lockers = stuff.into_iter().filter(|p| p.hash == LOCKER);
        let l = lockers.next().ok_or(INVALID)?;
        if lockers.next().is_some() || !valid_id(l.id) || l.kids > 256 {
            return Err(INVALID);
        }
        let rows = a.children(inv.into(), l).map_err(|_| INVALID)?;
        Ok((
            Owner {
                ped,
                inv,
                actor,
                locker: l.id,
            },
            rows,
        ))
    }
    fn scan(
        &self,
        actor: u64,
        shelf: Option<&mut catalog::Shelf>,
        arriving: Option<Gun>,
    ) -> ResultW<(Owner, Vec<Gun>)> {
        let (owner, rows) = self.records(actor)?;
        let (ped, inv, a) = (owner.ped, owner.inv, self.api);
        let table = CLASSES
            .try_lock()
            .map_err(|_| "Loading weapon types")?
            .clone();
        if table.is_empty() {
            return Err("Loading weapon types");
        }
        let browsing = shelf.is_some();
        let mut guns = build_list(&rows, &table, |hash| wire::carried(a, ped, hash));
        if temporary(inv) {
            if let Some(s) = shelf {
                catalog::longs(self, inv, &[], &table, &mut guns, Some(s), None);
                s.on_person(|hash| wire::carried(a, ped, hash), &mut guns);
            } else {
                for &(hash, class) in &table {
                    if matches!(class, 1 | 2)
                        && let Some(name) = models::name(hash)
                        && wire::carried(a, ped, hash) == Some(true)
                    {
                        guns.push(Gun {
                            id: [0; 2],
                            hash,
                            class,
                            name,
                            worn: true,
                        });
                    }
                }
            }
        } else {
            catalog::longs(self, inv, &rows, &table, &mut guns, shelf, arriving);
        }
        gear::append(&rows, &mut guns, |hash| wire::carried(a, ped, hash));
        gear::observe(owner, &guns);
        if browsing {
            gear::offer_blunts(&rows, &mut guns, |hash| wire::carried(a, ped, hash));
            log(format_args!(
                "inventory={inv:08X} temporary={} driveby_patch={}",
                temporary(inv),
                ALL_WEAPONS_DRIVEBY_WAS_ACTIVE.load(Ordering::Acquire)
            ));
        }
        let permanent = rows.iter().filter(|p| p.slot == SAVED).count();
        let unique = rows
            .iter()
            .filter(|p| p.slot == SAVED && rows.iter().filter(|r| r.hash == p.hash).count() == 1)
            .count();
        log(format_args!(
            "locker records={} permanent={permanent} unique={unique} eligible={}",
            rows.len(),
            guns.len()
        ));
        Ok((owner, guns))
    }
}
impl Game for Live<'_> {
    fn context(&self) -> Option<(Id, u32)> {
        self.current_context().ok()
    }
    fn list(&self, actor: u64) -> ResultW<(Owner, Vec<Gun>)> {
        self.scan(actor, None, None)
    }
    fn arriving(&self, actor: u64, to: Gun) -> ResultW<(Owner, Vec<Gun>)> {
        self.scan(actor, None, Some(to))
    }
    fn held(&self) -> Option<(u32, Id)> {
        let hash = self.api.current(self.ped);
        let id = self.api.current_guid(self.ped)?;
        Some((hash, id))
    }
    fn confirm_room(&self, owner: Owner, occupied: &[(u32, u8)], class: u8) -> ResultW<()> {
        if !occupied.iter().any(|v| v.1 == class) {
            return Ok(());
        }
        let locker = self
            .api
            .record(owner.inv.into(), owner.locker)
            .and_then(|v| v.item())
            .map_err(|_| INVALID)?;
        if locker.hash != LOCKER || locker.kids > 256 {
            return Err(INVALID);
        }
        let rows = self
            .api
            .children(owner.inv.into(), locker)
            .map_err(|_| INVALID)?;
        for &(h, k) in occupied {
            if k != class {
                continue;
            }
            // The model-based carry native does not distinguish twins.
            // Trunk records never occupy a position on the body.
            if rows
                .iter()
                .filter(|r| r.hash == h && r.slot != 0xB0D77466)
                .count()
                != 1
            {
                return Err("Cannot count carried copies of this weapon");
            }
        }
        Ok(())
    }
    fn occupancy(&self) -> ResultW<Vec<(u32, u8)>> {
        let classes = CLASSES
            .try_lock()
            .map_err(|_| "Reading carried weapons")?
            .clone();
        // Excluded loaners, ambiguous copies and trunk records are never
        // candidates but a carried model still occupies a real body position.
        if classes.is_empty() || (!cfg!(test) && classes.len() != models::HASHES.len()) {
            return Err("Unknown weapon type");
        }
        let mut counts = Vec::with_capacity(4);
        for (hash, class) in classes {
            if wire::carried(self.api, self.ped, hash).ok_or("Cannot verify carried weapon")? {
                if !matches!(class, 1 | 2) {
                    return Err("Carried weapon type unknown");
                }
                counts.push((hash, class));
            }
        }
        counts.sort_unstable();
        if counts.windows(2).any(|p| p[0].0 == p[1].0) {
            return Err(CHANGED);
        }
        Ok(counts)
    }
    fn carried(&self, g: Gun) -> Option<bool> {
        wire::carried(self.api, self.ped, g.hash)
    }
    fn parts(&self, o: Owner, g: Gun) -> Option<wire::Parts> {
        wire::parts(self.api, o.inv, o.locker, g.id, g.hash)
    }
    fn request(&self, o: Owner, g: Gun, take: bool) {
        wire::request(self.api, o.ped, o.inv, g.id, take)
    }
    fn draw(&self, o: Owner, g: Gun) {
        wire::draw(self.api, o.ped, g.id)
    }
}

#[derive(Debug)]
struct Browse {
    owner: Owner,
    guns: Vec<Gun>,
    shelf: catalog::Shelf,
    index: [Option<usize>; 5],
}
impl Browse {
    fn options(&self, class: u8) -> impl Iterator<Item = &Gun> {
        let full = matches!(class, 1 | 2) && self.shelf.active;
        self.guns
            .iter()
            .filter(move |g| !full && g.class == class && (class >= items::MELEE || !g.worn))
            .chain(
                self.shelf
                    .entries(class)
                    .iter()
                    .filter(move |_| full)
                    .map(|card| &card.gun),
            )
    }
    fn card(&self, class: u8) -> Option<&catalog::Card> {
        if !matches!(class, 1 | 2) || !self.shelf.active {
            return None;
        }
        self.shelf
            .entries(class)
            .get(self.index[class as usize - 1].unwrap_or(0))
    }
    fn cycle(&mut self, dir: i32) {
        for class in [1, 2] {
            self.turn(class, dir);
        }
    }
    fn turn(&mut self, class: u8, dir: i32) {
        if !(1..=5).contains(&class) {
            return;
        }
        let total = self.options(class).count();
        if total == 0 {
            return;
        }
        let pos = &mut self.index[class as usize - 1];
        *pos = Some(match *pos {
            None if dir < 0 => total - 1,
            None => 0,
            Some(i) => (i as i32 + dir).rem_euclid(total as i32) as usize,
        });
    }
    fn target(&self, class: u8) -> Option<Gun> {
        let i = *self.index.get(class.checked_sub(1)? as usize)?;
        self.options(class).nth(i?).copied()
    }
    fn describe(&self) -> String {
        let mut labels = Vec::new();
        for (class, label) in [(1, "Sidearm"), (2, "Long gun")] {
            if let Some(g) = self.target(class) {
                labels.push(format!("{label}  {}", g.name))
            }
        }
        labels.join("     /     ")
    }
    fn empty_reason(&self) -> &'static str {
        if !self.guns.iter().any(|g| g.class <= 2) {
            "No verified weapons in your locker"
        } else if self.guns.iter().all(|g| g.class > 2 || g.worn) {
            "No spare weapons in your locker"
        } else {
            "No stored weapons in this category"
        }
    }
    fn identify(&self, held: (u32, Id)) -> Option<(Gun, Gun)> {
        let from = self
            .guns
            .iter()
            .find(|g| g.worn && (g.hash, g.id) == held)
            .copied()?;
        Some((from, self.target(from.class)?))
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Storing,
    Fetching,
    Drawing,
    Restoring,
}
struct Swap {
    owner: Owner,
    from: Gun,
    to: Gun,
    before: [wire::Parts; 2],
    phase: Phase,
    since: u64,
    stable: Option<u64>,
    other_carried: Vec<(u32, u8, Id)>,
    other_slots: Vec<(u32, u8)>,
    copies: Vec<Id>,
    stored_copies: Vec<Id>,
    restore_only: bool,
}
#[derive(Debug, PartialEq, Eq)]
enum Outcome {
    Wait,
    Done(usize, usize),
    Restored,
}
impl Swap {
    // Storing is already in flight. Do not cancel the observer or queue
    // another transfer until the game confirms the original has been stored.
    fn interrupt_store(&mut self) {
        if self.phase == Phase::Storing {
            self.restore_only = true;
        }
    }

    fn retained(rows: &[Gun], from: Gun, to: Gun) -> Vec<(u32, u8, Id)> {
        let mut ids: Vec<_> = rows
            .iter()
            .filter(|x| x.worn && x.hash != from.hash && x.hash != to.hash)
            .map(|x| (x.hash, x.class, x.id))
            .collect();
        ids.sort_unstable();
        ids
    }

    // The selectable list omits loaners and ambiguous copies. Use the
    // complete carry snapshot for capacity and the list for exact IDs.
    fn slots(
        g: &impl Game,
        owner: Owner,
        rows: &[Gun],
        from: Gun,
        to: Gun,
    ) -> ResultW<Vec<(u32, u8)>> {
        if from.class == items::MELEE {
            return Ok(Vec::new());
        }
        let mut occupied = g.occupancy()?;
        let mut count = [0u8; 2];
        let mut last = 0;
        for &(hash, class) in &occupied {
            if hash <= last || !matches!(class, 1 | 2) || models::name(hash).is_none() {
                return Err(CHANGED);
            }
            last = hash;
            let n = &mut count[usize::from(class - 1)];
            *n += 1;
            if *n > 2 {
                return Err(CHANGED);
            }
        }
        if rows.iter().filter(|x| matches!(x.class, 1 | 2)).any(|x| {
            x.worn != occupied.contains(&(x.hash, x.class))
                || occupied.iter().any(|&(h, k)| h == x.hash && k != x.class)
        }) {
            return Err(CHANGED);
        }
        // Source is authorized by the held GUID, target by its locker GUID.
        // Every other occupied position of this class must be unambiguous.
        occupied.retain(|&(h, _)| h != from.hash && h != to.hash);
        if occupied.iter().filter(|x| x.1 == from.class).count() >= 2 {
            return Err(CHANGED);
        }
        g.confirm_room(owner, &occupied, from.class)?;
        Ok(occupied)
    }

    fn start(g: &impl Game, b: &Browse, pair: (Gun, Gun), now: u64) -> ResultW<Self> {
        let (from, to) = pair;
        if !from.worn
            || !valid_id(from.id)
            || !valid_id(to.id)
            || !matches!(from.class, 1 | 2 | items::MELEE)
            || to.worn
            || from.class != to.class
            || from.id == to.id
            || b.identify((from.hash, from.id)) != Some(pair)
        {
            return Err(CHANGED);
        }
        // Re-enumerate at commit. A stale preview must not act on a new
        // character, a second copy, a different hand or a moved locker record.
        let (owner, rows) = g.list(b.owner.actor)?;
        let copies = catalog::copies(&b.guns, to.hash);
        if owner != b.owner
            || !rows.contains(&from)
            || !rows.contains(&to)
            || !b.guns.contains(&to)
            || copies != catalog::copies(&rows, to.hash)
            || from.hash == to.hash
        {
            return Err(CHANGED);
        }
        let other_carried = Self::retained(&rows, from, to);
        if other_carried != Self::retained(&b.guns, from, to) {
            return Err(CHANGED);
        }
        let before = [
            g.parts(owner, from).ok_or(UNREAD)?,
            g.parts(owner, to).ok_or(UNREAD)?,
        ];
        let other_slots = Self::slots(g, owner, &rows, from, to)?;
        if g.context() != Some((owner.ped, owner.inv))
            || (from.class != items::MELEE && g.held() != Some((from.hash, from.id)))
            || (from.class == items::MELEE
                && rows
                    .iter()
                    .filter(|x| x.worn && x.class == items::MELEE)
                    .count()
                    != 1)
            || g.carried(from) != Some(true)
            || g.carried(to) != Some(false)
        {
            return Err(CHANGED);
        }
        g.request(owner, from, false);
        Ok(Self {
            owner,
            from,
            to,
            before,
            phase: Phase::Storing,
            since: now,
            stable: None,
            copies,
            other_carried,
            other_slots,
            stored_copies: Vec::new(),
            restore_only: false,
        })
    }
    fn verify(&self, g: &impl Game) -> ResultW<()> {
        for (i, gun) in [self.from, self.to].into_iter().enumerate() {
            let parts = g.parts(self.owner, gun).ok_or(UNREAD)?;
            if parts != self.before[i] {
                return Err(MISMATCH);
            }
        }
        if g.context() != Some((self.owner.ped, self.owner.inv)) {
            return Err(CHANGED);
        }
        Ok(())
    }
    fn checkpoint(&self, g: &impl Game, old: bool, new: bool) -> ResultW<Vec<Id>> {
        let (owner, rows) = if new && self.phase == Phase::Fetching {
            g.arriving(self.owner.actor, self.to)?
        } else {
            g.list(self.owner.actor)?
        };
        let from = Gun {
            worn: old,
            ..self.from
        };
        let to = Gun {
            worn: new,
            ..self.to
        };
        let stored = catalog::copies(&rows, from.hash);
        if owner != self.owner
            || !rows.contains(&from)
            || !rows.contains(&to)
            || (!new && catalog::copies(&rows, to.hash) != self.copies)
            || (!old && !self.stored_copies.is_empty() && stored != self.stored_copies)
            || rows.iter().any(|x| {
                x.worn && ((x.hash == from.hash && *x != from) || (x.hash == to.hash && *x != to))
            })
            || Self::retained(&rows, from, to) != self.other_carried
        {
            return Err(CHANGED);
        }
        self.verify(g)?;
        if Self::slots(g, owner, &rows, from, to)? != self.other_slots
            || g.carried(from) != Some(old)
            || g.carried(to) != Some(new)
            || g.context() != Some((owner.ped, owner.inv))
        {
            return Err(CHANGED);
        }
        // A model-level carried bit alone cannot confirm which twin came
        // back. Unlike a new take, recovery never issues a speculative draw.
        if old {
            let hand = g.held();
            if hand.is_some_and(|(h, id)| h == from.hash && id != from.id)
                || (self.stored_copies.len() > 1 && hand != Some((from.hash, from.id)))
            {
                return Err(CHANGED);
            }
        }
        Ok(stored)
    }
    fn restore(&mut self, g: &impl Game, now: u64) -> ResultW<()> {
        // A different actively selected gun signals a new user action.
        if self.from.class != items::MELEE
            && g.held().is_some_and(|key| {
                !matches!(key.0, 0 | 0x5595_784F) && key != (self.from.hash, self.from.id)
            })
        {
            return Err(CHANGED);
        }
        g.request(self.owner, self.from, true);
        self.enter(Phase::Restoring, now);
        Ok(())
    }
    fn enter(&mut self, phase: Phase, now: u64) {
        self.phase = phase;
        self.since = now;
        self.stable = None
    }
    fn advance(&mut self, g: &impl Game, actor: u64, now: u64) -> ResultW<Outcome> {
        let o = self.owner;
        if actor != o.actor || g.context() != Some((o.ped, o.inv)) {
            return Err(CHANGED);
        }
        let elapsed = now.saturating_sub(self.since);
        let old = g.carried(self.from).ok_or(VERIFY)?;
        let new = g.carried(self.to).ok_or(VERIFY)?;
        if old && new {
            return Err(CHANGED);
        }
        if self.phase == Phase::Drawing && elapsed > 3000 {
            return Err(VERIFY);
        }
        if elapsed > 5000 {
            return Err(VERIFY);
        }
        match self.phase {
            Phase::Storing if !old && !new => {
                self.stored_copies = self.checkpoint(g, false, false)?;
                if self.restore_only {
                    self.restore(g, now)?;
                } else {
                    g.request(o, self.to, true);
                    self.enter(Phase::Fetching, now);
                }
            }
            Phase::Fetching if new && !old => {
                self.checkpoint(g, false, true)?;
                if g.held()
                    .is_some_and(|(h, id)| h == self.to.hash && id != self.to.id)
                {
                    return Err(CHANGED);
                }
                if g.held() != Some((self.to.hash, self.to.id)) {
                    g.draw(o, self.to)
                }
                self.enter(Phase::Drawing, now);
            }
            Phase::Drawing if !old && new && g.held() == Some((self.to.hash, self.to.id)) => {
                if now.saturating_sub(*self.stable.get_or_insert(now)) >= 180 {
                    self.checkpoint(g, false, true)?;
                    if g.held() != Some((self.to.hash, self.to.id)) {
                        return Err(CHANGED);
                    }
                    return Ok(Outcome::Done(self.before[0].len(), self.before[1].len()));
                }
            }
            Phase::Fetching if !old && !new && elapsed > 2600 => {
                // One conservative restore attempt, only if both same records
                // are still intact and no other gun took the vacated slot.
                self.checkpoint(g, false, false)?;
                self.restore(g, now)?;
            }
            Phase::Restoring if old && !new => {
                self.checkpoint(g, true, false)?;
                return Ok(Outcome::Restored);
            }
            _ if elapsed > 2600 => return Err(VERIFY),
            _ => self.stable = None,
        }
        Ok(Outcome::Wait)
    }
}

#[derive(Default)]
struct Control {
    pending: Option<(i32, u64)>,
    repeat: Option<(i32, u64, u64)>,
    last: u16,
    opened: bool,
    blocked: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Event {
    Idle,
    Turn(i32),
    Repeat(i32),
    ToggleFill,
    Cancel,
    Release,
}
impl Control {
    #[cfg(test)]
    fn step(&mut self, buttons: Option<u16>, open: bool) -> Event {
        self.step_at(buttons, open, 0)
    }
    fn step_at(&mut self, buttons: Option<u16>, open: bool, now: u64) -> Event {
        let Some(b) = buttons else {
            *self = Self::default();
            return Event::Cancel;
        };
        let edge = b & !self.last;
        self.last = b;
        // Down is an explicit fill override only inside an already-open wheel.
        // Reject diagonals and ambiguous presses even when a click is buffered.
        let toggle = b & 0xf == 2 && self.opened && open && b & LB != 0;
        let cancel = b & (CIRCLE | 0x10 | 0x200 | 1) != 0
            || b & DPAD == DPAD
            || (b & 2 != 0 && b & DPAD != 0)
            || (b & 2 != 0 && !toggle && b & LB != 0);
        if !open || b & LB == 0 || b & DPAD == 0 || cancel || self.blocked {
            self.repeat = None;
        }
        if b & LB == 0 {
            self.pending = None;
            let accept = self.opened && !self.blocked && !cancel;
            self.opened = false;
            self.blocked = false;
            return if accept {
                Event::Release
            } else {
                Event::Cancel
            };
        }
        if cancel || self.blocked {
            self.pending = None;
            self.blocked = true;
            return Event::Cancel;
        }
        if toggle && edge & 2 != 0 {
            self.pending = None;
            return Event::ToggleFill;
        }
        if let Some(dir) = match edge & DPAD {
            LEFT => Some(-1),
            RIGHT => Some(1),
            _ => None,
        } {
            self.pending = Some((dir, now));
        }
        if !open {
            return Event::Idle;
        }
        self.opened = true;
        if let Some((dir, at)) = self.pending.take() {
            self.repeat = None;
            if now.saturating_sub(at) <= 500 {
                if b & DPAD == if dir > 0 { RIGHT } else { LEFT } {
                    self.repeat = Some((dir, now, now.saturating_add(420)));
                }
                return Event::Turn(dir);
            }
        }
        if let Some((dir, start, due)) = self.repeat
            && now >= due
            && b & DPAD == if dir > 0 { RIGHT } else { LEFT }
        {
            let delay = if now.saturating_sub(start) < 1500 {
                135
            } else {
                75
            };
            self.repeat = Some((dir, start, now.saturating_add(delay)));
            return Event::Repeat(dir);
        }
        Event::Idle
    }
}

#[derive(Default)]
struct Settle {
    at: u64,
    stable: Option<((u32, Id), u64)>,
}
impl Settle {
    fn resolve(
        &mut self,
        b: &Browse,
        f: Frame,
        held: Option<(u32, Id)>,
        now: u64,
    ) -> ResultW<Option<(Gun, Gun)>> {
        if now.saturating_sub(self.at) > 2100 {
            return Err("Cannot identify selected weapon");
        }
        // The direction is a preview filter. Only the game's actual final
        // same-class held GUID can authorize putting an existing gun away.
        let Some(key) = held.filter(|(hash, _)| {
            !f.open
                && (f.selected == 0 || f.selected == *hash)
                && now.saturating_sub(self.at) >= 150
        }) else {
            self.stable = None;
            return Ok(None);
        };
        let Some((prev, start)) = self.stable.filter(|v| v.0 == key) else {
            self.stable = Some((key, now));
            return Ok(None);
        };
        if now.saturating_sub(start) < 150 {
            return Ok(None);
        }
        b.identify(prev).map(Some).ok_or("Cannot swap this slot")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Source {
    Sony,
    Native,
    Bridge,
}
fn select_pad(
    source: &mut Option<Source>,
    sony: Option<u16>,
    native: Option<u16>,
    bridge: Option<u16>,
) -> Option<u16> {
    let slots = [
        (Source::Sony, sony),
        (Source::Native, native),
        (Source::Bridge, bridge),
    ];
    if source.is_none() {
        *source = slots
            .iter()
            .find(|(_, v)| v.is_some_and(|b| b & LB != 0))
            .map(|v| v.0);
    }
    let value = match *source {
        Some(Source::Sony) => sony,
        Some(Source::Native) => native,
        Some(Source::Bridge) => bridge,
        None => sony.or(native).or(bridge),
    };
    // Keep the same release source through settle. VISE may still
    // report an older L1 press when the physical controller is up.
    if value.is_none() {
        *source = None;
    }
    value
}

#[derive(Default)]
pub(super) struct Runner {
    control: Control,
    epoch: u64,
    source: Option<Source>,
    preview: Option<Browse>,
    since: Option<u64>,
    warned: bool,
    // Only a visible choice can authorize a request. When the native wheel
    // never opens, use Menyoo's panel after a deliberate L1 + stick hold.
    panel_only: bool,
    confirmed: Option<u64>,
    browse: Option<Browse>,
    settle: Option<Settle>,
    swap: Option<Swap>,
    fill: Option<fill::Fill>,
    gear: Option<gear::Change>,
    grant: Option<grant::Pending>,
    granted: bool,
    switched: bool,
    // Inventory identities survive re-opening L1, cancellation and late
    // receipts. A controller gesture cannot cancel a submitted transaction.
    pending_grants: Vec<(u32, Id, u32)>,
    cursor: Cursor,
    recall: choice::Recall,
    stick: (f32, f32),
    last: Option<Instant>,
    guard: Option<Instant>,
    refit_pause: Option<Instant>,
}
impl Runner {
    pub(super) fn needs_frame(&self) -> bool {
        enabled()
            || self.browse.is_some()
            || self.swap.is_some()
            || self.fill.is_some()
            || self.grant.is_some()
            || self.gear.is_some()
    }
    fn finish(&mut self, msg: &'static str, detail: String, tone: u8) {
        self.reset_preview();
        self.browse = None;
        self.swap = None;
        self.fill = None;
        self.gear = None;
        self.grant = None;
        self.granted = false;
        self.switched = false;
        self.refit_pause = None;
        self.cursor.confirm_refit = false;
        self.settle = None;
        self.control.blocked = true;
        OBSERVING.store(false, Ordering::Release);
        BUSY.store(false, Ordering::Release);
        display(msg, detail, "", tone, 2450);
        log(format_args!("result={msg}"));
        tracing::info!(result = msg, "Menyoo L1 locker");
    }
    fn reset_preview(&mut self) {
        CAN_ADD.store(false, Ordering::Release);
        RAW_UNTIL.store(0, Ordering::Release);
        if self.preview.take().is_some() {
            VISIBLE_UNTIL.store(0, Ordering::Release);
            if let Ok(mut state) = STATE.try_lock() {
                *state = "L1 + D-pad";
            }
        }
    }
    fn cancel(&mut self, reason: &'static str) {
        self.reset_preview();
        if self.grant.is_some() {
            self.finish(reason, "Stopped · Check your locker".into(), 3)
        } else if self.gear.is_some() {
            self.finish("Equip unconfirmed", "Check the weapon wheel".into(), 3)
        } else if self.fill.is_some() {
            self.finish(
                "Addition unconfirmed",
                "Check carried weapons in your locker".into(),
                3,
            )
        } else if self.swap.is_some() {
            self.finish(VERIFY, "Check both weapons in your locker".into(), 3)
        } else if self.browse.is_some() {
            self.finish(reason, "Weapon locker unchanged".into(), 3)
        }
    }
    fn read_pad(&mut self) -> Option<u16> {
        let sony = sony_pad();
        let native = if self.source == Some(Source::Native)
            || (self.source.is_none() && !sony.is_some_and(|b| b & LB != 0))
        {
            native_pad()
        } else {
            None
        };
        let value = select_pad(
            &mut self.source,
            sony,
            native.as_ref().map(|p| p.buttons),
            bridge_pad(),
        );
        self.stick = match self.source {
            Some(Source::Sony) => crate::raw_hid_right_stick(),
            Some(Source::Native) => native
                .map(|p| (p.axes[2] as f32 / 32768.0, p.axes[3] as f32 / 32768.0))
                .unwrap_or_default(),
            _ => (0.0, 0.0),
        };
        value
    }
    pub(super) fn tick(&mut self, a: &Api, now: Instant) {
        self.tick_at(a, now, hook_monotonic_ms());
    }
    // A 7:30 blade exchange owns the same transaction as a firearm swap,
    // but is nested inside gear so it can verify the remaining loadout.
    fn pending_swap(&mut self) -> Option<&mut Swap> {
        if let Some(s) = self.swap.as_mut() {
            return Some(s);
        }
        self.gear.as_mut()?.exchange_mut()
    }
    fn tick_at(&mut self, a: &Api, now: Instant, ms: u64) {
        FIBER_MS.store(ms, Ordering::Release);
        let epoch = EPOCH.load(Ordering::Acquire);
        let gap = self
            .last
            .replace(now)
            .is_some_and(|t| now.saturating_duration_since(t) > Duration::from_millis(500));
        if self.epoch != epoch || gap || !allowed() {
            if self.epoch != epoch {
                self.recall = choice::Recall::default();
            }
            self.epoch = epoch;
            self.cancel(STOP);
            self.control = Control::default();
            self.source = None;
            self.since = None;
            self.warned = false;
            self.guard = None;
            POLL.store(false, Ordering::Release);
            if !enabled() {
                VISIBLE_UNTIL.store(0, Ordering::Release);
            }
            if gap || !allowed() {
                return;
            }
        }
        let prior_source = self.source;
        let pad = self.read_pad();
        let mission = self.gear.as_ref().is_some_and(gear::Change::mission);
        if mission && pad.is_some_and(|b| b & (LB | CIRCLE) != 0) {
            self.finish(
                "Pending equip canceled",
                "No further equip attempts".into(),
                1,
            );
            self.guard = None;
            self.since = None;
            self.control = Control::default();
            if !pad.is_some_and(|b| b & LB != 0) {
                POLL.store(false, Ordering::Release);
                self.source = None;
                return;
            }
            // Pass this same press through to a fresh wheel, not a second tap.
        }
        // After a write the original device can skip a report. Keep the
        // observer briefly, but never take a replacement on an ambiguous input.
        if pad.is_none()
            && (mission || self.pending_swap().is_some() || (self.switched && self.grant.is_some()))
        {
            self.source = prior_source;
            if let Some(s) = self.pending_swap() {
                s.interrupt_store();
            }
            let start = *self.guard.get_or_insert(now);
            if now.saturating_duration_since(start) > Duration::from_millis(480) {
                self.cancel(VERIFY);
                self.source = None;
            }
            return;
        }
        if pad.is_none()
            && (self.settle.is_some()
                || self.swap.is_some()
                || self.fill.is_some()
                || self.grant.is_some()
                || self.gear.is_some())
        {
            self.cancel(STOP);
            POLL.store(false, Ordering::Release);
            return;
        }
        let down = pad.is_some_and(|p| p & LB != 0);
        let unsettled = self.browse.is_some()
            || self.swap.is_some()
            || self.fill.is_some()
            || self.grant.is_some()
            || self.gear.is_some();
        POLL.store(
            down || (unsettled && !OBSERVING.load(Ordering::Acquire)),
            Ordering::Release,
        );
        if down && self.since.is_none() {
            self.since = Some(ms);
            self.panel_only = false;
            self.cursor = Cursor::default();
            self.confirmed = None;
            log(format_args!("L1 source={:?}", self.source));
        }
        if !down {
            self.panel_only = false;
            self.since = None;
            self.warned = false;
            RAW_UNTIL.store(0, Ordering::Release);
            CAN_ADD.store(false, Ordering::Release);
            if !unsettled {
                self.source = None;
                self.reset_preview();
                self.control = Control {
                    last: pad.unwrap_or(0),
                    ..Default::default()
                };
                self.guard = None;
                return;
            }
        }
        let held_ms = ms.saturating_sub(self.since.unwrap_or(ms));
        let frame = FRAME
            .try_lock()
            .ok()
            .and_then(|s| *s)
            .filter(|f| now.saturating_duration_since(f.at) <= Duration::from_millis(200));
        let Some(f) = frame else {
            // A single contended frame cannot roll back Store or Grant.
            // Never mutate against stale input. Wait briefly for a new frame.
            if self.swap.is_some()
                || self.grant.is_some()
                || self.fill.is_some()
                || self.gear.is_some()
            {
                if down && let Some(s) = self.pending_swap() {
                    s.interrupt_store();
                }
                let start = *self.guard.get_or_insert(now);
                if now.saturating_duration_since(start) > Duration::from_millis(480) {
                    self.cancel(VERIFY);
                }
                return;
            }
            // No writes and no commitment on missing/stale samples. Remember
            // only a recent click until the main hook publishes a valid HUD.
            let event = self.control.step_at(pad, false, ms);
            let start = *self.guard.get_or_insert(now);
            if !down
                || event == Event::Cancel
                || ((unsettled || self.preview.is_some())
                    && now.saturating_duration_since(start) > Duration::from_millis(180))
            {
                self.cancel(STOP);
                if down {
                    self.control.blocked = true;
                }
            } else if held_ms >= 500 && !self.warned {
                self.warned = true;
                log(format_args!("L1 no fresh main frame"));
                display(
                    "Waiting for weapon wheel",
                    "Try again after the screen transition".into(),
                    "",
                    3,
                    1600,
                );
            }
            return;
        };
        self.guard = None;
        // Do not admit another browse while confirming an already submitted
        // transfer. Release after re-open requests recovery of the stored gun.
        if self.swap.is_some() || self.fill.is_some() || self.gear.is_some() || self.grant.is_some()
        {
            if (down || f.open)
                && let Some(s) = self.pending_swap()
            {
                s.interrupt_store();
                let expired = ms.saturating_sub(s.since) > 5000;
                self.control.blocked = true;
                if expired {
                    self.cancel(VERIFY);
                }
                return;
            }
            // A confirmed refit is already in flight. Do not write or
            // accept a new selection while the player reopens the wheel.
            if self.switched && self.grant.is_some() && (down || f.open) {
                self.control.blocked = true;
                let since = *self.refit_pause.get_or_insert(now);
                if now.saturating_duration_since(since) > Duration::from_millis(1800) {
                    self.cancel(VERIFY);
                }
                return;
            }
            self.refit_pause = None;
            self.drive(a, f, pad, ms);
            return;
        }
        let mut f = f;
        if down && self.panel_only && f.open {
            // A late native overlay can change the intended slot. Require
            // another directional press, never carry consent across overlays.
            self.panel_only = false;
            self.cancel(STOP);
            self.cursor = Cursor::default();
            self.control = Control {
                last: pad.unwrap_or_default(),
                ..Default::default()
            };
        }
        if down && !f.open && !self.control.blocked {
            if !self.panel_only
                && held_ms >= 600
                && self.confirmed.is_none()
                && !self.control.opened
                && pad == Some(LB)
                && choice::Sector::Center.read(self.stick).class().is_some()
            {
                // Drop all early taps and auto-repeat. First show a preview.
                self.control = Control {
                    last: LB,
                    ..Default::default()
                };
                self.panel_only = true;
                log(format_args!("Menyoo panel L1 held_ms={held_ms}"));
            }
            f.open = self.panel_only;
        }
        if down && f.open {
            self.confirmed = Some(ms);
        }
        if down
            && self
                .confirmed
                .is_some_and(|seen| ms.saturating_sub(seen) > 250)
        {
            self.cancel("Weapon wheel closed");
            self.control.blocked = true;
            return;
        }
        // A preliminary action alone never authorizes a release. A fresh
        // real wheel or an explicitly opened Menyoo panel is required.
        if down
            && !f.open
            && !self.control.opened
            && !self.control.blocked
            && held_ms >= 300
            && self.preview.is_none()
            && !self.warned
            && super::locker_ready()
            && a.checked(PRESS, &[0, OPEN_WHEEL]) == Some(1)
        {
            self.warned = true;
            log(format_args!("action only, awaiting quick-select HUD"));
            if let Ok(mut b) = Self::load_browse(a, f) {
                b.cycle(1);
                let detail = b.describe();
                b.index = [None; 5];
                if !detail.is_empty() {
                    display(
                        "Waiting for the wheel",
                        detail,
                        "Hold L1 · Aim stick, then press ← →",
                        1,
                        2500,
                    );
                    self.preview = Some(b);
                } else {
                    display("No weapon to swap", b.empty_reason().into(), "", 3, 2200);
                }
            } else {
                display(
                    "Waiting for the wheel",
                    "Point the right stick at a weapon slot".into(),
                    "",
                    3,
                    1700,
                );
            }
        }
        if !down
            && self.browse.is_some()
            && self.settle.is_none()
            && !self.confirmed.is_some_and(|t| ms.saturating_sub(t) <= 250)
        {
            self.cancel("Cannot detect weapon wheel");
            return;
        }
        if down && f.open && !self.control.blocked {
            if BRIDGE.detached_cam_pad_combo.load(Ordering::Relaxed) == 3 {
                self.finish(
                    "Camera shortcut conflict",
                    "Check camera shortcuts".into(),
                    3,
                );
                return;
            }
            if !self.control.opened {
                log(format_args!("wheel ready held_ms={held_ms}"));
                // Discard a speculative read. Re-read inventory once the
                // wheel really opens before showing or accepting a choice.
                self.reset_preview();
            }
            if !self.cursor.handles(self.stick) {
                RAW_UNTIL.store(0, Ordering::Release);
                CAN_ADD.store(false, Ordering::Release);
            } else if self.source == Some(Source::Sony) {
                RAW_UNTIL.store(ms.saturating_add(120), Ordering::Release);
            } else if self.source == Some(Source::Native)
                && let Some(hold) = PAD
                    .get()
                    .and_then(|api| api.as_ref())
                    .and_then(|api| api.hold)
            {
                let mask = if CAN_ADD.load(Ordering::Acquire) {
                    DPAD | 2
                } else {
                    DPAD
                };
                hold(a.module, c"Menyoo Locker".as_ptr().cast(), u32::from(mask));
            }
        } else if down
            && !self.control.opened
            && !self.control.blocked
            && held_ms >= 600
            && !self.warned
        {
            self.warned = true;
            log(format_args!("L1 quick-select and native action inactive"));
            display(
                "Waiting for the wheel",
                "Hold L1 and aim the right stick at a slot".into(),
                "",
                3,
                1600,
            );
        }
        self.drive(a, f, pad, ms);
    }
    fn load_browse(a: &Api, f: Frame) -> ResultW<Browse> {
        if !super::locker_ready() {
            return Err("Equip in progress");
        }
        let live = Live {
            api: a,
            ped: a.pair(0x6471F11FF69D8A77, &[]),
        };
        let mut shelf = catalog::Shelf::default();
        let (owner, guns) = live.scan(f.ped, Some(&mut shelf), None)?;
        let count = |class, worn| {
            guns.iter()
                .filter(|g| g.class == class && g.worn == worn)
                .count()
        };
        log(format_args!(
            "handgun carried={} stored={} long carried={} stored={}",
            count(1, true),
            count(1, false),
            count(2, true),
            count(2, false)
        ));
        log(format_args!(
            "melee carried={} stored={} thrown={} blunt={} stored_blunt={}",
            count(items::MELEE, true),
            count(items::MELEE, false),
            count(items::THROW, true),
            count(items::BLUNT, true),
            count(items::BLUNT, false)
        ));
        Ok(Browse {
            owner,
            guns,
            shelf,
            index: [None; 5],
        })
    }
    fn begin_grant(&mut self, live: &Live<'_>, from: Option<Gun>, now: u64) {
        let Some(b) = self.browse.as_ref() else {
            self.cancel(CHANGED);
            return;
        };
        let Some(stock) = self.cursor.stock.as_deref() else {
            self.cancel("Cannot count carried weapons");
            return;
        };
        let Some(&card) = b.card(self.cursor.class) else {
            self.cancel(CHANGED);
            return;
        };
        if !legal(b.owner.inv) {
            self.cancel("Check temporary weapon grant");
            return;
        }
        let receipt = (b.owner.inv, b.owner.locker, card.gun.hash);
        if card.grants() && self.pending_grants.contains(&receipt) {
            self.cancel("Grant pending · Duplicate blocked");
            return;
        }
        if card.refit().is_some() != self.cursor.confirm_refit {
            self.cancel("Refit canceled");
            return;
        }
        match grant::Pending::start(live, b, card, from, stock, now) {
            Ok(s) => {
                self.switched = card.refit().is_some();
                if !self.switched {
                    self.pending_grants.push(receipt);
                }
                display(
                    if self.switched {
                        "Refitting weapon"
                    } else {
                        "Checking grant"
                    },
                    s.title.into(),
                    if self.switched {
                        "Checking variant and original parts"
                    } else {
                        "Checking locker and stock parts"
                    },
                    1,
                    20000,
                );
                self.grant = Some(s);
                self.settle = None;
                self.browse = None;
            }
            Err(e) => self.cancel(e),
        }
    }
    fn drive(&mut self, a: &Api, f: Frame, pad: Option<u16>, now: u64) {
        let down = pad.is_some_and(|v| v & LB != 0);
        let event = self.control.step_at(pad, f.open, now);
        if self.swap.is_none()
            && self.fill.is_none()
            && self.gear.is_none()
            && (pad.is_none()
                || pad.is_some_and(|p| p & (CIRCLE | 0x10 | 0x200) != 0)
                || (down && self.settle.is_some()))
        {
            self.cancel(STOP);
            return;
        }
        if let Some(s) = self.grant.as_mut() {
            if f.open || down {
                self.cancel(VERIFY);
                return;
            }
            let live = Live {
                api: a,
                ped: s.owner.ped,
            };
            let name = s.title;
            match s.poll(&live, f.ped, now) {
                Ok(grant::Next::Wait) => return,
                Ok(grant::Next::Fill(fill)) => self.fill = Some(fill),
                Ok(grant::Next::Swap(swap)) => self.swap = Some(swap),
                Err(e) => {
                    self.finish(e, format!("{name} · Check locker"), 3);
                    return;
                }
            }
            let key = s.receipt();
            self.pending_grants.retain(|k| *k != key);
            self.grant = None;
            self.granted = !self.switched;
            display(
                if self.switched {
                    "Variant verified · Equipping"
                } else {
                    "Grant verified · Equipping"
                },
                name.into(),
                "",
                1,
                6500,
            );
            return;
        }
        if let Some(s) = self.gear.as_mut() {
            if f.open || down {
                self.cancel(VERIFY);
                return;
            }
            let live = Live {
                api: a,
                ped: s.owner.ped,
            };
            let name = s.to.name;
            match s.advance(&live, f.ped, now) {
                Ok(gear::Progress::Done) => {
                    let detail = if temporary(s.owner.inv) && matches!(s.to.class, 1 | 2) {
                        format!("{name} · Current inventory only")
                    } else {
                        format!("{name} · Carried and equipped")
                    };
                    self.finish("Weapon equipped", detail, 2)
                }
                Ok(gear::Progress::Restored(original)) => self.finish(
                    "Previous melee weapon restored",
                    format!("{original} · Carried"),
                    1,
                ),
                Ok(gear::Progress::Wait) => {
                    if s.background(now) {
                        let title = if s.awaiting_issue() {
                            "Checking mission grant"
                        } else {
                            "Waiting to equip mission weapon"
                        };
                        if !OBSERVING.swap(true, Ordering::AcqRel) {
                            POLL.store(false, Ordering::Release);
                            BUSY.store(false, Ordering::Release);
                            log(format_args!("mission pending hash={:08X}", s.to.hash));
                        }
                        // Refresh a short-lived status while waiting. It expires
                        // on its own if the script stops ticking.
                        if VISIBLE_UNTIL.load(Ordering::Acquire)
                            <= hook_monotonic_ms().saturating_add(600)
                            || STATE.try_lock().is_ok_and(|state| *state != title)
                        {
                            display(title, name.into(), "○ Cancel · L1 Reselect", 1, 1600);
                        }
                    }
                }
                Err(e) => self.finish(e, format!("{name} · Check weapon wheel"), 3),
            }
            return;
        }
        if let Some(s) = self.fill.as_mut() {
            let live = Live {
                api: a,
                ped: s.owner.ped,
            };
            let name = s.to.name;
            if f.open || down {
                self.cancel(VERIFY);
                return;
            }
            match s.advance(&live, f.ped, now) {
                Ok(true) => self.finish(
                    if self.switched {
                        "Variant equipped"
                    } else if self.granted {
                        "Granted and equipped"
                    } else {
                        "Empty slot filled"
                    },
                    format!("{name} · Weapon and parts verified"),
                    2,
                ),
                Ok(false) => (),
                Err(e) => self.finish(e, format!("{name} · Check locker"), 3),
            }
            return;
        }
        if let Some(s) = self.swap.as_mut() {
            let live = Live {
                api: a,
                ped: s.owner.ped,
            };
            let source = s.from.name;
            let target = s.to.name;
            if f.open || down {
                self.cancel(VERIFY);
                return;
            }
            match s.advance(&live, f.ped, now) {
                Ok(Outcome::Done(before, after)) => {
                    tracing::info!(
                        source,
                        target,
                        before,
                        after,
                        "Menyoo L1 verified both attachment trees"
                    );
                    self.finish(
                        if self.switched {
                            "Variant equipped"
                        } else if self.granted {
                            "Granted and equipped"
                        } else {
                            SUCCESS
                        },
                        format!("{source} → {target} · Both sets of parts match"),
                        2,
                    )
                }
                Ok(Outcome::Restored) => self.finish(RESTORED, format!("{source} carried"), 3),
                Ok(Outcome::Wait) => (),
                Err(e) => self.finish(e, format!("{source} · {target} · Check locker"), 3),
            }
            return;
        }
        if let Some(settle) = self.settle.as_mut() {
            let Some(b) = self.browse.as_ref() else {
                self.cancel(STOP);
                return;
            };
            let o = b.owner;
            let live = Live { api: a, ped: o.ped };
            if o.actor != f.ped || live.context() != Some((o.ped, o.inv)) {
                self.cancel(CHANGED);
                return;
            }
            let held = live.held();
            let route = self.cursor.route(b, f, held, now.saturating_sub(settle.at));
            if matches!(
                &route,
                Ok(choice::Route::Add(_) | choice::Route::Gear(_) | choice::Route::Swap)
            ) && !temporary(o.inv)
                && b.card(self.cursor.class)
                    .is_some_and(|c| !c.still_named(a, o))
            {
                self.cancel("Unique variant changed");
                return;
            }
            match route {
                Ok(choice::Route::Wait) => {
                    settle.stable = None;
                    return;
                }
                Ok(choice::Route::Gear(to)) => {
                    match gear::Change::start(&live, b, to, now) {
                        Ok(change) => {
                            display("Verifying equip", to.name.into(), "", 1, 6500);
                            self.gear = Some(change);
                            self.settle = None;
                            self.browse = None;
                        }
                        Err(e) => self.cancel(e),
                    }
                    return;
                }
                Ok(choice::Route::Add(to)) => {
                    let Some(stock) = self.cursor.stock.as_deref() else {
                        self.cancel("Cannot count carried weapons");
                        return;
                    };
                    if b.card(to.class)
                        .is_some_and(|c| c.grants() || c.refit().is_some())
                    {
                        self.begin_grant(&live, None, now);
                        return;
                    }
                    match fill::Fill::start(&live, b, to, stock, now) {
                        Ok(s) => {
                            log(format_args!(
                                "fill={} class={} force={}",
                                to.name, to.class, self.cursor.force_add
                            ));
                            display(
                                "Filling empty slot",
                                format!("{} · Checking weapon and parts", to.name),
                                "",
                                1,
                                6000,
                            );
                            self.fill = Some(s);
                            self.settle = None;
                            self.browse = None;
                        }
                        Err(e) => self.cancel(e),
                    }
                    return;
                }
                Err(e) => {
                    self.cancel(e);
                    return;
                }
                Ok(choice::Route::Swap) => (),
            }
            match settle.resolve(b, f, held, now) {
                Ok(None) => (),
                Ok(Some(pair))
                    if b.card(self.cursor.class)
                        .is_some_and(|c| c.grants() || c.refit().is_some()) =>
                {
                    if pair.1.class != self.cursor.class {
                        self.cancel(CHANGED);
                        return;
                    }
                    self.begin_grant(&live, Some(pair.0), now)
                }
                Ok(Some(pair)) => match Swap::start(&live, b, pair, now) {
                    Ok(s) => {
                        tracing::info!(
                            from = s.from.name,
                            to = s.to.name,
                            "Menyoo L1 swap requested"
                        );
                        display(
                            "Checking attachments",
                            format!("{} → {}", s.from.name, s.to.name),
                            "",
                            1,
                            6000,
                        );
                        log(format_args!("swap={} -> {}", s.from.name, s.to.name));
                        self.swap = Some(s);
                        self.settle = None;
                        self.browse = None;
                    }
                    Err(e) => self.cancel(e),
                },
                Err(e) => self.cancel(e),
            }
            return;
        }
        match event {
            Event::Cancel => self.cancel(STOP),
            Event::Idle | Event::Turn(_) | Event::Repeat(_) | Event::ToggleFill
                if down && f.open =>
            {
                self.choose(a, f, event)
            }
            Event::Idle | Event::Turn(_) | Event::Repeat(_) | Event::ToggleFill => (),
            Event::Release if self.browse.is_some() => {
                // L1 and the stick can change in the same HID report.
                // Recentring retains the choice, a different sector cancels it.
                if !self
                    .browse
                    .as_ref()
                    .is_some_and(|b| self.cursor.release_matches(self.stick, b))
                {
                    self.cancel(STOP);
                    return;
                }
                if self
                    .browse
                    .as_ref()
                    .and_then(|b| b.card(self.cursor.class))
                    .is_some_and(|c| c.refit().is_some())
                    && !self.cursor.confirm_refit
                {
                    self.finish("Refit canceled", "Original weapon and parts kept".into(), 1);
                    return;
                }
                if let Some(reason) = self
                    .browse
                    .as_ref()
                    .and_then(|b| b.card(self.cursor.class))
                    .and_then(|c| c.lock_reason())
                {
                    self.finish(reason, "Locker unchanged".into(), 1);
                    return;
                }
                if let Some(reason) = self
                    .browse
                    .as_ref()
                    .and_then(|b| gear::mount_block(&b.guns, b.target(self.cursor.class)?))
                {
                    self.finish(
                        "Carried melee weapon kept",
                        format!("{reason} · No change"),
                        1,
                    );
                    return;
                }
                display(
                    "Checking selected weapon",
                    "Waiting for native wheel selection".into(),
                    "",
                    1,
                    2300,
                );
                self.settle = Some(Settle {
                    at: now,
                    stable: None,
                });
            }
            Event::Release => self.reset_preview(),
        }
    }
}

#[cfg(test)]
#[path = "live_tests.rs"]
mod live_tests;
#[cfg(test)]
#[path = "tx_tests.rs"]
mod tx_tests;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn edges_require_wheel_and_explicit_click() {
        let mut p = Control::default();
        assert_eq!(bridge_mask(0x400 | 0x200), LB | RIGHT);
        assert_eq!(bridge_mask(0x400 | 0x100), LB | LEFT);
        assert_eq!(bridge_mask(0x8), CIRCLE);
        assert_eq!(p.step(Some(LB | LEFT), false), Event::Idle);
        assert_eq!(p.step(Some(LB | LEFT), true), Event::Turn(-1));
        assert_eq!(p.step(Some(LB), true), Event::Idle);
        assert_eq!(p.step(Some(LB | LEFT), true), Event::Turn(-1));
        for _ in 0..30 {
            assert_eq!(p.step(Some(LB | LEFT), true), Event::Idle);
        }
        assert_eq!(p.step(Some(LB), true), Event::Idle);
        assert_eq!(p.step(Some(LB | RIGHT), true), Event::Turn(1));
        assert_eq!(p.step(Some(0), false), Event::Release);
        assert_eq!(p.step(Some(0), false), Event::Cancel);
    }
    #[test]
    fn click_is_buffered_for_a_single_short_hold_only() {
        let mut p = Control::default();
        assert_eq!(p.step_at(Some(LB | RIGHT), false, 3), Event::Idle);
        assert_eq!(p.step_at(Some(LB), false, 15), Event::Idle);
        assert_eq!(p.step_at(Some(LB), true, 230), Event::Turn(1));
        assert_eq!(p.step_at(Some(LB), true, 231), Event::Idle);
        for cancel in [Some(0), Some(LB | CIRCLE), None] {
            let mut p = Control::default();
            p.step_at(Some(LB | RIGHT), false, 0);
            assert_eq!(p.step_at(cancel, false, 55), Event::Cancel);
            assert!(!matches!(p.step_at(Some(LB), true, 100), Event::Turn(_)));
        }
        let mut p = Control::default();
        p.step_at(Some(LB | RIGHT), false, 4);
        assert_eq!(p.step_at(Some(LB | RIGHT), true, 505), Event::Idle);
    }
    #[test]
    fn sony_precedes_stale_vise_and_release_stays_on_one_device() {
        let mut source = None;
        let mut next = |v| select_pad(&mut source, v, Some(LB), Some(LB));
        assert_eq!(next(Some(LB)), Some(LB));
        assert_eq!(next(Some(LB | RIGHT)), Some(LB | RIGHT));
        assert_eq!(next(Some(0)), Some(0));
        assert_eq!(next(Some(0)), Some(0));
        assert_eq!(next(None), None);
        assert_eq!(source, None);
        assert_eq!(select_pad(&mut source, None, Some(LB), None), Some(LB));
        assert_eq!(source, Some(Source::Native));
        assert_eq!(select_pad(&mut source, Some(0), None, Some(0)), None);
    }
    #[test]
    fn circle_disconnect_or_both_never_commit() {
        for button in [
            None,
            Some(LB | CIRCLE),
            Some(LB | DPAD),
            Some(bridge_mask(0x640)),
            Some(bridge_mask(0x580)),
            Some(LB | 1 | LEFT),
            Some(LB | 2 | RIGHT),
            Some(0x10),
            Some(LB | 0x200),
        ] {
            let mut p = Control::default();
            assert_eq!(p.step(Some(LB | RIGHT), true), Event::Turn(1));
            assert_eq!(p.step(button, true), Event::Cancel);
            assert_ne!(p.step(Some(0), false), Event::Release);
        }
    }
    #[test]
    fn genuine_quick_select_flags_and_layout() {
        let mut table = [0u64; 6];
        let mut vt = [0u64; 6];
        let base = 0x140000000u64;
        vt[5] = base + 0x4df8430;
        let mut node = [0u64; 8];
        node[0] = vt.as_ptr() as u64;
        node[7] = 2 << 16;
        table[0] = UI_PAUSE.into();
        table[2] = QUICK.into();
        table[4] = SHOP.into();
        table[3] = node.as_ptr() as u64;
        let rows = table.as_ptr() as u64;
        for flags in 0..8u64 {
            node[6] = flags << 32;
            std::hint::black_box(&node);
            assert_eq!(visible(base, rows, 3, QUICK), Some(flags & 3 != 1));
        }
        node[7] |= 1;
        std::hint::black_box(&node);
        assert_eq!(visible(base, rows, 3, QUICK), Some(false));
        assert_eq!(visible(base + 1, rows, 3, QUICK), None);
        assert_eq!(visible(base, rows, 4097, QUICK), None);
        assert_eq!(visible(base, 0, 3, QUICK), None);
    }
    #[test]
    fn settle_follows_final_stable_slot_only() {
        let gun = |hash, class, worn| Gun {
            id: [1, hash as u64],
            hash,
            class,
            name: "test",
            worn,
        };
        let (a, b, c, d) = (
            gun(11, 1, true),
            gun(12, 1, false),
            gun(21, 2, true),
            gun(22, 2, false),
        );
        let mut browse = Browse {
            owner: Owner {
                actor: 9,
                ped: [1, 2],
                inv: 1,
                locker: [3, 4],
            },
            guns: vec![a, b, c, d],
            shelf: catalog::Shelf::default(),
            index: [None; 5],
        };
        browse.cycle(1);
        let mut s = Settle {
            at: 100,
            stable: None,
        };
        let mut f = Frame {
            at: Instant::now(),
            ped: 9,
            selected: 11,
            open: true,
        };
        assert_eq!(s.resolve(&browse, f, Some((11, a.id)), 340), Ok(None));
        f.open = false;
        assert_eq!(s.resolve(&browse, f, Some((11, a.id)), 400), Ok(None));
        f.selected = 21;
        assert_eq!(s.resolve(&browse, f, Some((11, a.id)), 650), Ok(None));
        assert_eq!(s.resolve(&browse, f, Some((21, c.id)), 700), Ok(None));
        assert_eq!(
            s.resolve(&browse, f, Some((21, c.id)), 870),
            Ok(Some((c, d)))
        );
        assert!(s.resolve(&browse, f, None, 2300).is_err());
        assert_eq!(browse.identify((21, [1, 777])), None);
        assert_eq!(browse.identify((0, [0, 0])), None);
    }
}
