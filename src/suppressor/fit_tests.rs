use super::*;
const KV: u32 = 0x62315124;
fn item(h: u32, s: u32, on: bool) -> Item {
    Item {
        id: [h as u64, 11],
        hash: h,
        slot: s,
        on,
        kids: 0,
    }
}
#[test]
fn suppressor_catalog() {
    use std::collections::HashSet;
    assert_eq!(TABLE.len(), 69);
    assert_eq!(
        TABLE.iter().map(|f| f.gun).collect::<HashSet<_>>().len(),
        42
    );
    assert_eq!(
        TABLE.iter().map(|f| f.part).collect::<HashSet<_>>().len(),
        53
    );
    assert_eq!(choose(0x5595784F, &[]), Err(2));
    for &f in TABLE {
        assert_ne!(f.body, 0);
        assert_ne!(f.root, 0);
        let mut parts = vec![];
        if f.needs != 0 {
            assert_eq!(plan(f, &parts), Err(13));
            parts.push(item(f.needs, f.barrel, true));
        }
        assert_eq!(plan(f, &parts), Ok(Plan::Add));
        let mut p = item(f.part, f.slot, false);
        parts.push(p);
        assert_eq!(choose(f.gun, &parts), Ok(f));
        assert_eq!(plan(f, &parts), Ok(Plan::Wear(p.id)));
        p.on = true;
        *parts.last_mut().unwrap() = p;
        assert_eq!(plan(f, &parts), Ok(Plan::Check(p.id)));
        parts.push(p);
        assert_eq!(plan(f, &parts), Ok(Plan::Check(p.id)));
    }
}
#[test]
fn suppressor_kvga() {
    let f = choose(KV, &[]).unwrap();
    assert_eq!(
        (f.part, f.slot, f.root, f.body),
        (0xD0517E67, 0x23B49915, 0x55C29E75, 0xE0A915AD)
    );
    let mut gun = item(KV, 0x7A78C04D, true);
    let other = item(KV, 0x2AE8F328, false);
    assert_eq!(carried(&[other, gun], KV, None).unwrap().slot, gun.slot);
    gun.on = false;
    let other = Item {
        id: guid(12),
        ..other
    };
    assert_eq!(carried(&[other, gun], KV, None).unwrap_err(), 37);
    let p = item(f.part, f.slot, true);
    let choke = item(0xD2E3FFEC, f.slot, true);
    assert_eq!(plan(f, &[choke, p]), Ok(Plan::Clear(choke.id)));
    assert_eq!(plan(f, &[item(f.part, 123, true), choke]), Ok(Plan::Add));
    for wrong in [0xACC192B1, 0xC7EAA549, 0x7149C682] {
        assert_eq!(plan(f, &[item(wrong, f.slot, true)]), Ok(Plan::Add));
    }
}
// The native simulator keeps both words of every identifier. In particular the
// parent GUID starts at byte 20, halfway through a VM return cell.
fn guid(n: u64) -> Id {
    if n == 0 {
        [0, 0]
    } else {
        [0xFEDC_1234_8000_0000 | n, 0xCDEF_4321_9000_0000 | (n << 4)]
    }
}
#[derive(Default)]
struct Sim {
    hash: u64,
    args: Vec<u64>,
    tree: Vec<(Id, Item)>,
    calls: Vec<(Id, u64)>,
    held: u32,
    script_guid: Option<Id>,
    mission: bool,
    bad_entity: bool,
    by_guid: Vec<Id>,
    refresh: usize,
    redraw_test: bool,
    vehicle: bool,
    changes: Vec<u32>,
    frames: u32,
    switch: Option<u32>,
    bookings: usize,
    pending: Option<(Id, Item)>,
}
static TEST_PED: Id = [0xABC0_DEFA_0000_0000, 0x1234_5678_FEDC_BA98];
thread_local! {static SIM:std::cell::RefCell<Sim>=Default::default();}
extern "C" fn init(h: u64) {
    SIM.with_borrow_mut(|s| {
        s.hash = h;
        s.args.clear()
    })
}
extern "C" fn push(a: u64) {
    SIM.with_borrow_mut(|s| s.args.push(a))
}
extern "C" fn call() -> *const u64 {
    SIM.with_borrow_mut(|s| unsafe {
        let a = &s.args;
        match s.hash {
            0x6471F11FF69D8A77 => return TEST_PED.as_ptr(),
            0x5C09919CEC2DCB5D | 0x8B7745B99260A055 => {
                if a.as_slice() != TEST_PED {
                    s.bad_entity = true;
                    return &0u64;
                }
                if s.hash == 0x5C09919CEC2DCB5D && s.mission {
                    return &0xC0000006u64;
                }
            }
            0xC498B5E24B6DE1D7 => {
                if a.len() != 3 || a[..2] != TEST_PED || a[2] == 0 || a[2] % 16 != 0 {
                    s.bad_entity = true;
                    return &0u64;
                }
                let Some(id) = s.script_guid else {
                    return &0u64;
                };
                (a[2] as *mut Id).write_unaligned(id);
            }
            0x465FE2ABC5781BB4 => {
                if a.len() != 5 || a[..2] != TEST_PED || a[2] == 0 || a[3..] != [0, 0] {
                    s.bad_entity = true;
                    return &0u64;
                }
                *(a[2] as *mut u32) = s.held
            }
            0x20D007B80AB8D37F | 0xAD6886E212DF34E0 if s.redraw_test => return &0u64,
            0xE2DA35F466854298
                if s.redraw_test && a.as_slice() == [TEST_PED[0], TEST_PED[1], 1, 0, 0] =>
            {
                return if s.vehicle { &1u64 } else { &0u64 };
            }
            0x32F80E5ECB9E97D7 if s.redraw_test && a.as_slice() == TEST_PED => return &0u64,
            0x770BD74372134FD0
                if s.redraw_test
                    && a.as_slice() == [TEST_PED[0], TEST_PED[1], DRX as u64, 0, 0] =>
            {
                return &1u64;
            }
            0x770BD74372134FD0
                if s.redraw_test && a.as_slice() == [TEST_PED[0], TEST_PED[1], KV as u64, 0, 0] =>
            {
                return &1u64;
            }
            0xC2A86DC7ED046A01
                if s.redraw_test
                    && a.len() == 8
                    && a[..2] == TEST_PED
                    && a[2] != 0
                    && a[3..] == [1, 0, 0, 0, 0] =>
            {
                s.by_guid.push((a[2] as *const Id).read_unaligned());
            }
            0xAB6883F352096D4D
                if s.redraw_test
                    && a.len() == 8
                    && a[..2] == TEST_PED
                    && a[3..] == [1, 0, 0, 0, 0] =>
            {
                s.held = a[2] as u32;
                s.changes.push(s.held);
            }
            0xAB6883F352096D4D => {
                if a.as_slice() != [TEST_PED[0], TEST_PED[1], s.held as u64, 1, 0, 0, 0, 0] {
                    s.bad_entity = true;
                    return &0u64;
                }
                s.refresh += 1;
            }
            0xE7A37576779202C1 => {
                if a.len() != 5 || a[0] != 1 || a[4] == 0 {
                    s.bad_entity = true;
                    return &0u64;
                }
                (a[4] as *mut Id).write_unaligned(guid(3));
            }
            0x3B546F7668FF1710 | 0xD4C7C4BB3265B7A0 => {
                if a.len() != 4 || a[0] != 1 || a[1] == 0 {
                    s.bad_entity = true;
                    return &0u64;
                }
                let id = (a[1] as *const Id).read_unaligned();
                let (rec, out) = if s.hash == 0x3B546F7668FF1710 {
                    (s.tree.iter().find(|r| r.1.id == id), a[2])
                } else {
                    (s.tree.iter().filter(|r| r.0 == id).nth(a[2] as usize), a[3])
                };
                if out == 0 {
                    s.bad_entity = true;
                    return &0u64;
                }
                let Some((parent, p)) = rec else { return &0u64 };
                let w = std::slice::from_raw_parts_mut(out as *mut u32, 32);
                for (i, word) in [(0, p.id[0]), (2, p.id[1]), (5, parent[0]), (7, parent[1])] {
                    w[i] = word as u32;
                    w[i + 1] = (word >> 32) as u32;
                }
                w[4] = p.hash;
                w[9] = p.slot;
                w[10] = p.on as u32;
                w[14] = s.tree.iter().filter(|r| r.0 == p.id).count() as u32;
            }
            0x7AD89F2F8CBCEE1D => {
                if a.len() != 4 || a[0] != 1 || a[1] == 0 {
                    s.bad_entity = true;
                    return &0u64;
                }
                let id = (a[1] as *const Id).read_unaligned();
                let Some(r) = s.tree.iter_mut().find(|r| r.1.id == id) else {
                    s.bad_entity = true;
                    return &0u64;
                };
                if (a[2], a[3]) != (1, r.1.slot as u64) && (a[2], a[3]) != (0, 0) {
                    s.bad_entity = true;
                    return &0u64;
                }
                s.calls.push((id, a[3]));
                r.1.on = a[2] != 0;
            }
            _ => {
                s.bad_entity = true;
                return &0u64;
            }
        }
        &1u64
    })
}
extern "C" fn wait(_: u32) {
    SIM.with_borrow_mut(|s| {
        s.frames += 1;
        if s.frames == 2
            && let Some(w) = s.switch
        {
            s.held = w
        }
        if ACTIVE.try_lock().is_err() {
            s.bad_entity = true
        }
    })
}
extern "C" fn register(_: usize, _: extern "C" fn()) {}
extern "C" fn unregister(_: usize) {}
fn mock_api() -> Api {
    Api {
        init,
        push,
        call,
        wait,
        register,
        unregister,
        module: 1,
    }
}
fn setup(f: Fit, parts: &[(u32, u32, bool)]) -> Job {
    set_enabled(true);
    let j = Job::new((f.gun, 90000, 1), f);
    SIM.with_borrow_mut(|s| {
        *s = Sim {
            held: f.gun,
            ..Default::default()
        };
        for (i, (parent, hash, slot)) in [
            (0, 1, 0),
            (1, 0x4F31C2D3, 0),
            (2, 0x350BCC77, 0),
            (3, 0x28B9713F, 0),
            (2, 0x7A2BBA25, 0),
            (5, f.gun, 0x7A78C04D),
            (6, f.body, f.root),
        ]
        .into_iter()
        .enumerate()
        {
            s.tree.push((
                guid(parent),
                Item {
                    id: guid(i as u64 + 1),
                    ..item(hash, slot, true)
                },
            ));
        }
        for (i, &(hash, slot, on)) in parts.iter().enumerate() {
            s.tree.push((
                guid(7),
                Item {
                    id: guid(i as u64 + 8),
                    ..item(hash, slot, on)
                },
            ));
        }
    });
    j
}
type Cache = Option<(u64, Id, u64, Id)>;

// Only the booking callback may create a pending part. The inventory does
// not expose it until the simulated receipt arrives on a later tick.
fn submit(a: &Api, j: &mut Job, cache: &mut Cache, expected: Fit, occupied: bool, code: i32) {
    process_with(a, j, cache, |ped, inv, body, f, busy| {
        assert_eq!((ped, inv, body), (TEST_PED, 1, guid(7)));
        assert_eq!(f, expected);
        assert_eq!(busy, occupied);
        SIM.with_borrow_mut(|s| {
            assert!(!s.bad_entity);
            assert_eq!(s.held, f.gun);
            assert_eq!(s.bookings, 0);
            assert!(s.pending.is_none() && s.calls.is_empty());
            assert!(s.tree.iter().any(|(parent, p)| *parent == guid(6)
                && p.id == body
                && p.hash == f.body
                && p.slot == f.root
                && p.on));
            assert!(
                !s.tree
                    .iter()
                    .any(|(parent, p)| *parent == body && p.slot == f.slot && p.hash == f.part)
            );
            s.bookings += 1;
            if code == 0 {
                s.pending = Some((
                    body,
                    Item {
                        id: guid(100),
                        ..item(f.part, f.slot, false)
                    },
                ));
            }
        });
        Booking {
            code,
            offered: u32::from(code != 5),
            route: 1,
            tx: if code == 0 { 42 } else { 0 },
            first: code,
            ..Default::default()
        }
    })
    .unwrap();
    assert_eq!(j.owner, Some((1, guid(6), guid(7))));
    SIM.with_borrow(|s| assert_eq!(s.bookings, 1));
}
fn receipt() {
    SIM.with_borrow_mut(|s| {
        let part = s.pending.take().expect("no valid booking was submitted");
        s.tree.push(part);
    });
}
fn tick(a: &Api, j: &mut Job, cache: &mut Cache) -> R<()> {
    process_with(a, j, cache, |_, _, _, _, _| {
        panic!("unexpected inventory addition")
    })
}
fn confirm(a: &Api, j: &mut Job, cache: &mut Cache, part: u32) {
    for _ in 0..6 {
        if j.check.is_some() {
            break;
        }
        assert!(!j.done);
        tick(a, j, cache).unwrap();
    }
    assert!(!j.done && j.check.is_some());
    j.time -= Duration::from_secs(1);
    tick(a, j, cache).unwrap();
    assert!(j.done && j.last == (5, part));
    SIM.with_borrow(|s| assert!(!s.bad_entity && s.pending.is_none()));
}

#[test]
fn vicehook_entity_round_trip_and_out_parameter() {
    let a = mock_api();
    SIM.with_borrow_mut(|s| {
        *s = Sim {
            held: KV,
            ..Default::default()
        }
    });
    let ped = a.pair(0x6471F11FF69D8A77, &[]);
    assert_eq!(ped, TEST_PED);
    assert_eq!(a.current(ped), KV);
    SIM.with_borrow(|s| assert!(!s.bad_entity));
}

#[test]
fn suppressor_simulated_full_flow() {
    let _lock = crate::TEST_INPUT_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let a = mock_api();
    let f = choose(KV, &[]).unwrap();
    assert_eq!((f.part, f.slot), (0xD0517E67, 0x23B49915));
    let mut j = setup(f, &[(0xD2E3FFEC, f.slot, true)]);
    let mut cache = None;
    submit(&a, &mut j, &mut cache, f, true, 0);
    assert!(j.added && !j.done);
    tick(&a, &mut j, &mut cache).unwrap();
    assert!(!j.done && !j.wear);
    receipt();
    SIM.with_borrow_mut(|s| s.held = 0x5595784F);
    assert_eq!(tick(&a, &mut j, &mut cache), Err(19));
    SIM.with_borrow_mut(|s| {
        assert!(s.calls.is_empty());
        s.held = KV
    });
    confirm(&a, &mut j, &mut cache, f.part);
    SIM.with_borrow(|s| {
        assert_eq!(s.calls, vec![(guid(100), f.slot as u64), (guid(8), 0)]);
        assert_eq!(s.refresh, 1);
        assert_eq!(s.bookings, 1);
    });
    ENABLED.store(0, Ordering::Release);
}

const DRX: u32 = 0x9FCAD864;
#[test]
fn redraw_honors_switch_and_vehicle() {
    let _guard = crate::TEST_INPUT_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let a = mock_api();
    for (vehicle, switch, state, expected) in [
        (false, None, "held", vec![UNARMED, DRX]),
        (false, Some(KV), "cancelled", vec![UNARMED]),
        (true, None, "skipped", vec![]),
    ] {
        SIM.with_borrow_mut(|s| {
            *s = Sim {
                held: DRX,
                redraw_test: true,
                vehicle,
                switch,
                ..Default::default()
            }
        });
        assert_eq!(redraw(&a, TEST_PED, DRX), state);
        SIM.with_borrow(|s| {
            assert_eq!(s.changes, expected);
            assert!(!s.bad_entity);
            if switch.is_some() {
                assert_eq!(s.held, KV)
            }
        });
    }
}

#[test]
fn script_guid_before_duplicate_and_trunk() {
    let _g = crate::TEST_INPUT_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let a = mock_api();
    let f = choose(KV, &[]).unwrap();
    {
        let mut j = setup(f, &[]);
        let mut cache = None;
        let trunk = Item {
            id: guid(20),
            ..item(KV, 0xB0D77466, true)
        };
        assert_eq!(carried(&[trunk], KV, None).unwrap_err(), 6);
        j.hand = Some(guid(51)); // stale attachment-point estimate
        SIM.with_borrow_mut(|s| {
            s.redraw_test = true;
            s.tree[5].1.slot = 0x2AE8F328;
            s.tree.insert(5, (guid(5), trunk));
            s.tree.insert(
                5,
                (
                    guid(5),
                    Item {
                        id: guid(51),
                        ..item(KV, 0x7A78C04D, true)
                    },
                ),
            );
            s.script_guid = Some(trunk.id);
        });
        assert_eq!(tick(&a, &mut j, &mut cache), Err(40));
        SIM.with_borrow_mut(|s| s.script_guid = None);
        assert_eq!(tick(&a, &mut j, &mut cache), Err(40));
        SIM.with_borrow_mut(|s| s.script_guid = Some(guid(6).map(|x| x.rotate_left(32))));
        assert_eq!(tick(&a, &mut j, &mut cache), Err(40));
        SIM.with_borrow_mut(|s| s.script_guid = Some(guid(6)));
        submit(&a, &mut j, &mut cache, f, false, 0);
        receipt();
        SIM.with_borrow_mut(|s| s.script_guid = None);
        assert_eq!(tick(&a, &mut j, &mut cache), Err(40));
        SIM.with_borrow(|s| assert!(s.calls.is_empty()));
        SIM.with_borrow_mut(|s| s.script_guid = Some(guid(6)));
        tick(&a, &mut j, &mut cache).unwrap();
        tick(&a, &mut j, &mut cache).unwrap();
        j.time -= Duration::from_secs(1);
        tick(&a, &mut j, &mut cache).unwrap();
        assert!(j.done && j.last == (36, f.part));
        SIM.with_borrow(|s| {
            assert_eq!(s.calls, vec![(guid(100), f.slot as u64)]);
            assert_eq!(s.by_guid, vec![guid(6)]);
            assert!(s.changes.is_empty() && !s.bad_entity);
        });
    }
    ENABLED.store(0, Ordering::Release);
}
#[test]
fn script_guid_switch_and_mission_reject_writes() {
    let _g = crate::TEST_INPUT_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let a = mock_api();
    let f = choose(KV, &[]).unwrap();
    let mut j = setup(f, &[]);
    let mut cache = None;
    SIM.with_borrow_mut(|s| {
        s.script_guid = Some(guid(6));
        s.mission = true;
    });
    assert_eq!(tick(&a, &mut j, &mut cache), Err(41));
    SIM.with_borrow_mut(|s| s.mission = false);
    submit(&a, &mut j, &mut cache, f, false, 0);
    receipt();
    SIM.with_borrow_mut(|s| s.script_guid = Some(guid(55)));
    assert_eq!(tick(&a, &mut j, &mut cache), Err(24));
    SIM.with_borrow(|s| assert!(s.calls.is_empty() && s.changes.is_empty() && !s.bad_entity));
    j.stop(24);
    set_enabled(false);
}
#[test]
fn hand_guid_reader_returns_both_words() {
    extern "system" fn read(ped: u64, out: *mut [u8; 16], slot: i32, flag: u8) -> u8 {
        if ped != 0x44444 || slot != 0 || flag != 0 {
            return 0;
        }
        unsafe { (out as *mut Id).write_unaligned(guid(6)) };
        1
    }
    let mut r = RvaTable::default();
    let base = 0x100000;
    assert_eq!(read_hand_id(base, &r, 0x44444), None);
    r.fn_get_ped_wep_guid_at_attach = read as *const () as u64 - base;
    assert_eq!(read_hand_id(base, &r, 0x44444), Some(guid(6)));
    assert_eq!(read_hand_id(base, &r, 0x33333), None);
}

#[test]
fn suppressor_all_auto_receipts() {
    let _lock = crate::TEST_INPUT_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let a = mock_api();
    let mut added_models = 0;
    let mut auto_count = 0;
    for &f in TABLE {
        let mut parts = Vec::new();
        if f.needs != 0 {
            parts.push((f.needs, f.barrel, true));
        }
        if choose(f.gun, &[]) == Ok(f) {
            let mut j = setup(f, &parts);
            let mut cache = None;
            submit(&a, &mut j, &mut cache, f, false, 0);
            assert!(j.added && !j.wear && !j.done);
            receipt();
            confirm(&a, &mut j, &mut cache, f.part);
            added_models += 1;
        }
        // Automatic selection must recognise each owned option, even if the
        // first option for the model is another suppressor.
        parts.push((f.part, f.slot, false));
        let mut auto = setup(choose(f.gun, &[]).unwrap(), &parts);
        let mut cache = None;
        confirm(&a, &mut auto, &mut cache, f.part);
        assert_eq!(auto.fit, f);
        SIM.with_borrow(|sim| assert_eq!(sim.bookings, 0));
        auto_count += 1;
    }
    assert_eq!((added_models, auto_count), (42, 69));
    ENABLED.store(0, Ordering::Release);
}

#[test]
fn suppressor_sniper_occupied_fallback_replay() {
    let _lock = crate::TEST_INPUT_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let a = mock_api();
    for (gun, part, slot, stock, route) in [
        (0xF6F083A9, 0x5AF60ACD, 0xF169C2C6, 0x449BB9D2, 2),
        (0xF6F083A9, 0x5AF60ACD, 0xF169C2C6, 0x565D5D55, 2),
        (0x2F824957, 0xC434F4E4, 0x100CB60C, 0x41559EC9, 1),
    ] {
        let f = choose(gun, &[]).unwrap();
        assert_eq!((f.part, f.slot), (part, slot));
        for rejected in [true, false] {
            let mut j = setup(f, &[(stock, slot, true)]);
            SIM.with_borrow_mut(|s| {
                s.script_guid = Some(guid(6));
                s.tree.push((
                    guid(5),
                    Item {
                        id: guid(16),
                        ..item(gun, 0x7A78C04D, true)
                    },
                ));
            });
            let mut cache = None;
            process_with(
                &a,
                &mut j,
                &mut cache,
                |ped, inv, body, selected, occupied| {
                    assert!(occupied);
                    assert_eq!((ped, inv, body, selected), (TEST_PED, 1, guid(7), f));
                    SIM.with_borrow_mut(|s| {
                        s.bookings += 1;
                        if !rejected {
                            s.pending = Some((
                                body,
                                Item {
                                    id: guid(100),
                                    ..item(part, slot, false)
                                },
                            ));
                        }
                    });
                    Booking {
                        route,
                        first: if route == 2 { 6 } else { 0 },
                        offered: 3,
                        host_lock: u32::from(route == 2 && !rejected),
                        tx: if rejected { 0 } else { 42 },
                        code: if rejected { -3 } else { 0 },
                        ..Default::default()
                    }
                },
            )
            .unwrap();
            if rejected {
                assert!(j.done && !j.added && !j.wear);
                assert_eq!(j.last.0, if route == 2 { 42 } else { 30 });
                SIM.with_borrow(|s| assert!(s.calls.is_empty() && s.pending.is_none()));
            } else {
                assert!(!j.done && j.added);
                tick(&a, &mut j, &mut cache).unwrap();
                SIM.with_borrow(|s| assert!(s.calls.is_empty()));
                receipt();
                for _ in 0..5 {
                    tick(&a, &mut j, &mut cache).unwrap();
                    if j.check.is_some() {
                        break;
                    }
                }
                assert!(!j.done && j.check == Some(guid(100)));
                j.time -= Duration::from_secs(1);
                tick(&a, &mut j, &mut cache).unwrap();
                assert!(j.done && j.last == (36, part));
                SIM.with_borrow(|s| {
                    assert_eq!(s.bookings, 1);
                    assert_eq!(s.calls, vec![(guid(100), slot as u64), (guid(8), 0)]);
                    assert_eq!(s.refresh, 0);
                });
            }
        }
    }
    ENABLED.store(0, Ordering::Release);
}

#[test]
fn explicit_selection_is_one_shot_and_rejects_stale_or_incompatible_requests() {
    let _lock = crate::TEST_INPUT_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let api = mock_api();
    for &f in TABLE {
        let mut initial = vec![];
        if f.needs != 0 {
            initial.push((f.needs, f.barrel, true));
        }
        let _ = setup(f, &initial);
        let key = (f.gun, 90000, 1);
        *HELD.lock().unwrap() = Some((key, Instant::now()));
        // Auto and explicit requests must not race on the same slot.
        fit_once(f.gun, f.part);
        assert!(!MANUAL.load(Ordering::Acquire));
        set_enabled(false);
        assert!(options().any(|entry| entry == (f.gun, f.part, f.name)));
        fit_once(f.gun, 0);
        fit_once(0, f.part);
        assert!(ACTIVE.lock().unwrap().is_none());
        fit_once(f.gun, f.part);
        let mut j = ACTIVE.lock().unwrap().take().unwrap();
        assert_eq!(j.key, key);
        let mut cache = None;
        submit(&api, &mut j, &mut cache, f, false, 0);
        receipt();
        confirm(&api, &mut j, &mut cache, f.part);
        assert!(j.done && j.manual && !MANUAL.load(Ordering::Acquire));
        *HELD.lock().unwrap() = Some((key, Instant::now() - Duration::from_secs(2)));
        fit_once(f.gun, f.part);
        assert!(ACTIVE.lock().unwrap().is_none());
    }
    *HELD.lock().unwrap() = None;
    PREVIEW.store(0, Ordering::Release);
    set_enabled(false);
}
