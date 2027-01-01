//! Read the original carry class while All Weapons Drive-By temporarily
//! presents long arms as sidearms. Never modify or drain its backups.
use super::{
    DRIVEBY_WEAPON_FLAGS_BACKUP, DriveByWeaponBackup, RvaTable, is_committed_executable_addr,
};
use std::sync::Mutex;

pub(super) fn resolve_wheel_item_info_fn(
    base: u64,
    rvas: &RvaTable,
) -> Option<extern "system" fn(u32) -> u64> {
    if !rvas.loaded || base <= 0x10000 || rvas.fn_get_item_info != 0x81790 {
        return None;
    }
    let addr = base.checked_add(rvas.fn_get_item_info)? as usize;
    if !is_committed_executable_addr(addr) {
        return None;
    }
    // SAFETY: sample() validates the supported build and item layout before
    // requesting this get_item_info(hash32) -> CItemInfo* entry on the main tick.
    Some(unsafe { std::mem::transmute::<usize, extern "system" fn(u32) -> u64>(addr) })
}

pub(super) fn wheel_carry_type(at: u64, current: u32) -> Option<u32> {
    original_type(&DRIVEBY_WEAPON_FLAGS_BACKUP, at, current)
}

fn original_type(journal: &Mutex<Vec<DriveByWeaponBackup>>, at: u64, current: u32) -> Option<u32> {
    // A busy backup table postpones the catalog refresh. Caching the
    // temporary type here would put a long arm in a sidearm slot.
    let entries = journal.try_lock().ok()?;
    let info = at.checked_sub(0x30)?;
    Some(
        entries
            .iter()
            .find(|entry| entry.wep_info == info)
            .map_or(current, |entry| entry.orig_type_30),
    )
}

#[test]
fn wheel_uses_original_driveby_type_only_for_the_exact_weapon() {
    let journal = Mutex::new(vec![DriveByWeaponBackup {
        item_info: 0,
        orig_item_f74: 0,
        orig_item_f80: 0,
        wep_data: 0,
        orig_data_name_20: 0,
        wep_info: 0x123400,
        orig_group_2c: 0,
        orig_type_30: 3,
        orig_swap_34: 0,
        orig_anim_48: [0; 3],
        orig_bb_334: [0; 4],
        orig_flags_348: [0; 5],
    }]);
    let busy = journal.lock().unwrap();
    assert_eq!(original_type(&journal, 0x123430, 2), None);
    drop(busy);
    assert_eq!(original_type(&journal, 0x123430, 2), Some(3));
    assert_eq!(original_type(&journal, 0x123434, 2), Some(2));
    assert_eq!(journal.lock().unwrap().len(), 1);
}
