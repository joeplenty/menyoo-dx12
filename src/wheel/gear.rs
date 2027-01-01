//! Melee, throwable and temporary weapon handling. Draw carried models by
//! hash when there is no stable locker GUID. Do not store or delete them.
use super::*;
use items::{BLUNT, MELEE, THROW};

pub(super) fn append(
    rows: &[Item],
    out: &mut Vec<Gun>,
    mut carried: impl FnMut(u32) -> Option<bool>,
) {
    let start = out.len();
    let mut unread = [false; 3];
    for &(hash, class, name) in items::ITEMS {
        let Some(worn) = carried(hash) else {
            unread[(class - MELEE) as usize] = true;
            continue;
        };
        let mut hits = rows.iter().filter(|r| r.hash == hash);
        let id = match hits.next() {
            Some(row)
                if class != THROW
                    && row.slot == SAVED
                    && valid_id(row.id)
                    && hits.next().is_none() =>
            {
                row.id
            }
            _ => [0; 2],
        };
        // A non-carried throwable in a locker may be a ghost, not a usable
        // inventory item. Never turn such a record into a take request.
        if worn || valid_id(id) {
            out.push(Gun {
                id,
                hash,
                class,
                name,
                worn,
            });
        }
    }
    let worn = |k| {
        out[start..]
            .iter()
            .filter(|g| g.class == k && g.worn)
            .count()
    };
    let blocked_blunt = worn(BLUNT) > 0;
    let has_melee = worn(MELEE) > 0;
    let blocked_melee = worn(MELEE) > 1
        || out[start..]
            .iter()
            .any(|g| g.worn && g.class == MELEE && !valid_id(g.id));
    // Only one permanent melee weapon can be exchanged. A one-use object
    // cannot be used as a swap source, even when a locker record exists.
    out.retain(|g| {
        g.class < MELEE
            || g.worn
            || (!unread[(g.class - MELEE) as usize]
                && match g.class {
                    MELEE => !blocked_melee && !unread[(BLUNT - MELEE) as usize],
                    BLUNT => !blocked_blunt && !blocked_melee && !has_melee && !unread[0],
                    _ => false,
                })
    });
}

fn same_stock(a: &[Gun], b: &[Gun]) -> bool {
    let worn = |g: &&Gun| g.worn;
    a.iter().filter(worn).all(|g| b.contains(g)) && b.iter().filter(worn).all(|g| a.contains(g))
}

#[path = "blunt.rs"]
mod blunt;
#[cfg(test)]
pub(super) use blunt::{clear_mock_requests, mock_dispatch};
pub(super) use blunt::{dispatch, observe};

pub(super) fn summon(g: Gun) -> bool {
    !g.worn && g.id == [0; 2] && g.class == BLUNT && items::info(g.hash) == Some((BLUNT, g.name))
}

fn temporary_gun(g: Gun) -> bool {
    g.id == [0; 2] && matches!(g.class, 1 | 2) && models::name(g.hash) == Some(g.name)
}

// Virtual cards are UI-only. A fresh physical inventory read must still
// show no weapon record and a definite "not carried" before release.
pub(super) fn offer_blunts(
    rows: &[Item],
    out: &mut Vec<Gun>,
    mut carried: impl FnMut(u32) -> Option<bool>,
) {
    let mut extra = Vec::with_capacity(26);
    for &(hash, class, name) in items::ITEMS {
        if class != BLUNT
            || rows.iter().any(|r| r.hash == hash)
            || out.iter().any(|g| g.hash == hash)
            || carried(hash) != Some(false)
        {
            continue;
        }
        extra.push(Gun {
            id: [0; 2],
            hash,
            class,
            name,
            worn: false,
        });
    }
    // Retain immediate left/right shortcuts to actual carried clubs.
    // A fresh fist starts with the baseball bat on right.
    let mut existing = out
        .iter()
        .enumerate()
        .rev()
        .filter(|(_, g)| g.class == BLUNT && g.worn);
    let insert = match (existing.next(), existing.next()) {
        (Some((i, _)), Some(_)) => i,
        _ => out.len(),
    };
    out.splice(insert..insert, extra);
}

// Separate wheel sectors do not establish that a second melee mount is
// free. If a permanent blade is already present it can still be exchanged.
pub(super) fn mount_block(rows: &[Gun], to: Gun) -> Option<&'static str> {
    if to.worn
        || summon(to)
        || !matches!(to.class, MELEE | BLUNT)
        || rows.iter().any(|g| g.worn && g.class == to.class)
    {
        return None;
    }
    let (other, reason) = if to.class == MELEE {
        (BLUNT, "Blunt weapon carried")
    } else {
        (MELEE, "Melee weapon carried")
    };
    rows.iter()
        .any(|g| g.worn && g.class == other)
        .then_some(reason)
}

fn ammo(live: &Live<'_>, to: Gun) -> Option<u32> {
    if to.class != THROW {
        return None;
    }
    let p = live.ped;
    let k = live
        .api
        .checked(0xCD94608B80152C74, &[p[0], p[1], u64::from(to.hash)])?;
    if matches!(k, 0 | u32::MAX) {
        return None;
    }
    live.api
        .checked(0xAA86B93EC62DDFCE, &[p[0], p[1], u64::from(k)])
        .filter(|&n| n <= i32::MAX as u32)
}

enum PhaseGear {
    Summon(blunt::Ticket),
    Take,
    Draw,
    Exchange(Swap),
}
pub(super) enum Progress {
    Wait,
    Done,
    Restored(&'static str),
}
// A mission can briefly ignore a draw during an animation or burst. The
// only repeatable operation is selecting a confirmed, carried weapon.
// A brief flash of the target is not a confirmed draw. End on stable
// readback, explicit cancellation or a different owner/weapon, never on a count.
#[derive(Clone, Copy)]
struct MissionDraw {
    previous: u32,
    next: u64,
    attempts: u32,
}
impl MissionDraw {
    fn compatible(&self, current: u32, wanted: u32) -> bool {
        matches!(current, 0 | 0x5595_784F) || current == self.previous || current == wanted
    }
    fn new(previous: u32, now: u64) -> Self {
        Self {
            previous,
            next: now.saturating_add(250),
            attempts: 0,
        }
    }
}
pub(super) struct Change {
    pub(super) owner: Owner,
    pub(super) to: Gun,
    retained: Vec<Gun>,
    before: Option<wire::Parts>,
    count: Option<u32>,
    step: PhaseGear,
    retry: Option<MissionDraw>,
    at: u64,
    stable: Option<u64>,
}
impl Change {
    pub(super) fn mission(&self) -> bool {
        self.retry.is_some()
    }
    // The main tick must still see BUSY while a ticket is waiting for
    // dispatch. Only observe a confirmed submission or a carried gun.
    pub(super) fn background(&self, now: u64) -> bool {
        self.mission()
            && now.saturating_sub(self.at) >= 650
            && match &self.step {
                PhaseGear::Summon(ticket) => matches!(ticket.sent(), Ok(true)),
                PhaseGear::Draw => true,
                _ => false,
            }
    }
    pub(super) fn awaiting_issue(&self) -> bool {
        matches!(self.step, PhaseGear::Summon(_))
    }
    pub(super) fn exchange_mut(&mut self) -> Option<&mut Swap> {
        match &mut self.step {
            PhaseGear::Exchange(swap) => Some(swap),
            _ => None,
        }
    }

    fn held(live: &Live<'_>, g: Gun) -> bool {
        if valid_id(g.id) {
            live.held() == Some((g.hash, g.id))
        } else {
            live.api.current(live.ped) == g.hash
        }
    }
    fn draw(live: &Live<'_>, o: Owner, g: Gun) {
        if !Self::held(live, g) {
            if valid_id(g.id) {
                live.draw(o, g);
            } else {
                // SET_CURRENT_PED_WEAPON for a verified carried model only.
                live.api.invoke(
                    0xAB6883F352096D4D,
                    &[o.ped[0], o.ped[1], u64::from(g.hash), 1, 0, 0, 0, 0],
                );
            }
        }
    }
    pub(super) fn start(live: &Live<'_>, b: &Browse, to: Gun, now: u64) -> ResultW<Self> {
        let o = b.owner;
        let on_body = temporary(o.inv) && temporary_gun(to);
        let new_item = summon(to) || (on_body && !to.worn);
        let supported = match to.class {
            1 | 2 => {
                on_body || to.worn && valid_id(to.id) && models::name(to.hash) == Some(to.name)
            }
            MELEE | BLUNT | THROW => items::info(to.hash) == Some((to.class, to.name)),
            _ => false,
        };
        if !supported || b.target(to.class) != Some(to) || live.context() != Some((o.ped, o.inv)) {
            return Err(CHANGED);
        }
        let (owner, rows) = live.list(o.actor)?;
        if owner != o
            || !same_stock(&rows, &b.guns)
            || (!new_item && !rows.contains(&to))
            || live.carried(to) != Some(to.worn)
        {
            return Err(CHANGED);
        }
        if new_item {
            if rows
                .iter()
                .any(|g| g.hash == to.hash && (g.worn || valid_id(g.id)))
            {
                return Err(CHANGED);
            }
            if !temporary(o.inv) {
                let (fresh, records) = live.records(o.actor)?;
                if fresh != o || records.iter().any(|r| r.hash == to.hash) {
                    return Err(CHANGED);
                }
            }
        }
        let other: Vec<_> = rows
            .iter()
            .copied()
            .filter(|g| g.class == to.class && g.worn)
            .collect();
        let mut retained: Vec<_> = rows
            .iter()
            .filter(|g| g.worn && g.hash != to.hash)
            .copied()
            .collect();
        let before = if valid_id(to.id) {
            Some(live.parts(o, to).ok_or(UNREAD)?)
        } else {
            None
        };
        let count = ammo(live, to);
        if count == Some(0) && to.class == THROW && to.hash != 0xA2FB_1CAE {
            return Err("No throwables left");
        }
        if live.context() != Some((o.ped, o.inv)) || live.carried(to) != Some(to.worn) {
            return Err(CHANGED);
        }
        let retry = on_body.then(|| MissionDraw::new(live.api.current(o.ped), now));
        let step = if to.worn {
            Self::draw(live, o, to);
            PhaseGear::Draw
        } else if new_item {
            if !super::super::locker_ready() {
                return Err("Equip in progress");
            }
            PhaseGear::Summon(blunt::Ticket::new(o, to)?)
        } else if !valid_id(to.id) || to.class == THROW || to.id == o.locker {
            return Err(INVALID);
        } else if other.is_empty() {
            if mount_block(&rows, to).is_some() {
                return Err("Carried melee weapon kept");
            }
            live.request(o, to, true);
            PhaseGear::Take
        } else if to.class == MELEE && other.len() == 1 && valid_id(other[0].id) {
            let old = other[0];
            retained.retain(|g| *g != old);
            PhaseGear::Exchange(Swap::start(live, b, (old, to), now)?)
        } else {
            return Err("Previous melee weapon kept");
        };
        log(format_args!(
            "gear class={} target={} carried={} count={count:?}",
            to.class, to.name, to.worn
        ));
        Ok(Self {
            owner: o,
            to,
            retained,
            before,
            count,
            step,
            retry,
            at: now,
            stable: None,
        })
    }
    fn check_stock(&self, live: &Live<'_>) -> ResultW<()> {
        let o = self.owner;
        let (owner, rows) = live.list(o.actor)?;
        let target = Gun {
            worn: true,
            ..self.to
        };
        if o != owner
            || !rows.contains(&target)
            || self.retained.iter().any(|g| !rows.contains(g))
            || live.carried(target) != Some(true)
        {
            return Err(CHANGED);
        }
        if let Some(parts) = self.before.as_ref()
            && live.parts(o, target).as_ref() != Some(parts)
        {
            return Err(MISMATCH);
        }
        if self.count.is_some() && ammo(live, target) != self.count {
            return Err("Throwable count changed");
        }
        if live.context() != Some((o.ped, o.inv)) {
            return Err(CHANGED);
        }
        Ok(())
    }
    pub(super) fn advance(&mut self, live: &Live<'_>, actor: u64, now: u64) -> ResultW<Progress> {
        let o = self.owner;
        if actor != o.actor || live.context() != Some((o.ped, o.inv)) {
            return Err(CHANGED);
        }
        if let PhaseGear::Exchange(s) = &mut self.step {
            return match s.advance(live, actor, now)? {
                Outcome::Wait => Ok(Progress::Wait),
                Outcome::Restored => Ok(Progress::Restored(s.from.name)),
                Outcome::Done(..) => {
                    self.check_stock(live)?;
                    Ok(Progress::Done)
                }
            };
        }
        // The deadline protects finite locker/gear transactions. A mission
        // firearm does not move a locker item. Its draw can remain pending.
        if !self.mission() && now.saturating_sub(self.at) > 2700 {
            return Err(if matches!(self.step, PhaseGear::Summon(_)) {
                "Grant unconfirmed · Check carried items"
            } else {
                "Equip unconfirmed"
            });
        }
        let carried = live.carried(self.to).ok_or(CHANGED)?;
        if let PhaseGear::Summon(ticket) = &self.step {
            if !ticket.sent()? {
                if now.saturating_sub(self.at) > 2700 {
                    return Err("Grant request unconfirmed");
                }
                return Ok(Progress::Wait);
            }
            if let Some(retry) = self.retry {
                if !retry.compatible(live.api.current(o.ped), self.to.hash) {
                    return Err(CHANGED);
                }
                if !super::super::locker_ready() {
                    return Ok(Progress::Wait);
                }
            }
            if !carried {
                return Ok(Progress::Wait);
            }
            ticket.received();
            // The user's permanent knife and guns must still be present.
            // Some story builds assign a new GUID even to an on-body item.
            let (owner, rows) = live.list(actor)?;
            let mut targets = rows
                .iter()
                .filter(|g| g.hash == self.to.hash && g.worn && g.class == self.to.class);
            let target = targets.next().copied().ok_or(CHANGED)?;
            if owner != o
                || targets.next().is_some()
                || self.retained.iter().any(|g| !rows.contains(g))
                || live.carried(target) != Some(true)
                || live.context() != Some((o.ped, o.inv))
            {
                return Err(CHANGED);
            }
            if let Some(retry) = self.retry.as_mut() {
                let current = live.api.current(o.ped);
                if !retry.compatible(current, target.hash) {
                    return Err(CHANGED);
                }
                retry.next = now.saturating_add(250);
            }
            self.to = target;
            Self::draw(live, o, target);
            self.step = PhaseGear::Draw;
            self.at = now;
            return Ok(Progress::Wait);
        }
        if matches!(self.step, PhaseGear::Take) {
            if carried {
                self.check_stock(live)?;
                Self::draw(live, o, self.to);
                self.step = PhaseGear::Draw;
                self.at = now;
            }
            return Ok(Progress::Wait);
        }
        if !carried {
            return Err(CHANGED);
        }
        if !Self::held(live, self.to) {
            self.stable = None;
            if let Some(retry) = self.retry.as_mut() {
                if !retry.compatible(live.api.current(o.ped), self.to.hash) {
                    return Err(CHANGED);
                }
                if now >= retry.next && super::super::locker_ready() {
                    // No inventory writes here. Verify the retained loadout
                    // directly and reserve the full shelf scan for completion.
                    if self.retained.iter().any(|g| live.carried(*g) != Some(true))
                        || live.carried(self.to) != Some(true)
                        || live.context() != Some((o.ped, o.inv))
                        || !retry.compatible(live.api.current(o.ped), self.to.hash)
                    {
                        return Err(CHANGED);
                    }
                    retry.attempts = retry.attempts.saturating_add(1);
                    let delay = (250 + 150 * u64::from(retry.attempts)).min(1000);
                    retry.next = now.saturating_add(delay);
                    if retry.attempts.is_power_of_two() {
                        log(format_args!(
                            "mission reselect hash={:08X} retry={}",
                            self.to.hash, retry.attempts
                        ));
                    }
                    Self::draw(live, o, self.to);
                }
            }
            return Ok(Progress::Wait);
        }
        if now.saturating_sub(*self.stable.get_or_insert(now)) < 180 {
            return Ok(Progress::Wait);
        }
        self.check_stock(live)?;
        if !Self::held(live, self.to) {
            return Err(CHANGED);
        }
        Ok(Progress::Done)
    }
}
