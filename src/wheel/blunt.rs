//! A single, non-replacing weapon request from the VISE UI to the main tick.
//! This route never submits an inventory GUID or borrows a persistent locker.
use super::*;
use std::sync::{Arc, atomic::AtomicU8};

const QUEUED: u8 = 0;
const ISSUING: u8 = 1;
const SENT: u8 = 2;
const STOPPED: u8 = 3;
const REFUSED: u8 = 4;
const SEEN: u8 = 5;

struct Order {
    owner: Owner,
    to: Gun,
    epoch: u64,
    when: Instant,
    state: AtomicU8,
}

// Only the main thread supplies gameplay pointers, and only at dispatch.
// Unknown receipts survive closing a wheel: a late arrival must not duplicate
// a weapon. No polling, waiting, background threads or delayed auto-equip.
static ORDERS: Mutex<Vec<Arc<Order>>> = Mutex::new(Vec::new());

pub(super) struct Ticket(Arc<Order>);
impl Drop for Ticket {
    fn drop(&mut self) {
        let _ = self
            .0
            .state
            .compare_exchange(QUEUED, STOPPED, Ordering::AcqRel, Ordering::Acquire);
    }
}

fn available(orders: &mut Vec<Arc<Order>>) {
    orders.retain(|o| matches!(o.state.load(Ordering::Acquire), QUEUED | ISSUING | SENT));
}

pub(in super::super) fn observe(owner: Owner, rows: &[Gun]) {
    if let Ok(mut orders) = ORDERS.try_lock() {
        for order in orders.iter() {
            if order.owner == owner && rows.iter().any(|g| g.worn && g.hash == order.to.hash) {
                let _ =
                    order
                        .state
                        .compare_exchange(SENT, SEEN, Ordering::AcqRel, Ordering::Acquire);
            }
        }
        available(&mut orders);
    }
}

impl Ticket {
    pub(super) fn new(owner: Owner, to: Gun) -> ResultW<Self> {
        let mapped = if temporary(owner.inv) {
            owner.locker == [0; 2]
        } else {
            legal(owner.inv) && valid_id(owner.locker)
        };
        if !mapped
            || !valid_id(owner.ped)
            || owner.actor == 0
            || !(summon(to) || temporary(owner.inv) && temporary_gun(to) && !to.worn)
        {
            return Err(INVALID);
        }
        let mut orders = ORDERS.try_lock().map_err(|_| "Grant queued")?;
        available(&mut orders);
        if orders
            .iter()
            .any(|order| order.owner == owner && order.to.hash == to.hash)
        {
            return Err("Grant pending · Duplicate blocked");
        }
        if orders.len() >= 128
            || orders
                .iter()
                .any(|o| matches!(o.state.load(Ordering::Acquire), QUEUED | ISSUING))
        {
            return Err("Grant queued");
        }
        let ticket = Arc::new(Order {
            owner,
            to,
            epoch: EPOCH.load(Ordering::Acquire),
            when: Instant::now(),
            state: AtomicU8::new(QUEUED),
        });
        orders.push(Arc::clone(&ticket));
        Ok(Self(ticket))
    }
    pub(super) fn sent(&self) -> ResultW<bool> {
        match self.0.state.load(Ordering::Acquire) {
            SENT | SEEN => Ok(true),
            QUEUED | ISSUING => Ok(false),
            REFUSED => Err("Temporary weapon grant denied"),
            _ => Err("Spawn canceled · State changed"),
        }
    }
    pub(super) fn received(&self) {
        self.0.state.store(SEEN, Ordering::Release);
    }
}

fn dispatch_one(
    frame: Option<Frame>,
    live: bool,
    held: bool,
    submit: impl FnOnce(Owner, u32) -> bool,
) {
    let Some(order) = ORDERS.try_lock().ok().and_then(|mut orders| {
        available(&mut orders);
        orders
            .iter()
            .find(|o| o.state.load(Ordering::Acquire) == QUEUED)
            .cloned()
    }) else {
        return;
    };
    let valid = live
        && !held
        && allowed()
        && engaged()
        && frame.is_some_and(|f| !f.open && f.ped == order.owner.actor)
        && order.epoch == EPOCH.load(Ordering::Acquire)
        && order.when.elapsed() < Duration::from_millis(500);
    if order
        .state
        .compare_exchange(
            QUEUED,
            if valid { ISSUING } else { STOPPED },
            Ordering::AcqRel,
            Ordering::Acquire,
        )
        .is_err()
        || !valid
    {
        return;
    }
    let sent = submit(order.owner, order.to.hash);
    order
        .state
        .store(if sent { SENT } else { REFUSED }, Ordering::Release);
    log(format_args!(
        "temporary submit hash={:08X} class={} sent={sent}",
        order.to.hash, order.to.class
    ));
}

// These are the two existing CPedInventory accessors, not alternate
// inventories. Resolve exactly one matching ID before asking for any item.
fn active_inventory(
    expected: u32,
    attached: Option<u64>,
    primary: impl FnOnce() -> Option<u64>,
    mut identify: impl FnMut(u64) -> u32,
) -> Option<u64> {
    let mut same = |p: &u64| ptr(*p).is_some() && identify(*p) == expected;
    attached
        .filter(&mut same)
        .or_else(|| primary().filter(same))
}

pub(in super::super) fn dispatch(
    base: u64,
    r: &RvaTable,
    frame: Option<Frame>,
    live: bool,
    held: bool,
) {
    dispatch_one(frame, live, held, |o, h| {
        if !r.loaded || r.fn_inv_add_weapon == 0 || read_local_ped(base, r) != Some(o.actor) {
            return false;
        }
        let attached = read_local_ped_inventory_alt(base, r);
        if attached.is_some_and(|(actor, _, _)| actor != o.actor) {
            return false;
        }
        let Some(inv) = active_inventory(
            o.inv,
            attached.map(|(_, _, inv)| inv),
            || read_local_ped_inventory_primary(base, r),
            |p| record_inv_diag(base, r, p),
        ) else {
            log(format_args!(
                "temporary inventory not matched expected={:08X}",
                o.inv
            ));
            return false;
        };
        if read_local_ped(base, r) != Some(o.actor) || !allowed() || !engaged() {
            return false;
        }
        // The main-thread helper compares the ped inventory ID against o.inv,
        // submits exactly one add, and disables the overflow/remove routes.
        add_wheel_weapon(base, r, inv, h, o.inv) != 0
    });
}

#[cfg(test)]
#[test]
fn audit022_blunt_inventory_resolution_is_exact_before_one_submission() {
    let identify = |p| {
        if p == 0x100000 {
            0xC0000006
        } else {
            0xC0000106
        }
    };
    assert_eq!(
        active_inventory(
            0xC0000006,
            Some(0x100000),
            || panic!("unnecessary lookup"),
            identify
        ),
        Some(0x100000)
    );
    for candidate in [None, Some(0), Some(0x110000)] {
        assert_eq!(
            active_inventory(0xC0000006, candidate, || Some(0x100000), identify),
            Some(0x100000)
        );
        assert_eq!(
            active_inventory(0xC0000006, candidate, || Some(0x110000), identify),
            None
        );
    }
}

#[cfg(test)]
pub(in super::super) fn mock_dispatch(frame: Frame, submit: impl FnOnce(Owner, u32) -> bool) {
    dispatch_one(Some(frame), true, false, submit)
}
#[cfg(test)]
pub(in super::super) fn clear_mock_requests() {
    ORDERS.lock().unwrap_or_else(|e| e.into_inner()).clear();
}
