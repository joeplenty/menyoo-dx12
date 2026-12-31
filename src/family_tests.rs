use super::*;

// All RVAs point into the test executable or the private fixture below.
const BASE: u64 = 0x2_0000;
const CASH: u32 = 0x7C40_7083;
const FAMILY: u32 = 0x54A4_FBDB;
const LEAF: u32 = SAVINGS_CASH_LEAF_SLOTS[4];
const INITIAL: [i64; 4] = [1_000_000, 20_000, 15_000, -1];
const HASHES: [u32; 4] = [LEAF, 0xF824_8DC6, 0x0068_54CF, 0xCE54_8CF5];
const OVERRIDES: usize = 0x500;
const CATALOG: usize = 0x600;
const OWNED: usize = 0x700;
const DB_SLOTS: usize = 0x800;
static INVENTORY: AtomicU64 = AtomicU64::new(0);
static BALANCE: AtomicI64 = AtomicI64::new(0);
static SUBMITTED: AtomicI64 = AtomicI64::new(0);
static PUBLISHED: AtomicU64 = AtomicU64::new(0);

extern "system" fn inventory(id: u32) -> u64 {
    if id == 17 {
        INVENTORY.load(Ordering::SeqCst)
    } else {
        0
    }
}
extern "system" fn catalog(db: u64, hash: u32) -> u64 {
    if hash == CASH { db + 0x40 } else { 0 }
}
extern "system" fn publish(inv: u64) {
    if inv == inventory(17) {
        PUBLISHED.fetch_add(1, Ordering::SeqCst);
    }
}
extern "system" fn lookup(hash: u32) -> u64 {
    if hash == FAMILY { 0x40000 } else { 0 }
}
extern "system" fn balance(inv: u64, hash: u32, slot: u32) -> i64 {
    if inv == inventory(17) && hash == CASH && slot == FAMILY {
        BALANCE.load(Ordering::SeqCst)
    } else {
        -1
    }
}
extern "system" fn capacity(inv: u64, hash: u32, slot: u64) -> i64 {
    if inv != inventory(17) || hash != CASH || slot != lookup(FAMILY) {
        return 0;
    }
    // Independent engine readback. Other tiers contribute $1.5M in this fixture.
    let tier = trainer::safe_read::<i64>(inv as usize + OVERRIDES + 0x18).unwrap_or(0);
    1_500_000 + tier
}
extern "system" fn find(
    inv: u64,
    hash: u32,
    _: i64,
    vec: *mut InlineCashSlotVec,
    slot: u64,
    _: u64,
) -> u8 {
    if inv != inventory(17) || hash != CASH || slot != lookup(FAMILY) {
        return 0;
    }
    // SAFETY: both callers supply an initialized InlineCashSlotVec on their stack.
    let v = unsafe { &mut *vec };
    v.len = 1;
    v.inline[..0x10].fill(0x42);
    // A newly opened savings tier has a parent GUID but no existing cash item.
    v.inline[0x10..0x20].fill(if BALANCE.load(Ordering::SeqCst) == 0 {
        0
    } else {
        0x51
    });
    v.inline[0x20..0x28].copy_from_slice(&5_000_000i64.to_le_bytes());
    v.inline[0x30..0x34].copy_from_slice(&LEAF.to_le_bytes());
    1
}
extern "system" fn ctor(
    req: *mut u8,
    hash: u32,
    qty: i64,
    _: *const [u8; 16],
    leaf: u32,
    _: u8,
    _: u32,
    _: *const [u8; 16],
    _: u64,
    _: u8,
) -> *mut u8 {
    if hash == CASH && leaf == LEAF {
        // SAFETY: try_add_cash_to_slot passes a 0x200-byte request buffer.
        unsafe { req.cast::<i64>().write_unaligned(qty) };
    }
    req
}
extern "system" fn submit(inv: u64, tx: *mut u32, req: *const u8, _: u8) {
    if inv == inventory(17) {
        // SAFETY: the request and transaction id belong to try_add_cash_to_slot.
        unsafe {
            SUBMITTED.fetch_add(req.cast::<i64>().read_unaligned(), Ordering::SeqCst);
            tx.write(42);
        }
    }
}
extern "system" fn dtor(_: *mut u8) {}

fn fixture(buf: &mut [u8]) -> RvaTable {
    let addr = buf.as_mut_ptr() as u64;
    macro_rules! put {
        ($at:expr, $value:expr) => {{
            let bytes = ($value).to_le_bytes();
            buf[$at..$at + bytes.len()].copy_from_slice(&bytes);
        }};
    }
    put!(8, 0xc000_0002u32);
    put!(0x10, addr + 0x900);
    put!(0x178, 1u32);
    put!(0x180, addr + 0x200);
    buf[0x201..0x210].fill(0x80);
    put!(0x210, CASH);
    put!(0x218, addr + OVERRIDES as u64);
    put!(0x220, 4u16);
    put!(0x400, addr + 0x410); // local player
    put!(0x414, 17u32);
    put!(0x420, addr + 0x430); // catalog db
    put!(0x438, addr + 0xA00);
    put!(0x440, 1u16);
    put!(0x4B0, addr + CATALOG as u64);
    put!(0x4B8, 4u16);
    put!(0x960, 1u32);
    put!(0x968, addr + 0xB00);
    put!(0xA18, addr + DB_SLOTS as u64);
    put!(0xA20, 4u16);
    buf[0xB01..0xB10].fill(0x80);
    buf[0xB10..0xB20].fill(0x42);
    put!(0xB20, addr + 0xD00);
    put!(0xD38, addr + 0xE00);
    put!(0xE00, addr + 0xF00);
    put!(0xF18, addr + OWNED as u64);
    put!(0xF20, 4u16);
    for (i, hash) in HASHES.into_iter().enumerate() {
        put!(OVERRIDES + 32 * i + 16, hash);
        put!(OVERRIDES + 32 * i + 24, INITIAL[i]);
        put!(CATALOG + 16 * i + 8, hash);
        put!(CATALOG + 16 * i, INITIAL[i]);
        for start in [OWNED, DB_SLOTS] {
            put!(start + 12 * i, hash);
            put!(start + 12 * i + 8, INITIAL[i] as i32);
        }
    }
    INVENTORY.store(addr, Ordering::SeqCst);
    RvaTable {
        local_player_ped: addr + 0x400 - BASE,
        ped_entity_id: 4,
        inv_catalog_db: addr + 0x420 - BASE,
        currency_cash_hash: CASH,
        cash_atm_alt_slot: FAMILY,
        add_item_reason: 1,
        fn_get_ped_inventory: inventory as *const () as u64 - BASE,
        fn_inv_lookup_catalog_item: catalog as *const () as u64 - BASE,
        fn_publish_phone_bank_balances: publish as *const () as u64 - BASE,
        fn_inv_get_currency_balance: balance as *const () as u64 - BASE,
        fn_inv_get_max_capacity: capacity as *const () as u64 - BASE,
        fn_inv_lookup_slot_def: lookup as *const () as u64 - BASE,
        fn_inv_find_slots_for_item: find as *const () as u64 - BASE,
        fn_inv_add_req_ctor: ctor as *const () as u64 - BASE,
        fn_inv_add_req_dtor: dtor as *const () as u64 - BASE,
        fn_inv_submit_single_req: submit as *const () as u64 - BASE,
        ..Default::default()
    }
}

fn check_layers(buf: &[u8], tier: i64) {
    let mut values = INITIAL;
    values[0] = tier;
    for (i, expected) in values.into_iter().enumerate() {
        for at in [OVERRIDES + 32 * i + 24, CATALOG + 16 * i] {
            assert_eq!(
                i64::from_le_bytes(buf[at..at + 8].try_into().unwrap()),
                expected
            );
        }
        for at in [OWNED + 12 * i + 8, DB_SLOTS + 12 * i + 8] {
            assert_eq!(
                i32::from_le_bytes(buf[at..at + 4].try_into().unwrap()),
                expected as i32
            );
        }
    }
}

struct Undo<F: FnOnce()>(Option<F>);
impl<F: FnOnce()> Drop for Undo<F> {
    fn drop(&mut self) {
        if let Some(f) = self.0.take() {
            f()
        }
    }
}

#[test]
fn family_apply_real_layers_republish_and_confirm_native_deposit() {
    let _lock = crate::TEST_INPUT_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    // The fixture outlives the guards even when an assertion unwinds.
    let mut buf = vec![0u8; 0x1100];
    macro_rules! isolate {
        ($($atom:ident),*) => { $(
            let old = $atom.swap(Default::default(), Ordering::SeqCst);
            let _restore = Undo(Some(move || $atom.store(old, Ordering::SeqCst)));
        )* };
    }
    macro_rules! take {
        ($($m:ident),*) => { $(
            let old = std::mem::take(&mut *$m.lock().unwrap());
            let _restore = Undo(Some(move || *$m.lock().unwrap_or_else(|e|e.into_inner()) = old));
        )* };
    }
    isolate!(
        LOAD,
        INVENTORY,
        BALANCE,
        PUBLISHED,
        SUBMITTED,
        TARGET,
        DIRTY,
        VERIFY_AT,
        CREDIT_ACTIVE,
        HAS_PENDING_HOOK_TOASTS,
        CASH_CAPS_RAISED_COUNT,
        CASH_CAPS_AUTO_UNLOCKED,
        KEEP_CUSTOM_CASH_CAPS_ON_BOOT,
        CASH_EARLY_BOOT_CATALOG_APPLIED,
        DIAG_CAP_POCKET,
        DIAG_CAP_SAFE,
        DIAG_CAP_SAVINGS,
        DIAG_CAP_WALLET,
        DIAG_CASH_SAVINGS,
        DIAG_CASH_LIVE_CAP
    );
    take!(
        CASH_CAPS_I64_BACKUP,
        CASH_CAPS_I32_BACKUP,
        CREDIT,
        STATUS,
        STORY,
        STATE,
        COOP_PENDING_TOASTS
    );
    let r = fixture(&mut buf);
    let inv = inventory(17);
    let empty = owned_now(BASE, &r, inv);
    assert_eq!(empty.has, [false, false, false, false, true]);
    assert_eq!(empty.held, [0; 5]);
    assert_eq!(read(BASE, &r, inv), (2_500_000, 0));
    assert_eq!(PUBLISHED.load(Ordering::SeqCst), 0);
    // Both story inventories in the observed BuckMe log read 1M/1M.
    // Merely seeing a full tier must never start a transaction or unlock a tier.
    extern "system" fn full_cap(_: u64, _: u32, _: u64) -> i64 {
        1_000_000
    }
    let full = RvaTable {
        fn_inv_get_max_capacity: full_cap as *const () as u64 - BASE,
        ..r.clone()
    };
    BALANCE.store(1_000_000, Ordering::SeqCst);
    let before = buf.clone();
    step(BASE, &full, 120);
    assert_eq!(live_account_caps().2, 1_000_000);
    assert!(STATUS.lock().unwrap().contains("Full"));
    deposit(BASE, &full, 100);
    assert_eq!(SUBMITTED.load(Ordering::SeqCst), 0);
    assert_eq!(buf, before);
    assert_eq!(BALANCE.load(Ordering::SeqCst), 1_000_000);
    PUBLISHED.store(0, Ordering::SeqCst);
    BALANCE.store(700, Ordering::SeqCst);
    assert_eq!(read(BASE, &r, inv), (2_500_000, 700));
    // Story updates can exceed the original static catalog and do not require
    // any trainer transaction. A normal cash reset must not undo them.
    let snapshot = buf.clone();
    for (n, limit) in [(1, 1_000_000i64), (2, 1_750_000), (3, 1_750_000)] {
        for at in [OVERRIDES + 24, CATALOG] {
            buf[at..at + 8].copy_from_slice(&limit.to_le_bytes());
        }
        for at in [OWNED + 8, DB_SLOTS + 8] {
            buf[at..at + 4].copy_from_slice(&(limit as i32).to_le_bytes());
        }
        let saved = buf.clone();
        step(BASE, &r, n * 120);
        assert_eq!(
            buf, saved,
            "default mode is a passive observer of the game's data"
        );
        assert_eq!(
            live_account_caps().2,
            1_500_000 + limit,
            "story limit was not observed"
        );
        assert_eq!(
            PUBLISHED.load(Ordering::SeqCst),
            n.min(2),
            "phone only refreshes on change"
        );
    }
    assert_eq!(
        deposit_tiers(0, CASH, 3_250_000),
        [0; 5],
        "no fallback guesses for an unreadable inventory"
    );
    let caps = deposit_tiers(inv, CASH, 3_250_000);
    assert_eq!(
        plan_savings_tier_deposits(500, &[(LEAF, 1_000_000, caps[4])]),
        vec![(0, 500)],
        "fallback deposits should use newly available story capacity"
    );
    assert!(request_family_total(0));
    step(BASE, &r, 361);
    assert_eq!(SUBMITTED.load(Ordering::SeqCst), 0);
    restore_cash_caps_vanilla_safe(BASE, &r);
    check_layers(&buf, 1_750_000);
    assert_eq!(read(BASE, &r, inv), (3_250_000, 700));
    assert_eq!(
        compute_inv_exact_master_cash_budget(inv, CASH, 20_000),
        Some(1_790_000)
    );
    // Simulate the installed profile, including boot-time cash unlock, and
    // an extra catalog tier whose hash the trainer does not know yet.
    let test_leaf = CATALOG + 3 * 16;
    buf[test_leaf..test_leaf + 8].copy_from_slice(&300_000i64.to_le_bytes());
    buf[test_leaf + 8..test_leaf + 12].copy_from_slice(&0xAABB_CCDDu32.to_le_bytes());
    step_early_boot_catalog_cash_caps(BASE, &r);
    assert_eq!(
        i64::from_le_bytes(buf[test_leaf..test_leaf + 8].try_into().unwrap()),
        300_000,
        "unclassified catalog entry was rewritten before the game exposed its slot chain"
    );
    restore_cash_caps_vanilla_safe(BASE, &r);
    buf[test_leaf..test_leaf + 16].copy_from_slice(&snapshot[test_leaf..test_leaf + 16]);
    ensure_cash_caps_set_to_ex(BASE, &r, &[inv], 25_000_000);
    assert_eq!(read(BASE, &r, inv), (3_250_000, 700));
    restore_cash_caps_vanilla_safe(BASE, &r);
    assert_eq!(read(BASE, &r, inv), (3_250_000, 700));
    assert!(request_family_total(5_000_000));
    step(BASE, &r, 380);
    step(BASE, &r, 410);
    assert_eq!(
        read(BASE, &r, inv),
        (5_000_000, 700),
        "manual setting must use the real story tier"
    );
    assert!(request_family_total(0));
    // A temporary missing inventory must not discard a reset request.
    INVENTORY.store(0, Ordering::SeqCst);
    step(BASE, &r, 420);
    INVENTORY.store(inv, Ordering::SeqCst);
    step(BASE, &r, 480);
    step(BASE, &r, 510);
    assert_eq!(
        read(BASE, &r, inv),
        (3_250_000, 700),
        "auto should restore the live story tier"
    );
    assert_eq!(SUBMITTED.load(Ordering::SeqCst), 0);
    restore_cash_caps_vanilla();
    on_load();
    *STATE.lock().unwrap() = None;
    buf.copy_from_slice(&snapshot);
    PUBLISHED.store(0, Ordering::SeqCst);
    let mut limits = defaults();
    limits[4] = 3_500_000;
    for n in 1..=2 {
        apply(BASE, &r, inv, limits);
        check_layers(&buf, 3_500_000);
        assert_eq!(PUBLISHED.load(Ordering::SeqCst), n);
        assert_eq!(read(BASE, &r, inv), (5_000_000, 700));
        assert_eq!(live_account_caps().2, 5_000_000);
    }
    assert_eq!(CASH_CAPS_I64_BACKUP.lock().unwrap().len(), 2);
    assert_eq!(CASH_CAPS_I32_BACKUP.lock().unwrap().len(), 2);
    restore_cash_caps_vanilla();
    check_layers(&buf, 1_000_000);
    // Simulate an engine that ignores the new ceiling. No fabricated confirmation,
    // and no outstanding edits may survive the readback timeout.
    extern "system" fn fixed_capacity(_: u64, _: u32, _: u64) -> i64 {
        2_500_000
    }
    let mut stale = fixture(&mut buf);
    stale.fn_inv_get_max_capacity = fixed_capacity as *const () as u64 - BASE;
    assert!(request_family_total(5_000_000));
    step(BASE, &stale, 40);
    check_layers(&buf, 3_500_000);
    step(BASE, &stale, 70);
    check_layers(&buf, 1_000_000);
    assert!(STATUS.lock().unwrap().contains("Mismatch"));
    assert_eq!(BALANCE.load(Ordering::SeqCst), 700);
    assert!(request_family_total(5_000_000));
    step(BASE, &r, 100);
    check_layers(&buf, 3_500_000);
    assert!(due(130));
    deposit(BASE, &r, 100);
    assert_eq!(SUBMITTED.load(Ordering::SeqCst), 0);
    step(BASE, &r, 130);
    assert_eq!(VERIFY_AT.load(Ordering::Acquire), 0);
    assert_eq!(read(BASE, &r, inv), (5_000_000, 700));
    assert!(request_family_total(25_000_000));
    step(BASE, &r, 150);
    step(BASE, &r, 180);
    assert_eq!(read(BASE, &r, inv), (25_000_000, 700));
    check_layers(&buf, 23_500_000);
    // Reopening the same slot can retain catalog edits in the engine.
    // Force a fresh read and do not apply the 22.5M difference twice.
    on_load();
    step(BASE, &r, 181);
    step(BASE, &r, 211);
    check_layers(&buf, 23_500_000);
    assert!(request_family_total(5_000_000));
    BALANCE.store(0, Ordering::SeqCst);
    step(BASE, &r, 220);
    step(BASE, &r, 250);
    check_layers(&buf, 3_500_000);
    BALANCE.store(4_999_600, Ordering::SeqCst);
    deposit(BASE, &r, 900);
    deposit(BASE, &r, 900);
    assert!(busy());
    assert_eq!(SUBMITTED.load(Ordering::SeqCst), 400);
    let tick = LAST_HOOK_TICK.load(Ordering::Acquire);
    step(BASE, &r, tick.saturating_add(10));
    assert!(busy());
    assert_eq!(BALANCE.load(Ordering::SeqCst), 4_999_600);
    BALANCE.store(5_000_000, Ordering::SeqCst);
    step(BASE, &r, tick.saturating_add(15));
    assert!(!busy());
    assert_eq!(DIAG_CASH_SAVINGS.load(Ordering::SeqCst), 5_000_000);
    deposit(BASE, &r, 1);
    assert_eq!(SUBMITTED.load(Ordering::SeqCst), 400);
    restore_cash_caps_vanilla();
    check_layers(&buf, 1_000_000);
}
