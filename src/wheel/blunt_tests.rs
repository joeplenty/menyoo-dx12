//! Exercise the L1 controller down to VISE and the main-thread grant queue.
//! Only the actual engine inventory add is replaced by a receipt callback.
use super::*;

const BAT: u32 = 0x29E4_8687;
const WRENCH: u32 = 0x2ADA_4BA0;
const KNIFE: u32 = 0x4969_611C;
const FIST: u32 = 0x5595_784F;

struct SaveState(Vec<(u32, u8)>, bool);
impl Drop for SaveState {
    fn drop(&mut self) {
        std::mem::swap(
            &mut *CLASSES.lock().unwrap_or_else(|e| e.into_inner()),
            &mut self.0,
        );
        CAN_ADD.store(self.1, Ordering::Release);
        gear::clear_mock_requests();
    }
}

fn with_fist(f: impl FnOnce(&Api, &mut Runner)) {
    let _guard = crate::TEST_INPUT_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let _restore = Restore::begin();
    let _classes = SaveState(
        std::mem::replace(&mut *CLASSES.lock().unwrap(), mixed(true)),
        CAN_ADD.load(Ordering::Relaxed),
    );
    gear::clear_mock_requests();
    SIM.with_borrow_mut(|s| {
        s.held = Some((FIST, id(0)));
        s.others.push(KNIFE);
        s.tree.push((
            id(5),
            Item {
                id: id(120),
                hash: KNIFE,
                slot: SAVED,
                on: true,
                kids: 0,
            },
        ));
    });
    let api = Api {
        init,
        push,
        call,
        wait,
        register,
        module: 1,
    };
    f(&api, &mut Runner::default());
    SIM.with_borrow(|s| {
        assert!(!s.bad, "unexpected native {:x}", s.op);
        assert_eq!(s.carried, FF50);
        assert!(s.others.contains(&SHORT) && s.others.contains(&KNIFE));
        assert!(s.writes.iter().all(|w| matches!(w, Write::Select(_))));
    });
}

fn frame(open: bool) -> Frame {
    Frame {
        at: Instant::now(),
        open,
        ped: ACTOR,
        selected: FIST,
    }
}
fn step(r: &mut Runner, api: &Api, ms: u64, pad: u16) {
    let open = pad & LB != 0;
    r.stick = if open { (1., 0.) } else { (0., 0.) };
    r.drive(api, frame(open), Some(pad), ms);
}
fn choose(r: &mut Runner, api: &Api, hash: u32, t: u64) {
    step(r, api, t, LB);
    let index = items::ITEMS
        .iter()
        .filter(|x| x.1 == items::BLUNT)
        .position(|x| x.0 == hash)
        .unwrap();
    for i in 0..=index {
        step(r, api, t + 10 + i as u64 * 20, LB | RIGHT);
        step(r, api, t + 20 + i as u64 * 20, LB);
    }
    let panel = hud().unwrap();
    assert_eq!(panel.candidate, Some(hash));
    assert!(
        panel.title.contains("3:00")
            && panel.title.contains("/26")
            && panel.title.contains("Spawn"),
        "{panel:?}"
    );
    assert!(engaged());
    assert!(!CAN_ADD.load(Ordering::Acquire));
}
fn release(r: &mut Runner, api: &Api, hash: u32, t: u64) {
    choose(r, api, hash, t);
    step(r, api, t + 80, 0);
    step(r, api, t + 410, 0);
}

#[test]
fn audit022_blunt_bat_and_pipe_wrench_from_fist_keep_knife_and_guns() {
    for h in [BAT, WRENCH] {
        with_fist(|api, r| {
            let before = wire::parts(api, INV as u32, id(5), id(6), FF50).unwrap();
            release(r, api, h, 0);
            assert!(r.gear.is_some(), "{:?}", hud());
            let mut requests = Vec::new();
            gear::mock_dispatch(frame(false), |owner, hash| {
                assert_eq!(owner.actor, ACTOR);
                assert_eq!(owner.inv, INV as u32);
                assert_eq!(owner.ped, PED);
                requests.push(hash);
                true
            });
            assert_eq!(requests, [h]);
            gear::mock_dispatch(frame(false), |_, _| panic!("duplicate issue"));
            step(r, api, 460, 0);
            assert!(engaged());
            SIM.with_borrow_mut(|s| {
                assert!(s.writes.is_empty());
                s.others.push(h);
                s.tree.push((
                    id(5),
                    Item {
                        id: id(121),
                        hash: h,
                        slot: 0x1D27_57A5,
                        on: true,
                        kids: 0,
                    },
                ));
            });
            step(r, api, 550, 0);
            SIM.with_borrow_mut(|s| {
                assert_eq!(s.writes, [Write::Select(h)]);
                s.held = Some((h, id(121)));
            });
            step(r, api, 580, 0);
            assert!(engaged());
            step(r, api, 770, 0);
            assert_eq!(hud().unwrap().title, "Weapon equipped");
            assert!(!engaged());
            assert_eq!(
                wire::parts(api, INV as u32, id(5), id(6), FF50),
                Some(before)
            );
            // Observed and equipped is distinct from a queued request. If
            // a one-use tool is later consumed, another may be requested.
            SIM.with_borrow_mut(|s| {
                s.others.retain(|x| *x != h);
                s.tree.retain(|(_, row)| row.hash != h);
                s.held = Some((FIST, id(0)));
            });
            let mut next = Runner::default();
            release(&mut next, api, h, 1000);
            assert!(next.gear.is_some());
            gear::mock_dispatch(frame(false), |_, hash| {
                requests.push(hash);
                true
            });
            assert_eq!(requests, [h, h]);
        });
    }
}

#[test]
fn audit022_blunt_cancel_preview_reopen_and_actor_change_never_issue() {
    for case in 0..4 {
        with_fist(|api, r| {
            match case {
                0 => step(r, api, 0, LB),
                1 => {
                    choose(r, api, BAT, 0);
                    step(r, api, 70, LB | CIRCLE)
                }
                2 | 3 => release(r, api, BAT, 0),
                _ => unreachable!(),
            }
            if case < 2 {
                step(r, api, 80, 0);
                step(r, api, 410, 0);
            } else if case == 2 {
                step(r, api, 460, LB)
            }
            let mut f = frame(false);
            if case == 3 {
                f.ped += 1
            }
            gear::mock_dispatch(f, |_, _| panic!("unexpected grant"));
            step(r, api, 490, 0);
            gear::mock_dispatch(frame(false), |_, _| panic!("stale grant"));
            assert!(!engaged());
            SIM.with_borrow(|s| assert!(s.writes.is_empty()));
        });
    }
}

#[test]
fn audit022_blunt_rejected_or_pending_or_not_held_never_reports_success() {
    for case in 0..3 {
        with_fist(|api, r| {
            release(r, api, BAT, 0);
            let mut n = 0;
            gear::mock_dispatch(frame(false), |_, _| {
                n += 1;
                case != 0
            });
            if case == 2 {
                SIM.with_borrow_mut(|s| s.others.push(BAT));
            }
            step(r, api, 430, 0);
            step(r, api, 3300, 0);
            assert_eq!(n, 1);
            assert_ne!(hud().unwrap().title, "Weapon equipped");
            assert!(!engaged());
            if case != 2 {
                let mut r2 = Runner::default();
                release(&mut r2, api, BAT, 4000);
                gear::mock_dispatch(frame(false), |_, _| {
                    n += 1;
                    false
                });
                assert_eq!(n, if case == 0 { 2 } else { 1 });
                SIM.with_borrow(|s| assert!(s.writes.is_empty()));
            }
        });
    }
}

#[test]
fn audit022_blunt_all_26_missing_candidates_exclude_unread_and_existing() {
    let blunts: Vec<_> = items::ITEMS
        .iter()
        .filter(|x| x.1 == items::BLUNT)
        .collect();
    assert_eq!(blunts.len(), 26);
    let mut out = Vec::new();
    gear::offer_blunts(&[], &mut out, |_| Some(false));
    assert_eq!(out.len(), 26);
    for (&(hash, class, name), g) in blunts.into_iter().zip(&out) {
        assert_eq!((hash, class, name), (g.hash, g.class, g.name));
        assert!(gear::summon(*g));
        assert!(!gear::summon(Gun { worn: true, ..*g }));
        assert!(!gear::summon(Gun { id: id(90), ..*g }));
    }
    let mut out = Vec::new();
    let row = Item {
        id: id(90),
        hash: BAT,
        slot: 0xB0D77466,
        on: false,
        kids: 0,
    };
    gear::offer_blunts(&[row], &mut out, |h| {
        if h == WRENCH { None } else { Some(false) }
    });
    assert_eq!(out.len(), 24);
    assert!(out.iter().all(|g| g.hash != WRENCH && g.hash != BAT));
}

#[test]
fn audit022_blunt_late_locker_or_carried_arrival_suppresses_add() {
    for on in [false, true] {
        with_fist(|api, r| {
            choose(r, api, BAT, 0);
            step(r, api, 80, 0);
            SIM.with_borrow_mut(|s| {
                if on {
                    s.others.push(BAT)
                }
                s.tree.push((
                    id(5),
                    Item {
                        id: id(121),
                        hash: BAT,
                        slot: 0x1D2757A5,
                        on,
                        kids: 0,
                    },
                ));
            });
            step(r, api, 410, 0);
            gear::mock_dispatch(frame(false), |_, _| panic!("late duplicate"));
            assert!(!engaged());
            SIM.with_borrow(|s| assert!(s.writes.is_empty()));
        })
    }
}
