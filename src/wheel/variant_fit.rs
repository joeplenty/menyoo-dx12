//! Finish a confirmed fresh locker grant. The caller proves the GUID was
//! absent before the grant. This stage never looks up a gun by model, gives
//! another gun or touches any older copy. Kerosene weaponmods.cpp and
//! gun_base.h describe the shared root slot (MIT, see LICENSE-Kerosene).
use super::super::{Fit, book_part};
use super::*;
use std::collections::BTreeMap;

const UNSUPPORTED: &str = "Variant data mismatch";
const PENDING: &str = "Base gun stored · Variant unconfirmed";
const REJECTED: &str = "Base gun stored · Variant rejected";

fn resolve(hash: u32, title: &str) -> Option<Fit> {
    let (part, slot) = variants::component(hash, title)?;
    let model = stock::base_fit(hash)?;
    if part == 0 || model.body == 0 || model.body == part || slot == 0 || slot != model.root {
        return None;
    }
    Some(Fit {
        part,
        slot,
        ..model
    })
}

pub(super) fn supported(hash: u32, title: &str) -> bool {
    resolve(hash, title).is_some()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Node {
    pub(super) parent: Id,
    pub(super) hash: u32,
    pub(super) slot: u32,
    pub(super) on: bool,
}
pub(super) type Tree = BTreeMap<Id, Node>;

fn checked_gun(api: &Api, o: Owner, gun: Gun) -> ResultW<Item> {
    let raw = api.record(o.inv.into(), gun.id).map_err(|_| UNREAD)?;
    let item = raw.item().map_err(|_| UNREAD)?;
    if raw.parent() != o.locker || item.hash != gun.hash || item.slot != SAVED {
        return Err(CHANGED);
    }
    Ok(item)
}

// Keep inactive parts too. Only the standard body's fitted bit may change
// among the initial records. All its original children must stay intact.
pub(super) fn tree(api: &Api, o: Owner, gun: Gun) -> ResultW<Tree> {
    let root = checked_gun(api, o, gun)?;
    let mut out = Tree::new();
    let mut queue = vec![(root, 0)];
    while let Some((p, depth)) = queue.pop() {
        if depth >= 8 || p.kids as usize > 192 - out.len() {
            return Err(UNREAD);
        }
        for i in 0..p.kids {
            let item = api.child(o.inv.into(), p.id, i).map_err(|_| UNREAD)?;
            let row = Node {
                parent: p.id,
                hash: item.hash,
                slot: item.slot,
                on: item.on,
            };
            if !valid_id(item.id)
                || item.hash == 0
                || [gun.id, o.locker].contains(&item.id)
                || out.insert(item.id, row).is_some()
            {
                return Err(UNREAD);
            }
            if item.kids > 0 {
                queue.push((item, depth + 1));
            }
        }
    }
    if checked_gun(api, o, gun)?.kids != root.kids {
        return Err(CHANGED);
    }
    Ok(out)
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Step {
    Wait,
    Add,
    Equip(Id),
    Unfit(Id),
    Done,
}

pub(super) struct Apply {
    fit: Fit,
    bound: Option<(u64, Owner, Gun)>,
    start: Option<u64>,
    next: u64,
    initial: Option<(Tree, Id, u64)>,
    submitted: bool,
    target: Option<Id>,
    equipped: bool,
    cleared: bool,
    verified: Option<u64>,
    closed: bool,
}

impl Apply {
    pub(super) fn new(hash: u32, title: &'static str) -> ResultW<Self> {
        Ok(Self {
            fit: resolve(hash, title).ok_or(UNSUPPORTED)?,
            bound: None,
            start: None,
            next: 0,
            initial: None,
            submitted: false,
            target: None,
            equipped: false,
            cleared: false,
            verified: None,
            closed: false,
        })
    }

    fn check(&mut self, base: u64, o: Owner, gun: Gun, now: u64) -> ResultW<bool> {
        let key = (base, o, gun);
        if self.closed
            || base <= 0x10000
            || !legal(o.inv)
            || !valid_id(o.locker)
            || !valid_id(o.ped)
            || !valid_id(gun.id)
            || gun.id == o.locker
            || gun.hash != self.fit.gun
            || gun.worn
            || !matches!(gun.class, 1 | 2)
            || *self.bound.get_or_insert(key) != key
        {
            return Err(CHANGED);
        }
        let started = *self.start.get_or_insert(now);
        if now < started || now - started >= 6000 {
            return Err(PENDING);
        }
        if now < self.next {
            return Ok(false);
        }
        self.next = now.saturating_add(80);
        Ok(true)
    }

    fn plan(&mut self, id: Id, rows: Tree, now: u64) -> ResultW<Step> {
        let f = self.fit;
        let mut standard = None;
        let mut variant = None;
        for (&key, part) in &rows {
            if part.parent != id || part.slot != f.slot {
                continue;
            }
            if part.hash == f.body {
                if standard.replace((key, part.on)).is_some() {
                    return Err(MISMATCH);
                }
            } else if part.hash == f.part {
                if variant.replace((key, part.on)).is_some() {
                    return Err(MISMATCH);
                }
            } else if part.on {
                return Err(MISMATCH);
            }
        }

        // Give the default subassembly time to arrive before snapshotting it.
        if !self.submitted {
            if variant.is_some() {
                return Err(MISMATCH);
            }
            let Some((stock, true)) = standard else {
                self.initial = None;
                return Ok(Step::Wait);
            };
            let Some((original, old, since)) = &self.initial else {
                self.initial = Some((rows, stock, now));
                return Ok(Step::Wait);
            };
            if *old != stock {
                return Err(CHANGED);
            }
            if original != &rows {
                self.initial = Some((rows, stock, now));
                return Ok(Step::Wait);
            }
            if now.saturating_sub(*since) < 100 {
                return Ok(Step::Wait);
            }
            self.submitted = true;
            return Ok(Step::Add);
        }

        let (original, stock, _) = self.initial.as_ref().ok_or(MISMATCH)?;
        let (sid, stock_on) = standard.ok_or(MISMATCH)?;
        if sid != *stock || rows.len() != original.len() + usize::from(variant.is_some()) {
            return Err(MISMATCH);
        }
        for (&key, &before) in original {
            let mut expected = before;
            if key == sid {
                expected.on = stock_on;
            }
            if rows.get(&key) != Some(&expected) {
                return Err(MISMATCH);
            }
        }
        let Some((target, on)) = variant else {
            return if self.target.is_some() {
                Err(CHANGED)
            } else {
                Ok(Step::Wait)
            };
        };
        if *self.target.get_or_insert(target) != target {
            return Err(CHANGED);
        }
        if !on {
            if self.cleared || self.verified.is_some() {
                return Err(MISMATCH);
            }
            if self.equipped {
                return Ok(Step::Wait);
            }
            self.equipped = true;
            return Ok(Step::Equip(target));
        }
        // The standard takes precedence if both are marked fitted. Do not
        // unfit it until the exact named item is independently observed on.
        if stock_on {
            if self.verified.is_some() {
                return Err(MISMATCH);
            }
            if self.cleared {
                return Ok(Step::Wait);
            }
            self.cleared = true;
            return Ok(Step::Unfit(sid));
        }
        Ok(
            if now.saturating_sub(*self.verified.get_or_insert(now)) >= 250 {
                Step::Done
            } else {
                Step::Wait
            },
        )
    }

    pub(super) fn tick(
        &mut self,
        base: u64,
        live: &Live<'_>,
        o: Owner,
        gun: Gun,
        now: u64,
    ) -> ResultW<bool> {
        let result = self.advance(base, live, o, gun, now);
        if result != Ok(false) {
            self.closed = true;
        }
        result
    }

    fn advance(
        &mut self,
        base: u64,
        live: &Live<'_>,
        o: Owner,
        gun: Gun,
        now: u64,
    ) -> ResultW<bool> {
        if !self.check(base, o, gun, now)? {
            return Ok(false);
        }
        let unchanged =
            || live.context() == Some((o.ped, o.inv)) && live.carried(gun) == Some(false);
        if !unchanged() {
            return Err(CHANGED);
        }
        let api = live.api;
        let rows = tree(api, o, gun)?;
        let step = self.plan(gun.id, rows, now)?;
        if step == Step::Wait {
            return Ok(false);
        }
        if !unchanged() {
            return Err(CHANGED);
        }
        let f = self.fit;
        let check_root = |id: Id, hash: u32, on: bool| -> ResultW<()> {
            let raw = api.record(o.inv.into(), id).map_err(|_| UNREAD)?;
            let part = raw.item().map_err(|_| UNREAD)?;
            if raw.parent() != gun.id || part.hash != hash || part.slot != f.slot || part.on != on {
                return Err(CHANGED);
            }
            Ok(())
        };
        let stock = self.initial.as_ref().ok_or(MISMATCH)?.1;
        match step {
            Step::Add => {
                check_root(stock, f.body, true)?;
                let reply = book_part(base, o.ped, o.inv, gun.id, f, true);
                log(format_args!(
                    "wheel variant model={:08X} part={:08X} route={} code={}",
                    gun.hash, f.part, reply.route, reply.code
                ));
                if reply.code != 0 {
                    return Err(REJECTED);
                }
            }
            Step::Equip(id) => {
                check_root(id, f.part, false)?;
                api.equip(o.inv.into(), id, f.slot);
            }
            Step::Unfit(id) => {
                check_root(self.target.ok_or(MISMATCH)?, f.part, true)?;
                check_root(id, f.body, true)?;
                api.equip(o.inv.into(), id, 0);
            }
            Step::Done => {
                check_root(self.target.ok_or(MISMATCH)?, f.part, true)?;
                check_root(stock, f.body, false)?;
                return Ok(true);
            }
            Step::Wait => return Ok(false),
        }
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const G: Id = [1, 9];
    const STOCK: Id = [2, 9];
    const STOCK_PART: Id = [3, 9];
    const TARGET: Id = [4, 9];
    const FF: u32 = 0xF6F0_83A9;
    const TITLE: &str = "Island Poacher FF-50";

    fn begin(hash: u32, title: &'static str) -> (Apply, Tree) {
        let mut a = Apply::new(hash, title).unwrap();
        let stock = Node {
            parent: G,
            hash: a.fit.body,
            slot: a.fit.slot,
            on: true,
        };
        let mut t = Tree::from([
            (STOCK, stock),
            (
                STOCK_PART,
                Node {
                    parent: STOCK,
                    hash: 123,
                    slot: 456,
                    on: true,
                },
            ),
        ]);
        assert_eq!(a.plan(G, Tree::new(), 0), Ok(Step::Wait));
        assert_eq!(a.plan(G, t.clone(), 100), Ok(Step::Wait));
        assert_eq!(a.plan(G, t.clone(), 200), Ok(Step::Add));
        assert_eq!(a.plan(G, t.clone(), 400), Ok(Step::Wait));
        t.insert(
            TARGET,
            Node {
                hash: a.fit.part,
                on: false,
                ..stock
            },
        );
        (a, t)
    }

    #[test]
    fn wheel_variant_plan_preserves_standard_children_for_all_121_cards() {
        let mut count = 0;
        for &hash in models::HASHES {
            for title in variants::names(hash) {
                assert!(supported(hash, title));
                let (mut a, mut t) = begin(hash, title);
                assert_eq!(variants::label(hash, a.fit.part, a.fit.slot), Some(title));
                assert_eq!(a.plan(G, t.clone(), 500), Ok(Step::Equip(TARGET)));
                assert_eq!(a.plan(G, t.clone(), 600), Ok(Step::Wait));
                t.get_mut(&TARGET).unwrap().on = true;
                assert_eq!(a.plan(G, t.clone(), 700), Ok(Step::Unfit(STOCK)));
                assert_eq!(a.plan(G, t.clone(), 800), Ok(Step::Wait));
                t.get_mut(&STOCK).unwrap().on = false;
                assert_eq!(a.plan(G, t.clone(), 900), Ok(Step::Wait));
                assert_eq!(a.plan(G, t.clone(), 1050), Ok(Step::Wait));
                assert_eq!(a.plan(G, t, 1200), Ok(Step::Done));
                count += 1;
            }
        }
        assert_eq!(count, 121);
    }

    #[test]
    fn wheel_variant_plan_rejects_changed_parent_duplicate_or_missing_stock() {
        for fault in 0..8 {
            let (mut a, mut t) = begin(FF, TITLE);
            match fault {
                0 => t.get_mut(&TARGET).unwrap().parent = [1, 10],
                1 => t.get_mut(&TARGET).unwrap().slot += 1,
                2 => {
                    t.insert([8, 8], t[&TARGET]);
                }
                3 => {
                    t.remove(&STOCK);
                }
                4 => t.get_mut(&STOCK_PART).unwrap().on = false,
                5 => t.get_mut(&STOCK_PART).unwrap().hash += 1,
                6 => {
                    t.insert([7, 7], t[&STOCK]);
                }
                _ => {
                    t.remove(&STOCK_PART);
                }
            }
            assert!(a.plan(G, t, 900).is_err());
        }
        let (mut a, mut t) = begin(FF, TITLE);
        assert_eq!(a.plan(G, t.clone(), 500), Ok(Step::Equip(TARGET)));
        let mut n = t.remove(&TARGET).unwrap();
        n.on = true;
        t.insert([4, 8], n);
        assert_eq!(a.plan(G, t, 600), Err(CHANGED));
    }

    #[test]
    fn wheel_variant_pins_owner_and_exact_new_guid_and_times_out() {
        let owner = Owner {
            ped: [4, 2],
            locker: [5, 6],
            inv: 1,
            actor: 3,
        };
        let gun = Gun {
            id: G,
            hash: FF,
            class: 2,
            name: "FF-50",
            worn: false,
        };
        let mut a = Apply::new(FF, TITLE).unwrap();
        assert_eq!(
            (a.fit.body, a.fit.slot, a.fit.part),
            (0x8B6E8985, 0x3339B2CD, 0x811509A3)
        );
        assert!(!supported(0x2F824957, TITLE));
        assert!(!supported(FF, "FF-50"));
        let mut check = |owner, gun, now| a.check(0x100000, owner, gun, now);
        assert_eq!(check(owner, gun, 100), Ok(true));
        assert_eq!(check(owner, Gun { id: [1, 10], ..gun }, 300), Err(CHANGED));
        assert_eq!(check(owner, Gun { worn: true, ..gun }, 400), Err(CHANGED));
        assert_eq!(check(Owner { actor: 7, ..owner }, gun, 500), Err(CHANGED));
        assert_eq!(
            check(
                Owner {
                    inv: 0xc0000006,
                    ..owner
                },
                gun,
                600
            ),
            Err(CHANGED)
        );
        assert_eq!(check(owner, gun, 6100), Err(PENDING));
    }
}
