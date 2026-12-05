//! Collision-ready waypoint teleport ported from the local trainer.
//! Native entry points are enabled only for the byte-matched Xbox 1.0.2.1 profile.

use crate::trainer;
use std::time::{Duration, Instant};

fn checked_site(base: u64, site: (u64, &[u8])) -> Option<usize> {
    let address = usize::try_from(base.checked_add(site.0)?).ok()?;
    let mut buffer = [0u8; 32];
    let bytes = buffer.get_mut(..site.1.len())?;
    (trainer::safe_read_bytes(address, bytes) && bytes == site.1).then_some(address)
}

fn manager_position(record: &[u8; 0x30]) -> Option<[f32; 3]> {
    let blip = u64::from_le_bytes(record[8..16].try_into().ok()?);
    if blip == 0 && record[0x2e] == 0 {
        return None;
    }
    let x = f32::from_le_bytes(record[0x14..0x18].try_into().ok()?);
    let y = f32::from_le_bytes(record[0x18..0x1c].try_into().ok()?);
    valid_xy(x, y).then_some([x, y, 0.0])
}

fn valid_xy(x: f32, y: f32) -> bool {
    x.is_finite() && y.is_finite() && x.abs() <= 100_000.0 && y.abs() <= 100_000.0
}

/// Check the supported native profile without invoking any game functions.
pub(crate) fn supports_streaming_teleport(base: u64) -> bool {
    [
        WAYPOINT_MGR_READ,
        HEIGHTMAP_HEIGHT,
        FOCUS_SET_POS,
        COLLISION_REQUEST_AT,
        GROUND_Z,
    ]
    .into_iter()
    .all(|site| checked_site(base, site).is_some())
}

pub(crate) fn supports_player_waypoint(base: u64) -> bool {
    checked_site(base, WAYPOINT_MGR_READ).is_some()
}

/// Read the actual pin manager, not a map cursor or unrelated routed blip.
/// Decode the verified getter's RIP-relative load without calling into the game.
pub(crate) fn read_player_waypoint(base: u64) -> Option<[f32; 3]> {
    let getter = checked_site(base, WAYPOINT_MGR_READ)?;
    let displacement = trainer::safe_read::<i32>(getter + 3)?;
    let global = (getter + 7).checked_add_signed(displacement as isize)?;
    let manager = trainer::safe_read::<usize>(global)?;
    let mut record = [0; 0x30];
    trainer::safe_read_bytes(manager, &mut record).then_some(())?;
    manager_position(&record)
}

#[repr(C, align(16))]
struct AlignedVector([f32; 4]);

pub(crate) enum Poll {
    Waiting,
    Ready([f32; 3]),
    Cancelled,
}

/// Owns temporary streaming focus until landing, cancellation, timeout or unload.
pub(crate) struct PendingTeleport {
    pub(crate) ped: u64,
    pub(crate) entity: u64,
    target: AlignedVector,
    started: Instant,
    focus_address: usize,
    saved_focus: [u8; 0x30],
    request_collision: usize,
    ground_z: usize,
}

impl PendingTeleport {
    /// Called only from the game's main-thread command hook.
    pub(crate) fn begin(base: u64, point: [f32; 3], ped: u64, entity: u64) -> Option<Self> {
        if !valid_xy(point[0], point[1])
            || ped == 0
            || entity == 0
            || !supports_player_waypoint(base)
        {
            return None;
        }
        // Validate every entry point before changing focus or invoking any native.
        let height = checked_site(base, HEIGHTMAP_HEIGHT)?;
        let focus = checked_site(base, FOCUS_SET_POS)?;
        let request_collision = checked_site(base, COLLISION_REQUEST_AT)?;
        let ground_z = checked_site(base, GROUND_Z)?;
        // FOCUS_SET_POS starts with mov dword ptr [rip+disp32], 2.
        let displacement = trainer::safe_read::<i32>(focus + 2)?;
        let focus_address = (focus + 10).checked_add_signed(displacement as isize)?;
        let mut saved_focus = [0; 0x30];
        if !trainer::is_writable_range(focus_address, saved_focus.len())
            || !trainer::safe_read_bytes(focus_address, &mut saved_focus)
        {
            return None;
        }
        // SAFETY: byte-matched native profile; verified scalar Win64 ABI.
        let height: extern "system" fn(f32, f32) -> f32 = unsafe { std::mem::transmute(height) };
        let z = height(point[0], point[1]);
        if !z.is_finite() || !(-1000.0..=10_000.0).contains(&z) {
            return None;
        }
        let pending = Self {
            ped,
            entity,
            target: AlignedVector([point[0], point[1], z + 1.0, 0.0]),
            started: Instant::now(),
            focus_address,
            saved_focus,
            request_collision,
            ground_z,
        };
        // SAFETY: matched profile and 16-byte aligned vectors, as required by vmovaps.
        let set_focus: extern "system" fn(*const AlignedVector, *const AlignedVector) =
            unsafe { std::mem::transmute(focus) };
        set_focus(&pending.target, &AlignedVector([0.0; 4]));
        Some(pending)
    }

    pub(crate) fn matches_pin(&self, point: [f32; 3]) -> bool {
        (point[0] - self.target.0[0]).hypot(point[1] - self.target.0[1]) < 3.0
    }

    pub(crate) fn poll(&self, ped: u64, entity: u64) -> Poll {
        if ped != self.ped
            || entity != self.entity
            || self.started.elapsed() >= Duration::from_secs(15)
        {
            return Poll::Cancelled;
        }
        let mut focus = [0; 0x30];
        if !trainer::safe_read_bytes(self.focus_address, &mut focus)
            || !owns_focus(&focus, &self.target.0)
        {
            return Poll::Cancelled;
        }
        // SAFETY: same validated main-thread natives as the working trainer.
        let request: extern "system" fn(*const AlignedVector) =
            unsafe { std::mem::transmute(self.request_collision) };
        let probe: extern "system" fn(*const AlignedVector, *mut f32, *mut AlignedVector) -> u8 =
            unsafe { std::mem::transmute(self.ground_z) };
        request(&self.target);
        let origin = AlignedVector([
            self.target.0[0],
            self.target.0[1],
            self.target.0[2] + 100.0,
            0.0,
        ]);
        let mut normal = AlignedVector([0.0; 4]);
        let mut ground = 0.0;
        if probe(&origin, &mut ground, &mut normal) != 0
            && ground.is_finite()
            && (-1000.0..=10_000.0).contains(&ground)
        {
            Poll::Ready([self.target.0[0], self.target.0[1], ground + 1.0])
        } else {
            Poll::Waiting
        }
    }
}

fn owns_focus(focus: &[u8; 0x30], target: &[f32; 4]) -> bool {
    u32::from_le_bytes(focus[0..4].try_into().unwrap()) == 2
        && (0..3).all(|i| focus[0x10 + i * 4..0x14 + i * 4] == target[i].to_le_bytes())
}

impl Drop for PendingTeleport {
    fn drop(&mut self) {
        let mut current = [0; 0x30];
        // A mission/camera may have claimed focus in the meantime. Never overwrite it.
        if trainer::safe_read_bytes(self.focus_address, &mut current)
            && owns_focus(&current, &self.target.0)
        {
            let _ = trainer::safe_write_bytes(self.focus_address, &self.saved_focus);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU8, Ordering};

    static PROBE_READY: AtomicU8 = AtomicU8::new(0);
    extern "system" fn request_stub(_: *const AlignedVector) {}
    extern "system" fn probe_stub(
        _: *const AlignedVector,
        ground: *mut f32,
        _: *mut AlignedVector,
    ) -> u8 {
        // SAFETY: the test's poll supplies a valid stack output pointer.
        unsafe {
            *ground = 42.0;
        }
        PROBE_READY.load(Ordering::Relaxed)
    }

    fn test_job(focus: &mut [u8; 0x30]) -> PendingTeleport {
        let target = [100.0, 200.0, 35.0, 0.0];
        focus[..4].copy_from_slice(&2u32.to_le_bytes());
        for i in 0..3 {
            focus[0x10 + i * 4..0x14 + i * 4].copy_from_slice(&f32::to_le_bytes(target[i]));
        }
        PendingTeleport {
            ped: 10,
            entity: 20,
            target: AlignedVector(target),
            started: Instant::now(),
            focus_address: focus.as_mut_ptr() as usize,
            saved_focus: [0x55; 0x30],
            request_collision: request_stub as *const () as usize,
            ground_z: probe_stub as *const () as usize,
        }
    }

    #[test]
    fn waits_for_ground_and_restores_focus_on_completion() {
        let mut focus = [0; 0x30];
        let job = test_job(&mut focus);
        PROBE_READY.store(0, Ordering::Relaxed);
        assert!(matches!(job.poll(10, 20), Poll::Waiting));
        PROBE_READY.store(1, Ordering::Relaxed);
        assert!(matches!(
            job.poll(10, 20),
            Poll::Ready([100.0, 200.0, 43.0])
        ));
        drop(job);
        assert_eq!(focus, [0x55; 0x30]);
    }

    #[test]
    fn cancels_on_timeout_entity_change_and_replaced_focus() {
        let mut focus = [0; 0x30];
        let mut job = test_job(&mut focus);
        assert!(matches!(job.poll(11, 20), Poll::Cancelled));
        assert!(matches!(job.poll(10, 21), Poll::Cancelled));
        assert!(!job.matches_pin([105.0, 200.0, 0.0]));
        job.started = Instant::now() - Duration::from_secs(16);
        assert!(matches!(job.poll(10, 20), Poll::Cancelled));
        focus[0] = 1;
        let newer_focus = focus;
        drop(job);
        assert_eq!(focus, newer_focus);
    }

    #[test]
    fn pin_manager_uses_xy_and_requires_an_active_pin() {
        let mut record = [0; 0x30];
        record[0x14..0x18].copy_from_slice(&1234.0f32.to_le_bytes());
        record[0x18..0x1c].copy_from_slice(&(-987.0f32).to_le_bytes());
        assert!(manager_position(&record).is_none());
        record[8] = 1;
        assert_eq!(manager_position(&record), Some([1234.0, -987.0, 0.0]));
        record[8] = 0;
        record[0x2e] = 1;
        assert!(manager_position(&record).is_some());
        record[0x14..0x18].copy_from_slice(&f32::NAN.to_le_bytes());
        assert!(manager_position(&record).is_none());
    }

    #[test]
    fn focus_is_restored_only_while_still_owned() {
        let target = [100.0, 200.0, 35.0, 0.0];
        let mut focus = [0; 0x30];
        focus[..4].copy_from_slice(&2u32.to_le_bytes());
        for i in 0..3 {
            focus[0x10 + i * 4..0x14 + i * 4].copy_from_slice(&f32::to_le_bytes(target[i]));
        }
        assert!(owns_focus(&focus, &target));
        focus[0] = 1;
        assert!(!owns_focus(&focus, &target));
        focus[0] = 2;
        focus[0x14] ^= 1;
        assert!(!owns_focus(&focus, &target));
    }

    #[test]
    fn native_profile_mismatch_fails_without_calling_game_code() {
        let memory = [0u8; 128];
        let base = memory.as_ptr() as u64;
        assert!(checked_site(base, (8, &[0x48, 0x8b])).is_none());
        assert!(PendingTeleport::begin(base, [1.0, 2.0, 0.0], 1, 1).is_none());
    }
}
const WAYPOINT_MGR_READ: (u64, &[u8]) =
    (14198624, &[0x48, 0x8B, 0x05, 0x01, 0x1B, 0x77, 0x06, 0xC3]);
const HEIGHTMAP_HEIGHT: (u64, &[u8]) = (
    82282512,
    &[
        0x56, 0x57, 0x53, 0x48, 0x81, 0xEC, 0x80, 0x00, 0x00, 0x00, 0xC5, 0x78, 0x29, 0x54, 0x24,
        0x70, 0xC5, 0x78, 0x29, 0x4C, 0x24, 0x60, 0xC5, 0x78,
    ],
);
const FOCUS_SET_POS: (u64, &[u8]) = (
    41287520,
    &[
        0xC7, 0x05, 0xB6, 0x6F, 0x3F, 0x08, 0x02, 0x00, 0x00, 0x00, 0xC5, 0xF8, 0x28, 0x01, 0xC5,
        0xF8, 0x29, 0x05, 0xBA, 0x6F, 0x3F, 0x08, 0xC5, 0xF8,
    ],
);
const COLLISION_REQUEST_AT: (u64, &[u8]) = (
    71744768,
    &[
        0x48, 0x89, 0xCA, 0x48, 0x8D, 0x0D, 0xE6, 0xBB, 0x98, 0x05, 0xE9, 0xD1, 0xFC, 0x7A, 0xFC,
        0xCC,
    ],
);
const GROUND_Z: (u64, &[u8]) = (
    26934912,
    &[
        0x56, 0x57, 0x48, 0x83, 0xEC, 0x38, 0xC5, 0xF8, 0x28, 0x01, 0xC4, 0xE2, 0x79, 0x18, 0x0D,
        0xB9, 0x70, 0x61, 0x04, 0xC4, 0xE2, 0x79, 0x18, 0x15,
    ],
);
