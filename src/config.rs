//! Menyoo PC themes, typography presets, RGBA colors, and `menyooStuff/menyooConfig.ini`
//! persistence (matching MAFINS's original MenyooSP `Settings.cpp` & `MenuConfig.cpp`).
//!
//! Includes all 12 official MAFINS themes plus 4 GTA / DirectX 12 revamp themes.

use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Rgba {
    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }
}

/// GTA V / Menyoo font identifiers (`GTAfont` in `MenyooSP/Scripting/enums.h`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum MenuFont {
    /// GTA Font 0 (`ChaletLondon` / "Normalish")
    Arial = 0,
    /// GTA Font 1 (`HouseScript` / "Italic")
    Italic = 1,
    /// GTA Font 2 (`Monospace` / "Caps")
    Caps = 2,
    /// GTA Font 4 (`ChaletComprimeCologne` / "Impactish")
    Impact = 4,
    /// GTA Font 7 (`Pricedown` — classic GTA heavy display font)
    Pricedown = 7,
}

impl MenuFont {
    pub const ALL: [MenuFont; 5] = [
        MenuFont::Arial,
        MenuFont::Impact,
        MenuFont::Italic,
        MenuFont::Pricedown,
        MenuFont::Caps,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Arial => "Normalish (Chalet)",
            Self::Impact => "Impactish (Comprime)",
            Self::Italic => "Italic (HouseScript)",
            Self::Pricedown => "Pricedown (GTA)",
            Self::Caps => "Caps (Display)",
        }
    }

    pub fn from_id(id: u8) -> Self {
        match id {
            0 => Self::Arial,
            1 => Self::Italic,
            2 => Self::Caps,
            7 => Self::Pricedown,
            _ => Self::Impact,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct MenyooTheme {
    pub name: &'static str,
    pub gradients: bool,
    pub rainbow: bool,
    pub thin_line_over_footer: bool,
    pub titlebox: Rgba,
    pub bg: Rgba,
    pub titletext: Rgba,
    pub optiontext: Rgba,
    pub selectedtext: Rgba,
    pub optionbreaks: Rgba,
    pub optioncount: Rgba,
    pub selectionhi: Rgba,
    pub accent: Rgba,
    pub font_title: MenuFont,
    pub font_options: MenuFont,
    pub font_selection: MenuFont,
    pub font_breaks: MenuFont,
}

/// Full catalog: 1:1 Classic Menyoo Cyan default + GTA Neon themes + all 12 exact `Settings.cpp` MAFINS themes!
pub const THEMES: &[MenyooTheme] = &[
    // 0: Exact MAFINS Menu.cpp lines 150-158 1:1 original Menyoo PC default!
    MenyooTheme {
        name: "Menyoo Classic Cyan",
        gradients: true,
        rainbow: false,
        thin_line_over_footer: true,
        titlebox: Rgba::new(0, 255, 255, 247),
        bg: Rgba::new(10, 10, 10, 200),
        titletext: Rgba::new(255, 255, 255, 255),
        optiontext: Rgba::new(255, 255, 255, 255),
        selectedtext: Rgba::new(0, 0, 0, 255),
        optionbreaks: Rgba::new(255, 255, 255, 240),
        optioncount: Rgba::new(255, 255, 255, 255),
        selectionhi: Rgba::new(255, 255, 255, 211),
        accent: Rgba::new(93, 182, 229, 255),
        font_title: MenuFont::Pricedown,
        font_options: MenuFont::Impact,
        font_selection: MenuFont::Impact,
        font_breaks: MenuFont::Italic,
    },
    // 1: GTA Neon Revamp (Cyan + Neon magenta accent)
    MenyooTheme {
        name: "GTA Neon Revamp",
        gradients: true,
        rainbow: false,
        thin_line_over_footer: true,
        titlebox: Rgba::new(0, 224, 245, 245),
        bg: Rgba::new(10, 10, 14, 212),
        titletext: Rgba::new(255, 255, 255, 255),
        optiontext: Rgba::new(255, 255, 255, 255),
        selectedtext: Rgba::new(0, 0, 0, 255),
        optionbreaks: Rgba::new(255, 130, 210, 245),
        optioncount: Rgba::new(255, 255, 255, 255),
        selectionhi: Rgba::new(255, 255, 255, 222),
        accent: Rgba::new(255, 68, 168, 255),
        font_title: MenuFont::Pricedown,
        font_options: MenuFont::Impact,
        font_selection: MenuFont::Impact,
        font_breaks: MenuFont::Italic,
    },
    // 2: Coastal City Sunset
    MenyooTheme {
        name: "Coastal City Sunset",
        gradients: true,
        rainbow: false,
        thin_line_over_footer: true,
        titlebox: Rgba::new(235, 48, 140, 245),
        bg: Rgba::new(14, 8, 20, 212),
        titletext: Rgba::new(255, 255, 255, 255),
        optiontext: Rgba::new(255, 245, 252, 255),
        selectedtext: Rgba::new(12, 6, 18, 255),
        optionbreaks: Rgba::new(255, 198, 92, 245),
        optioncount: Rgba::new(255, 255, 255, 255),
        selectionhi: Rgba::new(255, 232, 244, 224),
        accent: Rgba::new(255, 178, 72, 255),
        font_title: MenuFont::Pricedown,
        font_options: MenuFont::Impact,
        font_selection: MenuFont::Impact,
        font_breaks: MenuFont::Italic,
    },
    // 3: Midnight Neon
    MenyooTheme {
        name: "Midnight Neon",
        gradients: true,
        rainbow: false,
        thin_line_over_footer: true,
        titlebox: Rgba::new(42, 18, 96, 250),
        bg: Rgba::new(8, 10, 18, 218),
        titletext: Rgba::new(92, 242, 255, 255),
        optiontext: Rgba::new(238, 246, 255, 255),
        selectedtext: Rgba::new(10, 12, 22, 255),
        optionbreaks: Rgba::new(255, 96, 188, 245),
        optioncount: Rgba::new(92, 242, 255, 255),
        selectionhi: Rgba::new(88, 236, 255, 220),
        accent: Rgba::new(255, 86, 180, 255),
        font_title: MenuFont::Pricedown,
        font_options: MenuFont::Impact,
        font_selection: MenuFont::Impact,
        font_breaks: MenuFont::Italic,
    },
    // --- Official MAFINS MenyooSP Settings.cpp lines 442-455 themes ---
    MenyooTheme {
        name: "Black & Green",
        gradients: true,
        rainbow: false,
        thin_line_over_footer: false,
        titlebox: Rgba::new(0, 0, 0, 255),
        bg: Rgba::new(0, 0, 0, 130),
        titletext: Rgba::new(0, 255, 100, 255),
        optiontext: Rgba::new(0, 255, 100, 255),
        selectedtext: Rgba::new(0, 0, 0, 255),
        optionbreaks: Rgba::new(0, 255, 100, 255),
        optioncount: Rgba::new(0, 255, 100, 255),
        selectionhi: Rgba::new(0, 255, 100, 210),
        accent: Rgba::new(0, 255, 100, 255),
        font_title: MenuFont::Italic,
        font_options: MenuFont::Impact,
        font_selection: MenuFont::Impact,
        font_breaks: MenuFont::Italic,
    },
    MenyooTheme {
        name: "Black & Teal",
        gradients: true,
        rainbow: false,
        thin_line_over_footer: false,
        titlebox: Rgba::new(0, 0, 0, 255),
        bg: Rgba::new(0, 0, 0, 165),
        titletext: Rgba::new(0, 255, 255, 255),
        optiontext: Rgba::new(0, 255, 255, 255),
        selectedtext: Rgba::new(0, 0, 0, 255),
        optionbreaks: Rgba::new(0, 255, 255, 255),
        optioncount: Rgba::new(0, 255, 255, 255),
        selectionhi: Rgba::new(0, 255, 255, 185),
        accent: Rgba::new(0, 255, 255, 255),
        font_title: MenuFont::Italic,
        font_options: MenuFont::Impact,
        font_selection: MenuFont::Impact,
        font_breaks: MenuFont::Italic,
    },
    MenyooTheme {
        name: "Black & Red",
        gradients: true,
        rainbow: false,
        thin_line_over_footer: false,
        titlebox: Rgba::new(0, 0, 0, 255),
        bg: Rgba::new(0, 0, 0, 180),
        titletext: Rgba::new(255, 32, 32, 255),
        optiontext: Rgba::new(255, 64, 64, 255),
        selectedtext: Rgba::new(255, 255, 255, 255),
        optionbreaks: Rgba::new(255, 48, 48, 255),
        optioncount: Rgba::new(255, 48, 48, 255),
        selectionhi: Rgba::new(220, 20, 20, 165),
        accent: Rgba::new(255, 50, 50, 255),
        font_title: MenuFont::Italic,
        font_options: MenuFont::Impact,
        font_selection: MenuFont::Impact,
        font_breaks: MenuFont::Italic,
    },
    MenyooTheme {
        name: "Black & White",
        gradients: true,
        rainbow: false,
        thin_line_over_footer: false,
        titlebox: Rgba::new(0, 0, 0, 255),
        bg: Rgba::new(0, 0, 0, 140),
        titletext: Rgba::new(255, 255, 255, 255),
        optiontext: Rgba::new(255, 255, 255, 255),
        selectedtext: Rgba::new(0, 0, 0, 255),
        optionbreaks: Rgba::new(255, 255, 255, 255),
        optioncount: Rgba::new(255, 255, 255, 255),
        selectionhi: Rgba::new(255, 255, 255, 190),
        accent: Rgba::new(220, 220, 220, 255),
        font_title: MenuFont::Italic,
        font_options: MenuFont::Impact,
        font_selection: MenuFont::Impact,
        font_breaks: MenuFont::Italic,
    },
    MenyooTheme {
        name: "Black & Yellow",
        gradients: true,
        rainbow: false,
        thin_line_over_footer: false,
        titlebox: Rgba::new(0, 0, 0, 255),
        bg: Rgba::new(0, 0, 0, 140),
        titletext: Rgba::new(255, 255, 100, 255),
        optiontext: Rgba::new(255, 255, 100, 255),
        selectedtext: Rgba::new(0, 0, 0, 255),
        optionbreaks: Rgba::new(255, 255, 100, 255),
        optioncount: Rgba::new(255, 255, 100, 255),
        selectionhi: Rgba::new(255, 255, 100, 190),
        accent: Rgba::new(255, 240, 80, 255),
        font_title: MenuFont::Italic,
        font_options: MenuFont::Impact,
        font_selection: MenuFont::Impact,
        font_breaks: MenuFont::Italic,
    },
    MenyooTheme {
        name: "White & Green",
        gradients: true,
        rainbow: false,
        thin_line_over_footer: false,
        titlebox: Rgba::new(255, 255, 255, 255),
        bg: Rgba::new(0, 0, 0, 145),
        titletext: Rgba::new(0, 210, 85, 255),
        optiontext: Rgba::new(0, 255, 100, 255),
        selectedtext: Rgba::new(0, 0, 0, 255),
        optionbreaks: Rgba::new(0, 255, 100, 255),
        optioncount: Rgba::new(0, 180, 75, 255),
        selectionhi: Rgba::new(0, 255, 125, 185),
        accent: Rgba::new(0, 255, 100, 255),
        font_title: MenuFont::Italic,
        font_options: MenuFont::Impact,
        font_selection: MenuFont::Impact,
        font_breaks: MenuFont::Italic,
    },
    MenyooTheme {
        name: "White & Teal",
        gradients: true,
        rainbow: false,
        thin_line_over_footer: false,
        titlebox: Rgba::new(255, 255, 255, 255),
        bg: Rgba::new(0, 0, 0, 145),
        titletext: Rgba::new(0, 195, 215, 255),
        optiontext: Rgba::new(0, 255, 255, 255),
        selectedtext: Rgba::new(0, 0, 0, 255),
        optionbreaks: Rgba::new(0, 255, 255, 255),
        optioncount: Rgba::new(0, 185, 200, 255),
        selectionhi: Rgba::new(0, 255, 255, 185),
        accent: Rgba::new(0, 235, 255, 255),
        font_title: MenuFont::Italic,
        font_options: MenuFont::Impact,
        font_selection: MenuFont::Impact,
        font_breaks: MenuFont::Italic,
    },
    MenyooTheme {
        name: "White & Red",
        gradients: true,
        rainbow: false,
        thin_line_over_footer: false,
        titlebox: Rgba::new(255, 255, 255, 255),
        bg: Rgba::new(0, 0, 0, 180),
        titletext: Rgba::new(225, 16, 16, 255),
        optiontext: Rgba::new(255, 255, 255, 255),
        selectedtext: Rgba::new(255, 255, 255, 255),
        optionbreaks: Rgba::new(255, 48, 48, 255),
        optioncount: Rgba::new(210, 16, 16, 255),
        selectionhi: Rgba::new(225, 20, 20, 185),
        accent: Rgba::new(255, 40, 40, 255),
        font_title: MenuFont::Italic,
        font_options: MenuFont::Impact,
        font_selection: MenuFont::Impact,
        font_breaks: MenuFont::Italic,
    },
    MenyooTheme {
        name: "White & Black",
        gradients: true,
        rainbow: false,
        thin_line_over_footer: false,
        titlebox: Rgba::new(255, 255, 255, 255),
        bg: Rgba::new(0, 0, 0, 165),
        titletext: Rgba::new(0, 0, 0, 255),
        optiontext: Rgba::new(255, 255, 255, 255),
        selectedtext: Rgba::new(0, 0, 0, 255),
        optionbreaks: Rgba::new(225, 225, 225, 255),
        optioncount: Rgba::new(0, 0, 0, 255),
        selectionhi: Rgba::new(255, 255, 255, 200),
        accent: Rgba::new(160, 160, 160, 255),
        font_title: MenuFont::Italic,
        font_options: MenuFont::Impact,
        font_selection: MenuFont::Impact,
        font_breaks: MenuFont::Italic,
    },
    MenyooTheme {
        name: "White & Yellow",
        gradients: true,
        rainbow: false,
        thin_line_over_footer: false,
        titlebox: Rgba::new(255, 255, 255, 255),
        bg: Rgba::new(0, 0, 0, 145),
        titletext: Rgba::new(210, 175, 0, 255),
        optiontext: Rgba::new(255, 255, 100, 255),
        selectedtext: Rgba::new(0, 0, 0, 255),
        optionbreaks: Rgba::new(255, 255, 100, 255),
        optioncount: Rgba::new(180, 150, 0, 255),
        selectionhi: Rgba::new(255, 255, 100, 185),
        accent: Rgba::new(255, 235, 80, 255),
        font_title: MenuFont::Italic,
        font_options: MenuFont::Impact,
        font_selection: MenuFont::Impact,
        font_breaks: MenuFont::Italic,
    },
    MenyooTheme {
        name: "Halloween",
        gradients: true,
        rainbow: false,
        thin_line_over_footer: false,
        titlebox: Rgba::new(22, 161, 18, 255),
        bg: Rgba::new(96, 62, 148, 185),
        titletext: Rgba::new(255, 51, 0, 255),
        optiontext: Rgba::new(255, 255, 255, 255),
        selectedtext: Rgba::new(0, 0, 0, 255),
        optionbreaks: Rgba::new(255, 255, 255, 255),
        optioncount: Rgba::new(255, 51, 0, 255),
        selectionhi: Rgba::new(255, 92, 24, 195),
        accent: Rgba::new(255, 90, 0, 255),
        font_title: MenuFont::Pricedown,
        font_options: MenuFont::Impact,
        font_selection: MenuFont::Impact,
        font_breaks: MenuFont::Italic,
    },
    MenyooTheme {
        name: "Elegant Purple",
        gradients: true,
        rainbow: false,
        thin_line_over_footer: true,
        titlebox: Rgba::new(102, 0, 204, 255),
        bg: Rgba::new(10, 10, 10, 235),
        titletext: Rgba::new(255, 255, 255, 255),
        optiontext: Rgba::new(255, 255, 255, 255),
        selectedtext: Rgba::new(0, 0, 0, 255),
        optionbreaks: Rgba::new(255, 255, 255, 240),
        optioncount: Rgba::new(255, 255, 255, 255),
        selectionhi: Rgba::new(255, 255, 255, 211),
        accent: Rgba::new(178, 92, 255, 255),
        font_title: MenuFont::Pricedown,
        font_options: MenuFont::Impact,
        font_selection: MenuFont::Impact,
        font_breaks: MenuFont::Italic,
    },
];

/// Classic Menyoo neon/color presets (`_vNeonColours` in `ModelNames.h`).
pub const PRESET_COLOURS: &[(&str, [u8; 3])] = &[
    ("Electric Cyan", [0, 255, 255]),
    ("Vice Hot Pink", [255, 42, 148]),
    ("Sunset Neon", [255, 138, 66]),
    ("Engine Blue", [62, 148, 255]),
    ("Mint Green", [0, 255, 128]),
    ("Neon Lime", [150, 255, 0]),
    ("Golden Yellow", [255, 220, 32]),
    ("Crimson Red", [235, 28, 36]),
    ("Royal Purple", [128, 32, 235]),
    ("Pure White", [255, 255, 255]),
    ("Obsidian Black", [12, 12, 16]),
    ("Cool Sky", [214, 230, 255]),
    ("Warm Daylight", [255, 248, 235]),
];

/// Available open/close hotkeys (default: F7 = 0x76, keeping F8 free for Host shader capture).
pub const OPEN_KEYS: &[(&str, u8)] = &[
    ("F7 (Default)", 0x76),
    ("F8 (Classic Menyoo)", 0x77),
    ("F4", 0x73),
    ("F5", 0x74),
    ("F6", 0x75),
    ("F9", 0x78),
    ("F10", 0x79),
    ("F11", 0x7A),
    ("F12", 0x7B),
    ("Insert", 0x2D),
    ("Numpad *", 0x6A),
];

/// Persistent Menyoo configuration saved to `menyooStuff/menyooConfig.ini`.
#[derive(Clone, Debug)]
pub struct MenyooConfig {
    pub sync_with_config: bool,
    pub open_key_vk: u8,
    pub menu_pos_x: f32,
    pub menu_pos_y: f32,
    pub titlebox_globe: bool,
    pub centre_title: bool,
    pub centre_options: bool,
    pub centre_breaks: bool,
    pub gradients: bool,
    pub rainbow_mode: bool,
    pub thin_line_over_footer: bool,

    pub titlebox: Rgba,
    pub bg: Rgba,
    pub titletext: Rgba,
    pub optiontext: Rgba,
    pub selectedtext: Rgba,
    pub optionbreaks: Rgba,
    pub optioncount: Rgba,
    pub selectionhi: Rgba,
    pub accent: Rgba,

    pub font_title: MenuFont,
    pub font_options: MenuFont,
    pub font_selection: MenuFont,
    pub font_breaks: MenuFont,

    pub sound_enabled: bool,
    pub sound_volume: u32,

    pub display_fps: bool,
    pub display_telemetry: bool,
    pub display_clock: bool,
    pub display_analogue_clock: bool,
    pub display_speedo: bool,
    pub speedo_kph: bool,
    pub display_compass: bool,
    pub display_xyzh: bool,
    pub keep_spawned_vehicles: bool,
    pub spawn_inside_vehicle: bool,
    pub clock_24h: bool,
    pub cinematic_bars: bool,
    pub crosshair_style: usize,
    pub show_notifications: bool,
    pub show_instructional: bool,
    pub show_description_bar: bool,
    pub uptime_badge: bool,
    pub quick_hotkeys: bool,

    pub vision_preset: usize,
    pub vision_strength: f32,
    pub vision_exposure: f32,
    pub vision_contrast: f32,
    pub vision_saturation: f32,
    pub mouse_support: bool,
    pub category_banners: bool,
    /// Long pages list their `---sections---` as sub-pages (`MenyooState::build_items`).
    pub section_folders: bool,
    pub show_previews: bool,
    pub fps_cap_idx: usize,

    // Customizable FreeCam / No-Clip keybinds (Win32 VK codes; 0 = unbound).
    pub freecam_fwd_vk: u8,
    pub freecam_back_vk: u8,
    pub freecam_left_vk: u8,
    pub freecam_right_vk: u8,
    pub freecam_up_vk: u8,
    pub freecam_down_vk: u8,
    pub freecam_turbo_vk: u8,
    pub freecam_toggle_vk: u8,

    // Persisted world population & proxy diagnostic settings.
    pub disable_all_npcs: bool,
    pub disable_all_traffic: bool,
    pub ped_density: f32,
    pub veh_density: f32,
    pub proxy_log_enabled: bool,
    /// Modern rounded-glass Revamp UI (true, default) vs Classic sharp-rect MenyooSP UI (false).
    pub modern_ui: bool,

    // Persisted Gravity Gun & Vehicle Launch Gun tuning (clamped on load/save).
    pub gravity_gun_dist: f32,
    pub gravity_gun_force: f32,
    pub gravity_gun_include_props: bool,
    pub car_launch_speed: f32,
    pub car_launch_random: bool,

    // Persisted Permanent Protagonist Skin Override (Gameplay & Cutscenes).
    pub permanent_skin_enabled: bool,
    pub permanent_skin_hash64: u64,
}

/// Ordered list of common Win32 VK codes for Left/Right cycling FreeCam keybinds.
pub const FREECAM_CYCLE_KEYS: &[u8] = &[
    0x57, // W
    0x53, // S
    0x41, // A
    0x44, // D
    0x5A, // Z (AZERTY)
    0x51, // Q (AZERTY / Descend)
    0x45, // E (Ascend)
    0x43, // C (Descend)
    0x52, // R
    0x46, // F
    0x49, // I
    0x4B, // K
    0x4A, // J
    0x4C, // L
    0x55, // U
    0x4F, // O
    0x4E, // N
    0x50, // P
    0x56, // V
    0x20, // Space
    0x11, // Ctrl
    0x10, // Shift
    0x12, // Alt
    0x09, // Tab
    0x26, // Up
    0x28, // Down
    0x25, // Left
    0x27, // Right
    0x21, // PgUp
    0x22, // PgDn
    0x24, // Home
    0x23, // End
    0x2D, // Insert
    0x68, // Num8
    0x62, // Num2
    0x64, // Num4
    0x66, // Num6
    0x69, // Num9
    0x63, // Num3
    0x6B, // Num+
    0x6D, // Num-
    0x6A, // Num*
    0x72, // F3
    0x73, // F4
    0x74, // F5
    0x75, // F6
    0x77, // F8
    0x78, // F9
    0x79, // F10
    0x7A, // F11
    0x7B, // F12
    0x00, // None (unbound)
];

/// Human-readable label for any Win32 virtual-key code (used in FreeCam UI & INI).
pub fn vk_name(vk: u8) -> String {
    match vk {
        0 => "None".into(),
        0x41..=0x5A => (vk as char).to_string(),
        0x30..=0x39 => (vk as char).to_string(),
        0x60..=0x69 => format!("Num{}", vk - 0x60),
        0x6A => "Num*".into(),
        0x6B => "Num+".into(),
        0x6D => "Num-".into(),
        0x6F => "Num/".into(),
        0x70..=0x7B => format!("F{}", vk - 0x6F),
        0x20 => "Space".into(),
        0x11 | 0xA2 | 0xA3 => "Ctrl".into(),
        0x10 | 0xA0 | 0xA1 => "Shift".into(),
        0x12 | 0xA4 | 0xA5 => "Alt".into(),
        0x09 => "Tab".into(),
        0x14 => "CapsLock".into(),
        0x26 => "Up".into(),
        0x28 => "Down".into(),
        0x25 => "Left".into(),
        0x27 => "Right".into(),
        0x21 => "PgUp".into(),
        0x22 => "PgDn".into(),
        0x24 => "Home".into(),
        0x23 => "End".into(),
        0x2D => "Insert".into(),
        0x2E => "Delete".into(),
        other => format!("0x{other:02X}"),
    }
}

/// Parses a key name (`W`, `Z`, `SPACE`, `CTRL`, `PGUP`, `F9`, `NONE`), hex (`0x57`), or decimal VK.
pub fn parse_vk_any(v: &str) -> Option<u8> {
    let s = v.trim();
    if s.is_empty() {
        return None;
    }
    if let Some(hex) = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
        return u8::from_str_radix(hex, 16).ok();
    }
    if let Ok(n) = s.parse::<u8>() {
        return Some(n);
    }
    let up = s.to_ascii_uppercase();
    if up.len() == 1 {
        let b = up.as_bytes()[0];
        if b.is_ascii_uppercase() || b.is_ascii_digit() {
            return Some(b);
        }
    }
    match up.as_str() {
        "NONE" | "UNBOUND" | "OFF" => Some(0),
        "SPACE" | "SPACEBAR" => Some(0x20),
        "CTRL" | "CONTROL" | "LCTRL" | "RCTRL" => Some(0x11),
        "SHIFT" | "LSHIFT" | "RSHIFT" => Some(0x10),
        "ALT" | "MENU" | "LALT" | "RALT" => Some(0x12),
        "TAB" => Some(0x09),
        "CAPSLOCK" | "CAPS" => Some(0x14),
        "UP" | "UPARROW" => Some(0x26),
        "DOWN" | "DOWNARROW" => Some(0x28),
        "LEFT" | "LEFTARROW" => Some(0x25),
        "RIGHT" | "RIGHTARROW" => Some(0x27),
        "PGUP" | "PAGEUP" => Some(0x21),
        "PGDN" | "PAGEDOWN" => Some(0x22),
        "HOME" => Some(0x24),
        "END" => Some(0x23),
        "INS" | "INSERT" => Some(0x2D),
        "DEL" | "DELETE" => Some(0x2E),
        "NUM0" | "NUMPAD0" => Some(0x60),
        "NUM1" | "NUMPAD1" => Some(0x61),
        "NUM2" | "NUMPAD2" => Some(0x62),
        "NUM3" | "NUMPAD3" => Some(0x63),
        "NUM4" | "NUMPAD4" => Some(0x64),
        "NUM5" | "NUMPAD5" => Some(0x65),
        "NUM6" | "NUMPAD6" => Some(0x66),
        "NUM7" | "NUMPAD7" => Some(0x67),
        "NUM8" | "NUMPAD8" => Some(0x68),
        "NUM9" | "NUMPAD9" => Some(0x69),
        "NUM*" | "NUMPAD*" | "MULTIPLY" => Some(0x6A),
        "NUM+" | "NUMPAD+" | "ADD" => Some(0x6B),
        "NUM-" | "NUMPAD-" | "SUB" | "SUBTRACT" => Some(0x6D),
        "NUM/" | "NUMPAD/" | "DIV" | "DIVIDE" => Some(0x6F),
        "F1" => Some(0x70),
        "F2" => Some(0x71),
        "F3" => Some(0x72),
        "F4" => Some(0x73),
        "F5" => Some(0x74),
        "F6" => Some(0x75),
        "F7" => Some(0x76),
        "F8" => Some(0x77),
        "F9" => Some(0x78),
        "F10" => Some(0x79),
        "F11" => Some(0x7A),
        "F12" => Some(0x7B),
        _ => None,
    }
}

impl Default for MenyooConfig {
    fn default() -> Self {
        let t = &THEMES[0];
        Self {
            sync_with_config: true,
            open_key_vk: 0x76, // VK_F7
            menu_pos_x: 0.0,
            menu_pos_y: 0.0,
            titlebox_globe: true,
            centre_title: true,
            centre_options: false,
            centre_breaks: true,
            gradients: t.gradients,
            rainbow_mode: t.rainbow,
            thin_line_over_footer: t.thin_line_over_footer,
            titlebox: t.titlebox,
            bg: t.bg,
            titletext: t.titletext,
            optiontext: t.optiontext,
            selectedtext: t.selectedtext,
            optionbreaks: t.optionbreaks,
            optioncount: t.optioncount,
            selectionhi: t.selectionhi,
            accent: t.accent,
            font_title: t.font_title,
            font_options: t.font_options,
            font_selection: t.font_selection,
            font_breaks: t.font_breaks,
            sound_enabled: true,
            sound_volume: 75,
            display_fps: false,
            display_telemetry: false,
            display_clock: false,
            display_analogue_clock: false,
            display_speedo: false,
            speedo_kph: false,
            display_compass: false,
            display_xyzh: false,
            keep_spawned_vehicles: true,
            spawn_inside_vehicle: false,
            clock_24h: true,
            cinematic_bars: false,
            crosshair_style: 0,
            show_notifications: true,
            show_instructional: true,
            show_description_bar: false,
            uptime_badge: false,
            quick_hotkeys: true,
            vision_preset: 0,
            vision_strength: 0.75,
            vision_exposure: 0.0,
            vision_contrast: 1.0,
            vision_saturation: 1.0,
            mouse_support: true,
            category_banners: true,
            section_folders: true,
            show_previews: false,
            fps_cap_idx: 0,
            freecam_fwd_vk: 0x57,    // W
            freecam_back_vk: 0x53,   // S
            freecam_left_vk: 0x41,   // A
            freecam_right_vk: 0x44,  // D
            freecam_up_vk: 0x20,     // Space
            freecam_down_vk: 0x11,   // Ctrl
            freecam_turbo_vk: 0x10,  // Shift
            freecam_toggle_vk: 0x00, // None
            disable_all_npcs: false,
            disable_all_traffic: false,
            ped_density: 1.0,
            veh_density: 1.0,
            proxy_log_enabled: true,
            modern_ui: true,
            gravity_gun_dist: 8.5,
            gravity_gun_force: 65.0,
            gravity_gun_include_props: true,
            car_launch_speed: 85.0,
            car_launch_random: true,
            permanent_skin_enabled: false,
            permanent_skin_hash64: 0,
        }
    }
}

impl MenyooConfig {
    pub fn apply_theme(&mut self, theme: &MenyooTheme) {
        self.gradients = theme.gradients;
        self.rainbow_mode = theme.rainbow;
        self.thin_line_over_footer = theme.thin_line_over_footer;
        self.titlebox = theme.titlebox;
        self.bg = theme.bg;
        self.titletext = theme.titletext;
        self.optiontext = theme.optiontext;
        self.selectedtext = theme.selectedtext;
        self.optionbreaks = theme.optionbreaks;
        self.optioncount = theme.optioncount;
        self.selectionhi = theme.selectionhi;
        self.accent = theme.accent;
        self.font_title = theme.font_title;
        self.font_options = theme.font_options;
        self.font_selection = theme.font_selection;
        self.font_breaks = theme.font_breaks;
    }

    pub fn matches_theme(&self, theme: &MenyooTheme) -> bool {
        self.gradients == theme.gradients
            && self.rainbow_mode == theme.rainbow
            && self.thin_line_over_footer == theme.thin_line_over_footer
            && self.titlebox == theme.titlebox
            && self.bg == theme.bg
            && self.titletext == theme.titletext
            && self.optiontext == theme.optiontext
            && self.selectedtext == theme.selectedtext
            && self.optionbreaks == theme.optionbreaks
            && self.optioncount == theme.optioncount
            && self.selectionhi == theme.selectionhi
            && self.font_title == theme.font_title
            && self.font_options == theme.font_options
    }

    pub fn open_key_label(&self) -> &'static str {
        OPEN_KEYS
            .iter()
            .find(|&&(_, vk)| vk == self.open_key_vk)
            .map_or("F7", |&(label, _)| label)
    }

    pub fn open_key_short(&self) -> &'static str {
        match self.open_key_vk {
            0x70 => "F1",
            0x71 => "F2",
            0x72 => "F3",
            0x73 => "F4",
            0x74 => "F5",
            0x75 => "F6",
            0x76 => "F7",
            0x77 => "F8",
            0x78 => "F9",
            0x79 => "F10",
            0x7A => "F11",
            0x7B => "F12",
            0x2D => "INS",
            0x24 => "HOME",
            0x23 => "END",
            0x6A => "NUM*",
            _ => "KEY",
        }
    }

    fn parse_vk(v: &str) -> Option<u8> {
        let s = v.trim();
        if let Some(hex) = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
            return u8::from_str_radix(hex, 16).ok().filter(|&k| k != 0);
        }
        if let Ok(n) = s.parse::<u8>() {
            return (n != 0).then_some(n);
        }
        match s.to_ascii_uppercase().as_str() {
            "F1" => Some(0x70),
            "F2" => Some(0x71),
            "F3" => Some(0x72),
            "F4" => Some(0x73),
            "F5" => Some(0x74),
            "F6" => Some(0x75),
            "F7" => Some(0x76),
            "F8" => Some(0x77),
            "F9" => Some(0x78),
            "F10" => Some(0x79),
            "F11" => Some(0x7A),
            "F12" => Some(0x7B),
            "INS" | "INSERT" => Some(0x2D),
            "HOME" => Some(0x24),
            "END" => Some(0x23),
            "NUM*" | "MULTIPLY" | "NUMPAD*" => Some(0x6A),
            _ => None,
        }
    }

    pub fn load(dir: &Path) -> Self {
        let path = dir.join("menyooConfig.ini");
        let Ok(text) = std::fs::read_to_string(&path) else {
            return Self::default();
        };
        Self::parse_ini(&text)
    }

    pub fn parse_ini(text: &str) -> Self {
        let mut cfg = Self::default();
        let mut section = String::new();
        for raw in text.lines() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
                continue;
            }
            if let Some(s) = line.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
                section = s.trim().to_ascii_lowercase();
                continue;
            }
            let Some((k, v)) = line.split_once('=') else {
                continue;
            };
            let k = k.trim();
            let v = v.trim();
            let b = || matches!(v, "1" | "true" | "True" | "TRUE");
            match (section.as_str(), k) {
                ("settings", "sync_with_config_at_intervals") => cfg.sync_with_config = b(),
                ("settings", "open_key") | ("settings", "startup_key") | ("", "open_key") | ("", "startup_key") => {
                    if let Some(vk) = Self::parse_vk(v) {
                        cfg.open_key_vk = vk;
                    }
                }
                ("settings", "menuPosX") => {
                    if let Ok(x) = v.parse::<f32>() {
                        cfg.menu_pos_x = x.clamp(-0.055, 0.72);
                    }
                }
                ("settings", "menuPosY") => {
                    if let Ok(y) = v.parse::<f32>() {
                        cfg.menu_pos_y = y.clamp(-0.065, 0.55);
                    }
                }
                ("settings", "Titlebox_Globe") => cfg.titlebox_globe = b(),
                ("settings", "centre_title") | ("settings", "center_title") => cfg.centre_title = b(),
                ("settings", "centre_options") | ("settings", "center_options") => cfg.centre_options = b(),
                ("settings", "centre_breaks") | ("settings", "center_breaks") => cfg.centre_breaks = b(),
                ("settings", "sounds") => cfg.sound_enabled = b(),
                ("settings", "button_instructions") => cfg.show_instructional = b(),
                ("settings", "rainbow_theme") => cfg.rainbow_mode = b(),
                ("settings", "display_fps") => cfg.display_fps = b(),
                ("settings", "display_telemetry") => cfg.display_telemetry = b(),
                ("settings", "display_clock") => cfg.display_clock = b(),
                ("settings", "display_xyzh") => cfg.display_xyzh = b(),
                ("settings", "cinematic_bars") => cfg.cinematic_bars = b(),
                ("settings", "mouse_support") => cfg.mouse_support = b(),
                ("settings", "category_banners") => cfg.category_banners = b(),
                ("settings", "section_folders") => cfg.section_folders = b(),
                ("settings", "show_previews") => cfg.show_previews = b(),
                ("colours", "gradients") => cfg.gradients = b(),
                ("colours", "rainbow_mode") => cfg.rainbow_mode = b(),
                ("colours", "thin_line_over_footer") => cfg.thin_line_over_footer = b(),
                ("colours", "titlebox_R") => parse_u8(v, &mut cfg.titlebox.r),
                ("colours", "titlebox_G") => parse_u8(v, &mut cfg.titlebox.g),
                ("colours", "titlebox_B") => parse_u8(v, &mut cfg.titlebox.b),
                ("colours", "titlebox_A") => parse_u8(v, &mut cfg.titlebox.a),
                ("colours", "BG_R") => parse_u8(v, &mut cfg.bg.r),
                ("colours", "BG_G") => parse_u8(v, &mut cfg.bg.g),
                ("colours", "BG_B") => parse_u8(v, &mut cfg.bg.b),
                ("colours", "BG_A") => parse_u8(v, &mut cfg.bg.a),
                ("colours", "titletext_R") => parse_u8(v, &mut cfg.titletext.r),
                ("colours", "titletext_G") => parse_u8(v, &mut cfg.titletext.g),
                ("colours", "titletext_B") => parse_u8(v, &mut cfg.titletext.b),
                ("colours", "titletext_A") => parse_u8(v, &mut cfg.titletext.a),
                ("colours", "optiontext_R") => parse_u8(v, &mut cfg.optiontext.r),
                ("colours", "optiontext_G") => parse_u8(v, &mut cfg.optiontext.g),
                ("colours", "optiontext_B") => parse_u8(v, &mut cfg.optiontext.b),
                ("colours", "optiontext_A") => parse_u8(v, &mut cfg.optiontext.a),
                ("colours", "selectedtext_R") => parse_u8(v, &mut cfg.selectedtext.r),
                ("colours", "selectedtext_G") => parse_u8(v, &mut cfg.selectedtext.g),
                ("colours", "selectedtext_B") => parse_u8(v, &mut cfg.selectedtext.b),
                ("colours", "selectedtext_A") => parse_u8(v, &mut cfg.selectedtext.a),
                ("colours", "optionbreaks_R") => parse_u8(v, &mut cfg.optionbreaks.r),
                ("colours", "optionbreaks_G") => parse_u8(v, &mut cfg.optionbreaks.g),
                ("colours", "optionbreaks_B") => parse_u8(v, &mut cfg.optionbreaks.b),
                ("colours", "optionbreaks_A") => parse_u8(v, &mut cfg.optionbreaks.a),
                ("colours", "optioncount_R") => parse_u8(v, &mut cfg.optioncount.r),
                ("colours", "optioncount_G") => parse_u8(v, &mut cfg.optioncount.g),
                ("colours", "optioncount_B") => parse_u8(v, &mut cfg.optioncount.b),
                ("colours", "optioncount_A") => parse_u8(v, &mut cfg.optioncount.a),
                ("colours", "selectionhi_R") => parse_u8(v, &mut cfg.selectionhi.r),
                ("colours", "selectionhi_G") => parse_u8(v, &mut cfg.selectionhi.g),
                ("colours", "selectionhi_B") => parse_u8(v, &mut cfg.selectionhi.b),
                ("colours", "selectionhi_A") => parse_u8(v, &mut cfg.selectionhi.a),
                ("colours", "accent_R") => parse_u8(v, &mut cfg.accent.r),
                ("colours", "accent_G") => parse_u8(v, &mut cfg.accent.g),
                ("colours", "accent_B") => parse_u8(v, &mut cfg.accent.b),
                ("fonts", "title") => {
                    if let Ok(id) = v.parse::<u8>() {
                        cfg.font_title = MenuFont::from_id(id);
                    }
                }
                ("fonts", "options") => {
                    if let Ok(id) = v.parse::<u8>() {
                        cfg.font_options = MenuFont::from_id(id);
                    }
                }
                ("fonts", "selection") => {
                    if let Ok(id) = v.parse::<u8>() {
                        cfg.font_selection = MenuFont::from_id(id);
                    }
                }
                ("fonts", "breaks") => {
                    if let Ok(id) = v.parse::<u8>() {
                        cfg.font_breaks = MenuFont::from_id(id);
                    }
                }
                ("audio", "enabled") => cfg.sound_enabled = b(),
                ("audio", "volume") => {
                    if let Ok(vol) = v.parse::<u32>() {
                        cfg.sound_volume = vol.min(100);
                    }
                }
                ("hud", "display_fps") => cfg.display_fps = b(),
                ("hud", "display_telemetry") => cfg.display_telemetry = b(),
                ("hud", "display_clock") => cfg.display_clock = b(),
                ("hud", "display_analogue_clock") => cfg.display_analogue_clock = b(),
                ("hud", "display_speedo") => cfg.display_speedo = b(),
                ("hud", "speedo_kph") => cfg.speedo_kph = b(),
                ("hud", "display_compass") => cfg.display_compass = b(),
                ("hud", "display_xyzh") => cfg.display_xyzh = b(),
                ("settings", "keep_spawned_vehicles") => cfg.keep_spawned_vehicles = b(),
                ("settings", "spawn_inside_vehicle") => cfg.spawn_inside_vehicle = b(),
                ("hud", "clock_24h") => cfg.clock_24h = b(),
                ("hud", "cinematic_bars") => cfg.cinematic_bars = b(),
                ("hud", "crosshair_style") => {
                    if let Ok(idx) = v.parse::<usize>() {
                        cfg.crosshair_style = idx.min(3);
                    }
                }
                ("hud", "show_notifications") => cfg.show_notifications = b(),
                ("hud", "show_instructional") => cfg.show_instructional = b(),
                ("hud", "show_description_bar") => cfg.show_description_bar = b(),
                ("hud", "uptime_badge") => cfg.uptime_badge = b(),
                ("settings", "quick_hotkeys") => cfg.quick_hotkeys = b(),
                ("freecam", "forward") => if let Some(vk) = parse_vk_any(v) { cfg.freecam_fwd_vk = vk; },
                ("freecam", "backward") => if let Some(vk) = parse_vk_any(v) { cfg.freecam_back_vk = vk; },
                ("freecam", "left") => if let Some(vk) = parse_vk_any(v) { cfg.freecam_left_vk = vk; },
                ("freecam", "right") => if let Some(vk) = parse_vk_any(v) { cfg.freecam_right_vk = vk; },
                ("freecam", "up") => if let Some(vk) = parse_vk_any(v) { cfg.freecam_up_vk = vk; },
                ("freecam", "down") => if let Some(vk) = parse_vk_any(v) { cfg.freecam_down_vk = vk; },
                ("freecam", "turbo") => if let Some(vk) = parse_vk_any(v) { cfg.freecam_turbo_vk = vk; },
                ("freecam", "toggle") => if let Some(vk) = parse_vk_any(v) { cfg.freecam_toggle_vk = vk; },
                ("settings", "proxy_log_enabled")
                | ("settings", "proxy_log")
                | ("debug", "proxy_log_enabled")
                | ("", "proxy_log_enabled") => cfg.proxy_log_enabled = b(),
                ("settings", "modern_ui")
                | ("colours", "modern_ui")
                | ("", "modern_ui") => cfg.modern_ui = b(),
                ("world", "disable_all_npcs")
                | ("population", "disable_all_npcs")
                | ("settings", "disable_all_npcs")
                | ("", "disable_all_npcs") => cfg.disable_all_npcs = b(),
                ("world", "disable_all_traffic")
                | ("population", "disable_all_traffic")
                | ("settings", "disable_all_traffic")
                | ("", "disable_all_traffic") => cfg.disable_all_traffic = b(),
                ("world", "ped_density")
                | ("population", "ped_density")
                | ("settings", "ped_density")
                | ("", "ped_density") => {
                    if let Ok(val) = v.parse::<f32>()
                        && val.is_finite()
                    {
                        cfg.ped_density = val.clamp(0.0, 3.0);
                    }
                }
                ("world", "veh_density")
                | ("population", "veh_density")
                | ("settings", "veh_density")
                | ("", "veh_density") => {
                    if let Ok(val) = v.parse::<f32>()
                        && val.is_finite()
                    {
                        cfg.veh_density = val.clamp(0.0, 3.0);
                    }
                }
                ("weapons", "gravity_gun_dist") | ("settings", "gravity_gun_dist") => {
                    if let Ok(val) = v.parse::<f32>()
                        && val.is_finite()
                    {
                        cfg.gravity_gun_dist = val.clamp(4.0, 25.0);
                    }
                }
                ("weapons", "gravity_gun_force") | ("settings", "gravity_gun_force") => {
                    if let Ok(val) = v.parse::<f32>()
                        && val.is_finite()
                    {
                        cfg.gravity_gun_force = val.clamp(25.0, 150.0);
                    }
                }
                ("weapons", "gravity_gun_include_props")
                | ("settings", "gravity_gun_include_props") => {
                    cfg.gravity_gun_include_props = b();
                }
                ("weapons", "car_launch_speed") | ("settings", "car_launch_speed") => {
                    if let Ok(val) = v.parse::<f32>()
                        && val.is_finite()
                    {
                        cfg.car_launch_speed = val.clamp(40.0, 150.0);
                    }
                }
                ("weapons", "car_launch_random") | ("settings", "car_launch_random") => {
                    cfg.car_launch_random = b();
                }
                ("player", "permanent_skin_enabled")
                | ("settings", "permanent_skin_enabled") => {
                    cfg.permanent_skin_enabled = b();
                }
                ("player", "permanent_skin_hash64") | ("settings", "permanent_skin_hash64") => {
                    let s = v.trim();
                    let parsed = if let Some(hex) =
                        s.strip_prefix("0x").or_else(|| s.strip_prefix("0X"))
                    {
                        u64::from_str_radix(hex, 16).ok()
                    } else {
                        s.parse::<u64>().ok()
                    };
                    if let Some(h) = parsed {
                        cfg.permanent_skin_hash64 = h;
                    }
                }
                _ => {}
            }
        }
        cfg
    }

    pub fn format_ini(&self) -> String {
        let b = |v: bool| if v { "true" } else { "false" };
        format!(
            "; Menyoo DX12 — Native DirectX 12 Overlay Configuration\n\
             [settings]\n\
             sync_with_config_at_intervals = {}\n\
             open_key = {}\n\
             menuPosX = {:.4}\n\
             menuPosY = {:.4}\n\
             Titlebox_Globe = {}\n\
             centre_title = {}\n\
             centre_options = {}\n\
             centre_breaks = {}\n\
             mouse_support = {}\n\
             category_banners = {}\n\
             section_folders = {}\n\
             show_previews = {}\n\
             quick_hotkeys = {}\n\
             keep_spawned_vehicles = {}\n\
             spawn_inside_vehicle = {}\n\
             proxy_log_enabled = {}\n\
             modern_ui = {}\n\n\
             [colours]\n\
             gradients = {}\n\
             rainbow_mode = {}\n\
             thin_line_over_footer = {}\n\
             titlebox_R = {}\n\
             titlebox_G = {}\n\
             titlebox_B = {}\n\
             titlebox_A = {}\n\
             BG_R = {}\n\
             BG_G = {}\n\
             BG_B = {}\n\
             BG_A = {}\n\
             titletext_R = {}\n\
             titletext_G = {}\n\
             titletext_B = {}\n\
             titletext_A = {}\n\
             optiontext_R = {}\n\
             optiontext_G = {}\n\
             optiontext_B = {}\n\
             optiontext_A = {}\n\
             selectedtext_R = {}\n\
             selectedtext_G = {}\n\
             selectedtext_B = {}\n\
             selectedtext_A = {}\n\
             optionbreaks_R = {}\n\
             optionbreaks_G = {}\n\
             optionbreaks_B = {}\n\
             optionbreaks_A = {}\n\
             optioncount_R = {}\n\
             optioncount_G = {}\n\
             optioncount_B = {}\n\
             optioncount_A = {}\n\
             selectionhi_R = {}\n\
             selectionhi_G = {}\n\
             selectionhi_B = {}\n\
             selectionhi_A = {}\n\
             accent_R = {}\n\
             accent_G = {}\n\
             accent_B = {}\n\n\
             [fonts]\n\
             title = {}\n\
             options = {}\n\
             selection = {}\n\
             breaks = {}\n\n\
             [audio]\n\
             enabled = {}\n\
             volume = {}\n\n\
             [hud]\n\
             display_fps = {}\n\
             display_telemetry = {}\n\
             display_clock = {}\n\
             display_analogue_clock = {}\n\
             display_speedo = {}\n\
             speedo_kph = {}\n\
             display_compass = {}\n\
             display_xyzh = {}\n\
             clock_24h = {}\n\
             cinematic_bars = {}\n\
             crosshair_style = {}\n\
             show_notifications = {}\n\
             show_instructional = {}\n\
             show_description_bar = {}\n\
             uptime_badge = {}\n\n\
             [freecam]\n\
             forward = {}\n\
             backward = {}\n\
             left = {}\n\
             right = {}\n\
             up = {}\n\
             down = {}\n\
             turbo = {}\n\
             toggle = {}\n\n\
             [world]\n\
             disable_all_npcs = {}\n\
             disable_all_traffic = {}\n\
             ped_density = {:.2}\n\
             veh_density = {:.2}\n\n\
             [weapons]\n\
             gravity_gun_dist = {:.1}\n\
             gravity_gun_force = {:.1}\n\
             gravity_gun_include_props = {}\n\
             car_launch_speed = {:.1}\n\
             car_launch_random = {}\n\n\
             [player]\n\
             permanent_skin_enabled = {}\n\
             permanent_skin_hash64 = 0x{:016X}\n",
            b(self.sync_with_config),
            self.open_key_vk,
            self.menu_pos_x,
            self.menu_pos_y,
            b(self.titlebox_globe),
            b(self.centre_title),
            b(self.centre_options),
            b(self.centre_breaks),
            b(self.mouse_support),
            b(self.category_banners),
            b(self.section_folders),
            b(self.show_previews),
            b(self.quick_hotkeys),
            b(self.keep_spawned_vehicles),
            b(self.spawn_inside_vehicle),
            b(self.proxy_log_enabled),
            b(self.modern_ui),
            b(self.gradients),
            b(self.rainbow_mode),
            b(self.thin_line_over_footer),
            self.titlebox.r,
            self.titlebox.g,
            self.titlebox.b,
            self.titlebox.a,
            self.bg.r,
            self.bg.g,
            self.bg.b,
            self.bg.a,
            self.titletext.r,
            self.titletext.g,
            self.titletext.b,
            self.titletext.a,
            self.optiontext.r,
            self.optiontext.g,
            self.optiontext.b,
            self.optiontext.a,
            self.selectedtext.r,
            self.selectedtext.g,
            self.selectedtext.b,
            self.selectedtext.a,
            self.optionbreaks.r,
            self.optionbreaks.g,
            self.optionbreaks.b,
            self.optionbreaks.a,
            self.optioncount.r,
            self.optioncount.g,
            self.optioncount.b,
            self.optioncount.a,
            self.selectionhi.r,
            self.selectionhi.g,
            self.selectionhi.b,
            self.selectionhi.a,
            self.accent.r,
            self.accent.g,
            self.accent.b,
            self.font_title as u8,
            self.font_options as u8,
            self.font_selection as u8,
            self.font_breaks as u8,
            b(self.sound_enabled),
            self.sound_volume,
            b(self.display_fps),
            b(self.display_telemetry),
            b(self.display_clock),
            b(self.display_analogue_clock),
            b(self.display_speedo),
            b(self.speedo_kph),
            b(self.display_compass),
            b(self.display_xyzh),
            b(self.clock_24h),
            b(self.cinematic_bars),
            self.crosshair_style,
            b(self.show_notifications),
            b(self.show_instructional),
            b(self.show_description_bar),
            b(self.uptime_badge),
            vk_name(self.freecam_fwd_vk),
            vk_name(self.freecam_back_vk),
            vk_name(self.freecam_left_vk),
            vk_name(self.freecam_right_vk),
            vk_name(self.freecam_up_vk),
            vk_name(self.freecam_down_vk),
            vk_name(self.freecam_turbo_vk),
            vk_name(self.freecam_toggle_vk),
            b(self.disable_all_npcs),
            b(self.disable_all_traffic),
            self.ped_density.clamp(0.0, 3.0),
            self.veh_density.clamp(0.0, 3.0),
            self.gravity_gun_dist.clamp(4.0, 25.0),
            self.gravity_gun_force.clamp(25.0, 150.0),
            b(self.gravity_gun_include_props),
            self.car_launch_speed.clamp(40.0, 150.0),
            b(self.car_launch_random),
            b(self.permanent_skin_enabled),
            self.permanent_skin_hash64,
        )
    }

    pub fn save(&self, dir: &Path) -> std::io::Result<PathBuf> {
        std::fs::create_dir_all(dir)?;
        let _ = std::fs::create_dir_all(dir.join("Sounds"));
        let path = dir.join("menyooConfig.ini");
        std::fs::write(&path, self.format_ini())?;
        Ok(path)
    }
}

fn parse_u8(v: &str, out: &mut u8) {
    if let Ok(n) = v.parse::<u8>() {
        *out = n;
    }
}

use std::sync::OnceLock;

static DEFAULT_STUFF_DIR: OnceLock<PathBuf> = OnceLock::new();

/// Sets a fallback `menyooStuff` directory (e.g. beside a loaded proxy DLL) used when
/// `MENYOO_DX12_DIR` / `MENYOO_DX12_DATA_DIR` are unset.
pub fn set_default_stuff_dir(dir: PathBuf) {
    let _ = DEFAULT_STUFF_DIR.set(dir);
}

/// Resolves the `menyooStuff` directory beside the configured data dir, proxy DLL, or exe.
pub fn resolve_stuff_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("MENYOO_DX12_DIR").filter(|v| !v.is_empty()) {
        return PathBuf::from(dir);
    }
    if let Some(data) = std::env::var_os("MENYOO_DX12_DATA_DIR").filter(|v| !v.is_empty()) {
        return PathBuf::from(data).join("menyooStuff");
    }
    if let Some(dir) = DEFAULT_STUFF_DIR.get() {
        return dir.clone();
    }
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("menyooStuff")))
        .unwrap_or_else(|| PathBuf::from("menyooStuff"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn population_and_proxy_log_round_trip() {
        let mut cfg = MenyooConfig::default();
        assert!(!cfg.disable_all_npcs);
        assert!(!cfg.disable_all_traffic);
        assert!((cfg.ped_density - 1.0).abs() < 1e-6);
        assert!((cfg.veh_density - 1.0).abs() < 1e-6);
        assert!(cfg.proxy_log_enabled);

        cfg.disable_all_npcs = true;
        cfg.disable_all_traffic = true;
        cfg.ped_density = 2.75;
        cfg.veh_density = 0.25;
        cfg.proxy_log_enabled = false;

        let ini = cfg.format_ini();
        let parsed = MenyooConfig::parse_ini(&ini);
        assert!(parsed.disable_all_npcs);
        assert!(parsed.disable_all_traffic);
        assert!((parsed.ped_density - 2.75).abs() < 1e-3);
        assert!((parsed.veh_density - 0.25).abs() < 1e-3);
        assert!(!parsed.proxy_log_enabled);
    }

    #[test]
    fn population_density_clamps_safely() {
        let ini = "[world]\nped_density = 99.5\nveh_density = -4.2\n";
        let parsed = MenyooConfig::parse_ini(ini);
        assert!((parsed.ped_density - 3.0).abs() < 1e-6);
        assert!((parsed.veh_density - 0.0).abs() < 1e-6);
    }

    #[test]
    fn wave2_weapon_settings_round_trip_and_clamp() {
        let mut cfg = MenyooConfig::default();
        assert!(cfg.modern_ui);
        cfg.modern_ui = false;
        cfg.gravity_gun_dist = 14.0;
        cfg.gravity_gun_force = 110.0;
        cfg.gravity_gun_include_props = false;
        cfg.car_launch_speed = 125.0;
        cfg.car_launch_random = false;

        let parsed = MenyooConfig::parse_ini(&cfg.format_ini());
        assert!(!parsed.modern_ui);
        assert!((parsed.gravity_gun_dist - 14.0).abs() < 1e-3);
        assert!((parsed.gravity_gun_force - 110.0).abs() < 1e-3);
        assert!(!parsed.gravity_gun_include_props);
        assert!((parsed.car_launch_speed - 125.0).abs() < 1e-3);
        assert!(!parsed.car_launch_random);

        let clamped = MenyooConfig::parse_ini(
            "[weapons]\ngravity_gun_dist = 999.0\ngravity_gun_force = 1.0\ncar_launch_speed = -50.0\n",
        );
        assert!((clamped.gravity_gun_dist - 25.0).abs() < 1e-6);
        assert!((clamped.gravity_gun_force - 25.0).abs() < 1e-6);
        assert!((clamped.car_launch_speed - 40.0).abs() < 1e-6);
    }

    #[test]
    fn permanent_skin_round_trip() {
        let mut cfg = MenyooConfig::default();
        assert!(!cfg.permanent_skin_enabled);
        assert_eq!(cfg.permanent_skin_hash64, 0);

        cfg.permanent_skin_enabled = true;
        cfg.permanent_skin_hash64 = 0x1234_5678_9ABC_DEF0;
        let parsed = MenyooConfig::parse_ini(&cfg.format_ini());
        assert!(parsed.permanent_skin_enabled);
        assert_eq!(parsed.permanent_skin_hash64, 0x1234_5678_9ABC_DEF0);
    }
}
