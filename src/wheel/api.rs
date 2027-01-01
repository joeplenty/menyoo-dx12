//! Optional story-mode weapon locker adapter. Menyoo's tick publishes the
//! input snapshot, and the VISE script fiber owns the native call context.
//! Inventory conventions follow ACDevkit/Kerosene (MIT, see LICENSE-Kerosene).

use super::{WHEEL_STOPPING, is_game_paused};
use std::sync::{Mutex, OnceLock, atomic::Ordering};
use std::time::Instant;

#[path = "locker.rs"]
pub(crate) mod wheel;

type Id = [u64; 2];
type R<T> = Result<T, u32>;

#[derive(Copy, Clone, Debug, Eq, PartialEq)]
struct Fit {
    gun: u32,
    part: u32,
    slot: u32,
    root: u32,
    body: u32,
}

#[derive(Default, Copy, Clone, Debug)]
struct Item {
    id: Id,
    hash: u32,
    slot: u32,
    on: bool,
    kids: u32,
}

fn locker_ready() -> bool {
    !WHEEL_STOPPING.load(Ordering::Acquire) && !crate::coop::is_active() && !is_game_paused()
}

// VISE's bundled ViceHook SDK. Its natives are valid only on the script fiber.
struct Api {
    init: extern "C" fn(u64),
    push: extern "C" fn(u64),
    call: extern "C" fn() -> *const u64,
    wait: extern "C" fn(u32),
    register: extern "C" fn(usize, extern "C" fn()),
    #[cfg(not(test))]
    unregister: extern "C" fn(usize),
    module: usize,
}
static SDK: OnceLock<Api> = OnceLock::new();
static REGISTERED: Mutex<bool> = Mutex::new(false);

pub(super) fn start() {
    WHEEL_STOPPING.store(false, Ordering::Release);
}
pub(super) fn shutdown() {
    WHEEL_STOPPING.store(true, Ordering::Release);
    wheel::set_enabled(false);
    let mut registered = REGISTERED.lock().unwrap_or_else(|e| e.into_inner());
    #[cfg(not(test))]
    if *registered
        && let Some(api) = SDK.get()
        && let Some(live) = load()
        && live.register as usize == api.register as usize
    {
        (live.unregister)(api.module);
    }
    *registered = false;
    wheel::reset_after_unload();
}
fn ensure_sdk() -> bool {
    let Ok(mut registered) = REGISTERED.try_lock() else {
        return false;
    };
    if WHEEL_STOPPING.load(Ordering::Acquire) {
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
    // Unit tests always use a synthetic API, even when a loader is present.
    if cfg!(test) {
        return None;
    }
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
            #[cfg(not(test))]
            unregister: api!("scriptUnregister"),
            module: module as usize,
        })
    }
}

extern "C" fn fiber() {
    let Some(api) = SDK.get() else { return };
    let mut locker = wheel::Runner::default();
    loop {
        (api.wait)(if locker.needs_frame() { 0 } else { 150 });
        if WHEEL_STOPPING.load(Ordering::Acquire) {
            continue;
        }
        locker.tick(api, Instant::now());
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
        if p.id == [0, 0] || p.id == [u64::MAX; 2] || p.kids > 8192 {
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
        self.checked(h, args).unwrap_or_default()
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
        if r.parent() != [0; 2] {
            return Err(8);
        }
        let body = match self.checked(0x8B7745B99260A055, &ped) {
            Some(1) => 0x28B9713F,
            Some(0) => 0xF31883A7,
            _ => return Err(8),
        };
        for ch in self
            .children(inv, r.item()?)?
            .into_iter()
            .filter(|c| c.hash == 0x4F31C2D3)
        {
            let stuff = self.children(inv, ch)?;
            if let Some(w) = stuff.iter().find(|x| x.hash == 0x350BCC77) {
                if w.kids > 512 {
                    return Err(8);
                }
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
    #[cfg(not(test))]
    #[link_name = "menyoo_wheel_booking"]
    fn wheel_booking(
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

fn book_part(base: u64, ped: Id, inv: u32, owner: Id, f: Fit, occupied: bool) -> Booking {
    let result = Booking {
        code: -3,
        ..Default::default()
    };
    if base <= 0x10000
        || ped == [0; 2]
        || ped == [u64::MAX; 2]
        || owner == [0; 2]
        || owner == [u64::MAX; 2]
        || matches!(inv, 0 | u32::MAX)
        || wheel::temporary(inv)
        || f.part == 0
        || f.slot == 0
        || !locker_ready()
    {
        return result;
    }
    #[cfg(test)]
    {
        Booking {
            code: wheel::mock_part_issue(owner, f.slot, f.part, occupied),
            ..result
        }
    }
    #[cfg(all(
        target_os = "windows",
        target_arch = "x86_64",
        target_env = "msvc",
        not(test)
    ))]
    {
        let mut result = result;
        // The adapter copies the request and retains no pointers.
        unsafe {
            wheel_booking(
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
    #[cfg(all(
        not(test),
        not(all(target_os = "windows", target_arch = "x86_64", target_env = "msvc"))
    ))]
    {
        let _ = occupied;
        result
    }
}
