//! Optional gameplay camera shortcut. The host sees a held View button normally;
//! taps are consumed until release. No individual hook handles camera state.
use crate::{BRIDGE, config, hook, menu::MenyooState};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

static ENABLED: AtomicBool = AtomicBool::new(false);
static PASS: AtomicBool = AtomicBool::new(false);
static PRESS: Mutex<Press> = Mutex::new(Press::Idle);
const VIEW: u32 = 0x0002;
const MAP_HOLD_MS: u64 = 400;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Perspective {
    Near,
    Normal,
    Far,
    First,
}

impl Perspective {
    fn next(self, indoors: bool) -> Self {
        use Perspective::*;
        match (self, indoors) {
            (First, true) => Normal,
            (_, true) => First,
            (Near, _) => Normal,
            (Normal, _) => Far,
            (Far, _) => First,
            (First, _) => Near,
        }
    }

    pub(crate) fn offset(self) -> Option<(f32, f32)> {
        match self {
            Self::Near => Some((0.72, 0.0)),
            Self::Far => Some((-1.65, 0.36)),
            _ => None,
        }
    }
}

impl MenyooState {
    pub(crate) fn reset_view_cycle(&mut self) {
        if self.cycling_view == Perspective::First && self.native_first_person {
            self.native_first_person = false;
            let _ = hook::enqueue(hook::MainThreadCmd::SetNativeFirstPerson(false));
        }
        self.cycling_view = Perspective::Normal;
    }

    fn advance_view(&mut self, indoors: bool) {
        // Manual modes and vehicle-only automation take precedence.
        if !self.cfg.view_button_cycle || self.first_person_mode || self.first_person_in_vehicle_only {
            return;
        }
        let current = if self.native_first_person {
            Perspective::First
        } else if self.cycling_view == Perspective::First {
            Perspective::Normal
        } else {
            self.cycling_view
        };
        let next = current.next(indoors);
        let fp = next == Perspective::First;
        self.cycling_view = next;
        if self.native_first_person != fp {
            self.native_first_person = fp;
            let _ = hook::enqueue(hook::MainThreadCmd::SetNativeFirstPerson(fp));
        }
        self.sync_hook_loops();
        tracing::info!(?next, indoors, "View camera cycle");
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Press {
    Idle,
    Down(u64),
    PassThrough,
    Cancelled,
}

impl Press {
    fn sample(&mut self, now: u64, held: bool, gameplay: bool) -> bool {
        use Press::*;
        let tap = !held && gameplay
            && matches!(*self, Down(start) if now.saturating_sub(start) < MAP_HOLD_MS);
        *self = match (*self, held, gameplay) {
            (_, false, _) => Idle,
            (PassThrough, _, _) | (Idle, true, false) => PassThrough,
            (_, true, false) | (Cancelled, true, _) => Cancelled,
            (Idle, true, true) => Down(now),
            (Down(start), true, true) if now.saturating_sub(start) >= MAP_HOLD_MS => PassThrough,
            (state, _, _) => state,
        };
        tap
    }
}

pub(crate) fn enabled() -> bool {
    ENABLED.load(Ordering::Acquire)
}

pub(crate) fn configure(on: bool) {
    if ENABLED.swap(on, Ordering::AcqRel) != on {
        cancel();
    }
}

pub(crate) fn cancel() {
    *PRESS.lock().unwrap_or_else(|e| e.into_inner()) = Press::Cancelled;
    PASS.store(false, Ordering::Release);
}

fn available() -> bool {
    config::controller_support_enabled()
        && !BRIDGE.menu_open.load(Ordering::Relaxed)
        && !crate::full_keyboard_capture_active()
        && !crate::is_spooner_or_detached_cam_active()
        && hook::view_cycle_available()
        && (!config::pad_open_combo_enabled() || crate::active_pad_combo_spec().0 & VIEW == 0)
}

pub(crate) fn suppress() -> bool {
    enabled() && !PASS.load(Ordering::Acquire) && available()
}

pub(crate) fn poll(now: u64) {
    if !enabled() {
        return;
    }
    let connected = BRIDGE.pad_connected.load(Ordering::Relaxed);
    let held = connected && BRIDGE.pad_buttons.load(Ordering::Relaxed) & VIEW != 0;
    let gameplay = connected && available();
    let tap = {
        let mut press = PRESS.lock().unwrap_or_else(|e| e.into_inner());
        let tap = press.sample(now, held, gameplay);
        PASS.store(*press == Press::PassThrough, Ordering::Release);
        tap
    };
    if tap {
        let mut rt = crate::runtime().lock().unwrap_or_else(|e| e.into_inner());
        if available() {
            rt.state.advance_view(hook::view_cycle_indoors());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn view_button_tap_hold_and_cancel() {
        let mut press = Press::Idle;
        assert!(!press.sample(0, true, true));
        assert!(!press.sample(240, true, true));
        assert!(press.sample(399, false, true));
        assert!(!press.sample(400, false, true));
        assert!(!press.sample(500, true, true));
        assert!(!press.sample(900, true, true));
        assert_eq!(press, Press::PassThrough);
        assert!(!press.sample(1000, false, true));
        assert!(!press.sample(1100, true, true));
        assert!(!press.sample(1120, true, false));
        assert!(!press.sample(1180, false, true));
        assert!(!press.sample(1200, true, false));
        assert!(!press.sample(1210, false, true));
        assert!(!press.sample(1300, true, true));
        assert!(!press.sample(1310, false, false));
    }

    #[test]
    fn view_button_roundtrip_and_perspectives() {
        use config::MenyooConfig;
        use Perspective::*;
        assert!(!MenyooConfig::default().view_button_cycle);
        let cfg = MenyooConfig::parse_ini("[camera]\nview_button_cycle = true\n");
        assert!(MenyooConfig::parse_ini(&cfg.format_ini()).view_button_cycle);
        let mut mode = Near;
        for expected in [Normal, Far, First, Near] {
            mode = mode.next(false);
            assert_eq!(mode, expected);
        }
        assert_eq!(Normal.next(true), First);
        assert_eq!(First.next(true), Normal);
    }
}
