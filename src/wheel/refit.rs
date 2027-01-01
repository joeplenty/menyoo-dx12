//! Explicitly confirmed appearance change on one stored, identified gun.
//! The standard body owns the attachments even when the named body hides
//! them. Never detach children or consume another weapon. See Kerosene's
//! gun_base.h and weaponmods.cpp (MIT, see LICENSE-Kerosene).
use super::super::{Fit, book_part};
use super::variant_fit::{Tree, tree};
use super::*;

const INVALID_ROOT: &str = "Cannot verify base variant or equipment";
const UNVERIFIED: &str = "Refit unconfirmed · Check locker";
const REVERTED: &str = "Refit stopped · Original variant verified";
const REFUSED: &str = "Variant rejected";
const MAX_MS: u64 = 6000;
const REVERT_MS: u64 = 3600;

fn model(hash: u32) -> ResultW<Fit> {
    let f = stock::base_fit(hash).ok_or(INVALID_ROOT)?;
    if f.body == 0 || f.root == 0 || f.gun != hash {
        return Err(INVALID_ROOT);
    }
    Ok(f)
}

pub(super) fn standard(hash: u32) -> Option<(u32, u32)> {
    model(hash).ok().map(|f| (f.body, f.root))
}

/// One physical standard body must survive, even on a named model.
/// Multiple fitted roots are only tolerated mid-change on our pinned pair.
pub(super) fn current(hash: u32, id: Id, rows: &Tree) -> ResultW<Option<&'static str>> {
    let f = model(hash)?;
    if !valid_id(id) || rows.contains_key(&id) || rows.len() > 192 {
        return Err(INVALID_ROOT);
    }
    let mut known = std::collections::BTreeSet::new();
    let mut active = None;
    for (&key, n) in rows {
        if !valid_id(key) || n.hash == 0 {
            return Err(INVALID_ROOT);
        }
        let mut parent = n.parent;
        for _ in 1..8 {
            if parent == id {
                break;
            }
            parent = rows.get(&parent).ok_or(INVALID_ROOT)?.parent;
        }
        if parent != id {
            return Err(INVALID_ROOT);
        }
        let title = variants::label(hash, n.hash, f.root);
        if n.parent != id || n.slot != f.root {
            if n.hash == f.body || title.is_some() {
                return Err(INVALID_ROOT);
            }
            continue;
        }
        if n.hash != f.body && title.is_none() {
            if n.on {
                return Err(INVALID_ROOT);
            }
            continue;
        }
        if !known.insert(n.hash) || (n.on && active.replace(title).is_some()) {
            return Err(INVALID_ROOT);
        }
    }
    if !known.contains(&f.body) {
        return Err(INVALID_ROOT);
    }
    active.ok_or(INVALID_ROOT)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Action {
    Wait,
    Add,
    Set(Id, bool),
    Done,
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum Stage {
    Confirm,
    Apply,
    Restore,
    Closed,
}

pub(super) struct Switch {
    owner: Owner,
    gun: Gun,
    host: Option<u64>,
    fit: Fit,
    initial: Tree,
    source: Id,
    target: Option<Id>,
    from: Option<&'static str>,
    to: Option<&'static str>,
    stage: Stage,
    started: u64,
    next: u64,
    stable: Option<u64>,
    equipped: bool,
    cleared: bool,
}

impl Switch {
    pub(super) fn new(
        o: Owner,
        gun: Gun,
        from: Option<&'static str>,
        to: Option<&'static str>,
        initial: Tree,
        now: u64,
    ) -> ResultW<Self> {
        if !legal(o.inv)
            || !valid_id(o.ped)
            || !valid_id(o.locker)
            || o.actor == 0
            || !valid_id(gun.id)
            || [o.ped, o.locker].contains(&gun.id)
            || initial.contains_key(&o.ped)
            || initial.contains_key(&o.locker)
            || gun.worn
            || !matches!(gun.class, 1 | 2)
            || from == to
            || current(gun.hash, gun.id, &initial)? != from
        {
            return Err(CHANGED);
        }
        let m = model(gun.hash)?;
        let (part, slot) = match to {
            None => (m.body, m.root),
            Some(title) => variants::component(gun.hash, title)
                .filter(|&(p, s)| p != 0 && p != m.body && s == m.root)
                .ok_or(INVALID_ROOT)?,
        };
        let mut roots = initial
            .iter()
            .filter(|(_, n)| n.parent == gun.id && n.slot == m.root);
        let source = *roots.clone().find(|(_, n)| n.on).ok_or(INVALID_ROOT)?.0;
        let target = roots.find(|(_, n)| n.hash == part).map(|(&id, _)| id);
        if target == Some(source) || (target.is_none() && initial.len() >= 192) {
            return Err(INVALID_ROOT);
        }
        Ok(Self {
            owner: o,
            gun,
            host: None,
            fit: Fit { part, slot, ..m },
            initial,
            source,
            target,
            from,
            to,
            stage: Stage::Confirm,
            started: now,
            next: now,
            stable: None,
            equipped: false,
            cleared: false,
        })
    }

    // Accept only the requested addition and the two fitted bits. The
    // first observed target GUID is final. Inactive children are protected
    // just like active ones, including children under the previous body.
    fn inspect(&mut self, rows: &Tree) -> ResultW<(bool, bool)> {
        if rows.len() > 192 {
            return Err(MISMATCH);
        }
        for (&k, n) in rows {
            if self.initial.contains_key(&k) {
                continue;
            }
            if !valid_id(k)
                || [self.owner.ped, self.owner.locker, self.gun.id].contains(&k)
                || n.parent != self.gun.id
                || n.slot != self.fit.slot
                || n.hash != self.fit.part
                || (self.target.is_none() && self.stage != Stage::Apply)
                || *self.target.get_or_insert(k) != k
            {
                return Err(MISMATCH);
            }
        }
        for (&key, &before) in &self.initial {
            let n = rows.get(&key).ok_or(MISMATCH)?;
            let mut expected = before;
            if key == self.source || Some(key) == self.target {
                expected.on = n.on;
            }
            if expected != *n {
                return Err(MISMATCH);
            }
        }
        let target_on = match self.target {
            None => false,
            Some(k) => rows.get(&k).ok_or(MISMATCH)?.on,
        };
        Ok((rows.get(&self.source).ok_or(MISMATCH)?.on, target_on))
    }

    fn plan(&mut self, rows: &Tree, now: u64) -> ResultW<Action> {
        if self.stage == Stage::Closed || now < self.started {
            return Err(CHANGED);
        }
        let elapsed = now - self.started;
        if elapsed >= MAX_MS {
            return Err(UNVERIFIED);
        }
        if self.stage == Stage::Confirm {
            if &self.initial != rows || elapsed >= REVERT_MS {
                return Err(CHANGED);
            }
            if elapsed < 100 {
                return Ok(Action::Wait);
            }
            self.stage = Stage::Apply;
            if let Some(target) = self.target {
                self.equipped = true;
                return Ok(Action::Set(target, true));
            }
            return Ok(Action::Add);
        }
        let (old, new) = self.inspect(rows)?;
        if self.stage == Stage::Apply {
            if new && !old {
                if current(self.gun.hash, self.gun.id, rows)? != self.to {
                    return Err(MISMATCH);
                }
                return Ok(
                    if now.saturating_sub(*self.stable.get_or_insert(now)) >= 250 {
                        Action::Done
                    } else {
                        Action::Wait
                    },
                );
            }
            if elapsed >= REVERT_MS || (!new && (!old || self.cleared)) || self.stable.is_some() {
                self.stage = Stage::Restore;
                self.stable = None;
                self.equipped = false;
                self.cleared = false;
            } else if new {
                // Both roots are on. Clear the old one only after the new
                // item is positively observed on this same gun.
                if !self.cleared {
                    self.cleared = true;
                    return Ok(Action::Set(self.source, false));
                }
                return Ok(Action::Wait);
            } else {
                if let Some(target) = self.target
                    && !self.equipped
                {
                    self.equipped = true;
                    return Ok(Action::Set(target, true));
                }
                return Ok(Action::Wait);
            }
        }

        // Compensation is bounded to one re-fit and one clear. Never
        // clear the new item unless the previous one is already on.
        if old && !new {
            if current(self.gun.hash, self.gun.id, rows)? != self.from {
                return Err(MISMATCH);
            }
            if now.saturating_sub(*self.stable.get_or_insert(now)) >= 250 {
                return Err(REVERTED);
            }
        } else {
            self.stable = None;
            if !old && !self.equipped {
                self.equipped = true;
                return Ok(Action::Set(self.source, true));
            }
            if old && new && !self.cleared {
                self.cleared = true;
                return Ok(Action::Set(self.target.ok_or(MISMATCH)?, false));
            }
        }
        Ok(Action::Wait)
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
            self.stage = Stage::Closed;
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
        if self.stage == Stage::Closed
            || base <= 0x10000
            || *self.host.get_or_insert(base) != base
            || self.owner != o
            || self.gun != gun
            || now < self.started
        {
            return Err(CHANGED);
        }
        if now - self.started >= MAX_MS {
            return Err(UNVERIFIED);
        }
        if now < self.next {
            return Ok(false);
        }
        self.next = now.saturating_add(80);
        let api = live.api;
        let check = || -> ResultW<()> {
            if live.context() != Some((o.ped, o.inv))
                || live.carried(gun) != Some(false)
                || api.current(o.ped) == gun.hash
                || api.current_guid(o.ped) == Some(gun.id)
            {
                return Err(CHANGED);
            }
            let (owner, items) = live.records(o.actor)?;
            let mut matches = items
                .iter()
                .filter(|n| n.id == gun.id || n.hash == gun.hash);
            if owner != o
                || !matches
                    .next()
                    .is_some_and(|n| n.id == gun.id && n.hash == gun.hash && n.slot == SAVED)
                || matches.next().is_some()
            {
                return Err(CHANGED);
            }
            Ok(())
        };
        check()?;
        let rows = tree(api, o, gun)?;
        let action = self.plan(&rows, now)?;
        if action == Action::Wait {
            return Ok(false);
        }
        check()?;
        if tree(api, o, gun)? != rows {
            return Err(MISMATCH);
        }
        // The equip native addresses an item by GUID. Confirm that a
        // direct lookup agrees with the child traversal before any write.
        for key in [Some(self.source), self.target].into_iter().flatten() {
            let expected = rows.get(&key).ok_or(MISMATCH)?;
            let record = api.record(o.inv.into(), key).map_err(|_| UNREAD)?;
            let item = record.item().map_err(|_| UNREAD)?;
            if record.parent() != gun.id
                || item.slot != self.fit.slot
                || item.hash != expected.hash
                || item.on != expected.on
            {
                return Err(MISMATCH);
            }
        }
        match action {
            Action::Add => {
                let reply = book_part(base, o.ped, o.inv, gun.id, self.fit, true);
                log(format_args!(
                    "wheel refit gun={:08X} part={:08X} code={}",
                    gun.hash, self.fit.part, reply.code
                ));
                if !matches!(reply.code, 0 | -4) {
                    return Err(REFUSED);
                }
            }
            Action::Set(key, on) => {
                api.equip(o.inv.into(), key, if on { self.fit.root } else { 0 })
            }
            Action::Done => return Ok(true),
            Action::Wait => unreachable!(),
        }
        Ok(false)
    }
}

#[cfg(test)]
#[path = "refit_tests.rs"]
mod tests;
