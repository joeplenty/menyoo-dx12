//! Offline replay. Requests only append to the journal. The simulation must
//! independently publish every inventory and hand change on a later frame.
use super::*;
use std::cell::{Cell, RefCell};

const WHO: Owner = Owner {
    ped: [0x1000_5555_eeee_1234, 0x4321_3333_fedc_abcd],
    inv: 0x8100_0002,
    actor: 0x70000,
    locker: [0x4444_aaaa_3333_1111, 0x7777_aaaa_bbbb_8888],
};
const RIFLE: u32 = 0xf6f0_83a9;
const SHOTGUN: u32 = 0x6231_5124;
const SPARE: u32 = 0x2f82_4957;
const PISTOL: u32 = 0x6370_1876;
const SIDEARM: u32 = 0x29eb_8ae0;
const SECOND: u32 = 0xc4e9_d4ed;
const LOANER: u32 = 0x362c_337e;
const CLASSES_FIXTURE: [(u32, u8); 7] = [
    (RIFLE, 2),
    (SHOTGUN, 2),
    (SPARE, 2),
    (PISTOL, 1),
    (SIDEARM, 1),
    (SECOND, 2),
    (LOANER, 1),
];

// Deliberately share the first 64 bits. Matching only a partial GUID is unsafe.
fn guid(hash: u32) -> Id {
    [
        0xf123_9876_aabb_ccdd,
        0x7fff_aaaa_0000_0000 | u64::from(hash),
    ]
}
fn hand(hash: u32) -> (u32, Id) {
    (hash, guid(hash))
}

#[derive(Debug, PartialEq, Eq)]
enum Command {
    Store(Id),
    Take(Id),
    Draw(Id),
}
use Command::*;

struct Sim {
    owner: Owner,
    rows: Vec<Item>,
    worn: Vec<u32>,
    in_hand: Option<(u32, Id)>,
    snapshots: Vec<(Id, Option<wire::Parts>)>,
    no_carry_read: Option<u32>,
    in_vehicle: bool,
    arrive_after_list: Cell<Option<u32>>,
    arrived: Cell<Option<u32>>,
    journal: RefCell<Vec<Command>>,
}

impl Sim {
    fn new() -> Self {
        let mut rows = Vec::new();
        let mut snapshots = Vec::new();
        for ((hash, _), count) in CLASSES_FIXTURE.into_iter().zip([7, 4, 2, 3, 0]) {
            rows.push(Item {
                id: guid(hash),
                hash,
                slot: SAVED,
                ..Item::default()
            });
            snapshots.push((guid(hash), Some(wire::Parts::fixture(count))));
        }
        Self {
            owner: WHO,
            rows,
            snapshots,
            worn: vec![RIFLE, PISTOL],
            in_hand: Some(hand(RIFLE)),
            no_carry_read: None,
            in_vehicle: false,
            arrive_after_list: Cell::new(None),
            arrived: Cell::new(None),
            journal: RefCell::default(),
        }
    }
    fn preview(&self) -> Browse {
        let (owner, guns) = self.list(WHO.actor).unwrap();
        let mut b = Browse {
            owner,
            guns,
            shelf: catalog::Shelf::default(),
            index: [None; 5],
        };
        b.cycle(1);
        b
    }
    fn start(&self) -> Swap {
        let b = self.preview();
        let pair = b.identify(self.in_hand.unwrap()).unwrap();
        Swap::start(self, &b, pair, 0).unwrap()
    }
    fn stored(&mut self, hash: u32) {
        self.worn.retain(|h| *h != hash);
        self.in_hand = None;
    }
    fn check(&self, expected: &[Command]) {
        assert_eq!(self.journal.borrow().as_slice(), expected);
    }
    fn fetching(&mut self) -> Swap {
        let mut tx = self.start();
        self.stored(RIFLE);
        assert_eq!(tx.advance(self, WHO.actor, 10), Ok(Outcome::Wait));
        self.check(&[Store(guid(RIFLE)), Take(guid(SHOTGUN))]);
        tx
    }
}
impl Game for Sim {
    fn context(&self) -> Option<(Id, u32)> {
        (!self.in_vehicle && legal(self.owner.inv)).then_some((self.owner.ped, self.owner.inv))
    }
    fn held(&self) -> Option<(u32, Id)> {
        self.in_hand
    }
    fn list(&self, actor: u64) -> ResultW<(Owner, Vec<Gun>)> {
        self.context().ok_or(STOP)?;
        if actor != self.owner.actor {
            return Err(CHANGED);
        }
        let guns = build_list(&self.rows, &CLASSES_FIXTURE, |hash| {
            (self.no_carry_read != Some(hash)).then(|| self.worn.contains(&hash))
        });
        if let Some(hash) = self.arrive_after_list.take() {
            // Inventory has changed after enumeration and before the direct
            // carry query. The stale list alone would allow a second request.
            self.arrived.set(Some(hash));
        }
        Ok((self.owner, guns))
    }
    fn confirm_room(&self, owner: Owner, occupancy: &[(u32, u8)], class: u8) -> ResultW<()> {
        if owner != self.owner
            || occupancy.iter().any(|&(h, k)| {
                k == class
                    && self
                        .rows
                        .iter()
                        .filter(|r| r.hash == h && r.slot != 0xb0d7_7466)
                        .count()
                        != 1
            })
        {
            return Err(CHANGED);
        }
        Ok(())
    }
    fn occupancy(&self) -> ResultW<Vec<(u32, u8)>> {
        if self.no_carry_read.is_some() {
            return Err(CHANGED);
        }
        let mut v: Vec<_> = CLASSES_FIXTURE
            .into_iter()
            .filter(|(h, _)| self.worn.contains(h) || self.arrived.get() == Some(*h))
            .collect();
        v.sort_unstable();
        Ok(v)
    }
    fn carried(&self, gun: Gun) -> Option<bool> {
        (self.no_carry_read != Some(gun.hash))
            .then(|| self.arrived.get() == Some(gun.hash) || self.worn.contains(&gun.hash))
    }
    fn parts(&self, owner: Owner, gun: Gun) -> Option<wire::Parts> {
        if self.owner != owner
            || !self
                .rows
                .iter()
                .any(|r| r.id == gun.id && r.hash == gun.hash && r.slot == SAVED)
        {
            return None;
        }
        self.snapshots
            .iter()
            .find(|(id, _)| *id == gun.id)?
            .1
            .clone()
    }
    fn request(&self, owner: Owner, gun: Gun, take: bool) {
        assert_eq!(owner, self.owner);
        assert!(self.context().is_some());
        self.journal
            .borrow_mut()
            .push(if take { Take(gun.id) } else { Store(gun.id) });
    }
    fn draw(&self, owner: Owner, gun: Gun) {
        assert_eq!(owner, self.owner);
        assert!(self.context().is_some());
        self.journal.borrow_mut().push(Draw(gun.id));
    }
}

#[test]
fn actual_released_slot_decides_class_and_cycle_wraps_only_available_guns() {
    let sim = Sim::new();
    let mut b = sim.preview();
    assert_eq!(b.identify(hand(PISTOL)).unwrap().1.hash, SIDEARM);
    assert_eq!(b.identify(hand(RIFLE)).unwrap().1.hash, SHOTGUN);
    assert!(b.identify(hand(SHOTGUN)).is_none());
    assert!(b.identify((RIFLE, guid(SPARE))).is_none());
    b.cycle(-1);
    assert_eq!(b.identify(hand(RIFLE)).unwrap().1.hash, SPARE);
    assert_eq!(b.identify(hand(PISTOL)).unwrap().1.hash, SIDEARM);
    b.cycle(1);
    assert_eq!(b.target(2).unwrap().hash, SHOTGUN);
    sim.check(&[]);
}

#[test]
fn delayed_acks_verify_both_guns_and_require_stable_exact_draw() {
    let mut sim = Sim::new();
    let original = sim.snapshots.clone();
    let mut tx = sim.start();
    for now in [5, 300, 1800, 2200] {
        assert_eq!(tx.advance(&sim, WHO.actor, now), Ok(Outcome::Wait));
    }
    sim.check(&[Store(guid(RIFLE))]);
    sim.stored(RIFLE);
    for now in [2210, 2270, 3800, 4510] {
        assert_eq!(tx.advance(&sim, WHO.actor, now), Ok(Outcome::Wait));
    }
    sim.check(&[Store(guid(RIFLE)), Take(guid(SHOTGUN))]);
    sim.worn.push(SHOTGUN);
    for now in [4520, 4570, 4580] {
        assert_eq!(tx.advance(&sim, WHO.actor, now), Ok(Outcome::Wait));
    }
    sim.in_hand = Some(hand(SHOTGUN));
    assert_eq!(tx.advance(&sim, WHO.actor, 4600), Ok(Outcome::Wait));
    sim.in_hand = None;
    assert_eq!(tx.advance(&sim, WHO.actor, 4720), Ok(Outcome::Wait));
    sim.in_hand = Some(hand(SHOTGUN));
    for now in [4800, 4979] {
        assert_eq!(tx.advance(&sim, WHO.actor, now), Ok(Outcome::Wait));
    }
    assert_eq!(tx.advance(&sim, WHO.actor, 4980), Ok(Outcome::Done(7, 4)));
    assert_eq!(sim.snapshots, original);
    assert_eq!(sim.worn, [PISTOL, SHOTGUN]);
    sim.check(&[Store(guid(RIFLE)), Take(guid(SHOTGUN)), Draw(guid(SHOTGUN))]);
}

#[test]
fn auto_drawn_sidearm_uses_its_own_slot_and_no_redundant_draw() {
    let mut sim = Sim::new();
    sim.in_hand = Some(hand(PISTOL));
    let mut tx = sim.start();
    sim.stored(PISTOL);
    assert_eq!(tx.advance(&sim, WHO.actor, 5), Ok(Outcome::Wait));
    sim.worn.push(SIDEARM);
    sim.in_hand = Some(hand(SIDEARM));
    for now in [20, 40] {
        assert_eq!(tx.advance(&sim, WHO.actor, now), Ok(Outcome::Wait));
    }
    assert_eq!(tx.advance(&sim, WHO.actor, 240), Ok(Outcome::Done(3, 0)));
    sim.check(&[Store(guid(PISTOL)), Take(guid(SIDEARM))]);
}

#[test]
fn no_writes_on_stale_preview_missing_parts_or_duplicate_model() {
    for fault in 0..15 {
        let mut sim = Sim::new();
        let b = sim.preview();
        let mut pair = b.identify(hand(RIFLE)).unwrap();
        match fault {
            0 => sim.owner.locker[1] += 1,
            1 => sim.owner.ped[1] += 1,
            2 => sim.owner.inv += 1,
            3 => sim.in_hand = Some((RIFLE, guid(PISTOL))),
            4 => sim.worn.push(SHOTGUN),
            5 | 6 => sim.snapshots[fault - 5].1 = None,
            7 | 8 => {
                let mut duplicate = sim.rows[fault - 7];
                duplicate.id[1] ^= 0x4444;
                if fault == 8 {
                    duplicate.slot = 0xb0d77466
                }
                sim.rows.push(duplicate);
            }
            9 => sim.rows[0].slot = 0x1d2757a5,
            10 => sim.no_carry_read = Some(SHOTGUN),
            11 => sim.rows[1].id[1] ^= 1,
            12 => pair.1 = b.target(1).unwrap(),
            13 => sim.owner.inv = 0xc0000006,
            _ => sim.in_vehicle = true,
        }
        assert!(Swap::start(&sim, &b, pair, 0).is_err(), "fault {fault}");
        sim.check(&[]);
    }
}

#[test]
fn character_vehicle_mission_and_invalid_carry_abort_queued_work() {
    for fault in 0..8 {
        let mut sim = Sim::new();
        let mut tx = sim.start();
        sim.stored(RIFLE);
        let mut actor = WHO.actor;
        match fault {
            0 => actor += 1,
            1 => sim.owner.ped[1] ^= 1,
            2 => sim.owner.inv += 1,
            3 => sim.in_vehicle = true,
            4 => sim.owner.inv = 0xc0000007,
            5 => sim.no_carry_read = Some(RIFLE),
            6 => sim.owner.locker[0] ^= 1,
            _ => sim.worn.extend([RIFLE, SHOTGUN]),
        }
        assert!(tx.advance(&sim, actor, 10).is_err(), "fault {fault}");
        sim.check(&[Store(guid(RIFLE))]);
    }
}

#[test]
fn vacancy_checked_again_before_both_fetch_and_restore() {
    for restore in [false, true] {
        for fault in 0..8 {
            let mut sim = Sim::new();
            let mut tx = sim.start();
            sim.stored(RIFLE);
            if restore {
                assert_eq!(tx.advance(&sim, WHO.actor, 10), Ok(Outcome::Wait));
            }
            match fault {
                0 => sim.worn.push(SPARE), // someone else took this class's vacancy
                1 => sim.worn.clear(),     // the other originally carried weapon vanished
                2 | 3 => {
                    let mut duplicate = sim.rows[fault - 2];
                    duplicate.id[1] ^= 0xaa;
                    sim.rows.push(duplicate);
                }
                4 => sim.rows[1].slot = 0xb0d77466, // target moved to trunk
                5 => sim.rows[0].id[1] ^= 1,
                6 => sim.arrive_after_list.set(Some(RIFLE)),
                _ => sim.arrive_after_list.set(Some(SHOTGUN)),
            }
            let now = if restore { 2700 } else { 10 };
            assert!(
                tx.advance(&sim, WHO.actor, now).is_err(),
                "restore={restore}, race={fault}"
            );
            if fault >= 6 {
                assert!(sim.arrived.get().is_some());
            }
            if restore {
                sim.check(&[Store(guid(RIFLE)), Take(guid(SHOTGUN))]);
            } else {
                sim.check(&[Store(guid(RIFLE))]);
            }
        }
    }
}

#[test]
fn already_carried_second_long_gun_is_not_a_new_occupant() {
    let mut sim = Sim::new();
    sim.worn.push(SPARE);
    let mut tx = sim.fetching();
    assert_eq!(tx.advance(&sim, WHO.actor, 2700), Ok(Outcome::Wait));
    sim.worn.push(RIFLE);
    assert_eq!(tx.advance(&sim, WHO.actor, 2770), Ok(Outcome::Restored));
    sim.check(&[Store(guid(RIFLE)), Take(guid(SHOTGUN)), Take(guid(RIFLE))]);
}

#[test]
fn stalled_fiber_cannot_confirm_a_stale_draw_or_trigger_a_late_restore() {
    let mut sim = Sim::new();
    let mut tx = sim.fetching();
    assert_eq!(tx.advance(&sim, WHO.actor, 5011), Err(VERIFY));
    sim.check(&[Store(guid(RIFLE)), Take(guid(SHOTGUN))]);

    let mut sim = Sim::new();
    let mut tx = sim.fetching();
    sim.worn.push(SHOTGUN);
    sim.in_hand = Some(hand(SHOTGUN));
    for now in [20, 40] {
        assert_eq!(tx.advance(&sim, WHO.actor, now), Ok(Outcome::Wait));
    }
    assert_eq!(tx.advance(&sim, WHO.actor, 3021), Err(VERIFY));
    sim.check(&[Store(guid(RIFLE)), Take(guid(SHOTGUN))]);
}

#[test]
fn interrupted_parts_read_or_changed_tree_never_reports_success() {
    for which in 0..2 {
        for missing in [true, false] {
            let mut sim = Sim::new();
            let mut tx = sim.fetching();
            sim.worn.push(SHOTGUN);
            sim.in_hand = Some(hand(SHOTGUN));
            for now in [30, 50] {
                assert_eq!(tx.advance(&sim, WHO.actor, now), Ok(Outcome::Wait));
            }
            sim.snapshots[which].1 = (!missing).then(|| wire::Parts::fixture(2));
            assert_eq!(
                tx.advance(&sim, WHO.actor, 300),
                Err(if missing { UNREAD } else { MISMATCH })
            );
            sim.check(&[Store(guid(RIFLE)), Take(guid(SHOTGUN))]);
        }
    }
}

#[test]
fn timeout_before_storage_or_unconfirmed_draw_never_reissues() {
    let sim = Sim::new();
    let mut tx = sim.start();
    assert_eq!(tx.advance(&sim, WHO.actor, 3000), Err(VERIFY));
    sim.check(&[Store(guid(RIFLE))]);

    let mut sim = Sim::new();
    let mut tx = sim.fetching();
    sim.worn.push(SHOTGUN);
    assert_eq!(tx.advance(&sim, WHO.actor, 20), Ok(Outcome::Wait));
    sim.in_hand = Some((SHOTGUN, guid(SPARE)));
    assert!(tx.advance(&sim, WHO.actor, 3000).is_err());
    sim.check(&[Store(guid(RIFLE)), Take(guid(SHOTGUN)), Draw(guid(SHOTGUN))]);
}

#[test]
fn fetch_timeout_restores_original_once_only_if_vacancy_and_parts_still_match() {
    for fault in 0..6 {
        let mut sim = Sim::new();
        let mut tx = sim.fetching();
        match fault {
            1 => sim.worn.push(SPARE),
            2 => sim.snapshots[1].1 = None,
            3 => sim.snapshots[0].1 = Some(wire::Parts::fixture(4)),
            _ => {}
        }
        let outcome = tx.advance(&sim, WHO.actor, 2700);
        if (1..=3).contains(&fault) {
            assert!(outcome.is_err());
            sim.check(&[Store(guid(RIFLE)), Take(guid(SHOTGUN))]);
            continue;
        }
        assert_eq!(outcome, Ok(Outcome::Wait));
        assert_eq!(tx.advance(&sim, WHO.actor, 2750), Ok(Outcome::Wait));
        match fault {
            4 => {
                sim.worn.extend([RIFLE, SHOTGUN]); // late second acknowledgment
                assert!(tx.advance(&sim, WHO.actor, 2800).is_err());
            }
            5 => assert!(tx.advance(&sim, WHO.actor, 5500).is_err()),
            _ => {
                sim.worn.push(RIFLE);
                assert_eq!(tx.advance(&sim, WHO.actor, 2800), Ok(Outcome::Restored));
            }
        }
        sim.check(&[Store(guid(RIFLE)), Take(guid(SHOTGUN)), Take(guid(RIFLE))]);
    }
}

#[test]
fn audit019_temp_occupant() {
    for restore in [false, true] {
        let mut sim = Sim::new();
        sim.rows.push(Item {
            id: guid(SECOND),
            hash: SECOND,
            slot: SAVED,
            ..Item::default()
        });
        sim.worn.push(SECOND);
        sim.snapshots
            .push((guid(SECOND), Some(wire::Parts::fixture(3))));
        let mut tx = sim.start();
        sim.stored(RIFLE);
        if restore {
            assert_eq!(tx.advance(&sim, WHO.actor, 10), Ok(Outcome::Wait));
        }
        // This loaner is carried, but never offered as a locker weapon.
        sim.rows.iter_mut().find(|r| r.hash == SPARE).unwrap().slot = 0x1111_2222;
        sim.worn.push(SPARE);
        assert!(
            !sim.list(WHO.actor)
                .unwrap()
                .1
                .iter()
                .any(|g| g.hash == SPARE)
        );
        let occupied = sim.occupancy().unwrap();
        assert!(occupied.contains(&(SPARE, 2)));
        assert_eq!(occupied.iter().filter(|x| x.1 == 2).count(), 2);
        let at = if restore { 2700 } else { 10 };
        assert_eq!(tx.advance(&sim, WHO.actor, at), Err(CHANGED));
        if restore {
            sim.check(&[Store(guid(RIFLE)), Take(guid(SHOTGUN))]);
        } else {
            sim.check(&[Store(guid(RIFLE))]);
        }
    }
}

#[test]
fn audit019_existing_temporary_occupant_can_stay_but_cannot_change() {
    for changed in [true, false] {
        let mut sim = Sim::new();
        sim.rows.iter_mut().find(|r| r.hash == SPARE).unwrap().slot = 0x1111_2222;
        sim.worn.push(SPARE);
        let mut tx = sim.fetching();
        if changed {
            sim.stored(SPARE);
            sim.rows.push(Item {
                hash: SECOND,
                id: guid(SECOND),
                slot: 0x1111_2222,
                ..Item::default()
            });
            sim.worn.push(SECOND);
        }
        sim.worn.push(SHOTGUN);
        sim.in_hand = Some(hand(SHOTGUN));
        if changed {
            assert_eq!(tx.advance(&sim, WHO.actor, 20), Err(CHANGED));
        } else {
            assert_eq!(tx.advance(&sim, WHO.actor, 20), Ok(Outcome::Wait));
            assert_eq!(tx.advance(&sim, WHO.actor, 40), Ok(Outcome::Wait));
            assert_eq!(tx.advance(&sim, WHO.actor, 220), Ok(Outcome::Done(7, 4)));
        }
        sim.check(&[Store(guid(RIFLE)), Take(guid(SHOTGUN))]);
    }
}

#[test]
fn audit019_short_slot_loaner_and_unreadable_capacity_stop_requests() {
    for restore in [false, true] {
        let mut sim = Sim::new();
        sim.in_hand = Some(hand(PISTOL));
        let mut tx = sim.start();
        sim.stored(PISTOL);
        if restore {
            assert_eq!(tx.advance(&sim, WHO.actor, 10), Ok(Outcome::Wait));
        }
        sim.rows.push(Item {
            hash: LOANER,
            id: guid(LOANER),
            slot: 0x1111_2222,
            ..Item::default()
        });
        sim.worn.push(LOANER);
        assert_eq!(
            tx.advance(&sim, WHO.actor, if restore { 2700 } else { 10 }),
            Err(CHANGED)
        );
        if restore {
            sim.check(&[Store(guid(PISTOL)), Take(guid(SIDEARM))]);
        } else {
            sim.check(&[Store(guid(PISTOL))]);
        }
    }
    let mut sim = Sim::new();
    let b = sim.preview();
    sim.no_carry_read = Some(SPARE);
    assert!(Swap::start(&sim, &b, b.identify(hand(RIFLE)).unwrap(), 0).is_err());
    sim.check(&[]);
}

#[test]
fn audit019_restore_requires_the_original_copy_and_a_fresh_carry_read() {
    for fault in 0..5 {
        let mut sim = Sim::new();
        let mut tx = sim.fetching();
        assert_eq!(tx.advance(&sim, WHO.actor, 2700), Ok(Outcome::Wait));
        sim.worn.push(RIFLE);
        match fault {
            0 => sim.in_hand = Some((RIFLE, guid(SPARE))),
            1 => {
                let mut twin = sim.rows[0];
                twin.id[1] ^= 0x9999;
                sim.rows.push(twin);
            }
            2 => sim.arrive_after_list.set(Some(SHOTGUN)),
            3 => sim.rows[0].id[1] ^= 0x9999,
            _ => sim.no_carry_read = Some(RIFLE),
        }
        assert!(tx.advance(&sim, WHO.actor, 2800).is_err(), "fault={fault}");
        sim.check(&[Store(guid(RIFLE)), Take(guid(SHOTGUN)), Take(guid(RIFLE))]);
    }
}

#[test]
fn audit019_interrupted_store_recovers_once_without_taking_the_target() {
    for fault in 0..4 {
        let mut sim = Sim::new();
        let mut tx = sim.start();
        tx.interrupt_store();
        assert_eq!(tx.advance(&sim, WHO.actor, 10), Ok(Outcome::Wait));
        sim.check(&[Store(guid(RIFLE))]);
        tx.interrupt_store();
        sim.stored(RIFLE);
        match fault {
            1 => sim.in_hand = Some(hand(PISTOL)),
            2 => {
                sim.rows.iter_mut().find(|r| r.hash == SPARE).unwrap().slot = 0x1111_2222;
                sim.worn.push(SPARE);
            }
            3 => sim.snapshots[0].1 = Some(wire::Parts::fixture(2)),
            _ => {}
        }
        let result = tx.advance(&sim, WHO.actor, 30);
        if fault != 0 {
            assert!(result.is_err());
            sim.check(&[Store(guid(RIFLE))]);
            continue;
        }
        assert_eq!(result, Ok(Outcome::Wait));
        tx.interrupt_store();
        assert_eq!(tx.advance(&sim, WHO.actor, 100), Ok(Outcome::Wait));
        sim.worn.push(RIFLE);
        assert_eq!(tx.advance(&sim, WHO.actor, 200), Ok(Outcome::Restored));
        sim.check(&[Store(guid(RIFLE)), Take(guid(RIFLE))]);
    }
}

#[test]
fn audit019_late_interruption_observes_the_already_submitted_take() {
    let mut sim = Sim::new();
    let mut tx = sim.fetching();
    tx.interrupt_store();
    sim.worn.push(SHOTGUN);
    sim.in_hand = Some(hand(SHOTGUN));
    for now in [20, 30] {
        assert_eq!(tx.advance(&sim, WHO.actor, now), Ok(Outcome::Wait));
        tx.interrupt_store();
    }
    assert_eq!(tx.advance(&sim, WHO.actor, 250), Ok(Outcome::Done(7, 4)));
    sim.check(&[Store(guid(RIFLE)), Take(guid(SHOTGUN))]);
}
