//! Simulate only the external booking service and the resulting inventory
//! updates. HID selection, Live reads, stock validation, transfer and draw
//! all go through the same Runner as an ordinary locker selection.
use super::*;

const FF_SR: u32 = 0x2F82_4957;
const K17: u32 = 0x5875_B5DC;
const INTERNAL_AFFAIRS: &str = "Internal Affairs FF-SR";
const FF_ROOT: u32 = 0xA09E_1E6F;
const FF_VARIANT: u32 = 0xE965_13DC;

// One active standard body and an already fitted child, independently
// transcribed from the catalog. No standard part booking should be necessary.
fn arrive(hash: u32, n: u64) {
    let (root, body, slot, part) = match hash {
        FF_SR => (0xA09E1E6F, 0xA10AB209, 0x100CB60C, 0x41559EC9),
        K17 => (0xBE0CA251, 0x8926A49B, 0xD1A2BAF4, 0x82896332),
        _ => unreachable!(),
    };
    SIM.with_borrow_mut(|s| {
        for (p, k, hash, slot, on) in [
            (5, n, hash, SAVED, false),
            (n, n + 1, body, root, true),
            (n + 1, n + 2, part, slot, true),
        ] {
            s.tree.push((
                id(p),
                Item {
                    id: id(k),
                    hash,
                    slot,
                    on,
                    kids: 0,
                },
            ));
        }
    });
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Case {
    AuditNavigation,
    AuditReenter,
    AuditHud,
    AuditFrame,
    AuditInterrupted,
    AuditSlot,
    AuditTimeout,
    AuditRetry,
    Cancel,
    Refused,
    AlreadyArrived,
    Timeout,
    TwoArrivals,
    Replaced,
    OldPartChanged,
    Late,
    Named,
    NamedWithSibling,
    MissingVariantReceipt,
    Fill,
    Swap,
}

fn issues(expected: &[u32]) {
    grant::ISSUES.with_borrow(|v| assert_eq!(v.as_slice(), expected));
}

fn expect_variant_request() {
    grant::PARTS.with_borrow(|v| {
        assert_eq!(v.as_slice(), &[(id(200), FF_ROOT, FF_VARIANT, true)]);
    });
}

fn replay_grant(hash: u32, case: Case) {
    replay_with_pause(hash, case, false)
}
fn replay_with_pause(hash: u32, case: Case, pause: bool) {
    let _restore = Restore::begin();
    let full = matches!(case, Case::Swap | Case::AuditFrame | Case::AuditInterrupted);
    SIM.with_borrow_mut(|s| {
        *s = Inventory::fixture();
        if full {
            s.others.push(KVGA);
            s.tree.iter_mut().find(|x| x.1.id == id(10)).unwrap().1.on = true;
        }
    });
    let variant = matches!(
        case,
        Case::Named | Case::NamedWithSibling | Case::MissingVariantReceipt | Case::AuditSlot
    )
    .then_some(INTERNAL_AFFAIRS);
    if matches!(case, Case::NamedWithSibling | Case::AuditSlot) {
        // One saved stock gun. An explicit choice can reuse this exact
        // gun only; releasing without consent must never submit anything.
        arrive(hash, 200);
    }
    grant::ISSUES.with_borrow_mut(Vec::clear);
    grant::PARTS.with_borrow_mut(Vec::clear);
    grant::REPLY.set(match case {
        Case::AuditSlot => 6,
        Case::Refused => -3,
        Case::Late => -4,
        _ => 0,
    });
    let api = Api {
        init,
        push,
        call,
        wait,
        register,
        module: 1,
    };
    let mut r = Runner::default();
    let start = Instant::now();
    let ms = hook_monotonic_ms();
    let (class, stick) = if hash == K17 {
        (1, (0f32, 1f32))
    } else {
        (2, (-1., 0.))
    };
    let step = |r: &mut Runner, t: u64, mask: u32, selected: u32| {
        let down = mask & 0x400 != 0;
        let (x, y) = if down { stick } else { (0., 0.) };
        crate::RAW_HID_PAD_RX_BITS.store(x.to_bits(), Ordering::Relaxed);
        crate::RAW_HID_PAD_RY_BITS.store(y.to_bits(), Ordering::Relaxed);
        crate::RAW_HID_PAD_MASK.store(mask, Ordering::Release);
        crate::RAW_HID_PAD_LAST_MS.store(crate::monotonic_ms(), Ordering::Release);
        let at = start + Duration::from_millis(t);
        *FRAME.lock().unwrap() = Some(Frame {
            at,
            open: down,
            ped: ACTOR,
            selected,
        });
        r.tick_at(&api, at, ms + t);
        SIM.with_borrow(|s| assert!(!s.bad, "{case:?} unexpected native {:x}", s.op));
    };
    step(&mut r, 0, 0x400, FF50);
    let offset = r
        .preview
        .as_ref()
        .unwrap()
        .shelf
        .entries(class)
        .iter()
        .rev()
        .position(|c| {
            c.gun.hash == hash
                && c.variant == variant
                && (c.grants() || case == Case::AuditSlot || case == Case::NamedWithSibling)
        })
        .unwrap() as u64;
    for i in 0..=offset {
        // Duplicate reports from a held D-pad must advance only once.
        let lock = matches!(case, Case::AuditHud | Case::AuditRetry) && i == offset;
        let busy = lock.then(|| VIEW.lock().unwrap());
        step(&mut r, 10 + 30 * i, 0x500, FF50);
        drop(busy);
        if case != Case::AuditHud || !lock {
            step(&mut r, 20 + 30 * i, 0x500, FF50);
            step(&mut r, 30 + 30 * i, 0x400, FF50);
        }
    }
    let selected = r.browse.as_ref().unwrap().card(class).unwrap();
    assert_eq!((selected.gun.hash, selected.variant), (hash, variant));
    if !matches!(
        case,
        Case::AuditHud | Case::AuditSlot | Case::NamedWithSibling
    ) {
        assert_eq!(hud().unwrap().candidate, Some(hash));
        assert_eq!(hud().unwrap().variant, variant);
        assert!(selected.grants());
        assert!(hud().unwrap().title.contains("Grant and equip"));
    }
    let mut t = 50 + offset * 30;
    if case == Case::NamedWithSibling {
        assert!(selected.refit().is_some());
        assert!(CAN_ADD.load(Ordering::Acquire));
        step(&mut r, t, 0x480, FF50);
        step(&mut r, t + 20, 0x400, FF50);
        assert!(r.cursor.confirm_refit, "{:?}", hud());
        t += 40;
    }
    issues(&[]);
    SIM.with_borrow(|s| assert!(s.writes.is_empty()));
    if case == Case::AuditNavigation {
        step(&mut r, t, 0x408, FF50); // explicitly cancel the missing gun
        step(&mut r, t + 10, 0, FF50);
        step(&mut r, t + 55, 0x400, FF50);
        assert_eq!(hud().unwrap().candidate, Some(hash));
        assert!(r.preview.is_some() && r.browse.is_none() && !engaged());
        assert!(hud().unwrap().title.contains("Unowned"));
        assert!(!r.cursor.release_matches(stick, r.preview.as_ref().unwrap()));
        step(&mut r, t + 75, 0, FF50);
        step(&mut r, t + 400, 0, FF50);
        issues(&[]);
        SIM.with_borrow(|s| assert!(s.writes.is_empty()));
        step(&mut r, t + 450, 0x400, FF50);
        step(&mut r, t + 460, 0x600, FF50); // right arms exactly that gun
        assert!(engaged() && hud().unwrap().title.contains("Grant and equip"));
        assert!(r.cursor.release_matches(stick, r.browse.as_ref().unwrap()));
        assert_eq!(hud().unwrap().candidate, Some(hash));
        let index = r.browse.as_ref().unwrap().index[usize::from(class - 1)];
        step(&mut r, t + 670, 0x600, FF50);
        step(&mut r, t + 879, 0x600, FF50);
        assert_eq!(
            r.browse.as_ref().unwrap().index[usize::from(class - 1)],
            index
        );
        step(&mut r, t + 880, 0x600, FF50);
        assert_ne!(
            r.browse.as_ref().unwrap().index[usize::from(class - 1)],
            index
        );
        step(&mut r, t + 900, 0x408, FF50);
        step(&mut r, t + 910, 0, FF50);
        step(&mut r, t + 1240, 0, FF50);
        assert!(!engaged());
        issues(&[]);
        grant::PARTS.with_borrow(|v| assert!(v.is_empty()));
        SIM.with_borrow(|s| assert!(s.writes.is_empty()));
        return;
    }
    if case == Case::Cancel {
        step(&mut r, t, 0x408, FF50);
        step(&mut r, t + 10, 0, FF50);
        step(&mut r, t + 350, 0, FF50);
        assert!(!engaged());
        issues(&[]);
        SIM.with_borrow(|s| assert!(s.writes.is_empty()));
        return;
    }
    step(&mut r, t, 0, FF50);
    step(&mut r, t + 160, 0, FF50);
    issues(&[]);
    if case == Case::AlreadyArrived {
        arrive(hash, 200);
    }
    step(&mut r, t + 330, 0, FF50);
    if matches!(case, Case::AuditHud | Case::AuditSlot) {
        issues(&[]);
        assert!(!engaged());
        grant::PARTS.with_borrow(|v| assert!(v.is_empty()));
        SIM.with_borrow(|s| assert!(s.writes.is_empty()));
        return;
    }
    if matches!(case, Case::AuditReenter | Case::AuditTimeout) {
        issues(&[hash]);
        let t = if case == Case::AuditTimeout {
            for dt in (430..=5030).step_by(200) {
                step(&mut r, t + dt, 0, FF50);
            }
            t + 4800
        } else {
            t
        };
        step(&mut r, t + 370, 0x400, FF50);
        step(&mut r, t + 410, 0, FF50);
        step(&mut r, t + 500, 0x400, FF50);
        for i in 0..=offset {
            step(&mut r, t + 510 + 30 * i, 0x500, FF50);
            step(&mut r, t + 530 + 30 * i, 0x400, FF50);
        }
        let release = t + 560 + 30 * offset;
        step(&mut r, release, 0, FF50);
        step(&mut r, release + 180, 0, FF50);
        step(&mut r, release + 350, 0, FF50);
        issues(&[hash]);
        SIM.with_borrow(|s| assert!(s.writes.is_empty()));
        arrive(hash, 200);
        for dt in (400..=1500).step_by(100) {
            step(&mut r, release + dt, 0, FF50);
        }
        issues(&[hash]);
        grant::PARTS.with_borrow(|v| assert!(v.is_empty()));
        SIM.with_borrow(|s| assert!(s.writes.is_empty()));
        return;
    }
    let expected: &[u32] = if matches!(case, Case::AlreadyArrived | Case::NamedWithSibling) {
        &[]
    } else {
        std::slice::from_ref(&hash)
    };
    issues(expected);
    // A positive reply and repeated release samples are insufficient to
    // store the old gun, draw anything or submit another booking.
    for dt in [420, 540, 690] {
        step(&mut r, t + dt, 0, FF50);
        issues(expected);
        SIM.with_borrow(|s| assert!(s.writes.is_empty()));
    }
    if matches!(case, Case::Refused | Case::AlreadyArrived) {
        assert!(!engaged());
        return;
    }
    assert!(engaged(), "{case:?} {:?}", hud());
    if case == Case::Timeout {
        for dt in (790..=4790).step_by(200) {
            step(&mut r, t + dt, 0, FF50);
        }
        assert!(!engaged());
        arrive(hash, 200);
        step(&mut r, t + 4890, 0, FF50);
        issues(expected);
        SIM.with_borrow(|s| assert!(s.writes.is_empty()));
        return;
    }
    let mut now = t + 790;
    if case == Case::Late {
        // -4 is inconclusive. Keep reading for 3.46s after submission.
        // A delayed, unambiguous record may proceed without retrying.
        for _ in 0..15 {
            step(&mut r, now, 0, FF50);
            assert!(engaged());
            issues(expected);
            SIM.with_borrow(|s| assert!(s.writes.is_empty()));
            now += 200;
        }
    }
    if case != Case::NamedWithSibling {
        arrive(hash, 200);
    }
    if case == Case::TwoArrivals {
        arrive(hash, 210);
    }
    step(&mut r, now, 0, FF50);
    SIM.with_borrow(|s| assert!(s.writes.is_empty()));
    if case != Case::NamedWithSibling {
        grant::PARTS.with_borrow(|v| assert!(v.is_empty()));
    }
    if case == Case::Replaced {
        SIM.with_borrow_mut(|s| {
            s.tree
                .retain(|(_, row)| ![id(200), id(201), id(202)].contains(&row.id))
        });
        arrive(hash, 210);
    }
    if case == Case::OldPartChanged {
        SIM.with_borrow_mut(|s| s.tree.iter_mut().find(|x| x.1.id == id(8)).unwrap().1.on = false);
    }
    if variant.is_some() {
        for _ in 0..12 {
            now += 100;
            step(&mut r, now, 0, FF50);
            SIM.with_borrow(|s| assert!(s.writes.is_empty()));
            if grant::PARTS.with_borrow(|v| !v.is_empty()) {
                break;
            }
        }
        expect_variant_request();
        // No duplicate add and no locker transfer on a part receipt alone.
        now += 100;
        step(&mut r, now, 0, FF50);
        expect_variant_request();
        SIM.with_borrow(|s| assert!(s.writes.is_empty()));
        if case == Case::MissingVariantReceipt {
            for _ in 0..32 {
                now += 200;
                step(&mut r, now, 0, FF50);
            }
            issues(expected);
            expect_variant_request();
            assert!(!engaged());
            SIM.with_borrow(|s| assert!(s.writes.is_empty()));
            return;
        }
        // The mock game automatically fits the new body. It preserves the
        // original standard body and all its children in the same tree.
        SIM.with_borrow_mut(|s| {
            s.tree.iter_mut().find(|x| x.1.id == id(201)).unwrap().1.on = false;
            s.tree.push((
                id(200),
                Item {
                    id: id(203),
                    hash: FF_VARIANT,
                    slot: FF_ROOT,
                    on: true,
                    kids: 0,
                },
            ));
        });
        if pause && case == Case::NamedWithSibling {
            step(&mut r, now + 20, 0x400, FF50);
            assert!(engaged());
            step(&mut r, now + 50, 0, FF50);
            assert!(engaged());
            expect_variant_request();
        }
        for _ in 0..3 {
            now += 100;
            step(&mut r, now, 0, FF50);
            SIM.with_borrow(|s| assert!(s.writes.is_empty()));
        }
    }
    for _ in 0..15 {
        now += 100;
        step(&mut r, now, 0, FF50);
        if !engaged() || SIM.with_borrow(|s| !s.writes.is_empty()) {
            break;
        }
    }
    issues(expected);
    if matches!(
        case,
        Case::TwoArrivals | Case::Replaced | Case::OldPartChanged
    ) {
        assert!(!engaged(), "{case:?} {:?}", hud());
        SIM.with_borrow(|s| assert!(s.writes.is_empty(), "{case:?} {:?}", s.writes));
        return;
    }
    let mut writes = Vec::new();
    if full {
        writes.push(Write::Store(id(6)));
        SIM.with_borrow_mut(|s| {
            assert_eq!(s.writes, writes, "{case:?} {:?}", hud());
            s.carried = 0;
            s.held = None;
            s.tree.iter_mut().find(|x| x.1.id == id(6)).unwrap().1.on = false;
        });
        if matches!(case, Case::AuditFrame | Case::AuditInterrupted) {
            if pause {
                crate::RAW_HID_PAD_LAST_MS.store(0, Ordering::Release);
                r.tick_at(&api, start + Duration::from_millis(now + 25), ms + now + 25);
                assert!(engaged());
            } else if case == Case::AuditFrame {
                let locked = FRAME.lock().unwrap();
                r.tick_at(&api, start + Duration::from_millis(now + 25), ms + now + 25);
                drop(locked);
            } else {
                step(&mut r, now + 25, 0x400, 0);
            }
            step(&mut r, now + 60, 0, 0);
            step(&mut r, now + 110, 0, 0);
            let expected = if case == Case::AuditFrame {
                id(200)
            } else {
                id(6)
            };
            SIM.with_borrow_mut(|s| {
                assert_eq!(s.writes, [Write::Store(id(6)), Write::Take(expected)]);
                s.carried = if case == Case::AuditFrame { hash } else { FF50 };
                s.tree.iter_mut().find(|x| x.1.id == expected).unwrap().1.on = true;
                s.held = Some((s.carried, expected));
            });
            for dt in (150..=850).step_by(100) {
                step(
                    &mut r,
                    now + dt,
                    0,
                    if case == Case::AuditFrame { hash } else { FF50 },
                );
            }
            assert!(!engaged());
            SIM.with_borrow(|s| assert_eq!(s.writes, [Write::Store(id(6)), Write::Take(expected)]));
            return;
        }
        now += 30;
        step(&mut r, now, 0, 0);
    }
    writes.push(Write::Take(id(200)));
    SIM.with_borrow_mut(|s| {
        assert_eq!(s.writes, writes, "{case:?} {:?}", hud());
        s.others.push(hash);
        s.tree.iter_mut().find(|x| x.1.id == id(200)).unwrap().1.on = true;
    });
    step(&mut r, now + 30, 0, if full { 0 } else { FF50 });
    writes.push(Write::Draw(id(200)));
    SIM.with_borrow_mut(|s| {
        assert_eq!(s.writes, writes);
        s.held = Some((hash, id(200)));
    });
    step(&mut r, now + 60, 0, hash);
    assert!(engaged());
    step(&mut r, now + 260, 0, hash);
    step(&mut r, now + 360, 0, hash);
    assert!(!engaged());
    assert_eq!(
        hud().unwrap().title,
        if case == Case::NamedWithSibling {
            "Variant equipped"
        } else {
            "Granted and equipped"
        }
    );
    issues(expected);
    SIM.with_borrow(|s| assert_eq!(s.writes, writes));
    if variant.is_some() {
        expect_variant_request();
        SIM.with_borrow(|s| {
            let row = |n| {
                let (p, item) = s.tree.iter().find(|x| x.1.id == id(n)).unwrap();
                (*p, item.slot, item.hash, item.on)
            };
            assert_eq!(row(201), (id(200), FF_ROOT, 0xA10AB209, false));
            assert_eq!(row(202), (id(201), 0x100CB60C, 0x41559EC9, true));
            assert_eq!(row(203), (id(200), FF_ROOT, FF_VARIANT, true));
            assert_eq!(s.tree.iter().filter(|(_, r)| r.hash == FF_SR).count(), 1);
        });
    } else {
        grant::PARTS.with_borrow(|v| assert!(v.is_empty()));
    }
}

fn with_grant_input(replay: impl FnOnce() + std::panic::UnwindSafe) {
    let _guard = crate::TEST_INPUT_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let frame = *FRAME.lock().unwrap();
    let classes = std::mem::replace(
        &mut *CLASSES.lock().unwrap(),
        vec![(FF50, 2), (KVGA, 2), (FF_SR, 2), (K17, 1)],
    );
    let old = (
        crate::RAW_HID_PAD_LAST_MS.load(Ordering::Relaxed),
        crate::RAW_HID_PAD_KIND.swap(crate::PAD_KIND_PLAYSTATION, Ordering::AcqRel),
        crate::RAW_HID_PAD_MASK.load(Ordering::Relaxed),
        crate::RAW_HID_PAD_RX_BITS.load(Ordering::Relaxed),
        crate::RAW_HID_PAD_RY_BITS.load(Ordering::Relaxed),
        BRIDGE.detached_cam_pad_combo.swap(0, Ordering::AcqRel),
        POLL.load(Ordering::Relaxed),
        FIBER_MS.load(Ordering::Relaxed),
        RAW_UNTIL.load(Ordering::Relaxed),
        CAN_ADD.load(Ordering::Relaxed),
    );
    let result = std::panic::catch_unwind(replay);
    *FRAME.lock().unwrap() = frame;
    *CLASSES.lock().unwrap() = classes;
    crate::RAW_HID_PAD_LAST_MS.store(old.0, Ordering::Release);
    crate::RAW_HID_PAD_KIND.store(old.1, Ordering::Release);
    crate::RAW_HID_PAD_MASK.store(old.2, Ordering::Release);
    crate::RAW_HID_PAD_RX_BITS.store(old.3, Ordering::Release);
    crate::RAW_HID_PAD_RY_BITS.store(old.4, Ordering::Release);
    BRIDGE
        .detached_cam_pad_combo
        .store(old.5, Ordering::Release);
    POLL.store(old.6, Ordering::Release);
    FIBER_MS.store(old.7, Ordering::Release);
    RAW_UNTIL.store(old.8, Ordering::Release);
    CAN_ADD.store(old.9, Ordering::Release);
    grant::REPLY.set(-3);
    grant::ISSUES.with_borrow_mut(Vec::clear);
    grant::PARTS.with_borrow_mut(Vec::clear);
    if let Err(error) = result {
        std::panic::resume_unwind(error);
    }
}

#[test]
fn dualsense_grant_waits_for_one_new_locker_guid_and_verified_draw() {
    with_grant_input(|| {
        for case in [
            Case::Cancel,
            Case::Refused,
            Case::AlreadyArrived,
            Case::Timeout,
            Case::TwoArrivals,
            Case::Replaced,
            Case::OldPartChanged,
            Case::Late,
            Case::Named,
            Case::MissingVariantReceipt,
            Case::Fill,
            Case::Swap,
        ] {
            replay_grant(FF_SR, case);
        }
        replay_grant(K17, Case::Fill);
    });
}
#[test]
fn audit019_hud_never_issues_hidden_choice() {
    with_grant_input(|| replay_grant(FF_SR, Case::AuditHud));
}
#[test]
fn audit019_hud_recovers_on_held_frame() {
    with_grant_input(|| replay_grant(FF_SR, Case::AuditRetry));
}
#[test]
fn audit019_model_switch_requires_consent() {
    with_grant_input(|| replay_grant(FF_SR, Case::AuditSlot));
}
#[test]
fn audit019_pending_grant_cannot_reenter() {
    with_grant_input(|| replay_grant(FF_SR, Case::AuditReenter));
}
#[test]
fn audit019_pending_grant_timeout_not_reissued() {
    with_grant_input(|| replay_grant(FF_SR, Case::AuditTimeout));
}
#[test]
fn audit019_interrupt_after_store_restores() {
    with_grant_input(|| replay_grant(FF_SR, Case::AuditInterrupted));
}
#[test]
fn audit019_one_busy_frame_resumes_swap() {
    with_grant_input(|| replay_grant(FF_SR, Case::AuditFrame));
}

#[test]
fn audit019_refit_single_stored_copy_only_on_explicit_down() {
    with_grant_input(|| replay_grant(FF_SR, Case::NamedWithSibling));
}

#[test]
fn audit019_one_missing_pad_report_restores_confirmed_store() {
    with_grant_input(|| replay_with_pause(FF_SR, Case::AuditInterrupted, true));
}
#[test]
fn audit019_reopen_during_refit_keeps_tracking_confirmed_body() {
    with_grant_input(|| replay_with_pause(FF_SR, Case::NamedWithSibling, true));
}

const DUKE: u32 = 0x6370_1876;
fn duke_appearance(extra: u64, conflict: bool, check: impl FnOnce(&Api, &mut Browse, Item)) {
    let _restore = Restore::begin();
    let api = Api {
        init,
        push,
        call,
        wait,
        register,
        module: 1,
    };
    let owner = Owner {
        ped: PED,
        inv: INV as u32,
        locker: id(5),
        actor: ACTOR,
    };
    SIM.with_borrow_mut(|s| {
        *s = Inventory::fixture();
        let mut add = |parent, n, hash, slot, on| {
            s.tree.push((
                id(parent),
                Item {
                    id: id(n),
                    hash,
                    slot,
                    on,
                    kids: 0,
                },
            ))
        };
        add(5, 200, DUKE, SAVED, false);
        add(200, 201, 0x3CA8_40BD, 0x5EA5_9A44, conflict);
        for (i, title) in variants::names(DUKE).enumerate() {
            let (hash, slot) = variants::component(DUKE, title).unwrap();
            add(200, 202 + i as u64, hash, slot, i == 8);
        }
        for i in 0..extra {
            add(200, 250 + i, 0x1111 + i as u32, 0x1234, false);
        }
    });
    let item = api.record(INV, id(200)).unwrap().item().unwrap();
    let mut b = Browse {
        owner,
        guns: vec![],
        shelf: catalog::Shelf::default(),
        index: [None; 5],
    };
    b.shelf.active = true;
    let live = Live {
        api: &api,
        ped: PED,
    };
    catalog::longs(
        &live,
        owner.inv,
        &[item],
        &[(DUKE, 1)],
        &mut b.guns,
        Some(&mut b.shelf),
        None,
    );
    check(&api, &mut b, item);
    SIM.with_borrow(|s| assert!(!s.bad && s.writes.is_empty()));
}

#[test]
fn audit021_variant_nine_named_bodies_and_stock_share_one_exact_id() {
    with_grant_input(|| {
        duke_appearance(0, false, |api, b, item| {
            assert_eq!(item.kids, 10);
            let cards = b.shelf.entries(1);
            assert_eq!(cards.len(), 10);
            let physical = cards.iter().find(|c| c.gun.id == id(200)).unwrap();
            assert_eq!(physical.variant, Some("Russo's 1922"));
            assert!(physical.still_named(api, b.owner));
            let base = cards.iter().find(|c| c.variant.is_none()).unwrap();
            assert_eq!(base.refit(), Some(physical.gun));
            assert_eq!(base.origin(), physical.variant);
            assert!(!base.grants());
        })
    });
}

#[test]
fn audit021_variant_over_budget_defers_only_selected_model_and_rechecks_identity() {
    with_grant_input(|| {
        duke_appearance(7, false, |api, b, item| {
            let mut budget = 8;
            assert_eq!(
                catalog::variant(api, b.owner.inv, item, &mut budget),
                Err(())
            );
            assert_eq!(budget, 8);
            let slot = b
                .shelf
                .entries(1)
                .iter()
                .position(|c| c.variant.is_none())
                .unwrap();
            b.index[0] = Some(slot);
            let pending = *b.card(1).unwrap();
            assert!(pending.lock_reason().is_some() && pending.refit().is_none());
            assert!(!pending.still_named(api, b.owner));
            b.refresh_variant(api, 1);
            let base = b.card(1).unwrap();
            assert_eq!(base.refit().unwrap().id, id(200));
            assert_eq!(base.origin(), Some("Russo's 1922"));
            let physical = b
                .shelf
                .entries(1)
                .iter()
                .find(|c| c.gun.id == id(200))
                .unwrap();
            assert_eq!(physical.variant, Some("Russo's 1922"));
            assert!(physical.still_named(api, b.owner));
            SIM.with_borrow_mut(|s| {
                s.tree.iter_mut().find(|(_, i)| i.id == id(200)).unwrap().0 = id(17)
            });
            assert!(!physical.still_named(api, b.owner));
        })
    });
}

#[test]
fn audit021_variant_ambiguous_roots_cannot_masquerade_as_stock_or_trigger_refit() {
    with_grant_input(|| {
        duke_appearance(0, true, |api, b, item| {
            assert_eq!(catalog::variant(api, b.owner.inv, item, &mut 160), Err(()));
            b.refresh_variant(api, 1);
            assert!(b.shelf.entries(1).iter().all(|c| c.lock_reason().is_some()
                && !c.grants()
                && c.refit().is_none()
                && !c.still_named(api, b.owner)));
        })
    });
}

#[test]
fn audit021_variant_shelf_spends_160_child_reads_and_rechecks_only_one_gun() {
    with_grant_input(|| {
        duke_appearance(0, false, |api, b, item| {
            // 16 stored rifles consume the entire shelf budget. Neither the
            // 17th rifle nor the pistol may be silently labelled as stock.
            let mut rows = vec![item];
            SIM.with_borrow_mut(|s| {
                for n in 0..17 {
                    let k = 500 + 20 * n;
                    let rifle = Item {
                        id: id(k),
                        hash: FF_SR,
                        slot: SAVED,
                        on: false,
                        kids: 10,
                    };
                    rows.push(rifle);
                    s.tree.push((id(5), rifle));
                    for i in 0..10 {
                        s.tree.push((
                            id(k),
                            Item {
                                id: id(k + i + 1),
                                hash: if i == 0 && n == 16 {
                                    FF_VARIANT
                                } else if i == 0 {
                                    0xA10A_B209
                                } else {
                                    0x1000 + i as u32
                                },
                                slot: FF_ROOT,
                                on: i == 0,
                                kids: 0,
                            },
                        ));
                    }
                }
            });
            b.shelf = catalog::Shelf::default();
            b.shelf.active = true;
            b.guns.clear();
            let calls = || SIM.with_borrow(|s| s.calls);
            let start = calls();
            catalog::longs(
                &Live { api, ped: PED },
                b.owner.inv,
                &rows,
                &[(FF_SR, 2), (DUKE, 1)],
                &mut b.guns,
                Some(&mut b.shelf),
                None,
            );
            assert_eq!(calls() - start, 160 + 2); // 2 additional carry checks
            let last = |b: &Browse| {
                *b.shelf
                    .entries(2)
                    .iter()
                    .find(|c| c.gun.id == id(820))
                    .unwrap()
            };
            assert!(last(b).lock_reason().is_some());
            b.index[0] = b
                .shelf
                .entries(1)
                .iter()
                .position(|c| c.variant == Some("Russo's 1922"));
            assert!(b.card(1).unwrap().lock_reason().is_some());
            let before = calls();
            b.refresh_variant(api, 1);
            assert_eq!(calls() - before, 1 + 10); // one exact record and its own children
            let resolved = b.card(1).unwrap();
            assert_eq!(resolved.gun.id, item.id);
            assert_eq!(resolved.variant, Some("Russo's 1922"));
            assert!(resolved.lock_reason().is_none());
            assert!(last(b).lock_reason().is_some());
            b.refresh_variant(api, 1);
            assert_eq!(calls() - before, 1 + 10);
            b.index[1] = b.shelf.entries(2).iter().position(|c| c.gun.id == id(820));
            b.refresh_variant(api, 2);
            let rifle = b.card(2).unwrap();
            assert_eq!(rifle.gun.id, id(820));
            assert_eq!(rifle.variant, Some(INTERNAL_AFFAIRS));
            assert_eq!(rifle.title(), INTERNAL_AFFAIRS);
            assert!(rifle.refit().is_none());
            assert_eq!(
                b.shelf
                    .entries(2)
                    .iter()
                    .filter(|c| c.variant == rifle.variant)
                    .count(),
                1
            );
            assert_eq!(calls() - before, 2 * (1 + 10));
        });
    });
}

#[test]
fn audit021_recall_missing_sniper_preview_release_and_repeat_are_safe() {
    with_grant_input(|| replay_grant(FF_SR, Case::AuditNavigation));
}

#[path = "access_tests.rs"]
mod access_tests;
