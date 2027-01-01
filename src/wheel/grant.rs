//! Explicit L1 release only. A booking receipt cannot identify a weapon.
//! Pin one new SAVED GUID before stock/variant fitting and the ordinary
//! checked fill/swap. Never retry a whole-gun request or convert a sibling.
use super::*;
use std::collections::BTreeMap;

const PENDING: &str = "Grant unconfirmed · Check locker";
const AMBIGUOUS: &str = "Ambiguous grant target";

impl Browse {
    pub(super) fn refresh_variant(&mut self, api: &Api, class: u8) {
        if self.shelf.active && matches!(class, 1 | 2) {
            let index = &mut self.index[class as usize - 1];
            self.shelf.refresh_variant(api, &self.owner, class, index);
        }
    }
}

#[cfg(test)]
thread_local! {
    pub(super) static PARTS:std::cell::RefCell<Vec<(Id,u32,u32,bool)>>=const{std::cell::RefCell::new(Vec::new())};
    pub(super) static ISSUES:std::cell::RefCell<Vec<u32>>=const{std::cell::RefCell::new(Vec::new())};
    pub(super) static REPLY:std::cell::Cell<i32>=const{std::cell::Cell::new(-3)};
}

fn host() -> u64 {
    if cfg!(test) {
        0x140000000
    } else {
        HOST_BASE.load(Ordering::Acquire)
    }
}
fn issue(base: u64, o: Owner, hash: u32) -> i32 {
    #[cfg(test)]
    {
        let _ = (base, o);
        ISSUES.with(|v| v.borrow_mut().push(hash));
        REPLY.get()
    }
    #[cfg(all(
        target_os = "windows",
        target_arch = "x86_64",
        target_env = "msvc",
        not(test)
    ))]
    {
        let mut result = super::super::Booking {
            code: -3,
            ..Default::default()
        };
        unsafe {
            super::super::wheel_booking(
                base,
                o.ped.as_ptr(),
                o.inv,
                o.locker.as_ptr(),
                SAVED,
                hash,
                2,
                &mut result,
            );
        }
        log(format_args!(
            "single grant hash={hash:08X} code={} route={} offers={} tx={}",
            result.code, result.route, result.offered, result.tx
        ));
        result.code
    }
    #[cfg(all(
        not(test),
        not(all(target_os = "windows", target_arch = "x86_64", target_env = "msvc"))
    ))]
    {
        let _ = (base, o, hash);
        -3
    }
}
type Records = BTreeMap<Id, (u32, u32)>;
fn identities(o: Owner, rows: &[Item]) -> ResultW<Records> {
    let mut out = Records::new();
    for r in rows {
        if !valid_id(r.id)
            || r.id == o.locker
            || r.id == o.ped
            || out.insert(r.id, (r.hash, r.slot)).is_some()
        {
            return Err(AMBIGUOUS);
        }
    }
    Ok(out)
}

pub(super) enum Next {
    Wait,
    Fill(fill::Fill),
    Swap(Swap),
}
pub(super) struct Pending {
    pub(super) owner: Owner,
    pub(super) title: &'static str,
    before: Records,
    protected: Vec<(Gun, wire::Parts)>,
    occupied: Vec<(u32, u8)>,
    from: Option<Gun>,
    card: catalog::Card,
    issued: u64,
    next: u64,
    pinned: Option<Id>,
    stock: Option<stock::Stock>,
    factory: Option<(u64, wire::Parts)>,
    variant: Option<variant_fit::Apply>,
    switch: Option<refit::Switch>,
}

impl Pending {
    pub(super) fn receipt(&self) -> (u32, Id, u32) {
        (self.owner.inv, self.owner.locker, self.card.gun.hash)
    }
    pub(super) fn start(
        live: &Live<'_>,
        b: &Browse,
        card: catalog::Card,
        from: Option<Gun>,
        occupied: &[(u32, u8)],
        now: u64,
    ) -> ResultW<Self> {
        let t = card.gun;
        let base = host();
        let (o, rows) = live.records(b.owner.actor)?;
        if base < 0x10000
            || o != b.owner
            || !legal(o.inv)
            || !valid_id(o.ped)
            || !valid_id(o.locker)
            || (!card.grants() && card.refit().is_none())
            || t.id != [0, 0]
            || b.target(t.class) != Some(t)
            || b.card(t.class).is_none_or(|c| {
                c.grants() != card.grants()
                    || c.refit() != card.refit()
                    || c.origin() != card.origin()
                    || c.variant != card.variant
            })
            || models::name(t.hash) != Some(t.name)
            || !CLASSES
                .try_lock()
                .is_ok_and(|v| v.contains(&(t.hash, t.class)))
            || occupied.iter().any(|x| x.0 == t.hash)
            || live.occupancy()? != occupied
            || live.carried(t) != Some(false)
            || (card.grants() && rows.len() >= 256)
        {
            return Err(CHANGED);
        }
        let count = occupied.iter().filter(|x| x.1 == t.class).count();
        if let Some(g) = from {
            if count != 2
                || !g.worn
                || g.class != t.class
                || g.hash == t.hash
                || !b.guns.contains(&g)
                || live.held() != Some((g.hash, g.id))
                || live.carried(g) != Some(true)
            {
                return Err(CHANGED);
            }
        } else if count >= 2 {
            return Err("No free slots");
        }
        live.confirm_room(o, occupied, t.class)?;
        let before = identities(o, &rows)?;
        let mut same = rows.iter().filter(|r| r.hash == t.hash);
        let mut variant = None;
        let mut switch = None;
        if let Some(g) = card.refit() {
            if g.worn
                || g.hash != t.hash
                || g.class != t.class
                || !b.guns.contains(&g)
                || !same.next().is_some_and(|r| r.slot == SAVED && r.id == g.id)
                || same.next().is_some()
            {
                return Err(AMBIGUOUS);
            }
            let tree = variant_fit::tree(live.api, o, g)?;
            if refit::current(t.hash, g.id, &tree)? != card.origin() {
                return Err(CHANGED);
            }
            switch = Some(refit::Switch::new(
                o,
                g,
                card.origin(),
                card.variant,
                tree,
                now,
            )?);
        } else {
            // Never request a second copy of a stored, carried, loaned or
            // trunk model. A late arrival invalidates the original preview.
            if same.next().is_some() || b.guns.iter().any(|g| g.hash == t.hash) {
                return Err(CHANGED);
            }
            variant = card
                .variant
                .map(|title| variant_fit::Apply::new(t.hash, title))
                .transpose()?;
        }
        let mut protected = Vec::new();
        for &g in b.guns.iter().filter(|g| g.worn && g.class == t.class) {
            if before.get(&g.id) != Some(&(g.hash, SAVED)) || live.carried(g) != Some(g.worn) {
                return Err(CHANGED);
            }
            protected.push((g, live.parts(o, g).ok_or(UNREAD)?));
        }
        if live.context() != Some((o.ped, o.inv)) || !super::super::locker_ready() {
            return Err(CHANGED);
        }
        if let Some(g) = card.refit() {
            log(format_args!(
                "refit model={:08X} from={:?} to={:?}",
                t.hash,
                card.origin(),
                card.variant
            ));
            return Ok(Self {
                owner: o,
                title: card.variant.unwrap_or(t.name),
                before,
                protected,
                occupied: occupied.to_vec(),
                from,
                card,
                issued: now,
                next: now,
                pinned: Some(g.id),
                stock: None,
                factory: None,
                variant: None,
                switch,
            });
        }
        match issue(base, o, t.hash) {
            0 | -4 => (),
            1 => return Err("Waiting for grant"),
            3 => return Err("Could not create grant"),
            5 => return Err("Grant unavailable"),
            6 => return Err("Cannot grant another copy"),
            _ => return Err("Weapon grant denied"),
        }
        Ok(Self {
            owner: o,
            title: card.variant.unwrap_or(t.name),
            before,
            protected,
            occupied: occupied.to_vec(),
            from,
            card,
            issued: now,
            next: now + 75,
            pinned: None,
            stock: stock::supported(t.hash).then(stock::Stock::default),
            factory: None,
            variant,
            switch: None,
        })
    }
    pub(super) fn poll(&mut self, live: &Live<'_>, actor: u64, now: u64) -> ResultW<Next> {
        let o = self.owner;
        if actor != o.actor || now < self.issued || now - self.issued > 20000 {
            return Err(PENDING);
        }
        if now < self.next {
            return Ok(Next::Wait);
        }
        self.next = now + 75;
        let (owner, rows) = live.records(actor)?;
        let t = self.card.gun;
        if owner != o
            || live.carried(t) != Some(false)
            || host() < 0x10000
            || self
                .from
                .is_some_and(|g| live.held() != Some((g.hash, g.id)))
        {
            return Err(CHANGED);
        }
        let ids = identities(o, &rows)?;
        if self.before.iter().any(|(id, key)| ids.get(id) != Some(key)) {
            return Err(CHANGED);
        }
        if let Some(s) = self.switch.as_mut() {
            let gun = self.card.refit().ok_or(CHANGED)?;
            if ids != self.before || live.occupancy()? != self.occupied {
                return Err(CHANGED);
            }
            for (old, parts) in &self.protected {
                if live.parts(o, *old).as_ref() != Some(parts) {
                    return Err("Original weapon parts changed");
                }
            }
            if !s.tick(host(), live, o, gun, now)? {
                return Ok(Next::Wait);
            }
            let tree = variant_fit::tree(live.api, o, gun)?;
            if refit::current(gun.hash, gun.id, &tree)? != self.card.variant {
                return Err("Refit unconfirmed");
            }
            return self.transfer(live, actor, gun, now);
        }
        let mut fresh = ids.iter().filter(|(id, _)| !self.before.contains_key(*id));
        let Some((&id, &item)) = fresh.next() else {
            if self.pinned.is_some() || now - self.issued >= 4000 {
                return Err(PENDING);
            }
            return Ok(Next::Wait);
        };
        if item != (t.hash, SAVED) || fresh.next().is_some() || self.pinned.is_some_and(|v| v != id)
        {
            return Err(AMBIGUOUS);
        }
        let gun = Gun { id, ..t };
        if self.pinned.is_none() {
            self.pinned = Some(id);
            log(format_args!(
                "new permanent GUID confirmed model={:08X}",
                gun.hash
            ));
            return Ok(Next::Wait);
        }
        for (old, parts) in &self.protected {
            if live.parts(o, *old).as_ref() != Some(parts) {
                return Err("Original weapon parts changed");
            }
        }
        if !stock::supported(gun.hash) {
            // Bullhead, Flasher and Shocker have no verified workbench rows.
            // Accept only the unmodified engine factory tree once stable.
            if self.variant.is_some() {
                return Err(AMBIGUOUS);
            }
            let parts = live.parts(o, gun).ok_or(UNREAD)?;
            match &self.factory {
                Some((at, old)) if *old == parts && now - *at >= 450 => (),
                Some((_, old)) if *old == parts => return Ok(Next::Wait),
                _ => {
                    self.factory = Some((now, parts));
                    return Ok(Next::Wait);
                }
            }
        }
        if let Some(s) = self.stock.as_mut() {
            if !s.tick(host(), live, o, gun, now)? {
                return Ok(Next::Wait);
            }
            self.stock = None;
        }
        if let Some(v) = self.variant.as_mut() {
            if !v.tick(host(), live, o, gun, now)? {
                return Ok(Next::Wait);
            }
            self.variant = None;
            let row = *rows.iter().find(|r| r.id == id).ok_or(CHANGED)?;
            let mut budget = catalog::SELECTED_LIMIT;
            if catalog::variant(live.api, o.inv, row, &mut budget) != Ok(self.card.variant) {
                return Err("Variant equip unconfirmed");
            }
        }
        self.transfer(live, actor, gun, now)
    }
    fn transfer(&self, live: &Live<'_>, actor: u64, gun: Gun, now: u64) -> ResultW<Next> {
        let o = self.owner;
        if live.occupancy()? != self.occupied {
            return Err(CHANGED);
        }
        let (owner, guns) = live.list(actor)?;
        if owner != o || !guns.contains(&gun) {
            return Err(CHANGED);
        }
        let mut b = Browse {
            owner,
            guns,
            index: [None; 5],
            shelf: catalog::Shelf::default(),
        };
        let idx = b
            .options(gun.class)
            .position(|g| *g == gun)
            .ok_or(CHANGED)?;
        b.index[gun.class as usize - 1] = Some(idx);
        if let Some(from) = self.from {
            Ok(Next::Swap(Swap::start(live, &b, (from, gun), now)?))
        } else {
            Ok(Next::Fill(fill::Fill::start(
                live,
                &b,
                gun,
                &self.occupied,
                now,
            )?))
        }
    }
}
