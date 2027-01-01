//! Radial direction chooses a carry category only. The engine decides where
//! a new gun fits. Never infer an occupied gun's identity from an angle.
use super::*;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(super) enum Sector {
    #[default]
    Center,
    Top,
    UpperRight,
    Right,
    UpperLeft,
    Left,
    LowerLeft,
    Bottom,
    Other,
}
impl Sector {
    // Sony Raw HID and XInput both report positive Y for stick up.
    pub(super) fn read(self, (x, y): (f32, f32)) -> Self {
        if !x.is_finite() || !y.is_finite() {
            return Self::Other;
        }
        if x * x + y * y < 0.32 * 0.32 {
            return self;
        }
        let angle = x.atan2(y).to_degrees().rem_euclid(360.);
        // Small hysteresis avoids switching twice along a diagonal.
        let previous = match self {
            Self::Top => 0.,
            Self::UpperRight => 45.,
            Self::Right => 90.,
            Self::UpperLeft => 315.,
            Self::Left => 270.,
            Self::LowerLeft => 225.,
            Self::Bottom => 180.,
            _ => -500.,
        };
        let delta = (angle - previous).abs();
        if previous >= 0. && delta.min(360. - delta) < 25. {
            return self;
        }
        match ((angle + 22.5) / 45.) as u8 % 8 {
            0 => Self::Top,
            1 => Self::UpperRight,
            2 => Self::Right,
            7 => Self::UpperLeft,
            6 => Self::Left,
            5 => Self::LowerLeft,
            4 => Self::Bottom,
            _ => Self::Other,
        }
    }
    fn direction(self) -> &'static str {
        match self {
            Self::Top => "12:00",
            Self::UpperRight => "1:30",
            Self::Right => "3:00",
            Self::UpperLeft => "10:30",
            Self::Left => "9:00",
            Self::LowerLeft => "7:30",
            Self::Bottom => "6:00",
            Self::Center => "Native wheel",
            Self::Other => "Other slot",
        }
    }
    pub(super) fn class(self) -> Option<u8> {
        match self {
            Self::Top | Self::UpperRight => Some(1),
            Self::Left | Self::Bottom => Some(2),
            Self::LowerLeft => Some(items::MELEE),
            Self::UpperLeft => Some(items::THROW),
            Self::Right => Some(items::BLUNT),
            _ => None,
        }
    }
}
#[derive(Default)]
pub(super) struct Cursor {
    pub(super) sector: Sector,
    pub(super) class: u8,
    pub(super) stock: Option<Vec<(u32, u8)>>,
    pub(super) force_add: bool,
    pub(super) confirm_refit: bool,
    pub(super) baseline: u32,
    published: Option<Published>,
}
// Coordinates, visual labels and the model hash alone cannot distinguish
// same-model copies or an owned item from a request for a new one.
struct Published {
    owner: Owner,
    sector: Sector,
    force_add: bool,
    index: usize,
    gun: Gun,
    grant: bool,
    refit: Option<Gun>,
    confirmed: bool,
    view: Hud,
}
pub(super) enum Route {
    Wait,
    Swap,
    Add(Gun),
    Gear(Gun),
}
impl Cursor {
    pub(super) fn handles(&self, axes: (f32, f32)) -> bool {
        self.sector.read(axes) != Sector::Other
    }
    pub(super) fn release_matches(&self, axes: (f32, f32), b: &Browse) -> bool {
        let Some(shown) = self.published.as_ref() else {
            return false;
        };
        let card = b.card(self.class);
        self.sector != Sector::Other
            && self.sector.read(axes) == self.sector
            && self.sector == shown.sector
            && self.force_add == shown.force_add
            && b.owner == shown.owner
            && self.class == shown.gun.class
            && b.target(self.class) == Some(shown.gun)
            && b.index[self.class as usize - 1] == Some(shown.index)
            && card.is_some_and(|c| c.grants()) == shown.grant
            && card.and_then(|c| c.refit()) == shown.refit
            && self.confirm_refit == shown.confirmed
            && card.and_then(|c| c.variant) == shown.view.variant
            && card
                .map(|c| c.title())
                .unwrap_or_else(|| shown.gun.name.into())
                == shown.view.detail
            && hud_visible()
            && VIEW
                .try_lock()
                .is_ok_and(|view| view.as_ref() == Some(&shown.view))
    }
    fn count(&self) -> Option<usize> {
        self.stock
            .as_ref()
            .map(|s| s.iter().filter(|v| v.1 == self.class).count())
    }
    pub(super) fn can_override(&self) -> bool {
        matches!(self.sector.class(), Some(1 | 2)) && self.count() == Some(1)
    }
    fn initial_class(b: &Browse, selected: u32) -> u8 {
        b.guns
            .iter()
            .find(|g| g.class <= 2 && g.worn && g.hash == selected)
            .or_else(|| {
                b.guns.iter().find(|g| {
                    g.class <= 2 && g.worn && b.guns.iter().any(|x| !x.worn && x.class == g.class)
                })
            })
            .or_else(|| b.guns.iter().find(|g| g.class <= 2 && !g.worn))
            .map(|g| g.class)
            .unwrap_or(0)
    }
    fn track(&mut self, b: &mut Browse, axes: (f32, f32)) -> bool {
        let next = self.sector.read(axes);
        if next == self.sector && (self.class != 0 || self.sector == Sector::Other) {
            return false;
        }
        self.sector = next;
        self.class = if next == Sector::Center {
            Self::initial_class(b, self.baseline)
        } else {
            next.class().unwrap_or(0)
        };
        b.shelf.active = next.class().is_some() && !b.shelf.entries(self.class).is_empty();
        self.force_add = false;
        self.confirm_refit = false;
        b.index = [None; 5];
        true
    }
    pub(super) fn route(
        &self,
        b: &Browse,
        f: Frame,
        held: Option<(u32, Id)>,
        elapsed: u64,
    ) -> ResultW<Route> {
        if elapsed > 2100 {
            return Err("Cannot identify selected slot");
        }
        if f.open || elapsed < 150 {
            return Ok(Route::Wait);
        }
        let to = b.target(self.class).ok_or("Cannot select this slot")?;
        let directed = self.sector.class() == Some(to.class);
        let card = b.card(self.class);
        if let Some(reason) = card.and_then(|card| card.lock_reason()) {
            return Err(reason);
        }
        let refit = card.and_then(|c| c.refit()).is_some();
        if refit != self.confirm_refit || (refit && !directed) {
            return Err("Refit canceled");
        }
        if to.class >= items::MELEE
            || (matches!(to.class, 1 | 2) && (to.worn || temporary(b.owner.inv)))
        {
            if !directed {
                return Err(CHANGED);
            }
            return Ok(if elapsed >= 310 {
                Route::Gear(to)
            } else {
                Route::Wait
            });
        }
        let count = self.count();
        let grant = card.is_some_and(|c| c.grants());
        if self.force_add
            || (directed && (count == Some(0) || ((grant || refit) && count == Some(1))))
        {
            if !directed || !matches!(count, Some(0 | 1)) {
                return Err("Cannot verify empty slot");
            }
            let unrelated = |hash| {
                hash != 0
                    && hash != self.baseline
                    && models::name(hash).is_some()
                    && !self
                        .stock
                        .as_ref()
                        .is_some_and(|v| v.contains(&(hash, to.class)))
            };
            if held.is_some_and(|v| unrelated(v.0)) || unrelated(f.selected) {
                return Err("Weapon type does not match slot");
            }
            return Ok(if elapsed >= 310 {
                Route::Add(to)
            } else {
                Route::Wait
            });
        }
        // A positively identified same-class GUID always wins automatic mode.
        // An occupied but unidentifiable slot must never be put away.
        if let Some(key) = held
            && b.identify(key).is_some()
        {
            return Ok(Route::Swap);
        }
        if elapsed < 650 {
            return Ok(Route::Wait);
        }
        if !directed {
            return Err("Aim right stick at a gun slot");
        }
        if count.is_none() {
            return Err("Cannot count carried weapons");
        }
        if count == Some(2) {
            return Err("No free slots · Pick a gun to replace");
        }
        if count != Some(1) {
            return Err(CHANGED);
        }
        let is_same = |hash| {
            self.stock
                .as_ref()
                .is_some_and(|s| s.contains(&(hash, to.class)))
        };
        if held.is_some_and(|(h, _)| is_same(h)) || is_same(f.selected) {
            return Err("Swap target unknown · ↓ Fill slot");
        }
        // A vacant sector may leave the previous sidearm in hand. Never
        // replace that unrelated gun, and never add if a new gun was picked.
        if let Some((h, _)) = held
            && h != 0
            && h != self.baseline
            && models::name(h).is_some()
        {
            return Err("Weapon type does not match slot");
        }
        if f.selected != 0 && f.selected != self.baseline && models::name(f.selected).is_some() {
            return Err(CHANGED);
        }
        Ok(Route::Add(to))
    }
    fn show(&mut self, b: &Browse, armed: bool) {
        // Revoke before any early return. If the renderer holds VIEW, the
        // previous card must neither persist nor authorize this selection.
        self.published = None;
        CAN_ADD.store(false, Ordering::Release);
        VISIBLE_UNTIL.store(0, Ordering::Release);
        let class = self.class;
        let label = match class {
            1 => "Sidearm",
            2 => "Long gun",
            items::MELEE => "Melee",
            items::BLUNT => "Blunt",
            items::THROW => "Throwables",
            _ => "Native wheel",
        };
        let card = b.card(class);
        let blocked = card.and_then(|c| c.lock_reason());
        if class == 0 {
            display(
                "L1 Locker",
                if self.sector == Sector::Other {
                    "4:30 · Native gear and binoculars"
                } else {
                    "Aim the right stick at a slot"
                }
                .into(),
                "3:00 Blunt · 7:30 Melee · 10:30 Throwables",
                0,
                120000,
            );
            return;
        }
        let total = b.options(class).count();
        let first = b.options(class).next().copied();
        let Some(g) = b.target(class).or(first) else {
            if class >= items::MELEE {
                let empty = match class {
                    items::MELEE => "No knives or batons in your locker",
                    items::BLUNT => "Cannot verify carried blunt weapons",
                    _ => "No throwables or gear carried",
                };
                display(
                    match class {
                        items::MELEE => "7:30 · Melee",
                        items::BLUNT => "3:00 · Blunt",
                        _ => "10:30 · Throwables",
                    },
                    empty.into(),
                    "Aim right stick at another slot",
                    0,
                    120000,
                );
                return;
            }
            display(
                "No weapon to swap",
                if b.guns.iter().all(|g| g.class > 2 || g.worn) {
                    b.empty_reason().into()
                } else {
                    format!("No stored weapon · {label}")
                },
                "Aim right stick at another slot",
                3,
                120000,
            );
            return;
        };
        let blocked = blocked.or_else(|| gear::mount_block(&b.guns, g));
        let slot = self.sector.direction();
        let summoning = gear::summon(g);
        let session_gun = temporary(b.owner.inv) && matches!(g.class, 1 | 2);
        let draw = class >= items::MELEE || g.worn || session_gun;
        let grant = card.is_some_and(|c| c.grants());
        let refit = card.and_then(|c| c.refit());
        let mode = if let Some(reason) = blocked {
            reason
        } else if refit.is_some() {
            if armed && self.confirm_refit {
                "Refit and equip"
            } else {
                "Refit existing weapon"
            }
        } else if summoning {
            if armed {
                "Spawn and equip"
            } else {
                "Unowned · Can spawn"
            }
        } else if session_gun && !g.worn {
            if armed {
                "Temp grant and equip"
            } else {
                "Unowned · Temp grant"
            }
        } else if grant {
            if armed { "Grant and equip" } else { "Unowned" }
        } else if g.worn && class <= 2 {
            "Carried"
        } else if !armed {
            "Preview"
        } else if class >= items::MELEE {
            if g.worn {
                "Carried"
            } else if b.guns.iter().any(|w| w.worn && w.class == class) {
                "Swap"
            } else {
                "Take out"
            }
        } else if self.force_add || (self.count() == Some(0) && self.sector.class().is_some()) {
            "Fill slot"
        } else if self.can_override() {
            "Auto · Swap first"
        } else {
            "Swap"
        };
        let hint = if blocked.is_some() {
            "← → Browse · Release L1 · No change"
        } else if !armed && b.index[class as usize - 1].is_some() {
            "→ Last choice · ← Previous · Hold to browse"
        } else if !armed && class == 2 {
            "← Snipers · → Long guns · Hold to browse"
        } else if !armed {
            "← → Select · Hold to browse"
        } else if refit.is_some() {
            if self.confirm_refit {
                "↓ Undo · Release L1 to refit and equip"
            } else {
                "↓ Keep parts, may limit use · Release L1 to cancel"
            }
        } else if summoning {
            "← → Pick · Release L1 to spawn · ○ Cancel"
        } else if session_gun && !g.worn {
            "Release L1 for a temp grant · No save · ○ Cancel"
        } else if grant {
            "← → Pick · Release L1 to grant · ○ Cancel"
        } else if draw {
            "← → Pick · Release L1 to equip · ○ Cancel"
        } else if self.force_add {
            "← → Pick · ↓ Auto · Release L1 to add · ○ Cancel"
        } else if self.can_override() {
            "← → Pick · ↓ Fill slot · Release L1 to apply · ○ Cancel"
        } else if mode == "Fill slot" {
            "← → Pick · Release L1 to add · ○ Cancel"
        } else {
            "← → Pick · Release L1 to swap · ○ Cancel"
        };
        let n = b.index[class as usize - 1].unwrap_or(0) + 1;
        let label = if class == 2 && variants::sniper(g.hash) {
            "Sniper"
        } else {
            label
        };
        let title = format!("{slot} · {label}  {n}/{total}  ·  {mode}");
        let panel = Hud {
            title,
            detail: card.map(|c| c.title()).unwrap_or_else(|| g.name.into()),
            variant: card.and_then(|c| c.variant),
            hint: hint.into(),
            tone: 0,
            candidate: Some(g.hash),
        };
        let Ok(mut view) = VIEW.try_lock() else {
            return;
        };
        if armed && let Some(index) = b.index[class as usize - 1] {
            self.published = Some(Published {
                owner: b.owner,
                sector: self.sector,
                force_add: self.force_add,
                index,
                gun: g,
                grant,
                refit,
                confirmed: self.confirm_refit,
                view: panel.clone(),
            });
        }
        *view = Some(panel);
        VISIBLE_UNTIL.store(
            hook_monotonic_ms().saturating_add(120000),
            Ordering::Release,
        );
        drop(view);
        CAN_ADD.store(
            self.published.is_some()
                && (refit.is_some() || self.can_override())
                && !g.worn
                && blocked.is_none()
                && !session_gun
                && !grant,
            Ordering::Release,
        );
        if let Ok(mut status) = STATE.try_lock() {
            *status = if armed { "L1 Locker" } else { PREVIEW };
        }
        log(format_args!(
            "sector={slot} class={class} candidate={} {n}/{total} mode={mode}",
            card.map(|c| c.title()).unwrap_or_else(|| g.name.into())
        ));
    }
}

// Session-local cursor only. It can change a preview, never authorize a
// grant, keep a confirmation or pin an old inventory slot across a reload.
#[derive(Clone, Copy)]
struct Mark {
    hash: u32,
    id: Id,
    variant: Option<&'static str>,
}

#[derive(Default)]
pub(super) struct Recall {
    owner: Option<Owner>,
    marks: [Option<Mark>; 5],
}
impl Recall {
    fn note(&mut self, b: &Browse, class: u8) {
        let Some(g) = b.target(class) else { return };
        let card = b.card(class);
        if card.is_some_and(|c| c.lock_reason().is_some())
            || gear::mount_block(&b.guns, g).is_some()
        {
            return;
        }
        if self.owner != Some(b.owner) {
            self.owner = Some(b.owner);
            self.marks.fill(None);
        }
        self.marks[usize::from(class - 1)] = Some(Mark {
            hash: g.hash,
            id: g.id,
            variant: card.and_then(|c| c.variant),
        });
    }

    fn preview(&mut self, b: &mut Browse, class: u8) -> bool {
        if self.owner != Some(b.owner) {
            *self = Self {
                owner: Some(b.owner),
                ..Self::default()
            };
            return false;
        }
        let Some(slot) = class.checked_sub(1).map(usize::from) else {
            return false;
        };
        let Some(mark) = self.marks.get(slot).copied().flatten() else {
            return false;
        };
        let mut found = None;
        for (i, g) in b.options(class).enumerate() {
            if mark.hash != g.hash || (valid_id(mark.id) && g.id != mark.id) {
                continue;
            }
            let card = b
                .shelf
                .active
                .then(|| b.shelf.entries(class).get(i))
                .flatten();
            if card.and_then(|c| c.variant) != mark.variant
                || card.is_some_and(|c| c.lock_reason().is_some())
                || gear::mount_block(&b.guns, *g).is_some()
            {
                continue;
            }
            if found.is_some() {
                found = None;
                break;
            }
            found = Some(i);
        }
        b.index[slot] = found;
        if found.is_none() {
            self.marks[slot] = None;
        }
        found.is_some()
    }
}

#[cfg(test)]
#[path = "navigation_tests.rs"]
mod navigation_tests;

impl Runner {
    pub(super) fn choose(&mut self, a: &Api, f: Frame, event: Event) {
        let fresh = self.browse.is_none() && self.preview.is_none();
        if fresh {
            self.cursor.confirm_refit = false;
            if !super::super::locker_ready() {
                if !self.warned {
                    self.warned = true;
                    display(
                        "Equip in progress",
                        "Checking again after the workbench closes".into(),
                        "",
                        1,
                        1700,
                    );
                }
                return;
            }
            let b = match Self::load_browse(a, f) {
                Ok(b) => b,
                Err(e) => {
                    self.finish(e, "Cannot open locker".into(), 3);
                    return;
                }
            };
            let live = Live {
                api: a,
                ped: b.owner.ped,
            };
            self.cursor.baseline = f.selected;
            self.cursor.stock = if temporary(b.owner.inv) {
                None
            } else {
                live.occupancy().ok()
            };
            if let Some(stock) = &self.cursor.stock {
                log(format_args!(
                    "all carried short={} long={}",
                    stock.iter().filter(|p| p.1 == 1).count(),
                    stock.iter().filter(|p| p.1 == 2).count()
                ));
            }
            self.preview = Some(b);
        }
        let Some(b) = self.preview.as_mut().or(self.browse.as_mut()) else {
            return;
        };
        if f.ped != b.owner.actor {
            self.finish(CHANGED, "Character changed".into(), 3);
            return;
        }
        let changed = self.cursor.track(b, self.stick);
        if changed
            && self.cursor.sector.class().is_some()
            && self.recall.preview(b, self.cursor.class)
        {
            let class = self.cursor.class;
            let remembered = (b.target(class), b.card(class).and_then(|c| c.variant));
            b.refresh_variant(a, class);
            if b.card(class).is_some_and(|c| c.lock_reason().is_some())
                || (b.target(class), b.card(class).and_then(|c| c.variant)) != remembered
            {
                b.index[usize::from(class - 1)] = None;
            }
        }
        if changed && self.browse.is_some() {
            self.preview = self.browse.take();
            BUSY.store(false, Ordering::Release);
        }
        // Retry while L1 remains held, never on the release itself. The
        // first successful preview does not arm a hidden candidate.
        let mut refresh = changed
            || fresh
            || !hud_visible()
            || (self.browse.is_some() && self.cursor.published.is_none());
        if changed && !matches!(event, Event::Turn(_)) {
            self.control.repeat = None;
        }
        let event = if matches!(event, Event::Repeat(_))
            && (changed || self.browse.is_none() || self.cursor.published.is_none())
        {
            // A held direction must never arm a new sector by itself.
            self.control.repeat = None;
            Event::Idle
        } else {
            event
        };
        if let Event::Turn(dir) | Event::Repeat(dir) = event {
            // Even wrapping back to the same index needs fresh consent.
            self.cursor.confirm_refit = false;
            if self.cursor.class == 0 {
                if let Some(b) = self.preview.as_ref() {
                    self.cursor.show(b, false);
                }
                return;
            }
            if !super::super::locker_ready() {
                self.finish(
                    "Equip in progress",
                    "Try again after the workbench closes".into(),
                    3,
                );
                return;
            }
            let preview = self.browse.is_none();
            if let Some(b) = self.preview.as_mut().or(self.browse.as_mut()) {
                // Right selects the recalled preview on its first press.
                // Once armed, all subsequent presses or repeats move by one.
                if !preview || dir < 0 || b.target(self.cursor.class).is_none() {
                    b.turn(self.cursor.class, dir);
                }
                b.refresh_variant(a, self.cursor.class);
                if b.card(self.cursor.class).is_some_and(|c| {
                    c.gun.worn || c.lock_reason().is_some() || c.grants() || c.refit().is_some()
                }) {
                    self.cursor.force_add = false;
                }
                if b.target(self.cursor.class).is_some() && self.browse.is_none() {
                    self.browse = self.preview.take();
                    BUSY.store(true, Ordering::Release);
                }
                refresh = true;
            }
        } else if event == Event::ToggleFill
            && let Some(b) = self.browse.as_ref()
        {
            // Down applies only to the card that was already published.
            // A second press always withdraws consent, even under contention.
            if b.card(self.cursor.class).and_then(|c| c.refit()).is_some() {
                self.cursor.force_add = false;
                self.cursor.confirm_refit = !self.cursor.confirm_refit
                    && CAN_ADD.load(Ordering::Acquire)
                    && self.cursor.release_matches(self.stick, b);
            } else if CAN_ADD.load(Ordering::Acquire) && self.cursor.can_override() {
                self.cursor.force_add = !self.cursor.force_add;
            }
            refresh = true;
        }
        if refresh && let Some(b) = self.browse.as_ref().or(self.preview.as_ref()) {
            self.cursor.show(b, self.browse.is_some());
            if self.cursor.sector.class().is_some() && self.cursor.published.is_some() {
                self.recall.note(b, self.cursor.class);
            }
        }
    }
}

#[test]
fn wheel_release_requires_the_current_published_card() {
    let _lock = crate::TEST_INPUT_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let old_on = ON.swap(true, Ordering::AcqRel);
    let old_add = CAN_ADD.swap(false, Ordering::AcqRel);
    let old_until = VISIBLE_UNTIL.swap(0, Ordering::AcqRel);
    let old_status = *STATE.lock().unwrap();
    let old_view = VIEW.lock().unwrap().take();
    let result = std::panic::catch_unwind(|| {
        let gun = Gun {
            id: [7, 8],
            hash: 0xF6F0_83A9,
            class: 2,
            worn: false,
            name: "FF-50",
        };
        let mut b = Browse {
            owner: Owner {
                ped: [1, 2],
                actor: 3,
                inv: 4,
                locker: [5, 6],
            },
            guns: vec![gun, Gun { id: [9, 10], ..gun }],
            index: [None; 5],
            shelf: catalog::Shelf::default(),
        };
        let mut c = Cursor::default();
        let left = (-1., 0.);
        let bottom = (0., -1.);
        assert!(c.track(&mut b, left));
        b.turn(2, 1);
        c.show(&b, false);
        assert!(!c.release_matches(left, &b));
        c.show(&b, true);
        assert!(c.release_matches(left, &b));
        assert!(!c.release_matches(bottom, &b));
        c.force_add = true;
        assert!(!c.release_matches(left, &b));
        c.force_add = false;
        c.confirm_refit = true;
        assert!(!c.release_matches(left, &b));
        c.confirm_refit = false;
        b.owner.actor += 1;
        assert!(!c.release_matches(left, &b));
        b.owner.actor -= 1;
        b.guns.swap(0, 1); // same title, hash, class and index, different GUID
        assert!(!c.release_matches(left, &b));
        b.guns.swap(0, 1);
        VIEW.lock().unwrap().as_mut().unwrap().detail.push('!');
        assert!(!c.release_matches(left, &b));
        c.show(&b, true);
        let busy = VIEW.lock().unwrap();
        b.turn(2, 1);
        c.show(&b, true);
        drop(busy);
        assert!(!hud_visible() && !c.release_matches(left, &b));
        c.show(&b, true);
        assert!(c.release_matches(left, &b));
        c.show(&b, false);
        assert!(!c.release_matches(left, &b));
        assert!(c.track(&mut b, (1., 0.)));
        c.show(&b, false);
        assert!(!c.release_matches((1., 0.), &b));
    });
    *VIEW.lock().unwrap_or_else(|e| e.into_inner()) = old_view;
    *STATE.lock().unwrap_or_else(|e| e.into_inner()) = old_status;
    VISIBLE_UNTIL.store(old_until, Ordering::Release);
    CAN_ADD.store(old_add, Ordering::Release);
    ON.store(old_on, Ordering::Release);
    if let Err(e) = result {
        std::panic::resume_unwind(e);
    }
}
