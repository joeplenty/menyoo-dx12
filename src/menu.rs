//! Complete Menyoo DX12 — Universal DirectX 12 Overlay menu tree, submenu stack,
//! rainbow fader, bottom-left feed notifications, and live Host runtime bridge.
//!
//! Menu layout, navigation rules (`MENU_MAXOP = 14`, `MENU_SCROLLOP = 8`,
//! `MENU_BETOP = 6`, `LOOCsub`, auto-skip breaks, wrap-around scrolling), and
//! option taxonomy follow MAFINS's original MenyooSP (GPL-3.0).

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use super::config::{
    FREECAM_CYCLE_KEYS, MenuFont, MenyooConfig, OPEN_KEYS, PRESET_COLOURS, Rgba, THEMES,
    resolve_stuff_dir, vk_name,
};
use super::hook::{self, MainThreadCmd};
use super::postfx::PostFxParams;
use super::previews::{
    PreviewKind, PreviewSpec, slugify, vehicle_category_slug, weapon_category_slug,
    weather_category_slug,
};
use super::sound::{self, MenuSound};
use super::trainer::{
    self, CheatVehicleEntry, MemScanner, OutfitCatalogEntry, PedCatalogEntry, PropCatalogEntry,
    RvaTable, ScanFilter, ScanType, WEAPON_CATEGORIES, WeaponAttachmentEntry, WeaponCatalogEntry,
    WeatherCatalogEntry, WorldTelemetry,
};

/// Original MenyooSP viewport scroll constants (`Menu.h` lines 45-47).
pub const MENU_SCROLLOP: usize = 8;
pub const MENU_BETOP: usize = 6;
pub const MENU_MAXOP: usize = 14;

/// Truncates a long browser row label cleanly with ASCII `...` so it stays inside the menu column.
fn truncate_menu_label(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_string();
    }
    let keep = max_chars.saturating_sub(3);
    let mut out: String = text.chars().take(keep).collect();
    while out.ends_with(' ') {
        out.pop();
    }
    out.push_str("...");
    out
}

/// Detects aquatic animal models (sharks, dolphins, whales, fish, rays, turtles) so
/// `Play As Animals` can enable dry-land survival safeguards automatically.
fn is_aquatic_animal_name(name: &str, model_name: &str) -> bool {
    let lo = format!("{} {}", name.to_ascii_lowercase(), model_name.to_ascii_lowercase());
    [
        "shark", "dolphin", "whale", "fish", "orca", "stingray", "manta", "turtle", "octopus",
        "squid", "jellyfish", "manatee", "crab", "lobster", "barracuda", "marlin", "tarpon",
        "tuna", "eel", "seal", "otter",
    ]
    .iter()
    .any(|kw| lo.contains(kw))
}

/// Global live controls read on hot paths by `ambient.rs`, `host.rs`, `perfmon.rs`,
/// `gameinput.rs`, and `pc_kbm.rs` with zero lock contention.
pub struct LiveBridge {
    /// True while Menyoo is open (tells `gameinput.rs` to suppress menu keys/buttons).
    pub menu_open: AtomicBool,
    /// Active open/close virtual key (`VK_F8` = 0x77 by default).
    pub open_vk: AtomicU32,
    /// Ambient lighting override active.
    pub ambient_override: AtomicBool,
    pub ambient_level_bits: AtomicU32,
    pub ambient_r_bits: AtomicU32,
    pub ambient_g_bits: AtomicU32,
    pub ambient_b_bits: AtomicU32,
    pub ssao_strength_bits: AtomicU32,
    pub ssao_radius_bits: AtomicU32,
    pub ambient_hemi: AtomicBool,
    pub emp_blackout: AtomicBool,

    /// Live PC KB+M & Controller input hooks.
    pub kbm_override: AtomicBool,
    pub mouse_sens_bits: AtomicU32,
    pub mouse_deadzone_bits: AtomicU32,
    pub mouse_invert_y: AtomicBool,
    pub disable_rumble: AtomicBool,
    pub test_rumble_ticks: AtomicU32,
    pub auto_sprint: AtomicBool,
    pub auto_drive: AtomicBool,
    pub rapid_fire: AtomicBool,
    pub rapid_fire_hz: AtomicU32,
    pub toggle_mouse_look_req: AtomicBool,

    /// Live PerfMon visibility override (0 = env default, 1 = force on, 2 = force off).
    pub perfmon_mode: AtomicU32,
    /// Live FPS cap (0 = uncapped, else 30/45/60/90/120).
    pub fps_cap: AtomicU32,
    /// Title PE base address (set from `run.rs`) for live Engine Inspector.
    pub title_image_base: AtomicU64,
    /// Title total presented frame counter.
    pub frame_count: AtomicU64,
    /// Connected gamepad flag & live button bitmask (updated by `gameinput.rs`).
    pub pad_connected: AtomicBool,
    pub pad_buttons: AtomicU32,
    /// Live XInput analog triggers (`0..=255`) & left-stick axes (`f32::to_bits`, `-1.0..=1.0`).
    pub pad_lt_u8: AtomicU32,
    pub pad_rt_u8: AtomicU32,
    pub pad_lx_bits: AtomicU32,
    pub pad_ly_bits: AtomicU32,
    /// Pending frame capture request from Menyoo.
    pub capture_requested: AtomicBool,
    /// Lock-free visibility bit (`0.00 ms` bypass in `host.rs` when false!).
    pub overlay_active: AtomicBool,
    /// Vision Hax preset, strength & color grading for D3D12 HLSL post-FX pass.
    pub vision_preset: AtomicUsize,
    pub vision_strength_bits: AtomicU32,
    pub postfx_exposure_bits: AtomicU32,
    pub postfx_contrast_bits: AtomicU32,
    pub postfx_saturation_bits: AtomicU32,
    /// Live `QueryPerformanceCounter` Game Speed & Bullet Time on Aim hooks.
    pub timescale_engaged: AtomicBool,
    pub timescale_bits: AtomicU32,
    pub bullet_time_on_aim: AtomicBool,
    pub bullet_time_scale_bits: AtomicU32,
    pub aim_held: AtomicBool,
    /// Customizable FreeCam / No-Clip Win32 VK codes (0 = unbound).
    pub fc_fwd_vk: AtomicU32,
    pub fc_back_vk: AtomicU32,
    pub fc_left_vk: AtomicU32,
    pub fc_right_vk: AtomicU32,
    pub fc_up_vk: AtomicU32,
    pub fc_down_vk: AtomicU32,
    pub fc_turbo_vk: AtomicU32,
    pub fc_toggle_vk: AtomicU32,
    /// True while `<Press Key...>` FreeCam rebind capture is active (swallows all keys from game!).
    pub awaiting_rebind: AtomicBool,
    /// True while an in-menu keyboard text prompt (Search / Hash / Coords / Name) is open.
    pub text_prompt_active: AtomicBool,
    /// Mirrors `menyooConfig.ini` `[settings] proxy_log_enabled` lock-free for `dxgi.dll`.
    pub proxy_log_enabled: AtomicBool,
}

impl LiveBridge {
    pub const fn new() -> Self {
        Self {
            menu_open: AtomicBool::new(false),
            open_vk: AtomicU32::new(0x76), // VK_F7
            ambient_override: AtomicBool::new(false),
            ambient_level_bits: AtomicU32::new(0.22f32.to_bits()),
            ambient_r_bits: AtomicU32::new(0.84f32.to_bits()),
            ambient_g_bits: AtomicU32::new(0.90f32.to_bits()),
            ambient_b_bits: AtomicU32::new(1.00f32.to_bits()),
            ssao_strength_bits: AtomicU32::new(1.10f32.to_bits()),
            ssao_radius_bits: AtomicU32::new(0.70f32.to_bits()),
            ambient_hemi: AtomicBool::new(true),
            emp_blackout: AtomicBool::new(false),
            kbm_override: AtomicBool::new(false),
            mouse_sens_bits: AtomicU32::new(1.0f32.to_bits()),
            mouse_deadzone_bits: AtomicU32::new(0.22f32.to_bits()),
            mouse_invert_y: AtomicBool::new(false),
            disable_rumble: AtomicBool::new(false),
            test_rumble_ticks: AtomicU32::new(0),
            auto_sprint: AtomicBool::new(false),
            auto_drive: AtomicBool::new(false),
            rapid_fire: AtomicBool::new(false),
            rapid_fire_hz: AtomicU32::new(12),
            toggle_mouse_look_req: AtomicBool::new(false),
            perfmon_mode: AtomicU32::new(0),
            fps_cap: AtomicU32::new(0),
            title_image_base: AtomicU64::new(0),
            frame_count: AtomicU64::new(0),
            pad_connected: AtomicBool::new(false),
            pad_buttons: AtomicU32::new(0),
            pad_lt_u8: AtomicU32::new(0),
            pad_rt_u8: AtomicU32::new(0),
            pad_lx_bits: AtomicU32::new(0.0f32.to_bits()),
            pad_ly_bits: AtomicU32::new(0.0f32.to_bits()),
            capture_requested: AtomicBool::new(false),
            overlay_active: AtomicBool::new(true),
            vision_preset: AtomicUsize::new(0),
            vision_strength_bits: AtomicU32::new(0.75f32.to_bits()),
            postfx_exposure_bits: AtomicU32::new(0.0f32.to_bits()),
            postfx_contrast_bits: AtomicU32::new(1.0f32.to_bits()),
            postfx_saturation_bits: AtomicU32::new(1.0f32.to_bits()),
            timescale_engaged: AtomicBool::new(false),
            timescale_bits: AtomicU32::new(1.0f32.to_bits()),
            bullet_time_on_aim: AtomicBool::new(false),
            bullet_time_scale_bits: AtomicU32::new(0.35f32.to_bits()),
            aim_held: AtomicBool::new(false),
            fc_fwd_vk: AtomicU32::new(0x57),
            fc_back_vk: AtomicU32::new(0x53),
            fc_left_vk: AtomicU32::new(0x41),
            fc_right_vk: AtomicU32::new(0x44),
            fc_up_vk: AtomicU32::new(0x20),
            fc_down_vk: AtomicU32::new(0x11),
            fc_turbo_vk: AtomicU32::new(0x10),
            fc_toggle_vk: AtomicU32::new(0x00),
            awaiting_rebind: AtomicBool::new(false),
            text_prompt_active: AtomicBool::new(false),
            proxy_log_enabled: AtomicBool::new(true),
        }
    }
}

pub static BRIDGE: LiveBridge = LiveBridge::new();

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SubmenuId {
    MainMenu,
    Players,
    PlayerOptions,
    SurvivalCores,
    CashEditor,
    WardrobeOutfits,
    WardrobePartTransfer,
    WardrobeItemsBrowser,
    PlayerModelChanger,
    PlayAsAnimals,
    PlayerBodyPhysique,
    PlayerAnimations,
    AnimationPlayer,
    PlayerProofs,
    PedSpawner,
    PlayerControls,
    VehicleOptions,
    VehicleTechSystems,
    VehicleSpawner,
    VehicleCustoms,
    VehicleExtras,
    VehicleDoors,
    SavedVehicles,
    TeleportOptions,
    WaypointManager,
    WaypointLandmarks,
    WaypointFavourites,
    TeleportMetro,
    TeleportCustomCoords,
    TeleportFavourites,
    WeaponOptions,
    WeaponAttachments,
    GravityGun,
    VehicleLaunchGun,
    WeatherLighting,
    WeatherTint,
    TimeOptions,
    ObjectSpooner,
    SpoonerDatabase,
    SpoonerSettings,
    SpoonerScenes,
    MiscOptions,
    WaterSeaLevel,
    ZombieApocalypse,
    StudioPresets,
    VisionHax,
    HudOptions,
    EngineTools,
    MemoryScanner,
    RvaInspector,
    Settings,
    SettingsThemes,
    SettingsColours,
    SettingsColourEdit(ColourTarget),
    SettingsFonts,
    SettingsFontEdit(FontTarget),
    SettingsMenuPos,
    SettingsSound,
    SettingsFreeCamBinds,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColourTarget {
    TitleBox,
    Background,
    TitleText,
    OptionText,
    SelectedText,
    OptionBreaks,
    OptionCount,
    SelectionBox,
    Accent,
}

impl ColourTarget {
    pub const fn title(self) -> &'static str {
        match self {
            Self::TitleBox => "Title Box",
            Self::Background => "Background",
            Self::TitleText => "Title Text",
            Self::OptionText => "Option Text",
            Self::SelectedText => "Selected Text",
            Self::OptionBreaks => "Option Breaks",
            Self::OptionCount => "Option Count",
            Self::SelectionBox => "Selection Box",
            Self::Accent => "Sandbox Engine Accent",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FontTarget {
    Title,
    Options,
    Selection,
    Breaks,
}

impl FontTarget {
    pub const fn title(self) -> &'static str {
        match self {
            Self::Title => "Title Font",
            Self::Options => "Options Font",
            Self::Selection => "Selected Font",
            Self::Breaks => "Breaks Font",
        }
    }
}

/// Visual kind rendered on the right side of a menu option row.
#[derive(Clone, Debug)]
pub enum ItemRight {
    None,
    SubmenuArrow,
    /// Menyoo's iconic circular green/red `rankglobe_21x21_colour` ON/OFF dot!
    ToggleGlobe(bool),
    /// Checkmark / blank box (`TICKOL::TICK` / `TICKOL::BOXTICK`).
    Tick(bool),
    /// `< value >` adjustable slider/number or texter.
    Slider { text: String, adjustable: bool },
    /// Static right-aligned status tag.
    Tag(String),
}

/// Kind of in-menu keyboard text input modal (`TextPrompt`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextPromptKind {
    VehicleSearch,
    WeaponSearch,
    PropSearch,
    PedSearch,
    SpawnHash64,
    SpoonerPropHash64,
    CustomCoords,
    FavouriteName,
    SaveCustomTheme,
    SaveCustomVehicle,
    SaveSpoonerScene,
    SaveOutfit,
    CustomPlate,
    ApplyOutfitById,
    OutfitSearch,
    SkinSearch,
    CustomSkinHash,
    WaypointCoords,
    WaypointFavName,
    AnimalSearch,
    WardrobeItemSearch,
    AnimSearch,
    SavePartPreset,
}

#[derive(Clone, Debug)]
pub struct TextPrompt {
    pub kind: TextPromptKind,
    pub title: String,
    pub hint: String,
    pub buffer: String,
}

/// Action identifier executed when the user presses Select / Left / Right.
#[derive(Clone, Copy, Debug)]
pub enum Action {
    None,
    OpenSub(SubmenuId),
    /// Opens one `---Section---` of the current page as a sub-page (see `build_items`).
    OpenSection(u16),
    OpenTextPrompt(TextPromptKind),
    // Player & Input
    ReplenishPlayer,
    TogglePlayerInvincible,
    TogglePlayerInvisible,
    ToggleNoRagdoll,
    ToggleSeatbelt,
    ToggleSuperRun,
    ToggleSuperJump,
    ToggleNeverWanted,
    AdjustWantedLevel,
    ToggleAutoClean,
    ToggleIgnored,
    ToggleFreeCam,
    AdjustNoclipSpeed,
    ToggleBuiltInCheatFlag(usize),
    TogglePlayerProof(u32),
    ToggleInfStamina,
    ForcePlayerSkyfall,
    RandomizeWardrobe,
    AddStoryCash { amount: i64, bank: bool },
    RefreshCashBalances,
    AdjustWardrobeSeed,
    ApplyWardrobeSeed,
    LoadSavedOutfit(usize),
    ScanLivePeds,
    ClearPedSearch,
    SpawnLivePed { idx: usize, bodyguard: bool },
    ToggleBodyguardFollow,
    ClearBodyguards,
    ToggleMouseLookLive,
    AdjustMouseSens,
    AdjustMouseDeadzone,
    ToggleMouseInvertY,
    ToggleAutoSprint,
    ToggleDisableRumble,
    TestRumble,
    // Vehicle
    SpawnVehicle(usize),
    SpawnBuiltInVehicle(usize),
    SpawnLiveVehicle(usize),
    ScanLiveVehicles,
    CycleVehicleCategory,
    ToggleKeepSpawnedVehicles,
    ToggleSpawnInsideVehicle,
    WarpIntoLastVehicle,
    ClearVehicleSearch,
    VehicleRepair,
    FlipVehicleUpright,
    DeleteCurrentVehicle,
    ToggleVehicleEngine,
    VehicleDoorsAll(u8),
    VehicleDoorSingle(u8, i32),
    ToggleVehInvincible,
    ToggleVehAutoRepair,
    ToggleVehRainbow,
    ToggleVehHornBoost,
    ToggleVehFly,
    ToggleVehWeapons,
    AdjustVehPowerMult,
    ToggleAutoDrive,
    AdjustVehCustomR,
    AdjustVehCustomG,
    AdjustVehCustomB,
    ApplyVehPaintPreset(usize),
    AdjustVehSecR,
    AdjustVehSecG,
    AdjustVehSecB,
    ApplyVehSecPreset(usize),
    ToggleVehNeon,
    AdjustVehNeonR,
    AdjustVehNeonG,
    AdjustVehNeonB,
    ApplyVehNeonPreset(usize),
    AdjustVehDirtLevel,
    AdjustVehModKit,
    MaxUpgradeVehicle,
    LoadSavedVehicle(usize),
    // Teleport
    TeleportForward,
    TeleportWaypoint,
    TeleportNearestVehicle,
    TeleportPreset(usize),
    AdjustCoordX,
    AdjustCoordY,
    AdjustCoordZ,
    ApplyCustomCoords,
    GrabLiveCoords,
    SaveFavouriteCoord,
    ApplyFavouriteCoord(usize),
    // Weapon
    GiveTacticalLoadout,
    GiveAllWeapons,
    RemoveAllWeapons,
    RefillAllAmmo,
    ScanLiveWeapons,
    CycleWeaponCategory,
    ClearWeaponSearch,
    GiveLiveWeapon(usize),
    CycleFunGunMode,
    ToggleInfAmmo,
    ToggleNoReload,
    ToggleExplosiveBullets,
    ToggleFireAmmo,
    ToggleExplosiveMelee,
    ToggleOneHitKill,
    AdjustWeaponDamage,
    ToggleRapidFire,
    AdjustRapidFireHz,
    // Weather & Lighting (LIVE!)
    ApplyLightingPreset(usize),
    AdjustAmbientLevel,
    AdjustAmbientR,
    AdjustAmbientG,
    AdjustAmbientB,
    ApplyAmbientTintPreset(usize),
    AdjustSsaoStrength,
    AdjustSsaoRadius,
    ToggleAmbientHemi,
    ToggleEmpBlackout,
    ResetLighting,
    ScanLiveWeathers,
    ApplyLiveWeather(usize),
    AdjustEngineWeatherId,
    ToggleEngineWeatherLock,
    ApplyEngineWeatherNow,
    CycleEngineWeatherLive,
    // Time & Game Speed (LIVE!)
    AdjustTimeHour,
    AdjustTimeMinute,
    ApplyTimePreset(i32, i32),
    CycleDayCycleSpeed,
    TogglePauseClock,
    ToggleSyncClock,
    AdjustGameSpeed,
    ToggleBulletTimeOnAim,
    AdjustBulletTimeScale,
    ResetGameSpeed,
    // Object Spooner
    ToggleSpoonerMode,
    ScanLiveProps,
    ClearPropSearch,
    SpoonerSpawn(usize),
    SpoonerSpawnLiveProp(usize),
    SpoonerTrackLastVehicle,
    SpoonerGrabNearest,
    SpoonerGrabAimed,
    SpoonerSelectProp,
    SpoonerNudgeX,
    SpoonerNudgeY,
    SpoonerNudgeZ,
    SpoonerRotateYaw,
    SpoonerRotatePitch,
    SpoonerRotateRoll,
    SpoonerCloneSelected,
    SpoonerToggleAttach,
    SpoonerToggleFreeze,
    SpoonerToggleGod,
    SpoonerDeleteSelected,
    SpoonerClearAll,
    LoadSpoonerScene(usize),
    ToggleSpoonerDynamic,
    ToggleSpoonerInvincible,
    ToggleSpoonerBox,
    // Misc / World / Vision / HUD / Engine / Memory Scanner (LIVE!)
    ToggleMoonGravity,
    AdjustWorldGravity,
    ResetWorldGravity,
    ClearNearbyVehicles,
    ClearNearbyPeds,
    ClearNearbyProps,
    ClearAreaAll,
    ExplodeNearbyVehicles,
    LaunchNearbyPeds,
    TriggerExplosionAhead,
    SelectVisionPreset(usize),
    AdjustVisionStrength,
    AdjustVisionExposure,
    AdjustVisionContrast,
    AdjustVisionSaturation,
    ResetVisionGrading,
    ToggleDisplayFps,
    ToggleDisplayTelemetry,
    CyclePerfmonWindow,
    ToggleDisplayClock,
    ToggleAnalogueClock,
    ToggleDisplaySpeedo,
    ToggleSpeedoKph,
    ToggleCompass,
    ToggleDisplayXyzh,
    ToggleClock24h,
    ToggleCinematicBars,
    CycleCrosshair,
    ToggleShowNotifications,
    ToggleShowInstructional,
    ToggleShowDescriptionBar,
    // Funny DirectX 12 / Metro Quirks
    QuirkTrailer1Mode,
    QuirkVice1986Mode,
    QuirkToggleGeoFence,
    QuirkToggleDelayBadge,
    QuirkPanicButton,
    QuirkToggleGatorVision,
    QuirkMetroManHeadline,
    QuirkF8MuscleMemory,
    TriggerShaderCapture,
    SaveOverlayScreenshot,
    RebindFreeCam(u8),
    ApplyFreeCamPreset(u8),
    ResetFreeCamBinds,
    ToggleFirstPerson,
    ToggleFpHidePed,
    AdjustFpEyeZ,
    AdjustFpFwdOff,
    AdjustFpFov,
    CycleFpVehMode,
    ResetFirstPersonSettings,
    ToggleDetachedCam,
    TeleportPlayerToPhotoCam,
    ToggleMayhemTraffic,
    LaunchLookedAtVehicle,
    ExplodeLookedAtVehicle,
    StealNearestVehicle,
    HulkGroundSlamNow,
    ToggleHulkSlamLoop,
    ToggleGrapplePull,
    OrbitalStrikeAtCrosshair,
    ToggleFreezeWorldPhoto,
    CycleFpsCap,
    HotReloadAll,
    ToggleMainHook,
    UnlockBuiltinCheats,
    ScanCycleType,
    ScanAdjustTarget,
    ScanFirst,
    ScanRefine(ScanFilter),
    ScanWriteHit(usize),
    ScanClear,
    ToggleDecreasePeds,
    ToggleDecreaseVehs,
    AdjustPedDensity,
    AdjustVehDensity,
    ToggleJumpAround,
    ToggleMeteorShower,
    // Schema v8.0 Survival & Cores, Vehicle Fuel/Lights/Mods & Weapon Maintenance
    ReplenishAllCores,
    CleanPedDamage,
    ClearBountyAndHeat,
    ToggleInfCoresSpecial,
    ToggleNoWitnesses,
    ToggleOneShotNpcs,
    ToggleNeverDrown,
    ToggleBulletproofInVeh,
    TogglePedConfigFlag(u32),
    RefillVehicleFuel,
    ToggleVehInfFuel,
    SuperWashVehicle,
    ToggleVehHeadlights,
    ToggleVehHighBeams,
    ToggleVehAuxLights,
    ToggleVehSiren,
    AdjustVehLightMult,
    AdjustVehLightMode,
    ToggleVehModBit(u32),
    AdjustVehSmokeR,
    AdjustVehSmokeG,
    AdjustVehSmokeB,
    ToggleVehCarJump,
    ToggleVehSuperBrake,
    ToggleVehStickyTires,
    VehicleHopNow,
    VehicleInstantStop,
    ToggleNoWepDegradation,
    CleanActiveWeapon,
    ToggleFastReloadFlag,
    CycleWeaponAmmoType,
    // Schema v9.0 Full Menyoo Remake: Armed Defenders/Attackers, Gang Wars, Vehicle Wheel/Stunts, World Chaos & Spooner DB
    CyclePedSpawnRole,
    CyclePedWeapon,
    TogglePedSpawnInvincible,
    SpawnArmedDefender,
    SpawnArmedAttacker,
    SpawnGangWar3v3,
    ClonePlayerPed(u8),
    CommandDefenders(u8),
    ArmAllBodyguards,
    ClearAttackers,
    TogglePedRiot,
    ForcePlayerRagdoll,
    ClearPlayerTasks,
    ToggleVehInvisible,
    ToggleVehFrozen,
    ToggleVehRainbowNeon,
    ToggleVehAutoFlip,
    ToggleVehBulletproofTires,
    ToggleVehDriftMode,
    AdjustVehGripMult,
    VehicleStunt(u8),
    ForcePushShockwave,
    ToggleBlackHole,
    FreezeNearbyVehicles(bool),
    FreezeNearbyPeds(bool),
    LaunchNearbyVehicles,
    MakeNearbyPedsSurrender,
    SpoonerSelectIndex(usize),
    SpoonerTeleportToSelected,
    SpoonerBringSelected,
    SpoonerTaskSelectedPed(u8),
    SpoonerAdjustAttachX,
    SpoonerAdjustAttachY,
    SpoonerAdjustAttachZ,
    // Schema v10.0 Complete MenyooSP + Sandbox Engine Parity actions
    UseNearestScenario,
    ToggleDrunkMode,
    ToggleSuperSwim,
    SpawnEscortConvoy,
    AutoPilotDriveToWaypoint,
    AutoPilotDriveWander,
    AutoPilotStop,
    AdjustAutoPilotSpeed,
    CycleAutoPilotStyle,
    ToggleVehDriveOnWater,
    AdjustWaterPlaneZ,
    ToggleVehSuperDownforce,
    ToggleVehRampPlow,
    AdjustVehGloss,
    AdjustVehLivery,
    AdjustVehFuelRate,
    ToggleAimbot,
    ToggleWeaponFlashlight,
    ToggleAntiGravTraffic,
    ToggleRainbowTraffic,
    SpoonerCycleAttachTarget,
    SpoonerAdjustAttachPitch,
    SpoonerAdjustAttachRoll,
    SpoonerAdjustAttachYaw,
    SpoonerResetAttachTransform,
    // Schema v11.0 Complete Master Edition actions
    WipeAllCrimeHeat,
    ToggleCctvStealthShield,
    ToggleNoOpenCarryPanic,
    ToggleBreatheFire,
    ToggleGhostRider,
    TogglePlayerForcefield,
    AdjustPlayerScale,
    AdjustPlayerAlpha,
    IgniteSelfOrNearby(bool),
    SkyLaunchParachute,
    ToggleParachuteGlide,
    ToggleScubaDive,
    ToggleEagleEye,
    ToggleHandFlamePtfx,
    MaxAllPlayerStats,
    AdjustWardrobeSlot(u8),
    PlayerEmoteAction(u8),
    RestrainNearestPed,
    ToggleCarryNearestPed,
    SummonPetCompanion,
    ToggleRideNearestPed,
    WarpToNearestTrain,
    ToggleVehNeonChannel(usize),
    ToggleVehExtra(u32),
    AdjustVehGravity,
    AdjustVehMaxSpeed,
    AdjustVehSlamZ,
    ToggleVehSlipstream,
    ToggleVehWheelFirePtfx,
    ToggleVehTowMagnet,
    ToggleVehLockState,
    ToggleVehEnginePower,
    ToggleVehAlarm,
    ToggleVehRadioMute,
    AdjustVehTintParam,
    AdjustVehAlpha,
    VehicleDoorLatch(i32, bool),
    IgniteVehicleEngine,
    CycleExplosionTag,
    ToggleTriggerbot,
    ToggleTranqRounds,
    AdjustWeaponSoot,
    AdjustWeaponDirt,
    AdjustWeaponRust,
    ScanLiveAttachments,
    EquipLiveAttachment(usize),
    RemoveLiveAttachment(usize),
    // Schema v12.0 Live Waypoint Setter/Clearer & Real MetaPed Outfits
    SetWaypointAhead,
    SetWaypointAhead500,
    SetWaypointPreset(usize),
    SetWaypointFavourite(usize),
    ClearWaypoint,
    ToggleAutoTpWaypoint,
    ToggleWaypointHotkey,
    ScanLiveOutfits,
    ApplyLiveOutfit(usize),
    CycleLiveOutfit,
    ClearOutfitSearch,
    CyclePedFilter,
    StripPlayerClothes,
    ApplyPlayerUnderwearPreset,
    RestoreDefaultOutfit,
    StripNearbyNpcsClothes,
    ToggleStripWorldNpcs,
    TeleportNearestPoiBlip,
    // Wave 2: Water & Sea Level, Gravity Gun, Vehicle Launch Gun, Zombie Apocalypse Mode
    AdjustSeaLevelOffset,
    SetSeaLevelPreset(i32),
    CycleWaterSeaState,
    ResetWaterAndSeaLevel,
    ToggleGravityGun,
    AdjustGravityGunDist,
    AdjustGravityGunForce,
    ToggleGravityGunProps,
    ToggleCarLaunchGun,
    AdjustCarLaunchSpeed,
    ToggleCarLaunchRandom,
    ClearLaunchedVehicles,
    ToggleZombieApocalypse,
    SpawnZombieHorde,
    ClearZombieHorde,
    // Wave 3 (Schema v16): Play As Animals, Permanent Skin Override, Cross-Ped Wardrobe Parts, Animation Player
    ClearAnimalSearch,
    BecomeAnimalSkin(usize),
    RandomizePedVariation,
    TeleportToOcean,
    ToggleBirdFlightBoost,
    TogglePermanentSkin,
    LockCurrentSkinPermanently,
    ClearPermanentSkin,
    InspectPedParts(bool),
    CopyAllInspectedParts,
    TogglePartClickMode,
    InteractInspectedPart(usize),
    ApplyClipboardParts(bool),
    ApplySavedPartPreset(usize),
    CycleWardrobeItemSlot,
    ClearWardrobeItemSearch,
    ToggleWardrobeTargetNpc,
    RemoveActiveWardrobeSlot,
    EquipWardrobeCatalogItem(usize),
    CycleAnimCategory,
    ClearAnimSearch,
    ToggleAnimLooped,
    ToggleAnimUpperBody,
    ToggleAnimHoldLast,
    ToggleAnimTargetNpc,
    PlayCatalogAnim(usize),
    StopCatalogAnim(bool),
    SnapVehicleThumbnail,
    // Schema v13: Skin Changer, Body Fat/Muscle, LOD Scale, Disable NPCs/Traffic
    BecomePlayerSkin(usize),
    RestoreOriginalSkin,
    CycleSkinFilter,
    ClearSkinSearch,
    AdjustBodyFat,
    AdjustBodyMuscle,
    AdjustBodyPhysiqueScale,
    ToggleLockPhysique,
    ApplyPhysiqueQuickPreset(u8),
    CycleNativeBodyPreset,
    ApplyNativeBodyPreset,
    ResetBodyPhysique,
    ToggleDisableAllNpcs,
    ToggleDisableAllTraffic,
    AdjustLodScale,
    SetLodScalePreset(u16),
    AdjustWeatherIntensity,
    ToggleNativeNightVision,
    ToggleNativeThermalVision,
    LaunchFireworkShow,
    AdjustCameraFov,
    ResetCameraFov,
    SpoonerCycleAttachBone,
    SpoonerAdjustSelectedAlpha,
    SpoonerAdjustSelectedScale,
    SpoonerToggleSelectedCollision,
    SpoonerDropPortal(u8),
    SpoonerCycleTaskSeq,
    // Settings
    ApplyTheme(usize),
    ApplyCustomTheme(usize),
    AdjustColourR(ColourTarget),
    AdjustColourG(ColourTarget),
    AdjustColourB(ColourTarget),
    AdjustColourA(ColourTarget),
    ApplyPresetColour(ColourTarget, usize),
    ToggleRainbow,
    SetFont(FontTarget, MenuFont),
    AdjustMenuPosX,
    AdjustMenuPosY,
    ResetMenuPos,
    ToggleModernUi,
    ToggleGradients,
    ToggleTitleboxGlobe,
    ToggleThinLine,
    ToggleCentreTitle,
    ToggleCentreOptions,
    ToggleCentreBreaks,
    ToggleMouseSupport,
    ToggleCategoryBanners,
    ToggleSectionFolders,
    ToggleShowPreviews,
    SnapLivePreview,
    ToggleQuickHotkeys,
    CycleOpenKey,
    ToggleSoundEnabled,
    AdjustSoundVolume,
    TestSound(MenuSound),
    ReloadCustomSounds,
    ToggleSyncConfig,
    ToggleProxyLog,
    SaveConfigNow,
    ResetMenuSettings,
}

#[derive(Clone, Debug)]
pub struct MenuItem {
    pub label: String,
    pub is_break: bool,
    pub right: ItemRight,
    pub description: String,
    pub is_live: bool,
    pub preview_colour: Option<Rgba>,
    pub preview_spec: Option<PreviewSpec>,
    pub action: Action,
}

/// The most rows of one category a catalog page lists under a single section header; a longer
/// category is cut into alphabetical parts of at most about this many rows.
const CATALOG_SECTION_ROWS: usize = 28;

/// Section titles for the rows of a catalog list given as `(category, name)` in list order
/// (grouped by category, names in order within it): the category, or for a category of more
/// than `CATALOG_SECTION_ROWS` rows the category with the initials its part runs from and to,
/// e.g. `Cars  A - C`. A part ends where an initial ends; only an initial with more rows than
/// fit one part is itself cut.
fn catalog_section_titles(rows: &[(&str, &str)]) -> Vec<String> {
    let initial = |name: &str| {
        name.chars()
            .find(|c| c.is_alphanumeric())
            .map_or('#', |c| c.to_ascii_uppercase())
    };
    let mut titles: Vec<String> = Vec::with_capacity(rows.len());
    let mut start = 0;
    while start < rows.len() {
        let category = rows[start].0;
        let end = start + rows[start..].iter().take_while(|row| row.0 == category).count();
        if end - start <= CATALOG_SECTION_ROWS {
            titles.extend(std::iter::repeat_n(category.to_owned(), end - start));
            start = end;
            continue;
        }
        let mut parts: Vec<(usize, usize)> = Vec::new();
        let (mut part, mut i) = (start, start);
        while i < end {
            let letter = initial(rows[i].1);
            let run = i + rows[i..end].iter().take_while(|row| initial(row.1) == letter).count();
            if i > part && run - part > CATALOG_SECTION_ROWS {
                parts.push((part, i));
                part = i;
            }
            while run - part > CATALOG_SECTION_ROWS + CATALOG_SECTION_ROWS / 2 {
                parts.push((part, part + CATALOG_SECTION_ROWS));
                part += CATALOG_SECTION_ROWS;
            }
            i = run;
        }
        if part < end {
            parts.push((part, end));
        }
        let mut seen: Vec<String> = Vec::with_capacity(parts.len());
        for (from, to) in parts {
            let (first, last) = (initial(rows[from].1), initial(rows[to - 1].1));
            let mut title = if first == last {
                format!("{category}  {first}")
            } else {
                format!("{category}  {first} - {last}")
            };
            // Two parts may carry the same initials (one long initial cut in two, or a list
            // that starts over, named rows first and unnamed ones after).
            let repeats = seen.iter().filter(|t| **t == title).count();
            seen.push(title.clone());
            if repeats > 0 {
                title = format!("{title} ({})", repeats + 1);
            }
            titles.extend(std::iter::repeat_n(title, to - from));
        }
        start = end;
    }
    titles
}

/// The longest label of a section's entry on its folded page.
const SECTION_ENTRY_CHARS: usize = 30;

/// A break row's text without its `---` dashes: `"---Trigger & Reticle---"` -> `"Trigger & Reticle"`.
fn section_title(label: &str) -> &str {
    label.trim_matches(|c: char| c == '-' || c.is_whitespace())
}

/// Where a page's sections begin: its break rows that carry a title.
fn section_headers(page: &[MenuItem]) -> Vec<usize> {
    page.iter()
        .enumerate()
        .filter(|(_, it)| it.is_break && !section_title(&it.label).is_empty())
        .map(|(i, _)| i)
        .collect()
}

/// A page folds when it has sections to fold into and does not fit on one screen as it is.
fn page_folds(page: &[MenuItem], headers: &[usize]) -> bool {
    headers.len() >= 2 && page.len() > MENU_MAXOP
}

/// The folded form of `page` (see `MenyooState::build_items`): with `open == None` what stands
/// above the first header followed by one entry per section, with `open == Some(k)` the rows of
/// section `k` alone (an ordinal the page does not have counts as `None`). A page that does
/// not fold is returned as it is.
fn fold_sections(page: Vec<MenuItem>, open: Option<u16>) -> Vec<MenuItem> {
    let headers = section_headers(&page);
    if !page_folds(&page, &headers) {
        return page;
    }
    let rows_of = |k: usize| {
        let end = headers.get(k + 1).copied().unwrap_or(page.len());
        headers[k] + 1..end
    };
    if let Some(k) = open.map(usize::from).filter(|&k| k < headers.len()) {
        let mut rows: Vec<MenuItem> = page[rows_of(k)].to_vec();
        while rows.last().is_some_and(|it| it.is_break) {
            rows.pop();
        }
        if rows.is_empty() {
            rows.push(MenuItem::tag("(nothing here yet)", String::new(), "This section has no rows right now", false));
        }
        return rows;
    }
    let mut out: Vec<MenuItem> = page[..headers[0]].to_vec();
    while out.last().is_some_and(|it| it.is_break) {
        out.pop();
    }
    for (k, &h) in headers.iter().enumerate() {
        let rows = &page[rows_of(k)];
        let names: Vec<&str> = rows.iter().filter(|it| !it.is_break).map(|it| it.label.as_str()).collect();
        let shown = names.iter().take(3).copied().collect::<Vec<_>>().join(", ");
        let desc = match names.len() {
            0 => "Empty right now".to_owned(),
            n if n > 3 => format!("{shown} +{} more", n - 3),
            _ => shown,
        };
        // A row is the label and, right after it, the submenu arrow: a long title is cut so
        // both stay on the panel (the sub-page's header shows the title in full).
        let mut entry = MenuItem::submenu(
            &truncate_menu_label(section_title(&page[h].label), SECTION_ENTRY_CHARS),
            SubmenuId::MainMenu,
            &desc,
            rows.iter().any(|it| it.is_live),
        );
        entry.action = Action::OpenSection(k as u16);
        out.push(entry);
    }
    out
}

impl MenuItem {
    fn submenu(label: &str, sub: SubmenuId, desc: &str, is_live: bool) -> Self {
        Self {
            label: label.to_owned(),
            is_break: false,
            right: ItemRight::SubmenuArrow,
            description: desc.to_owned(),
            is_live,
            preview_colour: None,
            preview_spec: None,
            action: Action::OpenSub(sub),
        }
    }

    fn option(label: &str, action: Action, desc: &str, is_live: bool) -> Self {
        Self {
            label: label.to_owned(),
            is_break: false,
            right: ItemRight::None,
            description: desc.to_owned(),
            is_live,
            preview_colour: None,
            preview_spec: None,
            action,
        }
    }

    fn toggle(label: &str, on: bool, action: Action, desc: &str, is_live: bool) -> Self {
        Self {
            label: label.to_owned(),
            is_break: false,
            right: ItemRight::ToggleGlobe(on),
            description: desc.to_owned(),
            is_live,
            preview_colour: None,
            preview_spec: None,
            action,
        }
    }

    fn tick(label: &str, active: bool, action: Action, desc: &str, is_live: bool) -> Self {
        Self {
            label: label.to_owned(),
            is_break: false,
            right: ItemRight::Tick(active),
            description: desc.to_owned(),
            is_live,
            preview_colour: None,
            preview_spec: None,
            action,
        }
    }

    fn slider(label: &str, value: String, action: Action, desc: &str, is_live: bool) -> Self {
        Self {
            label: label.to_owned(),
            is_break: false,
            right: ItemRight::Slider {
                text: value,
                adjustable: true,
            },
            description: desc.to_owned(),
            is_live,
            preview_colour: None,
            preview_spec: None,
            action,
        }
    }

    fn tag(label: &str, tag: String, desc: &str, is_live: bool) -> Self {
        Self {
            label: label.to_owned(),
            is_break: false,
            right: ItemRight::Tag(tag),
            description: desc.to_owned(),
            is_live,
            preview_colour: None,
            preview_spec: None,
            action: Action::None,
        }
    }

    fn sep(label: &str) -> Self {
        Self {
            label: label.to_owned(),
            is_break: true,
            right: ItemRight::None,
            description: String::new(),
            is_live: false,
            preview_colour: None,
            preview_spec: None,
            action: Action::None,
        }
    }

    fn with_preview(mut self, c: Rgba) -> Self {
        self.preview_colour = Some(c);
        self
    }

    fn with_preview_spec(mut self, spec: PreviewSpec) -> Self {
        self.preview_spec = Some(spec);
        self
    }
}

/// Bottom-left Sandbox feed notification toast (`Game::Print::PrintBottomLeft`).
#[derive(Clone, Debug)]
pub struct FeedToast {
    pub sender: String,
    pub subtitle: String,
    pub body: String,
    pub created_at: Instant,
    pub duration: Duration,
}

impl FeedToast {
    pub fn alpha(&self, now: Instant) -> f32 {
        let elapsed = now.saturating_duration_since(self.created_at).as_secs_f32();
        let total = self.duration.as_secs_f32();
        if elapsed >= total {
            return 0.0;
        }
        let fade_in = (0.85 + elapsed / 0.08).min(1.0);
        let fade_out = ((total - elapsed) / 0.45).min(1.0);
        fade_in.min(fade_out).clamp(0.0, 1.0)
    }
}

/// Curated live ambient GI / weather mood presets wired directly into `ambient.rs`!
pub struct LightingPreset {
    pub name: &'static str,
    pub level: f32,
    pub tint: [f32; 3],
    pub ssao_strength: f32,
    pub ssao_radius: f32,
    pub hemi: bool,
    pub desc: &'static str,
}

pub const LIGHTING_PRESETS: &[LightingPreset] = &[
    LightingPreset {
        name: "Cool Cinematic (Run12 Default)",
        level: 0.22,
        tint: [0.84, 0.90, 1.00],
        ssao_strength: 1.10,
        ssao_radius: 0.70,
        hemi: true,
        desc: "Balanced cool sky bounce + depth SSAO",
    },
    LightingPreset {
        name: "Metro City Golden Sunset",
        level: 0.30,
        tint: [1.00, 0.74, 0.56],
        ssao_strength: 1.15,
        ssao_radius: 0.80,
        hemi: true,
        desc: "Warm amber-rose Oceanfront Beach sunset bounce",
    },
    LightingPreset {
        name: "Metro Neon Night",
        level: 0.14,
        tint: [0.64, 0.82, 1.00],
        ssao_strength: 1.35,
        ssao_radius: 0.85,
        hemi: true,
        desc: "Deep electric midnight ambience with crisp shadows",
    },
    LightingPreset {
        name: "Extra Sunny Tropical Noon",
        level: 0.42,
        tint: [1.00, 0.97, 0.90],
        ssao_strength: 0.95,
        ssao_radius: 0.65,
        hemi: true,
        desc: "Bright Metro sun fill with gentle occlusion",
    },
    LightingPreset {
        name: "Hurricane Overcast",
        level: 0.18,
        tint: [0.72, 0.80, 0.88],
        ssao_strength: 1.40,
        ssao_radius: 0.95,
        hemi: true,
        desc: "Moody slate storm diffuse fill",
    },
    LightingPreset {
        name: "Coastal Morning Fog",
        level: 0.36,
        tint: [0.84, 0.94, 0.98],
        ssao_strength: 0.75,
        ssao_radius: 0.60,
        hemi: true,
        desc: "Soft misty cyan-white coastal fill",
    },
    LightingPreset {
        name: "Vice Synthwave Magenta",
        level: 0.24,
        tint: [1.00, 0.54, 0.88],
        ssao_strength: 1.20,
        ssao_radius: 0.75,
        hemi: true,
        desc: "Stylized 80s Vice neon pink-violet ambient bounce",
    },
    LightingPreset {
        name: "Studio Bright (Inspect)",
        level: 0.65,
        tint: [1.00, 1.00, 1.00],
        ssao_strength: 0.45,
        ssao_radius: 0.50,
        hemi: false,
        desc: "High-visibility flat ambient fill for model inspection",
    },
];

pub const VISION_PRESETS: &[(&str, &str)] = &[
    ("None (Stock)", "No GPU Post-FX filter (0.00 ms bypass)"),
    ("Night Vision (NVG)", "LIVE HLSL green phosphor gain + grain + scanlines + binocular vignette"),
    ("FLIR Thermal Vision", "LIVE HLSL Ironbow luminance-to-heat palette + thermal grid"),
    ("Vice 80s Neon", "LIVE HLSL electric cyan shadows & hot Vice pink highlights"),
    ("Metro Golden Hour", "LIVE HLSL warm coastal sunset amber highlights & teal shadows"),
    ("Miami Noir (B&W)", "LIVE HLSL crisp silver-halide high-contrast monochrome + vignette"),
    ("Cyberpunk Magenta", "LIVE HLSL electric violet-magenta mids & cyan speculars"),
    ("EMP Darken", "LIVE HLSL nocturnal blackout atmospheric grade"),
    ("Drunk Warp", "LIVE HLSL sinusoidal wave distortion + RGB chromatic aberration"),
];

pub const CROSSHAIR_STYLES: &[&str] = &["Off", "Classic Dot", "Tactical Cross", "Vice Neon Ring"];
pub const FPS_CAPS: &[(u32, &str)] = &[
    (0, "Uncapped"),
    (30, "30 FPS (Console)"),
    (45, "45 FPS"),
    (60, "60 FPS"),
    (90, "90 FPS"),
    (120, "120 FPS"),
];

pub const FUN_GUN_MODES: &[&str] = &[
    "Off",
    "Teleport Gun (Aim Ray)",
    "Explosive Impact Gun",
    "Delete Gun (Aim Ray)",
    "Vehicle Launcher Gun",
    "Gravity / Magnet Gun",
    "Airstrike Barrage Gun",
    "Slingshot / Launch Gun",
    "Bodyguard Spawner Gun",
    "Attacker Spawner Gun",
    "Flame Stream Gun",
    "Grapple Hook Gun",
    "Freeze Entity Gun",
    "Vehicle Hijack Gun",
    "Soul-Switch Gun",
    "Revive / Heal Gun",
    "Rope / Tow Tether Gun",
    "Paintball Recolor Gun",
];

pub const EXPLOSION_TAGS: &[(i32, &str)] = &[
    (4, "Hi-Octane (4)"),
    (0, "Grenade (0)"),
    (1, "Sticky Bomb (1)"),
    (2, "Molotov (2)"),
    (9, "Dir Flame (9)"),
    (10, "Water Hydrant (10)"),
    (13, "Smoke Grenade (13)"),
    (14, "BZ Gas (14)"),
    (16, "Extinguisher (16)"),
    (20, "Bird Crap (20)"),
    (21, "Firework (21)"),
    (22, "Torpedo (22)"),
    (25, "Dynamite (25)"),
    (32, "Phosphorous (32)"),
    (33, "Lightning Strike (33)"),
    (39, "Tanker Blast (39)"),
];

pub const SPOONER_ATTACH_BONES: &[&str] = &[
    "Root (Center)",
    "Ped Head",
    "Ped Right Hand",
    "Ped Left Hand",
    "Ped Spine / Back",
    "Vehicle Roof",
    "Vehicle Hood",
    "Vehicle Front Bumper",
    "Vehicle Trunk",
];

pub const SPOONER_TASK_SEQS: &[&str] = &[
    "Off",
    "Patrol & Scenario Loop",
    "Guard & Defend Loop",
    "Drive & Cruise Loop",
    "Scenario & HandsUp Loop",
];

pub const VEH_GRAVITY_PRESETS: &[(f32, &str)] = &[
    (0.0, "Zero-G (0.0)"),
    (2.45, "Moon (2.45)"),
    (5.0, "Low (5.0)"),
    (9.8, "Earth (9.8)"),
    (18.0, "Heavy (18.0)"),
    (29.4, "Super-Glue (29.4)"),
];

pub const WARDROBE_SLOT_NAMES: &[&str] = &[
    "Head / Hair Slot",
    "Torso / Jacket Slot",
    "Legs / Pants Slot",
    "Shoes / Footwear Slot",
    "Hat / Mask / Acc Slot",
    "Beard / Grooming Slot",
];

pub const AUTOPILOT_STYLES: &[&str] = &[
    "Normal Cruise",
    "Careful Obey",
    "Rush / Avoid",
    "Ignore Lights",
];

pub const SPOONER_ATTACH_TARGETS: &[&str] = &[
    "Detached (Free)",
    "Player Ped",
    "Current Vehicle",
    "Prev Spooner Ent",
];

pub const PED_SPAWN_ROLES: &[&str] = &[
    "Neutral NPC",
    "Armed Defender",
    "Armed Attacker",
];

pub const PED_CATEGORY_FILTERS: &[&str] = &[
    "All",
    "Named Only",
    "Story / Players",
    "NPCs",
    "Animals",
];

pub const METRO_LOCATIONS: &[(&str, [f32; 3])] = &[
    ("Coastal Harbor Pier", [-2432.8, -5869.0, 4.6]),
    ("Oceanfront Boardwalk", [1420.0, -1840.0, 12.0]),
    ("Downtown Financial Plaza", [620.0, -1120.0, 28.0]),
    ("South Bay Marina", [1640.0, -2450.0, 8.0]),
    ("Metro International Runway", [-480.0, -2950.0, 14.0]),
    ("East Coast Causeway", [1150.0, -680.0, 16.0]),
    ("Northern Bay Overpass", [210.0, 1240.0, 32.0]),
    ("Palm Strip Boulevard", [1520.0, -1420.0, 10.0]),
    ("Harbor Container Terminal", [-920.0, -2640.0, 11.0]),
    ("Westside Industrial Yard", [-1680.0, -1140.0, 18.0]),
    ("Wetlands Airboat Dock", [-2150.0, 420.0, 5.5]),
    ("Cypress Marsh Overlook", [-2840.0, 1180.0, 7.0]),
    ("Central Agricultural Basin", [-850.0, 2450.0, 22.0]),
    ("North Ridge National Park", [420.0, 4120.0, 145.0]),
    ("Alpine Summit Lookout", [780.0, 4680.0, 290.0]),
    ("Pine Valley Airstrip", [-340.0, 3220.0, 48.0]),
    ("Coral Archipelago Bridge", [-1890.0, -4920.0, 14.0]),
    ("Southern Lighthouse Point", [-3120.0, -6410.0, 12.0]),
    ("Lagoon Boat Launch", [-1420.0, -4180.0, 5.0]),
    ("Metro Racing Speedway", [940.0, 1820.0, 26.0]),
    ("Sunset Beach Promenade", [1710.0, -1980.0, 8.5]),
    ("Midtown Neon District", [880.0, -1350.0, 19.0]),
    ("Riverfront Amphitheater", [310.0, -780.0, 15.0]),
    ("Eastside Cargo Docks", [1280.0, -2810.0, 9.0]),
    ("Regional Correctional Facility", [-1480.0, 1960.0, 24.0]),
    ("Coastal Golf and Country Club", [1190.0, -150.0, 18.0]),
    ("High-Altitude Launch (500m)", [1420.0, -1840.0, 500.0]),
    ("Stratosphere Skydive (1200m)", [620.0, -1120.0, 1200.0]),
    ("Island Chain Skydive (800m)", [-2432.8, -5869.0, 800.0]),
    ("Mountain Peak Jump (900m)", [780.0, 4680.0, 900.0]),
    ("Open Ocean Offshore", [2650.0, -2200.0, 15.0]),
    ("Beachside Club Strip", [1585.0, -1690.0, 10.0]),
    ("Downtown Nightclub Plaza", [740.0, -980.0, 22.0]),
    ("Midtown Neon Club Lounge", [920.0, -1420.0, 18.0]),
    ("Harbor District Nightclub", [-1180.0, -2420.0, 12.0]),
];

pub const VEHICLE_CATEGORIES: &[&str] = &[
    "All Vehicles",
    "Built-In Cheats",
    "Cars",
    "Bikes & Cycles",
    "Boats & Watercraft",
    "Helicopters & Blimps",
    "Planes",
    "Trains",
    "Special Vehicles",
];

pub const VEHICLE_CATALOG: &[(&str, &str)] = &[
    ("Cheetah Classic (Vice)", "Sports Classics"),
    ("Infernus Classic", "Sports Classics"),
    ("Banshee GTS", "Super"),
    ("Coquette D10", "Sports"),
    ("Comet Retro Custom", "Sports"),
    ("Buffalo STX", "Muscle"),
    ("Dominator GT", "Muscle"),
    ("Vice Police Interceptor", "Emergency"),
    ("Buzzard Attack Chopper", "Helicopters"),
    ("Seashark Jet Ski", "Boats"),
];

pub const SPOONER_PROPS: &[&str] = &[
    "Stunt Ramp (Large)",
    "Vice Neon Palm Tree",
    "Beach Parasol & Chair",
    "Concrete Road Barrier",
    "Floodlight Rig",
    "Shipping Container (Blue)",
];

#[derive(Clone, Debug)]
pub struct SavedCoord {
    pub name: String,
    pub coords: [f32; 3],
}

/// Complete Menyoo menu runtime state.
pub struct MenyooState {
    pub stuff_dir: PathBuf,
    pub cfg: MenyooConfig,
    pub is_open: bool,
    pub first_open_done: bool,
    pub current_sub: SubmenuId,
    /// Last open submenu (`Menu::LOOCsub` in MenyooSP!).
    pub looc_sub: SubmenuId,
    pub current_op: usize,
    /// The `---Section---` of `current_sub` that is open as a sub-page (its ordinal among the
    /// page's section headers), or `None` on the page itself. Only used while the page folds.
    pub section: Option<u16>,
    pub stack: Vec<(SubmenuId, usize, Option<u16>)>,
    pub using_controller: bool,
    /// Where the mouse pointer was at the last poll (canvas pixels), so a resting pointer does not
    /// keep pulling the selection back to the row under it.
    pub last_mouse: (i32, i32),

    /// Rainbow fader phase (0..360 deg).
    pub rainbow_hue: f32,
    pub last_rainbow_tick: Instant,
    /// Animated header glare sweep phase (seconds).
    pub start_time: Instant,
    /// Bottom-left Sandbox feed notifications (up to 3 stacked).
    pub toasts: Vec<FeedToast>,
    /// Dirty flag for zero-waste GPU texture uploads.
    pub dirty: bool,
    pub last_auto_save: Instant,

    // Live lighting state (synced to `BRIDGE` -> `ambient.rs`)
    pub ambient_level: f32,
    pub ambient_tint: [u8; 3],
    pub ssao_strength: f32,
    pub ssao_radius: f32,
    pub ambient_hemi: bool,
    pub emp_blackout: bool,
    pub active_lighting_preset: Option<usize>,

    // Live PC KB+M & Input state
    pub mouse_sens: f32,
    pub mouse_deadzone: f32,
    pub mouse_invert_y: bool,
    pub auto_sprint: bool,
    pub auto_drive: bool,
    pub disable_rumble: bool,
    pub rapid_fire: bool,
    pub rapid_fire_hz: u32,

    // Classic Menyoo trainer toggles (persisted & bridge-ready for Engine scrNative)
    pub player_invincible: bool,
    pub player_invisible: bool,
    pub player_no_ragdoll: bool,
    pub player_seatbelt: bool,
    pub player_super_run: bool,
    pub player_super_jump: bool,
    pub player_never_wanted: bool,
    pub player_wanted_level: i32,
    pub player_auto_clean: bool,
    pub player_ignored: bool,
    pub player_inf_stamina: bool,
    pub player_inf_cores_special: bool,
    pub player_no_witnesses: bool,
    pub player_one_shot_npcs: bool,
    pub player_never_drown: bool,
    pub player_bulletproof_in_veh: bool,
    pub player_no_melee_ko: bool,
    pub player_keep_props: bool,
    pub player_leave_engine_on: bool,
    pub player_no_auto_holster: bool,
    pub player_stealth_stance: bool,
    pub player_zero_g_ragdoll: bool,
    /// Bitmask of individually toggled `eDamageProofFlags` (0=Bullet, 1=Fire, 2=Collision, 3=Melee, 6=Explosion, 11=Projectile).
    pub player_proofs_mask: u32,
    pub wardrobe_seed: u32,
    pub bodyguard_follow: bool,
    pub ped_spawn_role: u8,
    pub ped_spawn_invincible: bool,
    pub ped_weapon_idx: usize,
    pub ped_riot_mode: bool,
    pub player_drunk_mode: bool,
    pub player_super_swim: bool,
    pub freecam_enabled: bool,
    pub noclip_speed: f32,

    pub veh_invincible: bool,
    pub veh_invisible: bool,
    pub veh_frozen: bool,
    pub veh_auto_repair: bool,
    pub veh_rainbow: bool,
    pub veh_rainbow_neon: bool,
    pub veh_auto_flip: bool,
    pub veh_bulletproof_tires: bool,
    pub veh_drift_mode: bool,
    pub veh_grip_mult: f32,
    pub veh_drive_on_water: bool,
    pub water_plane_z: f32,
    pub veh_super_downforce: bool,
    pub veh_ramp_plow: bool,
    pub autopilot_speed: f32,
    pub autopilot_style: u32,
    pub veh_gloss: f32,
    pub veh_livery: u8,
    pub veh_fuel_rate: f32,
    pub veh_horn_boost: bool,
    pub veh_fly: bool,
    pub veh_weapons: bool,
    pub veh_power_mult: f32,
    pub veh_inf_fuel: bool,
    pub veh_headlights: bool,
    pub veh_high_beams: bool,
    pub veh_aux_lights: bool,
    pub veh_siren: bool,
    pub veh_light_mult: f32,
    pub veh_light_mode: u32,
    pub veh_mod_bits_mask: u64,
    pub veh_smoke_rgb: [u8; 3],
    pub veh_car_jump: bool,
    pub veh_super_brake: bool,
    pub veh_sticky_tires: bool,
    pub veh_custom_rgb: [u8; 3],
    pub veh_sec_rgb: [u8; 3],
    pub veh_neon_enabled: bool,
    pub veh_neon_rgb: [u8; 3],
    pub veh_dirt_level: f32,
    pub veh_mod_kit: u32,
    pub veh_category_idx: usize,
    pub live_vehicles: Vec<CheatVehicleEntry>,
    pub live_vehicles_scanned: bool,
    pub live_vehicles_named: bool,
    pub live_props: Vec<PropCatalogEntry>,
    pub live_props_scanned: bool,
    pub live_peds: Vec<PedCatalogEntry>,
    pub live_peds_scanned: bool,
    pub live_weapons: Vec<WeaponCatalogEntry>,
    pub live_weapons_scanned: bool,
    pub live_weapons_named: bool,
    pub live_weathers: Vec<WeatherCatalogEntry>,
    pub live_weathers_scanned: bool,

    pub wep_category_idx: usize,
    pub fun_gun_mode: usize,
    pub wep_inf_ammo: bool,
    pub wep_no_reload: bool,
    pub wep_explosive: bool,
    pub wep_fire: bool,
    pub wep_explosive_melee: bool,
    pub wep_one_hit: bool,
    pub wep_damage_mult: f32,
    pub wep_no_degradation: bool,
    pub wep_fast_reload: bool,
    pub wep_aimbot: bool,
    pub wep_flashlight: bool,

    pub world_gravity: f32,
    pub moon_gravity: bool,

    pub time_hour: i32,
    pub time_minute: i32,
    pub time_paused: bool,
    pub time_sync_system: bool,
    pub clock_speed_idx: usize,
    pub last_clock_sync: Instant,

    pub custom_coords: [f32; 3],
    pub favourite_coords: Vec<SavedCoord>,

    pub spooner_mode: bool,
    pub spooner_dynamic: bool,
    pub spooner_invincible: bool,
    pub spooner_box: bool,

    pub decrease_peds: bool,
    pub decrease_vehs: bool,
    pub ped_density: f32,
    pub veh_density: f32,
    pub jump_around: bool,
    pub meteor_shower: bool,
    pub black_hole_mode: bool,
    pub anti_grav_traffic: bool,
    pub rainbow_traffic: bool,

    pub perfmon_mode: u32,

    // Live QPC Game Speed & Bullet Time
    pub timescale: f32,
    pub bullet_time_on_aim: bool,
    pub bullet_time_scale: f32,

    // Cleanroom hot-reloadable RVA table, live world telemetry & memory scanner
    pub rvas: RvaTable,
    pub world: WorldTelemetry,
    pub prev_world_xyz: Option<([f32; 3], Instant)>,
    pub scanner: MemScanner,
    pub engine_weather_id: i32,
    pub engine_weather_locked: bool,
    pub last_world_poll: Instant,

    // Search, custom themes, saved vehicles/scenes & in-menu keyboard text prompt
    pub vehicle_search: String,
    pub weapon_search: String,
    pub prop_search: String,
    pub ped_search: String,
    pub custom_themes: Vec<String>,
    pub saved_vehicles: Vec<String>,
    pub spooner_scenes: Vec<String>,
    pub saved_outfits: Vec<String>,
    pub text_prompt: Option<TextPrompt>,

    // Funny DirectX 12 / Metro Quirks state
    pub geofence_alert_mode: bool,
    pub metro_headline_idx: usize,

    // Schema v11.0 Complete Master Edition state
    pub player_cctv_shield: bool,
    pub player_no_open_carry_panic: bool,
    pub player_breathe_fire: bool,
    pub player_ghost_rider: bool,
    pub player_forcefield: bool,
    pub player_scale: f32,
    pub player_alpha: u8,
    pub player_parachute_glide: bool,
    pub player_scuba_dive: bool,
    pub player_eagle_eye: bool,
    pub player_hand_flame_ptfx: bool,
    pub wardrobe_slots: [u32; 6],
    pub veh_neon_channels: [bool; 4],
    pub veh_extras_mask: u32,
    pub veh_gravity_idx: usize,
    pub veh_max_speed: f32,
    pub veh_slam_z: f32,
    pub veh_slipstream: bool,
    pub veh_wheel_fire_ptfx: bool,
    pub veh_locked: bool,
    pub veh_engine_on: bool,
    pub veh_alarm_on: bool,
    pub veh_radio_muted: bool,
    pub veh_tint_param: f32,
    pub veh_alpha: u8,
    pub veh_plate_text: String,
    pub explosion_tag_idx: usize,
    pub wep_triggerbot: bool,
    pub wep_tranq_rounds: bool,
    pub wep_soot: f32,
    pub wep_dirt: f32,
    pub wep_rust: f32,
    pub live_attachments: Vec<WeaponAttachmentEntry>,
    pub live_attachments_scanned: bool,
    pub last_equipped_att_hash: u32,
    pub live_outfits: Vec<OutfitCatalogEntry>,
    pub live_outfits_scanned: bool,
    pub active_outfit_idx: usize,
    pub weather_intensity: f32,
    pub native_nightvision: bool,
    pub native_thermalvision: bool,
    pub cam_fov_deg: f32,
    pub spooner_sel_alpha: u8,
    pub spooner_sel_scale: f32,
    pub spooner_sel_collision: bool,
    pub spooner_task_seq_idx: usize,
    /// When `Some(slot)` (`0..=7`), the input thread captures the next pressed key to rebind FreeCam!
    pub pending_rebind: Option<u8>,
    pub first_person_mode: bool,
    pub fp_eye_z: f32,
    pub fp_fwd_off: f32,
    pub fp_fov_deg: f32,
    pub fp_hide_ped: bool,
    pub fp_veh_mode: u32,
    pub detached_cam_mode: bool,
    pub mayhem_traffic: bool,
    pub hulk_slam_loop: bool,
    pub grapple_pull_mode: bool,
    pub freeze_world_photo: bool,
    // Schema v13 community features: Skin Changer, Body Fat/Muscle, LOD Scale, Disable NPCs/Traffic
    pub disable_all_npcs: bool,
    pub disable_all_traffic: bool,
    pub lod_scale: f32,
    pub body_fat: f32,
    pub body_muscle: f32,
    pub body_physique_scale: f32,
    pub lock_body_physique: bool,
    pub body_preset_idx: usize,
    pub skin_filter_idx: usize,
    pub skin_search: String,
    pub active_skin_label: String,
    pub seen_skin_swap_seq: u64,
    // Waypoint Manager & quick hotkeys
    pub auto_tp_waypoint: bool,
    pub waypoint_hotkey_f6: bool,
    pub seen_auto_wp_count: u64,
    // Wardrobe / World NPC continuous clothing strip
    pub strip_world_npcs: bool,
    // Wave 2: Water & Sea Level, Gravity Gun, Vehicle Launch Gun, Zombie Apocalypse Mode
    pub sea_level_offset: f32,
    pub water_sea_state_idx: usize,
    pub gravity_gun_mode: bool,
    pub gravity_gun_dist: f32,
    pub gravity_gun_force: f32,
    pub gravity_gun_include_props: bool,
    pub car_launch_gun_mode: bool,
    pub car_launch_speed: f32,
    pub car_launch_random: bool,
    pub zombie_apocalypse_mode: bool,
    // Wave 3: Play As Animals, Permanent Skin Override, Cross-Ped Wardrobe Parts, Animation Player
    pub animal_search: String,
    pub filtered_animal_indices: Vec<usize>,
    pub bird_flight_boost: bool,
    pub permanent_skin_enabled: bool,
    pub permanent_skin_hash64: u64,
    pub part_clipboard: Vec<trainer::SavedMetaPedPart>,
    pub part_clipboard_mp_type: u8,
    pub part_click_remove_mode: bool,
    pub saved_part_presets: Vec<trainer::SavedWardrobePartPreset>,
    pub wardrobe_items_catalog: Vec<crate::names::WardrobeItemEntry>,
    pub wardrobe_item_slot_idx: usize,
    pub wardrobe_item_search: String,
    pub wardrobe_target_npc: bool,
    pub filtered_wardrobe_item_indices: Vec<usize>,
    pub anim_catalog: Vec<crate::names::AnimCatalogEntry>,
    pub anim_categories: Vec<String>,
    pub anim_category_idx: usize,
    pub anim_search: String,
    pub anim_looped: bool,
    pub anim_upper_body: bool,
    pub anim_hold_last: bool,
    pub anim_target_npc: bool,
    pub filtered_anim_indices: Vec<usize>,
    // Cached search & category filter indices (rebuilt only on catalog scan or search/filter change!)
    pub outfit_search: String,
    pub ped_filter_idx: usize,
    pub filtered_skin_indices: Vec<usize>,
    pub filtered_ped_indices: Vec<usize>,
    pub filtered_veh_indices: Vec<usize>,
    pub filtered_wep_indices: Vec<usize>,
    pub filtered_outfit_indices: Vec<usize>,
}

impl MenyooState {
    pub fn new() -> Self {
        let stuff_dir = resolve_stuff_dir();
        let cfg = MenyooConfig::load(&stuff_dir);
        let rvas = RvaTable::load(&stuff_dir);
        let favourite_coords = trainer::load_favourites(&stuff_dir);
        let custom_themes = trainer::list_custom_themes(&stuff_dir);
        let saved_vehicles = trainer::list_saved_vehicles(&stuff_dir);
        let spooner_scenes = trainer::list_spooner_scenes(&stuff_dir);
        let saved_outfits = trainer::list_saved_outfits(&stuff_dir);
        sound::set_enabled(cfg.sound_enabled);
        sound::set_volume(cfg.sound_volume);
        sound::load_custom_bank(&stuff_dir.join("Sounds"));

        // Seed lighting sliders from launch env vars so Menyoo starts matching Run12!
        let ambient_level = std::env::var("MENYOO_DX12_AMBIENT")
            .ok()
            .and_then(|v| v.trim().parse::<f32>().ok())
            .filter(|v| v.is_finite() && *v >= 0.0)
            .unwrap_or(0.22);
        let ambient_tint = parse_env_tint().unwrap_or([214, 230, 255]);
        let (ssao_strength, ssao_radius) = parse_env_shade().unwrap_or((1.10, 0.70));
        let ambient_hemi =
            std::env::var_os("MENYOO_DX12_AMBIENT_HEMI").is_none_or(|v| v != "0");

        let mouse_sens = std::env::var("MENYOO_DX12_MOUSE_SENS")
            .ok()
            .and_then(|v| v.trim().parse::<f32>().ok())
            .filter(|v| v.is_finite() && *v > 0.0)
            .unwrap_or(1.0);
        let mouse_deadzone = std::env::var("MENYOO_DX12_MOUSE_DEADZONE")
            .ok()
            .and_then(|v| v.trim().parse::<f32>().ok())
            .filter(|v| v.is_finite())
            .unwrap_or(0.22)
            .clamp(0.0, 0.5);
        let mouse_invert_y =
            std::env::var_os("MENYOO_DX12_MOUSE_INVERT_Y").is_some_and(|v| v == "1");

        let disable_all_npcs = cfg.disable_all_npcs;
        let disable_all_traffic = cfg.disable_all_traffic;
        let ped_density = if disable_all_npcs {
            0.0
        } else {
            cfg.ped_density.clamp(0.0, 3.0)
        };
        let veh_density = if disable_all_traffic {
            0.0
        } else {
            cfg.veh_density.clamp(0.0, 3.0)
        };
        let decrease_peds = disable_all_npcs || ped_density < 0.5;
        let decrease_vehs = disable_all_traffic || veh_density < 0.5;
        let gravity_gun_dist = cfg.gravity_gun_dist.clamp(4.0, 25.0);
        let gravity_gun_force = cfg.gravity_gun_force.clamp(25.0, 150.0);
        let gravity_gun_include_props = cfg.gravity_gun_include_props;
        let car_launch_speed = cfg.car_launch_speed.clamp(40.0, 150.0);
        let car_launch_random = cfg.car_launch_random;
        let permanent_skin_enabled = cfg.permanent_skin_enabled;
        let permanent_skin_hash64 = cfg.permanent_skin_hash64;
        let saved_part_presets = trainer::load_saved_part_presets(&stuff_dir);
        let wardrobe_items_catalog = crate::names::wardrobe_items();
        let anim_catalog = crate::names::animations();
        let mut anim_categories = vec!["All".to_string()];
        for a in &anim_catalog {
            if !a.category.is_empty() && !anim_categories.iter().any(|c| c == &a.category) {
                anim_categories.push(a.category.clone());
            }
        }

        let mut state = Self {
            stuff_dir,
            cfg,
            is_open: false,
            first_open_done: false,
            current_sub: SubmenuId::MainMenu,
            looc_sub: SubmenuId::MainMenu,
            current_op: 0,
            section: None,
            last_mouse: (i32::MIN, i32::MIN),
            stack: Vec::new(),
            using_controller: false,
            rainbow_hue: 180.0,
            last_rainbow_tick: Instant::now(),
            start_time: Instant::now(),
            toasts: Vec::new(),
            dirty: true,
            last_auto_save: Instant::now(),
            ambient_level,
            ambient_tint,
            ssao_strength,
            ssao_radius,
            ambient_hemi,
            emp_blackout: false,
            active_lighting_preset: Some(0),
            mouse_sens,
            mouse_deadzone,
            mouse_invert_y,
            auto_sprint: false,
            auto_drive: false,
            disable_rumble: false,
            rapid_fire: false,
            rapid_fire_hz: 12,
            player_invincible: false,
            player_invisible: false,
            player_no_ragdoll: false,
            player_seatbelt: false,
            player_super_run: false,
            player_super_jump: false,
            player_never_wanted: false,
            player_wanted_level: 0,
            player_auto_clean: false,
            player_ignored: false,
            player_inf_stamina: false,
            player_inf_cores_special: false,
            player_no_witnesses: false,
            player_one_shot_npcs: false,
            player_never_drown: false,
            player_bulletproof_in_veh: false,
            player_no_melee_ko: false,
            player_keep_props: false,
            player_leave_engine_on: false,
            player_no_auto_holster: false,
            player_stealth_stance: false,
            player_zero_g_ragdoll: false,
            player_proofs_mask: 0,
            wardrobe_seed: 0,
            bodyguard_follow: true,
            ped_spawn_role: 1,
            ped_spawn_invincible: true,
            ped_weapon_idx: 0,
            ped_riot_mode: false,
            player_drunk_mode: false,
            player_super_swim: false,
            freecam_enabled: false,
            noclip_speed: 1.0,
            veh_invincible: false,
            veh_invisible: false,
            veh_frozen: false,
            veh_auto_repair: false,
            veh_rainbow: false,
            veh_rainbow_neon: false,
            veh_auto_flip: false,
            veh_bulletproof_tires: false,
            veh_drift_mode: false,
            veh_grip_mult: 1.0,
            veh_drive_on_water: false,
            water_plane_z: 0.45,
            veh_super_downforce: false,
            veh_ramp_plow: false,
            autopilot_speed: 28.0,
            autopilot_style: 0,
            veh_gloss: 0.5,
            veh_livery: 0,
            veh_fuel_rate: 1.0,
            veh_horn_boost: false,
            veh_fly: false,
            veh_weapons: false,
            veh_power_mult: 1.0,
            veh_inf_fuel: false,
            veh_headlights: false,
            veh_high_beams: false,
            veh_aux_lights: false,
            veh_siren: false,
            veh_light_mult: 1.0,
            veh_light_mode: 0,
            veh_mod_bits_mask: 0,
            veh_smoke_rgb: [0, 255, 220],
            veh_car_jump: false,
            veh_super_brake: false,
            veh_sticky_tires: false,
            veh_custom_rgb: [0, 210, 255],
            veh_sec_rgb: [255, 68, 168],
            veh_neon_enabled: false,
            veh_neon_rgb: [0, 255, 220],
            veh_dirt_level: 0.0,
            veh_mod_kit: 0,
            veh_category_idx: 0,
            live_vehicles: Vec::new(),
            live_vehicles_scanned: false,
            live_vehicles_named: false,
            live_props: Vec::new(),
            live_props_scanned: false,
            live_peds: Vec::new(),
            live_peds_scanned: false,
            live_weapons: Vec::new(),
            live_weapons_scanned: false,
            live_weapons_named: false,
            live_weathers: Vec::new(),
            live_weathers_scanned: false,
            wep_category_idx: 0,
            fun_gun_mode: 0,
            wep_inf_ammo: false,
            wep_no_reload: false,
            wep_explosive: false,
            wep_fire: false,
            wep_explosive_melee: false,
            wep_one_hit: false,
            wep_damage_mult: 1.0,
            wep_no_degradation: false,
            wep_fast_reload: false,
            wep_aimbot: false,
            wep_flashlight: false,
            world_gravity: 1.0,
            moon_gravity: false,
            time_hour: 16,
            time_minute: 20,
            time_paused: false,
            time_sync_system: false,
            clock_speed_idx: 0,
            last_clock_sync: Instant::now() - Duration::from_secs(10),
            custom_coords: [-2353.66, -5527.43, 6.40],
            favourite_coords,
            spooner_mode: false,
            spooner_dynamic: true,
            spooner_invincible: true,
            spooner_box: true,
            decrease_peds,
            decrease_vehs,
            ped_density,
            veh_density,
            jump_around: false,
            meteor_shower: false,
            black_hole_mode: false,
            anti_grav_traffic: false,
            rainbow_traffic: false,
            perfmon_mode: 0,
            timescale: 1.0,
            bullet_time_on_aim: false,
            bullet_time_scale: 0.35,
            rvas,
            world: WorldTelemetry::default(),
            prev_world_xyz: None,
            scanner: MemScanner::default(),
            engine_weather_id: 0,
            engine_weather_locked: false,
            last_world_poll: Instant::now() - Duration::from_secs(1),
            vehicle_search: String::new(),
            weapon_search: String::new(),
            prop_search: String::new(),
            ped_search: String::new(),
            custom_themes,
            saved_vehicles,
            spooner_scenes,
            saved_outfits,
            text_prompt: None,
            geofence_alert_mode: false,
            metro_headline_idx: 0,
            player_cctv_shield: false,
            player_no_open_carry_panic: false,
            player_breathe_fire: false,
            player_ghost_rider: false,
            player_forcefield: false,
            player_scale: 1.0,
            player_alpha: 255,
            player_parachute_glide: false,
            player_scuba_dive: false,
            player_eagle_eye: false,
            player_hand_flame_ptfx: false,
            wardrobe_slots: [0; 6],
            veh_neon_channels: [false; 4],
            veh_extras_mask: 0,
            veh_gravity_idx: 3, // Earth 9.8
            veh_max_speed: 90.0,
            veh_slam_z: 0.0,
            veh_slipstream: false,
            veh_wheel_fire_ptfx: false,
            veh_locked: false,
            veh_engine_on: true,
            veh_alarm_on: true,
            veh_radio_muted: false,
            veh_tint_param: 0.0,
            veh_alpha: 255,
            veh_plate_text: "MENYOO".into(),
            explosion_tag_idx: 0,
            wep_triggerbot: false,
            wep_tranq_rounds: false,
            wep_soot: 0.0,
            wep_dirt: 0.0,
            wep_rust: 0.0,
            live_attachments: Vec::new(),
            live_attachments_scanned: false,
            last_equipped_att_hash: 0,
            live_outfits: Vec::new(),
            live_outfits_scanned: false,
            active_outfit_idx: 0,
            weather_intensity: 0.5,
            native_nightvision: false,
            native_thermalvision: false,
            cam_fov_deg: 0.0,
            spooner_sel_alpha: 255,
            spooner_sel_scale: 1.0,
            spooner_sel_collision: true,
            spooner_task_seq_idx: 0,
            pending_rebind: None,
            first_person_mode: false,
            fp_eye_z: 0.66,
            fp_fwd_off: 0.14,
            fp_fov_deg: 82.0,
            fp_hide_ped: true,
            fp_veh_mode: 0,
            detached_cam_mode: false,
            mayhem_traffic: false,
            hulk_slam_loop: false,
            grapple_pull_mode: false,
            freeze_world_photo: false,
            disable_all_npcs,
            disable_all_traffic,
            lod_scale: 1.0,
            body_fat: 0.0,
            body_muscle: 0.0,
            body_physique_scale: 1.0,
            lock_body_physique: false,
            body_preset_idx: 0,
            skin_filter_idx: 0,
            skin_search: String::new(),
            active_skin_label: "Original Story Character".into(),
            seen_skin_swap_seq: 0,
            auto_tp_waypoint: false,
            waypoint_hotkey_f6: true,
            seen_auto_wp_count: 0,
            strip_world_npcs: false,
            sea_level_offset: 0.0,
            water_sea_state_idx: 0,
            gravity_gun_mode: false,
            gravity_gun_dist,
            gravity_gun_force,
            gravity_gun_include_props,
            car_launch_gun_mode: false,
            car_launch_speed,
            car_launch_random,
            zombie_apocalypse_mode: false,
            animal_search: String::new(),
            filtered_animal_indices: Vec::new(),
            bird_flight_boost: false,
            permanent_skin_enabled,
            permanent_skin_hash64,
            part_clipboard: Vec::new(),
            part_clipboard_mp_type: 0,
            part_click_remove_mode: false,
            saved_part_presets,
            wardrobe_items_catalog,
            wardrobe_item_slot_idx: 0,
            wardrobe_item_search: String::new(),
            wardrobe_target_npc: false,
            filtered_wardrobe_item_indices: Vec::new(),
            anim_catalog,
            anim_categories,
            anim_category_idx: 0,
            anim_search: String::new(),
            anim_looped: true,
            anim_upper_body: false,
            anim_hold_last: false,
            anim_target_npc: false,
            filtered_anim_indices: Vec::new(),
            outfit_search: String::new(),
            ped_filter_idx: 0,
            filtered_skin_indices: Vec::new(),
            filtered_ped_indices: Vec::new(),
            filtered_veh_indices: Vec::new(),
            filtered_wep_indices: Vec::new(),
            filtered_outfit_indices: Vec::new(),
        };
        hook::set_initial_population(state.ped_density, state.veh_density);
        hook::set_gravity_gun_params(
            state.gravity_gun_dist,
            state.gravity_gun_force,
            state.gravity_gun_include_props,
        );
        hook::set_car_launch_params(state.car_launch_speed, state.car_launch_random, 0);
        state.rebuild_wardrobe_item_filter();
        state.rebuild_anim_filter();
        if state.permanent_skin_enabled && state.permanent_skin_hash64 != 0 {
            let _ = hook::enqueue(MainThreadCmd::SetPermanentSkin {
                enabled: true,
                hash64: state.permanent_skin_hash64,
                cutscene_hook: true,
            });
        }
        state.sync_bridge();
        state.sync_hook_loops();
        // Authentic Routine.cpp:94 compact Sandbox bottom-left load ticker (with a Sandbox Engine wink!)
        let key = state.cfg.open_key_short().to_owned();
        state.push_toast(
            "",
            "",
            &format!("Menyoo PC (Metro) loaded. Press {key} or RB + Left. (Still not F8!)"),
            Duration::from_secs(7),
            false,
        );
        state
    }

    pub fn sync_bridge(&self) {
        BRIDGE.menu_open.store(self.is_open, Ordering::Release);
        BRIDGE
            .open_vk
            .store(u32::from(self.cfg.open_key_vk), Ordering::Relaxed);
        BRIDGE.fc_fwd_vk.store(u32::from(self.cfg.freecam_fwd_vk), Ordering::Relaxed);
        BRIDGE.fc_back_vk.store(u32::from(self.cfg.freecam_back_vk), Ordering::Relaxed);
        BRIDGE.fc_left_vk.store(u32::from(self.cfg.freecam_left_vk), Ordering::Relaxed);
        BRIDGE.fc_right_vk.store(u32::from(self.cfg.freecam_right_vk), Ordering::Relaxed);
        BRIDGE.fc_up_vk.store(u32::from(self.cfg.freecam_up_vk), Ordering::Relaxed);
        BRIDGE.fc_down_vk.store(u32::from(self.cfg.freecam_down_vk), Ordering::Relaxed);
        BRIDGE.fc_turbo_vk.store(u32::from(self.cfg.freecam_turbo_vk), Ordering::Relaxed);
        BRIDGE.fc_toggle_vk.store(u32::from(self.cfg.freecam_toggle_vk), Ordering::Relaxed);
        BRIDGE.awaiting_rebind.store(self.pending_rebind.is_some(), Ordering::Relaxed);
        BRIDGE.text_prompt_active.store(self.text_prompt.is_some(), Ordering::Release);
        BRIDGE.proxy_log_enabled.store(self.cfg.proxy_log_enabled, Ordering::Relaxed);
        BRIDGE
            .ambient_level_bits
            .store(self.ambient_level.to_bits(), Ordering::Relaxed);
        BRIDGE.ambient_r_bits.store(
            (f32::from(self.ambient_tint[0]) / 255.0).to_bits(),
            Ordering::Relaxed,
        );
        BRIDGE.ambient_g_bits.store(
            (f32::from(self.ambient_tint[1]) / 255.0).to_bits(),
            Ordering::Relaxed,
        );
        BRIDGE.ambient_b_bits.store(
            (f32::from(self.ambient_tint[2]) / 255.0).to_bits(),
            Ordering::Relaxed,
        );
        BRIDGE
            .ssao_strength_bits
            .store(self.ssao_strength.to_bits(), Ordering::Relaxed);
        BRIDGE
            .ssao_radius_bits
            .store(self.ssao_radius.to_bits(), Ordering::Relaxed);
        BRIDGE
            .ambient_hemi
            .store(self.ambient_hemi, Ordering::Relaxed);
        BRIDGE
            .emp_blackout
            .store(self.emp_blackout, Ordering::Relaxed);

        BRIDGE
            .mouse_sens_bits
            .store(self.mouse_sens.to_bits(), Ordering::Relaxed);
        BRIDGE
            .mouse_deadzone_bits
            .store(self.mouse_deadzone.to_bits(), Ordering::Relaxed);
        BRIDGE
            .mouse_invert_y
            .store(self.mouse_invert_y, Ordering::Relaxed);
        BRIDGE
            .disable_rumble
            .store(self.disable_rumble, Ordering::Relaxed);
        BRIDGE
            .auto_sprint
            .store(self.auto_sprint, Ordering::Relaxed);
        BRIDGE
            .auto_drive
            .store(self.auto_drive, Ordering::Relaxed);
        BRIDGE
            .rapid_fire
            .store(self.rapid_fire, Ordering::Relaxed);
        BRIDGE
            .rapid_fire_hz
            .store(self.rapid_fire_hz, Ordering::Relaxed);

        BRIDGE
            .perfmon_mode
            .store(self.perfmon_mode, Ordering::Relaxed);
        let cap = FPS_CAPS
            .get(self.cfg.fps_cap_idx)
            .map_or(0, |&(fps, _)| fps);
        BRIDGE.fps_cap.store(cap, Ordering::Relaxed);
        BRIDGE
            .vision_preset
            .store(self.cfg.vision_preset, Ordering::Relaxed);
        BRIDGE
            .vision_strength_bits
            .store(self.cfg.vision_strength.to_bits(), Ordering::Relaxed);
        BRIDGE
            .postfx_exposure_bits
            .store(self.cfg.vision_exposure.to_bits(), Ordering::Relaxed);
        BRIDGE
            .postfx_contrast_bits
            .store(self.cfg.vision_contrast.to_bits(), Ordering::Relaxed);
        BRIDGE
            .postfx_saturation_bits
            .store(self.cfg.vision_saturation.to_bits(), Ordering::Relaxed);
        BRIDGE
            .timescale_bits
            .store(self.timescale.to_bits(), Ordering::Relaxed);
        BRIDGE
            .bullet_time_on_aim
            .store(self.bullet_time_on_aim, Ordering::Relaxed);
        BRIDGE
            .bullet_time_scale_bits
            .store(self.bullet_time_scale.to_bits(), Ordering::Relaxed);
        if (self.timescale - 1.0).abs() > 0.005 || self.bullet_time_on_aim {
            BRIDGE.timescale_engaged.store(true, Ordering::Release);
        }
        BRIDGE
            .overlay_active
            .store(self.has_visible_hud(), Ordering::Release);
    }

    pub fn current_postfx(&self) -> PostFxParams {
        PostFxParams {
            mode: self.cfg.vision_preset as u32,
            strength: self.cfg.vision_strength,
            exposure: self.cfg.vision_exposure,
            contrast: self.cfg.vision_contrast,
            saturation: self.cfg.vision_saturation,
            time_sec: self.start_time.elapsed().as_secs_f32(),
            _pad0: 0.0,
            _pad1: 0.0,
        }
    }

    /// Hot-reloads `menyooConfig.ini`, `rvas.json`, `Favourites.ini`, and `Sounds/*.wav`
    /// without restarting the game (`Ctrl+F7`).
    pub fn hot_reload_all(&mut self) {
        self.cfg = MenyooConfig::load(&self.stuff_dir);
        self.rvas = RvaTable::load(&self.stuff_dir);
        self.disable_all_npcs = self.cfg.disable_all_npcs;
        self.disable_all_traffic = self.cfg.disable_all_traffic;
        self.ped_density = if self.disable_all_npcs {
            0.0
        } else {
            self.cfg.ped_density.clamp(0.0, 3.0)
        };
        self.veh_density = if self.disable_all_traffic {
            0.0
        } else {
            self.cfg.veh_density.clamp(0.0, 3.0)
        };
        self.decrease_peds = self.disable_all_npcs || self.ped_density < 0.5;
        self.decrease_vehs = self.disable_all_traffic || self.veh_density < 0.5;
        hook::set_initial_population(self.ped_density, self.veh_density);
        self.gravity_gun_dist = self.cfg.gravity_gun_dist.clamp(4.0, 25.0);
        self.gravity_gun_force = self.cfg.gravity_gun_force.clamp(25.0, 150.0);
        self.gravity_gun_include_props = self.cfg.gravity_gun_include_props;
        self.car_launch_speed = self.cfg.car_launch_speed.clamp(40.0, 150.0);
        self.car_launch_random = self.cfg.car_launch_random;
        hook::set_gravity_gun_params(
            self.gravity_gun_dist,
            self.gravity_gun_force,
            self.gravity_gun_include_props,
        );
        hook::set_car_launch_params(self.car_launch_speed, self.car_launch_random, 0);
        self.permanent_skin_enabled = self.cfg.permanent_skin_enabled;
        self.permanent_skin_hash64 = self.cfg.permanent_skin_hash64;
        self.saved_part_presets = trainer::load_saved_part_presets(&self.stuff_dir);
        self.refresh_wave3_catalogs();
        if self.permanent_skin_enabled && self.permanent_skin_hash64 != 0 {
            let _ = hook::enqueue(MainThreadCmd::SetPermanentSkin {
                enabled: true,
                hash64: self.permanent_skin_hash64,
                cutscene_hook: true,
            });
        }
        hook::refresh_rvas(&self.rvas);
        if !hook::is_installed()
            && self.rvas.loaded
            && self.rvas.main_tick_callsite != 0
            && let Some(base) = crate::auto_detect_title_image_base(&self.rvas)
        {
            crate::set_title_image_base(base);
        }
        self.live_vehicles_scanned = false;
        self.live_vehicles_named = false;
        self.live_props_scanned = false;
        self.live_peds_scanned = false;
        self.live_weapons_scanned = false;
        self.live_weapons_named = false;
        self.live_attachments_scanned = false;
        self.live_outfits_scanned = false;
        self.live_weathers_scanned = false;
        self.favourite_coords = trainer::load_favourites(&self.stuff_dir);
        self.custom_themes = trainer::list_custom_themes(&self.stuff_dir);
        self.saved_vehicles = trainer::list_saved_vehicles(&self.stuff_dir);
        self.spooner_scenes = trainer::list_spooner_scenes(&self.stuff_dir);
        self.saved_outfits = trainer::list_saved_outfits(&self.stuff_dir);
        sound::set_enabled(self.cfg.sound_enabled);
        sound::set_volume(self.cfg.sound_volume);
        sound::load_custom_bank(&self.stuff_dir.join("Sounds"));
        self.sync_bridge();
        self.sync_hook_loops();
        let n = self.rvas.populated_count();
        let (np, nv, nw, no) = crate::names::stats();
        let names_tot = np + nv + nw + no;
        self.push_toast(
            "Menyoo Hot-Reload",
            "Ctrl+F7 Live Reload",
            &format!("Reloaded INI, Favourites, {n} RVAs & {names_tot} Names."),
            Duration::from_secs(4),
            true,
        );
    }

    /// Synchronizes all active continuous main-thread trainer loops into a single lock-free `u64` mask.
    pub fn sync_hook_loops(&self) {
        let mut mask = 0u64;
        if self.player_invincible { mask |= hook::LOOP_PLAYER_GOD; }
        if self.player_never_wanted { mask |= hook::LOOP_NEVER_WANTED; }
        if self.veh_auto_repair { mask |= hook::LOOP_VEH_AUTO_REPAIR; }
        if self.veh_invincible { mask |= hook::LOOP_VEH_GOD; }
        if self.veh_rainbow { mask |= hook::LOOP_VEH_RAINBOW; }
        if self.wep_explosive { mask |= hook::LOOP_EXPLOSIVE_AMMO; }
        if self.wep_fire { mask |= hook::LOOP_FIRE_AMMO; }
        if self.wep_explosive_melee { mask |= hook::LOOP_EXPLOSIVE_MELEE; }
        if self.player_super_jump { mask |= hook::LOOP_SUPER_JUMP; }
        if self.player_no_ragdoll { mask |= hook::LOOP_NO_RAGDOLL; }
        if self.freecam_enabled { mask |= hook::LOOP_FREECAM_NOCLIP; }
        if self.player_super_run { mask |= hook::LOOP_SUPER_RUN; }
        if self.veh_horn_boost { mask |= hook::LOOP_VEH_HORN_BOOST; }
        if self.veh_fly { mask |= hook::LOOP_VEH_FLY; }
        if self.player_auto_clean { mask |= hook::LOOP_AUTO_CLEAN; }
        if self.jump_around { mask |= hook::LOOP_JUMP_AROUND; }
        if self.player_invisible { mask |= hook::LOOP_INVISIBLE; }
        if self.player_seatbelt { mask |= hook::LOOP_SEATBELT; }
        if self.player_ignored { mask |= hook::LOOP_IGNORED_BY_ALL; }
        if self.wep_inf_ammo { mask |= hook::LOOP_INF_AMMO; }
        if self.wep_no_reload { mask |= hook::LOOP_NO_RELOAD; }
        if self.wep_one_hit { mask |= hook::LOOP_ONE_HIT_KILL; }
        if (self.wep_damage_mult - 1.0).abs() > 0.05 { mask |= hook::LOOP_DAMAGE_MULT; }
        if self.meteor_shower { mask |= hook::LOOP_METEOR_SHOWER; }
        if self.spooner_mode { mask |= hook::LOOP_SPOONER_MODE; }
        if self.player_inf_stamina { mask |= hook::LOOP_INF_STAMINA; }
        if self.veh_weapons { mask |= hook::LOOP_VEH_WEAPONS; }
        if self.veh_power_mult > 1.05 { mask |= hook::LOOP_VEH_POWER; }
        if self.fun_gun_mode != 0 { mask |= hook::LOOP_FUN_GUN; }
        if self.bodyguard_follow && hook::bodyguard_count() > 0 { mask |= hook::LOOP_BODYGUARD_FOLLOW; }
        if hook::spooner_hud_snapshot().attached { mask |= hook::LOOP_SPOONER_ATTACH; }
        if self.player_inf_cores_special { mask |= hook::LOOP_INF_CORES_SPECIAL; }
        if self.veh_inf_fuel { mask |= hook::LOOP_VEH_INF_FUEL; }
        if self.player_no_witnesses { mask |= hook::LOOP_NO_WITNESSES; }
        if self.player_one_shot_npcs { mask |= hook::LOOP_ONE_SHOT_NPCS; }
        if self.wep_no_degradation { mask |= hook::LOOP_NO_WEP_DEGRADATION; }
        if self.player_never_drown { mask |= hook::LOOP_NEVER_DROWN; }
        if self.player_bulletproof_in_veh { mask |= hook::LOOP_BULLETPROOF_IN_VEH; }
        if self.veh_car_jump { mask |= hook::LOOP_VEH_CAR_JUMP; }
        if self.veh_super_brake { mask |= hook::LOOP_VEH_SUPER_BRAKE; }
        if self.veh_sticky_tires { mask |= hook::LOOP_VEH_STICKY_TIRES; }
        if self.veh_rainbow_neon { mask |= hook::LOOP_VEH_RAINBOW_NEON; }
        if self.veh_auto_flip { mask |= hook::LOOP_VEH_AUTO_FLIP; }
        if self.veh_invisible { mask |= hook::LOOP_VEH_INVISIBLE; }
        if hook::bodyguard_count() > 0 || hook::attacker_count() > 0 { mask |= hook::LOOP_PED_SQUAD_AI; }
        if self.ped_riot_mode { mask |= hook::LOOP_PED_RIOT; }
        if self.black_hole_mode { mask |= hook::LOOP_BLACK_HOLE; }
        if self.veh_drive_on_water { mask |= hook::LOOP_VEH_DRIVE_ON_WATER; }
        if self.veh_super_downforce { mask |= hook::LOOP_VEH_SUPER_DOWNFORCE; }
        if self.veh_ramp_plow { mask |= hook::LOOP_VEH_RAMP_PLOW; }
        if self.wep_aimbot { mask |= hook::LOOP_AIMBOT; }
        if self.player_drunk_mode { mask |= hook::LOOP_DRUNK_MODE; }
        if self.player_super_swim { mask |= hook::LOOP_SUPER_SWIM; }
        if self.anti_grav_traffic { mask |= hook::LOOP_ANTI_GRAV_TRAFFIC; }
        if self.rainbow_traffic { mask |= hook::LOOP_RAINBOW_TRAFFIC; }
        hook::set_loop_mask(mask);

        // Preserve runtime-toggled dynamic extended bits (Carry/Ride/Tow/Portal/FOV/Rope/TaskSeq) while syncing UI bits!
        const DYNAMIC_EX_BITS: u64 = hook::LOOP_EX_CARRY_PED
            | hook::LOOP_EX_ANIMAL_RIDE
            | hook::LOOP_EX_VEH_TOW_MAGNET
            | hook::LOOP_EX_PORTAL_TELEPORT
            | hook::LOOP_EX_CAM_FOV_LOCK
            | hook::LOOP_EX_ROPE_TETHER
            | hook::LOOP_EX_SPOONER_TASK_SEQ
            | hook::LOOP_EX_SIX_STAR_LOCK;
        let mut mask_ex = hook::active_loop_mask_ex() & DYNAMIC_EX_BITS;
        if self.player_breathe_fire { mask_ex |= hook::LOOP_EX_BREATHE_FIRE; }
        if self.player_ghost_rider { mask_ex |= hook::LOOP_EX_GHOST_RIDER; }
        if self.player_forcefield { mask_ex |= hook::LOOP_EX_FORCEFIELD; }
        if self.player_parachute_glide { mask_ex |= hook::LOOP_EX_PARACHUTE_GLIDE; }
        if self.player_scuba_dive { mask_ex |= hook::LOOP_EX_SCUBA_DIVE; }
        if self.player_eagle_eye { mask_ex |= hook::LOOP_EX_EAGLE_EYE; }
        if self.veh_slam_z.abs() > 0.01 { mask_ex |= hook::LOOP_EX_VEH_SLAM_STANCE; }
        if self.wep_triggerbot { mask_ex |= hook::LOOP_EX_TRIGGERBOT; }
        if self.wep_tranq_rounds { mask_ex |= hook::LOOP_EX_TRANQ_ROUNDS; }
        if self.player_hand_flame_ptfx { mask_ex |= hook::LOOP_EX_PTFX_HAND_FLAME; }
        if self.veh_wheel_fire_ptfx { mask_ex |= hook::LOOP_EX_PTFX_WHEEL_FIRE; }
        if self.veh_slipstream { mask_ex |= hook::LOOP_EX_VEH_SLIPSTREAM; }
        if self.player_no_open_carry_panic { mask_ex |= hook::LOOP_EX_NO_OPEN_CARRY_PANIC; }
        if self.cam_fov_deg > 10.0 { mask_ex |= hook::LOOP_EX_CAM_FOV_LOCK; }
        if self.first_person_mode { mask_ex |= hook::LOOP_EX_FIRST_PERSON; }
        if self.detached_cam_mode { mask_ex |= hook::LOOP_EX_DETACHED_CAM; }
        if self.mayhem_traffic { mask_ex |= hook::LOOP_EX_MAYHEM_TRAFFIC; }
        if self.hulk_slam_loop { mask_ex |= hook::LOOP_EX_HULK_SLAM; }
        if self.grapple_pull_mode { mask_ex |= hook::LOOP_EX_GRAPPLE_PULL; }
        if self.freeze_world_photo { mask_ex |= hook::LOOP_EX_FREEZE_WORLD; }
        if self.disable_all_npcs { mask_ex |= hook::LOOP_EX_DISABLE_NPCS; }
        if self.disable_all_traffic { mask_ex |= hook::LOOP_EX_DISABLE_TRAFFIC; }
        if self.lock_body_physique { mask_ex |= hook::LOOP_EX_LOCK_PHYSIQUE; }
        if self.auto_tp_waypoint { mask_ex |= hook::LOOP_EX_AUTO_TP_WAYPOINT; }
        if self.strip_world_npcs { mask_ex |= hook::LOOP_EX_STRIP_WORLD_NPCS; }
        if self.gravity_gun_mode { mask_ex |= hook::LOOP_EX_GRAVITY_GUN; }
        if self.car_launch_gun_mode { mask_ex |= hook::LOOP_EX_CAR_LAUNCH_GUN; }
        if self.zombie_apocalypse_mode { mask_ex |= hook::LOOP_EX_ZOMBIE_MODE; }
        if self.bird_flight_boost { mask_ex |= hook::LOOP_EX_BIRD_FLIGHT_BOOST; }
        if self.permanent_skin_enabled && self.permanent_skin_hash64 != 0 {
            mask_ex |= hook::LOOP_EX_PERMANENT_SKIN;
        }
        hook::set_loop_mask_ex(mask_ex);
        hook::set_first_person_params(
            self.fp_eye_z,
            self.fp_fwd_off,
            self.fp_fov_deg,
            self.fp_hide_ped,
            self.fp_veh_mode,
        );

        hook::set_explosion_tag(EXPLOSION_TAGS[self.explosion_tag_idx % EXPLOSION_TAGS.len()].0);
        hook::set_veh_max_speed(self.veh_max_speed);
        hook::set_veh_slam_z(self.veh_slam_z);
        hook::set_noclip_speed(self.noclip_speed);
        hook::set_weapon_damage_mult(self.wep_damage_mult);
        hook::set_veh_power_mult(self.veh_power_mult);
        hook::set_fun_gun_mode(self.fun_gun_mode as u32);
        hook::set_water_plane_z(self.water_plane_z);
        hook::set_autopilot_speed(self.autopilot_speed);
        hook::set_autopilot_style(self.autopilot_style);
        self.sync_default_ped_gear();
    }

    fn rescan_live_attachments(&mut self, silent: bool) {
        let base = BRIDGE.title_image_base.load(Ordering::Relaxed);
        if base == 0 {
            if !silent {
                self.push_toast("Weapon Attachments", "Preview Mode", "Launch game to scan live Sandbox Engine attachments.", Duration::from_secs(3), false);
            }
            return;
        }
        static ATT_SCAN_IN_FLIGHT: AtomicBool = AtomicBool::new(false);
        if ATT_SCAN_IN_FLIGHT.swap(true, Ordering::AcqRel) {
            return;
        }
        self.live_attachments_scanned = true;
        let rvas = self.rvas.clone();
        let _ = std::thread::Builder::new()
            .name("menyoo-dx12-att-scan".into())
            .spawn(move || {
                let scanned = trainer::scan_live_weapon_attachments(base, &rvas);
                let n = scanned.len();
                ATT_SCAN_IN_FLIGHT.store(false, Ordering::Release);
                super::with_state_mut(|s| {
                    s.live_attachments = scanned;
                    s.live_attachments_scanned = n > 0;
                    if !silent {
                        s.push_toast(
                            "Armory",
                            "LIVE Attachments",
                            &format!("Discovered {n} weapon attachments & components from RAM!"),
                            Duration::from_secs(4),
                            n > 0,
                        );
                    }
                    s.dirty = true;
                });
            });
    }

    fn rescan_live_outfits(&mut self, silent: bool) {
        let base = BRIDGE.title_image_base.load(Ordering::Relaxed);
        if base == 0 {
            if !silent {
                self.push_toast("Wardrobe", "Preview Mode", "Launch game to scan live MetaPed Story outfits.", Duration::from_secs(3), false);
            }
            return;
        }
        static OUTFIT_SCAN_IN_FLIGHT: AtomicBool = AtomicBool::new(false);
        if OUTFIT_SCAN_IN_FLIGHT.swap(true, Ordering::AcqRel) {
            return;
        }
        self.live_outfits_scanned = true;
        let rvas = self.rvas.clone();
        let _ = std::thread::Builder::new()
            .name("menyoo-dx12-outfit-scan".into())
            .spawn(move || {
                let scanned = trainer::scan_live_player_outfits(base, &rvas);
                let n = scanned.len();
                OUTFIT_SCAN_IN_FLIGHT.store(false, Ordering::Release);
                super::with_state_mut(|s| {
                    s.live_outfits = scanned;
                    s.live_outfits_scanned = n > 0;
                    s.rebuild_outfit_filter();
                    if !silent {
                        s.push_toast(
                            "Wardrobe",
                            "MetaPed Outfits",
                            &format!("Discovered {n} live Story Mode outfits from g_MetaPedOutfitStore!"),
                            Duration::from_secs(4),
                            n > 0,
                        );
                    }
                    s.dirty = true;
                });
            });
    }

    /// Returns `(hash32, name)` for the currently selected firearm used to arm Defenders, Attackers & Gang Wars.
    pub fn selected_ped_weapon(&self) -> (u32, String) {
        let mut firearms: Vec<&WeaponCatalogEntry> = self
            .live_weapons
            .iter()
            .filter(|w| w.is_firearm && w.cat_direct_ok)
            .collect();
        if firearms.is_empty() {
            firearms = self.live_weapons.iter().filter(|w| w.is_firearm).collect();
        }
        if firearms.is_empty() {
            firearms = self.live_weapons.iter().collect();
        }
        if let Some(w) = firearms.get(self.ped_weapon_idx % firearms.len().max(1)) {
            (w.hash32, w.name.clone())
        } else {
            (0, "Default Firearm".into())
        }
    }

    /// Syncs the active default NPC weapon & ped model hash into `hook.rs` (for Fun Gun Ped Spawners!).
    pub fn sync_default_ped_gear(&self) {
        let (wep_hash, _) = self.selected_ped_weapon();
        if wep_hash != 0 {
            hook::set_default_ped_weapon(wep_hash);
        }
        let default_ped = self
            .live_peds
            .iter()
            .find(|p| p.is_loaded && p.category == crate::names::PedCatalogCategory::Npc)
            .or_else(|| {
                self.live_peds
                    .iter()
                    .find(|p| p.category == crate::names::PedCatalogCategory::Npc)
            })
            .or_else(|| self.live_peds.first());
        if let Some(p) = default_ped {
            hook::set_default_ped_model(p.hash64);
        }
        if !self.live_peds.is_empty() {
            let humanoids: Vec<u64> = self
                .live_peds
                .iter()
                .filter(|p| p.category != crate::names::PedCatalogCategory::Animal)
                .map(|p| p.hash64)
                .take(512)
                .collect();
            hook::update_humanoid_ped_pool(&humanoids);
        }
    }

    pub fn rebuild_skin_filter(&mut self) {
        self.filtered_skin_indices =
            filter_ped_indices(&self.live_peds, self.skin_filter_idx, &self.skin_search);
        self.rebuild_animal_filter();
    }

    pub fn rebuild_animal_filter(&mut self) {
        // Filter index 4 = `Animals` in `PED_CATEGORY_FILTERS`.
        self.filtered_animal_indices =
            filter_ped_indices(&self.live_peds, 4, &self.animal_search);
    }

    pub fn refresh_wave3_catalogs(&mut self) {
        self.wardrobe_items_catalog = crate::names::wardrobe_items();
        self.anim_catalog = crate::names::animations();
        let mut cats = vec!["All".to_string()];
        for a in &self.anim_catalog {
            if !a.category.is_empty() && !cats.iter().any(|c| c == &a.category) {
                cats.push(a.category.clone());
            }
        }
        self.anim_categories = cats;
        if self.anim_category_idx >= self.anim_categories.len() {
            self.anim_category_idx = 0;
        }
        self.rebuild_wardrobe_item_filter();
        self.rebuild_anim_filter();
    }

    pub fn rebuild_wardrobe_item_filter(&mut self) {
        const SLOT_KEYS: [&str; 19] = [
            "all",
            "hair",
            "beard",
            "mustache",
            "stubble",
            "shirts",
            "tshirts",
            "tanktops",
            "jackets",
            "pants",
            "shorts",
            "skirts",
            "shoes",
            "hats",
            "masks",
            "gloves",
            "watches",
            "bags",
            "underwear",
        ];
        let slot_key = SLOT_KEYS[self.wardrobe_item_slot_idx % SLOT_KEYS.len()];
        let needle = self.wardrobe_item_search.trim().to_ascii_lowercase();
        let hex_needle = needle.strip_prefix("0x").unwrap_or(&needle);
        let mut out = Vec::with_capacity(self.wardrobe_items_catalog.len().min(600));
        for (idx, it) in self.wardrobe_items_catalog.iter().enumerate() {
            if slot_key != "all" && !it.slot.eq_ignore_ascii_case(slot_key) {
                continue;
            }
            if !needle.is_empty()
                && !it.name.to_ascii_lowercase().contains(&needle)
                && !it.slot.to_ascii_lowercase().contains(&needle)
                && !it.gender.to_ascii_lowercase().contains(&needle)
                && (hex_needle.is_empty()
                    || !format!("{:08x}", it.item_hash).contains(hex_needle))
            {
                continue;
            }
            out.push(idx);
        }
        self.filtered_wardrobe_item_indices = out;
    }

    pub fn rebuild_anim_filter(&mut self) {
        let cat = self
            .anim_categories
            .get(self.anim_category_idx)
            .map(String::as_str)
            .unwrap_or("All");
        let needle = self.anim_search.trim().to_ascii_lowercase();
        let hex_needle = needle.strip_prefix("0x").unwrap_or(&needle);
        let mut out = Vec::with_capacity(self.anim_catalog.len());
        for (idx, a) in self.anim_catalog.iter().enumerate() {
            if cat != "All" && a.category != cat {
                continue;
            }
            if !needle.is_empty()
                && !a.name.to_ascii_lowercase().contains(&needle)
                && !a.category.to_ascii_lowercase().contains(&needle)
                && (hex_needle.is_empty()
                    || (!format!("{:08x}", a.dict_hash).contains(hex_needle)
                        && !format!("{:08x}", a.clip_hash).contains(hex_needle)))
            {
                continue;
            }
            out.push(idx);
        }
        self.filtered_anim_indices = out;
    }

    pub fn rebuild_ped_filter(&mut self) {
        self.filtered_ped_indices =
            filter_ped_indices(&self.live_peds, self.ped_filter_idx, &self.ped_search);
    }

    pub fn rebuild_veh_filter(&mut self) {
        let needle = self.vehicle_search.trim().to_ascii_lowercase();
        let hex_needle = needle.strip_prefix("0x").unwrap_or(&needle);
        let cat_lbl = VEHICLE_CATEGORIES[self.veh_category_idx % VEHICLE_CATEGORIES.len()];
        let show_all = self.veh_category_idx == 0;
        let mut out = Vec::with_capacity(self.live_vehicles.len());
        if cat_lbl != "Built-In Cheats" {
            for (idx, v) in self.live_vehicles.iter().enumerate() {
                if !show_all && v.category != cat_lbl {
                    continue;
                }
                if !needle.is_empty()
                    && !v.name.to_ascii_lowercase().contains(&needle)
                    && (v.model_name.is_empty()
                        || !v.model_name.to_ascii_lowercase().contains(&needle))
                    && !v.category.to_ascii_lowercase().contains(&needle)
                    && (hex_needle.is_empty()
                        || !format!("{:016x}", v.hash64).contains(hex_needle))
                {
                    continue;
                }
                out.push(idx);
            }
        }
        self.filtered_veh_indices = out;
        if !self.live_vehicles.is_empty() {
            let road_hashes: Vec<u64> = self
                .live_vehicles
                .iter()
                .filter(|v| {
                    !matches!(
                        v.category.as_str(),
                        "Boats" | "Planes" | "Helicopters" | "Trains"
                    )
                })
                .map(|v| v.hash64)
                .take(512)
                .collect();
            if !road_hashes.is_empty() {
                hook::update_launch_vehicle_pool(&road_hashes);
            }
        }
    }

    pub fn rebuild_wep_filter(&mut self) {
        let needle = self.weapon_search.trim().to_ascii_lowercase();
        let hex_needle = needle.strip_prefix("0x").unwrap_or(&needle);
        let wcat_lbl = WEAPON_CATEGORIES[self.wep_category_idx % WEAPON_CATEGORIES.len()];
        let show_all = self.wep_category_idx == 0;
        let mut out = Vec::with_capacity(self.live_weapons.len());
        for (idx, w) in self.live_weapons.iter().enumerate() {
            if !show_all && w.category != wcat_lbl {
                continue;
            }
            if !needle.is_empty()
                && !w.name.to_ascii_lowercase().contains(&needle)
                && (w.model_name.is_empty()
                    || !w.model_name.to_ascii_lowercase().contains(&needle))
                && !w.category.to_ascii_lowercase().contains(&needle)
                && (hex_needle.is_empty() || !format!("{:08x}", w.hash32).contains(hex_needle))
            {
                continue;
            }
            out.push(idx);
        }
        self.filtered_wep_indices = out;
    }

    pub fn rebuild_outfit_filter(&mut self) {
        let needle = self.outfit_search.trim().to_ascii_lowercase();
        let hex_needle = needle.strip_prefix("0x").unwrap_or(&needle);
        let num_needle = needle.strip_prefix('#').unwrap_or(&needle);
        let mut out = Vec::with_capacity(self.live_outfits.len());
        for (idx, o) in self.live_outfits.iter().enumerate() {
            if !needle.is_empty() {
                let idx_str = format!("{idx:03}");
                let idx_short = idx.to_string();
                let matches = o.name.to_ascii_lowercase().contains(&needle)
                    || (!o.model_name.is_empty()
                        && o.model_name.to_ascii_lowercase().contains(&needle))
                    || (!hex_needle.is_empty() && format!("{:08x}", o.handle).contains(hex_needle))
                    || (!num_needle.is_empty()
                        && (idx_str.contains(num_needle) || idx_short == num_needle));
                if !matches {
                    continue;
                }
            }
            out.push(idx);
        }
        self.filtered_outfit_indices = out;
    }

    fn rescan_live_weathers(&mut self, silent: bool) {
        let base = BRIDGE.title_image_base.load(Ordering::Relaxed);
        if base == 0 {
            if !silent {
                self.push_toast("Weather Options", "Preview Mode", "Launch game to scan live Sandbox Engine weathers.", Duration::from_secs(3), false);
            }
            return;
        }
        let scanned = trainer::scan_live_weather_catalog(base, &self.rvas);
        let n = scanned.len();
        self.live_weathers = scanned;
        self.live_weathers_scanned = n > 0;
        if !silent {
            self.push_toast(
                "Weather Options",
                "LIVE Weather Catalog",
                &format!("Discovered {n} real Sandbox Engine weather types from RAM!"),
                Duration::from_secs(4),
                n > 0,
            );
        }
        self.dirty = true;
    }

    fn rescan_live_peds(&mut self, silent: bool) {
        let base = BRIDGE.title_image_base.load(Ordering::Relaxed);
        if base == 0 {
            if !silent {
                self.push_toast("Ped Spawner", "Preview Mode", "Launch game to scan live ped table.", Duration::from_secs(3), false);
            }
            return;
        }
        static PED_SCAN_IN_FLIGHT: AtomicBool = AtomicBool::new(false);
        if PED_SCAN_IN_FLIGHT.swap(true, Ordering::AcqRel) {
            return;
        }
        self.live_peds_scanned = true;
        let rvas = self.rvas.clone();
        let _ = std::thread::Builder::new()
            .name("menyoo-dx12-ped-scan".into())
            .spawn(move || {
                let scanned = trainer::scan_live_ped_catalog(base, &rvas);
                let n = scanned.len();
                PED_SCAN_IN_FLIGHT.store(false, Ordering::Release);
                super::with_state_mut(|s| {
                    s.live_peds = scanned;
                    s.live_peds_scanned = n > 0;
                    s.rebuild_skin_filter();
                    s.rebuild_ped_filter();
                    s.sync_default_ped_gear();
                    if !silent {
                        s.push_toast(
                            "Ped & Bodyguard Spawner",
                            "LIVE Ped Catalog",
                            &format!("Discovered {n} real Sandbox Engine ped models from RAM!"),
                            Duration::from_secs(4),
                            n > 0,
                        );
                    }
                    s.dirty = true;
                });
            });
    }

    fn rescan_live_props(&mut self, silent: bool) {
        let base = BRIDGE.title_image_base.load(Ordering::Relaxed);
        if base == 0 {
            if !silent {
                self.push_toast("Object Spooner", "Preview Mode", "Launch game to scan live prop table.", Duration::from_secs(3), false);
            }
            return;
        }
        static PROP_SCAN_IN_FLIGHT: AtomicBool = AtomicBool::new(false);
        if PROP_SCAN_IN_FLIGHT.swap(true, Ordering::AcqRel) {
            return;
        }
        self.live_props_scanned = true;
        let rvas = self.rvas.clone();
        let _ = std::thread::Builder::new()
            .name("menyoo-dx12-prop-scan".into())
            .spawn(move || {
                let scanned = trainer::scan_live_prop_catalog(base, &rvas);
                let n = scanned.len();
                PROP_SCAN_IN_FLIGHT.store(false, Ordering::Release);
                super::with_state_mut(|s| {
                    s.live_props = scanned;
                    s.live_props_scanned = n > 0;
                    if !silent {
                        s.push_toast(
                            "Object Spooner",
                            "LIVE Prop Catalog",
                            &format!("Discovered {n} real Sandbox Engine props directly from RAM!"),
                            Duration::from_secs(4),
                            n > 0,
                        );
                    }
                    s.dirty = true;
                });
            });
    }

    fn rescan_live_weapons(&mut self, silent: bool, give_all_after: bool) {
        let base = BRIDGE.title_image_base.load(Ordering::Relaxed);
        if base == 0 {
            if !silent {
                self.push_toast("Weapon Options", "Preview Mode", "Launch game to scan live Sandbox Engine arsenal.", Duration::from_secs(3), false);
            }
            return;
        }
        static WEP_SCAN_IN_FLIGHT: AtomicBool = AtomicBool::new(false);
        if WEP_SCAN_IN_FLIGHT.swap(true, Ordering::AcqRel) {
            return;
        }
        self.live_weapons_scanned = true;
        let rvas = self.rvas.clone();
        let _ = std::thread::Builder::new()
            .name("menyoo-dx12-wep-scan".into())
            .spawn(move || {
                let scanned = trainer::scan_live_weapon_catalog(base, &rvas);
                let n = scanned.len();
                let direct_items: Vec<(u32, u32, u32)> = scanned
                    .iter()
                    .filter(|w| w.cat_direct_ok)
                    .map(|w| (w.hash32, w.award_hash32, w.ammo_award_hash32))
                    .collect();
                let items: Vec<(u32, u32, u32)> = if !direct_items.is_empty() {
                    direct_items
                } else {
                    scanned
                        .iter()
                        .filter(|w| w.in_inv_db)
                        .map(|w| (w.hash32, w.award_hash32, w.ammo_award_hash32))
                        .collect()
                };
                WEP_SCAN_IN_FLIGHT.store(false, Ordering::Release);
                super::with_state_mut(|s| {
                    let named = scanned.iter().any(|w| w.has_display_name);
                    s.live_weapons = scanned;
                    s.live_weapons_scanned = n > 0;
                    s.live_weapons_named = named;
                    s.rebuild_wep_filter();
                    s.sync_default_ped_gear();
                    if give_all_after && !items.is_empty() {
                        if hook::enqueue_give_weapon_list(&items) {
                            s.push_toast(
                                "Armory",
                                "Give All Weapons",
                                &format!("Granting {n} discovered Sandbox Engine weapons smoothly!"),
                                Duration::from_secs(4),
                                true,
                            );
                        } else {
                            s.push_toast("Weapon Options", "Hook Off", "Enable Main-Thread Hook in RVA Inspector first.", Duration::from_secs(4), false);
                        }
                    } else if !silent {
                        s.push_toast(
                            "Armory",
                            "LIVE Weapon Catalog",
                            &format!("Discovered {n} Sandbox Engine weapons directly from RAM!"),
                            Duration::from_secs(4),
                            n > 0,
                        );
                    }
                    s.dirty = true;
                });
            });
    }

    /// Cross-names `rvas.builtin_vehicles` from resolved `live_vehicles` by `hash64`
    /// so Built-In Cheat Vehicles display their real localized Sandbox Engine Make + Model names!
    pub fn sync_builtin_vehicle_names(&mut self) {
        if self.live_vehicles.is_empty() || self.rvas.builtin_vehicles.is_empty() {
            return;
        }
        for b in &mut self.rvas.builtin_vehicles {
            if let Some(live) = self.live_vehicles.iter().find(|v| v.hash64 == b.hash64)
                && !live.name.contains("[0x")
            {
                b.name = live.name.clone();
            }
        }
    }

    /// Applies pre-scanned catalogs (e.g. from live verification probe) directly into UI state.
    pub fn apply_probed_catalogs(
        &mut self,
        vehs: Vec<CheatVehicleEntry>,
        props: Vec<PropCatalogEntry>,
        weps: Vec<WeaponCatalogEntry>,
        weathers: Vec<WeatherCatalogEntry>,
        peds: Vec<PedCatalogEntry>,
    ) {
        if !vehs.is_empty() {
            self.live_vehicles_named = vehs.iter().any(|v| v.has_display_name);
            self.live_vehicles = vehs;
            self.live_vehicles_scanned = true;
            self.sync_builtin_vehicle_names();
            self.rebuild_veh_filter();
        }
        if !props.is_empty() {
            self.live_props = props;
            self.live_props_scanned = true;
        }
        if !weps.is_empty() {
            self.live_weapons_named = weps.iter().any(|w| w.has_display_name);
            self.live_weapons = weps;
            self.live_weapons_scanned = true;
            self.rebuild_wep_filter();
        }
        if !weathers.is_empty() {
            self.live_weathers = weathers;
            self.live_weathers_scanned = true;
        }
        if !peds.is_empty() {
            self.live_peds = peds;
            self.live_peds_scanned = true;
            self.rebuild_skin_filter();
            self.rebuild_ped_filter();
        }
        self.sync_default_ped_gear();
        self.dirty = true;
    }

    fn rescan_live_vehicles(&mut self, silent: bool) {
        let base = BRIDGE.title_image_base.load(Ordering::Relaxed);
        if base == 0 {
            if !silent {
                self.push_toast("Vehicle Spawner", "Preview Mode", "Launch game to scan live vehicle table.", Duration::from_secs(3), false);
            }
            return;
        }
        // Always spawn on a background worker thread so we NEVER block the D3D12 Present thread!
        static SCAN_IN_FLIGHT: AtomicBool = AtomicBool::new(false);
        if SCAN_IN_FLIGHT.swap(true, Ordering::AcqRel) {
            return;
        }
        self.live_vehicles_scanned = true;
        let rvas = self.rvas.clone();
        let _ = std::thread::Builder::new()
            .name("menyoo-dx12-veh-scan".into())
            .spawn(move || {
                let scanned = trainer::scan_live_vehicle_catalog(base, &rvas);
                let n = scanned.len();
                SCAN_IN_FLIGHT.store(false, Ordering::Release);
                super::with_state_mut(|s| {
                    let named = scanned.iter().any(|v| v.has_display_name);
                    s.live_vehicles = scanned;
                    s.live_vehicles_scanned = n > 0;
                    s.live_vehicles_named = named;
                    s.sync_builtin_vehicle_names();
                    s.rebuild_veh_filter();
                    if !silent {
                        s.push_toast(
                            "Vehicle Spawner",
                            "LIVE Catalog",
                            &format!("Discovered {n} vehicles directly from Sandbox Engine RAM!"),
                            Duration::from_secs(4),
                            n > 0,
                        );
                    }
                    s.dirty = true;
                });
            });
    }

    pub fn open_text_prompt(&mut self, kind: TextPromptKind) {
        let (title, hint, initial) = match kind {
            TextPromptKind::VehicleSearch => (
                "Search Vehicle Spawner",
                "Type partial vehicle name (leave blank to show all)",
                self.vehicle_search.clone(),
            ),
            TextPromptKind::WeaponSearch => (
                "Search Weapon Arsenal",
                "Type partial weapon name or hash (leave blank to show all)",
                self.weapon_search.clone(),
            ),
            TextPromptKind::PropSearch => (
                "Search Object Spooner Props",
                "Type partial prop name or hash (leave blank to show all)",
                self.prop_search.clone(),
            ),
            TextPromptKind::PedSearch => (
                "Search Ped & Bodyguard Models",
                "Type partial ped name or hash (leave blank to show all)",
                self.ped_search.clone(),
            ),
            TextPromptKind::SpawnHash64 => (
                "Spawn Custom 64-Bit Model Hash",
                "Enter hex hash64 (e.g. 0x1122334455667788)",
                "0x".into(),
            ),
            TextPromptKind::SpoonerPropHash64 => (
                "Spooner: Spawn Custom Prop Hash64",
                "Enter hex 64-bit prop model hash (auto-streams & places ahead)",
                "0x".into(),
            ),
            TextPromptKind::CustomCoords => (
                "Enter Custom X, Y, Z Coordinates",
                "Comma-separated floats (e.g. 1420.0, -1840.0, 12.5)",
                format!(
                    "{:.1}, {:.1}, {:.1}",
                    self.custom_coords[0], self.custom_coords[1], self.custom_coords[2]
                ),
            ),
            TextPromptKind::FavouriteName => (
                "Save Location to Favourites.ini",
                "Enter bookmark name for current custom XYZ",
                format!("Vice Spot #{}", self.favourite_coords.len() + 1),
            ),
            TextPromptKind::SaveCustomTheme => (
                "Save Custom Theme (.ini)",
                "Saved to menyooStuff/Themes/<name>.ini",
                "My Vice Theme".into(),
            ),
            TextPromptKind::SaveCustomVehicle => (
                "Save Custom Vehicle Preset (.json)",
                "Saved to menyooStuff/Vehicles/<name>.json",
                format!("Vice Ride #{}", self.saved_vehicles.len() + 1),
            ),
            TextPromptKind::SaveSpoonerScene => (
                "Save Object Spooner Scene (.json)",
                "Saved to menyooStuff/Spooner/<name>.json",
                format!("Metro Map #{}", self.spooner_scenes.len() + 1),
            ),
            TextPromptKind::SaveOutfit => (
                "Save Wardrobe Outfit (.json)",
                "Saved to menyooStuff/Outfits/<name>.json",
                format!("Vice Outfit #{}", self.saved_outfits.len() + 1),
            ),
            TextPromptKind::CustomPlate => (
                "Custom License Plate Tag (Max 8 Chars)",
                "Persisted with Saved Custom Vehicles (e.g. VICE6, MENYOO)",
                self.veh_plate_text.clone(),
            ),
            TextPromptKind::ApplyOutfitById => (
                "Apply Outfit by Numeric ID / Hash",
                "Enter outfit index (e.g. 15 or #60), hex hash (0x9859C3DD), or name",
                format!("{}", self.active_outfit_idx),
            ),
            TextPromptKind::OutfitSearch => (
                "Search Wardrobe Outfits",
                "Filter outfits by name, index (#15), or hex hash (Enter = Apply)",
                self.outfit_search.clone(),
            ),
            TextPromptKind::SkinSearch => (
                "Search Playable Ped Skins",
                "Filter skins by name or hex hash (leave empty to show all)",
                self.skin_search.clone(),
            ),
            TextPromptKind::CustomSkinHash => (
                "Become Skin by Hash / Name",
                "Enter 64-bit hex hash (0x...) or name from the live ped catalog",
                String::new(),
            ),
            TextPromptKind::WaypointCoords => (
                "Drop Map Waypoint at X, Y",
                "Enter X, Y (or X, Y, Z) e.g. 1420, -1840",
                self.world
                    .waypoint_xyz
                    .or(self.world.player_xyz)
                    .map_or_else(|| "0.0, 0.0".into(), |[x, y, _]| format!("{x:.1}, {y:.1}")),
            ),
            TextPromptKind::WaypointFavName => (
                "Save Active Waypoint to Favourites.ini",
                "Enter bookmark name for your current map waypoint",
                format!("Waypoint #{}", self.favourite_coords.len() + 1),
            ),
            TextPromptKind::AnimalSearch => (
                "Search Playable Animals",
                "Filter animals by name, species, or hex hash (e.g. dog, gator, shark, eagle)",
                self.animal_search.clone(),
            ),
            TextPromptKind::WardrobeItemSearch => (
                "Search Hair, Beards & Clothing",
                "Filter by item name, slot, gender, or hex hash (e.g. hawaiian, mohawk, shirt)",
                self.wardrobe_item_search.clone(),
            ),
            TextPromptKind::AnimSearch => (
                "Search Animation Clips",
                "Filter animations by name, category, or hex hash (e.g. dance, pole, sit, hands)",
                self.anim_search.clone(),
            ),
            TextPromptKind::SavePartPreset => (
                "Save Wardrobe Parts Preset (.json)",
                "Saves copied/inspected clothing parts to menyooStuff/saved_outfits.json",
                format!("Part Set #{}", self.saved_part_presets.len() + 1),
            ),
        };
        self.text_prompt = Some(TextPrompt {
            kind,
            title: title.into(),
            hint: hint.into(),
            buffer: initial,
        });
        BRIDGE.text_prompt_active.store(true, Ordering::Release);
        BRIDGE.overlay_active.store(true, Ordering::Release);
        self.dirty = true;
    }

    /// Processes keyboard typing while a `TextPrompt` modal is active.
    pub fn handle_text_input(
        &mut self,
        ch: Option<char>,
        backspace: bool,
        confirm: bool,
        cancel: bool,
    ) {
        if cancel {
            self.text_prompt = None;
            BRIDGE.text_prompt_active.store(false, Ordering::Release);
            sound::play(MenuSound::Back);
            self.dirty = true;
            return;
        }
        if confirm {
            if let Some(prompt) = self.text_prompt.take() {
                BRIDGE.text_prompt_active.store(false, Ordering::Release);
                self.commit_text_prompt(prompt);
                self.dirty = true;
            }
            return;
        }
        if let Some(p) = self.text_prompt.as_mut() {
            if backspace {
                if p.buffer.pop().is_some() {
                    sound::play(MenuSound::NavLeftRight);
                    self.dirty = true;
                }
            } else if let Some(c) = ch
                && p.buffer.len() < 48
            {
                p.buffer.push(c);
                sound::play(MenuSound::NavUpDown);
                self.dirty = true;
            }
        }
    }

    fn commit_text_prompt(&mut self, prompt: TextPrompt) {
        let val = prompt.buffer.trim();
        match prompt.kind {
            TextPromptKind::VehicleSearch => {
                self.vehicle_search = val.to_owned();
                self.rebuild_veh_filter();
                self.current_op = 0;
                self.clamp_selection(true);
                sound::play(MenuSound::Select);
                self.push_toast(
                    "Vehicle Search",
                    "Filter Updated",
                    if val.is_empty() { "Showing all vehicles." } else { val },
                    Duration::from_secs(3),
                    false,
                );
            }
            TextPromptKind::WeaponSearch => {
                self.weapon_search = val.to_owned();
                self.rebuild_wep_filter();
                self.current_op = 0;
                self.clamp_selection(true);
                sound::play(MenuSound::Select);
                self.push_toast(
                    "Weapon Search",
                    "Filter Updated",
                    if val.is_empty() { "Showing all weapons." } else { val },
                    Duration::from_secs(3),
                    false,
                );
            }
            TextPromptKind::PropSearch => {
                self.prop_search = val.to_owned();
                self.current_op = 0;
                self.clamp_selection(true);
                sound::play(MenuSound::Select);
                self.push_toast(
                    "Spooner Search",
                    "Filter Updated",
                    if val.is_empty() { "Showing all props." } else { val },
                    Duration::from_secs(3),
                    false,
                );
            }
            TextPromptKind::PedSearch => {
                self.ped_search = val.to_owned();
                self.rebuild_ped_filter();
                self.current_op = 0;
                self.clamp_selection(true);
                sound::play(MenuSound::Select);
                self.push_toast(
                    "Ped Search",
                    "Filter Updated",
                    if val.is_empty() { "Showing all peds." } else { val },
                    Duration::from_secs(3),
                    false,
                );
            }
            TextPromptKind::SpawnHash64 => {
                let hex = val.strip_prefix("0x").or_else(|| val.strip_prefix("0X")).unwrap_or(val);
                if let Ok(h) = u64::from_str_radix(hex, 16) {
                    if hook::enqueue(MainThreadCmd::SpawnVehicleHash64 {
                        hash64: h,
                        keep_prev: self.cfg.keep_spawned_vehicles,
                        warp_inside: self.cfg.spawn_inside_vehicle,
                    }) {
                        sound::play(MenuSound::Select);
                        self.push_toast("", "", &format!("Special delivery from Apex Customs: 0x{h:016X}"), Duration::from_secs(3), true);
                    } else {
                        sound::play(MenuSound::Error);
                        self.push_toast("Vehicle Spawner", "Hook Off", "Enable Main-Thread Hook in RVA Inspector first.", Duration::from_secs(4), false);
                    }
                } else {
                    sound::play(MenuSound::Error);
                    self.push_toast("Vehicle Spawner", "Invalid Hash", "Use 64-bit hex like 0x1122334455667788.", Duration::from_secs(3), false);
                }
            }
            TextPromptKind::SpoonerPropHash64 => {
                let hex = val.strip_prefix("0x").or_else(|| val.strip_prefix("0X")).unwrap_or(val);
                if let Ok(h) = u64::from_str_radix(hex, 16) {
                    if hook::enqueue(MainThreadCmd::SpoonerSpawnProp {
                        hash64: h,
                        dynamic: self.spooner_dynamic,
                        invincible: self.spooner_invincible,
                    }) {
                        sound::play(MenuSound::Select);
                        self.push_toast("Object Spooner", "LIVE Prop", &format!("Streaming & placing prop 0x{h:016X}"), Duration::from_secs(3), true);
                    } else {
                        sound::play(MenuSound::Error);
                        self.push_toast("Object Spooner", "Hook Off", "Enable Main-Thread Hook in RVA Inspector first.", Duration::from_secs(4), false);
                    }
                } else {
                    sound::play(MenuSound::Error);
                    self.push_toast("Object Spooner", "Invalid Hash", "Enter a 64-bit hex model hash.", Duration::from_secs(3), false);
                }
            }
            TextPromptKind::CustomCoords => {
                let nums: Vec<f32> = val
                    .split(|c: char| c == ',' || c.is_whitespace())
                    .filter(|s| !s.is_empty())
                    .filter_map(|s| s.parse::<f32>().ok())
                    .collect();
                if let [x, y, z] = nums[..] && x.is_finite() && y.is_finite() && z.is_finite() {
                    self.custom_coords = [x, y, z];
                    sound::play(MenuSound::Select);
                    self.push_toast("Menyoo Teleport", "Coordinates Set", &format!("{x:.1}, {y:.1}, {z:.1}"), Duration::from_secs(3), false);
                } else {
                    sound::play(MenuSound::Error);
                    self.push_toast("Menyoo Teleport", "Parse Error", "Enter 3 numbers: X, Y, Z", Duration::from_secs(3), false);
                }
            }
            TextPromptKind::FavouriteName => {
                if !val.is_empty() {
                    self.favourite_coords.push(SavedCoord {
                        name: val.to_owned(),
                        coords: self.custom_coords,
                    });
                    let _ = trainer::save_favourites(&self.stuff_dir, &self.favourite_coords);
                    sound::play(MenuSound::Select);
                    self.push_toast("Favourites.ini", "Bookmark Saved", val, Duration::from_secs(3), true);
                }
            }
            TextPromptKind::SaveCustomTheme => {
                match trainer::save_custom_theme(&self.stuff_dir, val, &self.cfg) {
                    Ok(()) => {
                        self.custom_themes = trainer::list_custom_themes(&self.stuff_dir);
                        sound::play(MenuSound::Select);
                        self.push_toast("Menyoo Themes", "Saved Custom Theme", val, Duration::from_secs(4), true);
                    }
                    Err(_) => sound::play(MenuSound::Error),
                }
            }
            TextPromptKind::SaveCustomVehicle => {
                let cur_veh = self.world.current_veh_ptr;
                let live_hash = if cur_veh > 0x10000
                    && let Some(mi) = trainer::safe_read::<u64>((cur_veh + 0x20) as usize)
                    && mi > 0x10000
                {
                    trainer::safe_read::<u64>((mi + 0x60) as usize).unwrap_or(0)
                } else {
                    self.live_vehicles
                        .first()
                        .map(|v| v.hash64)
                        .or_else(|| self.rvas.builtin_vehicles.first().map(|v| v.hash64))
                        .unwrap_or(0)
                };
                let neon_mask = u8::from(self.veh_neon_channels[0])
                    | (u8::from(self.veh_neon_channels[1]) << 1)
                    | (u8::from(self.veh_neon_channels[2]) << 2)
                    | (u8::from(self.veh_neon_channels[3]) << 3);
                let preset = trainer::SavedCustomVehicle {
                    name: val.to_owned(),
                    hash64: live_hash,
                    primary_rgb: self.veh_custom_rgb,
                    secondary_rgb: self.veh_sec_rgb,
                    mod_kit: self.veh_mod_kit,
                    dirt_level: self.veh_dirt_level,
                    invincible: self.veh_invincible,
                    power_mult: self.veh_power_mult,
                    plate_text: self.veh_plate_text.clone(),
                    neon_channels: if neon_mask != 0 { neon_mask } else if self.veh_neon_enabled { 0x0F } else { 0 },
                    extras_mask: self.veh_extras_mask,
                    gloss: self.veh_gloss,
                    livery: self.veh_livery,
                    fuel_rate: self.veh_fuel_rate,
                };
                match trainer::save_custom_vehicle(&self.stuff_dir, &preset) {
                    Ok(()) => {
                        self.saved_vehicles = trainer::list_saved_vehicles(&self.stuff_dir);
                        sound::play(MenuSound::Select);
                        self.push_toast("Apex Customs", "Saved Vehicle", val, Duration::from_secs(4), true);
                    }
                    Err(_) => sound::play(MenuSound::Error),
                }
            }
            TextPromptKind::SaveSpoonerScene => {
                let scene = hook::export_spooner_scene(val, &self.rvas);
                let count = scene.entities.len();
                match trainer::save_spooner_scene(&self.stuff_dir, &scene) {
                    Ok(()) => {
                        self.spooner_scenes = trainer::list_spooner_scenes(&self.stuff_dir);
                        sound::play(MenuSound::Select);
                        self.push_toast(
                            "Object Spooner",
                            "Scene Saved",
                            &format!("Saved \"{val}\" ({count} entities) to menyooStuff/Spooner/"),
                            Duration::from_secs(4),
                            true,
                        );
                    }
                    Err(_) => sound::play(MenuSound::Error),
                }
            }
            TextPromptKind::SaveOutfit => {
                let outfit_handle = self
                    .live_outfits
                    .get(self.active_outfit_idx)
                    .map_or(0, |o| o.handle);
                let outfit = trainer::SavedOutfit {
                    name: val.to_owned(),
                    seed: self.wardrobe_seed,
                    outfit_handle,
                };
                match trainer::save_outfit(&self.stuff_dir, &outfit) {
                    Ok(()) => {
                        self.saved_outfits = trainer::list_saved_outfits(&self.stuff_dir);
                        sound::play(MenuSound::Select);
                        self.push_toast(
                            "Wardrobe",
                            "Outfit Saved",
                            &format!("Saved \"{val}\" (Seed #{}) to menyooStuff/Outfits/", self.wardrobe_seed),
                            Duration::from_secs(4),
                            true,
                        );
                    }
                    Err(_) => sound::play(MenuSound::Error),
                }
            }
            TextPromptKind::CustomPlate => {
                let clean: String = val
                    .chars()
                    .filter(|c| c.is_ascii_alphanumeric() || *c == ' ' || *c == '-')
                    .take(8)
                    .collect::<String>()
                    .to_ascii_uppercase();
                if !clean.is_empty() {
                    self.veh_plate_text = clean.clone();
                    sound::play(MenuSound::Select);
                    self.push_toast("Apex Customs", "Saved Build Plate Label", &format!("Saved build label set to \"{clean}\" (stored in Saved Vehicles JSON)!"), Duration::from_secs(3), true);
                }
            }
            TextPromptKind::ApplyOutfitById => {
                if let Some((matched_idx, hash32)) =
                    trainer::resolve_outfit_id_input(val, &self.live_outfits)
                {
                    if let Some(idx) = matched_idx {
                        self.active_outfit_idx = idx;
                    }
                    if hook::enqueue(MainThreadCmd::ApplyPedOutfitHandle(hash32)) {
                        sound::play(MenuSound::Select);
                        let desc = if let Some(idx) = matched_idx {
                            format!("Applied Outfit #{idx} (0x{hash32:08X})!")
                        } else {
                            format!("Applied Outfit Hash 0x{hash32:08X}!")
                        };
                        self.push_toast("Wardrobe ID", "Outfit Applied", &desc, Duration::from_secs(3), true);
                    } else {
                        sound::play(MenuSound::Error);
                    }
                } else {
                    sound::play(MenuSound::Error);
                    self.push_toast(
                        "Wardrobe ID",
                        "Invalid Outfit ID",
                        "Enter a numeric ID (0..N-1), hex hash (0x...), or outfit name.",
                        Duration::from_secs(4),
                        false,
                    );
                }
            }
            TextPromptKind::OutfitSearch => {
                self.outfit_search = val.to_owned();
                self.rebuild_outfit_filter();
                self.current_op = 0;
                self.clamp_selection(true);
                sound::play(MenuSound::Select);
                self.push_toast(
                    "Outfit Search",
                    "Filter Updated",
                    if val.is_empty() { "Showing all outfits." } else { val },
                    Duration::from_secs(3),
                    false,
                );
            }
            TextPromptKind::SkinSearch => {
                self.skin_search = val.to_owned();
                self.rebuild_skin_filter();
                self.current_op = 0;
                self.clamp_selection(true);
                sound::play(MenuSound::Select);
            }
            TextPromptKind::CustomSkinHash => {
                let s = val.trim();
                let resolved = if let Some(hex) = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
                    u64::from_str_radix(hex.trim(), 16).ok().map(|h| (h, format!("0x{h:016X}")))
                } else {
                    let lo = s.to_ascii_lowercase();
                    self.live_peds
                        .iter()
                        .find(|p| {
                            p.display_name.to_ascii_lowercase().contains(&lo)
                                || (!p.model_name.is_empty()
                                    && p.model_name.to_ascii_lowercase().contains(&lo))
                                || p.name.to_ascii_lowercase().contains(&lo)
                        })
                        .map(|p| (p.hash64, p.name.clone()))
                };
                if let Some((hash64, label)) = resolved
                    && hash64 != 0
                {
                    if hook::enqueue(MainThreadCmd::SetPlayerSkinHash64(hash64)) {
                        self.active_skin_label = label.clone();
                        sound::play(MenuSound::Select);
                        self.push_toast(
                            "Skin Changer",
                            "Swapping Skin...",
                            &format!("Streaming & becoming {label}!"),
                            Duration::from_secs(4),
                            true,
                        );
                    } else {
                        sound::play(MenuSound::Error);
                    }
                } else {
                    sound::play(MenuSound::Error);
                    self.push_toast(
                        "Skin Changer",
                        "Skin Not Found",
                        "No matching live ped found (enter 0xHASH64 or a scanned ped name).",
                        Duration::from_secs(4),
                        false,
                    );
                }
            }
            TextPromptKind::WaypointCoords => {
                let nums: Vec<f32> = val
                    .split(|c: char| c == ',' || c.is_whitespace())
                    .filter(|s| !s.is_empty())
                    .filter_map(|s| s.parse::<f32>().ok())
                    .collect();
                let parsed = match nums[..] {
                    [x, y] if x.is_finite() && y.is_finite() => Some([x, y, 0.0]),
                    [x, y, z] if x.is_finite() && y.is_finite() && z.is_finite() => Some([x, y, z]),
                    _ => None,
                };
                if let Some(pos) = parsed {
                    if hook::enqueue(MainThreadCmd::SetNewWaypoint(pos)) {
                        sound::play(MenuSound::Select);
                        self.push_toast(
                            "Waypoint Manager",
                            "Waypoint Dropped",
                            &format!("Plotted map pin at ({:.0}, {:.0}) — press F6 to teleport!", pos[0], pos[1]),
                            Duration::from_secs(4),
                            true,
                        );
                    } else {
                        sound::play(MenuSound::Error);
                    }
                } else {
                    sound::play(MenuSound::Error);
                    self.push_toast(
                        "Waypoint Manager",
                        "Parse Error",
                        "Enter 2 or 3 numbers: X, Y (e.g. 1420, -1840)",
                        Duration::from_secs(3),
                        false,
                    );
                }
            }
            TextPromptKind::WaypointFavName => {
                if !val.is_empty() {
                    let base = BRIDGE.title_image_base.load(Ordering::Relaxed);
                    if let Some((wp, _)) = trainer::read_active_waypoint(base, &self.rvas) {
                        let z = trainer::resolve_safe_waypoint_z(base, &self.rvas, wp, 25.0);
                        self.favourite_coords.push(SavedCoord {
                            name: val.to_owned(),
                            coords: [wp[0], wp[1], z],
                        });
                        let _ = trainer::save_favourites(&self.stuff_dir, &self.favourite_coords);
                        sound::play(MenuSound::Select);
                        self.push_toast("Favourites.ini", "Waypoint Saved", val, Duration::from_secs(3), true);
                    } else {
                        sound::play(MenuSound::Error);
                        self.push_toast(
                            "Waypoint Manager",
                            "No Active Waypoint",
                            "Drop a map waypoint first before saving it to Favourites.",
                            Duration::from_secs(3),
                            false,
                        );
                    }
                }
            }
            TextPromptKind::AnimalSearch => {
                self.animal_search = val.to_owned();
                self.rebuild_animal_filter();
                self.current_op = 0;
                self.clamp_selection(true);
                sound::play(MenuSound::Select);
            }
            TextPromptKind::WardrobeItemSearch => {
                self.wardrobe_item_search = val.to_owned();
                self.rebuild_wardrobe_item_filter();
                self.current_op = 0;
                self.clamp_selection(true);
                sound::play(MenuSound::Select);
            }
            TextPromptKind::AnimSearch => {
                self.anim_search = val.to_owned();
                self.rebuild_anim_filter();
                self.current_op = 0;
                self.clamp_selection(true);
                sound::play(MenuSound::Select);
            }
            TextPromptKind::SavePartPreset => {
                if !val.is_empty() {
                    let (mp_type, parts) = if !self.part_clipboard.is_empty() {
                        (self.part_clipboard_mp_type, self.part_clipboard.clone())
                    } else {
                        hook::inspected_metaped_parts()
                    };
                    if parts.is_empty() {
                        sound::play(MenuSound::Error);
                        self.push_toast(
                            "Part Saver",
                            "No Parts Copied",
                            "Inspect or Copy a ped's clothes first before saving a preset.",
                            Duration::from_secs(3),
                            false,
                        );
                    } else {
                        let preset = trainer::SavedWardrobePartPreset {
                            name: val.to_owned(),
                            mp_type,
                            parts,
                        };
                        if let Ok(updated) = trainer::save_part_preset(&self.stuff_dir, preset) {
                            self.saved_part_presets = updated;
                            sound::play(MenuSound::Select);
                            self.push_toast(
                                "Part Saver",
                                "Preset Saved",
                                &format!("Saved '{val}' to menyooStuff/saved_outfits.json!"),
                                Duration::from_secs(3),
                                true,
                            );
                        }
                    }
                }
            }
        }
    }

    /// Quick hotkeys usable even while Menyoo is closed (`Alt+H/B/V/T`).
    pub fn run_quick_hotkey(&mut self, code: u8) {
        if !self.cfg.quick_hotkeys {
            return;
        }
        let proxy = crate::is_proxy_mode();
        let has_trainer = !proxy || hook::is_installed();
        match code {
            0 if has_trainer => {
                // Alt+H: Instant Heal + Repair Vehicle!
                self.execute(Action::ReplenishPlayer, 0);
            }
            1 if !proxy => {
                // Alt+B: Toggle Bullet Time (0.35x <-> 1.00x)
                if (self.timescale - 1.0).abs() < 0.05 {
                    self.timescale = self.bullet_time_scale;
                    self.sync_bridge();
                    self.push_toast("Quick Hotkey (Alt+B)", "Bullet Time ON", &format!("{:.2}x Speed", self.timescale), Duration::from_secs(2), false);
                } else {
                    self.timescale = 1.0;
                    self.sync_bridge();
                    self.push_toast("Quick Hotkey (Alt+B)", "Bullet Time OFF", "1.00x Real-Time", Duration::from_secs(2), false);
                }
                sound::play(MenuSound::Select);
            }
            2 => {
                // Alt+V: Cycle Vision Hax Shader (100% universal across all DX12 games!)
                let next = (self.cfg.vision_preset + 1) % VISION_PRESETS.len();
                self.execute(Action::SelectVisionPreset(next), 0);
                sound::play(MenuSound::NavLeftRight);
            }
            3 if has_trainer => {
                // Alt+T: Teleport Forward +5m
                self.execute(Action::TeleportForward, 0);
                sound::play(MenuSound::Select);
            }
            _ => return,
        }
        self.dirty = true;
    }

    /// Handles classic Menyoo Mouse Support (`Menu::bit_mouse`) in `1920x1080` canvas coords.
    pub fn handle_mouse(
        &mut self,
        cx: i32,
        cy: i32,
        left_click: bool,
        right_click: bool,
        wheel_delta: i32,
    ) {
        if !self.is_open || !self.cfg.mouse_support {
            return;
        }
        if wheel_delta > 0 {
            self.nav_up(false);
        } else if wheel_delta < 0 {
            self.nav_down(false);
        }
        if right_click {
            self.nav_back(false);
            return;
        }

        let items = self.build_items();
        let total = items.len();
        if total == 0 {
            return;
        }
        let menu_w = 384i32;
        let menu_x = ((0.06 + self.cfg.menu_pos_x) * 1920.0).round() as i32;
        let list_y = ((0.159 + self.cfg.menu_pos_y) * 1080.0).round() as i32;
        let row_h = 38i32;

        let cur_1 = self.current_op + 1;
        let start_idx = if total <= MENU_MAXOP || cur_1 < MENU_SCROLLOP {
            0
        } else if cur_1 > total.saturating_sub(MENU_BETOP) {
            total.saturating_sub(MENU_MAXOP)
        } else {
            cur_1 - MENU_SCROLLOP
        };
        let end_idx = (start_idx + MENU_MAXOP).min(total);
        let vis_count = (end_idx - start_idx) as i32;

        if cx < menu_x || cx >= menu_x + menu_w || cy < list_y || cy >= list_y + vis_count * row_h {
            return;
        }
        let vis_i = ((cy - list_y) / row_h) as usize;
        let idx = start_idx + vis_i;
        if idx >= total || items[idx].is_break {
            return;
        }
        // Hovering selects a row only when the pointer moves (or clicks): a pointer resting over
        // the panel (hidden, with a controller in hand) otherwise pulled the selection back to
        // its row on every poll, so D-pad / arrow presses flickered between two rows.
        let far = |a: i32, b: i32| (i64::from(a) - i64::from(b)).abs() > 2;
        let moved = far(cx, self.last_mouse.0) || far(cy, self.last_mouse.1);
        self.last_mouse = (cx, cy);
        if !moved && !left_click {
            return;
        }
        if self.current_op != idx {
            self.current_op = idx;
            sound::play(MenuSound::NavUpDown);
            self.dirty = true;
        }
        if left_click {
            if matches!(items[idx].right, ItemRight::Slider { adjustable: true, .. }) {
                let dir = if cx < menu_x + menu_w - 75 { -1 } else { 1 };
                self.nav_left_right(dir, false);
            } else {
                self.nav_select(false);
            }
        }
    }

    pub fn push_toast(
        &mut self,
        sender: &str,
        subtitle: &str,
        body: &str,
        duration: Duration,
        play_chime: bool,
    ) {
        if !self.cfg.show_notifications {
            return;
        }
        if self.toasts.len() >= 3 {
            self.toasts.remove(0);
        }
        self.toasts.push(FeedToast {
            sender: sender.to_owned(),
            subtitle: subtitle.to_owned(),
            body: body.to_owned(),
            created_at: Instant::now(),
            duration,
        });
        if play_chime {
            sound::play(MenuSound::TextArrive);
        }
        BRIDGE.overlay_active.store(true, Ordering::Release);
        self.dirty = true;
    }

    pub fn has_visible_hud(&self) -> bool {
        self.is_open
            || self.spooner_mode
            || self.text_prompt.is_some()
            || !self.toasts.is_empty()
            || self.cfg.display_fps
            || self.cfg.display_telemetry
            || self.cfg.display_clock
            || self.cfg.display_analogue_clock
            || self.cfg.display_speedo
            || self.cfg.display_compass
            || self.cfg.display_xyzh
            || self.cfg.cinematic_bars
            || self.cfg.uptime_badge
            || self.cfg.crosshair_style != 0
    }

    /// Periodic animation tick (rainbow fader, toast expiration, world poll, speedo/heading, auto-save).
    pub fn tick_animations(&mut self, now: Instant) {
        let before = self.toasts.len();
        self.toasts.retain(|t| t.alpha(now) > 0.005);
        if self.toasts.len() != before || !self.toasts.is_empty() {
            self.dirty = true;
        }

        // Poll read-only live world telemetry (~8 Hz when speedo/compass/xyzh active, ~4 Hz otherwise).
        let need_world = self.is_open
            || self.cfg.display_telemetry
            || self.cfg.display_speedo
            || self.cfg.display_compass
            || self.cfg.display_xyzh
            || self.cfg.display_clock
            || self.cfg.display_analogue_clock;
        let poll_ms = if self.cfg.display_speedo || self.cfg.display_compass || self.cfg.display_xyzh {
            120
        } else {
            250
        };
        if need_world && now.duration_since(self.last_world_poll) >= Duration::from_millis(poll_ms) {
            self.last_world_poll = now;
            let base = BRIDGE.title_image_base.load(Ordering::Relaxed);
            if base != 0 && self.rvas.loaded {
                let mut w = trainer::poll_world_telemetry(base, &self.rvas);
                if let Some(pos) = w.player_xyz {
                    if let Some((prev, pt)) = self.prev_world_xyz {
                        let dt = now.duration_since(pt).as_secs_f32();
                        if dt > 0.02 && dt < 2.0 {
                            let dx = pos[0] - prev[0];
                            let dy = pos[1] - prev[1];
                            let dist = dx.hypot(dy);
                            if dist < 250.0 {
                                let raw_mps = dist / dt;
                                w.speed_mps = self.world.speed_mps * 0.45 + raw_mps * 0.55;
                                if w.forward_xy.is_none() {
                                    if dist > 0.15 {
                                        w.heading_deg = (dx.atan2(dy).to_degrees()).rem_euclid(360.0);
                                    } else {
                                        w.heading_deg = self.world.heading_deg;
                                    }
                                }
                            } else {
                                w.speed_mps = 0.0;
                                if w.forward_xy.is_none() {
                                    w.heading_deg = self.world.heading_deg;
                                }
                            }
                        } else {
                            w.speed_mps = self.world.speed_mps;
                            if w.forward_xy.is_none() {
                                w.heading_deg = self.world.heading_deg;
                            }
                        }
                    }
                    self.prev_world_xyz = Some((pos, now));
                }
                if let Some((h, m, _)) = w.clock_hms
                    && !self.time_sync_system
                {
                    self.time_hour = h;
                    self.time_minute = m;
                }
                self.time_paused = w.clock_paused;
                self.world = w;
                let hook_ready = hook::is_installed() && hook::tick_count() >= 15;
                let allow_initial_scan = !hook::auto_install_env() || hook_ready;
                if w.ped_ptr != 0
                    && ((allow_initial_scan && !self.live_vehicles_scanned)
                        || (hook_ready && !self.live_vehicles_named))
                {
                    self.live_vehicles_named = hook_ready;
                    self.rescan_live_vehicles(true);
                }
                if w.ped_ptr != 0 && allow_initial_scan && !self.live_props_scanned {
                    self.rescan_live_props(true);
                }
                if w.ped_ptr != 0 && allow_initial_scan && !self.live_peds_scanned {
                    self.rescan_live_peds(true);
                }
                if !self.live_weathers_scanned {
                    self.rescan_live_weathers(true);
                }
                if w.ped_ptr != 0
                    && ((allow_initial_scan && !self.live_weapons_scanned)
                        || (hook_ready && !self.live_weapons_named))
                {
                    self.live_weapons_named = hook_ready;
                    self.rescan_live_weapons(true, false);
                }
                if w.ped_ptr != 0 && hook_ready && !self.live_attachments_scanned {
                    self.rescan_live_attachments(true);
                }
                let swap_seq = hook::player_skin_swap_seq();
                if swap_seq != self.seen_skin_swap_seq && w.ped_ptr != 0 && hook_ready {
                    self.seen_skin_swap_seq = swap_seq;
                    self.active_outfit_idx = 0;
                    self.live_outfits_scanned = false;
                }
                if w.ped_ptr != 0 && hook_ready && !self.live_outfits_scanned {
                    self.rescan_live_outfits(true);
                }
                let auto_wp_n = hook::auto_wp_teleports_count();
                if auto_wp_n != self.seen_auto_wp_count {
                    self.seen_auto_wp_count = auto_wp_n;
                    sound::play(MenuSound::Select);
                    self.push_toast(
                        "Auto-Teleport",
                        "Warped To Waypoint",
                        "Automatically warped safely to your new map waypoint!",
                        Duration::from_secs(3),
                        true,
                    );
                }
                self.dirty = true;
            }
        }

        // Periodic live Sync With System Time (every 5 seconds while enabled!)
        if self.time_sync_system && now.duration_since(self.last_clock_sync) >= Duration::from_secs(5) {
            self.last_clock_sync = now;
            let (h, m, s) = local_hms();
            self.time_hour = h;
            self.time_minute = m;
            self.push_live_clock_time(h, m, s);
        }

        if self.cfg.display_analogue_clock
            || self.cfg.display_speedo
            || self.cfg.display_compass
            || self.cfg.display_xyzh
            || self.spooner_mode
            || self.text_prompt.is_some()
        {
            self.dirty = true;
        }

        BRIDGE
            .overlay_active
            .store(self.has_visible_hud(), Ordering::Release);

        // Authentic Menyoo 20 ms Rainbow Fader (`TickRainbowFader` in Routine.cpp).
        if self.cfg.rainbow_mode
            && self.is_open
            && now.duration_since(self.last_rainbow_tick) >= Duration::from_millis(20)
        {
            self.last_rainbow_tick = now;
            self.rainbow_hue = (self.rainbow_hue + 1.8) % 360.0;
            let (r, g, b) = hsv_to_rgb(self.rainbow_hue, 0.92, 1.0);
            self.cfg.titlebox.r = r;
            self.cfg.titlebox.g = g;
            self.cfg.titlebox.b = b;
            self.dirty = true;
        }

        // Glare sweep animation while open + globe enabled (~25 Hz refresh).
        if self.is_open && self.cfg.titlebox_globe {
            self.dirty = true;
        }
        // Live FPS/Telemetry/Clock HUD updates.
        if self.cfg.display_fps || self.cfg.display_telemetry || self.cfg.display_clock {
            self.dirty = true;
        }
        // Periodic config sync every 30s (matching `TickMenyooConfig` in Routine.cpp).
        if self.cfg.sync_with_config
            && now.duration_since(self.last_auto_save) >= Duration::from_secs(30)
        {
            self.last_auto_save = now;
            let _ = self.cfg.save(&self.stuff_dir);
        }
    }

    pub fn toggle_open(&mut self, via_controller: bool) {
        self.using_controller = via_controller;
        if self.is_open {
            self.close_menu();
        } else {
            self.open_menu();
        }
    }

    pub fn open_menu(&mut self) {
        self.is_open = true;
        self.current_sub = self.looc_sub;
        if self.current_sub == SubmenuId::MainMenu {
            self.current_op = 0;
        }
        self.clamp_selection(true);
        sound::play(MenuSound::FocusIn);
        if !self.first_open_done {
            self.first_open_done = true;
            // Exact MAFINS Routine.cpp line 94 homage with a cheeky Sandbox Engine PC joke!
            self.push_toast(
                "",
                "",
                "Menyoo DX12 Overlay — Pure-Rust DirectX 12 Mod Menu",
                Duration::from_secs(7),
                true,
            );
        }
        self.sync_bridge();
        self.dirty = true;
    }

    pub fn close_menu(&mut self) {
        self.looc_sub = self.current_sub;
        self.is_open = false;
        sound::play(MenuSound::Back);
        self.sync_bridge();
        self.dirty = true;
    }

    pub fn nav_up(&mut self, via_controller: bool) {
        self.using_controller = via_controller;
        let items = self.build_items();
        if items.is_empty() {
            return;
        }
        let n = items.len();
        for _ in 0..n {
            if self.current_op == 0 {
                self.current_op = n - 1;
            } else {
                self.current_op -= 1;
            }
            if !items[self.current_op].is_break {
                break;
            }
        }
        sound::play(MenuSound::NavUpDown);
        self.dirty = true;
    }

    pub fn nav_down(&mut self, via_controller: bool) {
        self.using_controller = via_controller;
        let items = self.build_items();
        if items.is_empty() {
            return;
        }
        let n = items.len();
        for _ in 0..n {
            self.current_op = (self.current_op + 1) % n;
            if !items[self.current_op].is_break {
                break;
            }
        }
        sound::play(MenuSound::NavUpDown);
        self.dirty = true;
    }

    pub fn nav_back(&mut self, via_controller: bool) {
        self.using_controller = via_controller;
        if let Some((prev_sub, prev_op, prev_section)) = self.stack.pop() {
            self.current_sub = prev_sub;
            self.current_op = prev_op;
            self.section = prev_section;
            self.clamp_selection(true);
            sound::play(MenuSound::Back);
            self.dirty = true;
        } else {
            self.close_menu();
        }
    }

    pub fn nav_select(&mut self, via_controller: bool) {
        self.using_controller = via_controller;
        let items = self.build_items();
        let Some(item) = items.get(self.current_op) else {
            return;
        };
        if item.is_break {
            return;
        }
        let action = item.action;
        if matches!(action, Action::None) {
            sound::play(MenuSound::Error);
            return;
        }
        if !matches!(action, Action::TestSound(_)) {
            sound::play(MenuSound::Select);
        }
        self.execute(action, 0);
        self.dirty = true;
    }

    pub fn nav_left_right(&mut self, dir: i32, via_controller: bool) {
        self.using_controller = via_controller;
        let items = self.build_items();
        let Some(item) = items.get(self.current_op) else {
            return;
        };
        if !matches!(item.right, ItemRight::Slider { adjustable: true, .. }) {
            return;
        }
        sound::play(MenuSound::NavLeftRight);
        self.execute(item.action, dir);
        self.dirty = true;
    }

    fn enter_sub(&mut self, next: SubmenuId) {
        if self.stack.len() < 100 {
            self.stack.push((self.current_sub, self.current_op, self.section));
        }
        self.current_sub = next;
        self.current_op = 0;
        self.section = None;
        if next == SubmenuId::CashEditor {
            let _ = hook::enqueue(MainThreadCmd::RefreshCashBalances);
        }
        self.clamp_selection(true);
    }

    /// Opens section `k` of the current page as a sub-page; Back returns to the page.
    fn enter_section(&mut self, k: u16) {
        if self.stack.len() < 100 {
            self.stack.push((self.current_sub, self.current_op, self.section));
        }
        self.section = Some(k);
        self.current_op = 0;
        self.clamp_selection(true);
    }

    fn clamp_selection(&mut self, forward: bool) {
        let items = self.build_items();
        if items.is_empty() {
            self.current_op = 0;
            return;
        }
        if self.current_op >= items.len() {
            self.current_op = items.len() - 1;
        }
        if items[self.current_op].is_break {
            let n = items.len();
            for _ in 0..n {
                self.current_op = if forward {
                    (self.current_op + 1) % n
                } else if self.current_op == 0 {
                    n - 1
                } else {
                    self.current_op - 1
                };
                if !items[self.current_op].is_break {
                    break;
                }
            }
        }
    }

    pub fn current_title(&self) -> String {
        if let Some(title) = self.open_section_title() {
            return title;
        }
        match self.current_sub {
            SubmenuId::MainMenu => "MENYOO".into(),
            SubmenuId::Players => "Players".into(),
            SubmenuId::PlayerOptions => "Player Options".into(),
            SubmenuId::SurvivalCores => "Survival & Cores".into(),
            SubmenuId::CashEditor => "Cash & Bank".into(),
            SubmenuId::WardrobeOutfits => "Wardrobe & Outfits".into(),
            SubmenuId::WardrobePartTransfer => "Wardrobe Part Transfer".into(),
            SubmenuId::WardrobeItemsBrowser => "Hair, Beards & Shirts".into(),
            SubmenuId::PlayerModelChanger => "Skin / Model Changer".into(),
            SubmenuId::PlayAsAnimals => "Play As Animals".into(),
            SubmenuId::PlayerBodyPhysique => "Body, Fat & Muscle".into(),
            SubmenuId::PlayerAnimations => "Animations & Stances".into(),
            SubmenuId::AnimationPlayer => "Animation Player".into(),
            SubmenuId::PlayerProofs => "Damage Proofs".into(),
            SubmenuId::PedSpawner => "Peds, Squad & AI".into(),
            SubmenuId::PlayerControls => "First-Person & Camera".into(),
            SubmenuId::VehicleOptions => "Vehicle Options".into(),
            SubmenuId::VehicleTechSystems => "Vehicle Tech Systems".into(),
            SubmenuId::VehicleSpawner => "Vehicle Spawner".into(),
            SubmenuId::VehicleCustoms => "Menyoo Customs".into(),
            SubmenuId::VehicleExtras => "Extras (1-13) & Neon".into(),
            SubmenuId::VehicleDoors => "Vehicle Doors".into(),
            SubmenuId::SavedVehicles => "Saved Vehicles".into(),
            SubmenuId::TeleportOptions => "Teleport & Waypoints".into(),
            SubmenuId::WaypointManager => "Waypoint Manager & GPS".into(),
            SubmenuId::WaypointLandmarks => "Drop Waypoint: Landmarks".into(),
            SubmenuId::WaypointFavourites => "Drop Waypoint: Favourites".into(),
            SubmenuId::TeleportMetro => "Metro Landmarks".into(),
            SubmenuId::TeleportCustomCoords => "Custom Coordinates".into(),
            SubmenuId::TeleportFavourites => "Favourites".into(),
            SubmenuId::WeaponOptions => "Weapon Options".into(),
            SubmenuId::WeaponAttachments => "Weapon Attachments".into(),
            SubmenuId::GravityGun => "Gravity Gun".into(),
            SubmenuId::VehicleLaunchGun => "Vehicle Launch Gun".into(),
            SubmenuId::WeatherLighting => "Weather Options".into(),
            SubmenuId::WeatherTint => "Ambient Tint RGB".into(),
            SubmenuId::TimeOptions => "Time Options".into(),
            SubmenuId::ObjectSpooner => "Object Spooner".into(),
            SubmenuId::SpoonerDatabase => "Spooner Entity DB".into(),
            SubmenuId::SpoonerSettings => "Spooner Settings".into(),
            SubmenuId::SpoonerScenes => "Saved Spooner Scenes".into(),
            SubmenuId::MiscOptions => "Misc Options".into(),
            SubmenuId::WaterSeaLevel => "Water & Sea Level".into(),
            SubmenuId::ZombieApocalypse => "Zombie Apocalypse".into(),
            SubmenuId::StudioPresets => "Studio Presets".into(),
            SubmenuId::VisionHax => "Vision Hax".into(),
            SubmenuId::HudOptions => "HUD Options".into(),
            SubmenuId::EngineTools => "Host Tools".into(),
            SubmenuId::MemoryScanner => "Memory Scanner".into(),
            SubmenuId::RvaInspector => "RVA Inspector".into(),
            SubmenuId::Settings => "Settings".into(),
            SubmenuId::SettingsThemes => "Themes".into(),
            SubmenuId::SettingsColours => "Menu Colours".into(),
            SubmenuId::SettingsColourEdit(t) => format!("Set {}", t.title()),
            SubmenuId::SettingsFonts => "Menu Fonts".into(),
            SubmenuId::SettingsFontEdit(t) => t.title().into(),
            SubmenuId::SettingsMenuPos => "Menu Position".into(),
            SubmenuId::SettingsSound => "Sound Settings".into(),
            SubmenuId::SettingsFreeCamBinds => "FreeCam Keybinds".into(),
        }
    }

    /// The item list shown for the active submenu: the page as `build_page_items` lays it out,
    /// or, when the page is longer than one screen and has two or more `---Section---` headers,
    /// its folded form. Folded, the page lists what stands above its first header and then one
    /// entry per section; an entry opens that section's rows as a sub-page (`self.section`).
    /// Every reader of the list (navigation, mouse, renderers) goes through here, so indices
    /// agree. `section_folders = false` in the INI (Settings -> Section Subcategories) gives
    /// the one long page back.
    pub fn build_items(&self) -> Vec<MenuItem> {
        let page = self.build_page_items();
        if !self.folds_now() {
            return page;
        }
        fold_sections(page, self.section)
    }

    /// Folding is on, and the page is not showing the matches of its own search filter (those
    /// stay one list, whatever sections they come from).
    fn folds_now(&self) -> bool {
        let search = match self.current_sub {
            SubmenuId::VehicleSpawner => &self.vehicle_search,
            SubmenuId::WeaponOptions => &self.weapon_search,
            SubmenuId::ObjectSpooner => &self.prop_search,
            SubmenuId::PedSpawner => &self.ped_search,
            SubmenuId::PlayerModelChanger => &self.skin_search,
            SubmenuId::PlayAsAnimals => &self.animal_search,
            SubmenuId::WardrobeItemsBrowser => &self.wardrobe_item_search,
            SubmenuId::AnimationPlayer => &self.anim_search,
            SubmenuId::WardrobeOutfits => &self.outfit_search,
            _ => return self.cfg.section_folders,
        };
        self.cfg.section_folders && search.trim().is_empty()
    }

    /// The title of the open section, when the current page is folded and one is open.
    fn open_section_title(&self) -> Option<String> {
        let k = usize::from(self.section?);
        if !self.folds_now() {
            return None;
        }
        let page = self.build_page_items();
        let headers = section_headers(&page);
        if !page_folds(&page, &headers) {
            return None;
        }
        headers.get(k).map(|&i| section_title(&page[i].label).to_owned())
    }

    /// Builds the full item list for the active submenu (1:1 MAFINS MenyooSP structure!).
    pub fn build_page_items(&self) -> Vec<MenuItem> {
        let mut items = Vec::with_capacity(24);
        let proxy = crate::is_proxy_mode();
        let has_trainer = !proxy || hook::is_installed();
        match self.current_sub {
            // Exact 1:1 original `MainMenu.cpp` order when game trainer hooks are active;
            // clean zero-dead-button Universal DX12 menu on any other DX12 game!
            SubmenuId::MainMenu => {
                if has_trainer {
                    items.push(MenuItem::submenu("Players", SubmenuId::Players, "Active session & hardware status", true));
                    items.push(MenuItem::submenu("Player Options", SubmenuId::PlayerOptions, "God Mode, Invisibility, Seatbelt, Ignored, Wanted, No-Clip & Super Run", true));
                    items.push(MenuItem::submenu("Vehicle Options", SubmenuId::VehicleOptions, "All-Vehicles Spawner, Rainbow/RGB Customs, Seatbelt, Horn Boost & Fly", true));
                    items.push(MenuItem::submenu("Teleport & Waypoints", SubmenuId::TeleportOptions, "Waypoint Teleport [F6], Auto-TP, Waypoint Manager [Shift+F6], Landmarks & XYZ", true));
                    items.push(MenuItem::submenu("Weapon Options", SubmenuId::WeaponOptions, "Balanced Loadout, Weapon Browser, Infinite Ammo, No Reload & Explosive", true));
                    items.push(MenuItem::submenu("Weather Options", SubmenuId::WeatherLighting, if proxy { "Live world weather presets" } else { "Engine weather, real-time ambient GI & SSAO" }, true));
                    items.push(MenuItem::submenu("Time Options", SubmenuId::TimeOptions, if proxy { "Live world clock, sunrise/sunset presets & clock HUD" } else { "World clock, Game speed, bullet time & clock HUD" }, true));
                    items.push(MenuItem::submenu("Object Spooner", SubmenuId::ObjectSpooner, "LIVE world prop spawner, move/rotate/freeze/god-mode & deletion", true));
                    items.push(MenuItem::submenu("Misc Options", SubmenuId::MiscOptions, "Meteor Shower, Studio Presets, Vision Hax, Population Density & Tools", true));
                    items.push(MenuItem::submenu("Settings", SubmenuId::Settings, "Themes, colours, fonts, sounds & INI config", true));
                } else {
                    items.push(MenuItem::submenu("Vision Hax (GPU Shaders)", SubmenuId::VisionHax, "16 live DirectX 12 HLSL screen filters + Exposure, Contrast & Saturation", true));
                    items.push(MenuItem::submenu("HUD & Crosshair Options", SubmenuId::HudOptions, "Live FPS, VRAM/RAM Telemetry Bar, Clocks, Letterbox & Crosshairs", true));
                    items.push(MenuItem::submenu("Live Memory Scanner", SubmenuId::MemoryScanner, "Scan & edit Float32/Int32 values live in any DX12 game's RAM", true));
                    items.push(MenuItem::submenu("DX12 Tools & Frame Cap", SubmenuId::EngineTools, "Universal FPS Cap, PNG Screenshot, Hot-Reload & Live GPU/RAM Stats", true));
                    items.push(MenuItem::submenu("Settings & Themes", SubmenuId::Settings, "16 Themes, custom colours, fonts, position, sounds & INI config", true));
                    items.push(MenuItem::submenu("Session & Game Info", SubmenuId::Players, "Universal Mode — drop menyooStuff/rvas.json next to your runner .exe to unlock Teleport, Waypoints & Trainer tabs", true));
                }
            }

            SubmenuId::Players => {
                let base = BRIDGE.title_image_base.load(Ordering::Relaxed);
                let pad = BRIDGE.pad_connected.load(Ordering::Relaxed);
                let mode_str = if !proxy {
                    "Integrated Host"
                } else if has_trainer {
                    "DX12 Proxy + Live Trainer"
                } else {
                    "Universal DX12 Overlay"
                };
                items.push(MenuItem::tag("Overlay Mode", mode_str.into(), "Active Menyoo DX12 attachment mode", true));
                items.push(MenuItem::tag("Input Mode", if pad { "Gamepad Pad + KB/M" } else { "PC Keyboard & Mouse" }.into(), "Detected active input controller", true));
                items.push(MenuItem::tag("Process Image Base", if base != 0 { format!("0x{base:X}") } else { "Preview Mode".into() }, "Mapped virtual base address for scanner / hooks", true));
                items.push(MenuItem::tag("Presented Frames", format!("{}", BRIDGE.frame_count.load(Ordering::Relaxed)), "Live frames presented through DX12 swapchain", true));
                if has_trainer {
                    items.push(MenuItem::sep("---Live World (rvas.json)---"));
                    let xyz_str = self.world.player_xyz.map_or_else(
                        || if base == 0 { "Preview Mode".into() } else { "Waiting for ped".into() },
                        |[x, y, z]| format!("{x:.1}, {y:.1}, {z:.1}"),
                    );
                    items.push(MenuItem::tag("Player XYZ", xyz_str, "Live CPed position read via hot-reloadable rvas.json", true));
                    let clk_str = self.world.clock_hms.map_or_else(
                        || format!("{:02}:{:02} (Preview)", self.time_hour, self.time_minute),
                        |(h, m, s)| format!("{h:02}:{m:02}:{s:02}{}", if self.world.clock_paused { " [PAUSED]" } else { "" }),
                    );
                    items.push(MenuItem::tag("World Clock", clk_str, "Live g_Clock world time read from RAM", true));
                    items.push(MenuItem::tag("World Pools", format!("Peds {}/{}  Vehs {}/{}", self.world.peds_active, self.world.peds_max, self.world.vehs_active, self.world.vehs_max), "Active ped & vehicle pool occupancy", true));
                }
                items.push(MenuItem::tag("RVA Trainer Map", if has_trainer && self.rvas.loaded { format!("{} RVAs (Ctrl+F7)", self.rvas.populated_count()) } else { "None (Universal Mode)".into() }, "Drop a matching menyooStuff/rvas.json to unlock game trainer tabs", true));
                items.push(MenuItem::tag("Menyoo Version", concat!("v", env!("CARGO_PKG_VERSION"), " Universal DX12").into(), "Pure-Rust DirectX 12 Overlay, Vision Hax & Trainer", true));
            }

            SubmenuId::PlayerOptions => {
                items.push(MenuItem::submenu("Skin / Model Changer", SubmenuId::PlayerModelChanger, "Play as ANY live ped skin/model + Permanent Gameplay & Cutscene Skin Override!", true));
                items.push(MenuItem::submenu("Play As Animals", SubmenuId::PlayAsAnimals, "Play as 261 live dogs, gators, sharks, birds & wildlife + Fur Variation & Flight Boost!", true));
                items.push(MenuItem::submenu("Body, Fat & Muscle", SubmenuId::PlayerBodyPhysique, "Live Body Fat, Muscle / Brawniness, Body Scale/Height & Physique Presets!", true));
                items.push(MenuItem::submenu("Wardrobe & Saved Outfits", SubmenuId::WardrobeOutfits, "Apply outfits by Numeric ID / Hash, browse all live MetaPed outfits & save presets!", true));
                items.push(MenuItem::submenu("Survival & Cores", SubmenuId::SurvivalCores, "Survival Cores, Metabolism, Special Ability, Heat Shield, Witnesses & Flags!", true));
                items.push(MenuItem::submenu("Cash / Wallet & Bank", SubmenuId::CashEditor, "Read live Story Mode Wallet & Bank balances & add cash (CURRENCY_CASH)", true));
                items.push(MenuItem::submenu("Animations, Stances & Carry", SubmenuId::PlayerAnimations, "World Scenarios, Hands Up, Guard, Crouch, Prone, Restrain & Body Carry!", true));
                items.push(MenuItem::submenu("First-Person & Camera", SubmenuId::PlayerControls, "True First-Person Mode (On-Foot & Vehicle POV), Photo/Drone FreeCam & Live FOV!", true));
                items.push(MenuItem::submenu("Damage Proofs", SubmenuId::PlayerProofs, "Toggle individual Bullet, Fire, Collision, Melee, Explosion & Projectile proofs", true));
                items.push(MenuItem::submenu("Peds, Pets & Bodyguards", SubmenuId::PedSpawner, "Armed Defenders/Attackers, Pet Companion, Animal Riding & Train Warp!", true));
                items.push(MenuItem::sep("---Main-Thread Cheats---"));
                items.push(MenuItem::option("Replenish Player", Action::ReplenishPlayer, "Calls built-in Cheat #2 (Health + Armor + Stamina + Vehicle Repair)", true));
                items.push(MenuItem::option("Max All Player Stats", Action::MaxAllPlayerStats, "Maxes Health, Armor, Survival Cores, Stamina, Special Bar & Combat Flags!", true));
                items.push(MenuItem::toggle("Invincibility (God Mode)", self.player_invincible, Action::TogglePlayerInvincible, "True native DPF_NotDamagedByAnything + health & armor replenish", true));
                items.push(MenuItem::toggle("Infinite Stamina", self.player_inf_stamina, Action::ToggleInfStamina, "Continuously replenishes player stamina & health silently", true));
                items.push(MenuItem::toggle("Never Wanted", self.player_never_wanted, Action::ToggleNeverWanted, "Clears & locks Metro PD wanted level at 0 stars", true));
                items.push(MenuItem::slider("Wanted Level (6-Star Scale)", format!("{} / 6", self.player_wanted_level), Action::AdjustWantedLevel, "True 6-Star Metro Wanted Scale (0 - 6, uncapped max_wanted_level)!", true));
                items.push(MenuItem::option("Wipe All Crime Heat & ID", Action::WipeAllCrimeHeat, "Clears wanted stars, vehicle plate heat, hot-area timer & bounty!", true));
                items.push(MenuItem::toggle("First-Person Mode", self.first_person_mode, Action::ToggleFirstPerson, "True First-Person POV on foot & inside vehicles (tune height/FOV in First-Person & Camera!)", true));
                items.push(MenuItem::toggle("Photo / Drone Cam (Detached)", self.detached_cam_mode, Action::ToggleDetachedCam, "Detaches ONLY the camera to fly freely while your character stays posed!", true));
                items.push(MenuItem::toggle("FreeCam (No-Clip Flight)", self.freecam_enabled, Action::ToggleFreeCam, "3D camera-aligned flight (customize binds in FreeCam Keybinds!)", true));
                items.push(MenuItem::slider("No-Clip Flight Speed", format!("{:.2}x", self.noclip_speed), Action::AdjustNoclipSpeed, "Adjust FreeCam/No-Clip flight speed (0.25x - 5.00x)", true));
                items.push(MenuItem::submenu("FreeCam Keybinds", SubmenuId::SettingsFreeCamBinds, "Customize Forward/Back/Left/Right/Up/Down/Turbo/Toggle keys & AZERTY presets", true));
                items.push(MenuItem::sep("---Superpowers & Scale (LIVE)---"));
                items.push(MenuItem::option("Orbital Strike At Crosshair", Action::OrbitalStrikeAtCrosshair, "Drops a 5-stage sky-to-ground orbital beam directly on your crosshair target!", true));
                items.push(MenuItem::option("Hulk Ground Slam Now", Action::HulkGroundSlamNow, "Blasts a 44m radial shockwave + perimeter impact ring launching cars & NPCs skyward!", true));
                items.push(MenuItem::toggle("Hulk Slam Hotkey (Space+E / LB+X)", self.hulk_slam_loop, Action::ToggleHulkSlamLoop, "Press Space+E or LB+X on foot anytime to unleash a Hulk Ground Slam!", true));
                items.push(MenuItem::toggle("Grapple / Web Pull (Hold G / LB+RB)", self.grapple_pull_mode, Action::ToggleGrapplePull, "Hold G or LB+RB to zip/swing rapidly along your crosshair vector!", true));
                items.push(MenuItem::toggle("Breathe Fire (Hold F / RB)", self.player_breathe_fire, Action::ToggleBreatheFire, "Classic Menyoo dragon breath: hold F or Gamepad RB on foot to breathe flame streams!", true));
                items.push(MenuItem::toggle("Ghost Rider Mode", self.player_ghost_rider, Action::ToggleGhostRider, "Flaming player aura & blazing rear wheel trail when driving!", true));
                items.push(MenuItem::toggle("Player Forcefield Aura", self.player_forcefield, Action::TogglePlayerForcefield, "Continuously repels nearby NPCs & vehicles radially outward!", true));
                items.push(MenuItem::toggle("PTFX Hand Flame Trails", self.player_hand_flame_ptfx, Action::ToggleHandFlamePtfx, "Twin flame particle trails streaming from both hands!", true));
                items.push(MenuItem::slider("Player Scale (Tiny..Giant)", format!("{:.2}x", self.player_scale), Action::AdjustPlayerScale, "Live CPed 3D basis scale (0.45x Tiny - 2.00x Giant)!", true));
                items.push(MenuItem::slider("Player Opacity (Alpha)", format!("{}", self.player_alpha), Action::AdjustPlayerAlpha, "Live SetEntityAlpha transparency (0 Invisible - 255 Solid)!", true));
                items.push(MenuItem::option("Ignite Self (Flame Burst)", Action::IgniteSelfOrNearby(false), "Spawns a flame burst on local player (God Mode recommended!)", true));
                items.push(MenuItem::option("Ignite Nearby Enemies", Action::IgniteSelfOrNearby(true), "Ignites up to 8 nearby hostile NPCs within 32m!", true));
                items.push(MenuItem::option("Sky-Launch + Parachute (+180m)", Action::SkyLaunchParachute, "Warps +180m into the sky with controlled forward glide impulse!", true));
                items.push(MenuItem::toggle("Parachute Glide Mode", self.player_parachute_glide, Action::ToggleParachuteGlide, "Smooth controlled aerodynamic glide whenever airborne above 20m!", true));
                items.push(MenuItem::toggle("Scuba / Deep Dive Mode", self.player_scuba_dive, Action::ToggleScubaDive, "Unlimited underwater breath + W underwater jet propulsion!", true));
                items.push(MenuItem::sep("---Abilities, Wardrobe & Physics---"));
                items.push(MenuItem::toggle("Super Run (Shift+W / LS+A)", self.player_super_run, Action::ToggleSuperRun, "Hold W+Shift or Left Stick + A on foot for superhuman Metro sprint boost", true));
                items.push(MenuItem::toggle("Super Jump", self.player_super_jump, Action::ToggleSuperJump, "Sets native PLAYER_RESET_FLAG_SUPER_JUMP_ON every frame", true));
                items.push(MenuItem::toggle("No Ragdoll", self.player_no_ragdoll, Action::ToggleNoRagdoll, "Disables ped ragdoll flag bit on CPed component", true));
                items.push(MenuItem::toggle("Invisibility", self.player_invisible, Action::TogglePlayerInvisible, "LIVE native SetEntityAlpha(0) / ResetEntityAlpha on local player ped!", true));
                items.push(MenuItem::toggle("Seatbelt", self.player_seatbelt, Action::ToggleSeatbelt, "LIVE CPedScriptConfigFlags + in-vehicle anti-eject / anti-ragdoll!", true));
                items.push(MenuItem::toggle("Ignored By Everyone", self.player_ignored, Action::ToggleIgnored, "LIVE SetPoliceIgnorePlayer + SetEveryoneIgnorePlayer + ped AI flags!", true));
                items.push(MenuItem::toggle("Auto-Clean", self.player_auto_clean, Action::ToggleAutoClean, "Continuously cleans dirt and damage decals", true));
                items.push(MenuItem::option("Randomize Wardrobe", Action::RandomizeWardrobe, "LIVE native SetPedRandomVariation on local player ped!", true));
                items.push(MenuItem::option("Skyfall Launch (+26 m/s)", Action::ForcePlayerSkyfall, "Unfreezes & launches player skyward for instant skydiving!", true));
                items.push(MenuItem::option("Clone Player (Defender Twin)", Action::ClonePlayerPed(1), "Spawns an armed invincible twin of your player ped who fights for you!", true));
                items.push(MenuItem::option("Clone Player (Evil Attacker)", Action::ClonePlayerPed(2), "Spawns an armed hostile clone of your player ped who attacks you!", true));
                items.push(MenuItem::option("Force Ragdoll / Trip", Action::ForcePlayerRagdoll, "Unfreezes & triggers a brief ragdoll tumble on local player ped!", true));
                items.push(MenuItem::option("Use Nearest World Scenario", Action::UseNearestScenario, "Native TASK_USE_NEAREST_SCENARIO_TO_POS (sit on bench, lean, ATM, prop)!", true));
                items.push(MenuItem::toggle("Drunk Mode (Stagger Sway)", self.player_drunk_mode, Action::ToggleDrunkMode, "Classic Menyoo staggered walking weave while on foot!", true));
                items.push(MenuItem::toggle("Super Swim + Inf Breath", self.player_super_swim, Action::ToggleSuperSwim, "Hold Shift + W in water for turbo torpedo swim & zero drowning!", true));
                items.push(MenuItem::option("Clear Player Tasks (Unstick)", Action::ClearPlayerTasks, "Immediately clears all active AI/animation tasks on local player ped!", true));
            }

            SubmenuId::SurvivalCores => {
                let d = hook::live_diag_snapshot();
                items.push(MenuItem::sep("---Sandbox Engine Cores, Stamina & Special---"));
                items.push(MenuItem::option("Replenish All Cores & Special", Action::ReplenishAllCores, "Refills Health, Armor, Hunger/Survival Cores, Metabolism, Stamina & Special Ability Bar!", true));
                items.push(MenuItem::toggle("Infinite Cores & Special Loop", self.player_inf_cores_special, Action::ToggleInfCoresSpecial, "Continuously locks Sandbox Engine survival cores, metabolism, stamina & special bar at 100%!", true));
                items.push(MenuItem::option("Clean Ped Blood & Dirt", Action::CleanPedDamage, "Clears blood splatters, mud & wound decals via native ped_clean_damage!", true));
                items.push(MenuItem::option("Clear Bounty & Regional Heat", Action::ClearBountyAndHeat, "Clears global bounty state, PCF_HasBounty flag & active wanted stars!", true));
                items.push(MenuItem::option("Wipe All Crime-ID & Vehicle Heat", Action::WipeAllCrimeHeat, "Full Metro crime wiper: clears stars, vehicle plate heat & hot-zone timers!", true));
                items.push(MenuItem::toggle("Infinite Eagle Eye / Focus", self.player_eagle_eye, Action::ToggleEagleEye, "Locks Sandbox Engine Special Ability / Eagle Eye focus bar & cores at 100%!", true));
                items.push(MenuItem::toggle("CCTV / Surveillance Shield", self.player_cctv_shield, Action::ToggleCctvStealthShield, "Shields player from security cameras, witnesses & crime recognition!", true));
                items.push(MenuItem::toggle("No Open-Carry Civilian Panic", self.player_no_open_carry_panic, Action::ToggleNoOpenCarryPanic, "Clears HasBrandishedWeapon so holding firearms never panics NPCs!", true));
                items.push(MenuItem::sep("---Regional Heat & Combat Flags---"));
                items.push(MenuItem::toggle("Heat Shield (No Witnesses)", self.player_no_witnesses, Action::ToggleNoWitnesses, "Stamps PCF_CantWitnessCrimes (113) on nearby NPCs + auto-intimidate (380)!", true));
                items.push(MenuItem::toggle("One-Shot Enemies (PCF 106)", self.player_one_shot_npcs, Action::ToggleOneShotNpcs, "Stamps PCF_OneShotWillKillPed (106) on nearby hostile & roaming NPCs!", true));
                items.push(MenuItem::toggle("Never Drown / Infinite Breath", self.player_never_drown, Action::ToggleNeverDrown, "Clears PCF_DrownsInWater (211) & PCF_DrownsInSinkingVehicle (213)!", true));
                items.push(MenuItem::toggle("Bulletproof Inside Vehicles", self.player_bulletproof_in_veh, Action::ToggleBulletproofInVeh, "Clears PCF_CanBeShotInVehicle (216) so gunfire cannot hit you while driving!", true));
                items.push(MenuItem::sep("---Sandbox Engine Realism & Ped Flags---"));
                items.push(MenuItem::toggle("Keep Engine On When Exiting", self.player_leave_engine_on, Action::TogglePedConfigFlag(72), "Sets PCF_LeaveEngineOnWhenExitingVehicles (72) for getaway readiness!", true));
                items.push(MenuItem::toggle("Disable Auto-Holster", self.player_no_auto_holster, Action::TogglePedConfigFlag(108), "Sets PCF_DisablePlayerAutoHolster (108) so your weapon stays drawn!", true));
                items.push(MenuItem::toggle("No Melee Knockout", self.player_no_melee_ko, Action::TogglePedConfigFlag(242), "Sets PCF_DisableMeleeKnockout (242) to never get KO'd in brawls!", true));
                items.push(MenuItem::toggle("Never Lose Hat / Props", self.player_keep_props, Action::TogglePedConfigFlag(310), "Clears PCF_CanLosePropsOnDamage (310) so hats & shades stay on!", true));
                items.push(MenuItem::toggle("Force Stealth Stance", self.player_stealth_stance, Action::TogglePedConfigFlag(123), "Sets PCF_RequestStealthMovement (123) for instant crouch-stealth!", true));
                items.push(MenuItem::toggle("Zero-G Floating Ragdoll", self.player_zero_g_ragdoll, Action::TogglePedConfigFlag(477), "Sets PCF_RagdollFloatsIndefinitely (477) for hilarious floating ragdolls!", true));
                items.push(MenuItem::sep("---Live Component Status---"));
                items.push(MenuItem::tag("Survival Cores Comp", if d.ped_cores_comp > 0x10000 { format!("0x{:X}", d.ped_cores_comp) } else { "Standby".into() }, "Live Sandbox Engine survival core component pointer", true));
                items.push(MenuItem::tag("Special Ability Comp", if d.ped_special_comp > 0x10000 { format!("0x{:X}", d.ped_special_comp) } else { "Standby".into() }, "Live Sandbox Engine special ability component pointer", true));
            }

            SubmenuId::CashEditor => {
                let d = hook::live_diag_snapshot();
                let fmt_dollars = |dollars: i64| -> String {
                    let sign = if dollars < 0 { "-" } else { "" };
                    let raw = dollars.unsigned_abs().to_string();
                    let mut out = String::with_capacity(raw.len() + raw.len() / 3 + 2);
                    for (i, ch) in raw.chars().rev().enumerate() {
                        if i > 0 && i % 3 == 0 {
                            out.push(',');
                        }
                        out.push(ch);
                    }
                    let formatted: String = out.chars().rev().collect();
                    format!("{sign}${formatted}")
                };
                items.push(MenuItem::sep("---Live Story Mode Balances---"));
                items.push(MenuItem::tag("Pocket Cash", fmt_dollars(d.cash_pocket), "Live Story Mode pocket CURRENCY_CASH balance (matches top-right HUD)", true));
                items.push(MenuItem::tag("Wallet Cash", fmt_dollars(d.cash_wallet), "Live Story Mode wallet + holding CURRENCY_CASH balance", true));
                items.push(MenuItem::tag("Bank Account", fmt_dollars(d.cash_bank), "Live Story Mode bank + safe CURRENCY_CASH balance", true));
                items.push(MenuItem::tag(
                    "Total Net Cash",
                    fmt_dollars(d.cash_wallet.saturating_add(d.cash_bank).saturating_add(d.cash_pocket)),
                    "Combined Pocket + Wallet + Bank currency balance",
                    true,
                ));
                items.push(MenuItem::option("Refresh Live Balances", Action::RefreshCashBalances, "Queries CInventory::GetCurrencyBalance on main simulation thread", true));
                items.push(MenuItem::sep("---Add Story Mode Cash (LIVE)---"));
                items.push(MenuItem::option("Add $1,000 Cash", Action::AddStoryCash { amount: 1_000, bank: false }, "Adds +$1,000 directly into live Story Mode CURRENCY_CASH inventory!", true));
                items.push(MenuItem::option("Add $10,000 Cash", Action::AddStoryCash { amount: 10_000, bank: false }, "Adds +$10,000 directly into live Story Mode CURRENCY_CASH inventory!", true));
                items.push(MenuItem::option("Add $100,000 Cash", Action::AddStoryCash { amount: 100_000, bank: false }, "Adds +$100,000 directly into live Story Mode CURRENCY_CASH inventory!", true));
                items.push(MenuItem::option("Add $1,000,000 Cash", Action::AddStoryCash { amount: 1_000_000, bank: false }, "Adds +$1,000,000 directly into live Story Mode CURRENCY_CASH inventory!", true));
                items.push(MenuItem::option("Add $10,000,000 Cash", Action::AddStoryCash { amount: 10_000_000, bank: false }, "Adds +$10,000,000 directly into live Story Mode CURRENCY_CASH inventory!", true));
                items.push(MenuItem::sep("---Direct Bank Deposits (LIVE)---"));
                items.push(MenuItem::option("Deposit $100,000 to Bank", Action::AddStoryCash { amount: 100_000, bank: true }, "Deposits +$100,000 directly into live Story Mode Bank account slot!", true));
                items.push(MenuItem::option("Deposit $1,000,000 to Bank", Action::AddStoryCash { amount: 1_000_000, bank: true }, "Deposits +$1,000,000 directly into live Story Mode Bank account slot!", true));
            }

            SubmenuId::WardrobeOutfits => {
                let ped_spec = PreviewSpec {
                    kind: PreviewKind::Ped,
                    title: format!("Outfit Reroll #{}", self.wardrobe_seed),
                    subtitle: "Native MetaPed & Variation Controls".into(),
                    badge: "WARDROBE".into(),
                    exact_slug: format!("outfit_seed_{}", self.wardrobe_seed),
                    hash_hex: String::new(),
                    category_slug: "metro_npc".into(),
                };
                items.push(MenuItem::sep("---Cross-Ped Parts, Hair & Shirts (LIVE)---"));
                items.push(MenuItem::submenu(
                    "Clothing Part Saver & Transfer",
                    SubmenuId::WardrobePartTransfer,
                    "Inspect, copy, save & transfer individual clothing parts across Player, Custom Skins & NPCs!",
                    true,
                ));
                items.push(MenuItem::submenu(
                    &format!("Hairstyles, Beards & Shirts ({})", self.wardrobe_items_catalog.len()),
                    SubmenuId::WardrobeItemsBrowser,
                    "Browse & equip individual hairstyles, beards, mustaches, Hawaiian/floral shirts & jackets!",
                    true,
                ));
                items.push(MenuItem::sep("---Quick Strip & Base Presets (LIVE)---"));
                items.push(MenuItem::option(
                    "Strip All Clothes (Player)",
                    Action::StripPlayerClothes,
                    "Dynamically removes all wearable MetaPed layers on BOTH protagonists & custom skins (keeps base body)!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Underwear Only Preset (Player)",
                    Action::ApplyPlayerUnderwearPreset,
                    "Applies the shared minimal underwear-only MetaPed preset for both protagonists!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Restore Default Outfit (Player)",
                    Action::RestoreDefaultOutfit,
                    "Restores default outfit preset (#000) cleanly!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Strip Clothes (Nearby World NPCs)",
                    Action::StripNearbyNpcsClothes,
                    "Strips removable wearable clothing off all nearby world NPCs within 80m via MetaPed batch strip!",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Continuous Strip World NPCs",
                    self.strip_world_npcs,
                    Action::ToggleStripWorldNpcs,
                    "Continuously strips wearable clothing off nearby world NPCs cleanly with zero frame hitch!",
                    true,
                ));
                items.push(MenuItem::sep(&format!("---Story Mode Outfits ({} Live)---", self.live_outfits.len())));
                let active_h = hook::active_outfit_handle();
                let active_id_lbl = if let Some(pos) =
                    self.live_outfits.iter().position(|o| active_h != 0 && o.handle == active_h)
                {
                    format!("#{pos} / {} (0x{active_h:08X})", self.live_outfits.len())
                } else if active_h != 0 {
                    format!("0x{active_h:08X}")
                } else if !self.live_outfits.is_empty() {
                    let cur = &self.live_outfits[self.active_outfit_idx % self.live_outfits.len()];
                    format!("#{} / {} (0x{:08X})", self.active_outfit_idx, self.live_outfits.len(), cur.handle)
                } else {
                    "Not Scanned".into()
                };
                items.push(MenuItem::tag("Active Outfit ID", active_id_lbl, "Currently worn MetaPed outfit numeric index & 32-bit hash", true));
                items.push(MenuItem::option(
                    "Apply Outfit by Numeric ID / Hash...",
                    Action::OpenTextPrompt(TextPromptKind::ApplyOutfitById),
                    "Type an exact outfit index (e.g. 15 or #60), hex hash (0x9859C3DD), or outfit name!",
                    true,
                ));
                let scan_o_lbl = if self.live_outfits.is_empty() {
                    "Scan Live Story Outfits (MetaPed)".into()
                } else {
                    format!("Rescan Story Outfits ({} Found)", self.live_outfits.len())
                };
                items.push(MenuItem::option(&scan_o_lbl, Action::ScanLiveOutfits, "Walks g_MetaPedOutfitStore to list all real outfits for your active character skin!", true));
                let osearch_lbl = if self.outfit_search.is_empty() {
                    "Search Outfits...".into()
                } else {
                    format!("Search: \"{}\"", self.outfit_search)
                };
                items.push(MenuItem::option(
                    &osearch_lbl,
                    Action::OpenTextPrompt(TextPromptKind::OutfitSearch),
                    "Filter live outfits by name, index (#15), or hex hash",
                    true,
                ));
                if !self.outfit_search.is_empty() {
                    items.push(MenuItem::option(
                        "Clear Outfit Search",
                        Action::ClearOutfitSearch,
                        "Show all scanned outfits",
                        true,
                    ));
                }
                if !self.live_outfits.is_empty() {
                    let cur_idx = self.active_outfit_idx % self.live_outfits.len();
                    let cur_o = &self.live_outfits[cur_idx];
                    items.push(MenuItem::slider(
                        "Outfit Numeric ID Stepper",
                        format!("#{cur_idx} / {} (0x{:08X})", self.live_outfits.len(), cur_o.handle),
                        Action::CycleLiveOutfit,
                        "Left/Right steps exact numeric outfit ID (#0..#N-1) & applies immediately live!",
                        true,
                    ));
                    let matched = self.filtered_outfit_indices.len();
                    if matched != self.live_outfits.len() {
                        items.push(MenuItem::sep(&format!(
                            "---Matched Outfits ({matched} / {})---",
                            self.live_outfits.len()
                        )));
                    }
                    for &idx in &self.filtered_outfit_indices {
                        let o = &self.live_outfits[idx];
                        let desc = if o.model_name.is_empty() {
                            format!(
                                "Apply live MetaPed outfit ID #{idx} (hash 0x{:08X}, preset #{})",
                                o.handle, o.preset_idx
                            )
                        } else {
                            format!(
                                "Apply {} [{}] (hash 0x{:08X}, preset #{})",
                                o.name, o.model_name, o.handle, o.preset_idx
                            )
                        };
                        let row_label = truncate_menu_label(&format!("#{idx:03} — {}", o.name), 36);
                        items.push(MenuItem::option(
                            &row_label,
                            Action::ApplyLiveOutfit(idx),
                            &desc,
                            true,
                        ));
                    }
                    if matched == 0 {
                        items.push(MenuItem::tag(
                            "No Outfits Match Search",
                            "0 Found".into(),
                            "Clear Outfit Search above to show all outfits.",
                            true,
                        ));
                    }
                }
                items.push(MenuItem::sep("---Variation Randomizer---"));
                items.push(MenuItem::option("Randomize Outfit (Full Reroll)", Action::RandomizeWardrobe, "Streams & applies a random valid Story Mode MetaPed outfit live on your character!", true).with_preview_spec(ped_spec.clone()));
                items.push(MenuItem::slider("Wardrobe Preset Index", format!("Preset #{}", self.wardrobe_seed), Action::AdjustWardrobeSeed, "Steps deterministically across live Story Mode MetaPed outfit presets!", true).with_preview_spec(ped_spec.clone()));
                items.push(MenuItem::option("Re-Apply Outfit Variation", Action::ApplyWardrobeSeed, "Applies the selected deterministic Story Mode MetaPed outfit preset live!", true).with_preview_spec(ped_spec));
                items.push(MenuItem::sep("---Quick Actions & Saved---"));
                items.push(MenuItem::option("Save Outfit Entry... (.json)", Action::OpenTextPrompt(TextPromptKind::SaveOutfit), "Saves current wardrobe mode entry to menyooStuff/Outfits/<name>.json", true));
                items.push(MenuItem::sep(&format!("---Saved Outfits ({})---", self.saved_outfits.len())));
                if self.saved_outfits.is_empty() {
                    items.push(MenuItem::tag("No Saved Outfits Yet", "Empty".into(), "Choose 'Save Outfit Entry...' above to build your wardrobe!", true));
                } else {
                    for (idx, name) in self.saved_outfits.iter().enumerate() {
                        items.push(MenuItem::option(
                            name,
                            Action::LoadSavedOutfit(idx),
                            "Loads & applies saved deterministic outfit from menyooStuff/Outfits/",
                            true,
                        ).with_preview_spec(PreviewSpec {
                            kind: PreviewKind::Ped,
                            title: name.clone(),
                            subtitle: "Saved Wardrobe Outfit".into(),
                            badge: "OUTFIT".into(),
                            exact_slug: slugify(name),
                            hash_hex: String::new(),
                            category_slug: "metro_npc".into(),
                        }));
                    }
                }
            }

            SubmenuId::PlayerModelChanger => {
                let w3 = hook::wave3_status();
                let filter_lbl = PED_CATEGORY_FILTERS[self.skin_filter_idx % PED_CATEGORY_FILTERS.len()];
                items.push(MenuItem::sep("---Active Player Skin---"));
                items.push(MenuItem::tag("Active Skin", self.active_skin_label.clone(), "Currently active playable ped model", true));
                items.push(MenuItem::toggle(
                    "Permanent Skin Override (Cutscenes)",
                    self.permanent_skin_enabled,
                    Action::TogglePermanentSkin,
                    "Pins your chosen skin across gameplay, respawns & cutscenes (Layer 1 watchdog + Layer 2 factory hook)!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Lock Current Skin Permanently",
                    Action::LockCurrentSkinPermanently,
                    "Locks whichever skin you are wearing right now as your persistent skin in menyooConfig.ini!",
                    true,
                ));
                if self.permanent_skin_enabled || self.permanent_skin_hash64 != 0 || w3.ped_factory_hook_installed {
                    items.push(MenuItem::option(
                        "Clear Permanent Skin & Restore",
                        Action::ClearPermanentSkin,
                        "Unhooks factory redirect, clears permanent override & swaps cleanly back to original protagonist!",
                        true,
                    ));
                }
                if hook::orig_player_skin_hash64() != 0 {
                    items.push(MenuItem::option(
                        "Restore Original Character",
                        Action::RestoreOriginalSkin,
                        "Swaps back cleanly to your original Story Mode protagonist!",
                        true,
                    ));
                }
                items.push(MenuItem::submenu(
                    "Current Skin Outfits & Clothing",
                    SubmenuId::WardrobeOutfits,
                    "Browse & apply clothing/outfits by ID or preset for whichever skin you are wearing!",
                    true,
                ));
                items.push(MenuItem::sep("---Browse & Swap Playable Skins---"));
                let search_lbl = if self.skin_search.is_empty() {
                    "Search Skins...".into()
                } else {
                    format!("Search: \"{}\"", self.skin_search)
                };
                items.push(MenuItem::option(&search_lbl, Action::OpenTextPrompt(TextPromptKind::SkinSearch), "Filter playable skins by display name, model name, or hex hash", true));
                if !self.skin_search.is_empty() {
                    items.push(MenuItem::option("Clear Skin Search", Action::ClearSkinSearch, "Show all scanned skins", true));
                }
                items.push(MenuItem::slider("Category Filter", filter_lbl.into(), Action::CycleSkinFilter, "Filter: All -> Named Only -> Story / Players -> NPCs -> Animals", true));
                let scan_lbl = if self.live_peds.is_empty() {
                    "Scan Live Playable Ped Skins".into()
                } else {
                    format!("Rescan Live Skins ({} Found)", self.live_peds.len())
                };
                items.push(MenuItem::option(&scan_lbl, Action::ScanLivePeds, "Scans all live ped models from the engine's model catalog!", true));
                items.push(MenuItem::option(
                    "Become Skin by Hash / Name...",
                    Action::OpenTextPrompt(TextPromptKind::CustomSkinHash),
                    "Enter a 64-bit hex model hash (0x...) or ped name to swap directly!",
                    true,
                ));
                if !self.live_peds.is_empty() {
                    let shown = self.filtered_skin_indices.len();
                    let header = if shown == self.live_peds.len() {
                        format!("---Playable Skins ({shown})---")
                    } else {
                        format!("---Playable Skins ({shown} / {})---", self.live_peds.len())
                    };
                    items.push(MenuItem::sep(&header));
                    for &idx in &self.filtered_skin_indices {
                        let p = &self.live_peds[idx];
                        let desc = if p.model_name.is_empty() {
                            format!(
                                "LIVE ChangePlayerPed swap into {} [{}] (0x{:016X})",
                                p.display_name,
                                p.category.label(),
                                p.hash64
                            )
                        } else {
                            format!(
                                "LIVE swap -> {} ({}, {}, 0x{:016X})",
                                p.display_name,
                                p.model_name,
                                p.category.label(),
                                p.hash64
                            )
                        };
                        let row_label = truncate_menu_label(&format!("Become: {}", p.name), 36);
                        items.push(MenuItem::option(
                            &row_label,
                            Action::BecomePlayerSkin(idx),
                            &desc,
                            true,
                        ));
                    }
                    if shown == 0 {
                        items.push(MenuItem::tag("No Skins Match Filter", "0 Found".into(), "Clear search or switch Category Filter above.", true));
                    }
                }
            }

            SubmenuId::PlayerBodyPhysique => {
                items.push(MenuItem::sep("---Live Fat, Muscle & Height---"));
                items.push(MenuItem::slider(
                    "Body Fat (Skinny..Heavy)",
                    format!("{:+.2}", self.body_fat),
                    Action::AdjustBodyFat,
                    "LIVE body fat / weight morph (-1.50 Ultra Skinny | 0.00 Normal | +1.00 Max Fat | +2.00 Super Fat)",
                    true,
                ));
                items.push(MenuItem::slider(
                    "Body Muscle (Lean..Jacked)",
                    format!("{:+.2}", self.body_muscle),
                    Action::AdjustBodyMuscle,
                    "LIVE muscle / brawniness morph (-0.50 Untoned | 0.00 Normal | +1.00 Ripped | +2.00 Hulk Muscle)",
                    true,
                ));
                items.push(MenuItem::slider(
                    "Body Height / Scale",
                    format!("{:.2}x", self.body_physique_scale),
                    Action::AdjustBodyPhysiqueScale,
                    "LIVE native metabolism physique scale (0.50x Mini - 1.00x Normal - 2.00x Giant)!",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Lock Fat/Muscle Across Outfits",
                    self.lock_body_physique,
                    Action::ToggleLockPhysique,
                    "Automatically re-applies your Fat, Muscle & Height whenever you change outfits!",
                    true,
                ));
                items.push(MenuItem::sep("---Quick Physique Presets---"));
                items.push(MenuItem::option("Preset: Skinny / Lean", Action::ApplyPhysiqueQuickPreset(0), "Fat -1.00 | Muscle 0.00 | Scale 1.00x", true));
                items.push(MenuItem::option("Preset: Athletic / Fit", Action::ApplyPhysiqueQuickPreset(1), "Fat -0.25 | Muscle +0.75 | Scale 1.00x", true));
                items.push(MenuItem::option("Preset: Shredded / Ripped", Action::ApplyPhysiqueQuickPreset(2), "Fat -0.75 | Muscle +1.25 | Scale 1.00x", true));
                items.push(MenuItem::option("Preset: Bodybuilder / Jacked", Action::ApplyPhysiqueQuickPreset(3), "Fat +0.20 | Muscle +1.60 | Scale 1.05x", true));
                items.push(MenuItem::option("Preset: Heavy / Max Fat", Action::ApplyPhysiqueQuickPreset(4), "Fat +1.40 | Muscle 0.00 | Scale 1.00x", true));
                items.push(MenuItem::option("Preset: Absolute Unit (Hulk)", Action::ApplyPhysiqueQuickPreset(5), "Fat +0.85 | Muscle +1.75 | Scale 1.25x", true));
                items.push(MenuItem::option("Reset Body to Default", Action::ResetBodyPhysique, "Resets Fat (0.00), Muscle (0.00) & Scale (1.00x) back to default!", true));
                items.push(MenuItem::sep("---Engine Body Build Presets (0-15)---"));
                items.push(MenuItem::slider(
                    "Native Body Build Preset",
                    format!("Build #{} / 16", self.body_preset_idx),
                    Action::CycleNativeBodyPreset,
                    "Steps across all 16 native engine body-morph presets from body_morph_table!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Apply Selected Engine Build",
                    Action::ApplyNativeBodyPreset,
                    "Applies the chosen native body-morph preset directly to your character!",
                    true,
                ));
            }

            SubmenuId::PlayerAnimations => {
                let carry_on = (hook::active_loop_mask_ex() & hook::LOOP_EX_CARRY_PED) != 0;
                items.push(MenuItem::sep("---Full In-Game Animation Player---"));
                items.push(MenuItem::submenu(
                    &format!("Animation Player ({} Clips)", self.anim_catalog.len()),
                    SubmenuId::AnimationPlayer,
                    "Browse & play dances, emotes, gestures, smoke/drink, fitness, sit/lean & surrender on Player or NPCs!",
                    true,
                ));
                items.push(MenuItem::sep("---World Scenarios & Emotes (LIVE)---"));
                items.push(MenuItem::option("Use Nearest World Scenario", Action::PlayerEmoteAction(0), "Native TASK_USE_NEAREST_SCENARIO_TO_POS with enter anim (sit, lean, ATM, prop)!", true));
                items.push(MenuItem::option("Hands Up / Surrender", Action::PlayerEmoteAction(1), "Native TASK_HANDS_UP (clean NULL facing + surrender pose)!", true));
                items.push(MenuItem::option("Alert / Guard Stance", Action::PlayerEmoteAction(2), "Native SET_PED_STANCE(Alert) tactical combat readiness posture!", true));
                items.push(MenuItem::option("Crouch Stance", Action::PlayerEmoteAction(3), "Native SET_PED_STANCE(Crouch) immediate crouch posture!", true));
                items.push(MenuItem::option("Low Stealth Crouch", Action::PlayerEmoteAction(7), "Native SET_PED_STANCE(LowStealth) low-profile stealth stance!", true));
                items.push(MenuItem::option("Prone / Low Crawl", Action::PlayerEmoteAction(4), "Native SET_PED_STANCE(Prone) authentic prone tactical crawl!", true));
                items.push(MenuItem::option("Cower / Take Cover", Action::PlayerEmoteAction(8), "Native TASK_COWER defensive crouch/duck animation!", true));
                items.push(MenuItem::option("Play Dead / Ragdoll Drop", Action::PlayerEmoteAction(5), "Native GIVE_PED_NM_MESSAGE relaxed ragdoll collapse in place!", true));
                items.push(MenuItem::option("Clear Tasks / Stand Up", Action::PlayerEmoteAction(6), "Resets stance to Standing & clears active tasks immediately!", true));
                items.push(MenuItem::sep("---Tactical Ped Actions (LIVE)---"));
                items.push(MenuItem::option("Restrain / Handcuff Nearest Ped", Action::RestrainNearestPed, "Hands up + native handcuffs + bound ankles on nearest NPC within 14m!", true));
                items.push(MenuItem::toggle("Body Carry Nearest Ped", carry_on, Action::ToggleCarryNearestPed, "Picks up / drops nearest NPC onto your shoulder!", true));
            }

            SubmenuId::PlayAsAnimals => {
                let w3 = hook::wave3_status();
                items.push(MenuItem::sep("---Animal Controls & Safeguards---"));
                items.push(MenuItem::tag(
                    "Active Animal / Skin",
                    truncate_menu_label(&self.active_skin_label, 22),
                    "Currently active player model (aquatic animals auto-enable dry-land damage proof!)",
                    true,
                ));
                if hook::orig_player_skin_hash64() != 0 {
                    items.push(MenuItem::option(
                        "Restore Original Character",
                        Action::RestoreOriginalSkin,
                        "Swaps cleanly back to your Story Mode protagonist!",
                        true,
                    ));
                }
                items.push(MenuItem::option(
                    "Random Fur / Scale Variation",
                    Action::RandomizePedVariation,
                    "Calls native SET_PED_RANDOM_VARIATION to cycle animal fur, scales, or feathers!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Teleport to Deep Ocean Water",
                    Action::TeleportToOcean,
                    "Warps straight into open offshore ocean water (ideal for sharks, dolphins & fish!)",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Bird Flight Boost (Spacebar)",
                    self.bird_flight_boost,
                    Action::ToggleBirdFlightBoost,
                    "Hold Spacebar / Jump on foot for gentle upward + forward flight lift when playing as birds!",
                    true,
                ));
                items.push(MenuItem::sep("---Browse Playable Animals---"));
                let search_lbl = if self.animal_search.is_empty() {
                    "Search Animals...".into()
                } else {
                    format!("Search: \"{}\"", self.animal_search)
                };
                items.push(MenuItem::option(
                    &search_lbl,
                    Action::OpenTextPrompt(TextPromptKind::AnimalSearch),
                    "Filter animals by species, name, or hex hash (dogs, gators, sharks, birds, wildlife)",
                    true,
                ));
                if !self.animal_search.is_empty() {
                    items.push(MenuItem::option(
                        "Clear Animal Search",
                        Action::ClearAnimalSearch,
                        "Show all discovered playable animals",
                        true,
                    ));
                }
                let scan_lbl = if self.live_peds.is_empty() {
                    "Scan Live Animal Models".into()
                } else {
                    format!("Rescan Animals ({} Found)", self.filtered_animal_indices.len())
                };
                items.push(MenuItem::option(
                    &scan_lbl,
                    Action::ScanLivePeds,
                    "Scans the live model table for all playable animal models!",
                    true,
                ));
                if !self.filtered_animal_indices.is_empty() {
                    items.push(MenuItem::sep(&format!(
                        "---Animals ({} | AnimalMode={})---",
                        self.filtered_animal_indices.len(),
                        if w3.is_animal_player { "ON" } else { "OFF" }
                    )));
                    for &idx in &self.filtered_animal_indices {
                        let p = &self.live_peds[idx];
                        let aq = is_aquatic_animal_name(&p.display_name, &p.model_name);
                        let row = truncate_menu_label(
                            &if aq {
                                format!("{} [Aquatic]", p.display_name)
                            } else {
                                p.display_name.clone()
                            },
                            36,
                        );
                        let desc = if p.model_name.is_empty() {
                            format!("Play as {} (0x{:016X})", p.display_name, p.hash64)
                        } else {
                            format!(
                                "Play as {} [{}] (0x{:016X}){}",
                                p.display_name,
                                p.model_name,
                                p.hash64,
                                if aq { " — Auto-Godmode Aquatic!" } else { "" }
                            )
                        };
                        items.push(MenuItem::option(
                            &row,
                            Action::BecomeAnimalSkin(idx),
                            &desc,
                            true,
                        ));
                    }
                } else if !self.live_peds.is_empty() {
                    items.push(MenuItem::tag(
                        "No Animals Match Search",
                        "0 Found".into(),
                        "Clear Animal Search above to browse all playable animals.",
                        true,
                    ));
                }
            }

            SubmenuId::WardrobePartTransfer => {
                let w3 = hook::wave3_status();
                let (inspected_mp, inspected) = hook::inspected_metaped_parts();
                let click_mode_lbl = if self.part_click_remove_mode {
                    "Remove Part"
                } else {
                    "Copy Single Part"
                };
                items.push(MenuItem::sep("---Inspect & Copy Clothes (LIVE)---"));
                items.push(MenuItem::option(
                    "Inspect Current Ped Clothes",
                    Action::InspectPedParts(false),
                    "Reads every live equipped MetaPed clothing/hair part from your current character!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Copy Nearest NPC's Clothes",
                    Action::InspectPedParts(true),
                    "Reads & copies every live equipped MetaPed clothing part from the nearest NPC (25m)!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Copy All Inspected -> Clipboard",
                    Action::CopyAllInspectedParts,
                    "Copies all currently inspected clothing parts into the Cross-Ped Transfer clipboard!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Save Clipboard Preset... (.json)",
                    Action::OpenTextPrompt(TextPromptKind::SavePartPreset),
                    "Saves copied/inspected clothing parts to menyooStuff/saved_outfits.json!",
                    true,
                ));
                items.push(MenuItem::sep("---Apply Cross-Ped Transfer---"));
                items.push(MenuItem::option(
                    &format!("Apply Clipboard -> Player ({})", self.part_clipboard.len()),
                    Action::ApplyClipboardParts(false),
                    "Streams & equips copied/saved clothing parts directly onto your current ped (skeleton-safe)!",
                    true,
                ));
                items.push(MenuItem::option(
                    &format!("Apply Clipboard -> Nearest NPC ({})", self.part_clipboard.len()),
                    Action::ApplyClipboardParts(true),
                    "Dresses the nearest live world NPC in your copied/saved clothing parts!",
                    true,
                ));
                items.push(MenuItem::tag(
                    "MetaPed Queue / Applied",
                    format!("Q:{} | OK:{} | Skip:{}", w3.metaped_queue_len, w3.metaped_applied_count, w3.metaped_rejected_count),
                    "Live async direct-equip streaming progress (incompatible gender parts safely skipped)",
                    true,
                ));
                items.push(MenuItem::slider(
                    "Part Row Click Action",
                    click_mode_lbl.into(),
                    Action::TogglePartClickMode,
                    "Choose whether selecting an inspected part below Copies it or Removes its category!",
                    true,
                ));
                if !inspected.is_empty() {
                    let g_lbl = if inspected_mp == 1 { "Female" } else { "Male" };
                    items.push(MenuItem::sep(&format!(
                        "---Inspected Parts ({} | {g_lbl})---",
                        inspected.len()
                    )));
                    for (idx, part) in inspected.iter().enumerate() {
                        let nice = crate::names::lookup_wardrobe_item(part.item_hash)
                            .map(|it| format!("[{}] {}", it.slot, it.name))
                            .unwrap_or_else(|| {
                                format!(
                                    "Item 0x{:08X} (Cat 0x{:08X})",
                                    part.item_hash, part.category_hash
                                )
                            });
                        let row = truncate_menu_label(&nice, 36);
                        let desc = format!(
                            "{} — Item 0x{:08X}, Cat 0x{:08X} (Mode: {click_mode_lbl})",
                            nice, part.item_hash, part.category_hash
                        );
                        items.push(MenuItem::option(
                            &row,
                            Action::InteractInspectedPart(idx),
                            &desc,
                            true,
                        ));
                    }
                }
                if !self.saved_part_presets.is_empty() {
                    items.push(MenuItem::sep(&format!(
                        "---Saved Part Presets ({})---",
                        self.saved_part_presets.len()
                    )));
                    for (idx, preset) in self.saved_part_presets.iter().enumerate() {
                        let row = truncate_menu_label(
                            &format!("{} ({} parts)", preset.name, preset.parts.len()),
                            36,
                        );
                        items.push(MenuItem::option(
                            &row,
                            Action::ApplySavedPartPreset(idx),
                            "Loads preset into clipboard & equips onto Target Ped (Player/NPC)!",
                            true,
                        ));
                    }
                }
            }

            SubmenuId::WardrobeItemsBrowser => {
                const SLOT_LABELS: [&str; 19] = [
                    "All Slots",
                    "Hair",
                    "Beard",
                    "Mustache",
                    "Stubble",
                    "Shirts",
                    "T-Shirts",
                    "Tanktops",
                    "Jackets",
                    "Pants",
                    "Shorts",
                    "Skirts",
                    "Shoes",
                    "Hats",
                    "Masks",
                    "Gloves",
                    "Watches",
                    "Bags",
                    "Underwear",
                ];
                let slot_lbl = SLOT_LABELS[self.wardrobe_item_slot_idx % SLOT_LABELS.len()];
                let tgt_lbl = if self.wardrobe_target_npc { "Nearest NPC" } else { "Player" };
                let search_lbl = if self.wardrobe_item_search.is_empty() {
                    "Search Hair / Clothing...".into()
                } else {
                    format!("Search: \"{}\"", self.wardrobe_item_search)
                };
                items.push(MenuItem::sep("---Hair, Beards & Clothing Browser---"));
                items.push(MenuItem::option(
                    &search_lbl,
                    Action::OpenTextPrompt(TextPromptKind::WardrobeItemSearch),
                    "Search hairstyles, beards, Hawaiian/floral shirts, jackets, pants, shoes, hats & masks!",
                    true,
                ));
                if !self.wardrobe_item_search.is_empty() {
                    items.push(MenuItem::option(
                        "Clear Clothing Search",
                        Action::ClearWardrobeItemSearch,
                        "Show all items in the selected slot",
                        true,
                    ));
                }
                items.push(MenuItem::slider(
                    "Clothing Slot Filter",
                    slot_lbl.into(),
                    Action::CycleWardrobeItemSlot,
                    "Filter across all 18 MetaPed slots: Hair, Beard, Shirts, T-Shirts, Jackets, Pants, Shoes, Hats & more!",
                    true,
                ));
                items.push(MenuItem::slider(
                    "Equip Target Ped",
                    tgt_lbl.into(),
                    Action::ToggleWardrobeTargetNpc,
                    "Apply equipped hairstyle or clothing item onto Player or Nearest World NPC!",
                    true,
                ));
                if self.wardrobe_item_slot_idx != 0 {
                    items.push(MenuItem::option(
                        &format!("Remove Active Slot ({slot_lbl})"),
                        Action::RemoveActiveWardrobeSlot,
                        "Removes the currently filtered MetaPed clothing/hair category from the Target Ped!",
                        true,
                    ));
                }
                const MAX_VISIBLE_WARDROBE_ROWS: usize = 600;
                let matched = self.filtered_wardrobe_item_indices.len();
                let header = if matched > MAX_VISIBLE_WARDROBE_ROWS {
                    format!("---Items ({MAX_VISIBLE_WARDROBE_ROWS} of {matched} — Filter/Search)---")
                } else {
                    format!("---Items ({matched} / {})---", self.wardrobe_items_catalog.len())
                };
                items.push(MenuItem::sep(&header));
                for &idx in self.filtered_wardrobe_item_indices.iter().take(MAX_VISIBLE_WARDROBE_ROWS) {
                    let it = &self.wardrobe_items_catalog[idx];
                    let row = truncate_menu_label(&it.name, 36);
                    let desc = format!(
                        "Equip [{} | {}] {} (0x{:08X}) -> {tgt_lbl}",
                        it.slot, it.gender, it.name, it.item_hash
                    );
                    items.push(MenuItem::option(
                        &row,
                        Action::EquipWardrobeCatalogItem(idx),
                        &desc,
                        true,
                    ));
                }
                if matched == 0 {
                    items.push(MenuItem::tag(
                        "No Items Loaded / Matched",
                        "0 Found".into(),
                        "Ensure menyooStuff/names.json is present (Ctrl+F7 to reload) or clear search.",
                        true,
                    ));
                }
            }

            SubmenuId::AnimationPlayer => {
                let w3 = hook::wave3_status();
                let cat_lbl = self
                    .anim_categories
                    .get(self.anim_category_idx)
                    .map(String::as_str)
                    .unwrap_or("All");
                let tgt_lbl = if self.anim_target_npc { "Nearest NPC" } else { "Player" };
                let search_lbl = if self.anim_search.is_empty() {
                    "Search Animations...".into()
                } else {
                    format!("Search: \"{}\"", self.anim_search)
                };
                items.push(MenuItem::sep("---Playback Controls (LIVE)---"));
                items.push(MenuItem::option(
                    &search_lbl,
                    Action::OpenTextPrompt(TextPromptKind::AnimSearch),
                    "Filter verified animations by name, category, or hex hash!",
                    true,
                ));
                if !self.anim_search.is_empty() {
                    items.push(MenuItem::option(
                        "Clear Animation Search",
                        Action::ClearAnimSearch,
                        "Show all animations in the active category",
                        true,
                    ));
                }
                items.push(MenuItem::slider(
                    "Animation Category",
                    cat_lbl.into(),
                    Action::CycleAnimCategory,
                    "Filter across Dances, Strip & Pole, Emotes, Smoke & Drink, Fitness, Greetings, Sit & more!",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Loop Animation",
                    self.anim_looped,
                    Action::ToggleAnimLooped,
                    "Sets TAF_LOOPING (0x1) so the selected clip loops smoothly until stopped!",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Upper-Body Only (Walk While Animating)",
                    self.anim_upper_body,
                    Action::ToggleAnimUpperBody,
                    "Routes clip into Secondary Task Slot (ik_or_slot_flags = 1) so you can move freely while animating!",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Hold Last Frame",
                    self.anim_hold_last,
                    Action::ToggleAnimHoldLast,
                    "Sets TAF_HOLD_LAST_FRAME (0x2) to freeze on the clip's final pose!",
                    true,
                ));
                items.push(MenuItem::slider(
                    "Target Ped",
                    tgt_lbl.into(),
                    Action::ToggleAnimTargetNpc,
                    "Play & stop selected animations on Player or Nearest World NPC!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Stop Animation (Graceful)",
                    Action::StopCatalogAnim(false),
                    "Clears both Secondary (Upper-Body) & Primary animation tasks cleanly!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Stop Animation (Instant Snap)",
                    Action::StopCatalogAnim(true),
                    "Cancels active animation immediately via clear_ped_tasks_immediately!",
                    true,
                ));
                items.push(MenuItem::sep(&format!(
                    "---Clips ({} / {} | Played: {})---",
                    self.filtered_anim_indices.len(),
                    self.anim_catalog.len(),
                    w3.anim_play_count
                )));
                for &idx in &self.filtered_anim_indices {
                    let a = &self.anim_catalog[idx];
                    let row = truncate_menu_label(&a.name, 36);
                    let desc = format!(
                        "[{}] {} (dict 0x{:08X}, clip 0x{:08X}) -> {tgt_lbl}",
                        a.category, a.name, a.dict_hash, a.clip_hash
                    );
                    items.push(MenuItem::option(
                        &row,
                        Action::PlayCatalogAnim(idx),
                        &desc,
                        true,
                    ));
                }
                if self.filtered_anim_indices.is_empty() {
                    items.push(MenuItem::tag(
                        "No Animations Loaded / Matched",
                        "0 Found".into(),
                        "Ensure menyooStuff/names.json is present (Ctrl+F7 to reload) or clear search.",
                        true,
                    ));
                }
            }

            SubmenuId::PlayerProofs => {
                const PROOFS: &[(u32, &str, &str)] = &[
                    (0, "Bullet Proof", "Immune to gunfire damage (eDamageProofFlags::Bullets = 0)"),
                    (1, "Fire Proof", "Immune to flames & burning (eDamageProofFlags::Flames = 1)"),
                    (2, "Collision Proof", "Immune to crash & fall impact (eDamageProofFlags::Collisions = 2)"),
                    (3, "Melee Proof", "Immune to melee & punches (eDamageProofFlags::Melee = 3)"),
                    (6, "Explosion Proof", "Immune to blast waves (eDamageProofFlags::Explosions = 6)"),
                    (11, "Projectile Proof", "Immune to rockets & grenades (eDamageProofFlags::Projectiles = 11)"),
                ];
                items.push(MenuItem::toggle("All-Proof God Mode", self.player_invincible, Action::TogglePlayerInvincible, "Master invincibility toggle (DPF_NotDamagedByAnything = 4)", true));
                items.push(MenuItem::sep("---Individual Damage Proofs (LIVE)---"));
                for &(flag, name, desc) in PROOFS {
                    let on = (self.player_proofs_mask & (1u32 << flag)) != 0;
                    items.push(MenuItem::toggle(name, on, Action::TogglePlayerProof(flag), desc, true));
                }
            }

            SubmenuId::PedSpawner => {
                let (_, wep_name) = self.selected_ped_weapon();
                let role_lbl = PED_SPAWN_ROLES[(self.ped_spawn_role as usize) % PED_SPAWN_ROLES.len()];
                items.push(MenuItem::submenu("Play As Any Ped (Skin Changer)", SubmenuId::PlayerModelChanger, "Become any live ped skin/model from the game catalog instead of spawning an NPC!", true));
                items.push(MenuItem::toggle("Disable All NPCs (Ghost Town)", self.disable_all_npcs, Action::ToggleDisableAllNpcs, "Zeroes all 6 ped density globals AND clears nearby roaming NPCs continuously!", true));
                items.push(MenuItem::slider("Ped Density Multiplier", format!("{:.2}x", self.ped_density), Action::AdjustPedDensity, "LIVE pedestrian crowd density across all 6 globals (0.00x Ghost Town - 3.00x Packed)", true));
                items.push(MenuItem::option("Strip Clothes (Nearby World NPCs)", Action::StripNearbyNpcsClothes, "Strips removable wearable clothing off nearby world NPCs within 80m!", true));
                items.push(MenuItem::toggle("Continuous Strip World NPCs", self.strip_world_npcs, Action::ToggleStripWorldNpcs, "Continuously strips wearable clothing off nearby world NPCs cleanly!", true));
                items.push(MenuItem::sep("---Armed Squad & Combat AI (LIVE)---"));
                items.push(MenuItem::tag("Active Defenders", format!("{}", hook::bodyguard_count()), "Armed bodyguards in your squad protecting you & fighting threats", true));
                items.push(MenuItem::tag("Active Attackers", format!("{}", hook::attacker_count()), "Armed hostile hitmen actively hunting you & your defenders", true));
                items.push(MenuItem::slider("Spawn Role", role_lbl.into(), Action::CyclePedSpawnRole, "Choose whether newly spawned peds are Armed Defenders, Attackers or Neutral", true));
                items.push(MenuItem::slider("Squad Firearm", wep_name.clone(), Action::CyclePedWeapon, "Select live Sandbox Engine firearm given & equipped on spawned Defenders & Attackers!", true));
                items.push(MenuItem::toggle("Defender Invincibility", self.ped_spawn_invincible, Action::TogglePedSpawnInvincible, "Spawned Defending Bodyguards get native damage-proof God Mode", true));
                items.push(MenuItem::toggle("Bodyguards Follow Player", self.bodyguard_follow, Action::ToggleBodyguardFollow, "Auto-follows via TASK_FOLLOW_TO_OFFSET + warps stragglers to your flank", true));
                items.push(MenuItem::option("Summon Armed Bodyguard", Action::SpawnArmedDefender, "Spawns an armed Companion bodyguard in your player group who defends you!", true));
                items.push(MenuItem::option("Summon Armed Attacking Hitman", Action::SpawnArmedAttacker, "Spawns an armed HATES_PLAYER enemy with live TASK_COMBAT_PED targeting you!", true));
                items.push(MenuItem::option("Spawn Bodyguard Escort Car", Action::SpawnEscortConvoy, "Spawns an armored escort car + 2 armed Defenders who drive & escort you!", true));
                let ride_on = (hook::active_loop_mask_ex() & hook::LOOP_EX_ANIMAL_RIDE) != 0;
                items.push(MenuItem::option("Summon Tamed Pet Companion", Action::SummonPetCompanion, "Spawns an invincible friendly pet/companion ped that follows you!", true));
                items.push(MenuItem::toggle("Ride Nearest Ped (Mount)", ride_on, Action::ToggleRideNearestPed, "Classic Menyoo AnimalRiding: mount nearest ped & steer with WASD + Space!", true));
                items.push(MenuItem::option("Warp Into Nearest Train / Rail Car", Action::WarpToNearestTrain, "Scans g_VehiclePool up to 800m for a train/rail car and warps you aboard!", true));
                items.push(MenuItem::option("Spawn 3v3 3v3 Squad Shootout!", Action::SpawnGangWar3v3, "Spawns 3 Armed Defenders vs 3 Armed Attackers in an instant street shootout!", true));
                items.push(MenuItem::option("Clone Player (Defender Twin)", Action::ClonePlayerPed(1), "Spawns an armed invincible twin of your current player ped!", true));
                items.push(MenuItem::option("Clone Player (Evil Attacker)", Action::ClonePlayerPed(2), "Spawns an armed hostile twin of your current player ped!", true));
                items.push(MenuItem::toggle("Ped Riot Mode (All Brawl)", self.ped_riot_mode, Action::TogglePedRiot, "Turns nearby Sandbox NPCs hostile to each other with live TASK_COMBAT_PED!", true));
                items.push(MenuItem::sep("---Squad Orders & Cleanup---"));
                items.push(MenuItem::option("Order: Attack Nearest Threat", Action::CommandDefenders(0), "Orders all Defenders to engage the closest attacker or nearby hostile ped!", true));
                items.push(MenuItem::option("Order: Regroup & Follow Me", Action::CommandDefenders(1), "Orders all Defenders into tight formation via TASK_FOLLOW_TO_OFFSET!", true));
                items.push(MenuItem::option("Order: Hold & Guard Position", Action::CommandDefenders(2), "Orders all Defenders to hold ground via TASK_GUARD_CURRENT_POSITION!", true));
                items.push(MenuItem::option("Order: Hands Up (Surrender)", Action::CommandDefenders(3), "Orders Defenders to put their hands up via TASK_HANDS_UP!", true));
                items.push(MenuItem::option("Arm All Defenders (Selected Gun)", Action::ArmAllBodyguards, "Equips all active Defending Bodyguards with your selected Squad Firearm!", true));
                items.push(MenuItem::option("Dismiss All Attackers", Action::ClearAttackers, "Safely removes all spawned hostile Attackers via DestroyEntity", true));
                items.push(MenuItem::option("Dismiss All Defenders", Action::ClearBodyguards, "Safely removes all spawned Defending Bodyguards via DestroyEntity", true));
                items.push(MenuItem::sep("---Ped Model Catalog---"));
                let pfilter_lbl = PED_CATEGORY_FILTERS[self.ped_filter_idx % PED_CATEGORY_FILTERS.len()];
                let filter_lbl = if self.ped_search.is_empty() {
                    "Search Peds...".into()
                } else {
                    format!("Search: \"{}\"", self.ped_search)
                };
                items.push(MenuItem::option(&filter_lbl, Action::OpenTextPrompt(TextPromptKind::PedSearch), "Type to filter ped models by name, model name, or hex hash", true));
                if !self.ped_search.is_empty() {
                    items.push(MenuItem::option("Clear Ped Search", Action::ClearPedSearch, "Show full ped catalog", true));
                }
                items.push(MenuItem::slider("Ped Category Filter", pfilter_lbl.into(), Action::CyclePedFilter, "Filter: All -> Named Only -> Story / Players -> NPCs -> Animals", true));
                let scan_lbl = if self.live_peds.is_empty() {
                    "Scan Live Sandbox Engine Ped Table".into()
                } else {
                    format!("Rescan Live Peds ({} Found)", self.live_peds.len())
                };
                items.push(MenuItem::option(&scan_lbl, Action::ScanLivePeds, "Walks g_PedPool & g_ModelInfoHashTable for live MI_TYPE_PED models!", true));
                if !self.live_peds.is_empty() {
                    let shown = self.filtered_ped_indices.len();
                    let header = if shown == self.live_peds.len() {
                        format!("---Live Ped Models ({shown})---")
                    } else {
                        format!("---Live Ped Models ({shown} / {})---", self.live_peds.len())
                    };
                    items.push(MenuItem::sep(&header));
                    for &idx in &self.filtered_ped_indices {
                        let p = &self.live_peds[idx];
                        let desc = if p.model_name.is_empty() {
                            format!(
                                "Spawn {} as {} armed with {} (0x{:016X})",
                                p.display_name, role_lbl, wep_name, p.hash64
                            )
                        } else {
                            format!(
                                "Spawn {} ({}) as {} armed with {} (0x{:016X})",
                                p.display_name, p.model_name, role_lbl, wep_name, p.hash64
                            )
                        };
                        let row_label = truncate_menu_label(&p.name, 36);
                        items.push(MenuItem::option(
                            &row_label,
                            Action::SpawnLivePed { idx, bodyguard: self.ped_spawn_role == 1 },
                            &desc,
                            true,
                        ).with_preview_spec(PreviewSpec {
                            kind: PreviewKind::Ped,
                            title: p.name.clone(),
                            subtitle: format!("{}  •  0x{:016X}  •  {}", p.category.label(), p.hash64, role_lbl),
                            badge: "PED".into(),
                            exact_slug: slugify(&p.display_name),
                            hash_hex: format!("{:016x}", p.hash64),
                            category_slug: "metro_npc".into(),
                        }));
                    }
                    if shown == 0 {
                        items.push(MenuItem::tag("No Peds Match Filter", "0 Found".into(), "Clear search or switch Ped Category Filter above.", true));
                    }
                }
            }

            SubmenuId::PlayerControls => {
                let look = crate::host_bridge::mouse_look_indicator();
                let fov_lbl = if self.cam_fov_deg <= 1.0 {
                    "Default (Unlocked)".into()
                } else {
                    format!("{:.0} deg", self.cam_fov_deg)
                };
                let veh_pov_lbl = match self.fp_veh_mode {
                    1 => "Hood Cam",
                    2 => "Bumper Cam",
                    _ => "Driver Seat",
                };
                items.push(MenuItem::sep("---First-Person Mode (LIVE)---"));
                items.push(MenuItem::toggle("First-Person Mode", self.first_person_mode, Action::ToggleFirstPerson, "Live First-Person POV on foot & in vehicles (uses native mouse/stick look!)", true));
                items.push(MenuItem::slider("First-Person FOV", format!("{:.0} deg", self.fp_fov_deg), Action::AdjustFpFov, "Vertical FOV while First-Person Mode is active (50 - 115 deg, default 82 deg)", true));
                items.push(MenuItem::slider("Vehicle FP View", veh_pov_lbl.into(), Action::CycleFpVehMode, "Camera position when driving in First-Person: Driver Seat / Hood Cam / Bumper Cam", true));
                items.push(MenuItem::slider("FP Eye Height", format!("{:+.2} m", self.fp_eye_z), Action::AdjustFpEyeZ, "Vertical eye height offset (+0.25m to +1.35m, default +0.66m)", true));
                items.push(MenuItem::slider("FP Forward Offset", format!("{:+.2} m", self.fp_fwd_off), Action::AdjustFpFwdOff, "Forward eye/lens offset (-0.35m to +0.85m, default +0.14m)", true));
                items.push(MenuItem::toggle("Auto-Hide Body In FP", self.fp_hide_ped, Action::ToggleFpHidePed, "Hides local player ped while in First-Person so hair/head never clips into lens", true));
                items.push(MenuItem::option("Reset First-Person Settings", Action::ResetFirstPersonSettings, "Restore default FP FOV (82 deg), Eye Height (+0.66m) & Driver Seat POV", true));
                items.push(MenuItem::sep("---Photo / Drone FreeCam (LIVE)---"));
                items.push(MenuItem::toggle("Detached Photo / Drone Cam", self.detached_cam_mode, Action::ToggleDetachedCam, "Flies camera freely using FreeCam Keybinds while your player stays in place!", true));
                items.push(MenuItem::toggle("Freeze World (Mannequin Photo Mode)", self.freeze_world_photo, Action::ToggleFreezeWorldPhoto, "Freezes nearby NPCs, traffic & world clock mid-action for cinematic Photo Cam shots!", true));
                items.push(MenuItem::slider("Camera Fly Speed", format!("{:.2}x", self.noclip_speed), Action::AdjustNoclipSpeed, "Adjust Detached Photo Cam & No-Clip flight speed (0.25x - 5.00x)", true));
                items.push(MenuItem::option("Teleport Player To Photo Cam", Action::TeleportPlayerToPhotoCam, "Warps your character/vehicle directly to the current Photo Cam position!", true));
                items.push(MenuItem::submenu("FreeCam Keybinds", SubmenuId::SettingsFreeCamBinds, "Rebind Forward/Back/Left/Right/Up/Down/Turbo/Toggle & AZERTY presets", true));
                items.push(MenuItem::sep("---Live Camera Vertical FOV---"));
                items.push(MenuItem::slider("Camera Vertical FOV", fov_lbl, Action::AdjustCameraFov, "Live cam_fov_deg override (35 deg Zoom - 115 deg Ultra-Wide, 0 = Default)!", true));
                items.push(MenuItem::option("Reset Default Camera FOV", Action::ResetCameraFov, "Unlocks camera FOV back to native Sandbox Engine gameplay default!", true));
                if !proxy {
                    items.push(MenuItem::sep("---PC Keyboard & Mouse---"));
                    items.push(MenuItem::toggle("PC Mouse-Look Mode", look, Action::ToggleMouseLookLive, "Toggle cursor-locked gameplay Mouse-Look (F9 / Mid-Click)", true));
                    items.push(MenuItem::slider("Mouse Sensitivity", format!("{:.2}", self.mouse_sens), Action::AdjustMouseSens, "Right-stick mouse-look speed multiplier", true));
                    items.push(MenuItem::slider("Mouse Deadzone Lift", format!("{:.2}", self.mouse_deadzone), Action::AdjustMouseDeadzone, "Inner right-stick deadzone compensation", true));
                    items.push(MenuItem::toggle("Invert Mouse Y-Axis", self.mouse_invert_y, Action::ToggleMouseInvertY, "Invert vertical camera look", true));
                    items.push(MenuItem::sep("---Input Assists---"));
                    items.push(MenuItem::toggle("Auto-Sprint Hold", self.auto_sprint, Action::ToggleAutoSprint, "Auto-holds sprint when pushing Left Stick forward", true));
                    items.push(MenuItem::toggle("Disable Controller Rumble", self.disable_rumble, Action::ToggleDisableRumble, "Mutes all XInput vibration motors", true));
                    items.push(MenuItem::option("Test Controller Rumble", Action::TestRumble, "Sends a 250ms dual-motor rumble pulse to slot 0", true));
                }
            }

            SubmenuId::VehicleOptions => {
                items.push(MenuItem::submenu("Sandbox Engine Fuel, Lights & Mods", SubmenuId::VehicleTechSystems, "Real-Time Fuel, Headlights/High-Beams/Siren, 4-Layer Wash, Nitrous/Turbo/Xenon & Car Jump!", true));
                items.push(MenuItem::submenu("Vehicle Spawner", SubmenuId::VehicleSpawner, "Auto-streaming All-Vehicles Sandbox Engine spawner + Spawn Inside & search", true));
                items.push(MenuItem::submenu("Menyoo Customs", SubmenuId::VehicleCustoms, "LIVE Primary & Secondary RGB, Mod Kit, Tint, Alpha, Plate, Power & Saved Rides", true));
                items.push(MenuItem::submenu("Extras (1-13) & Per-Channel Neon", SubmenuId::VehicleExtras, "Toggle Vehicle Extras #1-#13, Subwoofer (bit 25) & L/R/F/B Neon Tubes!", true));
                items.push(MenuItem::submenu("Vehicle Doors", SubmenuId::VehicleDoors, "Open All, Shut All, Pop Doors, Latch & per-door controls (LIVE)", true));
                items.push(MenuItem::submenu("Saved Vehicles", SubmenuId::SavedVehicles, "Save & load custom tuned rides from menyooStuff/Vehicles/*.json", true));
                items.push(MenuItem::sep("---Vehicle Tools (LIVE)---"));
                items.push(MenuItem::option("Fix & Clean Vehicle", Action::VehicleRepair, "Instantly repairs body, engine & washes dirt on main thread", true));
                items.push(MenuItem::option("Flip Vehicle Upright", Action::FlipVehicleUpright, "Levels vehicle right-side up & settles tires cleanly onto road", true));
                items.push(MenuItem::option("Warp Into Last Spawned Car", Action::WarpIntoLastVehicle, "Direct CPed->CVehicle driver-seat warp into your last spawned car!", true));
                items.push(MenuItem::option("Steal Nearest Car Instantly", Action::StealNearestVehicle, "Unlocks & warps you directly into the driver seat of the closest vehicle!", true));
                items.push(MenuItem::option("Launch Looked-At Car", Action::LaunchLookedAtVehicle, "Raycasts your crosshair and blasts the vehicle you're looking at skyward!", true));
                items.push(MenuItem::option("Explode Looked-At Car", Action::ExplodeLookedAtVehicle, "Raycasts your crosshair and detonates the vehicle you're looking at!", true));
                items.push(MenuItem::option("Toggle Vehicle Engine", Action::ToggleVehicleEngine, "Toggles vehicle engine state flag & callback on main thread", true));
                items.push(MenuItem::option("Delete Current Vehicle", Action::DeleteCurrentVehicle, "Safely exits & removes current/last spawned vehicle via DestroyEntity", true));
                items.push(MenuItem::toggle("Invincibility (God Mode)", self.veh_invincible, Action::ToggleVehInvincible, "True native DPF_NotDamagedByAnything + auto-repair on vehicle", true));
                items.push(MenuItem::toggle("Invisible Vehicle", self.veh_invisible, Action::ToggleVehInvisible, "LIVE SetEntityAlpha(0) / ResetEntityAlpha on your current vehicle!", true));
                items.push(MenuItem::toggle("Freeze Vehicle Position", self.veh_frozen, Action::ToggleVehFrozen, "Freezes or unfreezes vehicle physics immediately!", true));
                items.push(MenuItem::toggle("Auto-Flip Upright Loop", self.veh_auto_flip, Action::ToggleVehAutoFlip, "Automatically flips your car upright if it rolls upside-down!", true));
                items.push(MenuItem::toggle("Seatbelt", self.player_seatbelt, Action::ToggleSeatbelt, "LIVE CPedScriptConfigFlags + anti-windshield-eject while driving!", true));
                items.push(MenuItem::toggle("Auto-Repair Loop", self.veh_auto_repair, Action::ToggleVehAutoRepair, "Continuously repairs current vehicle on main game thread", true));
                items.push(MenuItem::toggle("Rainbow Paint Mode", self.veh_rainbow, Action::ToggleVehRainbow, "LIVE 30 Hz HSV rainbow shader paint cycle on vehicle!", true));
                items.push(MenuItem::toggle("Rainbow Underglow Neon", self.veh_rainbow_neon, Action::ToggleVehRainbowNeon, "LIVE 30 Hz HSV rainbow underglow neon cycle across all 4 tubes!", true));
                items.push(MenuItem::toggle("Bulletproof Tires", self.veh_bulletproof_tires, Action::ToggleVehBulletproofTires, "Native SET_VEHICLE_TYRES_CAN_BURST(false) on CVehicleWheelComp!", true));
                items.push(MenuItem::toggle("Drift / Low-Grip Tires", self.veh_drift_mode, Action::ToggleVehDriftMode, "Native SET_VEHICLE_REDUCE_GRIP(true) for effortless powerslides!", true));
                items.push(MenuItem::slider("Tire Grip Multiplier", format!("{:.2}x", self.veh_grip_mult), Action::AdjustVehGripMult, "Native CVehicleWheelComp grip scale (0.25x Ice Drift - 2.50x Race Slicks)", true));
                let tow_on = (hook::active_loop_mask_ex() & hook::LOOP_EX_VEH_TOW_MAGNET) != 0;
                let grav_lbl = VEH_GRAVITY_PRESETS[self.veh_gravity_idx % VEH_GRAVITY_PRESETS.len()].1;
                items.push(MenuItem::slider("Vehicle Gravity", grav_lbl.into(), Action::AdjustVehGravity, "Native vehicle gravity: Zero-G (0.0), Moon (2.45), Earth (9.8), Super-Glue (29.4)!", true));
                items.push(MenuItem::slider("Engine Power Multiplier", format!("{:.2}x", self.veh_power_mult), Action::AdjustVehPowerMult, "LIVE acceleration & top-speed thrust multiplier while driving (0.5x - 10.0x)", true));
                items.push(MenuItem::slider("Max Speed Uncap", format!("{:.0} m/s", self.veh_max_speed), Action::AdjustVehMaxSpeed, "Top-speed cap ceiling (20 - 220 m/s, ~492 MPH max)!", true));
                items.push(MenuItem::slider("Lowered Stance / Slam", format!("{:+.2} m", self.veh_slam_z), Action::AdjustVehSlamZ, "Lower or raise ride height suspension stance (-0.35m Slam to +0.35m Lift)!", true));
                items.push(MenuItem::toggle("Slipstream Draft Boost", self.veh_slipstream, Action::ToggleVehSlipstream, "Automatic nitro draft surge when tailgating traffic at speed!", true));
                items.push(MenuItem::toggle("Vehicle Tow / Winch Magnet", tow_on, Action::ToggleVehTowMagnet, "Hooks & tows the nearest vehicle behind your rear bumper!", true));
                items.push(MenuItem::toggle("PTFX Wheel Fire / Steam Trails", self.veh_wheel_fire_ptfx, Action::ToggleVehWheelFirePtfx, "Streams fiery exhaust / steam trails from both rear tires!", true));
                items.push(MenuItem::toggle("High-Security Lock / Unlock", self.veh_locked, Action::ToggleVehLockState, "Native veh_set_lock_flag: unlocks ANY locked car or locks your ride!", true));
                items.push(MenuItem::toggle("Engine Power (Native On/Off)", self.veh_engine_on, Action::ToggleVehEnginePower, "Native veh_set_engine_bit_220 ([eng+0x220] bit 29) engine power switch!", true));
                items.push(MenuItem::toggle("Engine Integrity (Healthy)", self.veh_alarm_on, Action::ToggleVehAlarm, "Native [eng+0x224] bit 4: ON = healthy engine, OFF = disable/destroy engine!", true));
                items.push(MenuItem::toggle("Vehicle Radio Mute", self.veh_radio_muted, Action::ToggleVehRadioMute, "Native veh_set_engine_bit_228 radio mute toggle!", true));
                items.push(MenuItem::option("Ignite Vehicle Engine", Action::IgniteVehicleEngine, "Ignites engine bay flames on current/last vehicle!", true));
                items.push(MenuItem::toggle("Horn Boost (E / L3)", self.veh_horn_boost, Action::ToggleVehHornBoost, "Hold Horn (E or L3) for instant forward rocket boost!", true));
                items.push(MenuItem::toggle("Vehicle Weapons (Fire/Horn)", self.veh_weapons, Action::ToggleVehWeapons, "Fire explosive rockets ahead of your vehicle with LMB / E / L3!", true));
                items.push(MenuItem::toggle("Vehicle Fly Mode", self.veh_fly, Action::ToggleVehFly, "Fly your car across Metro (W/S + Space/Ctrl + Shift turbo)!", true));
                items.push(MenuItem::toggle("Drive On Water", self.veh_drive_on_water, Action::ToggleVehDriveOnWater, "Classic Menyoo Jesus-car mode: glide across oceans & canals smoothly!", true));
                items.push(MenuItem::slider("Water Plane Height", format!("{:.1} m", self.water_plane_z), Action::AdjustWaterPlaneZ, "Adjust Drive-On-Water / Sky-Highway elevation (-5.0m to +25.0m)", true));
                items.push(MenuItem::toggle("Drive On Walls (Downforce)", self.veh_super_downforce, Action::ToggleVehSuperDownforce, "Super downforce along vehicle -up axis so cars grip steep ramps & walls!", true));
                items.push(MenuItem::toggle("Phantom Wedge / Ramp Plow", self.veh_ramp_plow, Action::ToggleVehRampPlow, "Blasts oncoming traffic skyward & out of your path while driving!", true));
                items.push(MenuItem::sep("---Auto-Pilot AI Driver (LIVE)---"));
                items.push(MenuItem::option("Auto-Pilot: Drive Waypoint", Action::AutoPilotDriveToWaypoint, "Native TASK_VEHICLE_DRIVE_TO_COORD drives your car to the map waypoint!", true));
                items.push(MenuItem::option("Auto-Pilot: Cruise Metro", Action::AutoPilotDriveWander, "Native TASK_VEHICLE_DRIVE_WANDER for hands-free scenic cruising!", true));
                items.push(MenuItem::option("Auto-Pilot: Stop / Cancel", Action::AutoPilotStop, "Cancels active AI Auto-Pilot driving immediately (CLEAR_PED_TASKS)", true));
                items.push(MenuItem::slider("Auto-Pilot Speed", format!("{:.0} m/s", self.autopilot_speed), Action::AdjustAutoPilotSpeed, "Target Auto-Pilot cruise speed (12 - 85 m/s)", true));
                items.push(MenuItem::slider("Auto-Pilot Style", AUTOPILOT_STYLES[(self.autopilot_style as usize) % AUTOPILOT_STYLES.len()].into(), Action::CycleAutoPilotStyle, "Driving behavior: Normal / Careful / Rush / Ignore Red Lights", true));
                if !proxy {
                    items.push(MenuItem::toggle("Auto-Drive Cruise (RT)", self.auto_drive, Action::ToggleAutoDrive, "Holds Right Trigger smoothly for highway cruising", true));
                }
                items.push(MenuItem::toggle("Speedometer HUD", self.cfg.display_speedo, Action::ToggleDisplaySpeedo, "Bottom-right MPH/KPH speedometer gauge", true));
                items.push(MenuItem::sep("---Vehicle Stunts & Launches---"));
                items.push(MenuItem::option("Stunt: Nitro Boost Forward", Action::VehicleStunt(0), "Blasts your vehicle forward at 36 m/s!", true));
                items.push(MenuItem::option("Stunt: Reverse Slam (-26 m/s)", Action::VehicleStunt(1), "Slams your vehicle backward at high speed!", true));
                items.push(MenuItem::option("Stunt: Sky Launch (+22 m/s)", Action::VehicleStunt(2), "Launches your vehicle high into the Metro City skyline!", true));
                items.push(MenuItem::option("Stunt: Side Barrel Kick", Action::VehicleStunt(3), "Kicks vehicle sideways & upward for mid-air stunt rolls!", true));
            }

            SubmenuId::VehicleTechSystems => {
                let d = hook::live_diag_snapshot();
                let fuel_str = if d.veh_fuel_max > 0.01 {
                    let pct = ((d.veh_fuel_cur / d.veh_fuel_max) * 100.0).clamp(0.0, 100.0);
                    format!("{:.0}% ({:.1}/{:.1})", pct, d.veh_fuel_cur, d.veh_fuel_max)
                } else {
                    "Ready (Refill to Read)".into()
                };
                let smoke_prev = Rgba::new(self.veh_smoke_rgb[0], self.veh_smoke_rgb[1], self.veh_smoke_rgb[2], 255);
                items.push(MenuItem::sep("---Sandbox Engine Real-Time Fuel & Wash---"));
                items.push(MenuItem::tag("Live Fuel Tank", fuel_str, "Live Sandbox Engine CVehicleFuelComp fuel readout", true));
                items.push(MenuItem::option("Refill Fuel Tank (100%)", Action::RefillVehicleFuel, "Tops up main fuel float & all auxiliary fuel tanks via CVehicleFuelComp!", true));
                items.push(MenuItem::toggle("Infinite Fuel Loop", self.veh_inf_fuel, Action::ToggleVehInfFuel, "Continuously locks Sandbox Engine real-time fuel tanks at 100%!", true));
                items.push(MenuItem::slider("Fuel Burn Rate", format!("{:.1}x", self.veh_fuel_rate), Action::AdjustVehFuelRate, "Native CVehicleFuelComp consumption scale (0.0x Zero Burn - 5.0x)", true));
                items.push(MenuItem::option("4-Layer Super Wash", Action::SuperWashVehicle, "Wipes dirt, mud, blood & snow layers cleanly off vehicle!", true));
                items.push(MenuItem::sep("---Driving Hax (Classic Menyoo)---"));
                items.push(MenuItem::toggle("Car Jump (Space / RB)", self.veh_car_jump, Action::ToggleVehCarJump, "Press Spacebar or RB while driving to bunny-hop over traffic!", true));
                items.push(MenuItem::toggle("Instant Super Brake (X / LT+A)", self.veh_super_brake, Action::ToggleVehSuperBrake, "Hold X or Gamepad LT+A while driving for instantaneous zero-skid full stop!", true));
                items.push(MenuItem::toggle("Sticky Tires / Downforce", self.veh_sticky_tires, Action::ToggleVehStickyTires, "Applies extra road-hugging downforce while accelerating!", true));
                items.push(MenuItem::option("Vehicle Hop Now (+10.5 m/s)", Action::VehicleHopNow, "Launches current/last vehicle upward immediately!", true));
                items.push(MenuItem::option("Instant Full Stop Now", Action::VehicleInstantStop, "Zeroes vehicle velocity immediately!", true));
                items.push(MenuItem::sep("---Headlights, Siren & Lighting---"));
                items.push(MenuItem::toggle("Headlights Override", self.veh_headlights, Action::ToggleVehHeadlights, "LIVE toggles headlight channel via CVehicleEngineComp lighting buffer!", true));
                items.push(MenuItem::toggle("High Beams Override", self.veh_high_beams, Action::ToggleVehHighBeams, "LIVE toggles high-beam channel via CVehicleEngineComp lighting buffer!", true));
                items.push(MenuItem::toggle("Aux / Interior Lights", self.veh_aux_lights, Action::ToggleVehAuxLights, "Calls native veh_set_lights_ex on CVehicleEngineComp!", true));
                items.push(MenuItem::toggle("Emergency Siren / Beacon", self.veh_siren, Action::ToggleVehSiren, "Calls native veh_set_siren toggling emergency lights & siren!", true));
                items.push(MenuItem::slider("Headlight Brightness", format!("{:.1}x", self.veh_light_mult), Action::AdjustVehLightMult, "LIVE scales headlight beam intensity (0.5x - 10.0x)!", true));
                items.push(MenuItem::slider("Light Channel Mode", format!("Mode #{}", self.veh_light_mode), Action::AdjustVehLightMode, "Sets native light channel mode (0 - 4) via veh_set_light_mode!", true));
                items.push(MenuItem::sep("---Hardware Performance Mods---"));
                const MOD_BITS: &[(u32, &str, &str)] = &[
                    (24, "Turbo Tuning (Mod 24)", "Toggles eVehicleModType::Turbo bit & commits variation!"),
                    (23, "Nitrous System (Mod 23)", "Toggles eVehicleModType::Nitrous bit & commits variation!"),
                    (25, "Subwoofer System (Mod 25)", "Toggles eVehicleModType::Subwoofer bit & commits variation!"),
                    (28, "Xenon Headlights (Mod 28)", "Toggles eVehicleModType::XenonLights bit & commits variation!"),
                    (27, "Hydraulics Kit (Mod 27)", "Toggles eVehicleModType::Hydraulics bit & commits variation!"),
                    (29, "Fire Retardant (Mod 29)", "Toggles eVehicleModType::FireRetardent bit & commits variation!"),
                    (26, "Custom Tire Smoke (Mod 26)", "Toggles eVehicleModType::TyreSmoke bit & commits variation!"),
                ];
                for &(bit, lbl, desc) in MOD_BITS {
                    let on = (self.veh_mod_bits_mask & (1u64 << bit)) != 0;
                    items.push(MenuItem::toggle(lbl, on, Action::ToggleVehModBit(bit), desc, true));
                }
                items.push(MenuItem::sep("---Tire Smoke / Accent RGB---"));
                items.push(MenuItem::slider("Tire Smoke Red", format!("{}", self.veh_smoke_rgb[0]), Action::AdjustVehSmokeR, "Custom Tire Smoke / Accent Red channel (0 - 255)", true).with_preview(smoke_prev));
                items.push(MenuItem::slider("Tire Smoke Green", format!("{}", self.veh_smoke_rgb[1]), Action::AdjustVehSmokeG, "Custom Tire Smoke / Accent Green channel (0 - 255)", true).with_preview(smoke_prev));
                items.push(MenuItem::slider("Tire Smoke Blue", format!("{}", self.veh_smoke_rgb[2]), Action::AdjustVehSmokeB, "Custom Tire Smoke / Accent Blue channel (0 - 255)", true).with_preview(smoke_prev));
            }

            SubmenuId::VehicleSpawner => {
                let scan_lbl = if self.live_vehicles.is_empty() {
                    "Scan Live Sandbox Engine Vehicle Table".into()
                } else {
                    format!("Rescan Live Vehicles ({} Found)", self.live_vehicles.len())
                };
                items.push(MenuItem::option(&scan_lbl, Action::ScanLiveVehicles, "Walks g_ModelInfoHashTable in live RAM to discover ALL Sandbox Engine vehicles!", true));
                let cat_lbl = VEHICLE_CATEGORIES[self.veh_category_idx % VEHICLE_CATEGORIES.len()];
                items.push(MenuItem::slider("Vehicle Category", cat_lbl.into(), Action::CycleVehicleCategory, "Filter by Cars, Bikes, Boats, Helicopters, Planes, Trains or Built-Ins", true));
                let filter_lbl = if self.vehicle_search.is_empty() {
                    "Search Vehicles...".into()
                } else {
                    format!("Search: \"{}\"", self.vehicle_search)
                };
                items.push(MenuItem::option(&filter_lbl, Action::OpenTextPrompt(TextPromptKind::VehicleSearch), "Type on keyboard to filter vehicles by name or hash", true));
                if !self.vehicle_search.is_empty() {
                    items.push(MenuItem::option("Clear Search Filter", Action::ClearVehicleSearch, "Show full vehicle catalog", true));
                }
                items.push(MenuItem::option("Input Model Hash64...", Action::OpenTextPrompt(TextPromptKind::SpawnHash64), "Type any 64-bit Sandbox Engine model hash to auto-stream & spawn live", true));
                items.push(MenuItem::toggle("Spawn Inside Vehicle", self.cfg.spawn_inside_vehicle, Action::ToggleSpawnInsideVehicle, "Automatically warps player into the driver's seat right after spawn!", true));
                items.push(MenuItem::toggle("Keep Previous Spawned Cars", self.cfg.keep_spawned_vehicles, Action::ToggleKeepSpawnedVehicles, "Detaches previous cheat vehicle handle so spawning doesn't delete your last car", true));
                items.push(MenuItem::option("Snap Vehicle Thumbnail (PNG)", Action::SnapVehicleThumbnail, "Captures a 320x180 PNG preview of your active vehicle into menyooStuff/Previews/vehicles/!", true));

                let needle = self.vehicle_search.trim().to_ascii_lowercase();
                let show_all = self.veh_category_idx == 0;
                if !self.live_vehicles.is_empty() && cat_lbl != "Built-In Cheats" {
                    let names: Vec<(&str, &str)> = self
                        .filtered_veh_indices
                        .iter()
                        .map(|&idx| (self.live_vehicles[idx].category.as_str(), self.live_vehicles[idx].name.as_str()))
                        .collect();
                    let sections = catalog_section_titles(&names);
                    let mut last_section = "";
                    for (row, &idx) in self.filtered_veh_indices.iter().enumerate() {
                        let v = &self.live_vehicles[idx];
                        if sections[row] != last_section {
                            items.push(MenuItem::sep(&format!("---{}---", sections[row])));
                            last_section = sections[row].as_str();
                        }
                        let cat_slug = vehicle_category_slug(&v.category, &v.name);
                        let desc = if v.model_name.is_empty() {
                            format!("LIVE {} (0x{:016X}) — auto-streams & spawns in-game!", v.category, v.hash64)
                        } else {
                            format!("LIVE {} [{}] (0x{:016X}) — auto-streams & spawns in-game!", v.category, v.model_name, v.hash64)
                        };
                        let row_label = truncate_menu_label(&v.name, 36);
                        items.push(MenuItem::option(
                            &row_label,
                            Action::SpawnLiveVehicle(idx),
                            &desc,
                            true,
                        ).with_preview_spec(PreviewSpec {
                            kind: PreviewKind::Vehicle,
                            title: v.name.clone(),
                            subtitle: format!("{}  •  0x{:08X}", v.category, (v.hash64 >> 32) as u32),
                            badge: cat_slug.to_ascii_uppercase(),
                            exact_slug: slugify(&v.name),
                            hash_hex: format!("{:016x}", v.hash64),
                            category_slug: cat_slug.into(),
                        }));
                    }
                    if self.filtered_veh_indices.is_empty() {
                        items.push(MenuItem::tag("No Vehicles Match Filter", "0 Found".into(), "Clear Search Filter or change Vehicle Category above.", true));
                    }
                } else if self.live_vehicles.is_empty() && cat_lbl != "Built-In Cheats" {
                    items.push(MenuItem::sep("---Metro Classics (Launch Game to Scan All)---"));
                    for (idx, (name, cat)) in VEHICLE_CATALOG.iter().enumerate() {
                        if !needle.is_empty()
                            && !name.to_ascii_lowercase().contains(&needle)
                            && !cat.to_ascii_lowercase().contains(&needle)
                        {
                            continue;
                        }
                        let cat_slug = vehicle_category_slug(cat, name);
                        items.push(MenuItem::option(
                            name,
                            Action::SpawnVehicle(idx),
                            &format!("Class: {cat} — launch Sandbox Engine to auto-populate all real models!"),
                            false,
                        ).with_preview_spec(PreviewSpec {
                            kind: PreviewKind::Vehicle,
                            title: (*name).to_owned(),
                            subtitle: format!("Class: {cat}"),
                            badge: cat_slug.to_ascii_uppercase(),
                            exact_slug: slugify(name),
                            hash_hex: String::new(),
                            category_slug: cat_slug.into(),
                        }));
                    }
                }
                if (show_all || cat_lbl == "Built-In Cheats") && !self.rvas.builtin_vehicles.is_empty() {
                    items.push(MenuItem::sep("---Built-In Cheat Vehicles---"));
                    for (idx, v) in self.rvas.builtin_vehicles.iter().enumerate() {
                        if !needle.is_empty()
                            && !v.name.to_ascii_lowercase().contains(&needle)
                            && !v.category.to_ascii_lowercase().contains(&needle)
                            && !format!("{:016x}", v.hash64).contains(&needle)
                        {
                            continue;
                        }
                        let cat_slug = vehicle_category_slug(&v.category, &v.name);
                        items.push(MenuItem::option(
                            &v.name,
                            Action::SpawnBuiltInVehicle(idx),
                            &format!("Auto-streams & spawns 0x{:016X} right in front of player", v.hash64),
                            true,
                        ).with_preview_spec(PreviewSpec {
                            kind: PreviewKind::Vehicle,
                            title: v.name.clone(),
                            subtitle: format!("Built-In Cheat  •  0x{:08X}", (v.hash64 >> 32) as u32),
                            badge: cat_slug.to_ascii_uppercase(),
                            exact_slug: slugify(&v.name),
                            hash_hex: format!("{:016x}", v.hash64),
                            category_slug: cat_slug.into(),
                        }));
                    }
                }
            }

            SubmenuId::VehicleCustoms => {
                let preview = Rgba::new(self.veh_custom_rgb[0], self.veh_custom_rgb[1], self.veh_custom_rgb[2], 255);
                let preview2 = Rgba::new(self.veh_sec_rgb[0], self.veh_sec_rgb[1], self.veh_sec_rgb[2], 255);
                let preview_neon = Rgba::new(self.veh_neon_rgb[0], self.veh_neon_rgb[1], self.veh_neon_rgb[2], 255);
                items.push(MenuItem::option("Max Upgrade & Repair (All)", Action::MaxUpgradeVehicle, "Applies Mod Kit, Subwoofer, Neon, 0% wash, full repair & 2.0x engine boost!", true));
                items.push(MenuItem::option("Fix & Wash Vehicle", Action::VehicleRepair, "Instantly repairs body, engine & washes dirt to 0%", true));
                items.push(MenuItem::submenu("Extras (1-13) & Per-Channel Neon", SubmenuId::VehicleExtras, "Toggle Vehicle Extras #1-#13, Subwoofer (bit 25) & L/R/F/B Neon Tubes!", true));
                items.push(MenuItem::submenu("Saved Vehicles", SubmenuId::SavedVehicles, "Save & load custom vehicle builds to menyooStuff/Vehicles/", true));
                items.push(MenuItem::option(&format!("Saved Build Plate Label: [{}]", self.veh_plate_text), Action::OpenTextPrompt(TextPromptKind::CustomPlate), "8-char label stored in Saved Vehicles JSON (cosmetic build tag; not live plate mesh text)!", true));
                items.push(MenuItem::toggle("Vehicle Invincibility", self.veh_invincible, Action::ToggleVehInvincible, "Native damage-proof God Mode for current/last vehicle", true));
                items.push(MenuItem::toggle("Rainbow Paint Mode", self.veh_rainbow, Action::ToggleVehRainbow, "Smooth 30 Hz HSV rainbow primary paint cycle!", true));
                items.push(MenuItem::sep("---Mods, Handling & Wash (LIVE)---"));
                items.push(MenuItem::slider("Mod Kit ID", format!("Kit #{}", self.veh_mod_kit), Action::AdjustVehModKit, "Applies CVehicleModComp::SetModKit + ApplyVariation (0 - 32) live!", true));
                items.push(MenuItem::slider("Livery / Trim Index", format!("Liv #{}", self.veh_livery), Action::AdjustVehLivery, "Native vehicle livery variation byte (0 - 31) live!", true));
                items.push(MenuItem::slider("Paint Gloss / Sheen", format!("{}%", (self.veh_gloss * 100.0).round() as u32), Action::AdjustVehGloss, "Native shader gloss & wet clearcoat finish (0% Dry - 100% Showroom)!", true));
                items.push(MenuItem::slider("Window / Clearcoat Tint", format!("{}%", (self.veh_tint_param * 100.0).round() as u32), Action::AdjustVehTintParam, "Native veh_set_shader_tint_param window & clearcoat tint (0% - 100%)!", true));
                items.push(MenuItem::slider("Vehicle Opacity (Alpha)", format!("{}", self.veh_alpha), Action::AdjustVehAlpha, "Live SetEntityAlpha on vehicle (0 Cloaked - 255 Solid)!", true));
                items.push(MenuItem::toggle("Bulletproof Tires", self.veh_bulletproof_tires, Action::ToggleVehBulletproofTires, "Native SET_VEHICLE_TYRES_CAN_BURST(false) on CVehicleWheelComp!", true));
                items.push(MenuItem::toggle("Drift / Low-Grip Tires", self.veh_drift_mode, Action::ToggleVehDriftMode, "Native SET_VEHICLE_REDUCE_GRIP(true) for effortless powerslides!", true));
                items.push(MenuItem::slider("Tire Grip Multiplier", format!("{:.2}x", self.veh_grip_mult), Action::AdjustVehGripMult, "Native CVehicleWheelComp grip scale (0.25x - 2.50x)", true));
                items.push(MenuItem::slider("Engine Power Multiplier", format!("{:.2}x", self.veh_power_mult), Action::AdjustVehPowerMult, "Acceleration & top-speed thrust boost (0.5x - 10.0x)", true));
                items.push(MenuItem::slider("Dirt / Mud Level", format!("{}%", (self.veh_dirt_level * 100.0).round() as u32), Action::AdjustVehDirtLevel, "LIVE vehicle dirt & mud shader intensity (0% Clean - 100% Swamp)", true));
                items.push(MenuItem::sep("---Underglow Neon Kit (LIVE)---"));
                items.push(MenuItem::toggle("Neon Lights (All 4 Sides)", self.veh_neon_enabled, Action::ToggleVehNeon, "LIVE toggles Left, Right, Front & Back neon underglow channels!", true));
                items.push(MenuItem::toggle("  Neon Tube: Left", self.veh_neon_channels[0], Action::ToggleVehNeonChannel(0), "Native veh_set_neon_channels Left tube toggle!", true));
                items.push(MenuItem::toggle("  Neon Tube: Right", self.veh_neon_channels[1], Action::ToggleVehNeonChannel(1), "Native veh_set_neon_channels Right tube toggle!", true));
                items.push(MenuItem::toggle("  Neon Tube: Front", self.veh_neon_channels[2], Action::ToggleVehNeonChannel(2), "Native veh_set_neon_channels Front tube toggle!", true));
                items.push(MenuItem::toggle("  Neon Tube: Back", self.veh_neon_channels[3], Action::ToggleVehNeonChannel(3), "Native veh_set_neon_channels Rear tube toggle!", true));
                items.push(MenuItem::toggle("Rainbow Underglow Neon", self.veh_rainbow_neon, Action::ToggleVehRainbowNeon, "LIVE 30 Hz HSV rainbow neon cycle across all 4 underglow tubes!", true));
                items.push(MenuItem::slider("Neon Red", format!("{}", self.veh_neon_rgb[0]), Action::AdjustVehNeonR, "Live vehicle underglow neon Red channel (0 - 255)", true).with_preview(preview_neon));
                items.push(MenuItem::slider("Neon Green", format!("{}", self.veh_neon_rgb[1]), Action::AdjustVehNeonG, "Live vehicle underglow neon Green channel (0 - 255)", true).with_preview(preview_neon));
                items.push(MenuItem::slider("Neon Blue", format!("{}", self.veh_neon_rgb[2]), Action::AdjustVehNeonB, "Live vehicle underglow neon Blue channel (0 - 255)", true).with_preview(preview_neon));
                items.push(MenuItem::sep("---Primary Paint RGB (LIVE)---"));
                items.push(MenuItem::slider("Primary Red", format!("{}", self.veh_custom_rgb[0]), Action::AdjustVehCustomR, "Live vehicle primary paint Red channel (0 - 255)", true).with_preview(preview));
                items.push(MenuItem::slider("Primary Green", format!("{}", self.veh_custom_rgb[1]), Action::AdjustVehCustomG, "Live vehicle primary paint Green channel (0 - 255)", true).with_preview(preview));
                items.push(MenuItem::slider("Primary Blue", format!("{}", self.veh_custom_rgb[2]), Action::AdjustVehCustomB, "Live vehicle primary paint Blue channel (0 - 255)", true).with_preview(preview));
                items.push(MenuItem::sep("---Secondary Paint RGB (LIVE)---"));
                items.push(MenuItem::slider("Secondary Red", format!("{}", self.veh_sec_rgb[0]), Action::AdjustVehSecR, "Live vehicle secondary paint Red channel (0 - 255)", true).with_preview(preview2));
                items.push(MenuItem::slider("Secondary Green", format!("{}", self.veh_sec_rgb[1]), Action::AdjustVehSecG, "Live vehicle secondary paint Green channel (0 - 255)", true).with_preview(preview2));
                items.push(MenuItem::slider("Secondary Blue", format!("{}", self.veh_sec_rgb[2]), Action::AdjustVehSecB, "Live vehicle secondary paint Blue channel (0 - 255)", true).with_preview(preview2));
                items.push(MenuItem::sep("---Neon Colour Presets---"));
                for (idx, (name, rgb)) in PRESET_COLOURS.iter().enumerate() {
                    let matched = self.veh_neon_enabled && self.veh_neon_rgb == *rgb;
                    items.push(MenuItem::tick(
                        &format!("Neon: {name}"),
                        matched,
                        Action::ApplyVehNeonPreset(idx),
                        "Enable underglow neon & apply preset colour live",
                        true,
                    ).with_preview(Rgba::new(rgb[0], rgb[1], rgb[2], 255)));
                }
                items.push(MenuItem::sep("---Primary Paint Presets---"));
                for (idx, (name, rgb)) in PRESET_COLOURS.iter().enumerate() {
                    let matched = !self.veh_rainbow && self.veh_custom_rgb == *rgb;
                    items.push(MenuItem::tick(
                        name,
                        matched,
                        Action::ApplyVehPaintPreset(idx),
                        "Apply custom Primary RGB paint live to vehicle shader",
                        true,
                    ).with_preview(Rgba::new(rgb[0], rgb[1], rgb[2], 255)));
                }
                items.push(MenuItem::sep("---Secondary Paint Presets---"));
                for (idx, (name, rgb)) in PRESET_COLOURS.iter().enumerate() {
                    let matched = self.veh_sec_rgb == *rgb;
                    items.push(MenuItem::tick(
                        &format!("2nd: {name}"),
                        matched,
                        Action::ApplyVehSecPreset(idx),
                        "Apply custom Secondary RGB paint live to vehicle shader",
                        true,
                    ).with_preview(Rgba::new(rgb[0], rgb[1], rgb[2], 255)));
                }
            }

            SubmenuId::VehicleExtras => {
                let sub_on = (self.veh_mod_bits_mask & (1u64 << 25)) != 0;
                items.push(MenuItem::sep("---Per-Channel Underglow Neon---"));
                items.push(MenuItem::toggle("Neon Left Channel", self.veh_neon_channels[0], Action::ToggleVehNeonChannel(0), "Native veh_set_neon_channels Left tube toggle!", true));
                items.push(MenuItem::toggle("Neon Right Channel", self.veh_neon_channels[1], Action::ToggleVehNeonChannel(1), "Native veh_set_neon_channels Right tube toggle!", true));
                items.push(MenuItem::toggle("Neon Front Channel", self.veh_neon_channels[2], Action::ToggleVehNeonChannel(2), "Native veh_set_neon_channels Front tube toggle!", true));
                items.push(MenuItem::toggle("Neon Back Channel", self.veh_neon_channels[3], Action::ToggleVehNeonChannel(3), "Native veh_set_neon_channels Rear tube toggle!", true));
                items.push(MenuItem::sep("---Audio & Roof / Trim Extras---"));
                items.push(MenuItem::toggle("Subwoofer System (Mod 25)", sub_on, Action::ToggleVehModBit(25), "Native eVehicleModType::Subwoofer (bit 25) toggle!", true));
                for extra_id in 1..=13u32 {
                    let on = (self.veh_extras_mask & (1u32 << extra_id)) != 0;
                    items.push(MenuItem::toggle(
                        &format!("Vehicle Extra #{extra_id}"),
                        on,
                        Action::ToggleVehExtra(extra_id),
                        "Native symmetrical Vehicle Extra setter/clearer (rollbar, roof, luggage, lightbar)!",
                        true,
                    ));
                }
            }

            SubmenuId::VehicleDoors => {
                items.push(MenuItem::option("Open All Doors", Action::VehicleDoorsAll(0), "Swings open all doors, hood & trunk live!", true));
                items.push(MenuItem::option("Shut All Doors", Action::VehicleDoorsAll(1), "Closes all doors, hood & trunk cleanly!", true));
                items.push(MenuItem::option("Pop / Detach All Doors", Action::VehicleDoorsAll(2), "Detaches all doors from vehicle hinges!", true));
                items.push(MenuItem::option("Latch Open Hood / Roof", Action::VehicleDoorLatch(4, true), "Native veh_set_door_control latch open on hood/convertible slot!", true));
                items.push(MenuItem::option("Latch Open Trunk / Tailgate", Action::VehicleDoorLatch(5, true), "Native veh_set_door_control latch open on trunk slot!", true));
                items.push(MenuItem::sep("---Individual Doors---"));
                const DOOR_NAMES: &[&str] = &[
                    "Front Left (Driver)",
                    "Front Right (Passenger)",
                    "Rear Left",
                    "Rear Right",
                    "Hood / Bonnet",
                    "Trunk / Boot",
                ];
                for (idx, name) in DOOR_NAMES.iter().enumerate() {
                    items.push(MenuItem::option(
                        &format!("Open {name}"),
                        Action::VehicleDoorSingle(0, idx as i32),
                        "Opens this specific door via native veh_door_open",
                        true,
                    ));
                    items.push(MenuItem::option(
                        &format!("Shut {name}"),
                        Action::VehicleDoorSingle(1, idx as i32),
                        "Shuts this specific door via native veh_door_shut",
                        true,
                    ));
                }
            }

            SubmenuId::SavedVehicles => {
                items.push(MenuItem::option("Save Current Vehicle Build...", Action::OpenTextPrompt(TextPromptKind::SaveCustomVehicle), "Saves hash64, Primary/Secondary RGB, Mod Kit, Dirt & Power to menyooStuff/Vehicles/", true));
                items.push(MenuItem::sep(&format!("---Saved Rides ({})---", self.saved_vehicles.len())));
                if self.saved_vehicles.is_empty() {
                    items.push(MenuItem::tag("No Saved Rides Yet", "Empty".into(), "Use 'Save Current Vehicle Build...' above to persist your ride!", true));
                } else {
                    for (idx, name) in self.saved_vehicles.iter().enumerate() {
                        let cat_slug = vehicle_category_slug("Cars", name);
                        items.push(MenuItem::option(
                            name,
                            Action::LoadSavedVehicle(idx),
                            "Loads & spawns saved custom vehicle with paint, mods & tuning!",
                            true,
                        ).with_preview_spec(PreviewSpec {
                            kind: PreviewKind::Vehicle,
                            title: name.clone(),
                            subtitle: "Saved Apex Customs Build".into(),
                            badge: "SAVED".into(),
                            exact_slug: slugify(name),
                            hash_hex: String::new(),
                            category_slug: cat_slug.into(),
                        }));
                    }
                }
            }

            SubmenuId::TeleportOptions => {
                let wp_dist_str = match (self.world.waypoint_xyz, self.world.player_xyz) {
                    (Some([wx, wy, _]), Some([px, py, _])) => {
                        let d = (wx - px).hypot(wy - py);
                        format!("ACTIVE ({wx:.0}, {wy:.0}) [{d:.0}m] — Safe HeightMap Ground-Z! Press Enter or F6 anytime!")
                    }
                    (Some([wx, wy, _]), None) => {
                        format!("ACTIVE ({wx:.0}, {wy:.0}) — Safe HeightMap Ground-Z! Press Enter or F6 anytime!")
                    }
                    (None, _) => {
                        "No pin active — Open Pause Map (Esc/Start) -> Place Pin, OR open Waypoint Manager below (Shift+F6)!".into()
                    }
                };
                items.push(MenuItem::option("Teleport To Waypoint [F6]", Action::TeleportWaypoint, &wp_dist_str, true));
                items.push(MenuItem::toggle("Auto-Teleport To Waypoint", self.auto_tp_waypoint, Action::ToggleAutoTpWaypoint, "Automatically warps you (and your car!) onto solid ground the instant you place a new map pin!", true));
                items.push(MenuItem::submenu("Waypoint Manager [Shift+F6]", SubmenuId::WaypointManager, "Full Waypoint Menu: Drop pins by X/Y, Landmark, Favourite, Ahead, Auto-Pilot & F6 Hotkey!", true));
                items.push(MenuItem::option("Teleport To Nearest Map POI / Club Blip", Action::TeleportNearestPoiBlip, "Scans live g_BlipPool for the nearest map venue/POI blip & warps safely onto solid ground!", true));
                items.push(MenuItem::option("Forward (+5m)", Action::TeleportForward, "Warp 5 metres ahead along your live 3D heading (+ vehicle!)", true));
                items.push(MenuItem::option("Into Nearest Vehicle", Action::TeleportNearestVehicle, "Finds closest live CVehicle* and warps you straight into the driver's seat!", true));
                items.push(MenuItem::toggle("Display Coords (XYZH)", self.cfg.display_xyzh, Action::ToggleDisplayXyzh, "Show live X / Y / Z / Heading HUD in top-right", true));
                items.push(MenuItem::sep("---Ready To Go---"));
                items.push(MenuItem::submenu(&format!("Metro Landmarks ({} Spots)", METRO_LOCATIONS.len()), SubmenuId::TeleportMetro, "Metro landmarks, beaches, harbor, clubs, nightlife districts, airstrips & skydive launches!", true));
                items.push(MenuItem::sep("---Custom---"));
                items.push(MenuItem::submenu("Custom Coordinates", SubmenuId::TeleportCustomCoords, "Dial exact X / Y / Z world coordinates", true));
                items.push(MenuItem::submenu("Favourites", SubmenuId::TeleportFavourites, "Save and recall custom locations", true));
            }

            SubmenuId::WaypointManager => {
                let status_val = match (self.world.waypoint_xyz, self.world.player_xyz) {
                    (Some([wx, wy, _]), Some([px, py, _])) => {
                        format!("{wx:.0}, {wy:.0} ({:.0}m)", (wx - px).hypot(wy - py))
                    }
                    (Some([wx, wy, _]), None) => format!("{wx:.0}, {wy:.0}"),
                    (None, _) => "None".into(),
                };
                items.push(MenuItem::tag(
                    "Active Waypoint",
                    status_val,
                    "Place a pin on the Pause Map (Esc/Start -> Map), or drop one below!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Teleport To Waypoint [F6]",
                    Action::TeleportWaypoint,
                    "LIVE Safe HeightMap + Collision-Settle warp to your active map/GPS waypoint (+ vehicle)!",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Auto-Teleport To Waypoint",
                    self.auto_tp_waypoint,
                    Action::ToggleAutoTpWaypoint,
                    "Place a pin anywhere on the Pause Map and warp there automatically on solid ground!",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "F6 / Shift+F6 Hotkeys",
                    self.waypoint_hotkey_f6,
                    Action::ToggleWaypointHotkey,
                    "F6 = Instant Waypoint Teleport | Shift+F6 = Open Waypoint Manager directly (even when menu is closed)!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Auto-Pilot: Drive To Waypoint",
                    Action::AutoPilotDriveToWaypoint,
                    "AI drives your current vehicle straight to the active map/GPS waypoint!",
                    true,
                ));
                items.push(MenuItem::sep("---Drop / Plot Waypoint---"));
                items.push(MenuItem::option(
                    "Drop Waypoint By X, Y...",
                    Action::OpenTextPrompt(TextPromptKind::WaypointCoords),
                    "Type exact X, Y coordinates to drop a live map & GPS waypoint pin!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Drop Waypoint Ahead (+120m)",
                    Action::SetWaypointAhead,
                    "Plots a live map & GPS waypoint 120m ahead of your heading!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Drop Waypoint Ahead (+500m)",
                    Action::SetWaypointAhead500,
                    "Plots a live map & GPS waypoint 500m ahead of your heading!",
                    true,
                ));
                items.push(MenuItem::submenu(
                    &format!("Drop Waypoint At Landmark ({})", METRO_LOCATIONS.len()),
                    SubmenuId::WaypointLandmarks,
                    "Pick any Metro landmark or club district to plot a live GPS route & map pin!",
                    true,
                ));
                items.push(MenuItem::submenu(
                    "Drop Waypoint At Favourite",
                    SubmenuId::WaypointFavourites,
                    "Plot a live GPS route & map pin to any of your saved Favourites!",
                    true,
                ));
                items.push(MenuItem::sep("---Manage Pin---"));
                items.push(MenuItem::option(
                    "Save Active Waypoint To Favourites...",
                    Action::OpenTextPrompt(TextPromptKind::WaypointFavName),
                    "Bookmark your current active map waypoint to menyooStuff/Favourites.ini!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Clear Active Waypoint",
                    Action::ClearWaypoint,
                    "Clears the active map & GPS waypoint via native set_waypoint_off!",
                    true,
                ));
            }

            SubmenuId::WaypointLandmarks => {
                for (idx, (name, c)) in METRO_LOCATIONS.iter().enumerate() {
                    items.push(MenuItem::option(
                        name,
                        Action::SetWaypointPreset(idx),
                        &format!("Plot GPS Waypoint -> ({:.0}, {:.0}) [Press F6 to warp!]", c[0], c[1]),
                        true,
                    ));
                }
            }

            SubmenuId::WaypointFavourites => {
                if self.favourite_coords.is_empty() {
                    items.push(MenuItem::tag(
                        "No Saved Favourites",
                        "Empty".into(),
                        "Save a spot in Teleport & Waypoints -> Favourites first!",
                        true,
                    ));
                } else {
                    for (idx, fav) in self.favourite_coords.iter().enumerate() {
                        items.push(MenuItem::option(
                            &fav.name,
                            Action::SetWaypointFavourite(idx),
                            &format!("Plot GPS Waypoint -> ({:.0}, {:.0}) [Press F6 to warp!]", fav.coords[0], fav.coords[1]),
                            true,
                        ));
                    }
                }
            }

            SubmenuId::TeleportMetro => {
                for (idx, (name, c)) in METRO_LOCATIONS.iter().enumerate() {
                    items.push(MenuItem::option(
                        name,
                        Action::TeleportPreset(idx),
                        &format!("LIVE Warp -> XYZ: {:.1}, {:.1}, {:.1}", c[0], c[1], c[2]),
                        true,
                    ));
                }
            }

            SubmenuId::TeleportCustomCoords => {
                items.push(MenuItem::option("Grab Live Player XYZ", Action::GrabLiveCoords, "Copy live CPed X/Y/Z into sliders via rvas.json", true));
                items.push(MenuItem::option("Input X, Y, Z...", Action::OpenTextPrompt(TextPromptKind::CustomCoords), "Type exact coordinates directly (e.g. 1420, -1840, 12.5)", true));
                items.push(MenuItem::slider("  X", format!("{:.1}", self.custom_coords[0]), Action::AdjustCoordX, "Adjust X coordinate (+/- 10m)", true));
                items.push(MenuItem::slider("  Y", format!("{:.1}", self.custom_coords[1]), Action::AdjustCoordY, "Adjust Y coordinate (+/- 10m)", true));
                items.push(MenuItem::slider("  Z", format!("{:.1}", self.custom_coords[2]), Action::AdjustCoordZ, "Adjust Z altitude (+/- 5m)", true));
                items.push(MenuItem::option("Apply Teleport", Action::ApplyCustomCoords, "Warps cleanly via CEntity::SetMatrix + UpdateWorldPosition (no snap-back)", true));
                items.push(MenuItem::option("Save To Favourites...", Action::OpenTextPrompt(TextPromptKind::FavouriteName), "Type custom name and persist to menyooStuff/Favourites.ini", true));
            }

            SubmenuId::TeleportFavourites => {
                items.push(MenuItem::option("Save Named Spot...", Action::OpenTextPrompt(TextPromptKind::FavouriteName), "Type custom bookmark name for current XYZ", true));
                items.push(MenuItem::option("Quick Save Current XYZ", Action::SaveFavouriteCoord, "Quickly add current coordinates to Favourites.ini", true));
                items.push(MenuItem::sep("---Saved Locations---"));
                for (idx, fav) in self.favourite_coords.iter().enumerate() {
                    items.push(MenuItem::option(
                        &fav.name,
                        Action::ApplyFavouriteCoord(idx),
                        &format!("LIVE Warp -> XYZ: {:.1}, {:.1}, {:.1}", fav.coords[0], fav.coords[1], fav.coords[2]),
                        true,
                    ));
                }
            }

            SubmenuId::WeaponOptions => {
                items.push(MenuItem::sep("---Trigger & Reticle---"));
                if !proxy {
                    items.push(MenuItem::toggle("Rapid-Fire Trigger", self.rapid_fire, Action::ToggleRapidFire, "Pulses RT automatically while firing", true));
                    items.push(MenuItem::slider("Rapid-Fire Rate", format!("{} Hz", self.rapid_fire_hz), Action::AdjustRapidFireHz, "Trigger pulse rate (4 - 25 Hz)", true));
                }
                items.push(MenuItem::slider("Custom Reticle", CROSSHAIR_STYLES[self.cfg.crosshair_style].into(), Action::CycleCrosshair, "On-screen custom crosshair overlay", true));
                items.push(MenuItem::sep("---Live Ammo & Melee Hax---"));
                items.push(MenuItem::toggle("Explosive Ammo", self.wep_explosive, Action::ToggleExplosiveBullets, "LIVE native PLAYER_RESET_FLAG_EXPLOSIVE_AMMO_ON every frame!", true));
                items.push(MenuItem::toggle("Fire Ammo", self.wep_fire, Action::ToggleFireAmmo, "LIVE native PLAYER_RESET_FLAG_FIRE_AMMO_ON every frame!", true));
                items.push(MenuItem::toggle("Explosive Melee", self.wep_explosive_melee, Action::ToggleExplosiveMelee, "LIVE native PLAYER_RESET_FLAG_EXPLOSIVE_MELEE_ON every frame!", true));
                items.push(MenuItem::sep("---Special Physics & Launcher Guns---"));
                items.push(MenuItem::submenu("Gravity Gun (Aim & Launch)", SubmenuId::GravityGun, "Aim (RMB/LT) to levitate cars, NPCs & props smoothly; Fire (LMB/RT) to launch!", true));
                items.push(MenuItem::submenu("Vehicle Launch Gun", SubmenuId::VehicleLaunchGun, "Fires live cars nose-first along your crosshair with a safe 10-car cleanup ring!", true));
                items.push(MenuItem::sep("---Arsenal (Physical Inventory Slots)---"));
                items.push(MenuItem::option(
                    "Give Balanced Wheel Loadout",
                    Action::GiveTacticalLoadout,
                    "Grants & equips 12 balanced weapons across Pistols, SMGs, Rifles, Shotguns, Heavy & Melee!",
                    true,
                ).with_preview_spec(PreviewSpec {
                    kind: PreviewKind::Weapon,
                    title: "Balanced Tactical Loadout".into(),
                    subtitle: "12 Multi-Class Firearms + Max Reserve Ammo".into(),
                    badge: "LOADOUT".into(),
                    exact_slug: "balanced_loadout".into(),
                    hash_hex: String::new(),
                    category_slug: "rifles".into(),
                }));
                items.push(MenuItem::option("Refill All Ammo", Action::RefillAllAmmo, "Tops up active clip & carried reserve ammo via secondary ammo inventory!", true));
                items.push(MenuItem::option("Remove All Weapons", Action::RemoveAllWeapons, "LIVE SwissTable weapon removal clearing carried weapons from CPedInventory!", true));
                items.push(MenuItem::sep("---Weapon Maintenance & Wear---"));
                items.push(MenuItem::submenu(
                    &format!("Weapon Attachments & Optics ({})", self.live_attachments.len()),
                    SubmenuId::WeaponAttachments,
                    "Scan & equip live Sandbox Engine Weapon Attachments, Scopes, Suppressors & Grips!",
                    true,
                ));
                items.push(MenuItem::toggle("No Weapon Degradation", self.wep_no_degradation, Action::ToggleNoWepDegradation, "Locks degradation bit OFF + PCF_IgnoreWeaponDegradation (294) + auto-clean!", true));
                items.push(MenuItem::option("Clean Active Weapon (0% Wear)", Action::CleanActiveWeapon, "Zeroes active weapon degradation float & clears rust/mud/soot bits!", true));
                items.push(MenuItem::slider("Weapon Soot Wear", format!("{}%", (self.wep_soot * 100.0).round() as u32), Action::AdjustWeaponSoot, "Live CWeaponComponentDegradation Soot channel (0% - 100%)!", true));
                items.push(MenuItem::slider("Weapon Dirt / Mud Wear", format!("{}%", (self.wep_dirt * 100.0).round() as u32), Action::AdjustWeaponDirt, "Live CWeaponComponentDegradation Dirt/Mud channel (0% - 100%)!", true));
                items.push(MenuItem::slider("Weapon Rust Wear", format!("{}%", (self.wep_rust * 100.0).round() as u32), Action::AdjustWeaponRust, "Live CWeaponComponentDegradation Rust channel (0% - 100%)!", true));
                items.push(MenuItem::toggle("Weapon Flashlight / Laser", self.wep_flashlight, Action::ToggleWeaponFlashlight, "Native CWeaponComponentFlashlight toggle on active firearm!", true));
                items.push(MenuItem::toggle("Fast / Unpenalized Reloads", self.wep_fast_reload, Action::ToggleFastReloadFlag, "Sets PCF_DisableReloadMultiplier (424) removing sluggish reload penalties!", true));
                items.push(MenuItem::option("Cycle Active Ammo Variant", Action::CycleWeaponAmmoType, "Auto-grants & switches weapon ammo (Standard / Express / HP / AP)!", true));
                items.push(MenuItem::slider(
                    "Explosion Type (69-Tag Engine)",
                    EXPLOSION_TAGS[self.explosion_tag_idx % EXPLOSION_TAGS.len()].1.into(),
                    Action::CycleExplosionTag,
                    "Select Lightning Strike, Firework, Water Hydrant, Molotov, Gas, Dynamite & more for Fun/Veh Guns!",
                    true,
                ));
                items.push(MenuItem::toggle("Soft-Lock Aimbot (RMB+LMB / LT+RT)", self.wep_aimbot, Action::ToggleAimbot, "Crosshair aim assist: hold Aim + Fire (KB+M or Controller) for lethal strike on aimed ped!", true));
                items.push(MenuItem::toggle("Triggerbot (Auto-Fire on RMB / LT)", self.wep_triggerbot, Action::ToggleTriggerbot, "Automatically fires lethal hit when aiming crosshair (RMB or LT) over any hostile NPC!", true));
                items.push(MenuItem::toggle("Tranquilizer / Knockout Rounds", self.wep_tranq_rounds, Action::ToggleTranqRounds, "Non-lethal LMB / RT rounds knock down & surrender aimed NPCs without killing!", true));
                items.push(MenuItem::slider("Fun Gun Mode (18 Guns)", FUN_GUN_MODES[self.fun_gun_mode % FUN_GUN_MODES.len()].into(), Action::CycleFunGunMode, "18 Fun Guns (LMB or Gamepad RT): Teleport, Gravity, Airstrike, Soul-Switch, Revive, Rope & Paintball!", true));
                items.push(MenuItem::toggle("Infinite Ammo", self.wep_inf_ammo, Action::ToggleInfAmmo, "LIVE native SetWeaponInfiniteAmmo on active & carried weapons!", true));
                items.push(MenuItem::toggle("No Reload", self.wep_no_reload, Action::ToggleNoReload, "LIVE native SetPedInfiniteAmmoClip + real SetAmmoInClip (clean normal reload when OFF)!", true));
                items.push(MenuItem::toggle("One-Hit Kill", self.wep_one_hit, Action::ToggleOneHitKill, "LIVE 100.0x player weapon damage multiplier on CPed combat comp!", true));
                items.push(MenuItem::slider("Damage Multiplier", format!("{:.1}x", self.wep_damage_mult), Action::AdjustWeaponDamage, "LIVE scale player weapon damage output (1.0x - 10.0x)", true));
                let scan_w_lbl = if self.live_weapons.is_empty() {
                    "Scan Live Sandbox Engine Weapon Table".into()
                } else {
                    format!("Rescan Live Weapons ({} Found)", self.live_weapons.len())
                };
                items.push(MenuItem::option(&scan_w_lbl, Action::ScanLiveWeapons, "Walks g_WeaponInfoTable & g_ItemInfoTable in RAM to list ALL weapons", true));
                let wcat_lbl = WEAPON_CATEGORIES[self.wep_category_idx % WEAPON_CATEGORIES.len()];
                items.push(MenuItem::slider("Weapon Category", wcat_lbl.into(), Action::CycleWeaponCategory, "Filter arsenal by Pistols, SMGs, Rifles, Shotguns, Heavy or Melee", true));
                let wsearch_lbl = if self.weapon_search.is_empty() {
                    "Search Weapons...".into()
                } else {
                    format!("Search: \"{}\"", self.weapon_search)
                };
                items.push(MenuItem::option(&wsearch_lbl, Action::OpenTextPrompt(TextPromptKind::WeaponSearch), "Type to filter all discovered Sandbox Engine weapons by name or hash", true));
                if !self.weapon_search.is_empty() {
                    items.push(MenuItem::option("Clear Weapon Search", Action::ClearWeaponSearch, "Show full uncapped weapon catalog", true));
                }
                if !self.live_weapons.is_empty() {
                    let shown = self.filtered_wep_indices.len();
                    let header = if shown == self.live_weapons.len() {
                        format!("---All Discovered Weapons ({shown})---")
                    } else {
                        format!("---Discovered Weapons ({shown} / {})---", self.live_weapons.len())
                    };
                    items.push(MenuItem::sep(&header));
                    for &idx in &self.filtered_wep_indices {
                        let w = &self.live_weapons[idx];
                        let w_slug = weapon_category_slug(&w.category);
                        let desc = if w.model_name.is_empty() {
                            format!("Give & equip [{}] 0x{:08X} (ammo_types={}) via CPedInventory", w.category, w.hash32, w.ammo_types)
                        } else {
                            format!("Give & equip [{}] {} (0x{:08X}, ammo_types={}) via CPedInventory", w.category, w.model_name, w.hash32, w.ammo_types)
                        };
                        let row_label = truncate_menu_label(&w.name, 36);
                        items.push(MenuItem::option(
                            &row_label,
                            Action::GiveLiveWeapon(idx),
                            &desc,
                            true,
                        ).with_preview_spec(PreviewSpec {
                            kind: PreviewKind::Weapon,
                            title: w.name.clone(),
                            subtitle: format!("{}  •  0x{:08X}", w.category, w.hash32),
                            badge: w_slug.to_ascii_uppercase(),
                            exact_slug: slugify(&w.name),
                            hash_hex: format!("{:08x}", w.hash32),
                            category_slug: w_slug.into(),
                        }));
                    }
                    if shown == 0 {
                        items.push(MenuItem::tag("No Weapons Match Filter", "0 Found".into(), "Clear Weapon Search or change Weapon Category above.", true));
                    }
                }
            }

            SubmenuId::GravityGun => {
                let st = hook::wave2_status();
                let held_lbl = match st.grav_held_kind {
                    1 => "Holding Vehicle",
                    2 => "Holding NPC",
                    3 => "Holding Prop",
                    _ => "Idle",
                };
                items.push(MenuItem::sep("---Gravity Gun Controls---"));
                items.push(MenuItem::toggle(
                    "Gravity Gun (RMB/LT Hold, LMB/RT Fire)",
                    self.gravity_gun_mode,
                    Action::ToggleGravityGun,
                    "Aim to smoothly levitate vehicles, NPCs & props; press Fire to blast forward!",
                    true,
                ));
                items.push(MenuItem::slider(
                    "Hold Distance",
                    format!("{:.1} m", self.gravity_gun_dist),
                    Action::AdjustGravityGunDist,
                    "Distance in front of the camera where levitated targets hover (4.0 - 25.0 m)",
                    true,
                ));
                items.push(MenuItem::slider(
                    "Launch Force",
                    format!("{:.0} m/s", self.gravity_gun_force),
                    Action::AdjustGravityGunForce,
                    "Forward launch velocity when firing a held entity (25 - 150 m/s)",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Include Props / Objects",
                    self.gravity_gun_include_props,
                    Action::ToggleGravityGunProps,
                    "Allow Gravity Gun to grab dynamic world props in addition to vehicles & NPCs",
                    true,
                ));
                items.push(MenuItem::sep("---Live Status---"));
                items.push(MenuItem::tag(
                    "Gravity Gun State",
                    held_lbl.into(),
                    "Shows whether a vehicle, NPC, or prop is currently levitated",
                    true,
                ));
            }

            SubmenuId::VehicleLaunchGun => {
                let st = hook::wave2_status();
                items.push(MenuItem::sep("---Vehicle Launch Gun---"));
                items.push(MenuItem::toggle(
                    "Vehicle Launch Gun (LMB / RT)",
                    self.car_launch_gun_mode,
                    Action::ToggleCarLaunchGun,
                    "Fires live vehicles nose-first 6.5m ahead along your aim ray (~300ms cooldown)!",
                    true,
                ));
                items.push(MenuItem::slider(
                    "Launch Speed",
                    format!("{:.0} m/s", self.car_launch_speed),
                    Action::AdjustCarLaunchSpeed,
                    "Initial forward muzzle velocity of launched vehicles (40 - 150 m/s)",
                    true,
                ));
                items.push(MenuItem::toggle(
                    "Randomize Vehicle Model",
                    self.car_launch_random,
                    Action::ToggleCarLaunchRandom,
                    "ON: launches random scanned road cars; OFF: launches your last selected vehicle",
                    true,
                ));
                items.push(MenuItem::option(
                    "Clear Launched Vehicles",
                    Action::ClearLaunchedVehicles,
                    "Destroys all active vehicles in the 10-car launcher FIFO ring",
                    true,
                ));
                items.push(MenuItem::sep("---Live Ring Status---"));
                items.push(MenuItem::tag(
                    "Active Launched Cars",
                    format!("{} / 10", st.launched_veh_count),
                    "Bounded FIFO ring auto-cleans oldest cars after 10 launches for zero memory bloat",
                    true,
                ));
            }

            SubmenuId::WaterSeaLevel => {
                let st = hook::wave2_status();
                const SEA_STATES: [(&str, i32); 6] = [
                    ("Default (-1)", -1),
                    ("Calm (0)", 0),
                    ("Light (2)", 2),
                    ("Choppy (5)", 5),
                    ("Storm (8)", 8),
                    ("Hurricane (12)", 12),
                ];
                let (wave_lbl, _) = SEA_STATES[self.water_sea_state_idx % SEA_STATES.len()];
                items.push(MenuItem::sep("---Global Sea Level (LIVE)---"));
                items.push(MenuItem::slider(
                    "Sea Level Offset (m)",
                    format!("{:+.1} m", self.sea_level_offset),
                    Action::AdjustSeaLevelOffset,
                    "Adjust global ocean & water quad height (-50.0 m .. +120.0 m, auto-restores on Reset/Unload)",
                    true,
                ));
                items.push(MenuItem::slider(
                    "Ocean Wave / Sea State",
                    wave_lbl.into(),
                    Action::CycleWaterSeaState,
                    "Override live ocean wave simulation intensity (-1 Default, 0 Calm .. 12 Hurricane)",
                    true,
                ));
                items.push(MenuItem::option(
                    "Reset Normal Water & Sea Level",
                    Action::ResetWaterAndSeaLevel,
                    "Restores exact snapshotted original water quad heights and default ocean wave state!",
                    true,
                ));
                items.push(MenuItem::sep("---Flood & Drain Presets---"));
                items.push(MenuItem::option("Normal Sea Level (0 m)", Action::SetSeaLevelPreset(0), "Restores baseline sea level (+0.0 m)", true));
                items.push(MenuItem::option("Ankle Flood (+3 m)", Action::SetSeaLevelPreset(3), "Raises sea level +3.0 m onto low coastal roads", true));
                items.push(MenuItem::option("Street Flood (+8 m)", Action::SetSeaLevelPreset(8), "Submerges downtown streets & beaches (+8.0 m)", true));
                items.push(MenuItem::option("Rooftop Flood (+25 m)", Action::SetSeaLevelPreset(25), "Floods multi-story buildings & overpasses (+25.0 m)", true));
                items.push(MenuItem::option("Atlantis Deep Flood (+60 m)", Action::SetSeaLevelPreset(60), "Extreme city-wide ocean flood (+60.0 m)", true));
                items.push(MenuItem::option("Drain Ocean (-50 m)", Action::SetSeaLevelPreset(-50), "Drops ocean level -50.0 m to explore the dry seabed!", true));
                items.push(MenuItem::sep("---Live Water Telemetry---"));
                items.push(MenuItem::tag(
                    "Snapshotted Water Quads",
                    format!("{}", st.water_quad_count),
                    "Original WaterQuad Z values safely backed up for lossless restore",
                    true,
                ));
            }

            SubmenuId::ZombieApocalypse => {
                let st = hook::wave2_status();
                items.push(MenuItem::sep("---Zombie Apocalypse Mode---"));
                items.push(MenuItem::toggle(
                    "Zombie Apocalypse Mode",
                    self.zombie_apocalypse_mode,
                    Action::ToggleZombieApocalypse,
                    "Disables cops & turns nearby NPCs into bloodied bare-handed melee zombies chasing you!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Spawn Zombie Horde (5)",
                    Action::SpawnZombieHorde,
                    "Spawns a staggered 5-zombie melee horde around you!",
                    true,
                ));
                items.push(MenuItem::option(
                    "Clear Zombie Horde",
                    Action::ClearZombieHorde,
                    "Destroys spawned horde zombies and resets conversion tracking",
                    true,
                ));
                items.push(MenuItem::sep("---Live Outbreak Status---"));
                items.push(MenuItem::tag(
                    "Spawned Horde / Converted",
                    format!("{} / {}", st.zombie_horde_count, st.zombie_converted_count),
                    "Active spawned horde members and converted nearby world NPCs",
                    true,
                ));
            }

            SubmenuId::WeaponAttachments => {
                items.push(MenuItem::toggle("Weapon Flashlight / Laser", self.wep_flashlight, Action::ToggleWeaponFlashlight, "Native CWeaponComponentFlashlight toggle on active firearm!", true));
                let scan_lbl = if self.live_attachments.is_empty() {
                    "Scan Live Weapon Attachments (RAM)".into()
                } else {
                    format!("Rescan Live Attachments ({} Found)", self.live_attachments.len())
                };
                items.push(MenuItem::option(&scan_lbl, Action::ScanLiveAttachments, "Scans g_WeaponComponentInfoTable (3D physical parts) + CInventoryItemCatalog!", true));
                if self.last_equipped_att_hash != 0 {
                    items.push(MenuItem::option(
                        &format!("Remove Last 3D Component (0x{:08X})", self.last_equipped_att_hash),
                        Action::RemoveLiveAttachment(usize::MAX),
                        "Detaches the last mounted physical 3D weapon component live via wep_comp_list_remove + wep_comp_apply!",
                        true,
                    ));
                }
                items.push(MenuItem::sep(&format!("---Discovered Attachments ({})---", self.live_attachments.len())));
                if self.live_attachments.is_empty() {
                    items.push(MenuItem::tag("No Attachments Scanned Yet", "Scan Above".into(), "Press Select on 'Scan Live Weapon Attachments' while in Story Mode!", true));
                } else {
                    for (idx, att) in self.live_attachments.iter().enumerate() {
                        let tag = if att.is_physical_comp { "3D" } else { "Mod" };
                        items.push(MenuItem::option(
                            &format!("{} [{} | {}]", att.name, tag, att.slot_kind),
                            Action::EquipLiveAttachment(idx),
                            &format!("Mount 0x{:08X} ({}) live on active firearm!", att.item_hash32, if att.is_physical_comp { "3D physical component" } else { "catalog attachment" }),
                            true,
                        ));
                    }
                }
            }

            SubmenuId::WeatherLighting => {
                items.push(MenuItem::sep("---Direct Engine Weather (LIVE)---"));
                let w_cur = self.world.weather_prev.map_or_else(
                    || "--".into(),
                    |id| {
                        self.live_weathers
                            .iter()
                            .find(|w| w.id == id)
                            .map_or_else(|| format!("#{id}"), |w| w.name.clone())
                    },
                );
                let sel_name = self
                    .live_weathers
                    .iter()
                    .find(|w| w.id == self.engine_weather_id)
                    .map_or_else(|| format!("#{}", self.engine_weather_id), |w| w.name.clone());
                items.push(MenuItem::slider("Engine Weather", format!("{sel_name} ({w_cur})"), Action::AdjustEngineWeatherId, "Select any discovered live Sandbox Engine weather type from g_Weather!", true));
                items.push(MenuItem::toggle("Lock Engine Weather", self.engine_weather_locked, Action::ToggleEngineWeatherLock, "Sets g_Weather force-lock byte to freeze transitions", true));
                items.push(MenuItem::option("Set Weather Now", Action::ApplyEngineWeatherNow, "Applies selected weather & lock via main-thread ForceWeather", true));
                items.push(MenuItem::option("Cycle Weather", Action::CycleEngineWeatherLive, "Triggers built-in Cheat #6 weather cycle on main thread", true));
                items.push(MenuItem::slider("Weather / Wind Intensity", format!("{:.2}x", self.weather_intensity), Action::AdjustWeatherIntensity, "Native weather_set_intensity + world_set_wind_or_scale (0.00 Calm - 2.00 Hurricane)!", true));
                items.push(MenuItem::toggle("Native Engine Night Vision FX", self.native_nightvision, Action::ToggleNativeNightVision, "Native Sandbox Engine engine gfx_set_nightvision_fx hardware night-vision toggle!", true));
                items.push(MenuItem::toggle("Native Engine Thermal FX", self.native_thermalvision, Action::ToggleNativeThermalVision, "Native Sandbox Engine engine gfx_set_thermal_fx hardware FLIR heat-vision toggle!", true));
                items.push(MenuItem::option("Launch Firework Show! (6 Bursts)", Action::LaunchFireworkShow, "Fires a celebratory 6-burst EXP_TAG_FIREWORK (21) show into the Vice sky!", true));
                items.push(MenuItem::option(
                    &format!("Rescan Live Weathers ({} Found)", self.live_weathers.len()),
                    Action::ScanLiveWeathers,
                    "Reads all CWeatherTypeFromXmlFile names dynamically from g_Weather RAM!",
                    true,
                ));
                if !self.live_weathers.is_empty() {
                    items.push(MenuItem::sep("---Live Sandbox Engine Weathers---"));
                    for (idx, w) in self.live_weathers.iter().enumerate() {
                        let active = self.world.weather_prev == Some(w.id);
                        let w_slug = weather_category_slug(&w.name);
                        items.push(MenuItem::tick(
                            &w.name,
                            active,
                            Action::ApplyLiveWeather(idx),
                            &format!("LIVE ForceWeather #{} ({}) on main simulation thread", w.id, w.short_name),
                            true,
                        ).with_preview_spec(PreviewSpec {
                            kind: PreviewKind::Weather,
                            title: w.name.clone(),
                            subtitle: format!("Weather ID #{}  •  {}", w.id, w.short_name),
                            badge: w_slug.to_ascii_uppercase(),
                            exact_slug: slugify(&w.name),
                            hash_hex: String::new(),
                            category_slug: w_slug.into(),
                        }));
                    }
                }
                if !proxy {
                    items.push(MenuItem::sep("---Mood Presets---"));
                    for (idx, p) in LIGHTING_PRESETS.iter().enumerate() {
                        let w_slug = weather_category_slug(p.name);
                        items.push(MenuItem::tick(
                            p.name,
                            self.active_lighting_preset == Some(idx) && !self.emp_blackout,
                            Action::ApplyLightingPreset(idx),
                            p.desc,
                            true,
                        ).with_preview_spec(PreviewSpec {
                            kind: PreviewKind::Weather,
                            title: p.name.to_owned(),
                            subtitle: p.desc.to_owned(),
                            badge: "LIGHTING".into(),
                            exact_slug: slugify(p.name),
                            hash_hex: String::new(),
                            category_slug: w_slug.into(),
                        }));
                    }
                    items.push(MenuItem::sep("---Ambient GI & SSAO---"));
                    items.push(MenuItem::slider("Ambient Brightness", format!("{:.2}", self.ambient_level), Action::AdjustAmbientLevel, "Indirect diffuse bounce brightness", true));
                    items.push(MenuItem::submenu("Ambient Sky Tint", SubmenuId::WeatherTint, "R/G/B sky light colour with swatch preview", true)
                        .with_preview(Rgba::new(self.ambient_tint[0], self.ambient_tint[1], self.ambient_tint[2], 255)));
                    items.push(MenuItem::slider("SSAO Strength", format!("{:.2}", self.ssao_strength), Action::AdjustSsaoStrength, "Screen-space crease shadow intensity", true));
                    items.push(MenuItem::slider("SSAO Radius", format!("{:.2} m", self.ssao_radius), Action::AdjustSsaoRadius, "World-space ambient occlusion radius", true));
                    items.push(MenuItem::toggle("Hemisphere Bounce", self.ambient_hemi, Action::ToggleAmbientHemi, "View-normal sky/ground lighting modulation", true));
                    items.push(MenuItem::toggle("EMP / Blackout", self.emp_blackout, Action::ToggleEmpBlackout, "Drops indirect GI light to pitch-black 0.00", true));
                    items.push(MenuItem::option("Reset Lighting", Action::ResetLighting, "Restore Run12 balanced cinematic lighting", true));
                }
            }

            SubmenuId::WeatherTint => {
                let preview = Rgba::new(self.ambient_tint[0], self.ambient_tint[1], self.ambient_tint[2], 255);
                items.push(MenuItem::slider("Red", format!("{}", self.ambient_tint[0]), Action::AdjustAmbientR, "Ambient red channel (0 - 255)", true).with_preview(preview));
                items.push(MenuItem::slider("Green", format!("{}", self.ambient_tint[1]), Action::AdjustAmbientG, "Ambient green channel (0 - 255)", true).with_preview(preview));
                items.push(MenuItem::slider("Blue", format!("{}", self.ambient_tint[2]), Action::AdjustAmbientB, "Ambient blue channel (0 - 255)", true).with_preview(preview));
                items.push(MenuItem::sep("---Presets---"));
                for (idx, (name, rgb)) in PRESET_COLOURS.iter().enumerate() {
                    let active = self.ambient_tint == *rgb;
                    items.push(MenuItem::tick(
                        name,
                        active,
                        Action::ApplyAmbientTintPreset(idx),
                        "Apply sky bounce colour tint",
                        true,
                    ).with_preview(Rgba::new(rgb[0], rgb[1], rgb[2], 255)));
                }
            }

            SubmenuId::TimeOptions => {
                const DAY_SPEEDS: &[&str] = &["Normal (5s/min)", "Slow (15s/min)", "Real-Time (1:1)", "Fast (1s/min)", "Timelapse (150ms/min)"];
                items.push(MenuItem::sep("---World Clock---"));
                items.push(MenuItem::slider("Hour", format!("{:02}", self.time_hour), Action::AdjustTimeHour, "Sets live Sandbox Engine world hour (00 - 23) via CClock::SetTime", true));
                items.push(MenuItem::slider("Minute", format!("{:02}", self.time_minute), Action::AdjustTimeMinute, "Sets live Sandbox Engine world minute (00 - 59) via CClock::SetTime", true));
                items.push(MenuItem::toggle("Pause Clock", self.time_paused, Action::TogglePauseClock, "Freezes/resumes Sandbox Engine sun & world clock via CClock::ms_isPausedForced", true));
                items.push(MenuItem::toggle("Sync With System", self.time_sync_system, Action::ToggleSyncClock, "Syncs Sandbox Engine world sky & clock to your Windows local time", true));
                items.push(MenuItem::slider("Day Cycle Speed", DAY_SPEEDS[self.clock_speed_idx % DAY_SPEEDS.len()].into(), Action::CycleDayCycleSpeed, "Adjusts CClock ms-per-game-minute speed", true));
                items.push(MenuItem::option("Dawn (06:00)", Action::ApplyTimePreset(6, 0), "Set world clock to Metro sunrise", true));
                items.push(MenuItem::option("Noon (12:00)", Action::ApplyTimePreset(12, 0), "Set world clock to high noon", true));
                items.push(MenuItem::option("Vice Sunset (18:45)", Action::ApplyTimePreset(18, 45), "Set world clock to golden Metro City sunset", true));
                items.push(MenuItem::option("Midnight (00:00)", Action::ApplyTimePreset(0, 0), "Set world clock to neon midnight", true));
                if !proxy {
                    items.push(MenuItem::sep("---Game Speed---"));
                    items.push(MenuItem::slider("Game Speed", format!("{:.2}x", self.timescale), Action::AdjustGameSpeed, "Monotonic QueryPerformanceCounter timescale (0.15x - 3.00x)", true));
                    items.push(MenuItem::toggle("Bullet Time On Aim", self.bullet_time_on_aim, Action::ToggleBulletTimeOnAim, "Slows game speed automatically while holding LT / Right-Click", true));
                    items.push(MenuItem::slider("Bullet Time Scale", format!("{:.2}x", self.bullet_time_scale), Action::AdjustBulletTimeScale, "Target timescale while aiming (0.15x - 0.75x)", true));
                    items.push(MenuItem::option("Reset Game Speed", Action::ResetGameSpeed, "Restore normal 1.00x real-time speed", true));
                }
                items.push(MenuItem::sep("---Clock HUD---"));
                items.push(MenuItem::toggle("Display Clock", self.cfg.display_clock, Action::ToggleDisplayClock, "Digital clock in top-right", true));
                items.push(MenuItem::toggle("24-Hour Format", self.cfg.clock_24h, Action::ToggleClock24h, "Switch between 24h and AM/PM clock display", true));
            }

            SubmenuId::ObjectSpooner => {
                let hud = hook::spooner_hud_snapshot();
                let att = hook::spooner_attach_offset();
                let att_rot = hook::spooner_attach_rot();
                let att_tgt = hook::spooner_attach_target() as usize;
                items.push(MenuItem::toggle("Spooner Mode", self.spooner_mode, Action::ToggleSpoonerMode, "LIVE prop builder HUD + IJKL/UO/NM/Del movement controls when menu closed!", true));
                items.push(MenuItem::toggle("Spooner Free-Cam Fly", self.freecam_enabled, Action::ToggleFreeCam, "Fly freely around Metro while placing & editing Spooner builds!", true));
                items.push(MenuItem::submenu(
                    &format!("Entity Database ({} Tracked)", hud.total_count),
                    SubmenuId::SpoonerDatabase,
                    "Manage every spawned/grabbed Prop, Vehicle & Ped: Teleport, Bring, AI Task & Edit!",
                    true,
                ));
                items.push(MenuItem::submenu("Saved Spooner Scenes", SubmenuId::SpoonerScenes, "Save & load full Object Spooner maps from menyooStuff/Spooner/*.json!", true));
                items.push(MenuItem::submenu("Spooner Settings", SubmenuId::SpoonerSettings, "Configure dynamic physics, invincibility & HUD readout", true));
                let scan_p_lbl = if self.live_props.is_empty() {
                    "Scan Live Sandbox Engine Prop Table".into()
                } else {
                    format!("Rescan Live Props ({} Found)", self.live_props.len())
                };
                items.push(MenuItem::option(&scan_p_lbl, Action::ScanLiveProps, "Walks g_ModelInfoHashTable for real MI_TYPE_BASE Sandbox Engine props!", true));
                let psearch_lbl = if self.prop_search.is_empty() {
                    "Search Props...".into()
                } else {
                    format!("Search: \"{}\"", self.prop_search)
                };
                items.push(MenuItem::option(&psearch_lbl, Action::OpenTextPrompt(TextPromptKind::PropSearch), "Type to filter all discovered Sandbox Engine props by name or hash", true));
                if !self.prop_search.is_empty() {
                    items.push(MenuItem::option("Clear Prop Search", Action::ClearPropSearch, "Show full uncapped prop catalog", true));
                }
                items.push(MenuItem::option("Input Prop Hash64...", Action::OpenTextPrompt(TextPromptKind::SpoonerPropHash64), "Type any 64-bit prop model hash to auto-stream & spawn ahead", true));
                items.push(MenuItem::option("Grab Aimed Entity (Crosshair Ray)", Action::SpoonerGrabAimed, "Picks the exact Prop, Vehicle or Ped under your 3D camera crosshair!", true));
                items.push(MenuItem::option("Grab Nearest World Prop", Action::SpoonerGrabNearest, "Selects the closest live CObject* in front of you from g_ObjectPool", true));
                items.push(MenuItem::option("Add Current/Last Vehicle to Spooner", Action::SpoonerTrackLastVehicle, "Adds your vehicle to Spooner so you can move, pitch, roll, freeze & save it!", true));
                items.push(MenuItem::sep("---Selected Entity Controls (3D)---"));
                let sel_lbl = if hud.total_count == 0 {
                    "None (0)".into()
                } else {
                    format!("#{} / {}", hud.selected_idx + 1, hud.total_count)
                };
                items.push(MenuItem::slider("Selected Entity", sel_lbl, Action::SpoonerSelectProp, "Cycle between your spawned / grabbed entities (Left / Right)", true));
                items.push(MenuItem::slider("Move X (East/West)", format!("{:.1}", hud.selected_pos[0]), Action::SpoonerNudgeX, "Nudge selected entity along X axis (+/- 0.5m)", true));
                items.push(MenuItem::slider("Move Y (North/South)", format!("{:.1}", hud.selected_pos[1]), Action::SpoonerNudgeY, "Nudge selected entity along Y axis (+/- 0.5m)", true));
                items.push(MenuItem::slider("Move Z (Height)", format!("{:.1}", hud.selected_pos[2]), Action::SpoonerNudgeZ, "Raise or lower selected entity (+/- 0.5m)", true));
                items.push(MenuItem::slider("Rotate Yaw", "< +/- 15 deg >".into(), Action::SpoonerRotateYaw, "Rotate selected entity around Z axis (Yaw)", true));
                items.push(MenuItem::slider("Rotate Pitch", "< +/- 15 deg >".into(), Action::SpoonerRotatePitch, "Tilt selected entity nose up/down (Pitch)", true));
                items.push(MenuItem::slider("Rotate Roll", "< +/- 15 deg >".into(), Action::SpoonerRotateRoll, "Bank selected entity left/right (Roll)", true));
                items.push(MenuItem::option("Clone Selected Entity", Action::SpoonerCloneSelected, "Spawns an instant copy of the currently selected entity!", true));
                let bone_idx = usize::from(hook::spooner_attach_bone()) % SPOONER_ATTACH_BONES.len();
                let portals_cnt = hook::portals_active_count();
                items.push(MenuItem::slider("Attach Target (Menya-Car)", SPOONER_ATTACH_TARGETS[att_tgt % SPOONER_ATTACH_TARGETS.len()].into(), Action::SpoonerCycleAttachTarget, "Attach selected Prop/Veh/Ped to Player, Current Vehicle, or Prev Entity!", true));
                items.push(MenuItem::slider("Attach Bone Preset", SPOONER_ATTACH_BONES[bone_idx].into(), Action::SpoonerCycleAttachBone, "Snap attachment anchor to Ped Head/Hands/Spine or Veh Roof/Hood/Bumper/Trunk!", true));
                items.push(MenuItem::toggle("Attach Lock Active", hud.attached, Action::SpoonerToggleAttach, "Locks selected entity to chosen Attach Target with 6-DOF offsets below!", true));
                items.push(MenuItem::slider("Attach Offset X (Side)", format!("{:+.1} m", att[0]), Action::SpoonerAdjustAttachX, "Adjust lateral attachment offset (+/- 0.2m)", true));
                items.push(MenuItem::slider("Attach Offset Y (Ahead)", format!("{:+.1} m", att[1]), Action::SpoonerAdjustAttachY, "Adjust forward attachment offset (+/- 0.2m)", true));
                items.push(MenuItem::slider("Attach Offset Z (Height)", format!("{:+.1} m", att[2]), Action::SpoonerAdjustAttachZ, "Adjust vertical attachment offset (+/- 0.2m)", true));
                items.push(MenuItem::slider("Attach Pitch", format!("{:+.0} deg", att_rot[0]), Action::SpoonerAdjustAttachPitch, "Adjust 6-DOF attachment local Pitch (+/- 15 deg)", true));
                items.push(MenuItem::slider("Attach Roll", format!("{:+.0} deg", att_rot[1]), Action::SpoonerAdjustAttachRoll, "Adjust 6-DOF attachment local Roll (+/- 15 deg)", true));
                items.push(MenuItem::slider("Attach Yaw", format!("{:+.0} deg", att_rot[2]), Action::SpoonerAdjustAttachYaw, "Adjust 6-DOF attachment local Yaw (+/- 15 deg)", true));
                items.push(MenuItem::option("Reset Attach Transform", Action::SpoonerResetAttachTransform, "Resets 6-DOF attachment offsets & angles back to default!", true));
                items.push(MenuItem::slider("Selected Opacity (Alpha)", format!("{}", self.spooner_sel_alpha), Action::SpoonerAdjustSelectedAlpha, "Per-entity SetEntityAlpha transparency (0 Invisible - 255 Solid), saved in JSON!", true));
                items.push(MenuItem::slider("Selected Entity Scale", format!("{:.2}x", self.spooner_sel_scale), Action::SpoonerAdjustSelectedScale, "Per-entity 3D basis scale (0.35x - 3.00x), persisted in Spooner JSON!", true));
                items.push(MenuItem::toggle("Selected Entity Collision", self.spooner_sel_collision, Action::SpoonerToggleSelectedCollision, "Toggles physics collision / freeze state on selected Spooner entity!", true));
                items.push(MenuItem::slider("Ped Task Sequence Runner", SPOONER_TASK_SEQS[self.spooner_task_seq_idx % SPOONER_TASK_SEQS.len()].into(), Action::SpoonerCycleTaskSeq, "Runs continuous multi-step AI task loops on selected Spooner Ped!", true));
                items.push(MenuItem::sep(&format!("---Teleporter Portal Pair ({portals_cnt}/2)---")));
                items.push(MenuItem::option("Drop Portal A Here", Action::SpoonerDropPortal(0), "Drops Portal A at your current XYZ (walk onto A to warp to B)!", true));
                items.push(MenuItem::option("Drop Portal B Here", Action::SpoonerDropPortal(1), "Drops Portal B at your current XYZ (activates live 2-way warp portal)!", true));
                items.push(MenuItem::option("Clear Teleporter Portals", Action::SpoonerDropPortal(2), "Clears both Portal A & Portal B cleanly!", true));
                items.push(MenuItem::sep("---Entity State & Cleanup---"));
                items.push(MenuItem::toggle("Freeze Selected Entity", hud.frozen, Action::SpoonerToggleFreeze, "Toggle physics freeze on selected entity (phys_freeze/unfreeze)", true));
                items.push(MenuItem::toggle("Invincible Selected Entity", hud.invincible, Action::SpoonerToggleGod, "Toggle native damage-proof flag on selected entity", true));
                items.push(MenuItem::option("Delete Selected Entity", Action::SpoonerDeleteSelected, "Safely deletes selected entity via engine DestroyEntity queue", true));
                items.push(MenuItem::option("Clear All Spawned Entities", Action::SpoonerClearAll, "Deletes all entities tracked by Object Spooner", true));
                if !self.live_props.is_empty() {
                    let needle = self.prop_search.to_ascii_lowercase();
                    items.push(MenuItem::sep(&format!("---All Live Sandbox Engine Props ({})---", self.live_props.len())));
                    for (idx, p) in self.live_props.iter().enumerate() {
                        if !needle.is_empty()
                            && !p.name.to_ascii_lowercase().contains(&needle)
                            && !format!("{:016x}", p.hash64).contains(&needle)
                        {
                            continue;
                        }
                        items.push(MenuItem::option(
                            &p.name,
                            Action::SpoonerSpawnLiveProp(idx),
                            &format!("Auto-streams & spawns prop 0x{:016X} ahead (or at crosshair in Spooner Mode)!", p.hash64),
                            true,
                        ).with_preview_spec(PreviewSpec {
                            kind: PreviewKind::Prop,
                            title: p.name.clone(),
                            subtitle: format!("World Prop  •  0x{:08X}", (p.hash64 >> 32) as u32),
                            badge: "PROP".into(),
                            exact_slug: slugify(&p.name),
                            hash_hex: format!("{:016x}", p.hash64),
                            category_slug: "world_prop".into(),
                        }));
                    }
                } else {
                    items.push(MenuItem::sep("---Quick Spawn Props (Launch Game to Scan All)---"));
                    for (idx, prop) in SPOONER_PROPS.iter().enumerate() {
                        items.push(MenuItem::option(prop, Action::SpoonerSpawn(idx), "Spawns live prop from scanned Sandbox Engine prop table!", true).with_preview_spec(PreviewSpec {
                            kind: PreviewKind::Prop,
                            title: (*prop).to_owned(),
                            subtitle: "Object Spooner Prop".into(),
                            badge: "PROP".into(),
                            exact_slug: slugify(prop),
                            hash_hex: String::new(),
                            category_slug: "world_prop".into(),
                        }));
                    }
                }
            }

            SubmenuId::SpoonerDatabase => {
                let hud = hook::spooner_hud_snapshot();
                let entries = hook::spooner_database_snapshot();
                items.push(MenuItem::sep("---Selected Entity Quick Actions---"));
                let sel_tag = if entries.is_empty() {
                    "None".into()
                } else {
                    format!("#{} / {} (0x{:X})", hud.selected_idx + 1, entries.len(), hud.selected_ptr)
                };
                items.push(MenuItem::tag("Active Selection", sel_tag, "Currently targeted entity in Object Spooner Database", true));
                items.push(MenuItem::option("Teleport To Selected Entity", Action::SpoonerTeleportToSelected, "Warps player cleanly beside the selected Spooner entity!", true));
                items.push(MenuItem::option("Bring Selected Entity Here", Action::SpoonerBringSelected, "Warps selected Spooner entity 3.5m in front of player!", true));
                items.push(MenuItem::option("Task Ped: Make Armed Defender", Action::SpoonerTaskSelectedPed(1), "Converts selected Spooner Ped into an Armed Defending Bodyguard!", true));
                items.push(MenuItem::option("Task Ped: Make Armed Attacker", Action::SpoonerTaskSelectedPed(2), "Converts selected Spooner Ped into an Armed Hostile Attacker!", true));
                items.push(MenuItem::option("Task Ped: Hands Up (Surrender)", Action::SpoonerTaskSelectedPed(3), "Issues TASK_HANDS_UP on selected Spooner Ped!", true));
                items.push(MenuItem::option("Task Ped: Use Nearest Scenario", Action::SpoonerTaskSelectedPed(5), "Issues TASK_USE_NEAREST_SCENARIO_TO_POS on selected Spooner Ped!", true));
                items.push(MenuItem::option("Task Ped: Drive Car (Wander)", Action::SpoonerTaskSelectedPed(6), "Warps selected Ped into car & cruises Metro via TASK_VEHICLE_DRIVE_WANDER!", true));
                items.push(MenuItem::option("Task Ped: Chase Me In Vehicle", Action::SpoonerTaskSelectedPed(7), "Warps selected Ped into car & pursues you via TASK_VEHICLE_CHASE!", true));
                items.push(MenuItem::option("Task Ped: Clear All Tasks", Action::SpoonerTaskSelectedPed(4), "Calls CLEAR_PED_TASKS on selected Spooner Ped!", true));
                items.push(MenuItem::option("Clone Selected Entity", Action::SpoonerCloneSelected, "Duplicates selected entity!", true));
                items.push(MenuItem::toggle("Freeze Selected Entity", hud.frozen, Action::SpoonerToggleFreeze, "Freeze/unfreeze selected entity physics", true));
                items.push(MenuItem::toggle("Invincible Selected Entity", hud.invincible, Action::SpoonerToggleGod, "Toggle damage-proof God Mode on selected entity", true));
                items.push(MenuItem::option("Delete Selected Entity", Action::SpoonerDeleteSelected, "Deletes selected entity via DestroyEntity", true));
                items.push(MenuItem::sep(&format!("---Tracked Entities ({})---", entries.len())));
                if entries.is_empty() {
                    items.push(MenuItem::tag("Database Empty", "0 Entities".into(), "Spawn a prop, grab an aimed entity, or spawn a squad ped to populate!", true));
                } else {
                    for (idx, kind, ptr, hash64, frozen, god, attached) in entries {
                        let k_lbl = match kind {
                            1 => "VEH",
                            2 => "PED",
                            _ => "PROP",
                        };
                        let flags = format!(
                            "{}{}{}",
                            if frozen { "F" } else { "-" },
                            if god { "G" } else { "-" },
                            if attached { "A" } else { "-" }
                        );
                        items.push(MenuItem::tick(
                            &format!("#{} [{}] 0x{:08X} ({})", idx + 1, k_lbl, (hash64 >> 32) as u32, flags),
                            idx == hud.selected_idx,
                            Action::SpoonerSelectIndex(idx),
                            &format!("Select {} ptr=0x{:X} hash=0x{:016X} (F=Frozen G=God A=Attached)", k_lbl, ptr, hash64),
                            true,
                        ));
                    }
                }
            }

            SubmenuId::SpoonerSettings => {
                items.push(MenuItem::toggle("Spawn Dynamic Props", self.spooner_dynamic, Action::ToggleSpoonerDynamic, "Enable physics on newly spawned objects", true));
                items.push(MenuItem::toggle("Spawn Invincible Entities", self.spooner_invincible, Action::ToggleSpoonerInvincible, "Newly placed props/vehicles are indestructible", true));
                items.push(MenuItem::toggle("Show Bounding Box", self.spooner_box, Action::ToggleSpoonerBox, "Draw wireframe gizmo around selected entity", true));
            }

            SubmenuId::SpoonerScenes => {
                items.push(MenuItem::option("Save Current Spooner Scene...", Action::OpenTextPrompt(TextPromptKind::SaveSpoonerScene), "Saves all tracked props/vehicles/peds to menyooStuff/Spooner/<name>.json", true));
                items.push(MenuItem::sep(&format!("---Saved Scenes ({})---", self.spooner_scenes.len())));
                if self.spooner_scenes.is_empty() {
                    items.push(MenuItem::tag("No Saved Scenes Yet", "Empty".into(), "Spawn or grab props then choose 'Save Current Spooner Scene...' above!", true));
                } else {
                    for (idx, name) in self.spooner_scenes.iter().enumerate() {
                        items.push(MenuItem::option(
                            name,
                            Action::LoadSpoonerScene(idx),
                            "Streams & rebuilds every entity in this saved Spooner map!",
                            true,
                        ));
                    }
                }
            }

            SubmenuId::MiscOptions => {
                items.push(MenuItem::submenu("Studio Presets", SubmenuId::StudioPresets, "Golden Hour Mode, Geo-Fence Alert, Metro Local News & Panic Button", true));
                items.push(MenuItem::submenu("Vision Hax", SubmenuId::VisionHax, "Night Vision, Thermal, Vice 80s Neon & Noir screen filters", true));
                items.push(MenuItem::submenu("HUD Options", SubmenuId::HudOptions, "FPS counter, Speedometer, Analogue Clock, Compass & Bars", true));
                items.push(MenuItem::submenu("Host Engine Tools", SubmenuId::EngineTools, "Frame Cap, Memory Scanner, RVA Inspector & Capture", true));
                items.push(MenuItem::sep("---World Physics & Chaos (LIVE)---"));
                items.push(MenuItem::submenu("Water & Sea Level (Flood World)", SubmenuId::WaterSeaLevel, "Raise or drain global sea level (-50m .. +120m) & override ocean storm waves!", true));
                items.push(MenuItem::submenu("Zombie Apocalypse Mode", SubmenuId::ZombieApocalypse, "Turns nearby NPCs into bloodied bare-handed melee zombies & spawns hordes (no cops)!", true));
                items.push(MenuItem::toggle("Mayhem / Aggressive Traffic", self.mayhem_traffic, Action::ToggleMayhemTraffic, "Floors nearby NPC traffic forward at high speed for wild street mayhem!", true));
                items.push(MenuItem::toggle("Freeze World (Mannequin Photo Mode)", self.freeze_world_photo, Action::ToggleFreezeWorldPhoto, "Freezes nearby NPCs, traffic & world clock mid-action for Photo Cam shots!", true));
                items.push(MenuItem::option("Orbital Strike At Crosshair", Action::OrbitalStrikeAtCrosshair, "Fires a 5-stage cascading sky-to-ground orbital beam at your crosshair!", true));
                items.push(MenuItem::option("Launch Looked-At Car", Action::LaunchLookedAtVehicle, "Launches the exact vehicle under your crosshair +24 m/s skyward!", true));
                items.push(MenuItem::option("Explode Looked-At Car", Action::ExplodeLookedAtVehicle, "Detonates the exact vehicle under your crosshair!", true));
                items.push(MenuItem::toggle("Moon Gravity (0.25x)", self.moon_gravity, Action::ToggleMoonGravity, "LIVE CPhysics::SetGravityScale(0.25) across the entire Metro physics pool!", true));
                items.push(MenuItem::slider("World Gravity Scale", format!("{:.2}x", self.world_gravity), Action::AdjustWorldGravity, "LIVE physics gravity scale (0.05x Zero-G - 2.50x Heavy Earth)", true));
                items.push(MenuItem::option("Reset Gravity (1.00x)", Action::ResetWorldGravity, "Restores standard Earth gravity (9.8 m/s^2)", true));
                items.push(MenuItem::option("Explode Nearby Vehicles", Action::ExplodeNearbyVehicles, "Detonates fireballs at nearby NPC vehicles within 65m (excludes your car!)", true));
                items.push(MenuItem::option("Launch Nearby Vehicles (Car-mageddon)", Action::LaunchNearbyVehicles, "Launches all nearby NPC cars +18 m/s skyward (excludes your car!)", true));
                items.push(MenuItem::option("Launch Nearby Peds Skyward", Action::LaunchNearbyPeds, "Launches nearby Sandbox NPCs +14 m/s upward via SetEntityVelocity!", true));
                items.push(MenuItem::option("Force Push Shockwave (Blast Out)", Action::ForcePushShockwave, "Blasts all nearby vehicles & NPCs radially outward & skyward!", true));
                items.push(MenuItem::toggle("Black Hole Vortex (Pull In Loop)", self.black_hole_mode, Action::ToggleBlackHole, "Swirling gravitational vortex pulling nearby cars & NPCs 18m ahead!", true));
                items.push(MenuItem::toggle("Anti-Gravity Traffic", self.anti_grav_traffic, Action::ToggleAntiGravTraffic, "Floats nearby Sandbox NPC vehicles gently into zero-G air!", true));
                items.push(MenuItem::toggle("Rainbow Traffic Mode", self.rainbow_traffic, Action::ToggleRainbowTraffic, "Cycles vivid neon RGB shader paint on nearby NPC cars!", true));
                items.push(MenuItem::toggle("Ped Riot Mode (All NPCs Brawl!)", self.ped_riot_mode, Action::TogglePedRiot, "Turns nearby Metro pedestrians hostile to each other with live combat AI!", true));
                items.push(MenuItem::option("Make Nearby Peds Surrender", Action::MakeNearbyPedsSurrender, "Orders nearby NPCs within 45m to put their hands up via TASK_HANDS_UP!", true));
                items.push(MenuItem::option("Freeze Nearby Vehicles (60m)", Action::FreezeNearbyVehicles(true), "Freezes nearby NPC traffic in place (excludes your car!)", true));
                items.push(MenuItem::option("Unfreeze Nearby Vehicles (60m)", Action::FreezeNearbyVehicles(false), "Restores physics on frozen nearby traffic", true));
                items.push(MenuItem::option("Freeze Nearby Peds (60m)", Action::FreezeNearbyPeds(true), "Freezes nearby Metro pedestrians in place (excludes bodyguards!)", true));
                items.push(MenuItem::option("Unfreeze Nearby Peds (60m)", Action::FreezeNearbyPeds(false), "Restores movement on frozen nearby pedestrians", true));
                items.push(MenuItem::sep("---Clear Area (LIVE)---"));
                items.push(MenuItem::option("Clear Nearby Vehicles (80m)", Action::ClearNearbyVehicles, "Safely clears NPC traffic around you via DestroyEntity (keeps your car!)", true));
                items.push(MenuItem::option("Clear Nearby Peds (80m)", Action::ClearNearbyPeds, "Safely clears nearby NPCs (keeps player & bodyguards!)", true));
                items.push(MenuItem::option("Clear Nearby Props (50m)", Action::ClearNearbyProps, "Safely clears dynamic props around you via DestroyEntity", true));
                items.push(MenuItem::option("Clear Entire Area (All)", Action::ClearAreaAll, "Clears nearby NPC vehicles, peds & props in one click!", true));
                items.push(MenuItem::sep("---World & Population (LIVE)---"));
                if !proxy {
                    items.push(MenuItem::toggle("EMP / Blackout Mode", self.emp_blackout, Action::ToggleEmpBlackout, "Blackout indirect lighting across Metro City", true));
                }
                items.push(MenuItem::toggle("Disable All NPCs (Ghost Town)", self.disable_all_npcs, Action::ToggleDisableAllNpcs, "Zeroes all 6 ped density globals AND clears nearby roaming NPCs continuously!", true));
                items.push(MenuItem::slider("Ped Density Multiplier", format!("{:.2}x", self.ped_density), Action::AdjustPedDensity, "LIVE pedestrian crowd density across all 6 globals (0.00x Ghost Town - 3.00x Packed)", true));
                items.push(MenuItem::option("Strip Clothes (Nearby World NPCs)", Action::StripNearbyNpcsClothes, "Strips removable wearable clothing off nearby world NPCs within 80m!", true));
                items.push(MenuItem::toggle("Continuous Strip World NPCs", self.strip_world_npcs, Action::ToggleStripWorldNpcs, "Continuously strips wearable clothing off nearby world NPCs cleanly!", true));
                items.push(MenuItem::toggle("Decreased Ped Population (0.15x)", self.decrease_peds, Action::ToggleDecreasePeds, "Quick shortcut setting all 6 ped density globals to 0.15x (restores 1.00x OFF)", true));
                items.push(MenuItem::toggle("Disable All Traffic (Empty Roads)", self.disable_all_traffic, Action::ToggleDisableAllTraffic, "Zeroes vehicle traffic density globals AND clears nearby NPC cars continuously!", true));
                items.push(MenuItem::slider("Traffic Density Multiplier", format!("{:.2}x", self.veh_density), Action::AdjustVehDensity, "LIVE street traffic density (0.00x Empty - 3.00x Rush Hour)", true));
                items.push(MenuItem::toggle("Decreased Vehicle Population (0.15x)", self.decrease_vehs, Action::ToggleDecreaseVehs, "Quick shortcut setting vehicle traffic density globals to 0.15x", true));
                items.push(MenuItem::sep("---World LOD (Level of Detail) (LIVE)---"));
                items.push(MenuItem::slider("World LOD Scale", format!("{:.2}x", self.lod_scale), Action::AdjustLodScale, "LIVE native OverrideLodscaleThisFrame (0.10x Ultra-Low/FPS - 1.00x Native - 3.00x Ultra Detail)!", true));
                items.push(MenuItem::option("LOD Preset: 0.25x Ultra Performance", Action::SetLodScalePreset(25), "Drops distant geometry & foliage to aggressive low-poly LODs for max FPS!", true));
                items.push(MenuItem::option("LOD Preset: 0.50x Low Detail", Action::SetLodScalePreset(50), "Halves LOD draw-detail threshold for smoother performance!", true));
                items.push(MenuItem::option("LOD Preset: 1.00x Native Default", Action::SetLodScalePreset(100), "Restores standard engine LOD scale (1.00x)!", true));
                items.push(MenuItem::option("LOD Preset: 1.75x High Detail", Action::SetLodScalePreset(175), "Pushes high-detail 3D meshes & trees 1.75x farther out!", true));
                items.push(MenuItem::option("LOD Preset: 2.50x Ultra Sharp", Action::SetLodScalePreset(250), "Pushes full-detail geometry & foliage 2.50x farther into the distance!", true));
                items.push(MenuItem::sep("---Flight, Hydraulics & Explosions---"));
                items.push(MenuItem::toggle("FreeCam (No-Clip Flight)", self.freecam_enabled, Action::ToggleFreeCam, "WASD + Space/Ctrl + Shift turbo free flight across Metro", true));
                items.push(MenuItem::toggle("Jump-Around Mode", self.jump_around, Action::ToggleJumpAround, "Hydraulic lowrider bounce on your current vehicle!", true));
                items.push(MenuItem::toggle("Meteor Shower Mode", self.meteor_shower, Action::ToggleMeteorShower, "LIVE fiery sky & ground explosions raining around player via AddExplosion!", true));
                items.push(MenuItem::option("Trigger Explosion Ahead", Action::TriggerExplosionAhead, "Spawns one live fireball 16m ahead of player via AddExplosion", true));
            }

            SubmenuId::StudioPresets => {
                items.push(MenuItem::sep("---Metro Specials---"));
                items.push(MenuItem::option("Golden Hour Mode", Action::QuirkTrailer1Mode, "2.39:1 bars + Metro Golden Hour + Sunset GI + 0.65x slow-mo", true));
                items.push(MenuItem::option("Metro City 1986 Mode", Action::QuirkVice1986Mode, "Vice 80s Neon Post-FX + Vice Sunset theme + neon sky tint", true));
                items.push(MenuItem::option("Player Squad Panic Button", Action::QuirkPanicButton, "Clears wanted stars, heals/repairs & restores 1.00x speed", true));
                items.push(MenuItem::toggle("Geo-Fence Boundary Alert", self.geofence_alert_mode, Action::QuirkToggleGeoFence, "Triggers Metro DOC boundary alarm every time you teleport", true));
                items.push(MenuItem::toggle("PC Release Delay Counter", self.cfg.uptime_badge, Action::QuirkToggleDelayBadge, "Shows cheeky Sandbox Engine PC release status strip at bottom of screen", true));
                items.push(MenuItem::toggle("Gator Vision (FLIR)", self.cfg.vision_preset == 2, Action::QuirkToggleGatorVision, "Toggle FLIR thermal optics for Wetlands swamp spotting", true));
                items.push(MenuItem::sep("---Breaking News Feed---"));
                items.push(MenuItem::option("Post Metro Local Headline", Action::QuirkMetroManHeadline, "Broadcasts a fresh Metro breaking news ticker", true));
                items.push(MenuItem::option("Why Isn't It F8?", Action::QuirkF8MuscleMemory, "A gentle reminder for 10-year Menyoo muscle memory", true));
            }

            SubmenuId::VisionHax => {
                if has_trainer {
                    let fov_lbl = if self.cam_fov_deg <= 1.0 {
                        "Default".into()
                    } else {
                        format!("{:.0} deg", self.cam_fov_deg)
                    };
                    items.push(MenuItem::toggle("Native Sandbox Engine Night Vision FX", self.native_nightvision, Action::ToggleNativeNightVision, "Engine-native gfx_set_nightvision_fx hardware night vision!", true));
                    items.push(MenuItem::toggle("Native Sandbox Engine Thermal FX", self.native_thermalvision, Action::ToggleNativeThermalVision, "Engine-native gfx_set_thermal_fx hardware FLIR heat vision!", true));
                    items.push(MenuItem::slider("Live Camera FOV", fov_lbl, Action::AdjustCameraFov, "Live cam_fov_deg vertical FOV override (35-115 deg, 0 = Default)!", true));
                    items.push(MenuItem::slider("World LOD Scale", format!("{:.2}x", self.lod_scale), Action::AdjustLodScale, "LIVE native OverrideLodscaleThisFrame (0.10x Low/FPS - 1.00x Default - 3.00x Ultra)!", true));
                }
                items.push(MenuItem::sep("---D3D12 HLSL Color Grading---"));
                items.push(MenuItem::slider("Filter Intensity", format!("{}%", (self.cfg.vision_strength * 100.0).round() as u32), Action::AdjustVisionStrength, "HLSL Post-FX filter blend strength (10% - 100%)", true));
                items.push(MenuItem::slider("Exposure (EV)", format!("{:+.2}", self.cfg.vision_exposure), Action::AdjustVisionExposure, "HLSL exposure stops (-1.00 to +1.50 EV)", true));
                items.push(MenuItem::slider("Contrast", format!("{:.2}x", self.cfg.vision_contrast), Action::AdjustVisionContrast, "HLSL contrast curve (0.50x - 2.00x)", true));
                items.push(MenuItem::slider("Saturation", format!("{:.2}x", self.cfg.vision_saturation), Action::AdjustVisionSaturation, "HLSL color saturation (0.00x B&W - 2.00x Vivid)", true));
                items.push(MenuItem::option("Reset Color Grading", Action::ResetVisionGrading, "Reset preset, exposure, contrast & saturation to stock bypass", true));
                items.push(MenuItem::sep("---HLSL Vision Shaders---"));
                for (idx, (name, desc)) in VISION_PRESETS.iter().enumerate() {
                    items.push(MenuItem::tick(
                        name,
                        self.cfg.vision_preset == idx,
                        Action::SelectVisionPreset(idx),
                        desc,
                        true,
                    ));
                }
            }

            SubmenuId::HudOptions => {
                let pm_label = match self.perfmon_mode {
                    1 => "Force ON",
                    2 => "Force OFF",
                    _ => "Default",
                };
                items.push(MenuItem::toggle("Display FPS Counter", self.cfg.display_fps, Action::ToggleDisplayFps, "Classic Menyoo FPS & frame-time counter (top-right)", true));
                items.push(MenuItem::toggle("Display Telemetry Bar", self.cfg.display_telemetry, Action::ToggleDisplayTelemetry, "Compact FPS/VRAM/RAM live HUD bar", true));
                if !proxy {
                    items.push(MenuItem::slider("Host PerfMon", pm_label.into(), Action::CyclePerfmonWindow, "Show or hide the top-left Win32 PerfMon overlay", true));
                }
                items.push(MenuItem::toggle("Display Clock", self.cfg.display_clock, Action::ToggleDisplayClock, "Digital clock HUD in top-right", true));
                items.push(MenuItem::toggle("Analogue Clock Face", self.cfg.display_analogue_clock, Action::ToggleAnalogueClock, "Classic Menyoo circular analogue watch face", true));
                if has_trainer {
                    items.push(MenuItem::toggle("Digital Speedometer", self.cfg.display_speedo, Action::ToggleDisplaySpeedo, "Bottom-right MPH/KPH speedometer gauge", true));
                    items.push(MenuItem::slider("Speedo Unit", if self.cfg.speedo_kph { "KPH" } else { "MPH" }.into(), Action::ToggleSpeedoKph, "Switch speedometer between MPH and KPH", true));
                    items.push(MenuItem::toggle("Compass Heading", self.cfg.display_compass, Action::ToggleCompass, "Top-center N/E/S/W compass strip", true));
                    items.push(MenuItem::toggle("Display Coords (XYZH)", self.cfg.display_xyzh, Action::ToggleDisplayXyzh, "Classic Menyoo top-right X / Y / Z / Heading live readout", true));
                }
                items.push(MenuItem::toggle("Cinematic Bars (2.39:1)", self.cfg.cinematic_bars, Action::ToggleCinematicBars, "Widescreen film letterbox bars", true));
                items.push(MenuItem::slider("Custom Crosshair", CROSSHAIR_STYLES[self.cfg.crosshair_style].into(), Action::CycleCrosshair, "Centre-screen aiming reticle", true));
                items.push(MenuItem::toggle("Feed Notifications", self.cfg.show_notifications, Action::ToggleShowNotifications, "Show classic bottom-left feed popups", true));
                items.push(MenuItem::toggle("Instructional Buttons", self.cfg.show_instructional, Action::ToggleShowInstructional, "Show bottom-right Select / Back / Exit legend", true));
                items.push(MenuItem::toggle("Show Description Bar", self.cfg.show_description_bar, Action::ToggleShowDescriptionBar, "Optional tooltip box under menu footer (OFF = pure 1:1 Menyoo)", true));
            }

            SubmenuId::EngineTools => {
                let snap = crate::host_bridge::latest_perf();
                let cap_label = FPS_CAPS
                    .get(self.cfg.fps_cap_idx)
                    .map_or("Uncapped", |&(_, l)| l);
                items.push(MenuItem::option("Hot-Reload Config & RVAs (Ctrl+F7)", Action::HotReloadAll, "Reloads menyooConfig.ini, rvas.json, Favourites.ini & WAVs live", true));
                items.push(MenuItem::submenu("Live Memory Scanner", SubmenuId::MemoryScanner, "Scan & edit Float32/Int32 values in live game RAM", true));
                items.push(MenuItem::submenu("RVA Bridge Inspector", SubmenuId::RvaInspector, "Inspect hot-loaded rvas.json pointers & main-thread cheat hook", true));
                if proxy {
                    items.push(MenuItem::option("Save Screenshot (PNG)", Action::SaveOverlayScreenshot, "Captures full-res DX12 backbuffer PNG to menyooStuff/Screenshots/ (SDR & HDR)", true));
                } else {
                    items.push(MenuItem::option("Capture Frame + Targets (F8)", Action::TriggerShaderCapture, "Triggers Host shader_capture report + PNG dump", true));
                }
                items.push(MenuItem::slider("Frame Rate Cap", cap_label.into(), Action::CycleFpsCap, "Universal swapchain frame-pacer cap (Uncapped / 30 / 45 / 60 / 90 / 120)", true));
                items.push(MenuItem::sep("---Live DX12 Stats---"));
                items.push(MenuItem::tag("Frame Rate", format!("{:.1} FPS ({:.1} ms)", snap.fps, snap.frame_ms), "Real-time smoothed frame rate & frametime", true));
                if !proxy || snap.draws > 0 {
                    items.push(MenuItem::tag("Draws / Frame", format!("{:.0} ({:.0}%)", snap.draws, snap.card_busy_pct), "Submitted draw calls & GPU utilization", true));
                }
                items.push(MenuItem::tag("VRAM Usage", format!("{:.1}/{:.1} GB", snap.vram_used_mb as f64 / 1024.0, snap.vram_budget_mb as f64 / 1024.0), "Dedicated GPU memory vs DXGI budget", true));
                items.push(MenuItem::tag("System RAM", format!("{:.1} GB", snap.ram_ws_mb as f64 / 1024.0), "Process working set", true));
                if !proxy || snap.tex_uploaded_mb > 0 {
                    items.push(MenuItem::tag("Textures", format!("{} MB", snap.tex_uploaded_mb), "Bindless texture heap residency", true));
                }
            }

            SubmenuId::MemoryScanner => {
                let ty_lbl = match self.scanner.scan_type {
                    ScanType::Float32 => "Float32",
                    ScanType::Int32 => "Int32",
                };
                let val_lbl = match self.scanner.scan_type {
                    ScanType::Float32 => format!("{:.1}", self.scanner.target_float),
                    ScanType::Int32 => format!("{}", self.scanner.target_int),
                };
                items.push(MenuItem::slider("Value Type", ty_lbl.into(), Action::ScanCycleType, "Toggle between 32-bit Float and 32-bit Integer scan", true));
                items.push(MenuItem::slider("Target Value", val_lbl, Action::ScanAdjustTarget, "Adjust target value (Left/Right) for scan or write", true));
                items.push(MenuItem::option("First Scan (Writable Title RAM)", Action::ScanFirst, &self.scanner.last_status, true));
                items.push(MenuItem::option("Next Scan: Equal to Target", Action::ScanRefine(ScanFilter::Equal), "Filter hits matching current Target Value", true));
                items.push(MenuItem::option("Next Scan: Changed", Action::ScanRefine(ScanFilter::Changed), "Keep only addresses whose value changed", true));
                items.push(MenuItem::option("Next Scan: Unchanged", Action::ScanRefine(ScanFilter::Unchanged), "Keep only addresses whose value stayed identical", true));
                items.push(MenuItem::option("Next Scan: Increased", Action::ScanRefine(ScanFilter::Increased), "Keep only addresses whose value increased", true));
                items.push(MenuItem::option("Next Scan: Decreased", Action::ScanRefine(ScanFilter::Decreased), "Keep only addresses whose value decreased", true));
                items.push(MenuItem::option("Clear Scan Results", Action::ScanClear, "Reset live memory scanner hits", true));
                if !self.scanner.hits.is_empty() {
                    items.push(MenuItem::sep(&format!("---Hits ({}) | Select=Write---", self.scanner.hits.len())));
                    let base = BRIDGE.title_image_base.load(Ordering::Relaxed) as usize;
                    for (idx, &hit) in self.scanner.hits.iter().take(12).enumerate() {
                        let rva_lbl = if base != 0 && hit.addr >= base {
                            format!("+0x{:X}", hit.addr - base)
                        } else {
                            format!("0x{:X}", hit.addr)
                        };
                        let cur_v = self.scanner.format_hit_value(hit);
                        items.push(MenuItem::option(
                            &format!("{rva_lbl}  =  {cur_v}"),
                            Action::ScanWriteHit(idx),
                            "Press Select to safely write Target Value to this address",
                            true,
                        ));
                    }
                }
            }

            SubmenuId::RvaInspector => {
                let status = if self.rvas.loaded {
                    format!("Loaded ({} RVAs)", self.rvas.populated_count())
                } else {
                    "Missing rvas.json".into()
                };
                items.push(MenuItem::tag("RVA Config", status, "Loaded dynamically outside git from menyooStuff/rvas.json", true));
                items.push(MenuItem::toggle("Main-Thread Cheat Hook", hook::is_installed(), Action::ToggleMainHook, "Installs/uninstalls self-validating 5-byte CALL rel32 main-thread dispatcher", true));
                items.push(MenuItem::tag("Main-Thread Ticks", format!("{} / {}", hook::tick_count(), hook::executed_count()), "Frames & executed cheat calls on game simulation thread", true));
                items.push(MenuItem::option("Hot-Reload rvas.json (Ctrl+F7)", Action::HotReloadAll, "Reload RVAs, Favourites, Themes, INI & Sounds live", true));
                items.push(MenuItem::option("Detach Last Spawned Car", Action::UnlockBuiltinCheats, "Detaches g_LastSpawnedCheatVehicleHandle so next spawn won't despawn it", true));
                items.push(MenuItem::sep("---Resolved Pointers---"));
                items.push(MenuItem::tag("LocalPlayerPed*", format!("0x{:X}", self.world.ped_ptr), "Dereferenced CPed pointer", true));
                items.push(MenuItem::tag("In Vehicle", if self.world.in_vehicle { "YES" } else { "NO" }.into(), "g_CurrentPlayerVehicle check", true));
                items.push(MenuItem::tag("Ped Pool", format!("{} / {}", self.world.peds_active, self.world.peds_max), "Active / Max entries in g_PedPool", true));
                items.push(MenuItem::tag("Vehicle Pool", format!("{} / {}", self.world.vehs_active, self.world.vehs_max), "Active / Max entries in g_VehiclePool", true));
                items.push(MenuItem::tag("Object Pool", format!("{} / {}", self.world.objs_active, self.world.objs_max), "Active / Max entries in g_ObjectPool", true));
                let wp_tag = self.world.waypoint_xyz.map_or_else(|| "None".into(), |[x, y, z]| format!("{x:.0}, {y:.0}, {z:.0}"));
                items.push(MenuItem::tag("Active Waypoint", wp_tag, "Live player map / GPS waypoint coordinates", true));
                items.push(MenuItem::tag("Built-In Vehicle Hashes", format!("{} loaded", self.rvas.builtin_vehicles.len()), "64-bit cheat vehicle hashes loaded from rvas.json", true));
                items.push(MenuItem::tag("Live Catalogs (V/P/W)", format!("{} / {} / {}", self.live_vehicles.len(), self.live_props.len(), self.live_weapons.len()), "Discovered Vehicles / Props / Weapons in live RAM", true));
                items.push(MenuItem::tag("Active Loop Mask", format!("0x{:07X} (V:{} P:{} W:{} M:{})", hook::active_loop_mask(), hook::spawn_success_count(), hook::prop_spawn_success_count(), hook::weapons_given_count(), hook::meteors_dropped_count()), "Active main-thread cheat bitmask & live execution counters", true));
            }

            // Exact MAFINS `Settings.cpp` layout + Sound Settings, Keybind & Info Bar toggle!
            SubmenuId::Settings => {
                let ui_style_lbl = if self.cfg.modern_ui { "Modern Revamp" } else { "Classic" };
                items.push(MenuItem::submenu("Themes", SubmenuId::SettingsThemes, "16 instant themes: Menyoo Classic Cyan, Vice & all 12 MAFINS themes", true));
                items.push(MenuItem::slider("UI Style", ui_style_lbl.into(), Action::ToggleModernUi, "Switch between Modern Revamp (rounded glass cards & pill highlights) and Classic MenyooSP", true));
                items.push(MenuItem::submenu("Menu Colours", SubmenuId::SettingsColours, "Customize every RGBA element + live swatch preview & Rainbow Mode", true));
                items.push(MenuItem::submenu("Menu Fonts", SubmenuId::SettingsFonts, "Switch Pricedown, Comprime, Chalet, HouseScript & Caps fonts", true));
                items.push(MenuItem::submenu("Menu Position", SubmenuId::SettingsMenuPos, "Reposition menu freely anywhere on screen", true));
                items.push(MenuItem::submenu("Sound Settings", SubmenuId::SettingsSound, "Volume, mute, audio cue tester & custom WAV folder", true));
                if has_trainer {
                    items.push(MenuItem::submenu("FreeCam Keybinds", SubmenuId::SettingsFreeCamBinds, "Rebind FreeCam movement, Up/Down, Turbo & Quick Toggle (WASD / ZQSD / Arrows / Custom)", true));
                }
                items.push(MenuItem::slider("Open Keybind", self.cfg.open_key_label().into(), Action::CycleOpenKey, "Keyboard toggle hotkey (Gamepad is always RB + D-Pad Left)", true));
                items.push(MenuItem::toggle("Gradients", self.cfg.gradients, Action::ToggleGradients, "Classic CommonMenu Gradient_Nav / Gradient_Bgd shading", true));
                items.push(MenuItem::toggle("Titlebox Globe", self.cfg.titlebox_globe, Action::ToggleTitleboxGlobe, "Animated MP_MENU_GLARE halftone globe inside header", true));
                items.push(MenuItem::toggle("Thin Line Over Footer", self.cfg.thin_line_over_footer, Action::ToggleThinLine, "Crisp 1px pure white separator rule above option count bar", true));
                items.push(MenuItem::toggle("Centre Title", self.cfg.centre_title, Action::ToggleCentreTitle, "Center-align header title text", true));
                items.push(MenuItem::toggle("Centre Options", self.cfg.centre_options, Action::ToggleCentreOptions, "Center-align option row labels", true));
                items.push(MenuItem::toggle("Centre Breaks", self.cfg.centre_breaks, Action::ToggleCentreBreaks, "Center-align italic section dividers", true));
                items.push(MenuItem::toggle("Mouse Support", self.cfg.mouse_support, Action::ToggleMouseSupport, "Hover, Left-Click select/slide, Right-Click back & Wheel scroll", true));
                items.push(MenuItem::toggle("Shop Header Banners", self.cfg.category_banners, Action::ToggleCategoryBanners, "Classic Armory & Apex Customs shop banners on shop submenus", true));
                items.push(MenuItem::toggle("Section Subcategories", self.cfg.section_folders, Action::ToggleSectionFolders, "Long pages list their ---sections--- as sub-pages instead of one scrolling list", true));
                items.push(MenuItem::toggle("Show Item Preview PNGs", self.cfg.show_previews, Action::ToggleShowPreviews, "Floating visual PNG preview cards for Vehicles, Weapons, Peds, Props & Weathers", true));
                items.push(MenuItem::toggle("Show Description Bar", self.cfg.show_description_bar, Action::ToggleShowDescriptionBar, "Optional tooltip box beneath footer (OFF = pure 1:1 Menyoo)", true));
                items.push(MenuItem::toggle("Quick Hotkeys (Alt+H/B/V/T)", self.cfg.quick_hotkeys, Action::ToggleQuickHotkeys, "Alt+H Heal, Alt+B Bullet Time, Alt+V Vision Hax, Alt+T Warp Forward", true));
                items.push(MenuItem::toggle("Sync Menyoo With Config File", self.cfg.sync_with_config, Action::ToggleSyncConfig, "Auto-save settings to menyooStuff/menyooConfig.ini every 30s", true));
                items.push(MenuItem::toggle("Proxy Diagnostic Log", self.cfg.proxy_log_enabled, Action::ToggleProxyLog, "Write startup & hook diagnostics to menyooStuff/menyoo_proxy.log", true));
                items.push(MenuItem::option("Save Config Now", Action::SaveConfigNow, "Write menyooStuff/menyooConfig.ini immediately", true));
                items.push(MenuItem::option("Reset Menu Settings", Action::ResetMenuSettings, "Restore exact 1:1 Menyoo Classic Cyan defaults", true));
            }

            SubmenuId::SettingsThemes => {
                let ui_style_lbl = if self.cfg.modern_ui { "Modern Revamp" } else { "Classic" };
                items.push(MenuItem::slider("UI Style", ui_style_lbl.into(), Action::ToggleModernUi, "Switch between Modern Revamp (rounded glass cards & pill highlights) and Classic MenyooSP", true));
                items.push(MenuItem::option("Save Current Theme As... (.ini)", Action::OpenTextPrompt(TextPromptKind::SaveCustomTheme), "Export your custom colours & fonts to menyooStuff/Themes/", true));
                if !self.custom_themes.is_empty() {
                    items.push(MenuItem::sep("---Saved Custom Themes---"));
                    for (idx, name) in self.custom_themes.iter().enumerate() {
                        items.push(MenuItem::option(
                            name,
                            Action::ApplyCustomTheme(idx),
                            "Load custom theme from menyooStuff/Themes/",
                            true,
                        ));
                    }
                }
                items.push(MenuItem::sep("---16 Built-In Themes---"));
                for (idx, theme) in THEMES.iter().enumerate() {
                    items.push(MenuItem::tick(
                        theme.name,
                        self.cfg.matches_theme(theme),
                        Action::ApplyTheme(idx),
                        "Apply complete colour, gradient & font theme preset",
                        true,
                    ).with_preview(theme.titlebox));
                }
            }

            SubmenuId::SettingsColours => {
                let list = [
                    (ColourTarget::TitleBox, self.cfg.titlebox),
                    (ColourTarget::Background, self.cfg.bg),
                    (ColourTarget::TitleText, self.cfg.titletext),
                    (ColourTarget::OptionText, self.cfg.optiontext),
                    (ColourTarget::SelectedText, self.cfg.selectedtext),
                    (ColourTarget::OptionBreaks, self.cfg.optionbreaks),
                    (ColourTarget::OptionCount, self.cfg.optioncount),
                    (ColourTarget::SelectionBox, self.cfg.selectionhi),
                    (ColourTarget::Accent, self.cfg.accent),
                ];
                for (target, col) in list {
                    items.push(MenuItem::submenu(
                        target.title(),
                        SubmenuId::SettingsColourEdit(target),
                        &format!("RGBA({}, {}, {}, {})", col.r, col.g, col.b, col.a),
                        true,
                    ).with_preview(col));
                }
                items.push(MenuItem::toggle("Rainbow Mode", self.cfg.rainbow_mode, Action::ToggleRainbow, "Classic Menyoo smooth 20ms HSV rainbow titlebox cycle", true));
            }

            SubmenuId::SettingsColourEdit(target) => {
                let col = self.colour_ref(target);
                items.push(MenuItem::slider("Red", format!("{}", col.r), Action::AdjustColourR(target), "Adjust Red channel (0 - 255)", true).with_preview(col));
                items.push(MenuItem::slider("Green", format!("{}", col.g), Action::AdjustColourG(target), "Adjust Green channel (0 - 255)", true).with_preview(col));
                items.push(MenuItem::slider("Blue", format!("{}", col.b), Action::AdjustColourB(target), "Adjust Blue channel (0 - 255)", true).with_preview(col));
                items.push(MenuItem::slider("Opacity", format!("{}", col.a), Action::AdjustColourA(target), "Adjust Alpha transparency (0 - 255)", true).with_preview(col));
                items.push(MenuItem::sep("---Presets---"));
                for (idx, (name, rgb)) in PRESET_COLOURS.iter().enumerate() {
                    let matched = col.r == rgb[0] && col.g == rgb[1] && col.b == rgb[2];
                    items.push(MenuItem::tick(
                        name,
                        matched,
                        Action::ApplyPresetColour(target, idx),
                        "Apply preset RGB colour",
                        true,
                    ).with_preview(Rgba::new(rgb[0], rgb[1], rgb[2], 255)));
                }
            }

            SubmenuId::SettingsFonts => {
                items.push(MenuItem::submenu("Title", SubmenuId::SettingsFontEdit(FontTarget::Title), self.cfg.font_title.name(), true));
                items.push(MenuItem::submenu("Options", SubmenuId::SettingsFontEdit(FontTarget::Options), self.cfg.font_options.name(), true));
                items.push(MenuItem::submenu("Selected Option", SubmenuId::SettingsFontEdit(FontTarget::Selection), self.cfg.font_selection.name(), true));
                items.push(MenuItem::submenu("Option Breaks", SubmenuId::SettingsFontEdit(FontTarget::Breaks), self.cfg.font_breaks.name(), true));
            }

            SubmenuId::SettingsFontEdit(target) => {
                let cur = self.font_ref(target);
                for f in MenuFont::ALL {
                    items.push(MenuItem::tick(
                        f.name(),
                        cur == f,
                        Action::SetFont(target, f),
                        "Switch typography style immediately",
                        true,
                    ));
                }
            }

            SubmenuId::SettingsMenuPos => {
                items.push(MenuItem::slider("Offset X", format!("{:.1}%", (self.cfg.menu_pos_x + 0.06) * 100.0), Action::AdjustMenuPosX, "Move menu horizontally (Left / Right)", true));
                items.push(MenuItem::slider("Offset Y", format!("{:.1}%", (self.cfg.menu_pos_y + 0.076) * 100.0), Action::AdjustMenuPosY, "Move menu vertically (Left / Right)", true));
                items.push(MenuItem::option("Reset Default Position", Action::ResetMenuPos, "Snap menu back to classic top-left anchor", true));
            }

            SubmenuId::SettingsSound => {
                items.push(MenuItem::toggle("Menu Sounds", self.cfg.sound_enabled, Action::ToggleSoundEnabled, "Enable authentic Sandbox frontend audio cues", true));
                items.push(MenuItem::slider("Sound Volume", format!("{}%", self.cfg.sound_volume), Action::AdjustSoundVolume, "Master menu audio volume (0% - 100%)", true));
                items.push(MenuItem::option("Reload Custom WAVs", Action::ReloadCustomSounds, "Scan menyooStuff/Sounds/*.wav for custom Classic Sandbox rips", true));
                items.push(MenuItem::sep("---Test Frontend Cues---"));
                for cue in [
                    MenuSound::FocusIn,
                    MenuSound::NavUpDown,
                    MenuSound::NavLeftRight,
                    MenuSound::Select,
                    MenuSound::Back,
                    MenuSound::TextArrive,
                    MenuSound::Error,
                ] {
                    items.push(MenuItem::option(
                        cue.display_name(),
                        Action::TestSound(cue),
                        "Press Select to audition sound cue",
                        true,
                    ));
                }
            }

            SubmenuId::SettingsFreeCamBinds => {
                let row_lbl = |slot: u8, vk: u8| -> String {
                    if self.pending_rebind == Some(slot) {
                        "<Press Key...>".into()
                    } else {
                        vk_name(vk)
                    }
                };
                items.push(MenuItem::sep("---Enter=Capture Key | Left/Right=Cycle---"));
                items.push(MenuItem::slider("Move Forward", row_lbl(0, self.cfg.freecam_fwd_vk), Action::RebindFreeCam(0), "Press Enter then any key to bind (Esc=Cancel), or Left/Right to cycle", true));
                items.push(MenuItem::slider("Move Backward", row_lbl(1, self.cfg.freecam_back_vk), Action::RebindFreeCam(1), "Press Enter then any key to bind (Esc=Cancel), or Left/Right to cycle", true));
                items.push(MenuItem::slider("Strafe Left", row_lbl(2, self.cfg.freecam_left_vk), Action::RebindFreeCam(2), "Press Enter then any key to bind (Esc=Cancel), or Left/Right to cycle", true));
                items.push(MenuItem::slider("Strafe Right", row_lbl(3, self.cfg.freecam_right_vk), Action::RebindFreeCam(3), "Press Enter then any key to bind (Esc=Cancel), or Left/Right to cycle", true));
                items.push(MenuItem::slider("Move Up (Ascend)", row_lbl(4, self.cfg.freecam_up_vk), Action::RebindFreeCam(4), "Press Enter then any key to bind (Esc=Cancel), or Left/Right to cycle", true));
                items.push(MenuItem::slider("Move Down (Descend)", row_lbl(5, self.cfg.freecam_down_vk), Action::RebindFreeCam(5), "Press Enter then any key to bind (Esc=Cancel), or Left/Right to cycle", true));
                items.push(MenuItem::slider("Turbo Boost (4x)", row_lbl(6, self.cfg.freecam_turbo_vk), Action::RebindFreeCam(6), "Hold during FreeCam for 4x speed (Gamepad A always works too)", true));
                items.push(MenuItem::slider("Quick Toggle Hotkey", row_lbl(7, self.cfg.freecam_toggle_vk), Action::RebindFreeCam(7), "Optional 1-key FreeCam toggle while menu is closed (Backspace=None)", true));
                items.push(MenuItem::sep("---Instant Keyboard Presets---"));
                items.push(MenuItem::option("Preset: WASD (QWERTY)", Action::ApplyFreeCamPreset(0), "W/S/A/D + Space/Ctrl + Shift", true));
                items.push(MenuItem::option("Preset: ZQSD (AZERTY)", Action::ApplyFreeCamPreset(1), "Z/S/Q/D + Space/Ctrl + Shift (French/Belgian AZERTY)", true));
                items.push(MenuItem::option("Preset: WASD + E / Q Vertical", Action::ApplyFreeCamPreset(2), "W/S/A/D + E (Up) / Q (Down) + Shift", true));
                items.push(MenuItem::option("Preset: Arrows + PgUp / PgDn", Action::ApplyFreeCamPreset(3), "Arrow keys + PgUp/PgDn + Shift", true));
                items.push(MenuItem::option("Preset: Numpad Flight", Action::ApplyFreeCamPreset(4), "Num8/Num2/Num4/Num6 + Num9/Num3 + Num+", true));
                items.push(MenuItem::option("Reset FreeCam Keybinds", Action::ResetFreeCamBinds, "Restore default WASD + Space/Ctrl + Shift (Toggle: None)", true));
            }
        }
        items
    }

    fn freecam_slot_name(slot: u8) -> &'static str {
        match slot {
            0 => "Move Forward",
            1 => "Move Backward",
            2 => "Strafe Left",
            3 => "Strafe Right",
            4 => "Move Up",
            5 => "Move Down",
            6 => "Turbo Boost",
            7 => "Quick Toggle",
            _ => "FreeCam",
        }
    }

    pub fn freecam_vk(&self, slot: u8) -> u8 {
        match slot {
            0 => self.cfg.freecam_fwd_vk,
            1 => self.cfg.freecam_back_vk,
            2 => self.cfg.freecam_left_vk,
            3 => self.cfg.freecam_right_vk,
            4 => self.cfg.freecam_up_vk,
            5 => self.cfg.freecam_down_vk,
            6 => self.cfg.freecam_turbo_vk,
            7 => self.cfg.freecam_toggle_vk,
            _ => 0,
        }
    }

    pub fn set_freecam_vk(&mut self, slot: u8, vk: u8) {
        match slot {
            0 => self.cfg.freecam_fwd_vk = vk,
            1 => self.cfg.freecam_back_vk = vk,
            2 => self.cfg.freecam_left_vk = vk,
            3 => self.cfg.freecam_right_vk = vk,
            4 => self.cfg.freecam_up_vk = vk,
            5 => self.cfg.freecam_down_vk = vk,
            6 => self.cfg.freecam_turbo_vk = vk,
            7 => self.cfg.freecam_toggle_vk = vk,
            _ => {}
        }
    }

    /// Completes an interactive "Press Any Key" FreeCam rebind and persists it to `menyooConfig.ini`.
    pub fn finish_rebind(&mut self, vk: u8) {
        let Some(slot) = self.pending_rebind.take() else {
            return;
        };
        // Normalize left/right modifier keys to unified VK_SHIFT / VK_CONTROL / VK_MENU.
        let norm_vk = match vk {
            0xA0 | 0xA1 => 0x10,
            0xA2 | 0xA3 => 0x11,
            0xA4 | 0xA5 => 0x12,
            other => other,
        };
        self.set_freecam_vk(slot, norm_vk);
        self.sync_bridge();
        if self.cfg.sync_with_config {
            let _ = self.cfg.save(&self.stuff_dir);
        }
        sound::play(MenuSound::Select);
        let label = Self::freecam_slot_name(slot);
        let key_str = vk_name(norm_vk);
        self.push_toast(
            "FreeCam Keybinds",
            label,
            &format!("Bound to {key_str} (saved)."),
            Duration::from_secs(3),
            true,
        );
        self.dirty = true;
    }

    pub fn cancel_rebind(&mut self) {
        if self.pending_rebind.take().is_some() {
            BRIDGE.awaiting_rebind.store(false, Ordering::Relaxed);
            sound::play(MenuSound::Back);
            self.dirty = true;
        }
    }

    /// Toggles FreeCam via the optional customizable Quick Toggle hotkey while menu is closed.
    pub fn trigger_freecam_toggle_hotkey(&mut self) {
        if crate::is_proxy_mode() && !hook::is_installed() {
            return;
        }
        self.execute(Action::ToggleFreeCam, 0);
        sound::play(MenuSound::Select);
        self.dirty = true;
    }

    /// Global Waypoint quick hotkey (`F6` = instant warp to active waypoint; `Shift+F6` = open
    /// Menyoo directly into `Waypoint Manager & GPS`). Works even while the menu is closed!
    pub fn trigger_waypoint_hotkey(&mut self, open_manager: bool) {
        if !self.waypoint_hotkey_f6 {
            return;
        }
        if crate::is_proxy_mode() && !hook::is_installed() {
            return;
        }
        if open_manager {
            self.stack.clear();
            self.stack.push((SubmenuId::MainMenu, 3, None));
            self.stack.push((SubmenuId::TeleportOptions, 2, None));
            self.current_sub = SubmenuId::WaypointManager;
            self.section = None;
            self.current_op = 1;
            self.is_open = true;
            BRIDGE.overlay_active.store(true, Ordering::Release);
            sound::play(MenuSound::Select);
        } else {
            self.execute(Action::TeleportWaypoint, 0);
        }
        self.dirty = true;
    }

    fn colour_ref(&self, target: ColourTarget) -> Rgba {
        match target {
            ColourTarget::TitleBox => self.cfg.titlebox,
            ColourTarget::Background => self.cfg.bg,
            ColourTarget::TitleText => self.cfg.titletext,
            ColourTarget::OptionText => self.cfg.optiontext,
            ColourTarget::SelectedText => self.cfg.selectedtext,
            ColourTarget::OptionBreaks => self.cfg.optionbreaks,
            ColourTarget::OptionCount => self.cfg.optioncount,
            ColourTarget::SelectionBox => self.cfg.selectionhi,
            ColourTarget::Accent => self.cfg.accent,
        }
    }

    fn colour_mut(&mut self, target: ColourTarget) -> &mut Rgba {
        match target {
            ColourTarget::TitleBox => &mut self.cfg.titlebox,
            ColourTarget::Background => &mut self.cfg.bg,
            ColourTarget::TitleText => &mut self.cfg.titletext,
            ColourTarget::OptionText => &mut self.cfg.optiontext,
            ColourTarget::SelectedText => &mut self.cfg.selectedtext,
            ColourTarget::OptionBreaks => &mut self.cfg.optionbreaks,
            ColourTarget::OptionCount => &mut self.cfg.optioncount,
            ColourTarget::SelectionBox => &mut self.cfg.selectionhi,
            ColourTarget::Accent => &mut self.cfg.accent,
        }
    }

    fn font_ref(&self, target: FontTarget) -> MenuFont {
        match target {
            FontTarget::Title => self.cfg.font_title,
            FontTarget::Options => self.cfg.font_options,
            FontTarget::Selection => self.cfg.font_selection,
            FontTarget::Breaks => self.cfg.font_breaks,
        }
    }

    pub(crate) fn execute(&mut self, action: Action, dir: i32) {
        let step_dir = if dir == 0 { 1 } else { dir };
        match action {
            Action::None => {}
            Action::OpenSub(sub) => self.enter_sub(sub),
            Action::OpenSection(k) => self.enter_section(k),
            Action::OpenTextPrompt(kind) => self.open_text_prompt(kind),

            // --- Player & LIVE Controls ---
            Action::ReplenishPlayer => {
                if hook::enqueue(MainThreadCmd::ReplenishAndRepair) {
                    self.push_toast("", "", "Chugged a Sprunk & topped off your gear. Health & car restored!", Duration::from_secs(4), true);
                } else {
                    self.push_toast("Menyoo", "Hook Off", "Enable Main-Thread Cheat Hook in RVA Inspector first.", Duration::from_secs(4), false);
                }
            }
            Action::TogglePlayerInvincible => {
                self.player_invincible = !self.player_invincible;
                self.sync_hook_loops();
                let _ = hook::enqueue(MainThreadCmd::SetPlayerGodMode(self.player_invincible));
                self.push_toast(
                    "",
                    "",
                    if self.player_invincible {
                        "God Mode ON — Native DPF_NotDamagedByAnything + health/armor lock."
                    } else {
                        "God Mode OFF — Back to regular Metro Local mortality."
                    },
                    Duration::from_secs(4),
                    false,
                );
            }
            Action::TogglePlayerInvisible => {
                self.player_invisible = !self.player_invisible;
                self.sync_hook_loops();
                let _ = hook::enqueue(MainThreadCmd::SetPlayerInvisible(self.player_invisible));
                self.push_toast(
                    "",
                    "",
                    if self.player_invisible {
                        "Invisibility ON — SetEntityAlpha(0) active!"
                    } else {
                        "Invisibility OFF — ResetEntityAlpha restored visibility."
                    },
                    Duration::from_secs(3),
                    false,
                );
            }
            Action::ToggleNoRagdoll => {
                self.player_no_ragdoll = !self.player_no_ragdoll;
                self.sync_hook_loops();
                let _ = hook::enqueue(MainThreadCmd::SetPedNoRagdoll(self.player_no_ragdoll));
                self.push_toast(
                    "",
                    "",
                    if self.player_no_ragdoll {
                        "No Ragdoll ON — Rock-solid stance enabled."
                    } else {
                        "No Ragdoll OFF — Ragdoll physics restored."
                    },
                    Duration::from_secs(3),
                    false,
                );
            }
            Action::ToggleSeatbelt => {
                self.player_seatbelt = !self.player_seatbelt;
                self.sync_hook_loops();
                let _ = hook::enqueue(MainThreadCmd::SetSeatbelt(self.player_seatbelt));
                self.push_toast(
                    "",
                    "",
                    if self.player_seatbelt {
                        "Seatbelt ON — Buckle up! Anti-eject & in-vehicle ragdoll protection active."
                    } else {
                        "Seatbelt OFF — Windshield physics restored."
                    },
                    Duration::from_secs(3),
                    false,
                );
            }
            Action::ToggleSuperRun => {
                self.player_super_run = !self.player_super_run;
                self.sync_hook_loops();
                self.push_toast(
                    "",
                    "",
                    if self.player_super_run {
                        "Super Run ON — Hold W + Shift on foot for Metro Flash speed!"
                    } else {
                        "Super Run OFF."
                    },
                    Duration::from_secs(4),
                    false,
                );
            }
            Action::ToggleSuperJump => {
                self.player_super_jump = !self.player_super_jump;
                self.sync_hook_loops();
                self.push_toast(
                    "",
                    "",
                    if self.player_super_jump {
                        "Super Jump ON — Native PLAYER_RESET_FLAG_SUPER_JUMP_ON active!"
                    } else {
                        "Super Jump OFF."
                    },
                    Duration::from_secs(3),
                    false,
                );
            }
            Action::ToggleNeverWanted => {
                self.player_never_wanted = !self.player_never_wanted;
                if self.player_never_wanted {
                    self.player_wanted_level = 0;
                    let _ = hook::enqueue(MainThreadCmd::SetWantedLevel(0));
                }
                self.sync_hook_loops();
                self.push_toast(
                    "",
                    "",
                    if self.player_never_wanted {
                        "Never Wanted ON — Metro PD mysteriously lost your license plate."
                    } else {
                        "Never Wanted OFF — Metro PD remembers who you are."
                    },
                    Duration::from_secs(4),
                    false,
                );
            }
            Action::AdjustWantedLevel => {
                self.player_wanted_level = (self.player_wanted_level + step_dir).clamp(0, 6);
                if self.player_wanted_level > 0 {
                    self.player_never_wanted = false;
                    self.sync_hook_loops();
                }
                let _ = hook::enqueue(MainThreadCmd::SetWantedLevel(self.player_wanted_level));
                if self.player_wanted_level == 5 {
                    self.push_toast("Metro PD", "5 STARS", "Every state trooper and tactical unit in Metro is en route.", Duration::from_secs(4), false);
                } else if self.player_wanted_level == 6 {
                    self.push_toast("Metro National Guard", "6 STARS (UNCAPPED!)", "Maximum 6-Star military alert engaged across Metro!", Duration::from_secs(5), true);
                }
            }
            Action::ToggleBuiltInCheatFlag(idx) => {
                if hook::enqueue(MainThreadCmd::ToggleBuiltInCheatFlag(idx)) {
                    self.push_toast("Built-In Cheat", "LIVE Toggle", &format!("Toggled g_CheatFlags[{idx}]"), Duration::from_secs(3), false);
                } else {
                    // Direct safe byte toggle even without main-thread hook!
                    let base = BRIDGE.title_image_base.load(Ordering::Relaxed);
                    if base != 0 && self.rvas.cheat_flags_base != 0 {
                        let addr = (base + self.rvas.cheat_flags_base + idx as u64) as usize;
                        if let Some(cur) = trainer::safe_read::<u8>(addr) {
                            let _ = trainer::safe_write::<u8>(addr, cur ^ 1);
                            self.push_toast("Built-In Cheat", "Direct RAM Toggle", &format!("g_CheatFlags[{idx}] = {}", cur ^ 1), Duration::from_secs(3), false);
                        }
                    } else {
                        self.push_toast("Built-In Cheat", "Preview Mode", &format!("g_CheatFlags[{idx}] ready for live title."), Duration::from_secs(3), false);
                    }
                }
            }
            Action::TogglePlayerProof(flag) => {
                let bit = 1u32 << flag;
                let next_on = (self.player_proofs_mask & bit) == 0;
                if next_on {
                    self.player_proofs_mask |= bit;
                } else {
                    self.player_proofs_mask &= !bit;
                }
                let _ = hook::enqueue(MainThreadCmd::SetPlayerDamageProofFlag {
                    flag,
                    enable: next_on,
                });
                self.push_toast(
                    "Damage Proofs",
                    if next_on { "Enabled" } else { "Disabled" },
                    &format!("eDamageProofFlags[{flag}] = {next_on}"),
                    Duration::from_secs(3),
                    false,
                );
            }
            Action::ToggleInfStamina => {
                self.player_inf_stamina = !self.player_inf_stamina;
                self.sync_hook_loops();
                self.push_toast(
                    "Player Options",
                    "Infinite Stamina",
                    if self.player_inf_stamina { "Infinite Stamina ON." } else { "Infinite Stamina OFF." },
                    Duration::from_secs(3),
                    false,
                );
            }
            Action::ForcePlayerSkyfall => {
                if hook::enqueue(MainThreadCmd::ForcePlayerSkyfall) {
                    self.push_toast("Player Options", "Skyfall!", "Launched +26 m/s skyward!", Duration::from_secs(3), true);
                }
            }
            Action::RandomizeWardrobe => {
                if hook::enqueue(MainThreadCmd::RandomizePlayerWardrobe) {
                    self.push_toast("Player Options", "Wardrobe", "Applied native SetPedRandomVariation!", Duration::from_secs(3), true);
                }
            }
            Action::AddStoryCash { amount, bank } => {
                if hook::enqueue(MainThreadCmd::AddStoryCash { amount, bank }) {
                    self.push_toast(
                        "Cash & Bank",
                        "CURRENCY_CASH",
                        &format!("Added +${amount} directly to Story Mode inventory!"),
                        Duration::from_secs(4),
                        true,
                    );
                } else {
                    self.push_toast("Cash & Bank", "Hook Off", "Enable Main-Thread Hook in RVA Inspector first.", Duration::from_secs(4), false);
                }
            }
            Action::RefreshCashBalances => {
                let _ = hook::enqueue(MainThreadCmd::RefreshCashBalances);
                self.push_toast("Cash & Bank", "Refreshed", "Queried live Story Mode Wallet & Bank balances.", Duration::from_secs(2), false);
            }
            Action::AdjustWardrobeSeed => {
                self.wardrobe_seed = ((self.wardrobe_seed as i32 + step_dir).rem_euclid(256)) as u32;
                let _ = hook::enqueue(MainThreadCmd::SetPedWardrobeSeed(self.wardrobe_seed));
            }
            Action::ApplyWardrobeSeed => {
                if hook::enqueue(MainThreadCmd::SetPedWardrobeSeed(self.wardrobe_seed)) {
                    self.push_toast(
                        "Wardrobe",
                        "Outfit Applied",
                        &format!("Applied deterministic outfit Seed #{}!", self.wardrobe_seed),
                        Duration::from_secs(3),
                        true,
                    );
                }
            }
            Action::LoadSavedOutfit(idx) => {
                if let Some(name) = self.saved_outfits.get(idx).cloned()
                    && let Some(o) = trainer::load_outfit(&self.stuff_dir, &name)
                {
                    self.wardrobe_seed = o.seed;
                    if o.outfit_handle != 0 {
                        let _ = hook::enqueue(MainThreadCmd::ApplyPedOutfitHandle(o.outfit_handle));
                    } else {
                        let _ = hook::enqueue(MainThreadCmd::SetPedWardrobeSeed(o.seed));
                    }
                    self.push_toast(
                        "Wardrobe",
                        "Loaded Outfit",
                        &format!("Applied \"{}\"!", o.name),
                        Duration::from_secs(3),
                        true,
                    );
                }
            }
            Action::ScanLivePeds => {
                self.rescan_live_peds(false);
                self.current_op = 0;
                self.clamp_selection(true);
            }
            Action::ClearPedSearch => {
                self.ped_search.clear();
                self.rebuild_ped_filter();
                self.current_op = 0;
                self.clamp_selection(true);
            }
            Action::CyclePedFilter => {
                self.ped_filter_idx = ((self.ped_filter_idx as i32 + step_dir)
                    .rem_euclid(PED_CATEGORY_FILTERS.len() as i32)) as usize;
                self.rebuild_ped_filter();
                self.clamp_selection(true);
            }
            Action::SpawnLivePed { idx, bodyguard } => {
                if self.live_peds.is_empty() {
                    self.rescan_live_peds(false);
                }
                if let Some(p) = self.live_peds.get(idx).cloned() {
                    let role = if bodyguard { self.ped_spawn_role } else { 0 };
                    let (wep_hash, wep_name) = self.selected_ped_weapon();
                    let inv = role == 1 && self.ped_spawn_invincible;
                    if hook::enqueue(MainThreadCmd::SpawnPedEx {
                        hash64: p.hash64,
                        role,
                        weapon_hash32: if role == 0 { 0 } else { wep_hash },
                        invincible: inv,
                        add_to_spooner: true,
                    }) {
                        self.sync_hook_loops();
                        let role_lbl = PED_SPAWN_ROLES[(role as usize) % PED_SPAWN_ROLES.len()];
                        self.push_toast(
                            "Peds & Squad AI",
                            role_lbl,
                            &format!("Spawning {} armed with {}!", p.name, wep_name),
                            Duration::from_secs(3),
                            true,
                        );
                    } else {
                        self.push_toast("Ped Spawner", "Hook Off", "Enable Main-Thread Hook in RVA Inspector first.", Duration::from_secs(4), false);
                    }
                }
            }
            Action::ToggleBodyguardFollow => {
                self.bodyguard_follow = !self.bodyguard_follow;
                self.sync_hook_loops();
            }
            Action::ClearBodyguards => {
                let _ = hook::enqueue(MainThreadCmd::ClearBodyguards);
                self.sync_hook_loops();
                self.push_toast("Peds & Bodyguards", "Cleared", "Dismissed all spawned bodyguards.", Duration::from_secs(3), false);
            }
            Action::ToggleAutoClean => {
                self.player_auto_clean = !self.player_auto_clean;
                self.sync_hook_loops();
                self.push_toast("", "", if self.player_auto_clean { "Auto-Clean ON." } else { "Auto-Clean OFF." }, Duration::from_secs(3), false);
            }
            Action::ToggleIgnored => {
                self.player_ignored = !self.player_ignored;
                if self.player_ignored {
                    self.player_wanted_level = 0;
                }
                self.sync_hook_loops();
                let _ = hook::enqueue(MainThreadCmd::SetIgnoredByAll(self.player_ignored));
                self.push_toast(
                    "",
                    "",
                    if self.player_ignored {
                        "Ignored By Everyone ON — Police & Sandbox NPCs completely ignore you!"
                    } else {
                        "Ignored By Everyone OFF — NPC & police awareness restored."
                    },
                    Duration::from_secs(4),
                    false,
                );
            }
            Action::ToggleFreeCam => {
                self.freecam_enabled = !self.freecam_enabled;
                if self.freecam_enabled {
                    self.detached_cam_mode = false;
                }
                self.sync_hook_loops();
                let _ = hook::enqueue(MainThreadCmd::SetEntityFrozen(self.freecam_enabled));
                self.push_toast(
                    "",
                    "",
                    if self.freecam_enabled {
                        "FreeCam No-Clip ON — Close menu & fly with your FreeCam Keybinds!"
                    } else {
                        "FreeCam No-Clip OFF — Gravity & physics restored."
                    },
                    Duration::from_secs(5),
                    true,
                );
            }
            Action::AdjustNoclipSpeed => {
                self.noclip_speed = ((self.noclip_speed + step_dir as f32 * 0.25) * 4.0).round() / 4.0;
                self.noclip_speed = self.noclip_speed.clamp(0.25, 5.0);
                self.sync_hook_loops();
            }

            Action::ToggleMouseLookLive => {
                BRIDGE.toggle_mouse_look_req.store(true, Ordering::Release);
            }
            Action::AdjustMouseSens => {
                self.mouse_sens = ((self.mouse_sens + step_dir as f32 * 0.05) * 20.0).round() / 20.0;
                self.mouse_sens = self.mouse_sens.clamp(0.10, 4.00);
                BRIDGE.kbm_override.store(true, Ordering::Release);
                self.sync_bridge();
            }
            Action::AdjustMouseDeadzone => {
                self.mouse_deadzone = ((self.mouse_deadzone + step_dir as f32 * 0.02) * 50.0).round() / 50.0;
                self.mouse_deadzone = self.mouse_deadzone.clamp(0.0, 0.50);
                BRIDGE.kbm_override.store(true, Ordering::Release);
                self.sync_bridge();
            }
            Action::ToggleMouseInvertY => {
                self.mouse_invert_y = !self.mouse_invert_y;
                BRIDGE.kbm_override.store(true, Ordering::Release);
                self.sync_bridge();
            }
            Action::ToggleAutoSprint => {
                self.auto_sprint = !self.auto_sprint;
                self.sync_bridge();
                self.push_toast(
                    "Menyoo Controls",
                    "LIVE Input Assist",
                    if self.auto_sprint { "Auto-Sprint ON" } else { "Auto-Sprint OFF" },
                    Duration::from_secs(3),
                    false,
                );
            }
            Action::ToggleDisableRumble => {
                self.disable_rumble = !self.disable_rumble;
                self.sync_bridge();
            }
            Action::TestRumble => {
                BRIDGE.test_rumble_ticks.store(32, Ordering::Release);
                self.push_toast("Menyoo Controls", "Haptics", "Sent rumble pulse to Slot 0 pad.", Duration::from_secs(2), false);
            }

            // --- Vehicle ---
            Action::SpawnVehicle(idx) => {
                if let Some((name, _)) = VEHICLE_CATALOG.get(idx) {
                    self.push_toast("Vehicle Spawner", "Preview Mode", &format!("{name}: launch Sandbox Engine to auto-scan all real models."), Duration::from_secs(3), false);
                }
            }
            Action::SpawnBuiltInVehicle(idx) => {
                if let Some(v) = self.rvas.builtin_vehicles.get(idx).cloned() {
                    if hook::enqueue(MainThreadCmd::SpawnVehicleHash64 {
                        hash64: v.hash64,
                        keep_prev: self.cfg.keep_spawned_vehicles,
                        warp_inside: self.cfg.spawn_inside_vehicle,
                    }) {
                        self.push_toast(
                            "",
                            "",
                            &format!("Streaming & spawning {} from Apex Customs (auto-retry active)!", v.name),
                            Duration::from_secs(3),
                            true,
                        );
                    } else {
                        self.push_toast(
                            "Vehicle Spawner",
                            "Hook Off",
                            "Enable Main-Thread Cheat Hook in RVA Inspector first.",
                            Duration::from_secs(4),
                            false,
                        );
                    }
                }
            }
            Action::SpawnLiveVehicle(idx) => {
                if let Some(v) = self.live_vehicles.get(idx).cloned() {
                    if hook::enqueue(MainThreadCmd::SpawnVehicleHash64 {
                        hash64: v.hash64,
                        keep_prev: self.cfg.keep_spawned_vehicles,
                        warp_inside: self.cfg.spawn_inside_vehicle,
                    }) {
                        self.push_toast(
                            "",
                            "",
                            &format!("Streaming & spawning {} [{}] (auto-retry active)!", v.name, v.category),
                            Duration::from_secs(3),
                            true,
                        );
                    } else {
                        self.push_toast(
                            "Vehicle Spawner",
                            "Hook Off",
                            "Enable Main-Thread Cheat Hook in RVA Inspector first.",
                            Duration::from_secs(4),
                            false,
                        );
                    }
                }
            }
            Action::ScanLiveVehicles => {
                self.rescan_live_vehicles(false);
                self.current_op = 0;
                self.clamp_selection(true);
            }
            Action::CycleVehicleCategory => {
                self.veh_category_idx = ((self.veh_category_idx as i32 + step_dir)
                    .rem_euclid(VEHICLE_CATEGORIES.len() as i32)) as usize;
                self.rebuild_veh_filter();
                self.clamp_selection(true);
            }
            Action::ToggleKeepSpawnedVehicles => {
                self.cfg.keep_spawned_vehicles = !self.cfg.keep_spawned_vehicles;
            }
            Action::ToggleSpawnInsideVehicle => {
                self.cfg.spawn_inside_vehicle = !self.cfg.spawn_inside_vehicle;
                self.push_toast(
                    "Vehicle Spawner",
                    "Spawn Inside",
                    if self.cfg.spawn_inside_vehicle {
                        "Auto-warp into driver's seat ON!"
                    } else {
                        "Spawn in front of player (ground-drop) mode."
                    },
                    Duration::from_secs(3),
                    false,
                );
            }
            Action::WarpIntoLastVehicle => {
                if hook::enqueue(MainThreadCmd::WarpIntoLastSpawnedVehicle) {
                    self.push_toast("Menyoo Vehicle", "Driver Seat", "Warped into last spawned vehicle!", Duration::from_secs(3), true);
                }
            }
            Action::ClearVehicleSearch => {
                self.vehicle_search.clear();
                self.rebuild_veh_filter();
                self.current_op = 0;
                self.clamp_selection(true);
            }
            Action::VehicleRepair => {
                self.veh_dirt_level = 0.0;
                let _ = hook::enqueue(MainThreadCmd::SetVehicleDirtLevel(0.0));
                if hook::enqueue(MainThreadCmd::VehicleRepairSilent) {
                    self.push_toast("Menyoo Vehicle", "LIVE Repair", "Repaired & washed vehicle on main thread!", Duration::from_secs(3), true);
                } else {
                    self.push_toast("Menyoo Vehicle", "Hook Off", "Enable Main-Thread Hook in RVA Inspector first.", Duration::from_secs(4), false);
                }
            }
            Action::FlipVehicleUpright => {
                if hook::enqueue(MainThreadCmd::FlipVehicleUpright) {
                    self.push_toast("Menyoo Vehicle", "Flip Upright", "Leveled vehicle upright onto road!", Duration::from_secs(3), true);
                }
            }
            Action::DeleteCurrentVehicle => {
                if hook::enqueue(MainThreadCmd::DeleteCurrentVehicle) {
                    self.push_toast("Menyoo Vehicle", "Deleted", "Removed vehicle via DestroyEntity!", Duration::from_secs(3), true);
                }
            }
            Action::ToggleVehicleEngine => {
                if hook::enqueue(MainThreadCmd::ToggleVehicleEngine) {
                    self.push_toast("Menyoo Vehicle", "Engine", "Toggled vehicle engine state!", Duration::from_secs(3), false);
                }
            }
            Action::VehicleDoorsAll(mode) => {
                let _ = hook::enqueue(MainThreadCmd::VehicleDoors { mode, door_idx: -1 });
                let lbl = match mode {
                    0 => "Opened all doors!",
                    1 => "Shut all doors!",
                    _ => "Popped all doors!",
                };
                self.push_toast("Vehicle Doors", "LIVE", lbl, Duration::from_secs(3), false);
            }
            Action::VehicleDoorSingle(mode, door_idx) => {
                let _ = hook::enqueue(MainThreadCmd::VehicleDoors { mode, door_idx });
            }
            Action::ToggleVehWeapons => {
                self.veh_weapons = !self.veh_weapons;
                self.sync_hook_loops();
                self.push_toast(
                    "Menyoo Vehicle",
                    "Vehicle Weapons",
                    if self.veh_weapons { "Vehicle Rockets ON — Press LMB / E / L3 while driving!" } else { "Vehicle Weapons OFF." },
                    Duration::from_secs(3),
                    false,
                );
            }
            Action::AdjustVehPowerMult => {
                self.veh_power_mult = ((self.veh_power_mult + step_dir as f32 * 0.25) * 4.0).round() / 4.0;
                self.veh_power_mult = self.veh_power_mult.clamp(0.5, 10.0);
                self.sync_hook_loops();
            }
            Action::AdjustVehSecR => {
                self.veh_sec_rgb[0] = (self.veh_sec_rgb[0] as i32 + step_dir * 5).clamp(0, 255) as u8;
                let _ = hook::enqueue(MainThreadCmd::SetVehicleSecondaryRgb(self.veh_sec_rgb));
            }
            Action::AdjustVehSecG => {
                self.veh_sec_rgb[1] = (self.veh_sec_rgb[1] as i32 + step_dir * 5).clamp(0, 255) as u8;
                let _ = hook::enqueue(MainThreadCmd::SetVehicleSecondaryRgb(self.veh_sec_rgb));
            }
            Action::AdjustVehSecB => {
                self.veh_sec_rgb[2] = (self.veh_sec_rgb[2] as i32 + step_dir * 5).clamp(0, 255) as u8;
                let _ = hook::enqueue(MainThreadCmd::SetVehicleSecondaryRgb(self.veh_sec_rgb));
            }
            Action::ApplyVehSecPreset(idx) => {
                if let Some((name, rgb)) = PRESET_COLOURS.get(idx) {
                    self.veh_sec_rgb = *rgb;
                    let _ = hook::enqueue(MainThreadCmd::SetVehicleSecondaryRgb(*rgb));
                    self.push_toast("Menyoo Customs", "Secondary Paint", &format!("Applied 2nd color: {name}"), Duration::from_secs(3), true);
                }
            }
            Action::ToggleVehNeon => {
                self.veh_neon_enabled = !self.veh_neon_enabled;
                self.veh_neon_channels = [self.veh_neon_enabled; 4];
                let _ = hook::enqueue(MainThreadCmd::SetVehicleNeonChannels(self.veh_neon_channels));
                if self.veh_neon_enabled {
                    let _ = hook::enqueue(MainThreadCmd::SetVehicleNeonRgb(self.veh_neon_rgb));
                }
                self.push_toast(
                    "Apex Customs",
                    "Underglow Neon",
                    if self.veh_neon_enabled { "All 4 neon underglow tubes ON!" } else { "Underglow neon OFF." },
                    Duration::from_secs(3),
                    self.veh_neon_enabled,
                );
            }
            Action::AdjustVehNeonR => {
                self.veh_neon_rgb[0] = (self.veh_neon_rgb[0] as i32 + step_dir * 5).clamp(0, 255) as u8;
                let _ = hook::enqueue(MainThreadCmd::SetVehicleNeonRgb(self.veh_neon_rgb));
            }
            Action::AdjustVehNeonG => {
                self.veh_neon_rgb[1] = (self.veh_neon_rgb[1] as i32 + step_dir * 5).clamp(0, 255) as u8;
                let _ = hook::enqueue(MainThreadCmd::SetVehicleNeonRgb(self.veh_neon_rgb));
            }
            Action::AdjustVehNeonB => {
                self.veh_neon_rgb[2] = (self.veh_neon_rgb[2] as i32 + step_dir * 5).clamp(0, 255) as u8;
                let _ = hook::enqueue(MainThreadCmd::SetVehicleNeonRgb(self.veh_neon_rgb));
            }
            Action::ApplyVehNeonPreset(idx) => {
                if let Some((name, rgb)) = PRESET_COLOURS.get(idx) {
                    self.veh_neon_rgb = *rgb;
                    self.veh_neon_enabled = true;
                    let _ = hook::enqueue(MainThreadCmd::SetVehicleNeonEnabled(true));
                    let _ = hook::enqueue(MainThreadCmd::SetVehicleNeonRgb(*rgb));
                    self.push_toast("Apex Customs", "Neon Kit", &format!("Applied {name} underglow neon!"), Duration::from_secs(3), true);
                }
            }
            Action::AdjustVehDirtLevel => {
                self.veh_dirt_level = ((self.veh_dirt_level + step_dir as f32 * 0.1) * 10.0).round() / 10.0;
                self.veh_dirt_level = self.veh_dirt_level.clamp(0.0, 1.0);
                let _ = hook::enqueue(MainThreadCmd::SetVehicleDirtLevel(self.veh_dirt_level));
            }
            Action::AdjustVehModKit => {
                self.veh_mod_kit = ((self.veh_mod_kit as i32 + step_dir).rem_euclid(33)) as u32;
                let _ = hook::enqueue(MainThreadCmd::SetVehicleModKit(self.veh_mod_kit));
            }
            Action::MaxUpgradeVehicle => {
                self.veh_dirt_level = 0.0;
                self.veh_power_mult = self.veh_power_mult.max(2.0);
                self.veh_invincible = true;
                self.veh_bulletproof_tires = true;
                self.veh_grip_mult = 1.35;
                self.veh_gloss = 1.0;
                self.veh_fuel_rate = 0.0;
                self.veh_neon_enabled = true;
                self.veh_neon_channels = [true; 4];
                self.veh_mod_bits_mask |=
                    (1 << 23) | (1 << 24) | (1 << 25) | (1 << 26) | (1 << 27) | (1 << 28) | (1 << 29);
                self.sync_hook_loops();
                let _ = hook::enqueue(MainThreadCmd::SetVehicleGodMode(true));
                let _ = hook::enqueue(MainThreadCmd::MaxUpgradeVehicle);
                self.push_toast("Apex Customs", "MAX UPGRADE", "Full Turbo/Nitrous/Subwoofer/Xenon/Neon/Bulletproof/Gloss/0x Fuel!", Duration::from_secs(4), true);
            }
            Action::LoadSavedVehicle(idx) => {
                if let Some(name) = self.saved_vehicles.get(idx).cloned()
                    && let Some(v) = trainer::load_custom_vehicle(&self.stuff_dir, &name)
                {
                    self.veh_custom_rgb = v.primary_rgb;
                    self.veh_sec_rgb = v.secondary_rgb;
                    self.veh_mod_kit = v.mod_kit;
                    self.veh_dirt_level = v.dirt_level;
                    self.veh_invincible = v.invincible;
                    self.veh_power_mult = v.power_mult;
                    self.veh_plate_text = v.plate_text.clone();
                    self.veh_neon_channels = [
                        (v.neon_channels & 1) != 0,
                        (v.neon_channels & 2) != 0,
                        (v.neon_channels & 4) != 0,
                        (v.neon_channels & 8) != 0,
                    ];
                    self.veh_neon_enabled = v.neon_channels != 0;
                    self.veh_extras_mask = v.extras_mask;
                    self.veh_gloss = v.gloss;
                    self.veh_livery = v.livery;
                    self.veh_fuel_rate = v.fuel_rate;
                    self.veh_rainbow = false;
                    self.sync_hook_loops();
                    if v.hash64 != 0 {
                        let _ = hook::enqueue(MainThreadCmd::SpawnVehicleHash64 {
                            hash64: v.hash64,
                            keep_prev: self.cfg.keep_spawned_vehicles,
                            warp_inside: self.cfg.spawn_inside_vehicle,
                        });
                    }
                    let _ = hook::enqueue(MainThreadCmd::SetVehicleCustomRgb(v.primary_rgb));
                    let _ = hook::enqueue(MainThreadCmd::SetVehicleSecondaryRgb(v.secondary_rgb));
                    let _ = hook::enqueue(MainThreadCmd::SetVehicleModKit(v.mod_kit));
                    let _ = hook::enqueue(MainThreadCmd::SetVehicleDirtLevel(v.dirt_level));
                    let _ = hook::enqueue(MainThreadCmd::SetVehicleGodMode(v.invincible));
                    let _ = hook::enqueue(MainThreadCmd::SetVehicleNeonChannels(self.veh_neon_channels));
                    let _ = hook::enqueue(MainThreadCmd::SetVehicleGloss(v.gloss));
                    let _ = hook::enqueue(MainThreadCmd::SetVehicleLivery(v.livery));
                    let _ = hook::enqueue(MainThreadCmd::SetVehicleFuelRate(v.fuel_rate));
                    for extra_id in 1..=13u32 {
                        if (v.extras_mask & (1u32 << extra_id)) != 0 {
                            let _ = hook::enqueue(MainThreadCmd::SetVehicleExtra { extra_id, enable: true });
                        }
                    }
                    self.push_toast("Apex Customs", "Loaded Ride", &format!("Loaded custom build: {} [{}]", v.name, v.plate_text), Duration::from_secs(4), true);
                }
            }
            Action::ToggleVehInvincible => {
                self.veh_invincible = !self.veh_invincible;
                self.sync_hook_loops();
                let _ = hook::enqueue(MainThreadCmd::SetVehicleGodMode(self.veh_invincible));
                self.push_toast(
                    "",
                    "",
                    if self.veh_invincible {
                        "Vehicle God Mode ON — Native DPF_NotDamagedByAnything + auto-repair!"
                    } else {
                        "Vehicle God Mode OFF."
                    },
                    Duration::from_secs(3),
                    false,
                );
            }
            Action::ToggleVehAutoRepair => {
                self.veh_auto_repair = !self.veh_auto_repair;
                self.sync_hook_loops();
            }
            Action::ToggleVehRainbow => {
                self.veh_rainbow = !self.veh_rainbow;
                self.sync_hook_loops();
                self.push_toast(
                    "",
                    "",
                    if self.veh_rainbow {
                        "Rainbow Vehicle Paint ON — Live 30 Hz HSV shader cycle!"
                    } else {
                        "Rainbow Vehicle Paint OFF."
                    },
                    Duration::from_secs(3),
                    false,
                );
            }
            Action::ToggleVehHornBoost => {
                self.veh_horn_boost = !self.veh_horn_boost;
                self.sync_hook_loops();
                self.push_toast(
                    "",
                    "",
                    if self.veh_horn_boost {
                        "Horn Boost ON — Hold E or L3 while driving to rocket boost!"
                    } else {
                        "Horn Boost OFF."
                    },
                    Duration::from_secs(4),
                    false,
                );
            }
            Action::ToggleVehFly => {
                self.veh_fly = !self.veh_fly;
                self.sync_hook_loops();
                self.push_toast(
                    "",
                    "",
                    if self.veh_fly {
                        "Vehicle Fly Mode ON — W/S thrust, Space/Ctrl altitude, Shift afterburner!"
                    } else {
                        "Vehicle Fly Mode OFF."
                    },
                    Duration::from_secs(4),
                    false,
                );
            }
            Action::AdjustVehCustomR => {
                self.veh_rainbow = false;
                self.veh_custom_rgb[0] = (self.veh_custom_rgb[0] as i32 + step_dir * 5).clamp(0, 255) as u8;
                self.sync_hook_loops();
                let _ = hook::enqueue(MainThreadCmd::SetVehicleCustomRgb(self.veh_custom_rgb));
            }
            Action::AdjustVehCustomG => {
                self.veh_rainbow = false;
                self.veh_custom_rgb[1] = (self.veh_custom_rgb[1] as i32 + step_dir * 5).clamp(0, 255) as u8;
                self.sync_hook_loops();
                let _ = hook::enqueue(MainThreadCmd::SetVehicleCustomRgb(self.veh_custom_rgb));
            }
            Action::AdjustVehCustomB => {
                self.veh_rainbow = false;
                self.veh_custom_rgb[2] = (self.veh_custom_rgb[2] as i32 + step_dir * 5).clamp(0, 255) as u8;
                self.sync_hook_loops();
                let _ = hook::enqueue(MainThreadCmd::SetVehicleCustomRgb(self.veh_custom_rgb));
            }
            Action::ApplyVehPaintPreset(idx) => {
                if let Some((name, rgb)) = PRESET_COLOURS.get(idx) {
                    self.veh_rainbow = false;
                    self.veh_custom_rgb = *rgb;
                    self.sync_hook_loops();
                    let _ = hook::enqueue(MainThreadCmd::SetVehicleCustomRgb(*rgb));
                    self.push_toast("Menyoo Customs", "LIVE Paint", &format!("Painted vehicle: {name}"), Duration::from_secs(3), true);
                }
            }
            Action::ToggleAutoDrive => {
                self.auto_drive = !self.auto_drive;
                self.sync_bridge();
                self.push_toast(
                    "Menyoo Vehicle",
                    "LIVE Cruise Control",
                    if self.auto_drive { "Auto-Drive RT Cruise ON" } else { "Auto-Drive RT Cruise OFF" },
                    Duration::from_secs(3),
                    false,
                );
            }

            // --- Teleport (Real Main-Thread `CEntity::SetMatrix` + `UpdateWorldPosition` — Zero Snap-Back!) ---
            Action::TeleportForward => {
                if let Some([x, y, z]) = self.world.player_xyz {
                    let [fx, fy] = self.world.forward_xy.unwrap_or([1.0, 0.0]);
                    let target = [x + fx * 5.0, y + fy * 5.0, z + 0.35];
                    let base = BRIDGE.title_image_base.load(Ordering::Relaxed);
                    let res = if hook::enqueue(MainThreadCmd::Teleport(target)) {
                        Ok(())
                    } else {
                        trainer::direct_teleport(base, &self.rvas, target)
                    };
                    match res {
                        Ok(()) => {
                            if self.geofence_alert_mode {
                                sound::play(MenuSound::Error);
                                self.push_toast("Metro DOC", "BEEP BEEP", "Geo-fence boundary alert! (Warped +5m anyway.)", Duration::from_secs(4), false);
                            } else {
                                self.push_toast("", "", "Teleported +5.0m forward along facing heading.", Duration::from_secs(3), false);
                            }
                        }
                        Err(e) => self.push_toast("Menyoo Teleport", "Status", e, Duration::from_secs(3), false),
                    }
                } else {
                    self.push_toast("Menyoo Teleport", "Preview", "Waiting for live player ped pointer.", Duration::from_secs(3), false);
                }
            }
            Action::TeleportWaypoint => {
                let base = BRIDGE.title_image_base.load(Ordering::Relaxed);
                if base == 0 {
                    self.push_toast("Menyoo Teleport", "Preview Mode", "Launch game & drop a map waypoint to warp live.", Duration::from_secs(3), false);
                } else if let Some((wp, is_map)) = trainer::read_active_waypoint(base, &self.rvas) {
                    let fallback_z = self
                        .world
                        .player_xyz
                        .map_or(25.0, |p| (p[2] + 2.0).clamp(15.0, 60.0));
                    let safe_z = trainer::resolve_safe_waypoint_z(base, &self.rvas, wp, fallback_z);
                    let target = [wp[0], wp[1], safe_z];
                    self.custom_coords = target;
                    let res = if hook::enqueue(MainThreadCmd::TeleportSafe(wp)) {
                        Ok(())
                    } else {
                        trainer::direct_teleport(base, &self.rvas, target)
                    };
                    match res {
                        Ok(()) => {
                            sound::play(MenuSound::Select);
                            if self.geofence_alert_mode {
                                sound::play(MenuSound::Error);
                                self.push_toast("Metro DOC", "BEEP BEEP", "Geo-fence alert! (Warped to waypoint anyway.)", Duration::from_secs(4), false);
                            } else {
                                let src = if is_map { "Map Waypoint" } else { "GPS Objective" };
                                self.push_toast(
                                    "Menyoo Teleport",
                                    src,
                                    &format!("Warped safely to {:.0}, {:.0}, {:.0}!", target[0], target[1], target[2]),
                                    Duration::from_secs(4),
                                    true,
                                );
                            }
                        }
                        Err(e) => self.push_toast("Menyoo Teleport", "Waypoint", e, Duration::from_secs(3), false),
                    }
                } else {
                    sound::play(MenuSound::Error);
                    self.push_toast(
                        "Menyoo Waypoints",
                        "No Active Waypoint",
                        "Place a pin on Pause Map (Esc/Start), OR press Shift+F6 to open Waypoint Manager!",
                        Duration::from_secs(5),
                        false,
                    );
                }
            }
            Action::TeleportNearestVehicle => {
                if hook::enqueue(MainThreadCmd::TeleportIntoNearestVehicle) {
                    self.push_toast("Menyoo Teleport", "Nearest Vehicle", "Warped into closest vehicle's driver seat!", Duration::from_secs(3), true);
                } else {
                    self.push_toast("Menyoo Teleport", "Hook Off", "Enable Main-Thread Hook in RVA Inspector first.", Duration::from_secs(4), false);
                }
            }
            Action::TeleportPreset(idx) => {
                if let Some((name, c)) = METRO_LOCATIONS.get(idx) {
                    self.custom_coords = *c;
                    let base = BRIDGE.title_image_base.load(Ordering::Relaxed);
                    let res = if hook::enqueue(MainThreadCmd::Teleport(*c)) {
                        Ok(())
                    } else {
                        trainer::direct_teleport(base, &self.rvas, *c)
                    };
                    match res {
                        Ok(()) => self.push_toast("Menyoo Teleport", "LIVE Warp", &format!("Warped -> {name}"), Duration::from_secs(3), true),
                        Err(e) => self.push_toast("Menyoo Teleport", name, e, Duration::from_secs(3), false),
                    }
                }
            }
            Action::AdjustCoordX => self.custom_coords[0] += step_dir as f32 * 10.0,
            Action::AdjustCoordY => self.custom_coords[1] += step_dir as f32 * 10.0,
            Action::AdjustCoordZ => self.custom_coords[2] += step_dir as f32 * 5.0,
            Action::GrabLiveCoords => {
                if let Some(pos) = self.world.player_xyz {
                    self.custom_coords = pos;
                    self.push_toast(
                        "Menyoo Teleport",
                        "Live Coordinates",
                        &format!("Grabbed {:.1}, {:.1}, {:.1}", pos[0], pos[1], pos[2]),
                        Duration::from_secs(3),
                        false,
                    );
                } else {
                    sound::play(MenuSound::Error);
                    self.push_toast("Menyoo Teleport", "Live Coordinates", "No live player ped pointer yet.", Duration::from_secs(3), false);
                }
            }
            Action::ApplyCustomCoords => {
                let base = BRIDGE.title_image_base.load(Ordering::Relaxed);
                let res = if hook::enqueue(MainThreadCmd::Teleport(self.custom_coords)) {
                    Ok(())
                } else {
                    trainer::direct_teleport(base, &self.rvas, self.custom_coords)
                };
                match res {
                    Ok(()) => self.push_toast(
                        "Menyoo Teleport",
                        "LIVE Direct Teleport",
                        &format!(
                            "Warped to {:.1}, {:.1}, {:.1}",
                            self.custom_coords[0], self.custom_coords[1], self.custom_coords[2]
                        ),
                        Duration::from_secs(3),
                        true,
                    ),
                    Err(e) => self.push_toast("Menyoo Teleport", "Status", e, Duration::from_secs(3), false),
                }
            }
            Action::SaveFavouriteCoord => {
                let idx = self.favourite_coords.len() + 1;
                self.favourite_coords.push(SavedCoord {
                    name: format!("Saved Spot #{idx}"),
                    coords: self.custom_coords,
                });
                let _ = trainer::save_favourites(&self.stuff_dir, &self.favourite_coords);
                self.push_toast("Menyoo Teleport", "Favourites.ini", "Saved spot to menyooStuff/Favourites.ini.", Duration::from_secs(3), true);
            }
            Action::ApplyFavouriteCoord(idx) => {
                if let Some(fav) = self.favourite_coords.get(idx).cloned() {
                    self.custom_coords = fav.coords;
                    let base = BRIDGE.title_image_base.load(Ordering::Relaxed);
                    let res = if hook::enqueue(MainThreadCmd::Teleport(fav.coords)) {
                        Ok(())
                    } else {
                        trainer::direct_teleport(base, &self.rvas, fav.coords)
                    };
                    match res {
                        Ok(()) => self.push_toast("Menyoo Teleport", "LIVE Warp", &format!("Warped -> {}", fav.name), Duration::from_secs(3), true),
                        Err(e) => self.push_toast("Menyoo Teleport", &fav.name, e, Duration::from_secs(3), false),
                    }
                }
            }

            // --- Weapon (Schema v6.0 LIVE!) ---
            Action::GiveTacticalLoadout => {
                if self.live_weapons.is_empty() {
                    self.rescan_live_weapons(false, false);
                }
                let firearms = trainer::select_balanced_loadout(&self.live_weapons, 12);
                if !firearms.is_empty() && hook::enqueue_give_weapon_list(&firearms) {
                    self.push_toast(
                        "Armory",
                        "Balanced Loadout",
                        &format!(
                            "Granting {} balanced multi-class weapons + max ammo into Player's wheel!",
                            firearms.len()
                        ),
                        Duration::from_secs(4),
                        true,
                    );
                } else {
                    self.push_toast(
                        "Weapon Options",
                        "Status",
                        "Launch Story Mode & enable Main-Thread Hook first.",
                        Duration::from_secs(4),
                        false,
                    );
                }
            }
            Action::RemoveAllWeapons => {
                if hook::enqueue(MainThreadCmd::RemoveAllWeapons) {
                    self.push_toast("Armory", "Arsenal Cleared", "Removed all weapons via RemoveAllPedWeapons!", Duration::from_secs(3), true);
                } else {
                    self.push_toast("Weapon Options", "Hook Off", "Enable Main-Thread Hook in RVA Inspector first.", Duration::from_secs(4), false);
                }
            }
            Action::RefillAllAmmo => {
                if hook::enqueue(MainThreadCmd::RefillAllAmmo) {
                    self.push_toast("Armory", "Ammo Refilled", "Topped up active clip & carried reserve ammo!", Duration::from_secs(3), true);
                } else {
                    self.push_toast("Weapon Options", "Hook Off", "Enable Main-Thread Hook in RVA Inspector first.", Duration::from_secs(4), false);
                }
            }
            Action::CycleWeaponCategory => {
                self.wep_category_idx = ((self.wep_category_idx as i32 + step_dir)
                    .rem_euclid(WEAPON_CATEGORIES.len() as i32)) as usize;
                self.rebuild_wep_filter();
                self.clamp_selection(true);
            }
            Action::ClearWeaponSearch => {
                self.weapon_search.clear();
                self.rebuild_wep_filter();
                self.current_op = 0;
                self.clamp_selection(true);
            }
            Action::CycleFunGunMode => {
                self.fun_gun_mode = ((self.fun_gun_mode as i32 + step_dir)
                    .rem_euclid(FUN_GUN_MODES.len() as i32)) as usize;
                self.sync_hook_loops();
                self.push_toast(
                    "Fun Guns",
                    FUN_GUN_MODES[self.fun_gun_mode],
                    if self.fun_gun_mode == 0 {
                        "Fun Gun mode disabled."
                    } else {
                        "Close menu & left-click to fire Fun Gun!"
                    },
                    Duration::from_secs(3),
                    false,
                );
            }
            Action::GiveAllWeapons => {
                self.execute(Action::GiveTacticalLoadout, 0);
            }
            Action::ScanLiveWeapons => {
                self.rescan_live_weapons(false, false);
                self.current_op = 0;
                self.clamp_selection(true);
            }
            Action::GiveLiveWeapon(idx) => {
                if let Some(w) = self.live_weapons.get(idx).cloned() {
                    if hook::enqueue(MainThreadCmd::GiveWeapon {
                        hash32: w.hash32,
                        award_hash32: w.award_hash32,
                        ammo_award_hash32: w.ammo_award_hash32,
                        equip: true,
                    }) {
                        self.push_toast("Armory", "Equipped", &format!("Gave {} (0x{:08X})!", w.name, w.hash32), Duration::from_secs(3), true);
                    } else {
                        self.push_toast("Weapon Options", "Hook Off", "Enable Main-Thread Hook in RVA Inspector first.", Duration::from_secs(4), false);
                    }
                }
            }
            Action::ToggleInfAmmo => {
                self.wep_inf_ammo = !self.wep_inf_ammo;
                self.sync_hook_loops();
                let _ = hook::enqueue(MainThreadCmd::SetWeaponInfAmmo(self.wep_inf_ammo));
                self.push_toast(
                    "",
                    "",
                    if self.wep_inf_ammo {
                        "Infinite Ammo ON — Native SetPedInfiniteAmmo active!"
                    } else {
                        "Infinite Ammo OFF."
                    },
                    Duration::from_secs(3),
                    false,
                );
            }
            Action::ToggleNoReload => {
                self.wep_no_reload = !self.wep_no_reload;
                self.sync_hook_loops();
                let _ = hook::enqueue(MainThreadCmd::SetWeaponNoReload(self.wep_no_reload));
                self.push_toast(
                    "",
                    "",
                    if self.wep_no_reload {
                        "No Reload ON — Native SetPedInfiniteAmmoClip active!"
                    } else {
                        "No Reload OFF — Normal reloading restored."
                    },
                    Duration::from_secs(3),
                    false,
                );
            }
            Action::ToggleExplosiveBullets => {
                self.wep_explosive = !self.wep_explosive;
                self.sync_hook_loops();
                self.push_toast(
                    "",
                    "",
                    if self.wep_explosive {
                        "Explosive Ammo ON — Native PLAYER_RESET_FLAG_EXPLOSIVE_AMMO_ON!"
                    } else {
                        "Explosive Ammo OFF."
                    },
                    Duration::from_secs(3),
                    false,
                );
            }
            Action::ToggleFireAmmo => {
                self.wep_fire = !self.wep_fire;
                self.sync_hook_loops();
                self.push_toast(
                    "",
                    "",
                    if self.wep_fire {
                        "Fire Ammo ON — Native PLAYER_RESET_FLAG_FIRE_AMMO_ON!"
                    } else {
                        "Fire Ammo OFF."
                    },
                    Duration::from_secs(3),
                    false,
                );
            }
            Action::ToggleExplosiveMelee => {
                self.wep_explosive_melee = !self.wep_explosive_melee;
                self.sync_hook_loops();
                self.push_toast(
                    "",
                    "",
                    if self.wep_explosive_melee {
                        "Explosive Melee ON — Native PLAYER_RESET_FLAG_EXPLOSIVE_MELEE_ON!"
                    } else {
                        "Explosive Melee OFF."
                    },
                    Duration::from_secs(3),
                    false,
                );
            }
            Action::ToggleOneHitKill => {
                self.wep_one_hit = !self.wep_one_hit;
                self.sync_hook_loops();
                let target_mult = if self.wep_one_hit { 100.0 } else { self.wep_damage_mult };
                let _ = hook::enqueue(MainThreadCmd::SetDamageMult(target_mult));
                self.push_toast(
                    "",
                    "",
                    if self.wep_one_hit {
                        "One-Hit Kill ON — 100.0x player weapon damage multiplier engaged!"
                    } else {
                        "One-Hit Kill OFF — Restored normal damage multiplier."
                    },
                    Duration::from_secs(3),
                    false,
                );
            }
            Action::AdjustWeaponDamage => {
                self.wep_damage_mult = ((self.wep_damage_mult + step_dir as f32 * 0.5) * 2.0).round() / 2.0;
                self.wep_damage_mult = self.wep_damage_mult.clamp(1.0, 10.0);
                self.sync_hook_loops();
                let target_mult = if self.wep_one_hit { 100.0 } else { self.wep_damage_mult };
                let _ = hook::enqueue(MainThreadCmd::SetDamageMult(target_mult));
            }
            Action::ToggleRapidFire => {
                self.rapid_fire = !self.rapid_fire;
                self.sync_bridge();
                self.push_toast(
                    "Menyoo Weapons",
                    "LIVE Rapid-Fire",
                    if self.rapid_fire { "Trigger Rapid-Fire ON" } else { "Trigger Rapid-Fire OFF" },
                    Duration::from_secs(3),
                    false,
                );
            }
            Action::AdjustRapidFireHz => {
                let next = (self.rapid_fire_hz as i32 + step_dir).clamp(4, 25) as u32;
                self.rapid_fire_hz = next;
                self.sync_bridge();
            }

            // --- LIVE Weather & Lighting (`ambient.rs`) ---
            Action::ApplyLightingPreset(idx) => {
                if let Some(p) = LIGHTING_PRESETS.get(idx) {
                    self.ambient_level = p.level;
                    self.ambient_tint = [
                        (p.tint[0] * 255.0).round() as u8,
                        (p.tint[1] * 255.0).round() as u8,
                        (p.tint[2] * 255.0).round() as u8,
                    ];
                    self.ssao_strength = p.ssao_strength;
                    self.ssao_radius = p.ssao_radius;
                    self.ambient_hemi = p.hemi;
                    self.emp_blackout = false;
                    self.active_lighting_preset = Some(idx);
                    BRIDGE.ambient_override.store(true, Ordering::Release);
                    self.sync_bridge();
                    self.push_toast("Menyoo Lighting", "LIVE Applied", p.name, Duration::from_secs(3), false);
                }
            }
            Action::AdjustAmbientLevel => {
                self.ambient_level = ((self.ambient_level + step_dir as f32 * 0.02) * 50.0).round() / 50.0;
                self.ambient_level = self.ambient_level.clamp(0.0, 1.50);
                self.active_lighting_preset = None;
                BRIDGE.ambient_override.store(true, Ordering::Release);
                self.sync_bridge();
            }
            Action::AdjustAmbientR => {
                self.ambient_tint[0] = (self.ambient_tint[0] as i32 + step_dir * 5).clamp(0, 255) as u8;
                self.active_lighting_preset = None;
                BRIDGE.ambient_override.store(true, Ordering::Release);
                self.sync_bridge();
            }
            Action::AdjustAmbientG => {
                self.ambient_tint[1] = (self.ambient_tint[1] as i32 + step_dir * 5).clamp(0, 255) as u8;
                self.active_lighting_preset = None;
                BRIDGE.ambient_override.store(true, Ordering::Release);
                self.sync_bridge();
            }
            Action::AdjustAmbientB => {
                self.ambient_tint[2] = (self.ambient_tint[2] as i32 + step_dir * 5).clamp(0, 255) as u8;
                self.active_lighting_preset = None;
                BRIDGE.ambient_override.store(true, Ordering::Release);
                self.sync_bridge();
            }
            Action::ApplyAmbientTintPreset(idx) => {
                if let Some((name, rgb)) = PRESET_COLOURS.get(idx) {
                    self.ambient_tint = *rgb;
                    self.active_lighting_preset = None;
                    BRIDGE.ambient_override.store(true, Ordering::Release);
                    self.sync_bridge();
                    self.push_toast("Menyoo Lighting", "Sky Tint", name, Duration::from_secs(2), false);
                }
            }
            Action::AdjustSsaoStrength => {
                self.ssao_strength = ((self.ssao_strength + step_dir as f32 * 0.05) * 20.0).round() / 20.0;
                self.ssao_strength = self.ssao_strength.clamp(0.0, 2.50);
                BRIDGE.ambient_override.store(true, Ordering::Release);
                self.sync_bridge();
            }
            Action::AdjustSsaoRadius => {
                self.ssao_radius = ((self.ssao_radius + step_dir as f32 * 0.05) * 20.0).round() / 20.0;
                self.ssao_radius = self.ssao_radius.clamp(0.10, 3.00);
                BRIDGE.ambient_override.store(true, Ordering::Release);
                self.sync_bridge();
            }
            Action::ToggleAmbientHemi => {
                self.ambient_hemi = !self.ambient_hemi;
                BRIDGE.ambient_override.store(true, Ordering::Release);
                self.sync_bridge();
            }
            Action::ToggleEmpBlackout => {
                self.emp_blackout = !self.emp_blackout;
                BRIDGE.ambient_override.store(true, Ordering::Release);
                self.sync_bridge();
                self.push_toast(
                    "Menyoo World",
                    "EMP Blackout",
                    if self.emp_blackout { "Indirect GI Blackout ON" } else { "Indirect GI Restored" },
                    Duration::from_secs(3),
                    false,
                );
            }
            Action::ResetLighting => {
                self.execute(Action::ApplyLightingPreset(0), 0);
            }
            Action::ScanLiveWeathers => {
                self.rescan_live_weathers(false);
            }
            Action::ApplyLiveWeather(idx) => {
                if let Some(w) = self.live_weathers.get(idx).cloned() {
                    self.engine_weather_id = w.id;
                    if hook::enqueue(MainThreadCmd::ForceWeather {
                        prev: w.id,
                        next: w.id,
                        interp: 0.0,
                        lock: self.engine_weather_locked,
                    }) {
                        self.push_toast("Menyoo Weather", "LIVE Weather", &format!("Set weather: {}", w.name), Duration::from_secs(3), true);
                    } else {
                        let base = BRIDGE.title_image_base.load(Ordering::Relaxed);
                        let _ = trainer::direct_set_weather(base, &self.rvas, w.id, self.engine_weather_locked);
                    }
                }
            }
            Action::AdjustEngineWeatherId => {
                let count = (self.live_weathers.len() as i32).max(16);
                self.engine_weather_id = (self.engine_weather_id + step_dir).rem_euclid(count);
            }
            Action::ToggleEngineWeatherLock => {
                self.engine_weather_locked = !self.engine_weather_locked;
                let _ = hook::enqueue(MainThreadCmd::ForceWeather {
                    prev: self.engine_weather_id,
                    next: self.engine_weather_id,
                    interp: 0.0,
                    lock: self.engine_weather_locked,
                });
                self.push_toast(
                    "Weather & Sky",
                    if self.engine_weather_locked { "Lock ON" } else { "Lock OFF" },
                    if self.engine_weather_locked {
                        "Froze g_Weather transitions at current weather!"
                    } else {
                        "Unlocked dynamic weather transitions."
                    },
                    Duration::from_secs(3),
                    false,
                );
            }
            Action::ApplyEngineWeatherNow => {
                if hook::enqueue(MainThreadCmd::ForceWeather {
                    prev: self.engine_weather_id,
                    next: self.engine_weather_id,
                    interp: 0.0,
                    lock: self.engine_weather_locked,
                }) {
                    self.push_toast(
                        "Menyoo Weather",
                        "LIVE ForceWeather",
                        &format!("Queued weather #{} (lock={}) on main thread.", self.engine_weather_id, self.engine_weather_locked),
                        Duration::from_secs(3),
                        true,
                    );
                } else {
                    let base = BRIDGE.title_image_base.load(Ordering::Relaxed);
                    match trainer::direct_set_weather(base, &self.rvas, self.engine_weather_id, self.engine_weather_locked) {
                        Ok(()) => self.push_toast(
                            "Menyoo Weather",
                            "LIVE Direct Weather",
                            &format!("Applied weather #{} (lock={})", self.engine_weather_id, self.engine_weather_locked),
                            Duration::from_secs(3),
                            true,
                        ),
                        Err(e) => self.push_toast("Menyoo Weather", "Status", e, Duration::from_secs(3), false),
                    }
                }
            }
            Action::CycleEngineWeatherLive => {
                if hook::enqueue(MainThreadCmd::CycleWeather) {
                    self.push_toast("Menyoo Weather", "LIVE Cheat #6", "Cycled engine weather on main thread!", Duration::from_secs(3), true);
                } else {
                    self.push_toast("Menyoo Weather", "Hook Off", "Enable Main-Thread Hook in RVA Inspector first.", Duration::from_secs(4), false);
                }
            }

            // --- LIVE World Clock (`CClock`) & LIVE QPC Game Speed / Bullet Time ---
            Action::AdjustTimeHour => {
                self.time_sync_system = false;
                self.time_hour = (self.time_hour + step_dir).rem_euclid(24);
                self.push_live_clock_time(self.time_hour, self.time_minute, 0);
            }
            Action::AdjustTimeMinute => {
                self.time_sync_system = false;
                self.time_minute = (self.time_minute + step_dir * 5).rem_euclid(60);
                self.push_live_clock_time(self.time_hour, self.time_minute, 0);
            }
            Action::ApplyTimePreset(h, m) => {
                self.time_sync_system = false;
                self.time_hour = h.rem_euclid(24);
                self.time_minute = m.rem_euclid(60);
                self.push_live_clock_time(self.time_hour, self.time_minute, 0);
                self.push_toast("", "", &format!("World clock set to {:02}:{:02}.", self.time_hour, self.time_minute), Duration::from_secs(3), false);
            }
            Action::CycleDayCycleSpeed => {
                const MS_PER_MIN: &[u32] = &[5000, 15000, 60000, 1000, 150];
                self.clock_speed_idx = ((self.clock_speed_idx as i32 + step_dir)
                    .rem_euclid(MS_PER_MIN.len() as i32)) as usize;
                let ms = MS_PER_MIN[self.clock_speed_idx];
                let _ = hook::enqueue(MainThreadCmd::SetClockMsPerMinute(ms));
            }
            Action::TogglePauseClock => {
                self.time_paused = !self.time_paused;
                if !hook::enqueue(MainThreadCmd::SetClockPaused(self.time_paused)) {
                    let base = BRIDGE.title_image_base.load(Ordering::Relaxed);
                    let _ = trainer::direct_set_clock_paused(base, &self.rvas, self.time_paused);
                }
                self.push_toast(
                    "",
                    "",
                    if self.time_paused { "World clock paused." } else { "World clock resumed." },
                    Duration::from_secs(3),
                    false,
                );
            }
            Action::ToggleSyncClock => {
                self.time_sync_system = !self.time_sync_system;
                if self.time_sync_system {
                    let (h, m, s) = local_hms();
                    self.time_hour = h;
                    self.time_minute = m;
                    self.last_clock_sync = Instant::now();
                    self.push_live_clock_time(h, m, s);
                    self.push_toast("", "", &format!("Synced Metro sky to local time ({h:02}:{m:02})."), Duration::from_secs(3), false);
                }
            }
            Action::AdjustGameSpeed => {
                self.timescale = ((self.timescale + step_dir as f32 * 0.05) * 20.0).round() / 20.0;
                self.timescale = self.timescale.clamp(0.15, 3.00);
                self.sync_bridge();
            }
            Action::ToggleBulletTimeOnAim => {
                self.bullet_time_on_aim = !self.bullet_time_on_aim;
                self.sync_bridge();
                self.push_toast(
                    "Menyoo Time",
                    "LIVE Bullet Time",
                    if self.bullet_time_on_aim {
                        "Bullet Time on Aim (LT / RMB) ON"
                    } else {
                        "Bullet Time on Aim OFF"
                    },
                    Duration::from_secs(3),
                    false,
                );
            }
            Action::AdjustBulletTimeScale => {
                self.bullet_time_scale =
                    ((self.bullet_time_scale + step_dir as f32 * 0.05) * 20.0).round() / 20.0;
                self.bullet_time_scale = self.bullet_time_scale.clamp(0.15, 0.75);
                self.sync_bridge();
            }
            Action::ResetGameSpeed => {
                self.timescale = 1.0;
                self.bullet_time_on_aim = false;
                self.sync_bridge();
                self.push_toast("Menyoo Time", "LIVE Game Speed", "Restored 1.00x real-time speed.", Duration::from_secs(3), false);
            }

            // --- Object Spooner (Schema v5 LIVE!) ---
            Action::ToggleSpoonerMode => {
                self.spooner_mode = !self.spooner_mode;
                self.sync_hook_loops();
                self.sync_bridge();
                self.push_toast(
                    "Object Spooner",
                    if self.spooner_mode { "LIVE ON" } else { "OFF" },
                    if self.spooner_mode {
                        "Spooner HUD active! Close menu: IJKL Move, UO Height, NM Yaw, DEL Delete."
                    } else {
                        "Spooner HUD & hotkeys disabled."
                    },
                    Duration::from_secs(5),
                    self.spooner_mode,
                );
            }
            Action::ScanLiveProps => {
                self.rescan_live_props(false);
                self.current_op = 0;
                self.clamp_selection(true);
            }
            Action::ClearPropSearch => {
                self.prop_search.clear();
                self.current_op = 0;
                self.clamp_selection(true);
            }
            Action::SpoonerTrackLastVehicle => {
                if hook::enqueue(MainThreadCmd::SpoonerTrackLastVehicle) {
                    self.push_toast("Object Spooner", "Vehicle Added", "Added current/last vehicle to Spooner!", Duration::from_secs(3), true);
                }
            }
            Action::SpoonerRotatePitch => {
                let _ = hook::enqueue(MainThreadCmd::SpoonerRotate3D {
                    dpitch_deg: step_dir as f32 * 15.0,
                    droll_deg: 0.0,
                    dyaw_deg: 0.0,
                });
            }
            Action::SpoonerRotateRoll => {
                let _ = hook::enqueue(MainThreadCmd::SpoonerRotate3D {
                    dpitch_deg: 0.0,
                    droll_deg: step_dir as f32 * 15.0,
                    dyaw_deg: 0.0,
                });
            }
            Action::SpoonerCloneSelected => {
                if hook::enqueue(MainThreadCmd::SpoonerCloneSelected) {
                    self.push_toast("Object Spooner", "Cloned", "Duplicated selected entity!", Duration::from_secs(3), true);
                }
            }
            Action::SpoonerToggleAttach => {
                let _ = hook::enqueue(MainThreadCmd::SpoonerToggleAttachPlayer);
                self.sync_hook_loops();
            }
            Action::LoadSpoonerScene(idx) => {
                if let Some(name) = self.spooner_scenes.get(idx).cloned()
                    && let Some(scene) = trainer::load_spooner_scene(&self.stuff_dir, &name)
                {
                    let n = scene.entities.len();
                    for ent in scene.entities {
                        match ent.kind {
                            1 => {
                                let _ = hook::enqueue(MainThreadCmd::SpawnVehicleHash64 {
                                    hash64: ent.hash64,
                                    keep_prev: true,
                                    warp_inside: false,
                                });
                            }
                            2 => {
                                let _ = hook::enqueue(MainThreadCmd::SpawnPed {
                                    hash64: ent.hash64,
                                    bodyguard: ent.invincible,
                                    add_to_spooner: true,
                                });
                            }
                            _ => {
                                let _ = hook::enqueue(MainThreadCmd::SpoonerSpawnPlacedProp {
                                    hash64: ent.hash64,
                                    pos: ent.pos,
                                    right: ent.right,
                                    forward: ent.forward,
                                    up: ent.up,
                                    frozen: ent.frozen,
                                    invincible: ent.invincible,
                                    attach_target: ent.attach_target,
                                    attach_bone: ent.attach_bone,
                                    attach_offset: ent.attach_offset,
                                    attach_rot: ent.attach_rot,
                                    alpha: ent.alpha,
                                    scale: ent.scale,
                                    collision: ent.collision,
                                });
                            }
                        }
                    }
                    self.push_toast("Object Spooner", "Scene Loaded", &format!("Spawning {n} entities from \"{}\"", scene.name), Duration::from_secs(4), true);
                }
            }
            Action::ToggleMoonGravity => {
                self.moon_gravity = !self.moon_gravity;
                self.world_gravity = if self.moon_gravity { 0.25 } else { 1.0 };
                let base = BRIDGE.title_image_base.load(Ordering::Relaxed);
                if !hook::enqueue(MainThreadCmd::SetWorldGravity(self.world_gravity)) {
                    let _ = trainer::direct_set_world_gravity(base, &self.rvas, self.world_gravity);
                }
                self.push_toast(
                    "World Physics",
                    if self.moon_gravity { "Moon Gravity ON" } else { "Earth Gravity" },
                    &format!("Gravity scale = {:.2}x", self.world_gravity),
                    Duration::from_secs(3),
                    true,
                );
            }
            Action::AdjustWorldGravity => {
                self.world_gravity = ((self.world_gravity + step_dir as f32 * 0.10) * 10.0).round() / 10.0;
                self.world_gravity = self.world_gravity.clamp(0.05, 2.50);
                self.moon_gravity = self.world_gravity < 0.5;
                let base = BRIDGE.title_image_base.load(Ordering::Relaxed);
                if !hook::enqueue(MainThreadCmd::SetWorldGravity(self.world_gravity)) {
                    let _ = trainer::direct_set_world_gravity(base, &self.rvas, self.world_gravity);
                }
            }
            Action::ResetWorldGravity => {
                self.moon_gravity = false;
                self.world_gravity = 1.0;
                let base = BRIDGE.title_image_base.load(Ordering::Relaxed);
                if !hook::enqueue(MainThreadCmd::SetWorldGravity(1.0)) {
                    let _ = trainer::direct_set_world_gravity(base, &self.rvas, 1.0);
                }
                self.push_toast("World Physics", "Gravity Reset", "Restored 1.00x Earth gravity (9.8 m/s^2).", Duration::from_secs(3), false);
            }
            Action::ClearNearbyVehicles => {
                if hook::enqueue(MainThreadCmd::ClearArea { vehicles: true, peds: false, props: false, radius: 80.0 }) {
                    self.push_toast("Clear Area", "Vehicles Cleared", "Cleared nearby NPC vehicles within 80m!", Duration::from_secs(3), true);
                }
            }
            Action::ClearNearbyPeds => {
                if hook::enqueue(MainThreadCmd::ClearArea { vehicles: false, peds: true, props: false, radius: 80.0 }) {
                    self.push_toast("Clear Area", "Peds Cleared", "Cleared nearby NPC peds within 80m!", Duration::from_secs(3), true);
                }
            }
            Action::ClearNearbyProps => {
                if hook::enqueue(MainThreadCmd::ClearArea { vehicles: false, peds: false, props: true, radius: 50.0 }) {
                    self.push_toast("Clear Area", "Props Cleared", "Cleared nearby dynamic props within 50m!", Duration::from_secs(3), true);
                }
            }
            Action::ClearAreaAll => {
                if hook::enqueue(MainThreadCmd::ClearArea { vehicles: true, peds: true, props: true, radius: 80.0 }) {
                    self.push_toast("Clear Area", "Area Cleared", "Cleared nearby NPC vehicles, peds & props!", Duration::from_secs(3), true);
                }
            }
            Action::ExplodeNearbyVehicles => {
                if hook::enqueue(MainThreadCmd::ExplodeNearbyVehicles { radius: 65.0 }) {
                    self.push_toast("World Chaos", "BOOM!", "Exploded nearby NPC vehicles within 65m!", Duration::from_secs(3), true);
                }
            }
            Action::LaunchNearbyPeds => {
                if hook::enqueue(MainThreadCmd::LaunchNearbyPeds { radius: 45.0 }) {
                    self.push_toast("World Chaos", "Launch!", "Launched nearby Sandbox NPCs skyward!", Duration::from_secs(3), true);
                }
            }
            Action::SpoonerSpawn(idx) => {
                if let Some(p) = self.live_props.get(idx).cloned() {
                    self.execute(Action::SpoonerSpawnLiveProp(idx), 0);
                    let _ = p;
                } else {
                    self.rescan_live_props(false);
                }
            }
            Action::SpoonerSpawnLiveProp(idx) => {
                if let Some(p) = self.live_props.get(idx).cloned() {
                    if hook::enqueue(MainThreadCmd::SpoonerSpawnProp {
                        hash64: p.hash64,
                        dynamic: self.spooner_dynamic,
                        invincible: self.spooner_invincible,
                    }) {
                        self.push_toast(
                            "Object Spooner",
                            "Streaming Prop",
                            &format!("Placing {} (0x{:016X}) 3.8m ahead!", p.name, p.hash64),
                            Duration::from_secs(3),
                            true,
                        );
                    } else {
                        self.push_toast("Object Spooner", "Hook Off", "Enable Main-Thread Hook in RVA Inspector first.", Duration::from_secs(4), false);
                    }
                }
            }
            Action::SpoonerGrabNearest => {
                if hook::enqueue(MainThreadCmd::SpoonerGrabNearest) {
                    self.push_toast("Object Spooner", "Grab Prop", "Selected nearest live CObject* from g_ObjectPool.", Duration::from_secs(3), false);
                } else {
                    self.push_toast("Object Spooner", "Hook Off", "Enable Main-Thread Hook in RVA Inspector first.", Duration::from_secs(4), false);
                }
            }
            Action::SpoonerGrabAimed => {
                if hook::enqueue(MainThreadCmd::SpoonerGrabAimed) {
                    self.push_toast("Object Spooner", "Crosshair Picker", "Picked aimed entity along 3D camera ray!", Duration::from_secs(3), true);
                } else {
                    self.push_toast("Object Spooner", "Hook Off", "Enable Main-Thread Hook in RVA Inspector first.", Duration::from_secs(4), false);
                }
            }
            Action::SpoonerSelectProp => {
                let _ = hook::enqueue(MainThreadCmd::SpoonerSelectDelta(step_dir));
            }
            Action::SpoonerNudgeX => {
                let _ = hook::enqueue(MainThreadCmd::SpoonerNudge { dx: step_dir as f32 * 0.5, dy: 0.0, dz: 0.0, dyaw_deg: 0.0 });
            }
            Action::SpoonerNudgeY => {
                let _ = hook::enqueue(MainThreadCmd::SpoonerNudge { dx: 0.0, dy: step_dir as f32 * 0.5, dz: 0.0, dyaw_deg: 0.0 });
            }
            Action::SpoonerNudgeZ => {
                let _ = hook::enqueue(MainThreadCmd::SpoonerNudge { dx: 0.0, dy: 0.0, dz: step_dir as f32 * 0.5, dyaw_deg: 0.0 });
            }
            Action::SpoonerRotateYaw => {
                let _ = hook::enqueue(MainThreadCmd::SpoonerNudge { dx: 0.0, dy: 0.0, dz: 0.0, dyaw_deg: step_dir as f32 * 15.0 });
            }
            Action::SpoonerToggleFreeze => {
                let _ = hook::enqueue(MainThreadCmd::SpoonerToggleFreeze);
            }
            Action::SpoonerToggleGod => {
                let _ = hook::enqueue(MainThreadCmd::SpoonerToggleGod);
            }
            Action::SpoonerDeleteSelected => {
                if hook::enqueue(MainThreadCmd::SpoonerDeleteSelected) {
                    self.push_toast("Object Spooner", "Deleted", "Removed selected prop via DestroyEntity.", Duration::from_secs(3), false);
                }
            }
            Action::SpoonerClearAll => {
                if hook::enqueue(MainThreadCmd::SpoonerClearAll) {
                    self.push_toast("Object Spooner", "Cleared", "Deleted all spawned Spooner props.", Duration::from_secs(3), true);
                }
            }
            Action::ToggleSpoonerDynamic => self.spooner_dynamic = !self.spooner_dynamic,
            Action::ToggleSpoonerInvincible => self.spooner_invincible = !self.spooner_invincible,
            Action::ToggleSpoonerBox => self.spooner_box = !self.spooner_box,
            Action::TriggerExplosionAhead => {
                let (tag, name) = EXPLOSION_TAGS[self.explosion_tag_idx % EXPLOSION_TAGS.len()];
                if hook::enqueue(MainThreadCmd::SpawnExplosionAhead { tag }) {
                    self.push_toast("Menyoo World", "BOOM!", &format!("Detonated {name} 16m ahead via AddExplosion!"), Duration::from_secs(3), true);
                } else {
                    self.push_toast("Menyoo World", "Hook Off", "Enable Main-Thread Hook in RVA Inspector first.", Duration::from_secs(4), false);
                }
            }

            // --- LIVE Vision Hax / HUD / Engine ---
            Action::SelectVisionPreset(idx) => {
                self.cfg.vision_preset = idx.min(VISION_PRESETS.len() - 1);
                self.sync_bridge();
                let name = VISION_PRESETS[self.cfg.vision_preset].0;
                self.push_toast("Vision Hax", "LIVE Filter", name, Duration::from_secs(3), false);
            }
            Action::AdjustVisionStrength => {
                self.cfg.vision_strength = ((self.cfg.vision_strength + step_dir as f32 * 0.05) * 20.0).round() / 20.0;
                self.cfg.vision_strength = self.cfg.vision_strength.clamp(0.10, 1.00);
                self.sync_bridge();
            }
            Action::AdjustVisionExposure => {
                self.cfg.vision_exposure = ((self.cfg.vision_exposure + step_dir as f32 * 0.05) * 20.0).round() / 20.0;
                self.cfg.vision_exposure = self.cfg.vision_exposure.clamp(-1.00, 1.50);
                self.sync_bridge();
            }
            Action::AdjustVisionContrast => {
                self.cfg.vision_contrast = ((self.cfg.vision_contrast + step_dir as f32 * 0.05) * 20.0).round() / 20.0;
                self.cfg.vision_contrast = self.cfg.vision_contrast.clamp(0.50, 2.00);
                self.sync_bridge();
            }
            Action::AdjustVisionSaturation => {
                self.cfg.vision_saturation = ((self.cfg.vision_saturation + step_dir as f32 * 0.05) * 20.0).round() / 20.0;
                self.cfg.vision_saturation = self.cfg.vision_saturation.clamp(0.00, 2.00);
                self.sync_bridge();
            }
            Action::ResetVisionGrading => {
                self.cfg.vision_preset = 0;
                self.cfg.vision_strength = 0.75;
                self.cfg.vision_exposure = 0.0;
                self.cfg.vision_contrast = 1.0;
                self.cfg.vision_saturation = 1.0;
                self.sync_bridge();
                self.push_toast("Vision Hax", "Post-FX Reset", "Restored stock 0.00 ms bypass.", Duration::from_secs(3), false);
            }
            Action::ToggleDisplayFps => {
                self.cfg.display_fps = !self.cfg.display_fps;
                self.sync_bridge();
            }
            Action::ToggleDisplayTelemetry => {
                self.cfg.display_telemetry = !self.cfg.display_telemetry;
                self.sync_bridge();
            }
            Action::CyclePerfmonWindow => {
                self.perfmon_mode = ((self.perfmon_mode as i32 + step_dir).rem_euclid(3)) as u32;
                self.sync_bridge();
            }
            Action::ToggleDisplayClock => {
                self.cfg.display_clock = !self.cfg.display_clock;
                self.sync_bridge();
            }
            Action::ToggleAnalogueClock => {
                self.cfg.display_analogue_clock = !self.cfg.display_analogue_clock;
                self.sync_bridge();
            }
            Action::ToggleDisplaySpeedo => {
                self.cfg.display_speedo = !self.cfg.display_speedo;
                self.sync_bridge();
            }
            Action::ToggleSpeedoKph => {
                self.cfg.speedo_kph = !self.cfg.speedo_kph;
            }
            Action::ToggleCompass => {
                self.cfg.display_compass = !self.cfg.display_compass;
                self.sync_bridge();
            }
            Action::ToggleDisplayXyzh => {
                self.cfg.display_xyzh = !self.cfg.display_xyzh;
                self.sync_bridge();
            }
            Action::ToggleClock24h => self.cfg.clock_24h = !self.cfg.clock_24h,
            Action::ToggleCinematicBars => {
                self.cfg.cinematic_bars = !self.cfg.cinematic_bars;
                self.sync_bridge();
            }
            Action::CycleCrosshair => {
                self.cfg.crosshair_style = ((self.cfg.crosshair_style as i32 + step_dir)
                    .rem_euclid(CROSSHAIR_STYLES.len() as i32))
                    as usize;
                self.sync_bridge();
            }
            Action::ToggleShowNotifications => {
                self.cfg.show_notifications = !self.cfg.show_notifications;
                if !self.cfg.show_notifications {
                    self.toasts.clear();
                }
                self.sync_bridge();
            }
            Action::ToggleShowInstructional => self.cfg.show_instructional = !self.cfg.show_instructional,
            Action::ToggleShowDescriptionBar => self.cfg.show_description_bar = !self.cfg.show_description_bar,

            // --- Funny DirectX 12 / Metro Quirks ---
            Action::QuirkTrailer1Mode => {
                self.cfg.cinematic_bars = true;
                self.cfg.vision_preset = 4; // Metro Golden Hour
                self.cfg.vision_strength = 0.85;
                self.timescale = 0.65;
                self.execute(Action::ApplyLightingPreset(1), 0); // Vice Sunset Gold
                self.sync_bridge();
                self.push_toast(
                    "Golden Hour Mode",
                    "Metro",
                    "Cue Tom Petty — Love Is A Long Road... (0.65x + Golden Hour + 2.39:1)",
                    Duration::from_secs(6),
                    true,
                );
            }
            Action::QuirkVice1986Mode => {
                self.cfg.vision_preset = 3; // Vice 80s Neon
                self.cfg.vision_strength = 0.88;
                if let Some(theme) = THEMES.get(2) {
                    self.cfg.apply_theme(theme); // Metro City Sunset
                }
                self.execute(Action::ApplyLightingPreset(6), 0); // Vice Synthwave Magenta
                self.sync_bridge();
                self.push_toast(
                    "Metro City 1986",
                    "Flash FM",
                    "Welcome back to 1986. Pastel suit sold separately.",
                    Duration::from_secs(6),
                    true,
                );
            }
            Action::QuirkToggleGeoFence => {
                self.geofence_alert_mode = !self.geofence_alert_mode;
                self.sync_bridge();
                if self.geofence_alert_mode {
                    sound::play(MenuSound::Error);
                    self.push_toast(
                        "Metro DOC",
                        "GEO-FENCE ALERT",
                        "Partner Mode ON — Probation officer notified of your next teleport.",
                        Duration::from_secs(5),
                        false,
                    );
                } else {
                    self.push_toast(
                        "Metro DOC",
                        "BYPASSED",
                        "Geo-fence boundary alert disabled. Enjoy Oceanfront Beach.",
                        Duration::from_secs(4),
                        false,
                    );
                }
            }
            Action::QuirkToggleDelayBadge => {
                self.cfg.uptime_badge = !self.cfg.uptime_badge;
                self.sync_bridge();
            }
            Action::QuirkPanicButton => {
                self.player_wanted_level = 0;
                self.timescale = 1.0;
                self.bullet_time_on_aim = false;
                self.emp_blackout = false;
                let _ = hook::enqueue(MainThreadCmd::SetWantedLevel(0));
                let _ = hook::enqueue(MainThreadCmd::ReplenishAndRepair);
                self.sync_bridge();
                self.push_toast(
                    "Panic Button",
                    "Clean Record",
                    "Zero stars, full health, 1.00x speed. Totally innocent Metro citizens.",
                    Duration::from_secs(5),
                    true,
                );
            }
            Action::QuirkToggleGatorVision => {
                if self.cfg.vision_preset == 2 {
                    self.cfg.vision_preset = 0;
                    self.push_toast("Gator Vision", "OFF", "Swamp thermal optics disengaged.", Duration::from_secs(3), false);
                } else {
                    self.cfg.vision_preset = 2;
                    self.cfg.vision_strength = 0.90;
                    self.push_toast("Gator Vision", "FLIR ON", "Scanning Wetlands for 12-foot swamp puppies...", Duration::from_secs(4), true);
                }
                self.sync_bridge();
            }
            Action::QuirkMetroManHeadline => {
                const HEADLINES: &[&str] = &[
                    "BREAKING NEWS: Metro resident caught spawning 8 cars inside a motel room.",
                    "METRO PD: Suspect escaped chase at 0.35x speed while holding Right-Click.",
                    "METRO DOT: Local stunt driver cleared the entire harbor bridge in zero gravity.",
                    "STORE ALERT: Offline sandbox mode active — pure local freeroam only.",
                    "BREAKING: Pure-Rust DirectX 12 overlay running smooth at 120 Hz input polling.",
                    "METEOROLOGY: Sunny in Metro City, Category 5 hurricane expected in 4 seconds.",
                    "METRO TECH: Custom Vehicle Spooner blueprint hot-reloaded in under 1 millisecond.",
                    "APEX CUSTOMS: Mechanic refuses to ask 'what's wrong with her now?'",
                    "TECH NEWS: Zero-copy DirectX 12 compositing keeps frame pacing locked.",
                    "BREAKING NEWS: Local pedestrian confused why sky suddenly turned neon magenta.",
                ];
                let msg = HEADLINES[self.metro_headline_idx % HEADLINES.len()];
                self.metro_headline_idx = self.metro_headline_idx.wrapping_add(1);
                self.push_toast("Breaking News", "METRO", msg, Duration::from_secs(6), true);
            }
            Action::QuirkF8MuscleMemory => {
                sound::play(MenuSound::Error);
                self.push_toast(
                    "Muscle Memory",
                    "F7 vs F8",
                    "10 years of pressing F8 dies hard. F7 = Menyoo here, F8 = Host shader capture!",
                    Duration::from_secs(6),
                    false,
                );
            }
            Action::TriggerShaderCapture => {
                BRIDGE.capture_requested.store(true, Ordering::Release);
                self.push_toast("Host Capture", "Frame Dump", "Queued next frame + render target capture.", Duration::from_secs(4), true);
            }
            Action::SaveOverlayScreenshot => {
                let ts = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| d.as_secs());
                let name = format!("shot_{ts}.png");
                let path = self.stuff_dir.join("Screenshots").join(&name);
                crate::gpu::request_composited_png(path);
                self.push_toast(
                    "Screenshot",
                    "Saved PNG",
                    &format!("Captured menyooStuff/Screenshots/{name}"),
                    Duration::from_secs(4),
                    true,
                );
            }
            Action::CycleFpsCap => {
                self.cfg.fps_cap_idx = ((self.cfg.fps_cap_idx as i32 + step_dir)
                    .rem_euclid(FPS_CAPS.len() as i32)) as usize;
                self.sync_bridge();
            }
            Action::HotReloadAll => self.hot_reload_all(),
            Action::ToggleMainHook => {
                if hook::is_installed() {
                    let _ = hook::uninstall();
                    self.push_toast("Main-Thread Hook", "Uninstalled", "Restored exact original CALL rel32 bytes.", Duration::from_secs(3), false);
                } else {
                    let base = BRIDGE.title_image_base.load(Ordering::Relaxed);
                    match hook::install(base, &self.rvas) {
                        Ok(()) => self.push_toast("Main-Thread Hook", "LIVE Active", "Installed 5-byte CALL rel32 dispatcher!", Duration::from_secs(4), true),
                        Err(e) => {
                            sound::play(MenuSound::Error);
                            self.push_toast("Main-Thread Hook", "Status", e, Duration::from_secs(4), false);
                        }
                    }
                }
            }
            Action::UnlockBuiltinCheats => {
                let base = BRIDGE.title_image_base.load(Ordering::Relaxed);
                match trainer::detach_last_spawned_vehicle(base, &self.rvas) {
                    Ok(()) => self.push_toast("", "", "Detached previous spawned vehicle handle (next spawn won't despawn it).", Duration::from_secs(4), true),
                    Err(e) => self.push_toast("Menyoo", "Status", e, Duration::from_secs(3), false),
                }
            }
            Action::ScanCycleType => {
                self.scanner.scan_type = match self.scanner.scan_type {
                    ScanType::Float32 => ScanType::Int32,
                    ScanType::Int32 => ScanType::Float32,
                };
            }
            Action::ScanAdjustTarget => match self.scanner.scan_type {
                ScanType::Float32 => {
                    self.scanner.target_float = (self.scanner.target_float + step_dir as f32 * 5.0).clamp(-100_000.0, 100_000.0);
                }
                ScanType::Int32 => {
                    self.scanner.target_int = self.scanner.target_int.saturating_add(step_dir);
                }
            },
            Action::ScanFirst => {
                let base = BRIDGE.title_image_base.load(Ordering::Relaxed);
                self.scanner.first_scan(base);
                let msg = self.scanner.last_status.clone();
                self.push_toast("Memory Scanner", "First Scan", &msg, Duration::from_secs(3), false);
            }
            Action::ScanRefine(f) => {
                self.scanner.refine(f);
                let msg = self.scanner.last_status.clone();
                self.push_toast("Memory Scanner", "Next Scan", &msg, Duration::from_secs(3), false);
            }
            Action::ScanWriteHit(idx) => {
                if self.scanner.write_hit_target(idx) {
                    self.push_toast("Memory Scanner", "LIVE Write", "Wrote target value to guest address.", Duration::from_secs(3), true);
                } else {
                    sound::play(MenuSound::Error);
                    self.push_toast("Memory Scanner", "Write Blocked", "Address no longer writable.", Duration::from_secs(3), false);
                }
            }
            Action::ScanClear => {
                self.scanner.hits.clear();
                self.scanner.last_status = "Cleared scan results.".into();
            }
            Action::ToggleDecreasePeds => {
                self.decrease_peds = !self.decrease_peds;
                self.ped_density = if self.decrease_peds { 0.15 } else { 1.0 };
                self.disable_all_npcs = false;
                self.cfg.disable_all_npcs = false;
                self.cfg.ped_density = self.ped_density;
                self.sync_hook_loops();
                let base = BRIDGE.title_image_base.load(Ordering::Relaxed);
                if !hook::enqueue(MainThreadCmd::SetPedDensity(self.ped_density)) {
                    let _ = trainer::direct_set_ped_density(base, &self.rvas, self.ped_density);
                }
                self.push_toast(
                    "Population",
                    "LIVE Ped Density",
                    &format!("Ped density set to {:.2}x", self.ped_density),
                    Duration::from_secs(3),
                    false,
                );
            }
            Action::ToggleDecreaseVehs => {
                self.decrease_vehs = !self.decrease_vehs;
                self.veh_density = if self.decrease_vehs { 0.15 } else { 1.0 };
                self.disable_all_traffic = false;
                self.cfg.disable_all_traffic = false;
                self.cfg.veh_density = self.veh_density;
                self.sync_hook_loops();
                let base = BRIDGE.title_image_base.load(Ordering::Relaxed);
                if !hook::enqueue(MainThreadCmd::SetVehDensity(self.veh_density)) {
                    let _ = trainer::direct_set_veh_density(base, &self.rvas, self.veh_density);
                }
                self.push_toast(
                    "Population",
                    "LIVE Traffic Density",
                    &format!("Vehicle traffic density set to {:.2}x", self.veh_density),
                    Duration::from_secs(3),
                    false,
                );
            }
            Action::AdjustPedDensity => {
                self.ped_density = ((self.ped_density + step_dir as f32 * 0.05) * 20.0).round() / 20.0;
                self.ped_density = self.ped_density.clamp(0.0, 3.0);
                self.decrease_peds = self.ped_density < 0.5;
                if self.ped_density > 0.01 && self.disable_all_npcs {
                    self.disable_all_npcs = false;
                    self.sync_hook_loops();
                }
                self.cfg.disable_all_npcs = self.disable_all_npcs;
                self.cfg.ped_density = self.ped_density;
                let base = BRIDGE.title_image_base.load(Ordering::Relaxed);
                if !hook::enqueue(MainThreadCmd::SetPedDensity(self.ped_density)) {
                    let _ = trainer::direct_set_ped_density(base, &self.rvas, self.ped_density);
                }
            }
            Action::AdjustVehDensity => {
                self.veh_density = ((self.veh_density + step_dir as f32 * 0.05) * 20.0).round() / 20.0;
                self.veh_density = self.veh_density.clamp(0.0, 3.0);
                self.decrease_vehs = self.veh_density < 0.5;
                if self.veh_density > 0.01 && self.disable_all_traffic {
                    self.disable_all_traffic = false;
                    self.sync_hook_loops();
                }
                self.cfg.disable_all_traffic = self.disable_all_traffic;
                self.cfg.veh_density = self.veh_density;
                let base = BRIDGE.title_image_base.load(Ordering::Relaxed);
                if !hook::enqueue(MainThreadCmd::SetVehDensity(self.veh_density)) {
                    let _ = trainer::direct_set_veh_density(base, &self.rvas, self.veh_density);
                }
            }
            Action::ToggleJumpAround => {
                self.jump_around = !self.jump_around;
                self.sync_hook_loops();
                self.push_toast(
                    "",
                    "",
                    if self.jump_around {
                        "Jump-Around Mode ON — Lowrider hydraulics engaged!"
                    } else {
                        "Jump-Around Mode OFF."
                    },
                    Duration::from_secs(3),
                    false,
                );
            }
            Action::ToggleMeteorShower => {
                self.meteor_shower = !self.meteor_shower;
                self.sync_hook_loops();
                self.push_toast(
                    "Metro Weather Alert",
                    if self.meteor_shower { "METEOR SHOWER ON" } else { "METEOR SHOWER OFF" },
                    if self.meteor_shower {
                        "Raining fiery sky impacts around you via AddExplosion! (God Mode recommended!)"
                    } else {
                        "Skies cleared over Metro City."
                    },
                    Duration::from_secs(4),
                    self.meteor_shower,
                );
            }

            // --- Schema v8.0 Survival & Cores, Vehicle Fuel/Lights/Mods & Weapon Maintenance ---
            Action::ReplenishAllCores => {
                if hook::enqueue(MainThreadCmd::ReplenishAllCores) {
                    self.push_toast("Survival & Cores", "Cores & Special", "Replenished Health, Armor, Cores, Metabolism, Stamina & Special Ability!", Duration::from_secs(4), true);
                } else {
                    self.push_toast("Survival & Cores", "Hook Off", "Enable Main-Thread Hook in RVA Inspector first.", Duration::from_secs(4), false);
                }
            }
            Action::CleanPedDamage => {
                if hook::enqueue(MainThreadCmd::CleanPedDamage) {
                    self.push_toast("Survival & Cores", "Clean Ped", "Cleared blood splatters, mud & wound decals!", Duration::from_secs(3), true);
                }
            }
            Action::ClearBountyAndHeat => {
                self.player_wanted_level = 0;
                if hook::enqueue(MainThreadCmd::ClearBountyAndHeat) {
                    self.push_toast("Regional Heat", "Clean Slate", "Cleared global bounty, HasBounty flag & active stars!", Duration::from_secs(4), true);
                }
            }
            Action::ToggleInfCoresSpecial => {
                self.player_inf_cores_special = !self.player_inf_cores_special;
                self.sync_hook_loops();
                if self.player_inf_cores_special {
                    let _ = hook::enqueue(MainThreadCmd::ReplenishAllCores);
                }
                self.push_toast("Survival & Cores", "Infinite Cores & Special", if self.player_inf_cores_special { "Survival cores, stamina & special bar locked at 100%!" } else { "Infinite cores loop OFF." }, Duration::from_secs(3), false);
            }
            Action::ToggleNoWitnesses => {
                self.player_no_witnesses = !self.player_no_witnesses;
                self.sync_hook_loops();
                let _ = hook::enqueue(MainThreadCmd::SetPedConfigFlag { flag: 380, enable: self.player_no_witnesses });
                self.push_toast("Heat Shield", if self.player_no_witnesses { "No Witnesses ON" } else { "No Witnesses OFF" }, if self.player_no_witnesses { "Nearby NPCs marked CantWitnessCrimes (PCF 113) + auto-intimidate!" } else { "NPC witness reporting restored." }, Duration::from_secs(4), false);
            }
            Action::ToggleOneShotNpcs => {
                self.player_one_shot_npcs = !self.player_one_shot_npcs;
                self.sync_hook_loops();
                self.push_toast("Combat Hax", "One-Shot Enemies", if self.player_one_shot_npcs { "Nearby NPCs tagged PCF_OneShotWillKillPed (106)!" } else { "One-Shot Enemies OFF." }, Duration::from_secs(3), false);
            }
            Action::ToggleNeverDrown => {
                self.player_never_drown = !self.player_never_drown;
                self.sync_hook_loops();
                let _ = hook::enqueue(MainThreadCmd::SetPedConfigFlag { flag: 211, enable: !self.player_never_drown });
                let _ = hook::enqueue(MainThreadCmd::SetPedConfigFlag { flag: 213, enable: !self.player_never_drown });
                self.push_toast("Survival & Cores", "Never Drown", if self.player_never_drown { "Infinite underwater breath (PCF 211 & 213 cleared)!" } else { "Normal drowning restored." }, Duration::from_secs(3), false);
            }
            Action::ToggleBulletproofInVeh => {
                self.player_bulletproof_in_veh = !self.player_bulletproof_in_veh;
                self.sync_hook_loops();
                let _ = hook::enqueue(MainThreadCmd::SetPedConfigFlag { flag: 216, enable: !self.player_bulletproof_in_veh });
                self.push_toast("Survival & Cores", "Bulletproof In Car", if self.player_bulletproof_in_veh { "PCF_CanBeShotInVehicle (216) cleared — protected inside vehicles!" } else { "Normal vehicle vulnerability restored." }, Duration::from_secs(3), false);
            }
            Action::TogglePedConfigFlag(flag) => {
                let (state_ref, invert, label) = match flag {
                    72 => (&mut self.player_leave_engine_on, false, "Keep Engine On Exit"),
                    108 => (&mut self.player_no_auto_holster, false, "Disable Auto-Holster"),
                    242 => (&mut self.player_no_melee_ko, false, "No Melee Knockout"),
                    310 => (&mut self.player_keep_props, true, "Never Lose Hat / Props"),
                    123 => (&mut self.player_stealth_stance, false, "Force Stealth Stance"),
                    477 => (&mut self.player_zero_g_ragdoll, false, "Zero-G Ragdoll"),
                    _ => return,
                };
                *state_ref = !*state_ref;
                let on = *state_ref;
                let flag_val = if invert { !on } else { on };
                let _ = hook::enqueue(MainThreadCmd::SetPedConfigFlag { flag, enable: flag_val });
                let msg = if on {
                    format!("Enabled (PCF {flag} = {flag_val})")
                } else {
                    format!("Disabled (PCF {flag} = {flag_val})")
                };
                self.push_toast("Sandbox Engine Ped Flags", label, &msg, Duration::from_secs(3), false);
            }
            Action::RefillVehicleFuel => {
                if hook::enqueue(MainThreadCmd::RefillVehicleFuel) {
                    self.push_toast("Sandbox Engine Fuel", "Tank Full (100%)", "Refilled main fuel float & all CVehicleFuelComp tanks!", Duration::from_secs(3), true);
                }
            }
            Action::ToggleVehInfFuel => {
                self.veh_inf_fuel = !self.veh_inf_fuel;
                self.sync_hook_loops();
                if self.veh_inf_fuel {
                    let _ = hook::enqueue(MainThreadCmd::RefillVehicleFuel);
                }
                self.push_toast("Sandbox Engine Fuel", "Infinite Fuel", if self.veh_inf_fuel { "Real-time vehicle fuel tanks locked at 100%!" } else { "Normal fuel burn restored." }, Duration::from_secs(3), false);
            }
            Action::SuperWashVehicle => {
                self.veh_dirt_level = 0.0;
                if hook::enqueue(MainThreadCmd::SuperWashVehicle) {
                    self.push_toast("Apex Customs", "4-Layer Super Wash", "Wiped dirt, mud, blood & snow layers cleanly!", Duration::from_secs(3), true);
                }
            }
            Action::ToggleVehHeadlights => {
                self.veh_headlights = !self.veh_headlights;
                let _ = hook::enqueue(MainThreadCmd::SetVehicleHeadlights(self.veh_headlights));
            }
            Action::ToggleVehHighBeams => {
                self.veh_high_beams = !self.veh_high_beams;
                let _ = hook::enqueue(MainThreadCmd::SetVehicleHighBeams(self.veh_high_beams));
            }
            Action::ToggleVehAuxLights => {
                self.veh_aux_lights = !self.veh_aux_lights;
                let _ = hook::enqueue(MainThreadCmd::SetVehicleAuxLights(self.veh_aux_lights));
            }
            Action::ToggleVehSiren => {
                self.veh_siren = !self.veh_siren;
                let _ = hook::enqueue(MainThreadCmd::SetVehicleSiren(self.veh_siren));
                self.push_toast("Vehicle Lights", "Siren / Beacon", if self.veh_siren { "Emergency siren & beacon ON!" } else { "Emergency siren OFF." }, Duration::from_secs(3), false);
            }
            Action::AdjustVehLightMult => {
                self.veh_light_mult = ((self.veh_light_mult + step_dir as f32 * 0.5) * 2.0).round() / 2.0;
                self.veh_light_mult = self.veh_light_mult.clamp(0.5, 10.0);
                let _ = hook::enqueue(MainThreadCmd::SetVehicleLightMult(self.veh_light_mult));
            }
            Action::AdjustVehLightMode => {
                self.veh_light_mode = ((self.veh_light_mode as i32 + step_dir).rem_euclid(5)) as u32;
                let _ = hook::enqueue(MainThreadCmd::SetVehicleLightMode(self.veh_light_mode));
            }
            Action::ToggleVehModBit(bit) => {
                let mask = 1u64 << bit;
                let next_on = (self.veh_mod_bits_mask & mask) == 0;
                if next_on {
                    self.veh_mod_bits_mask |= mask;
                } else {
                    self.veh_mod_bits_mask &= !mask;
                }
                let _ = hook::enqueue(MainThreadCmd::SetVehicleModBit { bit, enable: next_on });
                self.push_toast("Apex Customs", if next_on { "Mod Installed" } else { "Mod Removed" }, &format!("eVehicleModType bit #{bit} = {next_on}"), Duration::from_secs(3), next_on);
            }
            Action::AdjustVehSmokeR => {
                self.veh_smoke_rgb[0] = (self.veh_smoke_rgb[0] as i32 + step_dir * 5).clamp(0, 255) as u8;
                self.veh_mod_bits_mask |= 1u64 << 26;
                let _ = hook::enqueue(MainThreadCmd::SetVehicleTireSmokeRgb(self.veh_smoke_rgb));
            }
            Action::AdjustVehSmokeG => {
                self.veh_smoke_rgb[1] = (self.veh_smoke_rgb[1] as i32 + step_dir * 5).clamp(0, 255) as u8;
                self.veh_mod_bits_mask |= 1u64 << 26;
                let _ = hook::enqueue(MainThreadCmd::SetVehicleTireSmokeRgb(self.veh_smoke_rgb));
            }
            Action::AdjustVehSmokeB => {
                self.veh_smoke_rgb[2] = (self.veh_smoke_rgb[2] as i32 + step_dir * 5).clamp(0, 255) as u8;
                self.veh_mod_bits_mask |= 1u64 << 26;
                let _ = hook::enqueue(MainThreadCmd::SetVehicleTireSmokeRgb(self.veh_smoke_rgb));
            }
            Action::ToggleVehCarJump => {
                self.veh_car_jump = !self.veh_car_jump;
                self.sync_hook_loops();
                self.push_toast("Driving Hax", "Car Jump", if self.veh_car_jump { "Press Spacebar or RB while driving to bunny-hop!" } else { "Car Jump OFF." }, Duration::from_secs(3), false);
            }
            Action::ToggleVehSuperBrake => {
                self.veh_super_brake = !self.veh_super_brake;
                self.sync_hook_loops();
                self.push_toast("Driving Hax", "Super Brake", if self.veh_super_brake { "Hold X while driving for instant stop!" } else { "Super Brake OFF." }, Duration::from_secs(3), false);
            }
            Action::ToggleVehStickyTires => {
                self.veh_sticky_tires = !self.veh_sticky_tires;
                self.sync_hook_loops();
                self.push_toast("Driving Hax", "Sticky Tires", if self.veh_sticky_tires { "Extra road grip & downforce ON!" } else { "Sticky Tires OFF." }, Duration::from_secs(3), false);
            }
            Action::VehicleHopNow => {
                let _ = hook::enqueue(MainThreadCmd::VehicleHopNow);
            }
            Action::VehicleInstantStop => {
                let _ = hook::enqueue(MainThreadCmd::VehicleInstantStop);
            }
            Action::ToggleNoWepDegradation => {
                self.wep_no_degradation = !self.wep_no_degradation;
                self.sync_hook_loops();
                let _ = hook::enqueue(MainThreadCmd::SetWeaponNeverDegrade(self.wep_no_degradation));
                if self.wep_no_degradation {
                    let _ = hook::enqueue(MainThreadCmd::CleanActiveWeapon);
                }
                self.push_toast("Armory", "No Weapon Wear", if self.wep_no_degradation { "Locked weapon wear OFF + PCF 294 + auto-clean active gun!" } else { "Normal weapon wear restored." }, Duration::from_secs(4), false);
            }
            Action::CleanActiveWeapon => {
                if hook::enqueue(MainThreadCmd::CleanActiveWeapon) {
                    self.push_toast("Armory", "Weapon Cleaned", "Zeroed active weapon rust, mud & soot to 0%!", Duration::from_secs(3), true);
                }
            }
            Action::ToggleFastReloadFlag => {
                self.wep_fast_reload = !self.wep_fast_reload;
                let _ = hook::enqueue(MainThreadCmd::SetPedConfigFlag { flag: 424, enable: self.wep_fast_reload });
                self.push_toast("Armory", "Fast Reloads", if self.wep_fast_reload { "PCF_DisableReloadMultiplier (424) ON!" } else { "Normal reload penalties restored." }, Duration::from_secs(3), false);
            }
            Action::CycleWeaponAmmoType => {
                if hook::enqueue(MainThreadCmd::CycleWeaponAmmoType) {
                    self.push_toast("Armory", "Ammo Variant", "Cycled active weapon ammo type (Standard / Express / HP / AP)!", Duration::from_secs(3), true);
                }
            }

            // --- Schema v9.0 Full Menyoo Remake Handlers ---
            Action::CyclePedSpawnRole => {
                self.ped_spawn_role = ((self.ped_spawn_role as i32 + step_dir).rem_euclid(PED_SPAWN_ROLES.len() as i32)) as u8;
            }
            Action::CyclePedWeapon => {
                let count = {
                    let mut n = self.live_weapons.iter().filter(|w| w.is_firearm && w.cat_direct_ok).count();
                    if n == 0 {
                        n = self.live_weapons.iter().filter(|w| w.is_firearm).count();
                    }
                    if n == 0 {
                        n = self.live_weapons.len();
                    }
                    n.max(1)
                };
                self.ped_weapon_idx = ((self.ped_weapon_idx as i32 + step_dir).rem_euclid(count as i32)) as usize;
                self.sync_default_ped_gear();
            }
            Action::TogglePedSpawnInvincible => {
                self.ped_spawn_invincible = !self.ped_spawn_invincible;
            }
            Action::SpawnArmedDefender => {
                if self.live_peds.is_empty() {
                    self.rescan_live_peds(false);
                }
                let hash64 = self.pick_humanoid_ped_hash(0);
                let (wep_hash, wep_name) = self.selected_ped_weapon();
                if hook::enqueue(MainThreadCmd::SpawnPedEx {
                    hash64,
                    role: 1,
                    weapon_hash32: wep_hash,
                    invincible: self.ped_spawn_invincible,
                    add_to_spooner: true,
                }) {
                    self.sync_hook_loops();
                    self.push_toast("Squad AI", "Armed Defender", &format!("Summoned Defending Bodyguard armed with {wep_name}!"), Duration::from_secs(3), true);
                } else {
                    self.push_toast("Squad AI", "Hook Off", "Enable Main-Thread Hook in RVA Inspector first.", Duration::from_secs(4), false);
                }
            }
            Action::SpawnArmedAttacker => {
                if self.live_peds.is_empty() {
                    self.rescan_live_peds(false);
                }
                let hash64 = self.pick_humanoid_ped_hash(1);
                let (wep_hash, wep_name) = self.selected_ped_weapon();
                if hook::enqueue(MainThreadCmd::SpawnPedEx {
                    hash64,
                    role: 2,
                    weapon_hash32: wep_hash,
                    invincible: false,
                    add_to_spooner: true,
                }) {
                    self.sync_hook_loops();
                    self.push_toast("Squad AI", "Armed Attacker", &format!("Summoned Hostile Hitman armed with {wep_name}!"), Duration::from_secs(3), true);
                } else {
                    self.push_toast("Squad AI", "Hook Off", "Enable Main-Thread Hook in RVA Inspector first.", Duration::from_secs(4), false);
                }
            }
            Action::SpawnGangWar3v3 => {
                if self.live_peds.is_empty() {
                    self.rescan_live_peds(false);
                }
                let hash64 = self.pick_humanoid_ped_hash(0);
                let (wep_hash, wep_name) = self.selected_ped_weapon();
                if hook::enqueue(MainThreadCmd::SpawnGangWarSquad {
                    hash64,
                    weapon_hash32: wep_hash,
                    defenders: 3,
                    attackers: 3,
                }) {
                    self.sync_hook_loops();
                    self.push_toast("3v3 Squad Shootout", "3v3 Shootout!", &format!("Deploying 3 Armed Defenders vs 3 Armed Attackers ({wep_name})!"), Duration::from_secs(4), true);
                } else {
                    self.push_toast("Squad AI", "Hook Off", "Enable Main-Thread Hook in RVA Inspector first.", Duration::from_secs(4), false);
                }
            }
            Action::ClonePlayerPed(role) => {
                let (wep_hash, wep_name) = self.selected_ped_weapon();
                if hook::enqueue(MainThreadCmd::ClonePlayerPed {
                    role,
                    weapon_hash32: wep_hash,
                    invincible: role == 1 && self.ped_spawn_invincible,
                }) {
                    self.sync_hook_loops();
                    let lbl = if role == 1 { "Friendly Defender Twin" } else { "Evil Attacker Twin" };
                    self.push_toast("Clone Player", lbl, &format!("Spawning player clone armed with {wep_name}!"), Duration::from_secs(3), true);
                } else {
                    self.push_toast("Clone Player", "Hook Off", "Enable Main-Thread Hook in RVA Inspector first.", Duration::from_secs(4), false);
                }
            }
            Action::CommandDefenders(mode) => {
                if hook::enqueue(MainThreadCmd::CommandDefenders { mode }) {
                    let msg = match mode {
                        0 => "Defenders engaging nearest hostile threat!",
                        1 => "Defenders regrouping & following player!",
                        2 => "Defenders holding & guarding current position!",
                        _ => "Defenders putting hands up!",
                    };
                    self.push_toast("Squad Order", "LIVE AI", msg, Duration::from_secs(3), true);
                }
            }
            Action::ArmAllBodyguards => {
                let (wep_hash, wep_name) = self.selected_ped_weapon();
                if hook::enqueue(MainThreadCmd::ArmAllBodyguards { weapon_hash32: wep_hash }) {
                    self.push_toast("Squad AI", "Re-Armed", &format!("Equipped all Defenders with {wep_name}!"), Duration::from_secs(3), true);
                }
            }
            Action::ClearAttackers => {
                let _ = hook::enqueue(MainThreadCmd::ClearAttackers);
                self.sync_hook_loops();
                self.push_toast("Squad AI", "Cleared", "Dismissed all spawned hostile Attackers.", Duration::from_secs(3), false);
            }
            Action::TogglePedRiot => {
                self.ped_riot_mode = !self.ped_riot_mode;
                self.sync_hook_loops();
                self.push_toast(
                    "World Chaos",
                    if self.ped_riot_mode { "PED RIOT ON!" } else { "Ped Riot OFF" },
                    if self.ped_riot_mode { "Sandbox NPCs are now brawling each other in the streets!" } else { "NPC riot loop disabled." },
                    Duration::from_secs(4),
                    self.ped_riot_mode,
                );
            }
            Action::ForcePlayerRagdoll => {
                if hook::enqueue(MainThreadCmd::ForcePlayerRagdoll) {
                    self.push_toast("Player Physics", "Ragdoll!", "Triggered ragdoll impulse on player ped!", Duration::from_secs(2), false);
                }
            }
            Action::ClearPlayerTasks => {
                if hook::enqueue(MainThreadCmd::ClearPlayerTasks) {
                    self.push_toast("Player Options", "Tasks Cleared", "Cleared all active tasks on local player ped!", Duration::from_secs(3), false);
                }
            }
            Action::ToggleVehInvisible => {
                self.veh_invisible = !self.veh_invisible;
                self.sync_hook_loops();
                let _ = hook::enqueue(MainThreadCmd::SetVehicleInvisible(self.veh_invisible));
                self.push_toast("Vehicle Options", "Invisible Vehicle", if self.veh_invisible { "Vehicle cloaked via SetEntityAlpha(0)!" } else { "Vehicle visibility restored." }, Duration::from_secs(3), false);
            }
            Action::ToggleVehFrozen => {
                self.veh_frozen = !self.veh_frozen;
                let _ = hook::enqueue(MainThreadCmd::SetVehicleFrozen(self.veh_frozen));
                self.push_toast("Vehicle Options", "Vehicle Freeze", if self.veh_frozen { "Vehicle frozen in place!" } else { "Vehicle unfrozen." }, Duration::from_secs(3), false);
            }
            Action::ToggleVehRainbowNeon => {
                self.veh_rainbow_neon = !self.veh_rainbow_neon;
                if self.veh_rainbow_neon {
                    self.veh_neon_enabled = true;
                    let _ = hook::enqueue(MainThreadCmd::SetVehicleNeonEnabled(true));
                }
                self.sync_hook_loops();
                self.push_toast("Apex Customs", "Rainbow Neon", if self.veh_rainbow_neon { "30 Hz HSV Rainbow Underglow Neon ON!" } else { "Rainbow Neon OFF." }, Duration::from_secs(3), false);
            }
            Action::ToggleVehAutoFlip => {
                self.veh_auto_flip = !self.veh_auto_flip;
                self.sync_hook_loops();
                self.push_toast("Vehicle Options", "Auto-Flip Loop", if self.veh_auto_flip { "Auto-Flip Upright ON!" } else { "Auto-Flip OFF." }, Duration::from_secs(3), false);
            }
            Action::ToggleVehBulletproofTires => {
                self.veh_bulletproof_tires = !self.veh_bulletproof_tires;
                let _ = hook::enqueue(MainThreadCmd::SetVehicleBulletproofTires(self.veh_bulletproof_tires));
                self.push_toast("Apex Customs", "Bulletproof Tires", if self.veh_bulletproof_tires { "Native SET_VEHICLE_TYRES_CAN_BURST(false) ON!" } else { "Normal burst-able tires restored." }, Duration::from_secs(3), self.veh_bulletproof_tires);
            }
            Action::ToggleVehDriftMode => {
                self.veh_drift_mode = !self.veh_drift_mode;
                let _ = hook::enqueue(MainThreadCmd::SetVehicleDriftMode(self.veh_drift_mode));
                self.push_toast("Apex Customs", "Drift Tires", if self.veh_drift_mode { "Native SET_VEHICLE_REDUCE_GRIP(true) ON — Slide it!" } else { "Normal tire traction restored." }, Duration::from_secs(3), self.veh_drift_mode);
            }
            Action::AdjustVehGripMult => {
                self.veh_grip_mult = ((self.veh_grip_mult + step_dir as f32 * 0.15) * 20.0).round() / 20.0;
                self.veh_grip_mult = self.veh_grip_mult.clamp(0.25, 2.50);
                let _ = hook::enqueue(MainThreadCmd::SetVehicleGripMult(self.veh_grip_mult));
            }
            Action::VehicleStunt(kind) => {
                if hook::enqueue(MainThreadCmd::VehicleStunt { kind }) {
                    let lbl = match kind {
                        0 => "Nitro Forward Boost (+36 m/s)!",
                        1 => "Reverse Slam (-26 m/s)!",
                        2 => "Sky Launch (+22 m/s)!",
                        _ => "Side Barrel Kick!",
                    };
                    self.push_toast("Vehicle Stunts", "LAUNCH!", lbl, Duration::from_secs(2), true);
                }
            }
            Action::ForcePushShockwave => {
                if hook::enqueue(MainThreadCmd::ForcePushShockwave { radius: 40.0, strength: 30.0 }) {
                    self.push_toast("World Chaos", "FORCE PUSH!", "Blasted nearby cars & NPCs radially outward!", Duration::from_secs(3), true);
                }
            }
            Action::ToggleBlackHole => {
                self.black_hole_mode = !self.black_hole_mode;
                self.sync_hook_loops();
                self.push_toast("World Chaos", if self.black_hole_mode { "BLACK HOLE ON!" } else { "Black Hole OFF" }, if self.black_hole_mode { "Pulling nearby cars & NPCs into a swirling vortex 18m ahead!" } else { "Vortex collapsed." }, Duration::from_secs(4), self.black_hole_mode);
            }
            Action::FreezeNearbyVehicles(freeze) => {
                if hook::enqueue(MainThreadCmd::FreezeNearbyVehicles { radius: 60.0, freeze }) {
                    self.push_toast("World Chaos", if freeze { "Traffic Frozen" } else { "Traffic Unfrozen" }, if freeze { "Froze nearby NPC traffic within 60m." } else { "Unfroze nearby NPC traffic." }, Duration::from_secs(3), false);
                }
            }
            Action::FreezeNearbyPeds(freeze) => {
                if hook::enqueue(MainThreadCmd::FreezeNearbyPeds { radius: 60.0, freeze }) {
                    self.push_toast("World Chaos", if freeze { "Peds Frozen" } else { "Peds Unfrozen" }, if freeze { "Froze nearby NPCs within 60m." } else { "Unfroze nearby NPCs." }, Duration::from_secs(3), false);
                }
            }
            Action::LaunchNearbyVehicles => {
                if hook::enqueue(MainThreadCmd::LaunchNearbyVehicles { radius: 55.0, upward: 18.0 }) {
                    self.push_toast("World Chaos", "CAR-MAGEDDON!", "Launched nearby NPC vehicles +18 m/s skyward!", Duration::from_secs(3), true);
                }
            }
            Action::MakeNearbyPedsSurrender => {
                if hook::enqueue(MainThreadCmd::MakeNearbyPedsSurrender { radius: 45.0 }) {
                    self.push_toast("World Chaos", "Hands Up!", "Ordered nearby NPCs to surrender via TASK_HANDS_UP!", Duration::from_secs(3), true);
                }
            }
            Action::SpoonerSelectIndex(idx) => {
                let _ = hook::enqueue(MainThreadCmd::SpoonerSelectIndex(idx));
            }
            Action::SpoonerTeleportToSelected => {
                if hook::enqueue(MainThreadCmd::SpoonerTeleportToSelected) {
                    self.push_toast("Spooner DB", "Teleported", "Warped beside selected Spooner entity!", Duration::from_secs(3), true);
                }
            }
            Action::SpoonerBringSelected => {
                if hook::enqueue(MainThreadCmd::SpoonerBringSelected) {
                    self.push_toast("Spooner DB", "Brought Entity", "Warped selected Spooner entity 3.5m ahead!", Duration::from_secs(3), true);
                }
            }
            Action::SpoonerTaskSelectedPed(role) => {
                let (wep_hash, _) = self.selected_ped_weapon();
                if hook::enqueue(MainThreadCmd::SpoonerTaskSelectedPed {
                    role,
                    weapon_hash32: wep_hash,
                }) {
                    let msg = match role {
                        1 => "Selected Ped -> Armed Defending Bodyguard!",
                        2 => "Selected Ped -> Armed Hostile Attacker!",
                        3 => "Selected Ped -> TASK_HANDS_UP!",
                        5 => "Selected Ped -> TASK_USE_NEAREST_SCENARIO!",
                        6 => "Selected Ped -> Driving Car (Wander)!",
                        7 => "Selected Ped -> Chasing You In Vehicle!",
                        _ => "Selected Ped -> CLEAR_PED_TASKS!",
                    };
                    self.push_toast("Spooner Ped AI", "Tasked", msg, Duration::from_secs(3), true);
                }
            }
            Action::SpoonerAdjustAttachX => {
                let _ = hook::enqueue(MainThreadCmd::SpoonerAdjustAttachOffset { dx: step_dir as f32 * 0.2, dy: 0.0, dz: 0.0 });
            }
            Action::SpoonerAdjustAttachY => {
                let _ = hook::enqueue(MainThreadCmd::SpoonerAdjustAttachOffset { dx: 0.0, dy: step_dir as f32 * 0.2, dz: 0.0 });
            }
            Action::SpoonerAdjustAttachZ => {
                let _ = hook::enqueue(MainThreadCmd::SpoonerAdjustAttachOffset { dx: 0.0, dy: 0.0, dz: step_dir as f32 * 0.2 });
            }

            // --- Schema v10.0 Complete MenyooSP + Sandbox Engine Parity Handlers ---
            Action::UseNearestScenario => {
                if hook::enqueue(MainThreadCmd::UseNearestScenario) {
                    self.push_toast("World Scenarios", "LIVE AI", "Issued TASK_USE_NEAREST_SCENARIO_TO_POS!", Duration::from_secs(3), true);
                }
            }
            Action::ToggleDrunkMode => {
                self.player_drunk_mode = !self.player_drunk_mode;
                self.sync_hook_loops();
                self.push_toast("Player Physics", if self.player_drunk_mode { "Drunk Mode ON" } else { "Drunk Mode OFF" }, if self.player_drunk_mode { "Staggered walking sway enabled!" } else { "Sobered up cleanly." }, Duration::from_secs(3), false);
            }
            Action::ToggleSuperSwim => {
                self.player_super_swim = !self.player_super_swim;
                self.sync_hook_loops();
                self.push_toast("Player Physics", if self.player_super_swim { "Super Swim ON" } else { "Super Swim OFF" }, if self.player_super_swim { "Hold Shift + W in water for turbo swim + infinite breath!" } else { "Normal swim speed restored." }, Duration::from_secs(3), false);
            }
            Action::SpawnEscortConvoy => {
                if self.live_peds.is_empty() {
                    self.rescan_live_peds(false);
                }
                let ped_h = self.pick_humanoid_ped_hash(0);
                let veh_h = self
                    .live_vehicles
                    .iter()
                    .find(|v| v.category == "Cars")
                    .or_else(|| self.rvas.builtin_vehicles.first())
                    .map_or(0, |v| v.hash64);
                let (wep_h, wep_name) = self.selected_ped_weapon();
                if hook::enqueue(MainThreadCmd::SpawnEscortConvoy {
                    veh_hash64: veh_h,
                    ped_hash64: ped_h,
                    weapon_hash32: wep_h,
                }) {
                    self.sync_hook_loops();
                    self.push_toast("Squad Convoy", "ESCORT DEPLOYED", &format!("Spawning armored escort car + 2 armed Defenders ({wep_name})!"), Duration::from_secs(4), true);
                } else {
                    self.push_toast("Squad Convoy", "Hook Off", "Enable Main-Thread Hook in RVA Inspector first.", Duration::from_secs(4), false);
                }
            }
            Action::AutoPilotDriveToWaypoint => {
                if hook::enqueue(MainThreadCmd::AutoPilotDriveToWaypoint) {
                    self.push_toast("Auto-Pilot AI", "Driving To Waypoint", "Native TASK_VEHICLE_DRIVE_TO_COORD engaged!", Duration::from_secs(4), true);
                }
            }
            Action::AutoPilotDriveWander => {
                if hook::enqueue(MainThreadCmd::AutoPilotDriveWander) {
                    self.push_toast("Auto-Pilot AI", "Cruising Metro", "Native TASK_VEHICLE_DRIVE_WANDER engaged!", Duration::from_secs(4), true);
                }
            }
            Action::AutoPilotStop => {
                if hook::enqueue(MainThreadCmd::AutoPilotStop) {
                    self.push_toast("Auto-Pilot AI", "Stopped", "Cancelled active Auto-Pilot driving task.", Duration::from_secs(3), false);
                }
            }
            Action::AdjustAutoPilotSpeed => {
                self.autopilot_speed = (self.autopilot_speed + step_dir as f32 * 4.0).clamp(12.0, 85.0);
                self.sync_hook_loops();
            }
            Action::CycleAutoPilotStyle => {
                self.autopilot_style = ((self.autopilot_style as i32 + step_dir).rem_euclid(AUTOPILOT_STYLES.len() as i32)) as u32;
                self.sync_hook_loops();
            }
            Action::ToggleVehDriveOnWater => {
                self.veh_drive_on_water = !self.veh_drive_on_water;
                self.sync_hook_loops();
                self.push_toast("Vehicle Hax", if self.veh_drive_on_water { "Drive On Water ON" } else { "Drive On Water OFF" }, if self.veh_drive_on_water { "Glide across Metro ocean & canals at chosen plane height!" } else { "Normal water buoyancy restored." }, Duration::from_secs(3), self.veh_drive_on_water);
            }
            Action::AdjustWaterPlaneZ => {
                self.water_plane_z = ((self.water_plane_z + step_dir as f32 * 0.5) * 10.0).round() / 10.0;
                self.water_plane_z = self.water_plane_z.clamp(-5.0, 25.0);
                self.sync_hook_loops();
            }
            Action::ToggleVehSuperDownforce => {
                self.veh_super_downforce = !self.veh_super_downforce;
                self.sync_hook_loops();
                self.push_toast("Vehicle Hax", if self.veh_super_downforce { "Wall Grip ON" } else { "Wall Grip OFF" }, if self.veh_super_downforce { "Super downforce along -up axis active while driving!" } else { "Normal downforce restored." }, Duration::from_secs(3), false);
            }
            Action::ToggleVehRampPlow => {
                self.veh_ramp_plow = !self.veh_ramp_plow;
                self.sync_hook_loops();
                self.push_toast("Vehicle Hax", if self.veh_ramp_plow { "PHANTOM WEDGE ON!" } else { "Ramp Plow OFF" }, if self.veh_ramp_plow { "Oncoming traffic will be launched skyward out of your lane!" } else { "Normal collisions restored." }, Duration::from_secs(3), self.veh_ramp_plow);
            }
            Action::AdjustVehGloss => {
                self.veh_gloss = ((self.veh_gloss + step_dir as f32 * 0.1) * 10.0).round() / 10.0;
                self.veh_gloss = self.veh_gloss.clamp(0.0, 1.0);
                let _ = hook::enqueue(MainThreadCmd::SetVehicleGloss(self.veh_gloss));
            }
            Action::AdjustVehLivery => {
                self.veh_livery = ((self.veh_livery as i32 + step_dir).rem_euclid(32)) as u8;
                let _ = hook::enqueue(MainThreadCmd::SetVehicleLivery(self.veh_livery));
            }
            Action::AdjustVehFuelRate => {
                self.veh_fuel_rate = ((self.veh_fuel_rate + step_dir as f32 * 0.25) * 4.0).round() / 4.0;
                self.veh_fuel_rate = self.veh_fuel_rate.clamp(0.0, 5.0);
                let _ = hook::enqueue(MainThreadCmd::SetVehicleFuelRate(self.veh_fuel_rate));
            }
            Action::ToggleAimbot => {
                self.wep_aimbot = !self.wep_aimbot;
                self.sync_hook_loops();
                self.push_toast("Armory", if self.wep_aimbot { "Soft-Lock Aimbot ON" } else { "Aimbot OFF" }, if self.wep_aimbot { "Hold RMB + LMB to lock lethal strikes onto aimed hostile peds!" } else { "Manual aim restored." }, Duration::from_secs(3), self.wep_aimbot);
            }
            Action::ToggleWeaponFlashlight => {
                self.wep_flashlight = !self.wep_flashlight;
                let _ = hook::enqueue(MainThreadCmd::SetWeaponFlashlight(self.wep_flashlight));
                self.push_toast("Armory", "Tactical Light", if self.wep_flashlight { "Enabled weapon flashlight/laser component!" } else { "Disabled weapon flashlight component." }, Duration::from_secs(3), false);
            }
            Action::ToggleAntiGravTraffic => {
                self.anti_grav_traffic = !self.anti_grav_traffic;
                self.sync_hook_loops();
                self.push_toast("World Chaos", if self.anti_grav_traffic { "ANTI-GRAV TRAFFIC ON!" } else { "Anti-Grav Traffic OFF" }, if self.anti_grav_traffic { "Nearby Metro traffic is floating into zero-G!" } else { "Normal traffic gravity restored." }, Duration::from_secs(3), self.anti_grav_traffic);
            }
            Action::ToggleRainbowTraffic => {
                self.rainbow_traffic = !self.rainbow_traffic;
                self.sync_hook_loops();
                self.push_toast("World Chaos", if self.rainbow_traffic { "RAINBOW TRAFFIC ON!" } else { "Rainbow Traffic OFF" }, if self.rainbow_traffic { "Nearby NPC vehicles are cycling neon RGB paint!" } else { "Rainbow traffic stopped." }, Duration::from_secs(3), self.rainbow_traffic);
            }
            Action::SpoonerCycleAttachTarget => {
                let cur = hook::spooner_attach_target() as i32;
                let next = (cur + step_dir).rem_euclid(SPOONER_ATTACH_TARGETS.len() as i32) as u32;
                let _ = hook::enqueue(MainThreadCmd::SpoonerSetAttachTarget(next));
                let lbl = SPOONER_ATTACH_TARGETS[next as usize];
                self.push_toast("Menya-Car Builder", "Attach Target", &format!("Target set to: {lbl}"), Duration::from_secs(3), next != 0);
            }
            Action::SpoonerAdjustAttachPitch => {
                let _ = hook::enqueue(MainThreadCmd::SpoonerAdjustAttachRot { dpitch_deg: step_dir as f32 * 15.0, droll_deg: 0.0, dyaw_deg: 0.0 });
            }
            Action::SpoonerAdjustAttachRoll => {
                let _ = hook::enqueue(MainThreadCmd::SpoonerAdjustAttachRot { dpitch_deg: 0.0, droll_deg: step_dir as f32 * 15.0, dyaw_deg: 0.0 });
            }
            Action::SpoonerAdjustAttachYaw => {
                let _ = hook::enqueue(MainThreadCmd::SpoonerAdjustAttachRot { dpitch_deg: 0.0, droll_deg: 0.0, dyaw_deg: step_dir as f32 * 15.0 });
            }
            Action::SpoonerResetAttachTransform => {
                let _ = hook::enqueue(MainThreadCmd::SpoonerResetAttachTransform);
                self.push_toast("Object Spooner", "Attach Reset", "Reset 6-DOF attachment XYZ & Pitch/Roll/Yaw!", Duration::from_secs(2), false);
            }

            // --- Schema v11.0 Complete Master Edition Handlers ---
            Action::WipeAllCrimeHeat => {
                self.player_wanted_level = 0;
                if hook::enqueue(MainThreadCmd::WipeAllCrimeHeat) {
                    self.push_toast("Metro Stealth", "Crime Heat Wiped", "Cleared wanted stars, vehicle plate heat, hot zones & bounty!", Duration::from_secs(4), true);
                }
            }
            Action::ToggleCctvStealthShield => {
                self.player_cctv_shield = !self.player_cctv_shield;
                let _ = hook::enqueue(MainThreadCmd::SetCctvStealthShield(self.player_cctv_shield));
                self.push_toast("Metro Stealth", if self.player_cctv_shield { "CCTV Shield ON" } else { "CCTV Shield OFF" }, if self.player_cctv_shield { "Security cameras & witnesses cannot identify you!" } else { "Normal surveillance awareness restored." }, Duration::from_secs(3), self.player_cctv_shield);
            }
            Action::ToggleNoOpenCarryPanic => {
                self.player_no_open_carry_panic = !self.player_no_open_carry_panic;
                self.sync_hook_loops();
                self.push_toast("Metro Stealth", if self.player_no_open_carry_panic { "Open-Carry Calm ON" } else { "Open-Carry Calm OFF" }, if self.player_no_open_carry_panic { "NPCs will not panic when you carry weapons openly!" } else { "Normal open-carry NPC reactions restored." }, Duration::from_secs(3), false);
            }
            Action::ToggleBreatheFire => {
                self.player_breathe_fire = !self.player_breathe_fire;
                self.sync_hook_loops();
                self.push_toast("Superpowers", if self.player_breathe_fire { "Breathe Fire ON" } else { "Breathe Fire OFF" }, if self.player_breathe_fire { "Close menu & hold F on foot to breathe flame streams!" } else { "Dragon breath disabled." }, Duration::from_secs(4), self.player_breathe_fire);
            }
            Action::ToggleGhostRider => {
                self.player_ghost_rider = !self.player_ghost_rider;
                self.sync_hook_loops();
                self.push_toast("Superpowers", if self.player_ghost_rider { "GHOST RIDER ON!" } else { "Ghost Rider OFF" }, if self.player_ghost_rider { "Flaming player aura & blazing vehicle wheel trail active!" } else { "Flames extinguished." }, Duration::from_secs(4), self.player_ghost_rider);
            }
            Action::TogglePlayerForcefield => {
                self.player_forcefield = !self.player_forcefield;
                self.sync_hook_loops();
                self.push_toast("Superpowers", if self.player_forcefield { "Forcefield ON" } else { "Forcefield OFF" }, if self.player_forcefield { "Repelling all nearby NPCs & vehicles radially outward!" } else { "Forcefield deactivated." }, Duration::from_secs(3), self.player_forcefield);
            }
            Action::AdjustPlayerScale => {
                self.player_scale = ((self.player_scale + step_dir as f32 * 0.05) * 20.0).round() / 20.0;
                self.player_scale = self.player_scale.clamp(0.45, 2.00);
                let _ = hook::enqueue(MainThreadCmd::SetPlayerScale(self.player_scale));
            }
            Action::AdjustPlayerAlpha => {
                self.player_alpha = (self.player_alpha as i32 + step_dir * 15).clamp(0, 255) as u8;
                let _ = hook::enqueue(MainThreadCmd::SetPlayerAlpha(self.player_alpha));
            }
            Action::IgniteSelfOrNearby(nearby) => {
                if hook::enqueue(MainThreadCmd::IgniteSelfOrNearby { nearby }) {
                    self.push_toast("Superpowers", "IGNITE!", if nearby { "Ignited nearby NPCs within 32m!" } else { "Ignited player flame burst!" }, Duration::from_secs(3), true);
                }
            }
            Action::SkyLaunchParachute => {
                if hook::enqueue(MainThreadCmd::SkyLaunchParachute) {
                    self.push_toast("Skydiving", "SKY LAUNCH!", "Warped +180m high with forward glide velocity!", Duration::from_secs(3), true);
                }
            }
            Action::ToggleParachuteGlide => {
                self.player_parachute_glide = !self.player_parachute_glide;
                self.sync_hook_loops();
                self.push_toast("Skydiving", if self.player_parachute_glide { "Parachute Glide ON" } else { "Parachute Glide OFF" }, if self.player_parachute_glide { "Controlled aerodynamic glide while airborne (W speeds up)!" } else { "Freefall physics restored." }, Duration::from_secs(3), false);
            }
            Action::ToggleScubaDive => {
                self.player_scuba_dive = !self.player_scuba_dive;
                self.sync_hook_loops();
                self.push_toast("Underwater", if self.player_scuba_dive { "Scuba Deep Dive ON" } else { "Scuba Mode OFF" }, if self.player_scuba_dive { "Infinite oxygen + hold W underwater for jet dive propulsion!" } else { "Normal diving restored." }, Duration::from_secs(3), false);
            }
            Action::ToggleEagleEye => {
                self.player_eagle_eye = !self.player_eagle_eye;
                self.sync_hook_loops();
                self.push_toast("Survival & Cores", if self.player_eagle_eye { "Infinite Eagle Eye ON" } else { "Eagle Eye Loop OFF" }, if self.player_eagle_eye { "Special Ability / Focus bar locked at 100%!" } else { "Normal special drain restored." }, Duration::from_secs(3), false);
            }
            Action::ToggleHandFlamePtfx => {
                self.player_hand_flame_ptfx = !self.player_hand_flame_ptfx;
                self.sync_hook_loops();
                self.push_toast("PTFX Trails", if self.player_hand_flame_ptfx { "Hand Flames ON" } else { "Hand Flames OFF" }, if self.player_hand_flame_ptfx { "Twin flame trails active on both hands!" } else { "Hand trails stopped." }, Duration::from_secs(3), false);
            }
            Action::MaxAllPlayerStats => {
                if hook::enqueue(MainThreadCmd::MaxAllPlayerStats) {
                    self.push_toast("Player Options", "MAX STATS", "Maxed Health, Armor, Survival Cores, Stamina, Special Bar & Combat Flags!", Duration::from_secs(4), true);
                }
            }
            Action::AdjustWardrobeSlot(slot) => {
                let idx = usize::from(slot).min(5);
                self.wardrobe_slots[idx] = ((self.wardrobe_slots[idx] as i32 + step_dir).rem_euclid(64)) as u32;
                let _ = hook::enqueue(MainThreadCmd::SetPedWardrobeSlot { slot, delta: step_dir });
            }
            Action::PlayerEmoteAction(kind) => {
                if hook::enqueue(MainThreadCmd::PlayerEmoteAction(kind)) {
                    let lbl = match kind {
                        0 => "Using nearest world scenario!",
                        1 => "Hands Up / Surrender pose!",
                        2 => "Alert / Guard stance engaged!",
                        3 => "Crouch stance engaged!",
                        4 => "Prone / Low Crawl engaged!",
                        5 => "Play Dead / Ragdoll collapse!",
                        7 => "Low Stealth Crouch engaged!",
                        8 => "Cower / Take Cover pose!",
                        _ => "Cleared tasks & stood up cleanly.",
                    };
                    self.push_toast("Animations & Stances", "LIVE Action", lbl, Duration::from_secs(3), true);
                }
            }
            Action::StripPlayerClothes => {
                if hook::enqueue(MainThreadCmd::StripPlayerClothes) {
                    self.push_toast(
                        "Wardrobe",
                        "Stripped Player Clothes",
                        "Removed wearable MetaPed layers cleanly (base body preserved)!",
                        Duration::from_secs(3),
                        true,
                    );
                }
            }
            Action::ApplyPlayerUnderwearPreset => {
                if hook::enqueue(MainThreadCmd::ApplyPlayerUnderwearPreset) {
                    self.push_toast(
                        "Wardrobe",
                        "Underwear Preset",
                        "Applied shared minimal underwear preset!",
                        Duration::from_secs(3),
                        true,
                    );
                }
            }
            Action::RestoreDefaultOutfit => {
                if hook::enqueue(MainThreadCmd::RestoreDefaultOutfit) {
                    self.push_toast(
                        "Wardrobe",
                        "Default Outfit",
                        "Restored default protagonist outfit (#000)!",
                        Duration::from_secs(3),
                        true,
                    );
                }
            }
            Action::StripNearbyNpcsClothes => {
                if hook::enqueue(MainThreadCmd::StripNearbyNpcsClothes) {
                    self.push_toast(
                        "Wardrobe (World)",
                        "Stripped Nearby NPCs",
                        "Removed wearable clothing layers from nearby NPCs (80m)!",
                        Duration::from_secs(3),
                        true,
                    );
                }
            }
            Action::ToggleStripWorldNpcs => {
                self.strip_world_npcs = !self.strip_world_npcs;
                self.sync_hook_loops();
                self.push_toast(
                    "Wardrobe (World)",
                    if self.strip_world_npcs { "World Strip ON" } else { "World Strip OFF" },
                    if self.strip_world_npcs {
                        "Continuously stripping wearable layers from nearby NPCs!"
                    } else {
                        "Stopped continuous world NPC stripping."
                    },
                    Duration::from_secs(3),
                    self.strip_world_npcs,
                );
            }
            Action::TeleportNearestPoiBlip => {
                if hook::enqueue(MainThreadCmd::TeleportToNearestPoiBlip) {
                    self.push_toast(
                        "Menyoo Teleport",
                        "Nearest Map POI",
                        "Warping safely to nearest live Map POI / Venue blip!",
                        Duration::from_secs(3),
                        true,
                    );
                }
            }
            Action::AdjustSeaLevelOffset => {
                let step = if step_dir == 0 { 2.0 } else { (step_dir as f32) * 2.0 };
                self.sea_level_offset = (self.sea_level_offset + step).clamp(-50.0, 120.0);
                let _ = hook::enqueue(MainThreadCmd::SetSeaLevelOffset(self.sea_level_offset));
            }
            Action::SetSeaLevelPreset(m) => {
                self.sea_level_offset = (m as f32).clamp(-50.0, 120.0);
                if m == 0 {
                    let _ = hook::enqueue(MainThreadCmd::ResetWaterAndSeaLevel);
                } else {
                    let _ = hook::enqueue(MainThreadCmd::SetSeaLevelOffset(self.sea_level_offset));
                }
                self.push_toast(
                    "Water & Sea Level",
                    &format!("Sea Level {:+.0} m", self.sea_level_offset),
                    "Applied global water height offset (auto-restores on Reset or unload).",
                    Duration::from_secs(3),
                    true,
                );
            }
            Action::CycleWaterSeaState => {
                const STATES: [(&str, i32); 6] = [
                    ("Default", -1),
                    ("Calm", 0),
                    ("Light", 2),
                    ("Choppy", 5),
                    ("Storm", 8),
                    ("Hurricane", 12),
                ];
                let d = if step_dir == 0 { 1 } else { step_dir };
                self.water_sea_state_idx =
                    ((self.water_sea_state_idx as i32 + d).rem_euclid(STATES.len() as i32))
                        as usize;
                let (lbl, val) = STATES[self.water_sea_state_idx];
                let _ = hook::enqueue(MainThreadCmd::SetWaterSeaState(val));
                self.push_toast(
                    "Water & Sea Level",
                    &format!("Waves: {lbl}"),
                    &format!("Ocean sea-state override = {val}"),
                    Duration::from_secs(2),
                    false,
                );
            }
            Action::ResetWaterAndSeaLevel => {
                self.sea_level_offset = 0.0;
                self.water_sea_state_idx = 0;
                let _ = hook::enqueue(MainThreadCmd::ResetWaterAndSeaLevel);
                self.push_toast(
                    "Water & Sea Level",
                    "Water Restored",
                    "Restored original water quad heights and default ocean wave state!",
                    Duration::from_secs(3),
                    true,
                );
            }
            Action::ToggleGravityGun => {
                self.gravity_gun_mode = !self.gravity_gun_mode;
                hook::set_gravity_gun_params(
                    self.gravity_gun_dist,
                    self.gravity_gun_force,
                    self.gravity_gun_include_props,
                );
                self.sync_hook_loops();
                self.push_toast(
                    "Gravity Gun",
                    if self.gravity_gun_mode { "Gravity Gun ON" } else { "Gravity Gun OFF" },
                    if self.gravity_gun_mode {
                        "Hold Aim (RMB/LT) to levitate targets; press Fire (LMB/RT) to blast!"
                    } else {
                        "Gravity Gun disabled."
                    },
                    Duration::from_secs(3),
                    self.gravity_gun_mode,
                );
            }
            Action::AdjustGravityGunDist => {
                let d = if step_dir == 0 { 1.0 } else { step_dir as f32 };
                self.gravity_gun_dist = (self.gravity_gun_dist + d * 0.5).clamp(4.0, 25.0);
                self.cfg.gravity_gun_dist = self.gravity_gun_dist;
                hook::set_gravity_gun_params(
                    self.gravity_gun_dist,
                    self.gravity_gun_force,
                    self.gravity_gun_include_props,
                );
            }
            Action::AdjustGravityGunForce => {
                let d = if step_dir == 0 { 1.0 } else { step_dir as f32 };
                self.gravity_gun_force = (self.gravity_gun_force + d * 5.0).clamp(25.0, 150.0);
                self.cfg.gravity_gun_force = self.gravity_gun_force;
                hook::set_gravity_gun_params(
                    self.gravity_gun_dist,
                    self.gravity_gun_force,
                    self.gravity_gun_include_props,
                );
            }
            Action::ToggleGravityGunProps => {
                self.gravity_gun_include_props = !self.gravity_gun_include_props;
                self.cfg.gravity_gun_include_props = self.gravity_gun_include_props;
                hook::set_gravity_gun_params(
                    self.gravity_gun_dist,
                    self.gravity_gun_force,
                    self.gravity_gun_include_props,
                );
            }
            Action::ToggleCarLaunchGun => {
                self.car_launch_gun_mode = !self.car_launch_gun_mode;
                hook::set_car_launch_params(self.car_launch_speed, self.car_launch_random, 0);
                self.sync_hook_loops();
                self.push_toast(
                    "Vehicle Launch Gun",
                    if self.car_launch_gun_mode { "Car Launch Gun ON" } else { "Car Launch Gun OFF" },
                    if self.car_launch_gun_mode {
                        "Fire (LMB/RT) on foot to blast vehicles along your aim ray (max 10 ring)!"
                    } else {
                        "Vehicle Launch Gun disabled."
                    },
                    Duration::from_secs(3),
                    self.car_launch_gun_mode,
                );
            }
            Action::AdjustCarLaunchSpeed => {
                let d = if step_dir == 0 { 1.0 } else { step_dir as f32 };
                self.car_launch_speed = (self.car_launch_speed + d * 5.0).clamp(40.0, 150.0);
                self.cfg.car_launch_speed = self.car_launch_speed;
                hook::set_car_launch_params(self.car_launch_speed, self.car_launch_random, 0);
            }
            Action::ToggleCarLaunchRandom => {
                self.car_launch_random = !self.car_launch_random;
                self.cfg.car_launch_random = self.car_launch_random;
                hook::set_car_launch_params(self.car_launch_speed, self.car_launch_random, 0);
            }
            Action::ClearLaunchedVehicles => {
                let _ = hook::enqueue(MainThreadCmd::ClearLaunchedVehicles);
                self.push_toast(
                    "Vehicle Launch Gun",
                    "Cleared Launched Cars",
                    "Destroyed all tracked vehicles in the launcher FIFO ring.",
                    Duration::from_secs(2),
                    false,
                );
            }
            Action::ToggleZombieApocalypse => {
                self.zombie_apocalypse_mode = !self.zombie_apocalypse_mode;
                self.sync_hook_loops();
                self.push_toast(
                    "Zombie Apocalypse",
                    if self.zombie_apocalypse_mode { "ZOMBIE OUTBREAK ON!" } else { "Zombie Mode OFF" },
                    if self.zombie_apocalypse_mode {
                        "Cops disabled — nearby NPCs are turning into hostile bare-handed zombies!"
                    } else {
                        "Outbreak halted and normal police behavior restored."
                    },
                    Duration::from_secs(3),
                    self.zombie_apocalypse_mode,
                );
            }
            Action::SpawnZombieHorde => {
                if hook::enqueue(MainThreadCmd::SpawnZombieHorde(5)) {
                    self.push_toast(
                        "Zombie Apocalypse",
                        "Zombie Horde (5)",
                        "Spawning 5 hostile bare-handed melee zombies around you!",
                        Duration::from_secs(3),
                        true,
                    );
                }
            }
            Action::ClearZombieHorde => {
                let _ = hook::enqueue(MainThreadCmd::ClearZombieHorde);
                self.push_toast(
                    "Zombie Apocalypse",
                    "Cleared Zombie Horde",
                    "Removed spawned horde zombies and reset conversion tracking.",
                    Duration::from_secs(2),
                    false,
                );
            }
            Action::ClearAnimalSearch => {
                self.animal_search.clear();
                self.rebuild_animal_filter();
                self.current_op = 0;
                self.clamp_selection(true);
            }
            Action::BecomeAnimalSkin(idx) => {
                if let Some(p) = self.live_peds.get(idx).cloned() {
                    let aq = is_aquatic_animal_name(&p.display_name, &p.model_name);
                    if hook::enqueue(MainThreadCmd::BecomeAnimalSkin {
                        hash64: p.hash64,
                        aquatic: aq,
                    }) {
                        self.active_skin_label = p.display_name.clone();
                        self.push_toast(
                            "Play As Animals",
                            &truncate_menu_label(&p.display_name, 26),
                            if aq {
                                "Swapping into aquatic animal (auto-godmode enabled; use Teleport to Deep Ocean!)."
                            } else {
                                "Streaming & swapping into playable animal model!"
                            },
                            Duration::from_secs(4),
                            true,
                        );
                    }
                }
            }
            Action::RandomizePedVariation => {
                if hook::enqueue(MainThreadCmd::RandomizePedVariation) {
                    self.push_toast(
                        "Play As Animals",
                        "Variation Randomized",
                        "Applied native SET_PED_RANDOM_VARIATION for new fur/scale/feather look!",
                        Duration::from_secs(2),
                        false,
                    );
                }
            }
            Action::TeleportToOcean => {
                let pos = [2650.0, -2200.0, 1.0];
                if hook::enqueue(MainThreadCmd::Teleport(pos)) {
                    self.push_toast(
                        "Play As Animals",
                        "Deep Ocean Offshore",
                        "Warped straight into open ocean water (2650, -2200, 1.0)!",
                        Duration::from_secs(3),
                        true,
                    );
                }
            }
            Action::ToggleBirdFlightBoost => {
                self.bird_flight_boost = !self.bird_flight_boost;
                self.sync_hook_loops();
                self.push_toast(
                    "Play As Animals",
                    if self.bird_flight_boost { "Bird Flight Boost ON" } else { "Bird Flight Boost OFF" },
                    if self.bird_flight_boost {
                        "Hold Spacebar / Jump on foot to take off & glide upward!"
                    } else {
                        "Bird flight velocity boost disabled."
                    },
                    Duration::from_secs(3),
                    self.bird_flight_boost,
                );
            }
            Action::TogglePermanentSkin => {
                self.permanent_skin_enabled = !self.permanent_skin_enabled;
                if self.permanent_skin_enabled && self.permanent_skin_hash64 == 0 {
                    let w3 = hook::wave3_status();
                    if w3.current_skin_hash64 != 0 {
                        self.permanent_skin_hash64 = w3.current_skin_hash64;
                    }
                }
                self.cfg.permanent_skin_enabled = self.permanent_skin_enabled;
                self.cfg.permanent_skin_hash64 = self.permanent_skin_hash64;
                let _ = hook::enqueue(MainThreadCmd::SetPermanentSkin {
                    enabled: self.permanent_skin_enabled,
                    hash64: self.permanent_skin_hash64,
                    cutscene_hook: true,
                });
                self.sync_hook_loops();
                let _ = self.cfg.save(&self.stuff_dir);
                self.push_toast(
                    "Permanent Skin",
                    if self.permanent_skin_enabled { "Override ON (Cutscenes)" } else { "Override OFF" },
                    if self.permanent_skin_enabled {
                        "Skin pinned across gameplay, respawns & cutscene factory spawns!"
                    } else {
                        "Permanent skin watchdog & cutscene hook disabled cleanly."
                    },
                    Duration::from_secs(3),
                    self.permanent_skin_enabled,
                );
            }
            Action::LockCurrentSkinPermanently => {
                let cur_h = hook::wave3_status().current_skin_hash64;
                self.permanent_skin_enabled = true;
                if cur_h != 0 {
                    self.permanent_skin_hash64 = cur_h;
                }
                self.cfg.permanent_skin_enabled = true;
                self.cfg.permanent_skin_hash64 = self.permanent_skin_hash64;
                let _ = hook::enqueue(MainThreadCmd::SetPermanentSkin {
                    enabled: true,
                    hash64: self.permanent_skin_hash64,
                    cutscene_hook: true,
                });
                self.sync_hook_loops();
                let _ = self.cfg.save(&self.stuff_dir);
                self.push_toast(
                    "Permanent Skin",
                    "Current Skin Locked!",
                    "Locked active skin permanently (Layer 1 watchdog + Layer 2 cutscene redirect).",
                    Duration::from_secs(3),
                    true,
                );
            }
            Action::ClearPermanentSkin => {
                self.permanent_skin_enabled = false;
                self.permanent_skin_hash64 = 0;
                self.cfg.permanent_skin_enabled = false;
                self.cfg.permanent_skin_hash64 = 0;
                self.active_skin_label = "Original Story Character".into();
                let _ = hook::enqueue(MainThreadCmd::ClearPermanentSkinAndRestore);
                self.sync_hook_loops();
                let _ = self.cfg.save(&self.stuff_dir);
                self.push_toast(
                    "Permanent Skin",
                    "Cleared & Restored",
                    "Unhooked cutscene redirect & restoring original Story Mode protagonist!",
                    Duration::from_secs(3),
                    true,
                );
            }
            Action::InspectPedParts(nearest_npc) => {
                if hook::enqueue(MainThreadCmd::InspectEquippedMetaPedParts { nearest_npc }) {
                    self.push_toast(
                        "Wardrobe Part Saver",
                        if nearest_npc { "Inspecting Nearest NPC" } else { "Inspecting Player" },
                        "Reading live equipped MetaPed clothing & hair parts...",
                        Duration::from_secs(2),
                        false,
                    );
                }
            }
            Action::CopyAllInspectedParts => {
                let (mp_type, parts) = hook::inspected_metaped_parts();
                if parts.is_empty() {
                    self.push_toast(
                        "Wardrobe Part Saver",
                        "Nothing Inspected",
                        "Click 'Inspect Current Ped Clothes' or 'Copy Nearest NPC's Clothes' first!",
                        Duration::from_secs(3),
                        false,
                    );
                } else {
                    let n = parts.len();
                    self.part_clipboard_mp_type = mp_type;
                    self.part_clipboard = parts;
                    self.push_toast(
                        "Wardrobe Part Saver",
                        &format!("Copied {n} Parts"),
                        "Switch skins or walk to an NPC and press Apply Clipboard!",
                        Duration::from_secs(3),
                        true,
                    );
                }
            }
            Action::TogglePartClickMode => {
                self.part_click_remove_mode = !self.part_click_remove_mode;
            }
            Action::InteractInspectedPart(idx) => {
                let (mp_type, inspected) = hook::inspected_metaped_parts();
                if let Some(&part) = inspected.get(idx) {
                    if self.part_click_remove_mode {
                        let _ = hook::enqueue(MainThreadCmd::RemoveMetaPedCategory {
                            cat_hash: part.category_hash,
                            nearest_npc: false,
                        });
                        self.push_toast(
                            "Wardrobe Part Saver",
                            "Removed Category",
                            &format!("Removed MetaPed category 0x{:08X} from player!", part.category_hash),
                            Duration::from_secs(2),
                            false,
                        );
                    } else {
                        self.part_clipboard_mp_type = mp_type;
                        self.part_clipboard = vec![part];
                        self.push_toast(
                            "Wardrobe Part Saver",
                            "Copied Single Part",
                            &format!("Copied item 0x{:08X} to clipboard (ready to Apply!).", part.item_hash),
                            Duration::from_secs(2),
                            true,
                        );
                    }
                }
            }
            Action::ApplyClipboardParts(nearest_npc) => {
                if self.part_clipboard.is_empty() {
                    // Convenience: fall back to currently inspected parts if clipboard is empty!
                    let (mp_type, inspected) = hook::inspected_metaped_parts();
                    if !inspected.is_empty() {
                        self.part_clipboard_mp_type = mp_type;
                        self.part_clipboard = inspected;
                    }
                }
                if self.part_clipboard.is_empty() {
                    self.push_toast(
                        "Wardrobe Transfer",
                        "Clipboard Empty",
                        "Inspect & Copy clothes from a ped first!",
                        Duration::from_secs(3),
                        false,
                    );
                } else {
                    let n = self.part_clipboard.len();
                    hook::enqueue_metaped_item_batch(&self.part_clipboard, nearest_npc);
                    self.push_toast(
                        "Wardrobe Transfer",
                        if nearest_npc { "Dressing Nearest NPC" } else { "Applying Parts" },
                        &format!("Streaming & equipping {n} clothing parts (skeleton-safe)!"),
                        Duration::from_secs(3),
                        true,
                    );
                }
            }
            Action::ApplySavedPartPreset(idx) => {
                if let Some(preset) = self.saved_part_presets.get(idx).cloned() {
                    let n = preset.parts.len();
                    self.part_clipboard_mp_type = preset.mp_type;
                    self.part_clipboard = preset.parts.clone();
                    hook::enqueue_metaped_item_batch(&preset.parts, self.wardrobe_target_npc);
                    self.push_toast(
                        "Saved Part Preset",
                        &truncate_menu_label(&preset.name, 24),
                        &format!("Equipping {n} saved clothing parts cleanly!"),
                        Duration::from_secs(3),
                        true,
                    );
                }
            }
            Action::CycleWardrobeItemSlot => {
                let d = if step_dir == 0 { 1 } else { step_dir };
                self.wardrobe_item_slot_idx =
                    ((self.wardrobe_item_slot_idx as i32 + d).rem_euclid(19)) as usize;
                self.rebuild_wardrobe_item_filter();
            }
            Action::ClearWardrobeItemSearch => {
                self.wardrobe_item_search.clear();
                self.rebuild_wardrobe_item_filter();
                self.current_op = 0;
                self.clamp_selection(true);
            }
            Action::ToggleWardrobeTargetNpc => {
                self.wardrobe_target_npc = !self.wardrobe_target_npc;
            }
            Action::RemoveActiveWardrobeSlot => {
                // Find category hash from any catalog item in the currently selected slot.
                if let Some(&first_idx) = self.filtered_wardrobe_item_indices.first()
                    && let Some(it) = self.wardrobe_items_catalog.get(first_idx)
                    && it.cat_hash != 0
                {
                    let _ = hook::enqueue(MainThreadCmd::RemoveMetaPedCategory {
                        cat_hash: it.cat_hash,
                        nearest_npc: self.wardrobe_target_npc,
                    });
                    self.push_toast(
                        "Wardrobe",
                        "Removed Slot",
                        &format!("Removed [{}] category (0x{:08X})!", it.slot, it.cat_hash),
                        Duration::from_secs(2),
                        false,
                    );
                }
            }
            Action::EquipWardrobeCatalogItem(idx) => {
                if let Some(it) = self.wardrobe_items_catalog.get(idx).cloned() {
                    let _ = hook::enqueue(MainThreadCmd::EquipMetaPedItem {
                        item_hash: it.item_hash,
                        var_hash: 0,
                        nearest_npc: self.wardrobe_target_npc,
                    });
                    self.push_toast(
                        "Wardrobe Equip",
                        &truncate_menu_label(&it.name, 26),
                        &format!(
                            "Streaming & equipping [{}] onto {}!",
                            it.slot,
                            if self.wardrobe_target_npc { "Nearest NPC" } else { "Player" }
                        ),
                        Duration::from_secs(3),
                        true,
                    );
                }
            }
            Action::CycleAnimCategory => {
                let len = self.anim_categories.len().max(1) as i32;
                let d = if step_dir == 0 { 1 } else { step_dir };
                self.anim_category_idx =
                    ((self.anim_category_idx as i32 + d).rem_euclid(len)) as usize;
                self.rebuild_anim_filter();
            }
            Action::ClearAnimSearch => {
                self.anim_search.clear();
                self.rebuild_anim_filter();
                self.current_op = 0;
                self.clamp_selection(true);
            }
            Action::ToggleAnimLooped => self.anim_looped = !self.anim_looped,
            Action::ToggleAnimUpperBody => self.anim_upper_body = !self.anim_upper_body,
            Action::ToggleAnimHoldLast => self.anim_hold_last = !self.anim_hold_last,
            Action::ToggleAnimTargetNpc => self.anim_target_npc = !self.anim_target_npc,
            Action::PlayCatalogAnim(idx) => {
                if let Some(a) = self.anim_catalog.get(idx).cloned() {
                    let _ = hook::enqueue(MainThreadCmd::PlayScriptedAnim {
                        dict_hash: a.dict_hash,
                        clip_hash: a.clip_hash,
                        looped: self.anim_looped,
                        upper_body: self.anim_upper_body,
                        hold_last: self.anim_hold_last,
                        nearest_npc: self.anim_target_npc,
                    });
                    self.push_toast(
                        "Animation Player",
                        &truncate_menu_label(&a.name, 26),
                        &format!(
                            "Streaming & playing [{}] on {}!",
                            a.category,
                            if self.anim_target_npc { "Nearest NPC" } else { "Player" }
                        ),
                        Duration::from_secs(3),
                        true,
                    );
                }
            }
            Action::StopCatalogAnim(immediate) => {
                let _ = hook::enqueue(MainThreadCmd::StopScriptedAnim {
                    nearest_npc: self.anim_target_npc,
                    immediate,
                });
                self.push_toast(
                    "Animation Player",
                    "Animation Stopped",
                    if immediate {
                        "Cleared Primary & Secondary animation tasks immediately!"
                    } else {
                        "Cleared Primary & Secondary animation tasks smoothly!"
                    },
                    Duration::from_secs(2),
                    false,
                );
            }
            Action::SnapVehicleThumbnail => {
                let cur_veh = self.world.current_veh_ptr;
                let hash = if cur_veh > 0x10000
                    && let Some(mi) = trainer::safe_read::<u64>((cur_veh + 0x20) as usize)
                    && mi > 0x10000
                {
                    trainer::safe_read::<u64>((mi + 0x60) as usize).unwrap_or(0)
                } else {
                    0
                };
                let slug = self
                    .live_vehicles
                    .iter()
                    .find(|v| hash != 0 && v.hash64 == hash)
                    .map(|v| slugify(&v.name))
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| {
                        if hash != 0 {
                            format!("{hash:016x}")
                        } else {
                            "live_vehicle_snap".into()
                        }
                    });
                let dst = self
                    .stuff_dir
                    .join("Previews")
                    .join("vehicles")
                    .join(format!("{slug}.png"));
                super::gpu::request_preview_snap(dst);
                self.push_toast(
                    "Vehicle Thumbnail",
                    "320x180 PNG Saved",
                    &format!("Captured Previews/vehicles/{slug}.png (toggle Show Previews in Settings)!"),
                    Duration::from_secs(4),
                    true,
                );
            }
            Action::RestrainNearestPed => {
                if hook::enqueue(MainThreadCmd::RestrainNearestPed) {
                    self.push_toast("Tactical Actions", "Restrained NPC", "Forced nearest NPC into surrender & locked in place!", Duration::from_secs(3), true);
                }
            }
            Action::ToggleCarryNearestPed => {
                if hook::enqueue(MainThreadCmd::ToggleCarryNearestPed) {
                    self.push_toast("Tactical Actions", "Body Carry", "Toggled carrying nearest NPC on shoulder!", Duration::from_secs(3), true);
                }
            }
            Action::SummonPetCompanion => {
                if self.live_peds.is_empty() {
                    self.rescan_live_peds(false);
                }
                let h = self.live_peds.first().map_or(0, |p| p.hash64);
                if hook::enqueue(MainThreadCmd::SummonPetCompanion { ped_hash64: h }) {
                    self.sync_hook_loops();
                    self.push_toast("Pet Companion", "Summoned!", "Summoned an invincible tamed companion ped to follow you!", Duration::from_secs(3), true);
                }
            }
            Action::ToggleRideNearestPed => {
                if hook::enqueue(MainThreadCmd::ToggleRideNearestPed) {
                    self.push_toast("AnimalRiding", "Mount / Dismount", "Toggled riding nearest ped (steer with WASD + Shift + Space)!", Duration::from_secs(4), true);
                }
            }
            Action::WarpToNearestTrain => {
                if hook::enqueue(MainThreadCmd::WarpToNearestTrain) {
                    self.push_toast("Rail Transport", "Warp To Train", "Scanned Metro rail pool & warped aboard nearest train/vehicle!", Duration::from_secs(3), true);
                }
            }
            Action::ToggleVehNeonChannel(ch) => {
                let idx = ch.min(3);
                self.veh_neon_channels[idx] = !self.veh_neon_channels[idx];
                self.veh_neon_enabled = self.veh_neon_channels.iter().any(|&b| b);
                let _ = hook::enqueue(MainThreadCmd::SetVehicleNeonChannels(self.veh_neon_channels));
                if self.veh_neon_enabled {
                    let _ = hook::enqueue(MainThreadCmd::SetVehicleNeonRgb(self.veh_neon_rgb));
                }
            }
            Action::ToggleVehExtra(extra_id) => {
                let bit = 1u32 << extra_id.min(31);
                let next_on = (self.veh_extras_mask & bit) == 0;
                if next_on {
                    self.veh_extras_mask |= bit;
                } else {
                    self.veh_extras_mask &= !bit;
                }
                let _ = hook::enqueue(MainThreadCmd::SetVehicleExtra { extra_id, enable: next_on });
                self.push_toast("Vehicle Extras", &format!("Extra #{extra_id}"), if next_on { "Installed / Enabled" } else { "Removed / Cleared" }, Duration::from_secs(2), next_on);
            }
            Action::AdjustVehGravity => {
                self.veh_gravity_idx = ((self.veh_gravity_idx as i32 + step_dir).rem_euclid(VEH_GRAVITY_PRESETS.len() as i32)) as usize;
                let (g, lbl) = VEH_GRAVITY_PRESETS[self.veh_gravity_idx];
                let _ = hook::enqueue(MainThreadCmd::SetVehicleGravityFloat(g));
                self.push_toast("Vehicle Physics", "Native Gravity", lbl, Duration::from_secs(2), false);
            }
            Action::AdjustVehMaxSpeed => {
                self.veh_max_speed = (self.veh_max_speed + step_dir as f32 * 10.0).clamp(20.0, 220.0);
                self.sync_hook_loops();
            }
            Action::AdjustVehSlamZ => {
                self.veh_slam_z = ((self.veh_slam_z + step_dir as f32 * 0.05) * 20.0).round() / 20.0;
                self.veh_slam_z = self.veh_slam_z.clamp(-0.35, 0.35);
                self.sync_hook_loops();
            }
            Action::ToggleVehSlipstream => {
                self.veh_slipstream = !self.veh_slipstream;
                self.sync_hook_loops();
                self.push_toast("Vehicle Handling", if self.veh_slipstream { "Slipstream ON" } else { "Slipstream OFF" }, if self.veh_slipstream { "Auto nitro surge when drafting closely behind traffic!" } else { "Slipstream disabled." }, Duration::from_secs(3), false);
            }
            Action::ToggleVehWheelFirePtfx => {
                self.veh_wheel_fire_ptfx = !self.veh_wheel_fire_ptfx;
                self.sync_hook_loops();
                self.push_toast("PTFX Trails", if self.veh_wheel_fire_ptfx { "Wheel Trails ON" } else { "Wheel Trails OFF" }, if self.veh_wheel_fire_ptfx { "Streaming rear wheel fire/steam trails while driving!" } else { "Wheel trails stopped." }, Duration::from_secs(3), false);
            }
            Action::ToggleVehTowMagnet => {
                if hook::enqueue(MainThreadCmd::ToggleVehicleTowMagnet) {
                    self.push_toast("Tow / Winch", "Tow Magnet", "Toggled magnetic tow hook on nearest vehicle behind you!", Duration::from_secs(3), true);
                }
            }
            Action::ToggleVehLockState => {
                self.veh_locked = !self.veh_locked;
                let _ = hook::enqueue(MainThreadCmd::SetVehicleLockState(self.veh_locked));
                self.push_toast("Vehicle Security", if self.veh_locked { "Doors Locked" } else { "High-Security Unlocked!" }, if self.veh_locked { "Locked vehicle doors via veh_set_lock_flag." } else { "Unlocked vehicle doors via veh_set_lock_flag!" }, Duration::from_secs(3), !self.veh_locked);
            }
            Action::ToggleVehEnginePower => {
                self.veh_engine_on = !self.veh_engine_on;
                let _ = hook::enqueue(MainThreadCmd::SetVehicleEnginePower(self.veh_engine_on));
                self.push_toast("Vehicle Engine", if self.veh_engine_on { "Engine ON" } else { "Engine OFF" }, "Called native veh_set_engine_flag_handle + bit 220!", Duration::from_secs(2), false);
            }
            Action::ToggleVehAlarm => {
                self.veh_alarm_on = !self.veh_alarm_on;
                let _ = hook::enqueue(MainThreadCmd::TriggerVehicleAlarm(self.veh_alarm_on));
            }
            Action::ToggleVehRadioMute => {
                self.veh_radio_muted = !self.veh_radio_muted;
                let _ = hook::enqueue(MainThreadCmd::SetVehicleRadioMute(self.veh_radio_muted));
            }
            Action::AdjustVehTintParam => {
                self.veh_tint_param = ((self.veh_tint_param + step_dir as f32 * 0.1) * 10.0).round() / 10.0;
                self.veh_tint_param = self.veh_tint_param.clamp(0.0, 1.0);
                let _ = hook::enqueue(MainThreadCmd::SetVehicleTintParam(self.veh_tint_param));
            }
            Action::AdjustVehAlpha => {
                self.veh_alpha = (self.veh_alpha as i32 + step_dir * 15).clamp(0, 255) as u8;
                let _ = hook::enqueue(MainThreadCmd::SetVehicleAlpha(self.veh_alpha));
            }
            Action::VehicleDoorLatch(door_idx, open) => {
                let _ = hook::enqueue(MainThreadCmd::VehicleDoorLatch { door_idx, open });
                self.push_toast("Vehicle Doors", "Door Latch", &format!("Native veh_set_door_control(door={door_idx}, open={open})!"), Duration::from_secs(2), false);
            }
            Action::IgniteVehicleEngine => {
                if hook::enqueue(MainThreadCmd::IgniteVehicleEngine) {
                    self.push_toast("Vehicle Chaos", "Engine Ignited!", "Ignited engine bay flames!", Duration::from_secs(3), true);
                }
            }
            Action::CycleExplosionTag => {
                self.explosion_tag_idx = ((self.explosion_tag_idx as i32 + step_dir).rem_euclid(EXPLOSION_TAGS.len() as i32)) as usize;
                self.sync_hook_loops();
                let (_, lbl) = EXPLOSION_TAGS[self.explosion_tag_idx];
                self.push_toast("69-Tag Ordnance", "Explosion Type", lbl, Duration::from_secs(2), false);
            }
            Action::ToggleTriggerbot => {
                self.wep_triggerbot = !self.wep_triggerbot;
                self.sync_hook_loops();
                self.push_toast("Armory", if self.wep_triggerbot { "Triggerbot ON" } else { "Triggerbot OFF" }, if self.wep_triggerbot { "Hold RMB over any hostile ped to auto-strike!" } else { "Triggerbot disabled." }, Duration::from_secs(3), self.wep_triggerbot);
            }
            Action::ToggleTranqRounds => {
                self.wep_tranq_rounds = !self.wep_tranq_rounds;
                self.sync_hook_loops();
                self.push_toast("Armory", if self.wep_tranq_rounds { "Tranq Rounds ON" } else { "Tranq Rounds OFF" }, if self.wep_tranq_rounds { "LMB knocks out & surrenders aimed NPCs non-lethally!" } else { "Standard rounds restored." }, Duration::from_secs(3), self.wep_tranq_rounds);
            }
            Action::AdjustWeaponSoot => {
                self.wep_soot = ((self.wep_soot + step_dir as f32 * 0.1) * 10.0).round() / 10.0;
                self.wep_soot = self.wep_soot.clamp(0.0, 1.0);
                let _ = hook::enqueue(MainThreadCmd::SetWeaponWearChannels { soot: self.wep_soot, dirt: self.wep_dirt, rust: self.wep_rust });
            }
            Action::AdjustWeaponDirt => {
                self.wep_dirt = ((self.wep_dirt + step_dir as f32 * 0.1) * 10.0).round() / 10.0;
                self.wep_dirt = self.wep_dirt.clamp(0.0, 1.0);
                let _ = hook::enqueue(MainThreadCmd::SetWeaponWearChannels { soot: self.wep_soot, dirt: self.wep_dirt, rust: self.wep_rust });
            }
            Action::AdjustWeaponRust => {
                self.wep_rust = ((self.wep_rust + step_dir as f32 * 0.1) * 10.0).round() / 10.0;
                self.wep_rust = self.wep_rust.clamp(0.0, 1.0);
                let _ = hook::enqueue(MainThreadCmd::SetWeaponWearChannels { soot: self.wep_soot, dirt: self.wep_dirt, rust: self.wep_rust });
            }
            Action::ScanLiveAttachments => {
                self.rescan_live_attachments(false);
            }
            Action::EquipLiveAttachment(idx) => {
                if let Some(att) = self.live_attachments.get(idx).cloned() {
                    self.last_equipped_att_hash = att.item_hash32;
                    if hook::enqueue(MainThreadCmd::EquipWeaponAttachment {
                        item_hash32: att.item_hash32,
                        cat_hash32: att.cat_hash32,
                    }) {
                        let kind = if att.is_physical_comp { "3D Physical Mount" } else { "Catalog Mod" };
                        self.push_toast("Armory", kind, &format!("Equipped {} [{}]!", att.name, att.slot_kind), Duration::from_secs(3), true);
                    }
                }
            }
            Action::RemoveLiveAttachment(idx) => {
                let target_hash = if idx == usize::MAX {
                    self.last_equipped_att_hash
                } else {
                    self.live_attachments.get(idx).map_or(0, |a| a.item_hash32)
                };
                if target_hash != 0 && hook::enqueue(MainThreadCmd::RemoveWeaponAttachment { item_hash32: target_hash }) {
                    self.push_toast("Armory", "3D Component Detached", &format!("Detached component 0x{target_hash:08X} from active weapon!"), Duration::from_secs(3), true);
                }
            }
            Action::SetWaypointAhead | Action::SetWaypointAhead500 => {
                let dist = if matches!(action, Action::SetWaypointAhead500) { 500.0 } else { 120.0 };
                if let Some(pos) = self.world.player_xyz {
                    let [fx, fy] = self.world.forward_xy.unwrap_or([0.0, 0.0]);
                    let len = fx.hypot(fy);
                    let (dx, dy) = if len > 0.01 {
                        (fx / len, fy / len)
                    } else {
                        let rad = self.world.heading_deg.to_radians();
                        (-rad.sin(), rad.cos())
                    };
                    let target = [pos[0] + dx * dist, pos[1] + dy * dist, 0.0];
                    if hook::enqueue(MainThreadCmd::SetNewWaypoint(target)) {
                        self.push_toast("Waypoint Manager", "Waypoint Set", &format!("Plotted GPS pin +{dist:.0}m ahead ({:.0}, {:.0}) — press F6 to warp!", target[0], target[1]), Duration::from_secs(3), true);
                    }
                } else {
                    self.push_toast("Waypoint Manager", "Preview", "Waiting for live player coordinates.", Duration::from_secs(3), false);
                }
            }
            Action::SetWaypointPreset(idx) => {
                if let Some((name, c)) = METRO_LOCATIONS.get(idx) {
                    if hook::enqueue(MainThreadCmd::SetNewWaypoint(*c)) {
                        self.push_toast("Waypoint Manager", "Waypoint Set", &format!("Plotted GPS route to {name} — press F6 to warp!"), Duration::from_secs(3), true);
                    }
                }
            }
            Action::SetWaypointFavourite(idx) => {
                if let Some(fav) = self.favourite_coords.get(idx).cloned() {
                    if hook::enqueue(MainThreadCmd::SetNewWaypoint(fav.coords)) {
                        self.push_toast("Waypoint Manager", "Waypoint Set", &format!("Plotted GPS route to {} — press F6 to warp!", fav.name), Duration::from_secs(3), true);
                    }
                }
            }
            Action::ClearWaypoint => {
                if hook::enqueue(MainThreadCmd::ClearWaypoint) {
                    self.push_toast("Waypoint Manager", "Waypoint Cleared", "Cleared active map/GPS waypoint.", Duration::from_secs(3), false);
                }
            }
            Action::ToggleAutoTpWaypoint => {
                self.auto_tp_waypoint = !self.auto_tp_waypoint;
                if self.auto_tp_waypoint {
                    hook::clear_auto_wp_latch();
                }
                self.sync_hook_loops();
                self.push_toast(
                    "Waypoint Manager",
                    if self.auto_tp_waypoint { "Auto-Teleport ON" } else { "Auto-Teleport OFF" },
                    if self.auto_tp_waypoint {
                        "Place any pin on the Pause Map to warp there automatically!"
                    } else {
                        "Manual waypoint teleport only (F6 or Teleport & Waypoints)."
                    },
                    Duration::from_secs(4),
                    self.auto_tp_waypoint,
                );
            }
            Action::ToggleWaypointHotkey => {
                self.waypoint_hotkey_f6 = !self.waypoint_hotkey_f6;
                self.push_toast(
                    "Waypoint Manager",
                    if self.waypoint_hotkey_f6 { "F6 Hotkey ON" } else { "F6 Hotkey OFF" },
                    if self.waypoint_hotkey_f6 {
                        "F6 = Teleport To Waypoint | Shift+F6 = Open Waypoint Manager"
                    } else {
                        "Disabled F6 / Shift+F6 waypoint hotkeys."
                    },
                    Duration::from_secs(3),
                    self.waypoint_hotkey_f6,
                );
            }
            Action::ScanLiveOutfits => {
                self.rescan_live_outfits(false);
            }
            Action::ApplyLiveOutfit(idx) => {
                if let Some(o) = self.live_outfits.get(idx).cloned() {
                    self.active_outfit_idx = idx;
                    if hook::enqueue(MainThreadCmd::ApplyPedOutfitHandle(o.handle)) {
                        self.push_toast("Wardrobe", "MetaPed Outfit", &format!("Applied {} (0x{:08X})!", o.name, o.handle), Duration::from_secs(3), true);
                    }
                }
            }
            Action::CycleLiveOutfit => {
                if !self.live_outfits.is_empty() {
                    let len = self.live_outfits.len() as i32;
                    self.active_outfit_idx = ((self.active_outfit_idx as i32 + step_dir).rem_euclid(len)) as usize;
                    let o = self.live_outfits[self.active_outfit_idx].clone();
                    let _ = hook::enqueue(MainThreadCmd::ApplyPedOutfitHandle(o.handle));
                }
            }
            Action::ClearOutfitSearch => {
                self.outfit_search.clear();
                self.rebuild_outfit_filter();
                self.current_op = 0;
                self.clamp_selection(true);
            }
            Action::BecomePlayerSkin(idx) => {
                if let Some(p) = self.live_peds.get(idx).cloned() {
                    if self.permanent_skin_enabled {
                        self.permanent_skin_hash64 = p.hash64;
                        self.cfg.permanent_skin_hash64 = p.hash64;
                        let _ = hook::enqueue(MainThreadCmd::SetPermanentSkin {
                            enabled: true,
                            hash64: p.hash64,
                            cutscene_hook: true,
                        });
                    }
                    if hook::enqueue(MainThreadCmd::SetPlayerSkinHash64(p.hash64)) {
                        self.active_skin_label = p.name.clone();
                        self.push_toast(
                            "Skin Changer",
                            "Swapping Player Skin",
                            &format!("Becoming {} (0x{:016X}) — outfits auto-refresh after swap!", p.name, p.hash64),
                            Duration::from_secs(4),
                            true,
                        );
                    }
                }
            }
            Action::RestoreOriginalSkin => {
                let cmd = if self.permanent_skin_enabled || self.permanent_skin_hash64 != 0 {
                    self.permanent_skin_enabled = false;
                    self.permanent_skin_hash64 = 0;
                    self.cfg.permanent_skin_enabled = false;
                    self.cfg.permanent_skin_hash64 = 0;
                    self.sync_hook_loops();
                    MainThreadCmd::ClearPermanentSkinAndRestore
                } else {
                    MainThreadCmd::RestoreOriginalPlayerSkin
                };
                if hook::enqueue(cmd) {
                    self.active_skin_label = "Original Story Character".into();
                    self.push_toast(
                        "Skin Changer",
                        "Restoring Original Skin",
                        "Swapping back to your original Story Mode character!",
                        Duration::from_secs(3),
                        true,
                    );
                }
            }
            Action::CycleSkinFilter => {
                self.skin_filter_idx = ((self.skin_filter_idx as i32 + step_dir)
                    .rem_euclid(PED_CATEGORY_FILTERS.len() as i32)) as usize;
                self.rebuild_skin_filter();
                self.clamp_selection(true);
            }
            Action::ClearSkinSearch => {
                self.skin_search.clear();
                self.rebuild_skin_filter();
                self.current_op = 0;
                self.clamp_selection(true);
            }
            Action::AdjustBodyFat => {
                self.body_fat = ((self.body_fat + step_dir as f32 * 0.10) * 20.0).round() / 20.0;
                self.body_fat = self.body_fat.clamp(-1.50, 2.00);
                let _ = hook::enqueue(MainThreadCmd::ApplyBodyFatMuscle {
                    fat: self.body_fat,
                    muscle: self.body_muscle,
                });
            }
            Action::AdjustBodyMuscle => {
                self.body_muscle = ((self.body_muscle + step_dir as f32 * 0.10) * 20.0).round() / 20.0;
                self.body_muscle = self.body_muscle.clamp(-0.50, 2.00);
                let _ = hook::enqueue(MainThreadCmd::ApplyBodyFatMuscle {
                    fat: self.body_fat,
                    muscle: self.body_muscle,
                });
            }
            Action::AdjustBodyPhysiqueScale => {
                self.body_physique_scale =
                    ((self.body_physique_scale + step_dir as f32 * 0.05) * 20.0).round() / 20.0;
                self.body_physique_scale = self.body_physique_scale.clamp(0.50, 2.00);
                let _ = hook::enqueue(MainThreadCmd::SetPedPhysiqueScale(self.body_physique_scale));
            }
            Action::ToggleLockPhysique => {
                self.lock_body_physique = !self.lock_body_physique;
                self.sync_hook_loops();
                self.push_toast(
                    "Body Physique",
                    if self.lock_body_physique { "Physique Lock ON" } else { "Physique Lock OFF" },
                    if self.lock_body_physique {
                        "Fat, Muscle & Height stay locked across outfit swaps!"
                    } else {
                        "Unlocked physique auto-reapply."
                    },
                    Duration::from_secs(3),
                    self.lock_body_physique,
                );
            }
            Action::ApplyPhysiqueQuickPreset(kind) => {
                let (lbl, fat, mus, sc) = match kind {
                    0 => ("Skinny / Lean", -1.00f32, 0.00f32, 1.00f32),
                    1 => ("Athletic / Fit", -0.25, 0.75, 1.00),
                    2 => ("Shredded / Ripped", -0.75, 1.25, 1.00),
                    3 => ("Bodybuilder / Jacked", 0.20, 1.60, 1.05),
                    4 => ("Heavy / Max Fat", 1.40, 0.00, 1.00),
                    _ => ("Absolute Unit (Hulk)", 0.85, 1.75, 1.25),
                };
                self.body_fat = fat;
                self.body_muscle = mus;
                self.body_physique_scale = sc;
                let _ = hook::enqueue(MainThreadCmd::ApplyBodyFatMuscle { fat, muscle: mus });
                let _ = hook::enqueue(MainThreadCmd::SetPedPhysiqueScale(sc));
                self.push_toast(
                    "Body Physique",
                    lbl,
                    &format!("Fat {fat:+.2} | Muscle {mus:+.2} | Scale {sc:.2}x"),
                    Duration::from_secs(3),
                    true,
                );
            }
            Action::CycleNativeBodyPreset => {
                self.body_preset_idx = ((self.body_preset_idx as i32 + step_dir).rem_euclid(16)) as usize;
                let _ = hook::enqueue(MainThreadCmd::ApplyBodyPresetIdx(self.body_preset_idx));
            }
            Action::ApplyNativeBodyPreset => {
                let _ = hook::enqueue(MainThreadCmd::ApplyBodyPresetIdx(self.body_preset_idx));
                self.push_toast(
                    "Body Physique",
                    "Engine Build Preset",
                    &format!("Applied Native Body Build Preset #{}", self.body_preset_idx),
                    Duration::from_secs(3),
                    true,
                );
            }
            Action::ResetBodyPhysique => {
                self.body_fat = 0.0;
                self.body_muscle = 0.0;
                self.body_physique_scale = 1.0;
                let _ = hook::enqueue(MainThreadCmd::ResetBodyMorphs);
                self.push_toast("Body Physique", "Reset Default", "Restored Fat (0.00), Muscle (0.00) & Scale (1.00x)!", Duration::from_secs(3), false);
            }
            Action::ToggleDisableAllNpcs => {
                self.disable_all_npcs = !self.disable_all_npcs;
                self.ped_density = if self.disable_all_npcs { 0.0 } else { 1.0 };
                self.decrease_peds = self.disable_all_npcs;
                self.cfg.disable_all_npcs = self.disable_all_npcs;
                self.cfg.ped_density = self.ped_density;
                self.sync_hook_loops();
                let base = BRIDGE.title_image_base.load(Ordering::Relaxed);
                if !hook::enqueue(MainThreadCmd::SetPedDensity(self.ped_density)) {
                    let _ = trainer::direct_set_ped_density(base, &self.rvas, self.ped_density);
                }
                self.push_toast(
                    "Population",
                    if self.disable_all_npcs { "All NPCs Disabled" } else { "NPCs Restored" },
                    if self.disable_all_npcs {
                        "Ghost Town ON — 0.00x ped density & clearing nearby NPCs!"
                    } else {
                        "Restored ped density to 1.00x."
                    },
                    Duration::from_secs(3),
                    self.disable_all_npcs,
                );
            }
            Action::ToggleDisableAllTraffic => {
                self.disable_all_traffic = !self.disable_all_traffic;
                self.veh_density = if self.disable_all_traffic { 0.0 } else { 1.0 };
                self.decrease_vehs = self.disable_all_traffic;
                self.cfg.disable_all_traffic = self.disable_all_traffic;
                self.cfg.veh_density = self.veh_density;
                self.sync_hook_loops();
                let base = BRIDGE.title_image_base.load(Ordering::Relaxed);
                if !hook::enqueue(MainThreadCmd::SetVehDensity(self.veh_density)) {
                    let _ = trainer::direct_set_veh_density(base, &self.rvas, self.veh_density);
                }
                self.push_toast(
                    "Population",
                    if self.disable_all_traffic { "All Traffic Disabled" } else { "Traffic Restored" },
                    if self.disable_all_traffic {
                        "Empty Roads ON — 0.00x traffic density & clearing nearby NPC cars!"
                    } else {
                        "Restored traffic density to 1.00x."
                    },
                    Duration::from_secs(3),
                    self.disable_all_traffic,
                );
            }
            Action::AdjustLodScale => {
                self.lod_scale = ((self.lod_scale + step_dir as f32 * 0.05) * 20.0).round() / 20.0;
                self.lod_scale = self.lod_scale.clamp(0.10, 3.00);
                let _ = hook::enqueue(MainThreadCmd::SetLodScale(self.lod_scale));
            }
            Action::SetLodScalePreset(pct) => {
                self.lod_scale = (f32::from(pct) / 100.0).clamp(0.10, 3.00);
                let _ = hook::enqueue(MainThreadCmd::SetLodScale(self.lod_scale));
                self.push_toast(
                    "World LOD Scale",
                    &format!("LOD {:.2}x", self.lod_scale),
                    "Updated live engine OverrideLodscaleThisFrame!",
                    Duration::from_secs(3),
                    (self.lod_scale - 1.0).abs() > 0.01,
                );
            }
            Action::AdjustWeatherIntensity => {
                self.weather_intensity = ((self.weather_intensity + step_dir as f32 * 0.1) * 10.0).round() / 10.0;
                self.weather_intensity = self.weather_intensity.clamp(0.0, 2.0);
                let _ = hook::enqueue(MainThreadCmd::SetWeatherIntensity(self.weather_intensity));
            }
            Action::ToggleNativeNightVision => {
                self.native_nightvision = !self.native_nightvision;
                let _ = hook::enqueue(MainThreadCmd::SetNativeVisionFx { kind: 0, enable: self.native_nightvision });
                self.push_toast("Native Engine FX", if self.native_nightvision { "Night Vision ON" } else { "Night Vision OFF" }, "Called native gfx_set_nightvision_fx!", Duration::from_secs(3), self.native_nightvision);
            }
            Action::ToggleNativeThermalVision => {
                self.native_thermalvision = !self.native_thermalvision;
                let _ = hook::enqueue(MainThreadCmd::SetNativeVisionFx { kind: 1, enable: self.native_thermalvision });
                self.push_toast("Native Engine FX", if self.native_thermalvision { "Thermal FLIR ON" } else { "Thermal FLIR OFF" }, "Called native gfx_set_thermal_fx!", Duration::from_secs(3), self.native_thermalvision);
            }
            Action::LaunchFireworkShow => {
                if hook::enqueue(MainThreadCmd::LaunchFireworkShow) {
                    self.push_toast("Vice Sky Show", "FIREWORKS!", "Launched 6-burst EXP_TAG_FIREWORK (21) show above Metro!", Duration::from_secs(4), true);
                }
            }
            Action::AdjustCameraFov => {
                let base_fov = if self.cam_fov_deg <= 1.0 { 55.0 } else { self.cam_fov_deg };
                self.cam_fov_deg = (base_fov + step_dir as f32 * 5.0).clamp(35.0, 115.0);
                self.sync_hook_loops();
                let _ = hook::enqueue(MainThreadCmd::SetCameraFov(self.cam_fov_deg));
            }
            Action::ResetCameraFov => {
                self.cam_fov_deg = 0.0;
                let _ = hook::enqueue(MainThreadCmd::SetCameraFov(0.0));
                self.sync_hook_loops();
                self.push_toast("Camera FOV", "Unlocked", "Restored native Sandbox Engine dynamic camera FOV.", Duration::from_secs(3), false);
            }
            Action::SpoonerCycleAttachBone => {
                let cur = i32::from(hook::spooner_attach_bone());
                let next = (cur + step_dir).rem_euclid(SPOONER_ATTACH_BONES.len() as i32) as u8;
                let _ = hook::enqueue(MainThreadCmd::SpoonerSetAttachBone(next));
                let lbl = SPOONER_ATTACH_BONES[usize::from(next)];
                self.push_toast("Menya-Car Builder", "Attach Bone", lbl, Duration::from_secs(2), false);
            }
            Action::SpoonerAdjustSelectedAlpha => {
                self.spooner_sel_alpha = (self.spooner_sel_alpha as i32 + step_dir * 15).clamp(0, 255) as u8;
                let _ = hook::enqueue(MainThreadCmd::SpoonerSetSelectedAlpha(self.spooner_sel_alpha));
            }
            Action::SpoonerAdjustSelectedScale => {
                self.spooner_sel_scale = ((self.spooner_sel_scale + step_dir as f32 * 0.1) * 10.0).round() / 10.0;
                self.spooner_sel_scale = self.spooner_sel_scale.clamp(0.35, 3.0);
                let _ = hook::enqueue(MainThreadCmd::SpoonerSetSelectedScale(self.spooner_sel_scale));
            }
            Action::SpoonerToggleSelectedCollision => {
                self.spooner_sel_collision = !self.spooner_sel_collision;
                let _ = hook::enqueue(MainThreadCmd::SpoonerToggleSelectedCollision);
            }
            Action::SpoonerDropPortal(mode) => {
                if hook::enqueue(MainThreadCmd::SpoonerDropPortal(mode)) {
                    let msg = match mode {
                        0 => "Dropped Teleporter Portal A at your current XYZ!",
                        1 => "Dropped Portal B — walk onto either portal to warp between A & B!",
                        _ => "Cleared both Teleporter Portals.",
                    };
                    self.push_toast("Spooner Portals", "LIVE", msg, Duration::from_secs(4), mode != 2);
                }
            }
            Action::SpoonerCycleTaskSeq => {
                self.spooner_task_seq_idx = ((self.spooner_task_seq_idx as i32 + step_dir).rem_euclid(SPOONER_TASK_SEQS.len() as i32)) as usize;
                let _ = hook::enqueue(MainThreadCmd::SpoonerStartPedTaskSequence(self.spooner_task_seq_idx as u8));
                let lbl = SPOONER_TASK_SEQS[self.spooner_task_seq_idx];
                self.push_toast("Spooner Ped AI", "Task Sequence", lbl, Duration::from_secs(3), self.spooner_task_seq_idx != 0);
            }

            // --- Settings ---
            Action::ApplyTheme(idx) => {
                if let Some(theme) = THEMES.get(idx) {
                    self.cfg.apply_theme(theme);
                    self.push_toast("Menyoo Themes", "Theme Applied", theme.name, Duration::from_secs(3), false);
                }
            }
            Action::ApplyCustomTheme(idx) => {
                if let Some(name) = self.custom_themes.get(idx).cloned() {
                    if trainer::load_custom_theme(&self.stuff_dir, &name, &mut self.cfg) {
                        self.push_toast("Menyoo Themes", "Custom Theme Loaded", &name, Duration::from_secs(3), true);
                    } else {
                        sound::play(MenuSound::Error);
                    }
                }
            }
            Action::AdjustColourR(t) => {
                let c = self.colour_mut(t);
                c.r = (c.r as i32 + step_dir * 5).rem_euclid(256) as u8;
            }
            Action::AdjustColourG(t) => {
                let c = self.colour_mut(t);
                c.g = (c.g as i32 + step_dir * 5).rem_euclid(256) as u8;
            }
            Action::AdjustColourB(t) => {
                let c = self.colour_mut(t);
                c.b = (c.b as i32 + step_dir * 5).rem_euclid(256) as u8;
            }
            Action::AdjustColourA(t) => {
                let c = self.colour_mut(t);
                c.a = (c.a as i32 + step_dir * 5).rem_euclid(256) as u8;
            }
            Action::ApplyPresetColour(t, idx) => {
                if let Some((_, rgb)) = PRESET_COLOURS.get(idx) {
                    let c = self.colour_mut(t);
                    c.r = rgb[0];
                    c.g = rgb[1];
                    c.b = rgb[2];
                }
            }
            Action::ToggleRainbow => {
                self.cfg.rainbow_mode = !self.cfg.rainbow_mode;
            }
            Action::SetFont(target, font) => match target {
                FontTarget::Title => self.cfg.font_title = font,
                FontTarget::Options => self.cfg.font_options = font,
                FontTarget::Selection => self.cfg.font_selection = font,
                FontTarget::Breaks => self.cfg.font_breaks = font,
            },
            Action::AdjustMenuPosX => {
                self.cfg.menu_pos_x = (self.cfg.menu_pos_x + step_dir as f32 * 0.01).clamp(-0.055, 0.72);
            }
            Action::AdjustMenuPosY => {
                self.cfg.menu_pos_y = (self.cfg.menu_pos_y + step_dir as f32 * 0.01).clamp(-0.065, 0.55);
            }
            Action::ResetMenuPos => {
                self.cfg.menu_pos_x = 0.0;
                self.cfg.menu_pos_y = 0.0;
            }
            Action::ToggleModernUi => {
                self.cfg.modern_ui = !self.cfg.modern_ui;
                self.push_toast(
                    "Menyoo Display",
                    if self.cfg.modern_ui { "Modern Revamp UI" } else { "Classic UI" },
                    if self.cfg.modern_ui {
                        "Switched to Modern Revamp rounded-glass UI across all 16 themes!"
                    } else {
                        "Switched to Classic MenyooSP sharp-rectangle UI."
                    },
                    Duration::from_secs(2),
                    false,
                );
            }
            Action::ToggleGradients => self.cfg.gradients = !self.cfg.gradients,
            Action::ToggleTitleboxGlobe => self.cfg.titlebox_globe = !self.cfg.titlebox_globe,
            Action::ToggleThinLine => self.cfg.thin_line_over_footer = !self.cfg.thin_line_over_footer,
            Action::ToggleCentreTitle => self.cfg.centre_title = !self.cfg.centre_title,
            Action::ToggleCentreOptions => self.cfg.centre_options = !self.cfg.centre_options,
            Action::ToggleCentreBreaks => self.cfg.centre_breaks = !self.cfg.centre_breaks,
            Action::ToggleMouseSupport => self.cfg.mouse_support = !self.cfg.mouse_support,
            Action::ToggleCategoryBanners => self.cfg.category_banners = !self.cfg.category_banners,
            Action::ToggleSectionFolders => self.cfg.section_folders = !self.cfg.section_folders,
            Action::ToggleShowPreviews => {
                self.cfg.show_previews = !self.cfg.show_previews;
                self.push_toast(
                    "Menyoo Previews",
                    if self.cfg.show_previews { "PNG Cards ON" } else { "PNG Cards OFF" },
                    if self.cfg.show_previews {
                        "Showing floating PNG preview cards beside menu."
                    } else {
                        "Floating item preview cards hidden."
                    },
                    Duration::from_secs(3),
                    false,
                );
            }
            Action::SnapLivePreview => {
                let (folder, slug) = match self.current_sub {
                    SubmenuId::VehicleSpawner | SubmenuId::VehicleCustoms | SubmenuId::SavedVehicles => {
                        let cur_veh = self.world.current_veh_ptr;
                        let hash = if cur_veh > 0x10000
                            && let Some(mi) = trainer::safe_read::<u64>((cur_veh + 0x20) as usize)
                            && mi > 0x10000
                        {
                            trainer::safe_read::<u64>((mi + 0x60) as usize).unwrap_or(0)
                        } else {
                            0
                        };
                        let name_slug = self
                            .live_vehicles
                            .iter()
                            .find(|v| hash != 0 && v.hash64 == hash)
                            .map(|v| slugify(&v.name))
                            .filter(|s| !s.is_empty())
                            .unwrap_or_else(|| {
                                if hash != 0 {
                                    format!("{hash:016x}")
                                } else {
                                    "live_vehicle_snap".into()
                                }
                            });
                        ("vehicles", name_slug)
                    }
                    SubmenuId::WeaponOptions => ("weapons", "live_weapon_snap".into()),
                    SubmenuId::PedSpawner | SubmenuId::WardrobeOutfits => {
                        ("peds", format!("outfit_seed_{}", self.wardrobe_seed))
                    }
                    SubmenuId::ObjectSpooner | SubmenuId::SpoonerDatabase => ("props", "live_prop_snap".into()),
                    _ => ("vehicles", "live_snap".into()),
                };
                let dst = self
                    .stuff_dir
                    .join("Previews")
                    .join(folder)
                    .join(format!("{slug}.png"));
                super::gpu::request_preview_snap(dst);
                self.push_toast(
                    "Preview Snapper",
                    "320x180 PNG",
                    &format!("Captured Previews/{folder}/{slug}.png!"),
                    Duration::from_secs(4),
                    true,
                );
            }
            Action::ToggleQuickHotkeys => self.cfg.quick_hotkeys = !self.cfg.quick_hotkeys,
            Action::CycleOpenKey => {
                let cur = OPEN_KEYS
                    .iter()
                    .position(|&(_, vk)| vk == self.cfg.open_key_vk)
                    .unwrap_or(0);
                let next = ((cur as i32 + step_dir).rem_euclid(OPEN_KEYS.len() as i32)) as usize;
                self.cfg.open_key_vk = OPEN_KEYS[next].1;
                self.sync_bridge();
            }
            Action::RebindFreeCam(slot) => {
                if step_dir == 0 {
                    // Enter/Select: enter live "Press any key..." capture mode!
                    self.pending_rebind = Some(slot);
                    BRIDGE.awaiting_rebind.store(true, Ordering::Relaxed);
                    let label = Self::freecam_slot_name(slot);
                    self.push_toast(
                        "FreeCam Keybinds",
                        label,
                        "Press any key to bind (Esc = Cancel, Backspace = Unbind)...",
                        Duration::from_secs(4),
                        false,
                    );
                } else {
                    let cur_vk = self.freecam_vk(slot);
                    let idx = FREECAM_CYCLE_KEYS
                        .iter()
                        .position(|&k| k == cur_vk)
                        .unwrap_or(0);
                    let next = ((idx as i32 + step_dir)
                        .rem_euclid(FREECAM_CYCLE_KEYS.len() as i32)) as usize;
                    let new_vk = FREECAM_CYCLE_KEYS[next];
                    self.set_freecam_vk(slot, new_vk);
                    self.sync_bridge();
                    if self.cfg.sync_with_config {
                        let _ = self.cfg.save(&self.stuff_dir);
                    }
                }
            }
            Action::ApplyFreeCamPreset(preset) => {
                let (name, binds): (&str, [u8; 7]) = match preset {
                    1 => ("ZQSD (AZERTY)", [0x5A, 0x53, 0x51, 0x44, 0x20, 0x11, 0x10]),
                    2 => ("WASD + E/Q Vertical", [0x57, 0x53, 0x41, 0x44, 0x45, 0x51, 0x10]),
                    3 => ("Arrow Keys + PgUp/PgDn", [0x26, 0x28, 0x25, 0x27, 0x21, 0x22, 0x10]),
                    4 => ("Numpad Flight", [0x68, 0x62, 0x64, 0x66, 0x69, 0x63, 0x6B]),
                    _ => ("WASD (QWERTY)", [0x57, 0x53, 0x41, 0x44, 0x20, 0x11, 0x10]),
                };
                self.cfg.freecam_fwd_vk = binds[0];
                self.cfg.freecam_back_vk = binds[1];
                self.cfg.freecam_left_vk = binds[2];
                self.cfg.freecam_right_vk = binds[3];
                self.cfg.freecam_up_vk = binds[4];
                self.cfg.freecam_down_vk = binds[5];
                self.cfg.freecam_turbo_vk = binds[6];
                self.pending_rebind = None;
                self.sync_bridge();
                if self.cfg.sync_with_config {
                    let _ = self.cfg.save(&self.stuff_dir);
                }
                self.push_toast(
                    "FreeCam Keybinds",
                    name,
                    "Applied preset and saved to menyooConfig.ini.",
                    Duration::from_secs(3),
                    true,
                );
            }
            Action::ResetFreeCamBinds => {
                self.cfg.freecam_fwd_vk = 0x57;
                self.cfg.freecam_back_vk = 0x53;
                self.cfg.freecam_left_vk = 0x41;
                self.cfg.freecam_right_vk = 0x44;
                self.cfg.freecam_up_vk = 0x20;
                self.cfg.freecam_down_vk = 0x11;
                self.cfg.freecam_turbo_vk = 0x10;
                self.cfg.freecam_toggle_vk = 0x00;
                self.pending_rebind = None;
                self.sync_bridge();
                if self.cfg.sync_with_config {
                    let _ = self.cfg.save(&self.stuff_dir);
                }
                self.push_toast(
                    "FreeCam Keybinds",
                    "Reset",
                    "Restored WASD + Space/Ctrl + Shift defaults.",
                    Duration::from_secs(3),
                    true,
                );
            }
            Action::ToggleFirstPerson => {
                self.first_person_mode = !self.first_person_mode;
                if self.first_person_mode {
                    self.detached_cam_mode = false;
                }
                self.sync_hook_loops();
                self.push_toast(
                    "First-Person Mode",
                    if self.first_person_mode { "ON" } else { "OFF" },
                    if self.first_person_mode {
                        "Live First-Person POV active (on foot & in vehicles)!"
                    } else {
                        "Restored native third-person camera."
                    },
                    Duration::from_secs(3),
                    self.first_person_mode,
                );
            }
            Action::ToggleFpHidePed => {
                self.fp_hide_ped = !self.fp_hide_ped;
                self.sync_hook_loops();
            }
            Action::AdjustFpEyeZ => {
                self.fp_eye_z = (self.fp_eye_z + step_dir as f32 * 0.02).clamp(0.25, 1.35);
                self.sync_hook_loops();
            }
            Action::AdjustFpFwdOff => {
                self.fp_fwd_off = (self.fp_fwd_off + step_dir as f32 * 0.02).clamp(-0.35, 0.85);
                self.sync_hook_loops();
            }
            Action::AdjustFpFov => {
                self.fp_fov_deg = (self.fp_fov_deg + step_dir as f32 * 2.0).clamp(50.0, 115.0);
                self.sync_hook_loops();
            }
            Action::CycleFpVehMode => {
                self.fp_veh_mode = ((self.fp_veh_mode as i32 + step_dir).rem_euclid(3)) as u32;
                self.sync_hook_loops();
            }
            Action::ResetFirstPersonSettings => {
                self.fp_eye_z = 0.66;
                self.fp_fwd_off = 0.14;
                self.fp_fov_deg = 82.0;
                self.fp_hide_ped = true;
                self.fp_veh_mode = 0;
                self.sync_hook_loops();
                self.push_toast(
                    "First-Person Mode",
                    "Reset",
                    "Restored 82 deg FOV, +0.66m eye height & Driver Seat POV.",
                    Duration::from_secs(3),
                    false,
                );
            }
            Action::ToggleDetachedCam => {
                self.detached_cam_mode = !self.detached_cam_mode;
                if self.detached_cam_mode {
                    self.first_person_mode = false;
                    if self.freecam_enabled {
                        self.freecam_enabled = false;
                        let _ = hook::enqueue(MainThreadCmd::SetEntityFrozen(false));
                    }
                    hook::reset_detached_cam_seed();
                }
                self.sync_hook_loops();
                self.push_toast(
                    "Photo / Drone Cam",
                    if self.detached_cam_mode { "Detached ON" } else { "OFF" },
                    if self.detached_cam_mode {
                        "Camera detached! Fly freely using your FreeCam Keybinds."
                    } else {
                        "Re-attached camera to player."
                    },
                    Duration::from_secs(3),
                    self.detached_cam_mode,
                );
            }
            Action::TeleportPlayerToPhotoCam => {
                if let Some(pos) = hook::detached_cam_pos() {
                    hook::enqueue(MainThreadCmd::Teleport(pos));
                    self.push_toast(
                        "Photo / Drone Cam",
                        "Teleported!",
                        &format!("Warped player to {:.1}, {:.1}, {:.1}", pos[0], pos[1], pos[2]),
                        Duration::from_secs(3),
                        true,
                    );
                } else {
                    self.push_toast(
                        "Photo / Drone Cam",
                        "Not Active",
                        "Enable Detached Photo / Drone Cam first.",
                        Duration::from_secs(3),
                        false,
                    );
                }
            }
            Action::ToggleMayhemTraffic => {
                self.mayhem_traffic = !self.mayhem_traffic;
                self.sync_hook_loops();
                self.push_toast(
                    "Traffic Chaos",
                    if self.mayhem_traffic { "Mayhem ON!" } else { "Mayhem OFF" },
                    if self.mayhem_traffic {
                        "Nearby NPC traffic is flooring it!"
                    } else {
                        "Restored normal street traffic."
                    },
                    Duration::from_secs(3),
                    self.mayhem_traffic,
                );
            }
            Action::LaunchLookedAtVehicle => {
                hook::enqueue(MainThreadCmd::LaunchLookedAtVehicle);
                self.push_toast("Vehicle Chaos", "Launched!", "Blasted looked-at car skyward!", Duration::from_secs(2), true);
            }
            Action::ExplodeLookedAtVehicle => {
                hook::enqueue(MainThreadCmd::ExplodeLookedAtVehicle);
                self.push_toast("Vehicle Chaos", "Detonated!", "Exploded looked-at car!", Duration::from_secs(2), true);
            }
            Action::StealNearestVehicle => {
                hook::enqueue(MainThreadCmd::StealNearestVehicle);
                self.push_toast("Vehicle", "Instant Steal", "Warped into nearest vehicle driver seat!", Duration::from_secs(2), true);
            }
            Action::HulkGroundSlamNow => {
                hook::enqueue(MainThreadCmd::HulkGroundSlam);
                self.push_toast("Superpowers", "Hulk Slam!", "Unleashed 44m shockwave & perimeter blast!", Duration::from_secs(3), true);
            }
            Action::ToggleHulkSlamLoop => {
                self.hulk_slam_loop = !self.hulk_slam_loop;
                self.sync_hook_loops();
                self.push_toast(
                    "Superpowers",
                    if self.hulk_slam_loop { "Hulk Slam ON" } else { "Hulk Slam OFF" },
                    if self.hulk_slam_loop { "Press Space+E or LB+X to slam anytime!" } else { "Disabled Hulk Slam hotkey." },
                    Duration::from_secs(3),
                    self.hulk_slam_loop,
                );
            }
            Action::ToggleGrapplePull => {
                self.grapple_pull_mode = !self.grapple_pull_mode;
                self.sync_hook_loops();
                self.push_toast(
                    "Superpowers",
                    if self.grapple_pull_mode { "Grapple ON" } else { "Grapple OFF" },
                    if self.grapple_pull_mode { "Hold G or LB+RB to zip along crosshair!" } else { "Disabled Grapple Pull." },
                    Duration::from_secs(3),
                    self.grapple_pull_mode,
                );
            }
            Action::OrbitalStrikeAtCrosshair => {
                hook::enqueue(MainThreadCmd::OrbitalStrikeAtCrosshair);
                self.push_toast("Orbital Cannon", "Strike Fired!", "5-stage sky-to-ground beam incoming!", Duration::from_secs(3), true);
            }
            Action::ToggleFreezeWorldPhoto => {
                self.freeze_world_photo = !self.freeze_world_photo;
                self.sync_hook_loops();
                self.push_toast(
                    "Photo Mode",
                    if self.freeze_world_photo { "World Frozen" } else { "World Resumed" },
                    if self.freeze_world_photo {
                        "Froze nearby NPCs, traffic & world clock!"
                    } else {
                        "Unfroze NPCs, traffic & resumed clock."
                    },
                    Duration::from_secs(3),
                    self.freeze_world_photo,
                );
            }
            Action::ToggleSoundEnabled => {
                self.cfg.sound_enabled = !self.cfg.sound_enabled;
                sound::set_enabled(self.cfg.sound_enabled);
            }
            Action::AdjustSoundVolume => {
                self.cfg.sound_volume = (self.cfg.sound_volume as i32 + step_dir * 5).clamp(0, 100) as u32;
                sound::set_volume(self.cfg.sound_volume);
            }
            Action::TestSound(cue) => {
                sound::play(cue);
            }
            Action::ReloadCustomSounds => {
                sound::load_custom_bank(&self.stuff_dir.join("Sounds"));
                self.push_toast(
                    "Menyoo Audio",
                    "Sound Bank",
                    "Scanned menyooStuff/Sounds/*.wav",
                    Duration::from_secs(3),
                    true,
                );
            }
            Action::ToggleSyncConfig => {
                self.cfg.sync_with_config = !self.cfg.sync_with_config;
                let _ = self.cfg.save(&self.stuff_dir);
            }
            Action::ToggleProxyLog => {
                self.cfg.proxy_log_enabled = !self.cfg.proxy_log_enabled;
                self.sync_bridge();
                let _ = self.cfg.save(&self.stuff_dir);
            }
            Action::SaveConfigNow => match self.cfg.save(&self.stuff_dir) {
                Ok(_) => self.push_toast(
                    "",
                    "",
                    "Saved menyooConfig.ini — faster than Engine announcing Sandbox Engine PC.",
                    Duration::from_secs(4),
                    true,
                ),
                Err(_) => sound::play(MenuSound::Error),
            },
            Action::ResetMenuSettings => {
                self.cfg = MenyooConfig::default();
                sound::set_enabled(self.cfg.sound_enabled);
                sound::set_volume(self.cfg.sound_volume);
                self.sync_bridge();
                self.push_toast("", "", "Restored exact 1:1 Menyoo Classic Cyan defaults.", Duration::from_secs(3), true);
            }
        }
    }
    fn pick_humanoid_ped_hash(&self, skip: usize) -> u64 {
        let mut humanoids: Vec<u64> = self
            .live_peds
            .iter()
            .filter(|p| p.is_loaded && p.category == crate::names::PedCatalogCategory::Npc)
            .map(|p| p.hash64)
            .collect();
        if humanoids.is_empty() {
            humanoids = self
                .live_peds
                .iter()
                .filter(|p| p.category != crate::names::PedCatalogCategory::Animal)
                .map(|p| p.hash64)
                .collect();
        }
        if !humanoids.is_empty() {
            return humanoids[skip % humanoids.len()];
        }
        self.live_peds
            .get(skip)
            .or_else(|| self.live_peds.first())
            .map_or(0, |p| p.hash64)
    }

    fn push_live_clock_time(&self, h: i32, m: i32, s: i32) {
        if !hook::enqueue(MainThreadCmd::SetClockTime {
            hour: h,
            minute: m,
            second: s,
        }) {
            let base = BRIDGE.title_image_base.load(Ordering::Relaxed);
            let _ = trainer::direct_set_clock_time(base, &self.rvas, h, m, s);
        }
    }
}

/// Returns current local wall-clock `(hour, minute, second)` via Win32 `GetLocalTime`.
fn local_hms() -> (i32, i32, i32) {
    #[repr(C)]
    #[derive(Default)]
    struct SystemTimeWin {
        year: u16,
        month: u16,
        dow: u16,
        day: u16,
        hour: u16,
        minute: u16,
        second: u16,
        ms: u16,
    }
    unsafe extern "system" {
        fn GetLocalTime(st: *mut SystemTimeWin);
    }
    let mut st = SystemTimeWin::default();
    // SAFETY: plain Win32 local-time struct fill.
    unsafe { GetLocalTime(&mut st) };
    (i32::from(st.hour), i32::from(st.minute), i32::from(st.second))
}

fn parse_env_tint() -> Option<[u8; 3]> {
    let raw = std::env::var("MENYOO_DX12_AMBIENT_TINT").ok()?;
    let v: Vec<f32> = raw
        .split(',')
        .filter_map(|s| s.trim().parse::<f32>().ok())
        .collect();
    if let [r, g, b] = v[..] {
        Some([
            (r.clamp(0.0, 1.0) * 255.0).round() as u8,
            (g.clamp(0.0, 1.0) * 255.0).round() as u8,
            (b.clamp(0.0, 1.0) * 255.0).round() as u8,
        ])
    } else {
        None
    }
}

fn parse_env_shade() -> Option<(f32, f32)> {
    let raw = std::env::var("MENYOO_DX12_AMBIENT_SHADE").ok()?;
    let mut parts = raw.split(',').filter_map(|s| s.trim().parse::<f32>().ok());
    let s = parts.next()?;
    let r = parts.next()?;
    Some((s.clamp(0.0, 2.5), r.clamp(0.1, 3.0)))
}

fn hsv_to_rgb(h: f32, s: f32, v: f32) -> (u8, u8, u8) {
    let c = v * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = v - c;
    let (r, g, b) = match (h as i32).rem_euclid(360) {
        0..=59 => (c, x, 0.0),
        60..=119 => (x, c, 0.0),
        120..=179 => (0.0, c, x),
        180..=239 => (0.0, x, c),
        240..=299 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    (
        ((r + m) * 255.0).round() as u8,
        ((g + m) * 255.0).round() as u8,
        ((b + m) * 255.0).round() as u8,
    )
}

fn filter_ped_indices(peds: &[PedCatalogEntry], filter_idx: usize, search: &str) -> Vec<usize> {
    let needle = search.trim().to_ascii_lowercase();
    let hex_needle = needle.strip_prefix("0x").unwrap_or(&needle);
    let fidx = filter_idx % PED_CATEGORY_FILTERS.len();
    let mut out = Vec::with_capacity(peds.len());
    for (idx, p) in peds.iter().enumerate() {
        let cat_ok = match fidx {
            1 => p.has_display_name,
            2 => p.category == crate::names::PedCatalogCategory::Player,
            3 => p.category == crate::names::PedCatalogCategory::Npc,
            4 => p.category == crate::names::PedCatalogCategory::Animal,
            _ => true,
        };
        if !cat_ok {
            continue;
        }
        if !needle.is_empty() {
            let matches = p.name.to_ascii_lowercase().contains(&needle)
                || p.display_name.to_ascii_lowercase().contains(&needle)
                || (!p.model_name.is_empty()
                    && p.model_name.to_ascii_lowercase().contains(&needle))
                || (!hex_needle.is_empty() && format!("{:016x}", p.hash64).contains(hex_needle));
            if !matches {
                continue;
            }
        }
        out.push(idx);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::names::PedCatalogCategory;

    fn option_rows(n: usize, prefix: &str) -> Vec<MenuItem> {
        (0..n)
            .map(|i| MenuItem::option(&format!("{prefix} {i}"), Action::None, "", true))
            .collect()
    }

    #[test]
    fn long_page_folds_its_sections_into_sub_pages() {
        let mut page = option_rows(2, "Head");
        page.push(MenuItem::sep("---First Part---"));
        page.extend(option_rows(9, "A"));
        page.push(MenuItem::sep("---Second Part---"));
        page.extend(option_rows(5, "B"));
        assert!(page.len() > MENU_MAXOP);

        let folded = fold_sections(page.clone(), None);
        let labels: Vec<&str> = folded.iter().map(|it| it.label.as_str()).collect();
        assert_eq!(labels, ["Head 0", "Head 1", "First Part", "Second Part"]);
        assert!(matches!(folded[2].action, Action::OpenSection(0)));
        assert!(matches!(folded[3].action, Action::OpenSection(1)));
        assert!(matches!(folded[3].right, ItemRight::SubmenuArrow));
        assert_eq!(folded[2].description, "A 0, A 1, A 2 +6 more");

        let mut long = page.clone();
        long[2] = MenuItem::sep("---Sandbox Engine Cores, Stamina & Special---");
        let entry = &fold_sections(long, None)[2];
        assert_eq!(entry.label, "Sandbox Engine Cores, Stami...");
        assert!(entry.label.chars().count() <= SECTION_ENTRY_CHARS);

        let second = fold_sections(page.clone(), Some(1));
        assert_eq!(second.len(), 5);
        assert!(second.iter().all(|it| it.label.starts_with("B ")));
        // An ordinal the page does not have gives the page's list of sections.
        assert_eq!(fold_sections(page, Some(7)).len(), 4);
    }

    #[test]
    fn page_of_one_screen_or_one_section_stays_flat() {
        let mut short = option_rows(2, "Head");
        short.push(MenuItem::sep("---One---"));
        short.extend(option_rows(3, "A"));
        short.push(MenuItem::sep("---Two---"));
        short.extend(option_rows(3, "B"));
        assert!(short.len() <= MENU_MAXOP);
        assert_eq!(fold_sections(short.clone(), None).len(), short.len());

        let mut one = option_rows(4, "Head");
        one.push(MenuItem::sep("---Only---"));
        one.extend(option_rows(20, "A"));
        assert_eq!(fold_sections(one.clone(), Some(0)).len(), one.len());
    }

    #[test]
    fn opening_a_section_and_going_back_keeps_the_place() {
        let mut state = MenyooState::new();
        state.current_sub = SubmenuId::WeaponOptions;
        let top = state.build_items();
        let entry = top
            .iter()
            .position(|it| matches!(it.action, Action::OpenSection(_)))
            .expect("Weapon Options is longer than a screen and has sections");
        assert!(top.len() < state.build_page_items().len());

        state.current_op = entry;
        state.nav_select(false);
        assert!(state.section.is_some());
        assert_eq!(state.current_title(), top[entry].label);
        let inside = state.build_items();
        assert!(!inside.is_empty() && inside.iter().all(|it| !matches!(it.action, Action::OpenSection(_))));

        state.nav_back(false);
        assert_eq!(state.current_sub, SubmenuId::WeaponOptions);
        assert_eq!((state.current_op, state.section), (entry, None));

        // With the setting off the page is the one long list again.
        state.cfg.section_folders = false;
        assert_eq!(state.build_items().len(), state.build_page_items().len());
    }

    #[test]
    fn long_catalog_category_is_cut_at_initials() {
        let names: Vec<String> = (0..60usize)
            .map(|i| format!("{}car{i:02}", char::from(b'a' + (i / 3) as u8)))
            .collect();
        let mut rows: Vec<(&str, &str)> = names.iter().map(|n| ("Cars", n.as_str())).collect();
        rows.push(("Planes", "Jet"));
        let titles = catalog_section_titles(&rows);
        assert_eq!(titles.len(), rows.len());
        assert_eq!(titles[60], "Planes");
        let mut parts: Vec<&str> = titles[..60].iter().map(String::as_str).collect();
        parts.dedup();
        assert_eq!(parts, ["Cars  A - I", "Cars  J - R", "Cars  S - T"]);

        // One initial with more rows than a section holds is cut by rows, and told apart.
        let many: Vec<(&str, &str)> = (0..80).map(|_| ("Cars", "Zed")).collect();
        let mut cut = catalog_section_titles(&many);
        cut.dedup();
        assert_eq!(cut, ["Cars  Z", "Cars  Z (2)", "Cars  Z (3)"]);
    }

    #[test]
    fn ped_filter_categories_and_search() {
        let peds = vec![
            PedCatalogEntry {
                name: "Hero One [Player] [Loaded]".into(),
                display_name: "Hero One".into(),
                model_name: "player_one".into(),
                category: PedCatalogCategory::Player,
                has_display_name: true,
                is_loaded: true,
                is_law: false,
                hash64: 0x1111_2222_3333_4444,
            },
            PedCatalogEntry {
                name: "Shepherd [Animal]".into(),
                display_name: "Shepherd".into(),
                model_name: "animal_shepherd".into(),
                category: PedCatalogCategory::Animal,
                has_display_name: true,
                is_loaded: false,
                is_law: false,
                hash64: 0xAAAA_BBBB_CCCC_DDDD,
            },
            PedCatalogEntry {
                name: "Ped #003 [0xDEAD0001]".into(),
                display_name: "Ped #003 [0xDEAD0001]".into(),
                model_name: String::new(),
                category: PedCatalogCategory::Npc,
                has_display_name: false,
                is_loaded: false,
                is_law: false,
                hash64: 0xDEAD_0001_0000_0002,
            },
        ];

        assert_eq!(filter_ped_indices(&peds, 0, ""), vec![0, 1, 2]);
        assert_eq!(filter_ped_indices(&peds, 1, ""), vec![0, 1]);
        assert_eq!(filter_ped_indices(&peds, 2, ""), vec![0]);
        assert_eq!(filter_ped_indices(&peds, 3, ""), vec![2]);
        assert_eq!(filter_ped_indices(&peds, 4, ""), vec![1]);
        assert_eq!(filter_ped_indices(&peds, 0, "animal_shep"), vec![1]);
        assert_eq!(filter_ped_indices(&peds, 0, "0xdead0001"), vec![2]);
        assert_eq!(filter_ped_indices(&peds, 0, "HERO"), vec![0]);
    }
}
