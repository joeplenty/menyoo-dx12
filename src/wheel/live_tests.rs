//! End-to-end replay from the first accepted controller frame through
//! Runner, Live, the VISE argument cells and the actual wire adapter.
use super::*;
use std::cell::RefCell;

const ACTOR: u64 = 0x5678_1234;
static PED: Id = [0xabcd_4343_9876_0022, 0x9182_7766_1122_1308];
const INV: u64 = 0x8000_1234;
const FF50: u32 = 0xf6f0_83a9;
const KVGA: u32 = 0x6231_5124;

fn id(n: u64) -> Id {
    if n == 0 {
        [0; 2]
    } else {
        [0x1111_aaaa_0000_ffff, 0xeeee_aaaa_1234_0000 | n]
    }
}

// Sequential tests also reuse the same controller bridge and HUD. Restore
// their state even if an assertion fails partway through the replay.
struct Restore {
    flags: Vec<(&'static AtomicBool, bool)>,
    pause: u64,
    until: u64,
    title: &'static str,
    view: Option<Hud>,
    shortcuts: bool,
    controller: bool,
}
impl Restore {
    fn begin() -> Self {
        let flags = [
            (&ON, true),
            (&BUSY, false),
            (&crate::WAS_FOCUSED, true),
            (&crate::PENDING_FOCUS_RESET, false),
            (&BRIDGE.menu_open, false),
            (&MANUAL_TRANS_PAD_SHIFT_MODE, false),
            (&WHEEL_STOPPING, false),
            (&ALL_WEAPONS_DRIVEBY_WAS_ACTIVE, false),
            (&GAME_PAUSED_LIVE, false),
            (&PAUSE_UIAPP_ACTIVE_LIVE, false),
        ]
        .into_iter()
        .map(|(f, v)| (f, f.swap(v, Ordering::AcqRel)))
        .collect();
        let controller = crate::config::controller_support_enabled();
        crate::config::set_controller_support_enabled(true);
        let shortcuts = crate::config::disable_pad_shortcuts();
        crate::config::set_disable_pad_shortcuts(false);
        Self {
            flags,
            shortcuts,
            controller,
            pause: GAME_PAUSED_ADDR.swap(0, Ordering::AcqRel),
            until: VISIBLE_UNTIL.swap(0, Ordering::AcqRel),
            title: *STATE.lock().unwrap_or_else(|e| e.into_inner()),
            view: VIEW.lock().unwrap_or_else(|e| e.into_inner()).take(),
        }
    }
}
impl Drop for Restore {
    fn drop(&mut self) {
        *STATE.lock().unwrap_or_else(|e| e.into_inner()) = self.title;
        *VIEW.lock().unwrap_or_else(|e| e.into_inner()) = self.view.take();
        VISIBLE_UNTIL.store(self.until, Ordering::Release);
        GAME_PAUSED_ADDR.store(self.pause, Ordering::Release);
        crate::config::set_disable_pad_shortcuts(self.shortcuts);
        crate::config::set_controller_support_enabled(self.controller);
        for &(flag, old) in &self.flags {
            flag.store(old, Ordering::Release);
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Write {
    Store(Id),
    Take(Id),
    Draw(Id),
    Select(u32),
}

#[derive(Default)]
struct Inventory {
    op: u64,
    args: Vec<u64>,
    tree: Vec<(Id, Item)>,
    carried: u32,
    others: Vec<u32>,
    held: Option<(u32, Id)>,
    writes: Vec<Write>,
    calls: usize,
    amount: u64,
    missing_record: Option<Id>,
    action: bool,
    inventory_override: Option<u64>,
    mounted: bool,
    shooting: bool,
    bad: bool,
}
impl Inventory {
    fn fixture() -> Self {
        let mut m = Self {
            carried: FF50,
            held: Some((FF50, id(6))),
            ..Self::default()
        };
        // Current actor, wardrobe/body, own locker and two independent
        // long guns. Both have a body with a fitted suppressor underneath.
        for (parent, n, hash, slot, on) in [
            (0, 1, 1, 0, true),
            (1, 2, 0x4f31c2d3, 0, true),
            (2, 3, 0x350bcc77, 0, true),
            (3, 4, 0x28b9713f, 0, true),
            (2, 5, LOCKER, 0, true),
            (5, 6, FF50, SAVED, true),
            (6, 7, 0x8b6e8985, 0x3339b2cd, true),
            (7, 8, 0x5af60acd, 0xf169c2c6, true),
            (7, 9, 0x449bb9d2, 0xf169c2c6, false),
            (5, 10, KVGA, SAVED, false),
            (10, 11, 0xe0a915ad, 0x55c29e75, true),
            (11, 12, 0xd0517e67, 0x23b49915, true),
        ] {
            m.tree.push((
                id(parent),
                Item {
                    id: id(n),
                    hash,
                    slot,
                    on,
                    kids: 0,
                },
            ));
        }
        m
    }
    fn carry(&mut self, hash: u32) {
        self.carried = hash;
        self.held = None;
        for (_, row) in &mut self.tree {
            if row.slot == SAVED {
                row.on = row.hash == hash;
            }
        }
    }
    fn record(&self) -> bool {
        let a = &self.args;
        if a.len() != 4 || a[0] != INV || a[1] == 0 {
            return false;
        }
        // SAFETY: the production wrappers pass stack-backed Buf pointers.
        let key = unsafe { (a[1] as *const Id).read_unaligned() };
        let (row, out) = if self.op == 0x3B546F7668FF1710 {
            (self.tree.iter().find(|(_, i)| i.id == key), a[2])
        } else {
            (
                self.tree
                    .iter()
                    .filter(|(p, _)| *p == key)
                    .nth(a[2] as usize),
                a[3],
            )
        };
        let Some((parent, i)) = row else {
            return false;
        };
        if out == 0 {
            return false;
        }
        let w = unsafe { std::slice::from_raw_parts_mut(out as *mut u32, 15) };
        for (k, cell) in [(0, i.id[0]), (2, i.id[1]), (5, parent[0]), (7, parent[1])] {
            w[k] = cell as u32;
            w[k + 1] = (cell >> 32) as u32;
        }
        w[4] = i.hash;
        w[9] = i.slot;
        w[10] = u32::from(i.on);
        w[14] = self.tree.iter().filter(|(p, _)| *p == i.id).count() as u32;
        true
    }
    fn invoke(&mut self) -> *const u64 {
        self.calls += 1;
        let a = &self.args;
        match self.op {
            PRESS if a.as_slice() == [0, OPEN_WHEEL] => {
                return if self.action { &1u64 } else { &0u64 };
            }
            0x6471F11FF69D8A77 if a.is_empty() => return PED.as_ptr(),
            0x20D007B80AB8D37F | 0xAD6886E212DF34E0 if a.is_empty() => return &0u64,
            0xE2DA35F466854298 if a.as_slice() == [PED[0], PED[1], 1, 0, 0] => {
                return if self.mounted { &1u64 } else { &0u64 };
            }
            0x18AFB44582A4E077 if a.as_slice() == PED => return &0u64,
            0x32F80E5ECB9E97D7 if a.as_slice() == PED => {
                return if self.shooting { &1u64 } else { &0u64 };
            }
            0x5C09919CEC2DCB5D if a.as_slice() == PED => {
                return self.inventory_override.as_ref().unwrap_or(&INV);
            }
            0x8B7745B99260A055 if a.as_slice() == PED => return &1u64,
            0xE7A37576779202C1
                if a.len() == 5 && a[0] == INV && a[2] == 0x350bcc77 && a[4] != 0 =>
            unsafe {
                (a[4] as *mut Id).write_unaligned(id(3));
            },
            0x3B546F7668FF1710 | 0xD4C7C4BB3265B7A0 if self.record() => (),
            // A valid read of a deliberately vanished GUID returns false,
            // as distinct from an unrecognised or malformed native call.
            0x3B546F7668FF1710
                if a.len() == 4
                    && a[0] == INV
                    && a[1] != 0
                    && a[2] != 0
                    && a[3] == 0
                    && self.missing_record.is_some()
                    && self.missing_record
                        == Some(unsafe { (a[1] as *const Id).read_unaligned() }) =>
            {
                self.missing_record = None;
                return &0u64;
            }
            0x2BD74AAD0D65E791 if a.len() == 3 && a[..2] == PED => {
                return if a[2] == u64::from(self.carried) || self.others.contains(&(a[2] as u32)) {
                    &1u64
                } else {
                    &0u64
                };
            }
            0x465FE2ABC5781BB4 if a.len() == 5 && a[..2] == PED && a[2] != 0 => unsafe {
                (a[2] as *mut u32).write_unaligned(self.held.map_or(0, |h| h.0));
            },
            0xC498B5E24B6DE1D7 if a.len() == 3 && a[..2] == PED && a[2] != 0 => {
                let Some((_, key)) = self.held else {
                    return &0u64;
                };
                unsafe {
                    (a[2] as *mut Id).write_unaligned(key);
                }
            }
            0xCD94608B80152C74
                if a.len() == 3
                    && a[..2] == PED
                    && items::info(a[2] as u32).is_some_and(|p| p.0 == items::THROW) =>
            {
                return &1234u64;
            }
            0xAA86B93EC62DDFCE if a.as_slice() == [PED[0], PED[1], 1234] => return &self.amount,
            0xAB6883F352096D4D if a.len() == 8 && a[..2] == PED && a[3..] == [1, 0, 0, 0, 0] => {
                self.writes.push(Write::Select(a[2] as u32));
            }
            0xFC28595CA0088AF6 if a.len() == 5 && a[..4] == [PED[0], PED[1], 0, 0] && a[4] != 0 => {
                let block = unsafe { (a[4] as *const [u64; 8]).read_unaligned() };
                if block[1] != 1 || block[2] != 8 || block[5] != a[4] + 64 {
                    self.bad = true;
                    return &0u64;
                }
                let entry = unsafe { (block[5] as *const [u32; 16]).read_unaligned() };
                let gun = unsafe { (entry[3..].as_ptr() as *const Id).read_unaligned() };
                if u64::from(entry[2]) != INV || entry[9] != u32::MAX {
                    self.bad = true;
                }
                match entry[7] {
                    1 => self.writes.push(Write::Store(gun)),
                    2 => self.writes.push(Write::Take(gun)),
                    _ => self.bad = true,
                }
            }
            0xC2A86DC7ED046A01
                if a.len() == 8 && a[..2] == PED && a[2] != 0 && a[3..] == [1, 0, 0, 0, 0] =>
            {
                self.writes
                    .push(Write::Draw(unsafe { (a[2] as *const Id).read_unaligned() }));
            }
            _ => {
                self.bad = true;
                return std::ptr::null();
            }
        }
        &1u64
    }
}
thread_local! {
    static SIM: RefCell<Inventory> = RefCell::new(Inventory::fixture());
}
extern "C" fn init(op: u64) {
    SIM.with_borrow_mut(|s| {
        s.op = op;
        s.args.clear();
    });
}
extern "C" fn push(arg: u64) {
    SIM.with_borrow_mut(|s| s.args.push(arg));
}
extern "C" fn call() -> *const u64 {
    SIM.with_borrow_mut(Inventory::invoke)
}
extern "C" fn wait(_: u32) {
    SIM.with_borrow_mut(|s| s.bad = true);
}
extern "C" fn register(_: usize, _: extern "C" fn()) {}

fn replay(tamper: Option<u64>) {
    let _restore = Restore::begin();
    SIM.with_borrow_mut(|s| *s = Inventory::fixture());
    let api = Api {
        init,
        push,
        call,
        wait,
        register,
        module: 1,
    };
    let mut runner = Runner::default();
    let mut drive = |open: bool, buttons: u16, selected: u32, now: u64| {
        let frame = Frame {
            at: Instant::now(),
            open,
            ped: ACTOR,
            selected,
        };
        runner.drive(&api, frame, Some(buttons), now);
        SIM.with_borrow(|s| assert!(!s.bad, "unexpected native {:016x} at {now}", s.op));
    };
    // Before a click the preview must be visible, read-only and ephemeral.
    drive(true, LB, FF50, 0);
    assert!(hud().is_some_and(|v| v.detail.contains("KVGA-12") && v.hint.contains("←")));
    assert!(!engaged());
    let n = SIM.with_borrow(|s| s.calls);
    drive(true, LB, FF50, 10);
    drive(false, 0, FF50, 20);
    assert!(!hud_visible());
    SIM.with_borrow(|s| {
        assert!(s.writes.is_empty());
        assert_eq!(n, s.calls);
    });
    let snapshot = || {
        [
            wire::parts(&api, INV as u32, id(5), id(6), FF50).unwrap(),
            wire::parts(&api, INV as u32, id(5), id(10), KVGA).unwrap(),
        ]
    };
    let before = snapshot();
    assert_eq!((before[0].len(), before[1].len()), (3, 2));
    drive(true, LB, FF50, 100);
    drive(true, LB | RIGHT, FF50, 120);
    let preview = hud().unwrap();
    assert!(
        engaged() && preview.detail.contains("KVGA-12"),
        "{preview:?}"
    );
    drive(true, LB | RIGHT, FF50, 140);
    drive(false, 0, FF50, 160);
    drive(false, 0, FF50, 330);
    SIM.with_borrow(|s| assert!(s.writes.is_empty()));
    drive(false, 0, FF50, 500);
    drive(false, 0, FF50, 540);
    SIM.with_borrow_mut(|s| {
        assert_eq!(s.writes, [Write::Store(id(6))]);
        s.carry(0);
    });
    drive(false, 0, 0, 560);
    drive(false, 0, 0, 580);
    SIM.with_borrow_mut(|s| {
        assert_eq!(s.writes, [Write::Store(id(6)), Write::Take(id(10))]);
        s.carry(KVGA);
    });
    drive(false, 0, 0, 600);
    drive(false, 0, 0, 630);
    SIM.with_borrow_mut(|s| {
        assert_eq!(
            s.writes,
            [
                Write::Store(id(6)),
                Write::Take(id(10)),
                Write::Draw(id(10))
            ]
        );
        s.held = Some((KVGA, id(10)));
    });
    drive(false, 0, KVGA, 650);
    drive(false, 0, KVGA, 805);
    assert!(engaged());
    if let Some(n) = tamper {
        // Keep the record and part count identical while removing its fitted flag.
        SIM.with_borrow_mut(|s| {
            s.tree.iter_mut().find(|(_, i)| i.id == id(n)).unwrap().1.on = false
        });
    }
    drive(false, 0, KVGA, 860);
    let after = snapshot();
    let result = hud().unwrap();
    assert!(!engaged());
    SIM.with_borrow(|s| {
        assert_eq!(s.writes.len(), 3);
        assert_eq!(s.held, Some((KVGA, id(10))));
        assert!(!s.bad);
    });
    if tamper.is_some() {
        assert_ne!(before, after);
        assert_eq!(result.title, MISMATCH);
        assert_eq!(result.tone, 3);
    } else {
        assert_eq!(before, after);
        assert_eq!(result.title, SUCCESS);
        assert_eq!(result.tone, 2);
    }
}

#[test]
fn l1_live_inventory_frame_replay_checks_both_suppressors() {
    let _guard = crate::TEST_INPUT_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    *CLASSES.lock().unwrap() = vec![(FF50, 2), (KVGA, 2)];
    replay(None);
    replay(Some(8));
    replay(Some(12));
}

#[test]
fn raw_dualsense_tick_replay_missing_first_frame_preview_cancel_and_release() {
    let _guard = crate::TEST_INPUT_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let _restore = Restore::begin();
    let old_flags = (
        crate::RAW_HID_PAD_KIND.swap(crate::PAD_KIND_PLAYSTATION, Ordering::AcqRel),
        crate::RAW_HID_PAD_MASK.load(Ordering::Relaxed),
        crate::RAW_HID_PAD_LAST_MS.load(Ordering::Relaxed),
        POLL.load(Ordering::Relaxed),
        BRIDGE.detached_cam_pad_combo.swap(0, Ordering::AcqRel),
        RAW_UNTIL.swap(0, Ordering::AcqRel),
        FIBER_MS.load(Ordering::Relaxed),
        *FRAME.lock().unwrap(),
    );
    let old_classes = std::mem::replace(&mut *CLASSES.lock().unwrap(), vec![(FF50, 2), (KVGA, 2)]);
    let api = Api {
        init,
        push,
        call,
        wait,
        register,
        module: 1,
    };
    let start = Instant::now();
    let axes = (
        crate::RAW_HID_PAD_RX_BITS.swap(0, Ordering::AcqRel),
        crate::RAW_HID_PAD_RY_BITS.swap(0, Ordering::AcqRel),
    );
    let ms = hook_monotonic_ms() + 100;
    let step = |runner: &mut Runner, t: u64, mask: u32, age: Option<(bool, u64)>| {
        crate::RAW_HID_PAD_MASK.store(mask, Ordering::Release);
        crate::RAW_HID_PAD_LAST_MS.store(crate::monotonic_ms(), Ordering::Release);
        let now = start + Duration::from_millis(t);
        *FRAME.lock().unwrap() = age.map(|(open, lag)| Frame {
            at: now - Duration::from_millis(lag),
            open,
            ped: ACTOR,
            selected: FF50,
        });
        runner.tick_at(&api, now, ms + t);
        SIM.with_borrow(|s| assert!(!s.bad, "unexpected call {:x}", s.op));
    };
    let open = Some((true, 0));
    let closed = Some((false, 0));
    for first in [None, Some((true, 201)), closed] {
        SIM.with_borrow_mut(|s| *s = Inventory::fixture());
        let mut r = Runner::default();
        step(&mut r, 0, 0x600, first);
        assert!(!engaged() && !r.control.blocked && needs_main(1));
        step(&mut r, 55, 0x400, closed);
        step(&mut r, 130, 0x400, open);
        assert!(engaged() && hud().unwrap().detail.contains("KVGA-12"));
        assert!(consumes_raw_horizontal(0x500) && consumes_raw_horizontal(0x600));
        for b in [0x100, 0x400, 0x440, 0x480, 0x700, 0x608] {
            assert!(!consumes_raw_horizontal(b));
        }
        step(&mut r, 155, 0x408, open);
        step(&mut r, 195, 0, closed);
        assert!(!engaged() && !consumes_raw_horizontal(0x600));
        SIM.with_borrow(|s| assert!(s.writes.is_empty()));
    }
    for (action, shown) in [(false, false), (true, false), (true, true), (false, true)] {
        SIM.with_borrow_mut(|s| {
            *s = Inventory::fixture();
            s.action = action;
        });
        let mut r = Runner::default();
        step(&mut r, 0, 0x400, closed);
        step(&mut r, 330, 0x400, closed);
        assert_eq!(r.preview.is_some(), action);
        step(&mut r, 370, 0x500, closed);
        assert!(!engaged());
        if shown {
            step(&mut r, 395, 0x400, open);
        }
        assert_eq!(engaged(), shown);
        step(&mut r, 420, 0, closed);
        assert_eq!(r.settle.is_some(), shown);
        step(&mut r, 600, 0, closed);
        SIM.with_borrow(|s| assert!(s.writes.is_empty()));
        step(&mut r, 770, 0, closed);
        SIM.with_borrow(|s| {
            if shown {
                assert_eq!(s.writes, [Write::Store(id(6))])
            } else {
                assert!(s.writes.is_empty())
            }
        });
        r.cancel(STOP);
    }
    for abort in 0..6 {
        SIM.with_borrow_mut(|s| *s = Inventory::fixture());
        let mut r = Runner::default();
        step(&mut r, 0, 0x400, open);
        assert!(r.preview.is_some() && !engaged());
        step(&mut r, 50, 0x600, open);
        assert!(engaged());
        match abort {
            0 => {
                crate::RAW_HID_PAD_LAST_MS.store(0, Ordering::Release);
                r.tick(&api, start + Duration::from_millis(95));
            }
            1 => {
                GAME_PAUSED_LIVE.store(true, Ordering::Release);
                step(&mut r, 90, 0, closed);
                GAME_PAUSED_LIVE.store(false, Ordering::Release);
            }
            2 => step(&mut r, 90, 0, None),
            3 => step(&mut r, 800, 0, closed),
            4 => step(&mut r, 90, 0x640, open),
            _ => step(&mut r, 350, 0x400, closed),
        }
        assert!(!engaged() && r.settle.is_none());
        SIM.with_borrow(|s| assert!(s.writes.is_empty()));
    }
    SIM.with_borrow_mut(|s| {
        *s = Inventory::fixture();
        s.tree.retain(|(_, item)| item.id != id(10));
    });
    let mut r = Runner::default();
    step(&mut r, 0, 0x400, open);
    assert!(hud().unwrap().detail.contains("spare"));
    step(&mut r, 55, 0, closed);
    SIM.with_borrow(|s| assert!(s.writes.is_empty()));
    crate::RAW_HID_PAD_KIND.store(old_flags.0, Ordering::Release);
    crate::RAW_HID_PAD_MASK.store(old_flags.1, Ordering::Release);
    crate::RAW_HID_PAD_LAST_MS.store(old_flags.2, Ordering::Release);
    POLL.store(old_flags.3, Ordering::Release);
    BRIDGE
        .detached_cam_pad_combo
        .store(old_flags.4, Ordering::Release);
    RAW_UNTIL.store(old_flags.5, Ordering::Release);
    FIBER_MS.store(old_flags.6, Ordering::Release);
    crate::RAW_HID_PAD_RX_BITS.store(axes.0, Ordering::Release);
    crate::RAW_HID_PAD_RY_BITS.store(axes.1, Ordering::Release);
    *FRAME.lock().unwrap() = old_flags.7;
    *CLASSES.lock().unwrap() = old_classes;
}

// Reproduce the user's eligible counts. The hashes are fixtures, since the
// log records model counts rather than a copy of a player's weapon data.
const SHORT: u32 = 0x6370_1876;
fn mixed(first_long: bool) -> Vec<(u32, u8)> {
    let mut sim = Inventory::fixture();
    sim.carry(if first_long { FF50 } else { 0 });
    sim.others.push(SHORT);
    sim.held = Some((SHORT, id(31)));
    let mut table = vec![(FF50, 2), (KVGA, 2)];
    for (i, &hash) in models::HASHES.iter().take(14).enumerate() {
        table.push((hash, 1));
        sim.tree.push((
            id(5),
            Item {
                id: id(31 + i as u64),
                hash,
                slot: SAVED,
                on: i == 0,
                kids: 0,
            },
        ));
    }
    for (i, &hash) in models::HASHES
        .iter()
        .skip(21)
        .filter(|h| **h != FF50 && **h != KVGA)
        .take(26)
        .enumerate()
    {
        table.push((hash, 2));
        sim.tree.push((
            id(5),
            Item {
                id: id(60 + i as u64),
                hash,
                slot: SAVED,
                on: false,
                kids: 0,
            },
        ));
    }
    assert_eq!(table.len(), 42);
    SIM.with_borrow_mut(|s| *s = sim);
    table
}

#[test]
fn radial_1440p_first_and_second_long_never_store_the_sidearm() {
    let _guard = crate::TEST_INPUT_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let tmp = tempfile::tempdir().unwrap();
    let mut state = crate::menu::MenyooState::new_in_dir(tmp.path().to_owned());
    state.is_open = false;
    state.toasts.clear();
    let mut renderer = crate::render::MenyooRenderer::new();
    renderer.set_surface_dims(2560, 1440, 1920);
    let _restore = Restore::begin();
    let old = (
        *FRAME.lock().unwrap(),
        crate::RAW_HID_PAD_LAST_MS.load(Ordering::Relaxed),
        crate::RAW_HID_PAD_KIND.swap(crate::PAD_KIND_PLAYSTATION, Ordering::AcqRel),
        crate::RAW_HID_PAD_MASK.load(Ordering::Relaxed),
        crate::RAW_HID_PAD_RX_BITS.load(Ordering::Relaxed),
        crate::RAW_HID_PAD_RY_BITS.load(Ordering::Relaxed),
        BRIDGE.detached_cam_pad_combo.swap(0, Ordering::AcqRel),
        POLL.load(Ordering::Relaxed),
        FIBER_MS.load(Ordering::Relaxed),
        RAW_UNTIL.load(Ordering::Relaxed),
    );
    let old_classes = CLASSES.lock().unwrap().clone();
    let api = Api {
        init,
        push,
        call,
        wait,
        register,
        module: 1,
    };
    let start = Instant::now();
    // Reset the simulated time origin on each new gesture. Rendering all
    // catalog cards can outlast an earlier gesture's 120ms mask window.
    let ms = std::cell::Cell::new(hook_monotonic_ms());
    let render = |renderer: &mut crate::render::MenyooRenderer, label: &str| {
        renderer.render(&state);
        let mut pixels = vec![];
        for y in 1200..1410 {
            for x in 790..1770 {
                pixels.extend(renderer.canvas.pixels[y * 2560 + x].to_le_bytes());
            }
        }
        assert!(
            pixels.iter().filter(|b| **b != 0).count() > 120_000,
            "no panel {label}"
        );
        pixels
    };
    let step = |r: &mut Runner, ms_offset: u64, mask: u32, stick: (f32, f32), selected: u32| {
        crate::RAW_HID_PAD_RX_BITS.store(stick.0.to_bits(), Ordering::Relaxed);
        crate::RAW_HID_PAD_RY_BITS.store(stick.1.to_bits(), Ordering::Relaxed);
        crate::RAW_HID_PAD_MASK.store(mask, Ordering::Release);
        crate::RAW_HID_PAD_LAST_MS.store(crate::monotonic_ms(), Ordering::Release);
        let at = start + Duration::from_millis(ms_offset);
        *FRAME.lock().unwrap() = Some(Frame {
            at,
            open: mask & 0x400 != 0,
            ped: ACTOR,
            selected,
        });
        if ms_offset == 0 {
            ms.set(hook_monotonic_ms());
        }
        r.tick_at(&api, at, ms.get() + ms_offset);
        SIM.with_borrow(|s| assert!(!s.bad, "unexpected native {:x}", s.op));
    };
    let neutral = (0., 0.);
    for (slot, xy) in [("9:00", (-1., 0.)), ("6:00", (0., -1.))] {
        for second in [false, true] {
            *CLASSES.lock().unwrap() = mixed(second);
            let mut r = Runner::default();
            step(&mut r, 0, 0x400, (0., 1.), SHORT);
            let short = hud().unwrap();
            let short_cards = r.preview.as_ref().unwrap().shelf.entries(1);
            let named = models::HASHES
                .iter()
                .take(14)
                .map(|&hash| variants::names(hash).count())
                .sum::<usize>();
            assert_eq!(short_cards.len(), 14 + named);
            assert_eq!(
                short_cards
                    .iter()
                    .filter(|c| valid_id(c.gun.id) && !c.gun.worn)
                    .count(),
                13
            );
            assert_eq!(short_cards.iter().filter(|c| c.gun.worn).count(), 1);
            assert_eq!(short_cards[0].gun.hash, 0x29EB_8AE0);
            assert!(
                short.title.contains("Sidearm")
                    && short.title.contains(&format!("1/{}", 14 + named))
            );
            let card = render(&mut renderer, "short");
            step(&mut r, 30, 0x400, xy, SHORT);
            let preview = hud().unwrap();
            assert!(
                preview.title.contains(slot)
                    && preview.title.contains("Long gun")
                    && !preview.title.contains("Sidearm"),
                "{preview:?}"
            );
            let shown = &r.preview.as_ref().unwrap().shelf.cards;
            assert!(preview.title.contains(&format!("1/{}", shown.len())));
            assert_eq!(
                shown
                    .iter()
                    .map(|c| c.gun.hash)
                    .collect::<std::collections::BTreeSet<_>>()
                    .len(),
                28
            );
            assert_eq!(preview.candidate, Some(KVGA));
            step(&mut r, 70, 0x600, xy, SHORT);
            step(&mut r, 90, 0x400, xy, SHORT);
            let pick = hud().unwrap();
            assert_eq!(pick.candidate, Some(KVGA));
            assert!(
                pick.title
                    .contains(if second { "Auto" } else { "Fill slot" })
            );
            if second {
                assert!(consumes_raw_horizontal(0x480));
                step(&mut r, 120, 0x480, xy, SHORT);
                assert!(hud().unwrap().title.contains("Fill slot"));
                step(&mut r, 130, 0x400, xy, SHORT);
                SIM.with_borrow_mut(|s| s.held = Some((FF50, id(6))));
            }
            let candidate = render(&mut renderer, if second { "second" } else { "first" });
            assert!(card.iter().zip(&candidate).filter(|(l, r)| l != r).count() > 12000);
            SIM.with_borrow(|s| assert!(s.writes.is_empty()));
            let fallback = if second { FF50 } else { SHORT };
            step(&mut r, 150, 0, neutral, fallback);
            step(&mut r, 320, 0, neutral, fallback);
            SIM.with_borrow(|s| assert!(s.writes.is_empty()));
            step(&mut r, 480, 0, neutral, fallback);
            SIM.with_borrow_mut(|s| {
                assert_eq!(s.writes, [Write::Take(id(10))]);
                s.others.push(KVGA);
                s.tree
                    .iter_mut()
                    .find(|(_, item)| item.id == id(10))
                    .unwrap()
                    .1
                    .on = true;
            });
            step(&mut r, 510, 0, neutral, fallback);
            SIM.with_borrow_mut(|s| {
                assert_eq!(s.writes, [Write::Take(id(10)), Write::Draw(id(10))]);
                s.held = Some((KVGA, id(10)));
            });
            step(&mut r, 530, 0, neutral, KVGA);
            step(&mut r, 730, 0, neutral, KVGA);
            assert!(!engaged());
            assert_eq!(hud().unwrap().title, "Empty slot filled");
            SIM.with_borrow(|s| {
                assert!(s.others.contains(&SHORT));
                assert_eq!(s.writes.len(), 2);
                if second {
                    assert_eq!(s.carried, FF50);
                }
            });
        }
    }
    // Empty hand after release vs a confirmed carried same-class weapon:
    // automatic fills are take-only and a real occupied slot remains swappable.
    for scenario in 0..5 {
        *CLASSES.lock().unwrap() = mixed(scenario != 4);
        let mut r = Runner::default();
        if scenario == 2 {
            SIM.with_borrow_mut(|s| {
                s.tree.push((
                    id(5),
                    Item {
                        id: id(97),
                        hash: FF50,
                        slot: 0x1D2757A5,
                        on: true,
                        kids: 0,
                    },
                ))
            });
        }
        if scenario == 3 {
            SIM.with_borrow_mut(|s| s.others.push(0x298d_4e30));
        }
        let xy = (-1., 0.);
        step(&mut r, 0, 0x400, xy, SHORT);
        step(&mut r, 35, 0x600, xy, SHORT);
        step(&mut r, 55, 0x400, xy, SHORT);
        let final_hash = match scenario {
            1 => {
                SIM.with_borrow_mut(|s| s.held = Some((FF50, id(6))));
                FF50
            }
            4 => {
                SIM.with_borrow_mut(|s| s.held = Some((0x29eb_8ae0, id(32))));
                0x29eb_8ae0
            }
            _ => {
                SIM.with_borrow_mut(|s| s.held = None);
                0
            }
        };
        for t in [90, 260, 450, 800] {
            step(&mut r, t, 0, neutral, final_hash);
        }
        SIM.with_borrow(|s| match scenario {
            0 => assert_eq!(s.writes, [Write::Take(id(10))]),
            1 => assert_eq!(s.writes, [Write::Store(id(6))]),
            _ => assert!(s.writes.is_empty(), "scenario {scenario}: {:?}", s.writes),
        });
        r.cancel(STOP);
    }
    // Both long positions expose the whole inventory, including all seven
    // sniper families, all named variants, carried pieces and unavailable cards.
    const SCOPE: [u32; 7] = [
        FF50, 0x2F824957, 0x13A8DC79, 0x3DB03763, 0xC4E9D4ED, 0x5694B416, 0xE685E32F,
    ];
    let setup_snipers = |carried: bool| {
        let mut list = mixed(carried);
        for &h in &SCOPE {
            if !list.iter().any(|r| r.0 == h) {
                list.push((h, 2));
            }
        }
        *CLASSES.lock().unwrap() = list;
        SIM.with_borrow_mut(|s| {
            for (p, n, hash, slot, on) in [
                (5, 160, FF50, SAVED, true),
                (160, 161, 0x811509A3, 0x3339B2CD, true),
                (5, 162, FF50, 0xB0D77466, true),
            ] {
                s.tree.push((
                    id(p),
                    Item {
                        id: id(n),
                        hash,
                        slot,
                        on,
                        kids: 0,
                    },
                ));
            }
            // Stale equipped flags must not win over actual carry and hand.
            s.tree.retain(|(_, r)| r.hash != SCOPE[4]);
            if let Some((_, r)) = s.tree.iter_mut().find(|(_, r)| r.hash == SCOPE[2]) {
                r.slot = 0xB0D77466;
            }
        });
    };
    for xy in [(-1., 0.), (0., -1.)] {
        setup_snipers(false);
        let mut r = Runner::default();
        step(&mut r, 0, 0x400, xy, SHORT);
        let cards = &r.preview.as_ref().unwrap().shelf.cards;
        assert_eq!(
            cards
                .iter()
                .filter(|c| variants::sniper(c.gun.hash) && c.variant.is_some())
                .count(),
            16
        );
        for &h in &SCOPE {
            assert!(cards.iter().any(|c| c.gun.hash == h && c.variant.is_none()));
        }
        assert!(
            cards
                .iter()
                .any(|c| c.gun.hash == SCOPE[4] && c.blocked == Some("Unowned"))
        );
        assert!(!cards.iter().any(|c| c.gun.id == id(162)));
        let total = cards.len();
        let mut visited = std::collections::BTreeSet::new();
        for i in 0..total {
            step(&mut r, 10 + 20 * i as u64, 0x500, xy, SHORT);
            let b = r.browse.as_ref().unwrap();
            let card = b.card(2).unwrap();
            assert!(visited.insert(b.index[1].unwrap()));
            if i < 7 {
                assert_eq!(card.gun.hash, SCOPE[i]);
                assert!(hud().unwrap().title.contains("Sniper"));
                if i == 0 {
                    render(&mut renderer, "ff50");
                }
                if i == 4 {
                    render(&mut renderer, "missing");
                }
            }
            if card.variant == Some("Island Poacher FF-50") {
                assert_eq!(card.gun.id, id(160));
                assert_eq!(card.blocked, None);
                assert_eq!(hud().unwrap().variant, card.variant);
                render(&mut renderer, "poacher");
            }
            step(&mut r, 20 + 20 * i as u64, 0x400, xy, SHORT);
        }
        assert_eq!(visited.len(), total);
        r.cancel(STOP);
        SIM.with_borrow(|s| assert!(s.writes.is_empty()));
    }
    // Pick the duplicated FF-50 variant by exact GUID. A take must be
    // acknowledged before drawing. A different sibling must never pass.
    for fault in 0..6 {
        setup_snipers(false);
        let mut r = Runner::default();
        let xy = (0., -1.);
        step(&mut r, 0, 0x400, xy, SHORT);
        let b = r.preview.as_ref().unwrap();
        let index = b
            .shelf
            .cards
            .iter()
            .rev()
            .position(|c| match fault {
                1 => c.gun.hash == SCOPE[4] && c.blocked == Some("Unowned"),
                2 => c.blocked == Some("Catalog only"),
                _ => c.gun.id == id(160),
            })
            .unwrap();
        for i in 0..=index as u64 {
            step(&mut r, 10 + i * 20, 0x500, xy, SHORT);
            step(&mut r, 20 + i * 20, 0x400, xy, SHORT);
        }
        if fault == 3 {
            SIM.with_borrow_mut(|s| {
                s.tree.retain(|(_, r)| r.id != id(160));
                s.missing_record = Some(id(160));
            });
        }
        if fault == 5 {
            SIM.with_borrow_mut(|s| {
                s.tree.iter_mut().find(|x| x.1.id == id(161)).unwrap().1.on = false
            });
        }
        let t = 40 + index as u64 * 20;
        step(&mut r, t, 0, neutral, SHORT);
        step(&mut r, t + 330, 0, neutral, SHORT);
        if (1..=3).contains(&fault) || fault == 5 {
            SIM.with_borrow(|s| assert!(s.writes.is_empty() && s.missing_record.is_none()));
            if matches!(fault, 3 | 5) {
                assert_eq!(hud().unwrap().title, "Unique variant changed");
            }
            assert!(!engaged());
            continue;
        }
        SIM.with_borrow_mut(|s| {
            assert_eq!(s.writes, [Write::Take(id(160))]);
            s.others.push(FF50);
            if fault == 4 {
                s.held = Some((FF50, id(6)));
            }
        });
        step(&mut r, t + 350, 0, neutral, SHORT);
        if fault == 4 {
            SIM.with_borrow(|s| assert_eq!(s.writes, [Write::Take(id(160))]));
            assert!(!engaged() && hud().unwrap().title != "Empty slot filled");
            continue;
        }
        SIM.with_borrow_mut(|s| {
            assert_eq!(s.writes, [Write::Take(id(160)), Write::Draw(id(160))]);
            s.held = Some((FF50, id(160)));
        });
        step(&mut r, t + 375, 0, neutral, FF50);
        step(&mut r, t + 600, 0, neutral, FF50);
        assert_eq!(hud().unwrap().title, "Empty slot filled");
        assert!(!engaged());
    }
    // Swap out an identified gun for a specific FF-50 with a sibling and a
    // trunk copy. Ensure neither of those other records becomes the target.
    for stale in [false, true] {
        setup_snipers(false);
        SIM.with_borrow_mut(|s| {
            s.carried = KVGA;
            s.held = Some((KVGA, id(10)));
        });
        let mut r = Runner::default();
        let xy = (-1., 0.);
        step(&mut r, 0, 0x400, xy, KVGA);
        step(&mut r, 30, 0x500, xy, KVGA);
        assert_eq!(hud().unwrap().candidate, Some(FF50));
        if stale {
            SIM.with_borrow_mut(|s| s.tree.retain(|(_, g)| g.id != id(160)));
        }
        step(&mut r, 60, 0, neutral, KVGA);
        step(&mut r, 220, 0, neutral, KVGA);
        step(&mut r, 390, 0, neutral, KVGA);
        if stale {
            SIM.with_borrow(|s| assert!(s.writes.is_empty()));
            assert!(!engaged());
            continue;
        }
        SIM.with_borrow_mut(|s| {
            assert_eq!(s.writes, [Write::Store(id(10))]);
            s.carried = 0;
            s.held = None;
        });
        step(&mut r, 425, 0, neutral, 0);
        SIM.with_borrow_mut(|s| {
            assert_eq!(s.writes.last(), Some(&Write::Take(id(6))));
            s.carried = FF50;
        });
        step(&mut r, 450, 0, neutral, 0);
        SIM.with_borrow_mut(|s| {
            assert_eq!(
                s.writes,
                [Write::Store(id(10)), Write::Take(id(6)), Write::Draw(id(6))]
            );
            s.held = Some((FF50, id(6)));
        });
        step(&mut r, 470, 0, neutral, FF50);
        step(&mut r, 670, 0, neutral, FF50);
        assert_eq!(hud().unwrap().title, SUCCESS);
    }
    // Already-carried long gun is drawn directly. Never send a locker request.
    *CLASSES.lock().unwrap() = mixed(true);
    let mut r = Runner::default();
    step(&mut r, 0, 0x400, (-1., 0.), SHORT);
    step(&mut r, 25, 0x500, (-1., 0.), SHORT);
    assert!(hud().unwrap().title.contains("Carried"));
    step(&mut r, 55, 0, neutral, SHORT);
    step(&mut r, 397, 0, neutral, SHORT);
    SIM.with_borrow_mut(|s| {
        assert_eq!(s.writes, [Write::Draw(id(6))]);
        s.held = Some((FF50, id(6)));
    });
    step(&mut r, 425, 0, neutral, FF50);
    step(&mut r, 625, 0, neutral, FF50);
    assert_eq!(hud().unwrap().title, "Weapon equipped");
    // The same suppressed rifle and sidearm stay on the body while we use the
    // right, lower-left and upper-left positions. No grant or remove opcode
    // exists on this mock. An unexpected opcode fails the replay immediately.
    const KNIFE: u32 = 0x4969611C;
    const BATON: u32 = 0x304358ED;
    const BAT: u32 = 0x29E48687;
    const WRENCH: u32 = 0x2ADA4BA0;
    const FRAG: u32 = 0xC24E18BF;
    const FLASH: u32 = 0x82ACE2D4;
    let setup = |knife: bool| {
        *CLASSES.lock().unwrap() = mixed(true);
        SIM.with_borrow_mut(|s| {
            s.others.extend([BAT, WRENCH, FRAG, FLASH]);
            s.amount = 2;
            if knife {
                s.others.push(KNIFE);
            }
            for (idx, hash, slot, on) in [
                (120, KNIFE, SAVED, knife),
                (121, BATON, SAVED, false),
                (122, BAT, 0x1D2757A5, true),
                (123, WRENCH, 0x2AE8F328, true),
                (124, 0x517AB3F0, SAVED, false),
            ] {
                s.tree.push((
                    id(5),
                    Item {
                        id: id(idx),
                        hash,
                        slot,
                        on,
                        kids: 0,
                    },
                ));
            }
        });
    };
    let club = (1., 0.);
    let melee = (-0.7, -0.7);
    let thrown = (-0.7, 0.7);
    for (label, xy, hash, edge, dir) in [
        ("bat", club, BAT, 0x600, "3:00"),
        ("wrench", club, WRENCH, 0x500, "3:00"),
        ("grenade", thrown, FRAG, 0x600, "10:30"),
        ("flash", thrown, FLASH, 0x500, "10:30"),
        ("knife", melee, KNIFE, 0x600, "7:30"),
    ] {
        setup(true);
        let mut r = Runner::default();
        step(&mut r, 0, 0x400, xy, SHORT);
        step(&mut r, 30, edge, xy, SHORT);
        let choice = hud().unwrap();
        assert_eq!(choice.candidate, Some(hash));
        assert!(
            choice.title.contains(dir)
                && choice
                    .title
                    .contains(if xy == club { "/26 " } else { "/2 " }),
            "{choice:?}"
        );
        render(&mut renderer, label);
        assert!(!CAN_ADD.load(Ordering::Acquire));
        step(&mut r, 60, 0x400, xy, SHORT);
        step(&mut r, 80, 0, neutral, SHORT);
        step(&mut r, 240, 0, neutral, SHORT);
        SIM.with_borrow(|s| assert!(s.writes.is_empty()));
        step(&mut r, 410, 0, neutral, SHORT);
        SIM.with_borrow_mut(|s| {
            assert_eq!(
                s.writes,
                [if hash == KNIFE {
                    Write::Draw(id(120))
                } else {
                    Write::Select(hash)
                }]
            );
            s.held = Some((hash, if hash == KNIFE { id(120) } else { id(0) }));
        });
        step(&mut r, 430, 0, neutral, hash);
        step(&mut r, 630, 0, neutral, hash);
        assert_eq!(hud().unwrap().title, "Weapon equipped");
        assert!(!engaged());
        SIM.with_borrow(|s| {
            assert_eq!(s.writes.len(), 1);
            assert_eq!(s.amount, 2);
            assert!(
                s.others.contains(&KNIFE) && s.others.contains(&SHORT) && s.others.contains(&FRAG)
            );
            assert_eq!(s.carried, FF50);
        });
    }
    // L1-up received together with a new wedge or diagonal must not
    // dispatch a stale store. 4:30 also returns the hat to the game.
    for (xy, mask) in [
        ((0.7, -0.7), 0),
        (club, 0),
        (thrown, 0),
        (melee, 0x280),
        (melee, 0x180),
    ] {
        setup(true);
        let mut r = Runner::default();
        step(&mut r, 0, 0x400, melee, SHORT);
        step(&mut r, 30, 0x500, melee, SHORT);
        assert!(engaged());
        step(&mut r, 70, mask, xy, SHORT);
        step(&mut r, 410, 0, neutral, SHORT);
        assert!(!engaged());
        SIM.with_borrow(|s| assert!(s.writes.is_empty()));
    }
    setup(true);
    let mut r = Runner::default();
    step(&mut r, 0, 0x400, club, SHORT);
    assert!(consumes_raw_horizontal(0x600));
    step(&mut r, 30, 0x400, (0.7, -0.7), SHORT);
    assert!(!consumes_raw_horizontal(0x600));
    step(&mut r, 50, 0x600, (0.7, -0.7), SHORT);
    assert!(!engaged());
    step(&mut r, 70, 0, neutral, SHORT);
    SIM.with_borrow(|s| assert!(s.writes.is_empty()));
    // A temporary bat alone is not proof that a second mount is free.
    setup(false);
    let mut r = Runner::default();
    step(&mut r, 0, 0x400, melee, SHORT);
    step(&mut r, 30, 0x500, melee, SHORT);
    step(&mut r, 70, 0, neutral, SHORT);
    step(&mut r, 410, 0, neutral, SHORT);
    SIM.with_borrow(|s| assert!(s.writes.is_empty()));
    assert_eq!(hud().unwrap().title, "Carried melee weapon kept");
    // Empty personal blade slot vs. an existing knife with a bat alongside it.
    for occupied in [false, true] {
        setup(occupied);
        if !occupied {
            SIM.with_borrow_mut(|s| s.others.retain(|h| *h != BAT && *h != WRENCH));
        }
        let mut r = Runner::default();
        step(&mut r, 0, 0x400, melee, SHORT);
        step(&mut r, 30, 0x500, melee, SHORT);
        assert_eq!(hud().unwrap().candidate, Some(BATON));
        render(&mut renderer, "baton");
        step(&mut r, 70, 0, neutral, SHORT);
        step(&mut r, 410, 0, neutral, SHORT);
        if occupied {
            SIM.with_borrow_mut(|s| {
                assert_eq!(s.writes, [Write::Store(id(120))]);
                s.others.retain(|&v| v != KNIFE);
                s.tree.iter_mut().find(|x| x.1.id == id(120)).unwrap().1.on = false;
            });
            step(&mut r, 425, 0, neutral, SHORT);
        }
        SIM.with_borrow_mut(|s| {
            assert_eq!(s.writes.last(), Some(&Write::Take(id(121))));
            s.others.push(BATON);
            s.tree.iter_mut().find(|x| x.1.id == id(121)).unwrap().1.on = true;
        });
        step(&mut r, 445, 0, neutral, SHORT);
        SIM.with_borrow_mut(|s| {
            assert_eq!(s.writes.last(), Some(&Write::Draw(id(121))));
            assert_eq!(s.writes.len(), if occupied { 3 } else { 2 });
            s.held = Some((BATON, id(121)));
        });
        step(&mut r, 460, 0, neutral, BATON);
        step(&mut r, 660, 0, neutral, BATON);
        assert_eq!(hud().unwrap().title, "Weapon equipped");
        SIM.with_borrow(|s| {
            assert!(
                (s.others.contains(&BAT) == occupied)
                    && s.others.contains(&FRAG)
                    && s.others.contains(&SHORT)
            )
        });
    }
    // The short-gun override must not put the occupied top slot away when
    // adding a second handgun via the 1:30 position.
    setup(true);
    let mut r = Runner::default();
    let upper = (0.7, 0.7);
    step(&mut r, 0, 0x400, upper, SHORT);
    step(&mut r, 30, 0x600, upper, SHORT);
    assert!(hud().unwrap().title.contains("1:30 · Sidearm"));
    let pick = hud().unwrap().candidate.unwrap();
    step(&mut r, 60, 0x480, upper, SHORT);
    assert!(hud().unwrap().title.contains("Fill slot"));
    render(&mut renderer, "secondary");
    step(&mut r, 70, 0x400, upper, SHORT);
    step(&mut r, 90, 0, neutral, SHORT);
    step(&mut r, 430, 0, neutral, SHORT);
    SIM.with_borrow_mut(|s| {
        assert_eq!(s.writes, [Write::Take(id(32))]);
        s.others.push(pick);
        s.tree.iter_mut().find(|x| x.1.id == id(32)).unwrap().1.on = true;
    });
    step(&mut r, 460, 0, neutral, SHORT);
    SIM.with_borrow_mut(|s| s.held = Some((pick, id(32))));
    step(&mut r, 490, 0, neutral, pick);
    step(&mut r, 690, 0, neutral, pick);
    assert_eq!(hud().unwrap().title, "Empty slot filled");
    SIM.with_borrow(|s| assert_eq!(s.writes, [Write::Take(id(32)), Write::Draw(id(32))]));
    // A unique saved bat can be drawn into a vacant slot, never over a blade.
    for has_blade in [true, false] {
        setup(has_blade);
        SIM.with_borrow_mut(|s| {
            s.others.retain(|h| *h != BAT && *h != WRENCH);
            let bat = &mut s.tree.iter_mut().find(|x| x.1.id == id(122)).unwrap().1;
            bat.slot = SAVED;
            bat.on = false;
        });
        let mut r = Runner::default();
        step(&mut r, 0, 0x400, club, SHORT);
        step(&mut r, 30, 0x600, club, SHORT);
        step(&mut r, 70, 0, neutral, SHORT);
        step(&mut r, 410, 0, neutral, SHORT);
        if has_blade {
            SIM.with_borrow(|s| assert!(s.writes.is_empty()));
        } else {
            SIM.with_borrow_mut(|s| {
                assert_eq!(s.writes, [Write::Take(id(122))]);
                s.others.push(BAT);
                s.tree.iter_mut().find(|x| x.1.id == id(122)).unwrap().1.on = true;
            });
            step(&mut r, 440, 0, neutral, SHORT);
            SIM.with_borrow_mut(|s| s.held = Some((BAT, id(122))));
            step(&mut r, 470, 0, neutral, BAT);
            step(&mut r, 670, 0, neutral, BAT);
            assert_eq!(hud().unwrap().title, "Weapon equipped");
            SIM.with_borrow(|s| assert_eq!(s.writes, [Write::Take(id(122)), Write::Draw(id(122))]));
        }
    }
    // Cancellation, tab switch, vanished throwable, empty, changed ammo, no acknowledgment.
    for scenario in 0..6 {
        setup(true);
        let mut r = Runner::default();
        step(&mut r, 0, 0x400, thrown, SHORT);
        step(&mut r, 30, 0x600, thrown, SHORT);
        match scenario {
            0 => step(&mut r, 50, 0x408, thrown, SHORT),
            1 => step(&mut r, 50, 0x440, thrown, SHORT),
            2 => SIM.with_borrow_mut(|s| s.others.retain(|&h| h != FRAG)),
            3 => SIM.with_borrow_mut(|s| s.amount = 0),
            _ => (),
        }
        step(&mut r, 70, 0, neutral, SHORT);
        step(&mut r, 410, 0, neutral, SHORT);
        if scenario == 4 {
            SIM.with_borrow_mut(|s| {
                s.amount = 1;
                s.held = Some((FRAG, id(0)));
            });
        }
        for t in (440..=3440).step_by(250) {
            step(&mut r, t, 0, neutral, FRAG);
        }
        assert!(!engaged());
        assert!(hud().is_none_or(|h| h.title != "Weapon equipped"));
        SIM.with_borrow(|s| assert_eq!(s.writes.len(), usize::from(scenario >= 4)));
    }
    // Moving to any other wedge cannot dispatch a stale candidate.
    for xy in [
        (-0.7, -0.7),
        (1., 0.),
        (0.8, -0.8),
        (-0.7, 0.7),
        (0.7, 0.7),
        (0., 1.),
    ] {
        *CLASSES.lock().unwrap() = mixed(false);
        let mut r = Runner::default();
        step(&mut r, 0, 0x400, (-1., 0.), SHORT);
        step(&mut r, 30, 0x600, (-1., 0.), SHORT);
        assert!(engaged());
        step(&mut r, 50, 0x400, xy, SHORT);
        assert!(!engaged());
        step(&mut r, 80, 0, neutral, SHORT);
        step(&mut r, 400, 0, neutral, SHORT);
        SIM.with_borrow(|s| assert!(s.writes.is_empty()));
    }
    *FRAME.lock().unwrap() = old.0;
    crate::RAW_HID_PAD_LAST_MS.store(old.1, Ordering::Release);
    crate::RAW_HID_PAD_KIND.store(old.2, Ordering::Release);
    crate::RAW_HID_PAD_MASK.store(old.3, Ordering::Release);
    crate::RAW_HID_PAD_RX_BITS.store(old.4, Ordering::Release);
    crate::RAW_HID_PAD_RY_BITS.store(old.5, Ordering::Release);
    BRIDGE
        .detached_cam_pad_combo
        .store(old.6, Ordering::Release);
    POLL.store(old.7, Ordering::Release);
    FIBER_MS.store(old.8, Ordering::Release);
    RAW_UNTIL.store(old.9, Ordering::Release);
    *CLASSES.lock().unwrap() = old_classes;
}

#[path = "blunt_tests.rs"]
mod blunt_tests;
#[path = "grant_tests.rs"]
mod grant_tests;

#[path = "melee_tests.rs"]
mod melee_tests;
#[test]
fn wheel_grant_coverage_and_eligibility() {
    let api = Api {
        init: init,
        push: push,
        call: call,
        wait: wait,
        register: register,
        module: 0,
    };
    let live = Live {
        api: &api,
        ped: [1, 2],
    };
    let mut count = 0;
    for class in [1, 2] {
        let mut shelf = catalog::Shelf::default();
        let table = models::HASHES
            .iter()
            .map(|&h| (h, class))
            .collect::<Vec<_>>();
        catalog::longs(&live, 7, &[], &table, &mut vec![], Some(&mut shelf), None);
        let entries = shelf.entries(class);
        assert_eq!(entries.len(), 56 + 121);
        for card in entries {
            assert!(card.grants(), "{} {:?}", card.gun.name, card.variant);
            assert_eq!(card.lock_reason(), None);
            assert_eq!(card.gun.class, class);
            assert!(!valid_id(card.gun.id));
            count += 1;
        }
    }
    assert_eq!(count, 354);
}

#[test]
fn controller_opt_out_blocks_wheel_and_passes_the_hat_through() {
    let _guard = crate::TEST_INPUT_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let _restore = Restore::begin();
    let old = RAW_UNTIL.swap(u64::MAX, Ordering::AcqRel);
    assert!(allowed() && consumes_raw_horizontal(0x500));
    crate::config::set_controller_support_enabled(false);
    assert!(!allowed() && !consumes_raw_horizontal(0x500));
    crate::config::set_controller_support_enabled(true);
    crate::config::set_disable_pad_shortcuts(true);
    assert!(!allowed() && !consumes_raw_horizontal(0x500));
    RAW_UNTIL.store(old, Ordering::Release);
}
