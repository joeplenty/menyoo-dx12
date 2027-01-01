//! The firearm display catalog and the set of safe locker actions differ.
//! Never use a picture, variant component, worn bit or model hash as an
//! inventory ID. Only a personal locker record may be transferred.
use super::*;

const TRUNK: u32 = 0xB0D77466;
// The whole shelf keeps its fixed read budget. A selected firearm alone
// may use the same upper bound as the subsequent refit tree validation.
const LIST_LIMIT: u32 = 16;
pub(super) const SELECTED_LIMIT: u32 = 192;
const ORDER: [u32; 7] = [
    0xF6F083A9, 0x2F824957, 0x13A8DC79, 0x3DB03763, 0xC4E9D4ED, 0x5694B416, 0xE685E32F,
];

#[derive(Debug, Clone, Copy)]
pub(super) struct Card {
    pub(super) gun: Gun,
    pub(super) variant: Option<&'static str>,
    pub(super) blocked: Option<&'static str>,
    pending: Option<Gun>,
    grant: bool,
    switch: Option<(Gun, Option<&'static str>)>,
    number: usize,
    total: usize,
}
impl Card {
    pub(super) fn refit(&self) -> Option<Gun> {
        if self.pending.is_some() {
            return None;
        }
        self.switch.map(|s| s.0)
    }
    pub(super) fn origin(&self) -> Option<&'static str> {
        self.switch.and_then(|s| s.1)
    }
    pub(super) fn grants(&self) -> bool {
        self.grant
            && !valid_id(self.gun.id)
            && !self.gun.worn
            && matches!(self.gun.class, 1 | 2)
            && (stock::supported(self.gun.hash)
                || (self.variant.is_none()
                    && matches!(self.gun.hash, 0x9C7767FE | 0xCECD88AB | 0xF591E1D5)))
            && self
                .variant
                .is_none_or(|v| variant_fit::supported(self.gun.hash, v))
    }
    pub(super) fn lock_reason(&self) -> Option<&'static str> {
        if self.pending.is_some() {
            Some("Cannot read variant")
        } else if self.grants() || self.refit().is_some() {
            None
        } else if self.grant {
            Some("Parts unverified")
        } else {
            self.blocked
        }
    }
    pub(super) fn still_named(&self, api: &Api, owner: Owner) -> bool {
        if self.pending.is_some() {
            return false;
        }
        if self.grants() || self.refit().is_some() {
            return true;
        }
        let gun = self.gun;
        if variants::names(gun.hash).next().is_none() {
            return true;
        }
        self.blocked.is_none() && selected(api, &owner, gun) == Ok(self.variant)
    }
    pub(super) fn title(&self) -> String {
        if self.pending.is_some() && valid_id(self.gun.id) {
            return format!("{} · Unknown variant", self.gun.name);
        }
        let text = self.variant.unwrap_or(self.gun.name);
        if self.total > 1 {
            format!("{text} · {}/{}", self.number, self.total)
        } else {
            text.into()
        }
    }
}
#[derive(Debug, Default)]
pub(super) struct Shelf {
    pub(super) active: bool,
    pub(super) cards: Vec<Card>,
    shorts: Vec<Card>,
}
impl Shelf {
    // Personal locker records don't survive a mission inventory swap. Leave
    // named cards visible, but never promise a skin on a plain temporary gun.
    pub(super) fn on_person(
        &mut self,
        mut carried: impl FnMut(u32) -> Option<bool>,
        guns: &mut Vec<Gun>,
    ) {
        for c in self.shorts.iter_mut().chain(self.cards.iter_mut()) {
            c.grant = false;
            c.switch = None;
            c.pending = None;
            if c.variant.is_some() {
                c.blocked = Some("Unique variant needs personal locker");
            } else if c.blocked != Some("Unknown type") {
                match carried(c.gun.hash) {
                    Some(worn) => {
                        c.gun.worn = worn;
                        c.blocked = None;
                        if worn {
                            guns.push(c.gun);
                        }
                    }
                    None => c.blocked = Some("Carry status unknown"),
                }
            }
        }
    }

    pub(super) fn entries(&self, class: u8) -> &[Card] {
        match class {
            1 => &self.shorts,
            2 => &self.cards,
            _ => &[],
        }
    }

    pub(super) fn refresh_variant(
        &mut self,
        api: &Api,
        owner: &Owner,
        class: u8,
        cursor: &mut Option<usize>,
    ) {
        let cards = match class {
            1 => &mut self.shorts,
            2 => &mut self.cards,
            _ => return,
        };
        let index = cursor.unwrap_or(0);
        let Some(gun) = cards.get(index).and_then(|c| c.pending) else {
            return;
        };
        let Some(physical) = cards.iter().find(|c| c.gun == gun).copied() else {
            return;
        };
        let Ok(label) = selected(api, owner, gun) else {
            return;
        };
        // Twins are identified only by their own GUID. Never infer the
        // appearance of another copy or enable a refit for either sibling.
        let linked = |c: &Card| c.pending == Some(gun) && !valid_id(c.gun.id);
        if !cards.iter().any(linked) {
            cards[index].pending = None;
            cards[index].variant = label;
            // A twin now owns this appearance. Retire only its catalog
            // placeholder, keeping the cursor on the same physical gun.
            if let Some(i) = cards
                .iter()
                .position(|c| c.gun.hash == gun.hash && !valid_id(c.gun.id) && c.variant == label)
            {
                cards.remove(i);
                if i < index {
                    *cursor = Some(index - 1);
                }
            }
            number_copies(cards, gun.hash);
            return;
        }
        // The single-copy model has one slot per appearance. Keep their
        // indices fixed and move the GUID onto the verified appearance.
        let allowed = cards.iter().any(|c| linked(c) && c.switch.is_some());
        for c in cards.iter_mut().filter(|c| c.pending == Some(gun)) {
            c.pending = None;
            if c.variant == label {
                c.gun = gun;
                c.blocked = physical.blocked;
                c.switch = None;
            } else {
                c.gun = Gun {
                    id: [0; 2],
                    worn: false,
                    ..gun
                };
                c.blocked = Some(reference_reason(gun.worn));
                c.switch = (allowed
                    && c.variant
                        .is_none_or(|v| variant_fit::supported(gun.hash, v)))
                .then_some((gun, label));
            }
        }
    }
}

// Number physical copies with the same verified title only.
fn number_copies(cards: &mut [Card], hash: u32) {
    let physical = |c: &Card| c.gun.hash == hash && valid_id(c.gun.id) && c.pending.is_none();
    for i in 0..cards.len() {
        if !physical(&cards[i]) {
            continue;
        }
        let variant = cards[i].variant;
        let same = |c: &&Card| physical(c) && c.variant == variant;
        let total = cards.iter().filter(same).count();
        let number = cards[..=i].iter().filter(same).count();
        cards[i].number = number;
        cards[i].total = total;
    }
}

fn reference_reason(worn: bool) -> &'static str {
    if worn {
        "Store matching model first"
    } else {
        "Catalog only"
    }
}
pub(super) fn copies(guns: &[Gun], hash: u32) -> Vec<Id> {
    let mut ids: Vec<_> = guns
        .iter()
        .filter(|g| g.hash == hash)
        .map(|g| g.id)
        .collect();
    ids.sort_unstable();
    ids
}

fn selected(api: &Api, owner: &Owner, gun: Gun) -> Result<Option<&'static str>, ()> {
    if !valid_id(gun.id) {
        return Err(());
    }
    let record = api.record(owner.inv.into(), gun.id).map_err(|_| ())?;
    if record.parent() != owner.locker {
        return Err(());
    }
    let item = record.item().map_err(|_| ())?;
    if item.id != gun.id || item.hash != gun.hash {
        return Err(());
    }
    let mut budget = SELECTED_LIMIT;
    variant(api, owner.inv, item, &mut budget)
}

// Ok(None) means an ordinary model. Exhausted budget, invalid data and
// incomplete reads must never authorize an appearance change.
pub(super) fn variant(
    api: &Api,
    inv: u32,
    row: Item,
    budget: &mut u32,
) -> Result<Option<&'static str>, ()> {
    if !valid_id(row.id) || row.slot != SAVED {
        return Err(());
    }
    if row.kids == 0 || variants::names(row.hash).next().is_none() {
        return Ok(None);
    }
    if row.kids > SELECTED_LIMIT || row.kids > *budget {
        return Err(());
    }
    *budget -= row.kids;
    let children = api.children(inv.into(), row).map_err(|_| ())?;
    if children.len() != row.kids as usize {
        return Err(());
    }
    let (body, root) = refit::standard(row.hash).ok_or(())?;
    let mut active = children.iter().filter(|c| c.on && c.slot == root);
    let part = active.next().ok_or(())?;
    if active.next().is_some() || !valid_id(part.id) || part.id == row.id {
        return Err(());
    }
    if part.hash == body {
        Ok(None)
    } else {
        variants::label(row.hash, part.hash, root)
            .map(Some)
            .ok_or(())
    }
}

fn model_records(rows: &[Item], hash: u32) -> Vec<Item> {
    let mut records: Vec<_> = rows
        .iter()
        .copied()
        .filter(|r| r.hash == hash && r.slot == SAVED && valid_id(r.id))
        .collect();
    records.sort_by_key(|r| r.id);
    records
}

pub(super) fn longs(
    live: &Live<'_>,
    inv: u32,
    rows: &[Item],
    table: &[(u32, u8)],
    guns: &mut Vec<Gun>,
    mut shelf: Option<&mut Shelf>,
    arriving: Option<Gun>,
) {
    let mut budget = 160;
    let mut hand = None;
    // A class temporarily missing from the live table stays visible, read-only.
    // The engine is authoritative whenever it supplies a class.
    for &(hash, class) in table {
        let Some(name) = models::name(hash) else {
            continue;
        };
        let sniper = variants::sniper(hash);
        if !matches!(class, 1 | 2) && !sniper && !(class == 0 && models::long_family(hash)) {
            continue;
        }
        let display_class = if class == 1 { 1 } else { 2 };
        let matches = rows.iter().filter(|r| r.hash == hash);
        let n = matches.clone().count();
        let personal = model_records(rows, hash);
        let existing = guns
            .iter()
            .find(|g| g.hash == hash && g.class == display_class)
            .copied();
        let carried = if !matches!(class, 1 | 2) || n == 0 {
            None
        } else if let Some(g) = existing {
            Some(g.worn)
        } else {
            wire::carried(live.api, live.ped, hash)
        };
        let only_body_record = matches.clone().filter(|r| r.slot != TRUNK).count() == 1;
        let mut by_model = Vec::new();
        for &row in &personal {
            let gun = Gun {
                hash,
                name,
                id: row.id,
                class: display_class,
                worn: carried == Some(true),
            };
            let blocked = match (class, carried) {
                (0, _) => Some("Unknown type"),
                (_, None) => Some("Carry status unknown"),
                (_, Some(false)) => None,
                (_, Some(true)) if only_body_record => None,
                _ => {
                    // Hash-based carry is insufficient for twins. Hold back
                    // every sibling until the native identifies the exact copy.
                    // During take the selected ID is only a draw target. Final
                    // verification must still read the actual held GUID.
                    let held = *hand.get_or_insert_with(|| live.held());
                    let key = (hash, row.id);
                    if held == Some(key)
                        || (arriving.is_some_and(|t| (t.hash, t.id) == key)
                            && !held.is_some_and(|(h, _)| h == hash))
                    {
                        None
                    } else {
                        Some("Already carrying this model")
                    }
                }
            };
            if existing.is_none() && blocked.is_none() {
                guns.push(gun);
            }
            if shelf.is_some() {
                let appearance = if row.kids > LIST_LIMIT && variants::names(hash).next().is_some()
                {
                    Err(())
                } else {
                    variant(live.api, inv, row, &mut budget)
                };
                by_model.push(Card {
                    gun,
                    blocked,
                    pending: appearance.is_err().then_some(gun),
                    grant: false,
                    switch: None,
                    variant: appearance.ok().flatten(),
                    number: 1,
                    total: 1,
                });
            }
        }
        let Some(s) = shelf.as_deref_mut() else {
            continue;
        };
        let empty = Gun {
            id: [0; 2],
            hash,
            name,
            class: display_class,
            worn: false,
        };
        if personal.is_empty() {
            let reason = if class == 0 {
                "Unknown type"
            } else if n == 0 {
                "Unowned"
            } else if matches.clone().all(|r| r.slot == TRUNK) {
                "Trunk"
            } else if matches.clone().any(|r| r.slot == SAVED) {
                "Unknown ID"
            } else {
                "Temporary weapon"
            };
            by_model.push(Card {
                gun: empty,
                pending: None,
                variant: None,
                blocked: Some(reason),
                switch: None,
                grant: n == 0 && matches!(class, 1 | 2),
                number: 1,
                total: 1,
            });
        }
        // Keep every physical copy. A numbered duplicate is selectable by its
        // full GUID, even if both guns have the same title and illustration.
        number_copies(&mut by_model, hash);
        // A single stored model can be switched explicitly. Do not use
        // a missing variant as permission to create a duplicate firearm.
        let origin = if n == 1
            && personal.len() == 1
            && personal[0].kids > 0
            && carried == Some(false)
            && matches!(class, 1 | 2)
            && by_model.len() == 1
            && by_model[0].blocked.is_none()
            && variants::names(hash).next().is_some()
        {
            Some((by_model[0].gun, by_model[0].variant))
        } else {
            None
        };
        let pending = if personal.len() == 1 {
            by_model[0].pending
        } else {
            None
        };
        let mut reference = |v: Option<&'static str>| {
            if !by_model
                .iter()
                .any(|c| c.variant == v && (pending.is_some() || c.pending.is_none()))
            {
                by_model.push(Card {
                    gun: empty,
                    pending,
                    variant: v,
                    blocked: Some(reference_reason(carried == Some(true))),
                    grant: matches!(class, 1 | 2) && n == 0,
                    switch: origin
                        .filter(|_| v.is_none_or(|name| variant_fit::supported(hash, name))),
                    number: 1,
                    total: 1,
                });
            }
        };
        reference(None);
        for title in variants::names(hash) {
            reference(Some(title));
        }
        if class == 1 {
            s.shorts.extend(by_model);
        } else {
            s.cards.extend(by_model);
        }
    }
    if let Some(s) = shelf {
        // → goes to usable stored guns first. ← starts at the seven sniper
        // families, then their other owned copies, then their catalog art.
        s.shorts
            .sort_by_key(|c| (c.blocked.is_some(), c.gun.worn, c.variant.is_some()));
        let mut lead = [false; 7];
        s.cards
            .sort_by_key(|c| (c.blocked.is_some(), c.gun.worn, c.variant.is_some()));
        let mut priority = Vec::new();
        let mut rest = Vec::new();
        for c in s.cards.drain(..) {
            if let Some(i) = ORDER.iter().position(|&h| h == c.gun.hash)
                && !lead[i]
            {
                lead[i] = true;
                priority.push((i, c));
            } else {
                rest.push(c);
            }
        }
        rest.sort_by_key(|c| {
            match (
                variants::sniper(c.gun.hash),
                c.blocked.is_some(),
                c.gun.worn,
                c.variant.is_some(),
            ) {
                (false, false, false, _) => 0,
                (false, false, true, _) => 1,
                (false, true, _, false) => 2,
                (false, true, _, true) => 3,
                (true, true, _, _) => 4,
                (true, false, _, _) => 5,
            }
        });
        priority.sort_by_key(|(i, _)| std::cmp::Reverse(*i));
        rest.extend(priority.into_iter().map(|(_, c)| c));
        s.cards = rest;
        let mut seen = std::collections::BTreeSet::new();
        let line = s
            .cards
            .iter()
            .filter(|c| c.blocked != Some("Catalog only"))
            .map(|c| {
                seen.insert(c.gun.hash);
                format!(
                    "{}={}",
                    c.title(),
                    c.blocked
                        .unwrap_or(if c.gun.worn { "Carried" } else { "Stored" })
                )
            })
            .collect::<Vec<_>>()
            .join(" | ");
        static LAST: Mutex<String> = Mutex::new(String::new());
        if let Ok(mut last) = LAST.try_lock()
            && *last != line
        {
            log(format_args!(
                "long catalog models={} cards={} {line}",
                seen.len(),
                s.cards.len()
            ));
            *last = line;
        }
    }
}
