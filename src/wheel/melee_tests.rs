//! Replay a knife-to-baton exchange through the actual L1 controller path.
use super::*;

const KNIFE: u32 = 0x4969_611C;
const BATON: u32 = 0x3043_58ED;
const BAT: u32 = 0x29E4_8687;

enum Case {
    Reopen,
    MissedReport,
    AlreadyTaking,
    BatOnly,
}

fn replay_case(case: Case) {
    let _guard = crate::TEST_INPUT_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let _restore = Restore::begin();
    let old = (
        *FRAME.lock().unwrap(),
        std::mem::replace(&mut *CLASSES.lock().unwrap(), mixed(true)),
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
    let result = std::panic::catch_unwind(|| replay_body(case));
    *FRAME.lock().unwrap() = old.0;
    *CLASSES.lock().unwrap() = old.1;
    crate::RAW_HID_PAD_LAST_MS.store(old.2, Ordering::Release);
    crate::RAW_HID_PAD_KIND.store(old.3, Ordering::Release);
    crate::RAW_HID_PAD_MASK.store(old.4, Ordering::Release);
    crate::RAW_HID_PAD_RX_BITS.store(old.5, Ordering::Release);
    crate::RAW_HID_PAD_RY_BITS.store(old.6, Ordering::Release);
    BRIDGE
        .detached_cam_pad_combo
        .store(old.7, Ordering::Release);
    POLL.store(old.8, Ordering::Release);
    FIBER_MS.store(old.9, Ordering::Release);
    RAW_UNTIL.store(old.10, Ordering::Release);
    CAN_ADD.store(old.11, Ordering::Release);
    if let Err(e) = result {
        std::panic::resume_unwind(e);
    }
}

fn replay_body(case: Case) {
    let knife = !matches!(case, Case::BatOnly);
    SIM.with_borrow_mut(|s| {
        s.others.push(BAT);
        if knife {
            s.others.push(KNIFE);
        }
        for (n, hash, slot, on) in [
            (120, KNIFE, SAVED, knife),
            (121, BATON, SAVED, false),
            (122, BAT, 0x1D27_57A5, true),
        ] {
            s.tree.push((
                id(5),
                Item {
                    id: id(n),
                    hash,
                    slot,
                    on,
                    kids: 0,
                },
            ));
        }
    });
    let mut r = Runner::default();
    let api = Api {
        init,
        push,
        call,
        wait,
        register,
        module: 1,
    };
    let start = Instant::now();
    let ms = hook_monotonic_ms();
    let step = |r: &mut Runner, offset: u64, mask: u32| {
        let at = start + Duration::from_millis(offset);
        let open = mask & 0x400 != 0;
        let axis = if open { -0.7f32 } else { 0.0 };
        crate::RAW_HID_PAD_RX_BITS.store(axis.to_bits(), Ordering::Release);
        crate::RAW_HID_PAD_RY_BITS.store(axis.to_bits(), Ordering::Release);
        crate::RAW_HID_PAD_MASK.store(mask, Ordering::Release);
        crate::RAW_HID_PAD_LAST_MS.store(crate::monotonic_ms(), Ordering::Release);
        *FRAME.lock().unwrap() = Some(Frame {
            at,
            open,
            ped: ACTOR,
            selected: SHORT,
        });
        r.tick_at(&api, at, ms + offset);
        SIM.with_borrow(|s| assert!(!s.bad, "unexpected native {:x}", s.op));
    };
    step(&mut r, 0, 0x400);
    step(&mut r, 30, 0x500);
    let view = hud().unwrap();
    assert_eq!(view.candidate, Some(BATON));
    if knife {
        assert!(view.title.contains("Swap"), "{view:?}");
    } else {
        assert!(view.title.contains("Blunt"), "{view:?}");
        assert!(!view.title.contains("Take out"));
        assert!(view.hint.contains("No change"));
    }
    step(&mut r, 70, 0);
    if !knife {
        assert!(
            !engaged(),
            "blocked selection must not enter the transfer queue"
        );
        assert_eq!(hud().unwrap().title, "Carried melee weapon kept");
    }
    step(&mut r, 410, 0);
    if !knife {
        assert!(!engaged());
        SIM.with_borrow(|s| assert!(s.writes.is_empty()));
        return;
    }
    SIM.with_borrow_mut(|s| {
        assert_eq!(s.writes, [Write::Store(id(120))]);
        s.others.retain(|&v| v != KNIFE);
        s.tree.iter_mut().find(|x| x.1.id == id(120)).unwrap().1.on = false;
    });
    let taking = matches!(case, Case::AlreadyTaking);
    if taking {
        step(&mut r, 425, 0);
    }
    if matches!(case, Case::MissedReport) {
        crate::RAW_HID_PAD_LAST_MS.store(0, Ordering::Release);
        r.tick_at(&api, start + Duration::from_millis(440), ms + 440);
    } else {
        step(&mut r, 440, 0x400);
    }
    assert!(engaged());
    SIM.with_borrow(|s| assert_eq!(s.writes.len(), if taking { 2 } else { 1 }));
    step(&mut r, 475, 0);
    let (hash, key) = if taking {
        (BATON, id(121))
    } else {
        (KNIFE, id(120))
    };
    SIM.with_borrow_mut(|s| {
        assert_eq!(s.writes, [Write::Store(id(120)), Write::Take(key)]);
        s.others.push(hash);
        s.tree.iter_mut().find(|x| x.1.id == key).unwrap().1.on = true;
        s.held = Some((hash, key));
    });
    for offset in [510, 555, 760, 850] {
        step(&mut r, offset, 0);
    }
    assert!(!engaged());
    assert_eq!(
        hud().unwrap().title,
        if taking {
            "Weapon equipped"
        } else {
            "Previous melee weapon restored"
        }
    );
    if !taking {
        assert!(hud().unwrap().detail.contains("Combat Knife"));
    }
    SIM.with_borrow(|s| {
        assert_eq!(s.writes, [Write::Store(id(120)), Write::Take(key)]);
        assert!(s.others.contains(&BAT) && s.others.contains(&SHORT));
    });
}

#[test]
fn audit021_melee_reopen_while_storing_recovers_knife() {
    replay_case(Case::Reopen);
}
#[test]
fn audit021_melee_missing_report_recovers_knife() {
    replay_case(Case::MissedReport);
}
#[test]
fn audit021_melee_reopen_after_take_does_not_duplicate() {
    replay_case(Case::AlreadyTaking);
}
#[test]
fn audit021_melee_bat_only_shows_block_before_release() {
    replay_case(Case::BatOnly);
}
