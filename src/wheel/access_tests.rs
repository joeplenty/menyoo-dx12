//! Replay the same physical Sony input with a real wheel, with only the
//! Menyoo fallback panel and with a temporary inventory that has no wardrobe.
use super::*;

fn run(inv: u64, mounted: bool, test: impl FnOnce(&Api, &mut Runner)) {
    let _restore = Restore::begin();
    gear::clear_mock_requests();
    grant::ISSUES.with_borrow_mut(Vec::clear);
    ALL_WEAPONS_DRIVEBY_WAS_ACTIVE.store(mounted, Ordering::Release);
    SIM.with_borrow_mut(|s| {
        *s = Inventory::fixture();
        s.mounted = mounted;
        s.inventory_override = Some(inv);
        if inv != INV {
            s.tree.clear();
        }
    });
    let api = Api {
        init,
        push,
        call,
        wait,
        register,
        module: 1,
    };
    test(&api, &mut Runner::default());
    SIM.with_borrow(|s| assert!(!s.bad, "unexpected native {:x}", s.op));
    grant::ISSUES.with_borrow(|v| assert!(v.is_empty()));
    gear::clear_mock_requests();
}

fn step(api: &Api, r: &mut Runner, t: u64, buttons: u32, quick: bool) -> Frame {
    crate::RAW_HID_PAD_RX_BITS.store(0f32.to_bits(), Ordering::Relaxed);
    crate::RAW_HID_PAD_RY_BITS.store(1f32.to_bits(), Ordering::Relaxed);
    crate::RAW_HID_PAD_MASK.store(buttons, Ordering::Release);
    crate::RAW_HID_PAD_LAST_MS.store(crate::monotonic_ms(), Ordering::Release);
    let now = Instant::now();
    let f = Frame {
        ped: ACTOR,
        open: quick,
        at: now,
        selected: FF50,
    };
    *FRAME.lock().unwrap() = Some(f);
    r.tick_at(api, now, 10000 + t);
    f
}

#[test]
fn audit022_access_all_temporary_bags_with_or_without_driveby_never_book_storage() {
    with_grant_input(|| {
        for inv in 0xc0000006u64..=0xc0000008 {
            for mounted in [false, true] {
                run(inv, mounted, |api, r| {
                    step(api, r, 0, 0x400, true);
                    let b = r.preview.as_ref().expect("temporary browse");
                    assert_eq!(b.owner.inv as u64, inv);
                    assert_eq!(b.owner.locker, [0; 2]);
                    assert!(
                        b.shelf
                            .entries(2)
                            .iter()
                            .any(|c| c.gun.hash == FF50 && c.gun.worn && c.lock_reason().is_none())
                    );
                    assert!(
                        b.shelf
                            .entries(2)
                            .iter()
                            .all(|c| !c.grants() && c.refit().is_none())
                    );
                    step(api, r, 20, 0x600, true);
                    let panel = hud().unwrap();
                    assert_eq!(panel.candidate, Some(K17));
                    assert!(panel.title.contains("Temp grant"), "{panel:?}");
                    step(api, r, 50, 0, false);
                    let f = step(api, r, 390, 0, false);
                    let mut issued = 0;
                    gear::mock_dispatch(f, |o, h| {
                        assert_eq!((o.inv as u64, h), (inv, K17));
                        issued += 1;
                        true
                    });
                    assert_eq!(issued, 1, "{:?}", hud());
                    step(api, r, 460, 0, false);
                    SIM.with_borrow_mut(|s| {
                        assert!(s.writes.is_empty());
                        s.others.push(K17)
                    });
                    step(api, r, 500, 0, false);
                    SIM.with_borrow_mut(|s| {
                        assert_eq!(s.writes, [Write::Select(K17)]);
                        s.held = Some((K17, id(44)));
                    });
                    step(api, r, 555, 0, false);
                    step(api, r, 745, 0, false);
                    assert_eq!(hud().unwrap().title, "Weapon equipped");
                    SIM.with_borrow(|s| {
                        assert_eq!(s.writes, [Write::Select(K17)]);
                        assert!(s.tree.is_empty())
                    });
                });
            }
        }
    })
}

#[test]
fn audit022_access_stable_vehicle_swap_and_temporary_owner_change() {
    with_grant_input(|| {
        run(INV, true, |api, r| {
            r.stick = (-1., 0.);
            let mut drive = |open, buttons, ms| {
                r.drive(
                    api,
                    Frame {
                        at: Instant::now(),
                        open,
                        ped: ACTOR,
                        selected: if ms >= 700 {
                            KVGA
                        } else if ms >= 500 {
                            0
                        } else {
                            FF50
                        },
                    },
                    Some(buttons),
                    ms,
                )
            };
            drive(true, LB, 0);
            drive(true, LB | RIGHT, 20);
            assert_eq!(hud().unwrap().candidate, Some(KVGA));
            drive(false, 0, 40);
            drive(false, 0, 235);
            drive(false, 0, 440);
            drive(false, 0, 465);
            SIM.with_borrow_mut(|s| {
                assert_eq!(s.writes, [Write::Store(id(6))]);
                s.carry(0);
            });
            drive(false, 0, 520);
            drive(false, 0, 550);
            SIM.with_borrow_mut(|s| {
                assert!(s.writes.contains(&Write::Take(id(10))));
                s.carry(KVGA);
            });
            drive(false, 0, 625);
            drive(false, 0, 655);
            SIM.with_borrow_mut(|s| {
                s.held = Some((KVGA, id(10)));
            });
            drive(false, 0, 710);
            drive(false, 0, 980);
            assert_eq!(hud().unwrap().title, SUCCESS);
        });
        run(0xc0000006, true, |api, r| {
            step(api, r, 0, 0x400, true);
            step(api, r, 20, 0x600, true);
            step(api, r, 40, 0, false);
            SIM.with_borrow_mut(|s| s.inventory_override = Some(0xc0000007));
            let f = step(api, r, 400, 0, false);
            gear::mock_dispatch(f, |_, _| panic!("changed inventory"));
            assert!(!engaged());
            SIM.with_borrow(|s| assert!(s.writes.is_empty()));
        });
    })
}

#[test]
fn audit022_access_panel_demands_new_press_and_late_native_wheel_disarms() {
    with_grant_input(|| {
        for late in [false, true] {
            run(0xc0000008, true, |api, r| {
                for (t, mask) in [
                    (0, 0x400),
                    (305, 0x600),
                    (599, 0x600),
                    (610, 0x600),
                    (640, 0x400),
                ] {
                    step(api, r, t, mask, false);
                    assert!(!engaged());
                }
                assert!(r.panel_only && r.preview.is_some());
                step(api, r, 700, 0x600, false);
                assert!(engaged());
                assert_eq!(hud().unwrap().candidate, Some(K17));
                if late {
                    step(api, r, 730, 0x600, true);
                    assert!(!engaged());
                }
                step(api, r, 780, 0, false);
                let f = step(api, r, 1110, 0, false);
                let mut count = 0;
                gear::mock_dispatch(f, |_, h| {
                    assert_eq!(h, K17);
                    count += 1;
                    true
                });
                assert_eq!(count, usize::from(!late));
                SIM.with_borrow(|s| assert!(s.writes.is_empty()));
            });
        }
    })
}

#[test]
fn audit022_access_unavailable_or_shooting_not_mislabeled_as_movement() {
    with_grant_input(|| {
        for (inv, shooting, reason) in [
            (0, false, "Inventory loading"),
            (u32::MAX as u64, false, "Inventory loading"),
            (0, true, "Inventory loading"),
        ] {
            run(inv, true, |api, r| {
                SIM.with_borrow_mut(|s| s.shooting = shooting);
                step(api, r, 0, 0x400, true);
                assert_eq!(hud().unwrap().title, reason);
                assert!(!engaged());
                SIM.with_borrow(|s| assert!(s.writes.is_empty()));
            });
        }
    })
}

// Replay a live mission without a personal locker. Both native HUD and L1
// fallback must work while the current weapon is still firing.
#[test]
fn audit023_mission_shooting_switch_retries_selection_and_never_grants_twice() {
    with_grant_input(|| {
        for inv in 0xc0000006u64..=0xc0000008 {
            for mounted in [true, false] {
                for quick in [true, false] {
                    for owned in [true, false] {
                        run(inv, mounted, |api, r| {
                            SIM.with_borrow_mut(|s| {
                                s.shooting = true;
                                if owned {
                                    s.others.push(K17)
                                }
                            });
                            step(api, r, 0, 0x400, quick);
                            step(api, r, 640, 0x400, quick);
                            assert!(r.preview.is_some(), "{:?}", hud());
                            step(api, r, 680, 0x600, quick);
                            assert_eq!(hud().unwrap().candidate, Some(K17));
                            step(api, r, 700, 0, false);
                            let f = step(api, r, 1040, 0, false);
                            let mut sent = 0;
                            for _ in 0..4 {
                                gear::mock_dispatch(f, |o, h| {
                                    assert_eq!((o.inv as u64, h), (inv, K17));
                                    sent += 1;
                                    true
                                });
                            }
                            assert_eq!(sent, usize::from(!owned), "{:?}", hud());
                            if !owned {
                                SIM.with_borrow_mut(|s| s.others.push(K17));
                            }
                            step(api, r, 1080, 0, false);
                            step(api, r, 1150, 0, false);
                            SIM.with_borrow(|s| assert_eq!(s.writes, [Write::Select(K17)]));
                            step(api, r, 1380, 0, false);
                            SIM.with_borrow_mut(|s| {
                                assert_eq!(s.writes, [Write::Select(K17), Write::Select(K17)]);
                                s.held = Some((K17, id(44)));
                            });
                            step(api, r, 1420, 0, false);
                            step(api, r, 1630, 0, false);
                            step(api, r, 2400, 0, false);
                            assert_eq!(hud().unwrap().title, "Weapon equipped");
                            gear::mock_dispatch(f, |_, _| panic!("duplicate issue"));
                            SIM.with_borrow(|s| assert!(s.tree.is_empty() && s.writes.len() == 2));
                        });
                    }
                }
            }
        }
    })
}

#[test]
fn audit023_mission_stop_retry_on_other_weapon_owner_pause_or_reopen() {
    with_grant_input(|| {
        for fault in 0..=6 {
            run(0xc0000007, true, |api, r| {
                SIM.with_borrow_mut(|s| {
                    s.shooting = true;
                    s.others.push(K17)
                });
                step(api, r, 0, 0x400, true);
                step(api, r, 20, 0x600, true);
                step(api, r, 50, 0, false);
                step(api, r, 390, 0, false);
                SIM.with_borrow(|s| assert_eq!(s.writes, [Write::Select(K17)]));
                SIM.with_borrow_mut(|s| match fault {
                    0 => s.held = Some((KVGA, id(10))),
                    1 => s.inventory_override = Some(0xc0000006),
                    2 => GAME_PAUSED_LIVE.store(true, Ordering::Release),
                    3 => s.others.clear(),
                    4 => s.held = Some((K17, id(44))),
                    _ => {}
                });
                step(api, r, 440, if fault == 5 { 0x400 } else { 0 }, fault == 5);
                if fault == 4 {
                    SIM.with_borrow_mut(|s| s.held = Some((KVGA, id(10))));
                }
                if fault == 0 {
                    SIM.with_borrow_mut(|s| s.held = Some((FF50, id(6))));
                }
                if fault == 6 {
                    step(api, r, 480, 0, true);
                }
                for t in (700..=3600).step_by(100) {
                    let f = step(api, r, t, 0, false);
                    gear::mock_dispatch(f, |_, _| panic!("unexpected issue"));
                }
                let expected = 1;
                SIM.with_borrow(|s| {
                    assert_eq!(s.writes.len(), expected, "fault {fault}");
                    assert!(s.writes.iter().all(|w| *w == Write::Select(K17)));
                });
                assert!(!engaged());
                assert_ne!(hud().map(|h| h.title), Some("Weapon equipped".into()));
            })
        }
    })
}

#[test]
fn audit023_mission_personal_inventory_preview_while_shooting_is_read_only() {
    with_grant_input(|| {
        run(INV, true, |api, r| {
            SIM.with_borrow_mut(|s| s.shooting = true);
            step(api, r, 0, 0x400, true);
            assert!(r.preview.is_some(), "{:?}", hud());
            step(api, r, 40, 0, false);
            SIM.with_borrow(|s| assert!(s.writes.is_empty()));
        })
    })
}

fn start_mission(api: &Api, r: &mut Runner, owned: bool) {
    SIM.with_borrow_mut(|s| {
        s.shooting = true;
        if owned {
            s.others.push(K17);
        }
    });
    step(api, r, 0, 0x400, true);
    step(api, r, 20, 0x600, true);
    step(api, r, 50, 0, false);
    let f = step(api, r, 390, 0, false);
    let mut issues = 0;
    gear::mock_dispatch(f, |_, h| {
        assert_eq!(h, K17);
        issues += 1;
        true
    });
    assert_eq!(issues, usize::from(!owned));
}
fn wait_for_draw(api: &Api, r: &mut Runner, t: u64) {
    let f = step(api, r, t, 0, false);
    gear::mock_dispatch(f, |_, _| panic!("unexpected duplicate"));
    assert_ne!(hud().map(|h| h.title), Some("Weapon equipped".into()));
}
#[test]
fn audit024_mission_delayed_issue_draw_and_brief_reversion() {
    with_grant_input(|| {
        for inv in 0xc0000006..=0xc0000008 {
            for owned in [false, true] {
                run(inv, true, |api, r| {
                    start_mission(api, r, owned);
                    for t in (400..=12000).step_by(100) {
                        wait_for_draw(api, r, t);
                    }
                    assert!(r.gear.is_some(), "request was dropped");
                    assert!(!engaged() && !using_wheel() && needs_main(1));
                    SIM.with_borrow_mut(|s| {
                        if !owned {
                            assert!(s.writes.is_empty());
                            s.others.push(K17);
                        } else {
                            assert!(s.writes.len() > 4);
                        }
                    });
                    for t in (12100..=22000).step_by(100) {
                        wait_for_draw(api, r, t);
                    }
                    let n = SIM.with_borrow(|s| s.writes.len());
                    assert!(n > 4 && n <= 35, "requests {n}");
                    SIM.with_borrow_mut(|s| s.held = Some((K17, id(44))));
                    wait_for_draw(api, r, 22030);
                    SIM.with_borrow_mut(|s| s.held = Some((FF50, id(6))));
                    for t in (22100..=24000).step_by(100) {
                        wait_for_draw(api, r, t);
                    }
                    SIM.with_borrow_mut(|s| {
                        assert!(s.writes.len() > n);
                        assert!(s.writes.iter().all(|w| *w == Write::Select(K17)));
                        s.held = Some((K17, id(44)));
                    });
                    step(api, r, 24100, 0, false);
                    step(api, r, 24300, 0, false);
                    assert_eq!(hud().unwrap().title, "Weapon equipped");
                    assert!(r.gear.is_none() && !engaged());
                    let n = SIM.with_borrow(|s| s.writes.len());
                    SIM.with_borrow_mut(|s| s.held = Some((FF50, id(6))));
                    step(api, r, 27500, 0, false);
                    SIM.with_borrow(|s| assert_eq!(s.writes.len(), n));
                });
            }
        }
    })
}
#[test]
fn audit024_mission_cancel_replace_and_delayed_arrival() {
    with_grant_input(|| {
        for how in 0..=4 {
            for owned in [false, true] {
                run(0xc0000007, false, |api, r| {
                    start_mission(api, r, owned);
                    for t in (400..=4500).step_by(100) {
                        wait_for_draw(api, r, t);
                    }
                    assert!(r.gear.is_some());
                    let n = SIM.with_borrow(|s| s.writes.len());
                    match how {
                        0 => {
                            step(api, r, 4600, 8, false);
                            assert_eq!(hud().unwrap().title, "Pending equip canceled");
                        }
                        1 => {
                            step(api, r, 4600, 0x400, true);
                            assert!(r.preview.is_some(), "same press must reopen");
                        }
                        2 => {
                            SIM.with_borrow_mut(|s| s.inventory_override = Some(0xc0000008));
                            step(api, r, 4600, 0, false);
                        }
                        3 => {
                            SIM.with_borrow_mut(|s| s.held = Some((KVGA, id(10))));
                            step(api, r, 4600, 0, false);
                        }
                        _ => {
                            GAME_PAUSED_LIVE.store(true, Ordering::Release);
                            step(api, r, 4600, 0, false);
                            GAME_PAUSED_LIVE.store(false, Ordering::Release);
                        }
                    };
                    assert!(r.gear.is_none());
                    SIM.with_borrow_mut(|s| {
                        if !owned {
                            s.others.push(K17)
                        }
                    });
                    for t in (4800..=9100).step_by(100) {
                        wait_for_draw(api, r, t);
                    }
                    SIM.with_borrow(|s| assert_eq!(s.writes.len(), n));
                    assert!(!engaged() && !using_wheel());
                });
            }
        }
    })
}
#[test]
fn audit024_mission_no_counter_overflow_or_request_storm() {
    with_grant_input(|| {
        run(0xc0000008, true, |api, r| {
            start_mission(api, r, true);
            for t in (400..=600000).step_by(100) {
                wait_for_draw(api, r, t);
            }
            SIM.with_borrow(|s| {
                assert!((256..=620).contains(&s.writes.len()), "{}", s.writes.len())
            });
            SIM.with_borrow_mut(|s| s.held = Some((K17, id(44))));
            step(api, r, 600100, 0, false);
            step(api, r, 600300, 0, false);
            assert_eq!(hud().unwrap().title, "Weapon equipped");
        })
    })
}
