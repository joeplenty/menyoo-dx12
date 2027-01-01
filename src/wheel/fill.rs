//! Fill an unused place of the selected carry class. The locker request
//! itself does not check capacity. There is never a store or rollback here.
use super::*;

const FULL: &str = "No free slot for this type";
const UNCONFIRMED: &str = "Slot fill unconfirmed";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Stage {
    Taking,
    Drawing,
    Closed,
}

pub(super) struct Fill {
    pub(super) owner: Owner,
    pub(super) to: Gun,
    // Unlisted temporary and ambiguous guns occupy places too.
    expected: Vec<(u32, u8)>,
    // Every previously eligible worn gun must keep the same ID. Only
    // same-class guns and the requested one need a recursive parts read.
    retained: Vec<Gun>,
    parts: Vec<(Gun, wire::Parts)>,
    stage: Stage,
    since: u64,
    stable: Option<u64>,
}

fn unique(rows: &[Gun], gun: Gun) -> bool {
    let mut matches = rows
        .iter()
        .filter(|r| r.id == gun.id || (r.hash == gun.hash && (r.worn || gun.worn)));
    matches.next() == Some(&gun) && matches.next().is_none()
}

fn check_rows(rows: &[Gun], carried: &[(u32, u8)], retained: &[Gun], target: Gun) -> ResultW<()> {
    if !unique(rows, target)
        || retained.iter().any(|&g| !unique(rows, g))
        || rows.iter().filter(|g| g.class <= 2).any(|g| {
            let pair = (g.hash, g.class);
            g.worn != carried.contains(&pair)
                || (g.worn && *g != target && !retained.contains(g))
                || carried.iter().any(|&(h, c)| h == g.hash && c != g.class)
        })
    {
        return Err(CHANGED);
    }
    Ok(())
}

impl Fill {
    pub(super) fn start(
        g: &impl Game,
        b: &Browse,
        to: Gun,
        before_carried: &[(u32, u8)],
        now: u64,
    ) -> ResultW<Self> {
        let o = b.owner;
        if !legal(o.inv)
            || !valid_id(o.ped)
            || !valid_id(o.locker)
            || !valid_id(to.id)
            || to.id == o.locker
            || to.worn
            || !matches!(to.class, 1 | 2)
            || models::name(to.hash).is_none()
            || b.target(to.class) != Some(to)
            || g.context() != Some((o.ped, o.inv))
        {
            return Err(CHANGED);
        }
        // Occupancy is a sorted, complete snapshot from the carry native,
        // independent of which locker rows can be used as swap sources.
        let mut count = [0usize; 2];
        let mut prev = 0;
        for &(hash, class) in before_carried {
            if hash <= prev
                || !matches!(class, 1 | 2)
                || models::name(hash).is_none()
                || hash == to.hash
            {
                return Err(CHANGED);
            }
            prev = hash;
            count[usize::from(class - 1)] += 1;
        }
        if count.iter().any(|&n| n > 2) || count[usize::from(to.class - 1)] >= 2 {
            return Err(FULL);
        }
        let retained: Vec<_> = b
            .guns
            .iter()
            .filter(|gun| gun.class <= 2 && gun.worn)
            .copied()
            .collect();
        check_rows(&b.guns, before_carried, &retained, to)?;
        let (owner, rows) = g.list(o.actor)?;
        if owner != o || catalog::copies(&rows, to.hash) != catalog::copies(&b.guns, to.hash) {
            return Err(CHANGED);
        }
        check_rows(&rows, before_carried, &retained, to)?;
        let mut parts = Vec::new();
        for gun in
            std::iter::once(to).chain(retained.iter().copied().filter(|gun| gun.class == to.class))
        {
            parts.push((gun, g.parts(o, gun).ok_or(UNREAD)?));
        }
        g.confirm_room(o, before_carried, to.class)?;
        if g.occupancy()?.as_slice() != before_carried
            || g.carried(to) != Some(false)
            || g.context() != Some((o.ped, o.inv))
        {
            return Err(CHANGED);
        }
        let mut expected = before_carried.to_vec();
        expected.push((to.hash, to.class));
        expected.sort_unstable();
        g.request(o, to, true);
        Ok(Self {
            owner: o,
            to,
            expected,
            retained,
            parts,
            stage: Stage::Taking,
            since: now,
            stable: None,
        })
    }

    fn verify(&self, g: &impl Game) -> ResultW<()> {
        let o = self.owner;
        let (owner, rows) = if self.stage == Stage::Taking {
            g.arriving(o.actor, self.to)?
        } else {
            g.list(o.actor)?
        };
        if owner != o {
            return Err(CHANGED);
        }
        check_rows(
            &rows,
            &self.expected,
            &self.retained,
            Gun {
                worn: true,
                ..self.to
            },
        )?;
        for (gun, snapshot) in &self.parts {
            if g.parts(o, *gun).ok_or(UNREAD)? != *snapshot {
                return Err(MISMATCH);
            }
        }
        if g.occupancy()? != self.expected
            || g.carried(self.to) != Some(true)
            || g.context() != Some((o.ped, o.inv))
        {
            return Err(CHANGED);
        }
        Ok(())
    }

    pub(super) fn advance(&mut self, g: &impl Game, actor: u64, now: u64) -> ResultW<bool> {
        let result = self.poll(g, actor, now);
        if result != Ok(false) {
            self.stage = Stage::Closed;
        }
        result
    }

    fn poll(&mut self, g: &impl Game, actor: u64, now: u64) -> ResultW<bool> {
        let o = self.owner;
        if self.stage == Stage::Closed || o.actor != actor || g.context() != Some((o.ped, o.inv)) {
            return Err(CHANGED);
        }
        let elapsed = now.saturating_sub(self.since);
        if elapsed > 5000 || (self.stage == Stage::Drawing && elapsed > 3000) {
            return Err(UNCONFIRMED);
        }
        let carried = g.carried(self.to).ok_or(UNCONFIRMED)?;
        let target = Some((self.to.hash, self.to.id));
        match self.stage {
            Stage::Taking if carried => {
                self.verify(g)?;
                if g.held()
                    .is_some_and(|(h, id)| h == self.to.hash && id != self.to.id)
                {
                    return Err(CHANGED);
                }
                if g.held() != target {
                    g.draw(o, self.to);
                }
                self.stage = Stage::Drawing;
                self.since = now;
            }
            Stage::Drawing if !carried => return Err(CHANGED),
            Stage::Drawing if g.held() == target => {
                if now.saturating_sub(*self.stable.get_or_insert(now)) >= 180 {
                    self.verify(g)?;
                    if g.held() != target {
                        return Err(CHANGED);
                    }
                    return Ok(true);
                }
            }
            _ if elapsed > 2600 => return Err(UNCONFIRMED),
            _ => self.stable = None,
        }
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    const OWNER: Owner = Owner {
        actor: 0x456789,
        ped: [1, 2],
        inv: 0xc000_0002,
        locker: [3, 4],
    };
    const LONG: u32 = 0x6231_5124;
    const OTHER: u32 = 0xf6f0_83a9;
    const SHORT: u32 = 0x6370_1876;
    const SPARE: u32 = 0x2f82_4957;
    fn gun(hash: u32, worn: bool) -> Gun {
        Gun {
            hash,
            id: [7, u64::from(hash)],
            class: if hash == SHORT { 1 } else { 2 },
            name: models::name(hash).unwrap(),
            worn,
        }
    }
    #[derive(Debug, PartialEq, Eq)]
    enum Action {
        Take(Id),
        Draw(Id),
    }
    use Action::*;
    struct Mock {
        owner: Owner,
        rows: Vec<Gun>,
        occupied: Vec<(u32, u8)>,
        hand: Option<(u32, Id)>,
        parts: Vec<(Id, Option<wire::Parts>)>,
        actions: RefCell<Vec<Action>>,
    }
    impl Mock {
        fn new() -> Self {
            let rows = vec![gun(LONG, false), gun(SHORT, false), gun(OTHER, true)];
            let parts = rows
                .iter()
                .enumerate()
                .map(|(i, g)| (g.id, Some(wire::Parts::fixture(i as u32 + 1))))
                .collect();
            Self {
                owner: OWNER,
                rows,
                occupied: vec![(OTHER, 2)],
                hand: None,
                parts,
                actions: RefCell::default(),
            }
        }
        fn preview(&self) -> Browse {
            Browse {
                owner: self.owner,
                guns: self.rows.clone(),
                shelf: catalog::Shelf::default(),
                index: [Some(0), Some(0), None, None, None],
            }
        }
        fn start(&self, hash: u32) -> Fill {
            Fill::start(self, &self.preview(), gun(hash, false), &self.occupied, 0).unwrap()
        }
        fn acknowledge(&mut self, hash: u32) {
            let row = self.rows.iter_mut().find(|g| g.hash == hash).unwrap();
            row.worn = true;
            self.occupied.push((hash, row.class));
            self.occupied.sort_unstable();
        }
        fn check(&self, actions: &[Action]) {
            assert_eq!(self.actions.borrow().as_slice(), actions);
        }
    }
    impl Game for Mock {
        fn context(&self) -> Option<(Id, u32)> {
            Some((self.owner.ped, self.owner.inv))
        }
        fn held(&self) -> Option<(u32, Id)> {
            self.hand
        }
        fn list(&self, _: u64) -> ResultW<(Owner, Vec<Gun>)> {
            Ok((self.owner, self.rows.clone()))
        }
        fn confirm_room(&self, _: Owner, _: &[(u32, u8)], _: u8) -> ResultW<()> {
            Ok(())
        }
        fn occupancy(&self) -> ResultW<Vec<(u32, u8)>> {
            Ok(self.occupied.clone())
        }
        fn carried(&self, g: Gun) -> Option<bool> {
            Some(self.occupied.contains(&(g.hash, g.class)))
        }
        fn parts(&self, _: Owner, g: Gun) -> Option<wire::Parts> {
            self.parts.iter().find(|(id, _)| *id == g.id)?.1.clone()
        }
        fn request(&self, _: Owner, g: Gun, take: bool) {
            assert!(take, "a fill may never put away an existing gun");
            self.actions.borrow_mut().push(Take(g.id))
        }
        fn draw(&self, _: Owner, g: Gun) {
            self.actions.borrow_mut().push(Draw(g.id))
        }
    }

    #[test]
    fn first_long_from_empty_hands_and_second_long_with_another_worn() {
        for empty in [true, false] {
            let mut g = Mock::new();
            if empty {
                g.rows.pop();
                g.occupied.clear();
            } else {
                g.hand = Some((OTHER, gun(OTHER, true).id));
            }
            let id = gun(LONG, false).id;
            let mut tx = g.start(LONG);
            assert_eq!(tx.advance(&g, OWNER.actor, 50), Ok(false));
            g.check(&[Take(id)]);
            g.acknowledge(LONG);
            assert_eq!(tx.advance(&g, OWNER.actor, 100), Ok(false));
            g.hand = Some((LONG, id));
            assert_eq!(tx.advance(&g, OWNER.actor, 150), Ok(false));
            assert_eq!(tx.advance(&g, OWNER.actor, 329), Ok(false));
            assert_eq!(tx.advance(&g, OWNER.actor, 330), Ok(true));
            assert!(tx.advance(&g, OWNER.actor, 400).is_err());
            g.check(&[Take(id), Draw(id)]);
        }
    }

    #[test]
    fn auto_draw_short_retains_unlisted_worn_and_requires_exact_guid() {
        let mut g = Mock::new();
        g.occupied.insert(0, (0x29eb_8ae0, 1));
        let mut tx = g.start(SHORT);
        let id = gun(SHORT, false).id;
        g.acknowledge(SHORT);
        g.hand = Some((SHORT, id));
        assert_eq!(tx.advance(&g, OWNER.actor, 12), Ok(false));
        assert_eq!(tx.advance(&g, OWNER.actor, 33), Ok(false));
        g.hand = Some((SHORT, [id[0], id[1] + 1]));
        assert_eq!(tx.advance(&g, OWNER.actor, 230), Ok(false));
        g.hand = Some((SHORT, id));
        assert_eq!(tx.advance(&g, OWNER.actor, 250), Ok(false));
        assert_eq!(tx.advance(&g, OWNER.actor, 430), Ok(true));
        g.check(&[Take(id)]);
    }

    #[test]
    fn full_unknown_duplicate_and_stale_snapshots_do_not_write() {
        for case in 0..10 {
            let mut g = Mock::new();
            let b = g.preview();
            match case {
                0 => g.occupied.insert(0, (SPARE, 2)), // Excluded gun still takes the second place.
                1 => g.occupied.push((OTHER, 2)),
                2 => g.occupied.insert(0, (SPARE, 0)),
                3 => g.occupied.insert(0, (1, 2)),
                4 => g.rows.push(gun(LONG, false)),
                5 => g.rows[2].id[1] += 1,
                6 => g.owner.locker[1] += 1,
                7 => g.parts[2].1 = None,
                8 => g.parts[0].1 = None,
                _ => g.occupied.insert(0, (0x29eb_8ae0, 1)),
            }
            let prev = if case == 9 {
                &[(OTHER, 2)][..]
            } else {
                &g.occupied
            };
            assert!(
                Fill::start(&g, &b, gun(LONG, false), prev, 0).is_err(),
                "case {case}"
            );
            g.check(&[]);
        }
    }

    #[test]
    fn changed_parts_or_carry_never_draw_or_confirm() {
        for late in [true, false] {
            for case in 0..5 {
                let mut g = Mock::new();
                let id = gun(LONG, false).id;
                let mut tx = g.start(LONG);
                g.acknowledge(LONG);
                if late {
                    g.hand = Some((LONG, id));
                    assert_eq!(tx.advance(&g, OWNER.actor, 10), Ok(false));
                    assert_eq!(tx.advance(&g, OWNER.actor, 20), Ok(false));
                }
                match case {
                    0 => g.parts[0].1 = Some(wire::Parts::fixture(5)),
                    1 => g.parts[2].1 = Some(wire::Parts::fixture(5)),
                    2 => g.occupied.retain(|&(hash, _)| hash != OTHER),
                    3 => g.occupied.insert(0, (SPARE, 2)),
                    _ => g.rows[0].id[1] += 1,
                }
                assert!(tx.advance(&g, OWNER.actor, 240).is_err());
                g.check(&[Take(id)]);
            }
        }
    }

    #[test]
    fn timeouts_or_character_switch_never_retry_or_restore() {
        for case in 0..3 {
            let mut g = Mock::new();
            let mut tx = g.start(LONG);
            let id = gun(LONG, false).id;
            let actor = if case == 1 {
                OWNER.actor + 1
            } else {
                OWNER.actor
            };
            if case == 2 {
                g.acknowledge(LONG);
                assert_eq!(tx.advance(&g, actor, 10), Ok(false));
            }
            assert!(
                tx.advance(&g, actor, if case == 1 { 12 } else { 3100 })
                    .is_err()
            );
            if case != 2 {
                g.acknowledge(LONG);
            }
            g.hand = Some((LONG, id));
            assert!(tx.advance(&g, OWNER.actor, 3200).is_err());
            if case == 2 {
                g.check(&[Take(id), Draw(id)]);
            } else {
                g.check(&[Take(id)]);
            }
        }
    }
}
