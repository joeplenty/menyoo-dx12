//! Story Mode family account (Phone Savings). Amounts below are whole dollars.
//! The game reports capacity for the account but stores limits on individual tiers.
use super::*;

type Tiers = [i64; 5];

fn index(hash: u32) -> Option<usize> {
    SAVINGS_CASH_LEAF_SLOTS.iter().position(|&h| h == hash)
}
fn defaults() -> Tiers {
    SAVINGS_CASH_LEAF_SLOTS.map(|h| vanilla_cash_leaf_cap(h).unwrap_or(0))
}

#[derive(Clone, Copy)]
pub(super) enum Scope<'a> {
    #[cfg(test)]
    Cash(i64),
    OtherAccounts(&'a [u32]),
    Family(Tiers),
    SavedMinimum(Tiers),
}
impl Scope<'_> {
    pub(super) fn target(self, hash: u32, cash: i64) -> Option<i64> {
        match (self, index(hash)) {
            (Self::OtherAccounts(_), Some(_)) => None,
            (Self::OtherAccounts(excluded), None)
                if (hash == SAVELOAD_DEFAULT_CAP_SLOT_HASH || is_known_finite_cash_leaf(hash))
                    && !excluded.contains(&hash) =>
            {
                Some(cash)
            }
            (Self::SavedMinimum(limits), Some(i)) if limits[i] > 0 => Some(limits[i]),
            #[cfg(test)]
            (Self::Cash(0), Some(_)) => None,
            #[cfg(test)]
            (Self::Cash(old), _) => Some(target_cap_for_cash_leaf_tier_safe(hash, cash, old)),
            (Self::Family(limits), Some(i)) if limits[i] > 0 => Some(limits[i]),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Default)]
struct Owned {
    has: [bool; 5],
    held: Tiers,
    story_floor: Tiers,
}
impl Owned {
    fn observe(&mut self, hash: u32, qty: i64) {
        if let Some(i) = index(hash) {
            self.has[i] = true;
            self.held[i] = self.held[i].saturating_add(qty.max(0));
        }
    }
}

// Preserve the part of the engine's capacity not explained by known tiers.
// Add the difference ONCE, to the last unlocked tier. Never lower a tier below
// the chapter floor or the amount already deposited there.
fn plan(goal: i64, live: i64, owned: &Owned, previous: Option<Tiers>) -> Option<Tiers> {
    if live <= 0 || !(0..=CASH_CAP_UNLOCKED_I64).contains(&goal) {
        return None;
    }
    let last = owned.has.iter().rposition(|&v| v)?;
    let mut next = defaults();
    let prev = previous.unwrap_or(next);
    let mut remaining = goal.checked_sub(live)?;
    for i in 0..5 {
        if owned.held[i] > CASH_CAP_UNLOCKED_I64 {
            return None;
        }
        next[i] = next[i].max(owned.story_floor[i]).max(owned.held[i]);
        if owned.has[i] {
            remaining = remaining.checked_add(prev[i] - next[i])?;
        }
    }
    if goal > 0 {
        next[last] = next[last].checked_add(remaining.max(0))?;
    }
    (next[last] <= CASH_CAP_UNLOCKED_I64).then_some(next)
}

fn credit_amount(request: i64, balance: i64, cap: i64) -> i64 {
    if request <= 0 || balance < 0 || cap <= balance {
        return 0;
    }
    request.min(cap - balance).min(CASH_CAP_UNLOCKED_I64)
}

#[derive(Clone, Copy)]
struct Deposit {
    inv: u64,
    base_balance: i64,
    amount: i64,
    start: u64,
}
#[derive(Debug, PartialEq, Eq)]
enum Credit {
    Waiting,
    Confirmed,
    Partial(i64),
    Changed,
    Unconfirmed,
}
impl Deposit {
    fn result(self, inv: u64, balance: i64, tick: u64) -> Credit {
        let delta = balance.saturating_sub(self.base_balance);
        if inv != self.inv || delta < 0 || delta > self.amount {
            return Credit::Changed;
        }
        if delta == self.amount {
            return Credit::Confirmed;
        }
        if tick.saturating_sub(self.start) < 90 {
            return Credit::Waiting;
        }
        if delta > 0 {
            Credit::Partial(delta)
        } else {
            Credit::Unconfirmed
        }
    }
}

// The story account is owned by the game. Observe it independently of
// trainer targets, and notify the phone only after a changed reading.
static STORY: Mutex<Option<(u64, u64, i64, i64)>> = Mutex::new(None);
static TARGET: AtomicI64 = AtomicI64::new(0);
static DIRTY: AtomicBool = AtomicBool::new(false);
static VERIFY_AT: AtomicU64 = AtomicU64::new(0);
static CREDIT_ACTIVE: AtomicBool = AtomicBool::new(false);
static CREDIT: Mutex<Option<Deposit>> = Mutex::new(None);
static STATUS: Mutex<String> = Mutex::new(String::new());
static STATE: Mutex<Option<Applied>> = Mutex::new(None);
static LOAD: AtomicU64 = AtomicU64::new(0);
#[derive(Clone, Copy)]
struct Applied {
    inv: u64,
    epoch: u64,
    goal: i64,
    caps: Tiers,
    measured: i64,
    previous: Tiers,
    mask: [bool; 5],
    before: i64,
    original_cap: i64,
    story_floor: Tiers,
}

fn status(s: impl Into<String>) {
    if let Ok(mut text) = STATUS.lock() {
        *text = s.into();
    }
}
pub fn family_status_text() -> String {
    if !is_installed() {
        return "Waiting for game".into();
    }
    STATUS
        .lock()
        .ok()
        .filter(|s| !s.is_empty())
        .map(|s| s.clone())
        .unwrap_or_else(|| "Reading story limit".into())
}
pub fn set_family_total_target(total: i64) {
    if total != 0 && !(1_000..=CASH_CAP_UNLOCKED_I64).contains(&total) {
        return;
    }
    if TARGET.swap(total, Ordering::AcqRel) != total {
        status("Limit pending");
        DIRTY.store(true, Ordering::Release);
    }
}
pub fn request_family_total(total: i64) -> bool {
    if total != 0 && !(1_000..=CASH_CAP_UNLOCKED_I64).contains(&total) {
        return false;
    }
    set_family_total_target(total);
    status("Limit pending");
    DIRTY.store(true, Ordering::Release);
    true
}
pub(super) fn managed() -> bool {
    TARGET.load(Ordering::Acquire) > 0
        || DIRTY.load(Ordering::Acquire)
        || VERIFY_AT.load(Ordering::Acquire) > 0
}
pub(super) fn on_load() {
    if let Ok(mut tracked) = STORY.lock() {
        *tracked = None;
    }
    DIAG_CAP_SAVINGS.store(0, Ordering::Release);
    LOAD.fetch_add(1, Ordering::AcqRel);
    if managed() {
        DIRTY.store(true, Ordering::Release);
    }
    VERIFY_AT.store(0, Ordering::Release);
    CREDIT_ACTIVE.store(false, Ordering::Release);
    if let Ok(mut c) = CREDIT.lock() {
        *c = None;
    }
}
pub(super) fn due(tick: u64) -> bool {
    let verify = VERIFY_AT.load(Ordering::Acquire);
    DIRTY.load(Ordering::Acquire)
        || (verify != 0 && tick >= verify)
        || (CREDIT_ACTIVE.load(Ordering::Acquire) && tick % 5 == 0)
        || (tick >= 120 && tick % 120 == 0)
}
fn observe_story(base: u64, r: &RvaTable, inv: u64, force: bool) {
    let epoch = LOAD.load(Ordering::Acquire);
    let (cap, balance) = read(base, r, inv);
    let Ok(mut tracked) = STORY.try_lock() else {
        return;
    };
    if cap <= 0 || balance < 0 {
        *tracked = None;
        DIAG_CAP_SAVINGS.store(cap, Ordering::Release);
        status(if cap == -1 {
            "Story · Unlimited"
        } else {
            "Waiting for account"
        });
        return;
    }
    let first_or_limit_changed = tracked.is_none_or(|(e, i, c, _)| (e, i, c) != (epoch, inv, cap));
    let changed = *tracked != Some((epoch, inv, cap, balance));
    *tracked = Some((epoch, inv, cap, balance));
    drop(tracked);
    DIAG_CAP_SAVINGS.store(cap, Ordering::Release);
    DIAG_CASH_SAVINGS.store(balance, Ordering::Release);
    if !changed && !force {
        return;
    }
    // Do not submit an inventory request or use the static chapter table here.
    // The native publisher reads the active character's own account.
    publish_phone_bank_ui(base, r, inv);
    let (after, now) = read(base, r, inv);
    DIAG_CAP_SAVINGS.store(after, Ordering::Release);
    DIAG_CASH_SAVINGS.store(now, Ordering::Release);
    if after <= 0 || now < 0 {
        status("Reading account again");
        return;
    }
    status(if r.fn_publish_phone_bank_balances == 0 {
        format!("Phone unavailable · ${after}")
    } else if after < now {
        "Over limit".to_string()
    } else if after == now {
        format!("Full · ${after}")
    } else {
        format!("Story · ${after}")
    });
    // Compact diagnostics for distinguishing a stale phone view from an
    // unchanged engine cap. No player IDs, account balances or save data.
    if (first_or_limit_changed || force) && !cfg!(test) && crate::proxy_log_enabled() {
        use std::io::Write as _;
        let path = crate::config::resolve_stuff_dir().join("menyoo_proxy.log");
        if let Ok(mut file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
        {
            let _ = writeln!(
                file,
                "[Family] mode=story cap={cap} reread={after} full={} published={}",
                now >= after,
                r.fn_publish_phone_bank_balances != 0
            );
        }
    }
}

pub(super) fn refresh_story(base: u64, r: &RvaTable) {
    if managed() || busy() || r.cash_atm_alt_slot == 0 || r.fn_inv_get_currency_balance == 0 {
        return;
    }
    if let Some(inv) = read_local_ped_inventory_primary(base, r).filter(|&i| i > 0x10000) {
        observe_story(base, r, inv, true);
    }
}

pub(super) fn restore_after_cash_reset(base: u64, r: &RvaTable) {
    if !managed() {
        return;
    }
    // The original blanket reset drains shared backups. Put the independent
    // family floors back on the same simulation tick, before the next transfer.
    let old = STATE.lock().ok().and_then(|v| *v);
    if let Some(p) = old
        && p.epoch == LOAD.load(Ordering::Acquire)
        && Some(p.inv) == read_local_ped_inventory_primary(base, r)
    {
        let held = owned_now(base, r, p.inv).held;
        let mut caps = p.caps;
        for i in 0..5 {
            caps[i] = caps[i].max(held[i]);
        }
        apply(base, r, p.inv, owned_limits(caps, p.mask));
    }
    DIRTY.store(true, Ordering::Release);
}

fn notice(text: impl Into<String>) {
    push_coop_toast("Family Account".into(), text.into());
}
fn notify_phone(base: u64, r: &RvaTable, inv: u64) {
    publish_phone_bank_ui(base, r, inv);
    refresh_cash_balances(base, r);
}
fn read(base: u64, r: &RvaTable, inv: u64) -> (i64, i64) {
    (
        read_account_live_cap_on_inv(base, r, inv, 2),
        query_inv_currency_balance(base, r, inv, r.cash_atm_alt_slot),
    )
}

// Absent tiers are not ours to initialize. This also keeps the catalog intact
// when a locked tier has a newer story value than the built-in defaults.
fn owned_limits(mut caps: Tiers, mask: [bool; 5]) -> Tiers {
    for (cap, present) in caps.iter_mut().zip(mask) {
        if !present {
            *cap = 0;
        }
    }
    caps
}

fn apply(base: u64, r: &RvaTable, inv: u64, caps: Tiers) {
    let scope = Scope::Family(caps);
    let _ = set_cap2_inv_scoped(inv, r.currency_cash_hash, 0, scope);
    if r.inv_catalog_db != 0
        && r.fn_inv_lookup_catalog_item != 0
        && let Some(db) =
            trainer::safe_read::<u64>((base + r.inv_catalog_db) as usize).filter(|&v| v > 0x10000)
    {
        let get: extern "system" fn(u64, u32) -> u64 =
            unsafe { std::mem::transmute((base + r.fn_inv_lookup_catalog_item) as usize) };
        let info = get(db, r.currency_cash_hash);
        let _ = set_cap2_catalog_scoped(info, 0, scope);
    }
    let _ = set_cap3_all_cash_containers(inv, &SAVINGS_CASH_LEAF_SLOTS, 0, scope);
    let _ = set_cap3_catalog_db_cash_containers(base, r, &SAVINGS_CASH_LEAF_SLOTS, 0, scope);
    notify_phone(base, r, inv);
}

// Full tiers are absent from FindSlots. Empty tiers may have no cash item yet.
fn owned_now(base: u64, r: &RvaTable, inv: u64) -> Owned {
    let mut owned = Owned::default();
    let (_, leaves) = cash_slot_targets(base, r, &[inv], &[r.cash_atm_alt_slot], true);
    for h in leaves {
        owned.observe(h, 0);
    }
    for stack in locate_primary_account_cash_stacks(base, r, inv, 2) {
        owned.observe(stack.slot_h, stack.cur_val);
    }
    owned
}

fn inspect(base: u64, r: &RvaTable, inv: u64, tick: u64) {
    let goal = TARGET.load(Ordering::Acquire);
    let epoch = LOAD.load(Ordering::Acquire);
    let force = DIRTY.swap(false, Ordering::AcqRel);
    let verify = VERIFY_AT.swap(0, Ordering::AcqRel);
    let last = STATE.lock().ok().and_then(|v| *v);
    let old = last.filter(|s| s.epoch == epoch && s.inv == inv);
    let (live, balance) = read(base, r, inv);
    if live <= 0 || balance < 0 || live < balance {
        status(if live < 0 {
            "Unlimited retained"
        } else {
            "Reading account"
        });
        if goal == 0 && old.is_some() {
            VERIFY_AT.store(tick.saturating_add(120), Ordering::Release)
        }
        return;
    }
    if !force
        && let Some(mut prior) = old
        && prior.goal == goal
    {
        if verify != 0 {
            // The game can commit a cap change on a later tick.
            notify_phone(base, r, inv);
            let (actual, now) = read(base, r, inv);
            if actual != prior.measured || actual < now {
                let held = owned_now(base, r, inv).held;
                let mut undo = prior.previous;
                for i in 0..5 {
                    undo[i] = undo[i].max(held[i]);
                }
                let stationary = now == prior.before && now <= prior.original_cap;
                if now >= 0
                    && (stationary || now <= held.into_iter().fold(0i64, i64::saturating_add))
                {
                    apply(base, r, inv, owned_limits(undo, prior.mask));
                    prior.caps = undo;
                }
                prior.measured = read(base, r, inv).0;
                if let Ok(mut s) = STATE.lock() {
                    *s = Some(prior);
                }
                status(format!("Mismatch · ${}", prior.measured));
                notice(format!(
                    "Could not verify the requested limit. Current limit ${}.",
                    prior.measured
                ));
                return;
            }
            let message = if r.fn_publish_phone_bank_balances == 0 {
                format!("Phone unavailable · ${actual}")
            } else if goal == 0 {
                format!("Story · ${actual}")
            } else if actual > goal {
                format!("Protected · ${actual}")
            } else {
                format!("Verified · ${actual}")
            };
            status(message.clone());
            notice(message);
            return;
        }
        // A chapter change or a rebuilt inventory can invalidate the last observed capacity.
        if live == prior.measured {
            return;
        }
    }
    let mut owned = owned_now(base, r, inv);
    let actual = read_inv_cash_limits(inv, r.currency_cash_hash, 0).map(|v| v.1);
    let prior =
        old.or_else(|| last.filter(|p| p.inv == inv && p.measured == live && p.mask == owned.has));
    let mut prev = defaults();
    let mut floor = defaults();
    for i in 0..5 {
        let observed = actual.map(|v| v[i]).filter(|&n| n > 0);
        // Reuse an earlier story floor only while we can identify our own
        // override. A changed tier belongs to the game, including after reload.
        let retained = prior.filter(|p| {
            p.goal > 0 && p.mask[i] && observed.map_or(p.measured == live, |n| n == p.caps[i])
        });
        if let Some(p) = retained {
            prev[i] = p.caps[i];
            floor[i] = p.story_floor[i];
        } else {
            floor[i] = floor[i].max(observed.unwrap_or(0)).max(owned.held[i]);
            prev[i] = floor[i];
        }
    }
    owned.story_floor = floor;
    let previous = Some(prev);
    let Some(caps) = plan(goal, live, &owned, previous) else {
        status("Reading tiers");
        if goal == 0 && old.is_some() {
            VERIFY_AT.store(tick.saturating_add(120), Ordering::Release)
        }
        return;
    };
    let mut expected = live;
    for i in 0..5 {
        if owned.has[i] {
            expected = expected.saturating_add(caps[i] - prev[i]);
        }
    }
    // Some valid inventories report the balance but omit their cash stacks.
    // In that case only undo an identified, unchanged override on this
    // character, without dropping below the pre-edit capacity.
    let undo_unchanged = old.is_some_and(|p| {
        p.goal > 0
            && p.mask == owned.has
            && p.caps == prev
            && p.before == balance
            && p.measured == live
            && p.original_cap <= expected
            && p.previous == caps
    });
    if expected < balance
        || (expected < live
            && owned.held.into_iter().fold(0i64, i64::saturating_add) < balance
            && !undo_unchanged)
    {
        if goal == 0 && old.is_some() {
            VERIFY_AT.store(tick.saturating_add(120), Ordering::Release);
        }
        status("Balance protected");
        return;
    }
    // Never modify a balance or create a tier in order to raise a limit.
    if prev == caps {
        notify_phone(base, r, inv);
    } else {
        apply(base, r, inv, owned_limits(caps, owned.has));
    }
    if let Ok(mut state) = STATE.lock() {
        *state = Some(Applied {
            inv,
            goal,
            epoch,
            caps,
            previous: prev,
            measured: expected,
            mask: owned.has,
            before: balance,
            original_cap: live,
            story_floor: floor,
        });
    }
    status("Verifying limit");
    VERIFY_AT.store(tick.saturating_add(30), Ordering::Release);
}

pub(super) fn step(base: u64, r: &RvaTable, tick: u64) {
    if base <= 0x10000
        || r.currency_cash_hash == 0
        || r.cash_atm_alt_slot == 0
        || r.fn_inv_get_currency_balance == 0
        || r.fn_inv_get_max_capacity == 0
        || r.fn_inv_lookup_slot_def == 0
    {
        DIRTY.store(false, Ordering::Release);
        VERIFY_AT.store(0, Ordering::Release);
        status("Account unavailable");
        return;
    }
    let Some(inv) = read_local_ped_inventory_primary(base, r).filter(|&p| p > 0x10000) else {
        if TARGET.load(Ordering::Acquire) == 0 {
            DIAG_CAP_SAVINGS.store(0, Ordering::Release);
            if let Ok(mut tracked) = STORY.lock() {
                *tracked = None;
            }
            VERIFY_AT.store(0, Ordering::Release);
            DIRTY.store(false, Ordering::Release);
            status("Loading character");
            return;
        }
        if DIRTY.swap(false, Ordering::AcqRel) || VERIFY_AT.load(Ordering::Acquire) > 0 {
            VERIFY_AT.store(tick.saturating_add(60), Ordering::Release);
        }
        status("Loading character");
        return;
    };
    if CREDIT_ACTIVE.load(Ordering::Acquire) {
        let Ok(mut pending) = CREDIT.try_lock() else {
            return;
        };
        if let Some(d) = *pending {
            let bal = query_inv_currency_balance(base, r, inv, r.cash_atm_alt_slot);
            let outcome = d.result(inv, bal, tick);
            if outcome == Credit::Waiting {
                return;
            }
            *pending = None;
            CREDIT_ACTIVE.store(false, Ordering::Release);
            drop(pending);
            notify_phone(base, r, inv);
            let message = match outcome {
                Credit::Confirmed => format!("Deposited +${}", d.amount),
                Credit::Partial(v) => format!("Partial deposit +${v}"),
                Credit::Changed => "Account changed".into(),
                _ => "Deposit unconfirmed".into(),
            };
            status(message.clone());
            notice(message);
        }
    }
    let at = VERIFY_AT.load(Ordering::Acquire);
    if TARGET.load(Ordering::Acquire) == 0 {
        let restore =
            STATE.lock().ok().and_then(|v| *v).is_some_and(|p| {
                p.goal > 0 && p.epoch == LOAD.load(Ordering::Acquire) && p.inv == inv
            });
        // Zero on a clean session is a request to read the live limit only.
        // A character transition can temporarily hide the inventory and consume
        // a pending reset. Resume it once the same inventory becomes available.
        if restore && at == 0 {
            inspect(base, r, inv, tick);
            return;
        }
        if !restore && at == 0 {
            let forced = DIRTY.swap(false, Ordering::AcqRel);
            if forced || tick % 120 == 0 {
                observe_story(base, r, inv, forced);
            }
            return;
        }
    }
    if DIRTY.load(Ordering::Acquire)
        || (at != 0 && tick >= at)
        || (at == 0 && tick % 120 == 0 && TARGET.load(Ordering::Acquire) > 0)
    {
        inspect(base, r, inv, tick);
    }
}

pub(super) fn busy() -> bool {
    CREDIT_ACTIVE.load(Ordering::Acquire)
}

// The direct fallback only considers existing stacks. The current inventory
// takes precedence over older trainer settings and pre-story catalog values.
fn deposit_tiers(inv: u64, currency: u32, live: i64) -> Tiers {
    if let Some((_, caps)) = read_inv_cash_limits(inv, currency, 0) {
        return caps;
    }
    STATE
        .lock()
        .ok()
        .and_then(|v| *v)
        .filter(|s| {
            s.inv == inv
                && s.epoch == LOAD.load(Ordering::Acquire)
                && s.measured == live
                && s.goal > 0
                && s.goal == TARGET.load(Ordering::Acquire)
        })
        .map(|s| s.caps)
        .unwrap_or([0; 5])
}

// Only native transactions count as deposits. Never synthesize money by
// changing the first cash stack after a timeout: a late commit would double it.
pub(super) fn deposit(base: u64, r: &RvaTable, amount: i64) {
    if busy() {
        notice("Waiting for the previous deposit to settle.");
        return;
    }
    let Some(inv) = read_local_ped_inventory_primary(base, r).filter(|&v| v > 0x10000) else {
        notice("No active account found.");
        return;
    };
    if DIRTY.load(Ordering::Acquire) || VERIFY_AT.load(Ordering::Acquire) > 0 {
        notice("Wait for limit verification before depositing.");
        return;
    }
    let (live, before) = read(base, r, inv);
    if r.fn_inv_get_currency_balance == 0 || before < 0 || live <= 0 {
        notice("Could not read the limit or balance.");
        return;
    }
    let add = credit_amount(amount, before, live);
    if add == 0 {
        notice("No room for a deposit.");
        return;
    }
    let tick = LAST_HOOK_TICK.load(Ordering::Acquire);
    let mut sent = try_add_cash_to_slot(base, r, &[inv], r.cash_atm_alt_slot, add).is_some();
    if !sent {
        // Some builds cannot enumerate a full low tier. Try owned GUIDs only
        // when the original call returned no valid transaction id.
        let mut stacks = locate_primary_account_cash_stacks(base, r, inv, 2);
        stacks.retain(|s| {
            index(s.slot_h).is_some() && s.cur_val >= 0 && guid_is_nonzero(&s.parent_guid)
        });
        stacks.sort_by_key(|s| index(s.slot_h));
        let caps = deposit_tiers(inv, r.currency_cash_hash, live);
        let tiers: Vec<_> = stacks
            .iter()
            .map(|s| (s.slot_h, s.cur_val, caps[index(s.slot_h).unwrap()]))
            .collect();
        for (i, n) in plan_savings_tier_deposits(add, &tiers) {
            if try_add_cash_direct_guid(base, r, inv, &stacks[i], n).is_some() {
                sent = true
            }
        }
    }
    if !sent {
        status("Deposit rejected");
        notice("The game rejected the deposit request.");
        return;
    }
    if let Ok(mut pending) = CREDIT.lock() {
        *pending = Some(Deposit {
            inv,
            base_balance: before,
            amount: add,
            start: tick,
        });
        CREDIT_ACTIVE.store(true, Ordering::Release);
    }
    status("Checking deposit");
    if add != amount {
        notice(format!("Requested ${add} within the current limit."));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const L: [u32; 5] = SAVINGS_CASH_LEAF_SLOTS;
    #[test]
    fn family_limit_ignores_locked_tiers_and_rejects_out_of_range_requests() {
        assert_eq!(
            owned_limits(defaults(), [true, true, false, false, false]),
            [5_000, 95_000, 0, 0, 0]
        );
        for invalid in [-1, 999, 25_000_001, i64::MAX] {
            assert!(!request_family_total(invalid));
        }
    }

    #[test]
    fn family_total_uses_live_delta_even_at_2500k() {
        let mut owned = Owned::default();
        for leaf in L {
            owned.observe(leaf, 0);
        }
        let max = plan(25_000_000, 2_500_000, &owned, None).unwrap();
        assert_eq!(max, [5_000, 95_000, 400_000, 500_000, 23_500_000]);
        let p = plan(5_000_000, 2_500_000, &owned, None).unwrap();
        assert_eq!(p, [5_000, 95_000, 400_000, 500_000, 3_500_000]);
        assert_eq!(plan(5_000_000, 5_000_000, &owned, Some(p)), Some(p));
        assert_eq!(
            plan(3_000_000, 5_000_000, &owned, Some(p)).unwrap()[4],
            1_500_000
        );
        assert_eq!(plan(0, 5_000_000, &owned, Some(p)).unwrap()[4], 1_000_000);
    }
    #[test]
    fn family_empty_locked_unknown_and_full_tiers() {
        let mut owned = Owned::default();
        owned.observe(0x00001234, 0);
        assert!(plan(3_000_000, 5000, &owned, None).is_none());
        owned.observe(L[0], 5_000);
        owned.observe(L[1], 0);
        assert!(plan(3_000_000, 0, &owned, None).is_none());
        assert!(plan(3_000_000, -1, &owned, None).is_none());
        let p = plan(3_000_000, 100_000, &owned, None).unwrap();
        assert_eq!(p, [5_000, 2_995_000, 400_000, 500_000, 1_000_000]);
        owned.observe(L[1], 2_800_000);
        assert_eq!(
            plan(1_000_000, 3_000_000, &owned, Some(p)).unwrap()[1],
            2_800_000
        );
        assert_eq!(plan(0, 3_000_000, &owned, Some(p)).unwrap()[1], 2_800_000);
    }
    #[test]
    fn family_deposit_must_fit_and_settle_once() {
        assert_eq!(credit_amount(900, 4_999_600, 5_000_000), 400);
        assert_eq!(credit_amount(900, 5_000_000, 5_000_000), 0);
        assert_eq!(credit_amount(900, 0, 0), 0);
        assert_eq!(credit_amount(900, 1, -1), 0);
        assert_eq!(credit_amount(900, -1, 5000), 0);
        let d = Deposit {
            inv: 21,
            base_balance: 1000,
            amount: 500,
            start: 50,
        };
        assert_eq!(d.result(21, 1000, 64), Credit::Waiting);
        assert_eq!(d.result(21, 1300, 69), Credit::Waiting);
        assert_eq!(d.result(21, 1500, 70), Credit::Confirmed);
        assert_eq!(d.result(21, 1300, 141), Credit::Partial(300));
        assert_eq!(d.result(32, 1500, 55), Credit::Changed);
        assert_eq!(d.result(21, 1000, 141), Credit::Unconfirmed);
        assert_eq!(d.result(21, 1900, 55), Credit::Changed);
    }
    #[test]
    fn family_scopes_do_not_apply_cash_to_savings_or_savings_to_cash() {
        let other = Scope::OtherAccounts(&[0xAABB_CCDD]);
        assert_eq!(other.target(L[0], 25_000_000), None);
        assert_eq!(other.target(0xAABB_CCDD, 25_000_000), None);
        assert_eq!(other.target(0xF824_8DC6, 25_000_000), Some(25_000_000));
        let floor = Scope::SavedMinimum([0, 60_000, 0, 0, 0]);
        assert_eq!(floor.target(L[1], 25_000_000), Some(60_000));
        assert_eq!(floor.target(L[0], 25_000_000), None);
        assert_eq!(floor.target(0xF824_8DC6, 25_000_000), None);
        assert_eq!(Scope::Cash(0).target(L[0], 25_000_000), None);
        assert_eq!(
            Scope::Cash(0).target(0xF824_8DC6, 25_000_000),
            Some(25_000_000)
        );
        let t = Scope::Family([5000, 95_000, 0, 0, 0]);
        assert_eq!(t.target(L[1], 0), Some(95_000));
        assert_eq!(t.target(L[2], 0), None);
        assert_eq!(t.target(0xF824_8DC6, 0), None);
    }
}

#[cfg(test)]
#[path = "family_tests.rs"]
mod integration;
