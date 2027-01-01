use super::super::variant_fit::Node;
use super::*;

const OWNER: Owner = Owner {
    actor: 42,
    ped: [1, 1],
    locker: [1, 2],
    inv: 7,
};
const G: Id = [1, 3];
const STANDARD: Id = [1, 4];
const ATTACHMENT: Id = [1, 5];
const INACTIVE: Id = [1, 6];
const A: Id = [1, 7];
const B: Id = [1, 8];
const FF: u32 = 0xF6F0_83A9;
const POACHER: &str = "Island Poacher FF-50";

fn gun(hash: u32) -> Gun {
    Gun {
        id: G,
        hash,
        class: 2,
        worn: false,
        name: models::name(hash).unwrap(),
    }
}

fn stock(hash: u32) -> Tree {
    let f = model(hash).unwrap();
    // Both children belong to the same accessory slot, not the firearm root.
    let (accessory, part) = (0xF00D_0001, 0xF00D_0002);
    Tree::from([
        (
            STANDARD,
            Node {
                parent: G,
                slot: f.root,
                hash: f.body,
                on: true,
            },
        ),
        (
            ATTACHMENT,
            Node {
                parent: STANDARD,
                slot: accessory,
                hash: part,
                on: true,
            },
        ),
        (
            INACTIVE,
            Node {
                parent: STANDARD,
                slot: accessory,
                hash: 11,
                on: false,
            },
        ),
    ])
}

#[test]
fn refit_rejects_a_duplicate_body_nested_under_the_original() {
    let mut t = stock(FF);
    let f = model(FF).unwrap();
    let child = t.get_mut(&ATTACHMENT).unwrap();
    child.slot = f.root;
    child.hash = f.body;
    assert_eq!(current(FF, G, &t), Err(INVALID_ROOT));
}

fn piece(hash: u32, title: &str, on: bool) -> Node {
    let (part, slot) = variants::component(hash, title).unwrap();
    Node {
        parent: G,
        hash: part,
        slot,
        on,
    }
}

fn begin(hash: u32, from: Option<&'static str>, to: Option<&'static str>, rows: &Tree) -> Switch {
    Switch::new(OWNER, gun(hash), from, to, rows.clone(), 0).unwrap()
}

#[test]
fn refit_roundtrip_all_121_cards_preserves_inactive_and_active_parts() {
    let mut count = 0;
    for &hash in models::HASHES {
        for title in variants::names(hash) {
            let original = stock(hash);
            let mut t = original.clone();
            let mut s = begin(hash, None, Some(title), &t);
            assert_eq!(s.plan(&t, 0), Ok(Action::Wait));
            assert_eq!(s.plan(&t, 110), Ok(Action::Add));
            assert_eq!(s.plan(&t, 310), Ok(Action::Wait));
            let named = piece(hash, title, false);
            assert_eq!((s.fit.part, s.fit.slot), (named.hash, named.slot));
            t.insert(A, named);
            assert_eq!(s.plan(&t, 410), Ok(Action::Set(A, true)));
            assert_eq!(s.plan(&t, 510), Ok(Action::Wait));
            t.get_mut(&A).unwrap().on = true;
            assert!(current(hash, G, &t).is_err());
            assert_eq!(s.plan(&t, 610), Ok(Action::Set(STANDARD, false)));
            assert_eq!(s.plan(&t, 710), Ok(Action::Wait));
            t.get_mut(&STANDARD).unwrap().on = false;
            assert_eq!(s.plan(&t, 810), Ok(Action::Wait));
            assert_eq!(s.plan(&t, 1010), Ok(Action::Wait));
            assert_eq!(s.plan(&t, 1110), Ok(Action::Done));
            assert_eq!(current(hash, G, &t), Ok(Some(title)));

            // The same gun can go back to its original standard body.
            // The newly acquired appearance remains owned but inactive.
            let mut back = begin(hash, Some(title), None, &t);
            assert_eq!(back.plan(&t, 150), Ok(Action::Set(STANDARD, true)));
            t.get_mut(&STANDARD).unwrap().on = true;
            assert_eq!(back.plan(&t, 300), Ok(Action::Set(A, false)));
            t.get_mut(&A).unwrap().on = false;
            assert_eq!(back.plan(&t, 400), Ok(Action::Wait));
            assert_eq!(back.plan(&t, 700), Ok(Action::Done));
            assert_eq!(current(hash, G, &t), Ok(None));
            assert_eq!(t.remove(&A), Some(named));
            assert_eq!(t, original);
            count += 1;
        }
    }
    assert_eq!(count, 121);
}

#[test]
fn refit_owned_sibling_skips_booking_and_handles_auto_fit() {
    let hash = 0x13A8_DC79;
    let mut t = stock(hash);
    let first = "Fincredible Laird 350";
    let second = "Hunter's Laird 350";
    t.get_mut(&STANDARD).unwrap().on = false;
    t.insert(A, piece(hash, first, true));
    t.insert(B, piece(hash, second, false));
    let mut s = begin(hash, Some(first), Some(second), &t);
    assert_eq!(s.plan(&t, 140), Ok(Action::Set(B, true)));
    assert_eq!(s.plan(&t, 280), Ok(Action::Wait));
    t.get_mut(&B).unwrap().on = true;
    t.get_mut(&A).unwrap().on = false;
    assert_eq!(s.plan(&t, 420), Ok(Action::Wait));
    assert_eq!(s.plan(&t, 720), Ok(Action::Done));
    assert_eq!(current(hash, G, &t), Ok(Some(second)));
}

#[test]
fn refit_rejects_noop_incomplete_ambiguous_and_stale_initial_state() {
    let initial = stock(FF);
    assert!(Switch::new(OWNER, gun(FF), None, None, initial.clone(), 0).is_err());
    assert!(Switch::new(OWNER, gun(FF), Some(POACHER), None, initial.clone(), 0).is_err());
    assert!(
        Switch::new(
            OWNER,
            gun(FF),
            None,
            Some("Internal Affairs FF-SR"),
            initial.clone(),
            0
        )
        .is_err()
    );
    assert!(
        Switch::new(
            OWNER,
            Gun {
                worn: true,
                ..gun(FF)
            },
            None,
            Some(POACHER),
            initial.clone(),
            0
        )
        .is_err()
    );
    let mut stale = begin(FF, None, Some(POACHER), &initial);
    let mut t = initial.clone();
    t.get_mut(&ATTACHMENT).unwrap().on = false;
    assert_eq!(stale.plan(&t, 140), Err(CHANGED));
    for fault in 0..10 {
        let mut t = initial.clone();
        match fault {
            0 => t.clear(),
            1 => {
                t.insert(A, t[&STANDARD]);
            }
            2 => {
                t.insert(A, piece(FF, POACHER, true));
            }
            3 => {
                t.insert(A, piece(FF, POACHER, false));
                t.insert(B, t[&A]);
            }
            4 => t.get_mut(&STANDARD).unwrap().on = false,
            5 => {
                t.clear();
                t.insert(A, piece(FF, POACHER, true));
            }
            6 => {
                t.insert(
                    A,
                    Node {
                        hash: 19,
                        ..t[&STANDARD]
                    },
                );
            }
            7 => t.get_mut(&ATTACHMENT).unwrap().parent = [0, 0],
            8 => {
                t.get_mut(&ATTACHMENT).unwrap().parent = INACTIVE;
                t.get_mut(&INACTIVE).unwrap().parent = ATTACHMENT;
            }
            _ => {
                t.insert(
                    A,
                    Node {
                        parent: STANDARD,
                        ..piece(FF, POACHER, false)
                    },
                );
            }
        }
        assert!(current(FF, G, &t).is_err(), "fault {fault}");
    }
}

#[test]
fn refit_aborts_on_foreign_additions_replacement_and_changed_descendants() {
    for fault in 0..9 {
        let mut t = stock(FF);
        let mut s = begin(FF, None, Some(POACHER), &t);
        assert_eq!(s.plan(&t, 100), Ok(Action::Add));
        t.insert(A, piece(FF, POACHER, false));
        assert_eq!(s.plan(&t, 200), Ok(Action::Set(A, true)));
        match fault {
            0 => {
                let old = t.remove(&A).unwrap();
                t.insert(B, old);
            }
            1 => {
                t.insert(B, t[&A]);
            }
            2 => {
                t.insert(B, t[&INACTIVE]);
            }
            3 => {
                t.remove(&STANDARD);
            }
            4 => t.get_mut(&ATTACHMENT).unwrap().on = false,
            5 => t.get_mut(&INACTIVE).unwrap().hash += 1,
            6 => t.get_mut(&A).unwrap().parent = STANDARD,
            7 => t.get_mut(&ATTACHMENT).unwrap().slot += 1,
            _ => {
                t.remove(&A);
            }
        }
        assert_eq!(s.plan(&t, 300), Err(MISMATCH), "fault {fault}");
    }
}

#[test]
fn refit_partial_equip_restores_source_before_disabling_target_and_never_retries() {
    let mut t = stock(FF);
    t.insert(A, piece(FF, POACHER, false));
    let mut s = begin(FF, None, Some(POACHER), &t);
    assert_eq!(s.plan(&t, 120), Ok(Action::Set(A, true)));
    t.get_mut(&STANDARD).unwrap().on = false;
    assert_eq!(s.plan(&t, 220), Ok(Action::Set(STANDARD, true)));
    t.get_mut(&A).unwrap().on = true;
    assert_eq!(s.plan(&t, 320), Ok(Action::Wait));
    t.get_mut(&STANDARD).unwrap().on = true;
    assert_eq!(s.plan(&t, 420), Ok(Action::Set(A, false)));
    assert_eq!(s.plan(&t, 520), Ok(Action::Wait));
    t.get_mut(&A).unwrap().on = false;
    assert_eq!(s.plan(&t, 620), Ok(Action::Wait));
    assert_eq!(s.plan(&t, 920), Err(REVERTED));
    assert_eq!(current(FF, G, &t), Ok(None));
}

#[test]
fn refit_bound_when_old_root_will_not_clear() {
    let mut t = stock(FF);
    let mut s = begin(FF, None, Some(POACHER), &t);
    assert_eq!(s.plan(&t, 120), Ok(Action::Add));
    t.insert(A, piece(FF, POACHER, true));
    assert_eq!(s.plan(&t, 220), Ok(Action::Set(STANDARD, false)));
    assert_eq!(s.plan(&t, 3200), Ok(Action::Wait));
    assert_eq!(s.plan(&t, REVERT_MS), Ok(Action::Set(A, false)));
    assert_eq!(s.plan(&t, MAX_MS - 1), Ok(Action::Wait));
    assert_eq!(s.plan(&t, MAX_MS), Err(UNVERIFIED));
}

#[test]
fn audit021_variant_nine_siblings_one_duke_returns_to_stock_with_original_parts() {
    const DUKE: u32 = 0x6370_1876;
    let original = stock(DUKE);
    let mut t = original.clone();
    let mut last = STANDARD;
    let mut prev = None;
    let names: Vec<_> = variants::names(DUKE).collect();
    assert_eq!(names.len(), 9);
    for (n, title) in names.into_iter().enumerate() {
        let id = [1, 100 + n as u64];
        let mut s = begin(DUKE, prev, Some(title), &t);
        assert_eq!(s.plan(&t, 110), Ok(Action::Add));
        t.insert(id, piece(DUKE, title, true));
        assert_eq!(s.plan(&t, 220), Ok(Action::Set(last, false)));
        t.get_mut(&last).unwrap().on = false;
        assert_eq!(s.plan(&t, 330), Ok(Action::Wait));
        assert_eq!(s.plan(&t, 630), Ok(Action::Done));
        assert_eq!(current(DUKE, G, &t), Ok(Some(title)));
        prev = Some(title);
        last = id;
    }
    let mut s = begin(DUKE, prev, None, &t);
    assert_eq!(s.plan(&t, 110), Ok(Action::Set(STANDARD, true)));
    t.get_mut(&STANDARD).unwrap().on = true;
    assert_eq!(s.plan(&t, 220), Ok(Action::Set(last, false)));
    t.get_mut(&last).unwrap().on = false;
    assert_eq!(s.plan(&t, 330), Ok(Action::Wait));
    assert_eq!(s.plan(&t, 630), Ok(Action::Done));
    assert_eq!(current(DUKE, G, &t), Ok(None));
    assert_eq!(t.len(), original.len() + 9);
    for (id, before) in &original {
        assert_eq!(t.get(id), Some(before));
    }
    assert!(
        t.iter()
            .all(|(id, row)| original.contains_key(id) || !row.on)
    );
}
