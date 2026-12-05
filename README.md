<div align="center">

<img src="docs/hero.svg" alt="Menyoo DX12" width="100%"/>

[![Rust 2024](https://img.shields.io/badge/Rust-2024-f74c00?style=flat-square&logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![DirectX 12](https://img.shields.io/badge/DirectX_12-Universal_Proxy-00d4ff?style=flat-square&logo=windows&logoColor=white)](docs/INSTALL.md)
[![Schema v23](https://img.shields.io/badge/Schema-v23_(678_RVAs)-ff2e9f?style=flat-square)](config/rvas.example.json)
[![Plugin SDK v2](https://img.shields.io/badge/Plugin_SDK-v2_(Rust_%2F_C--ABI)-10b981?style=flat-square)](crates/menyoo-plugin-sdk/src/lib.rs)
[![Discord](https://img.shields.io/badge/Discord-Join-5865F2?style=flat-square&logo=discord&logoColor=white)](https://discord.gg/P5yrCNCDFT)
[![MIT](https://img.shields.io/badge/License-MIT-7c4dff?style=flat-square)](LICENSE)

[Gallery](#gallery) · [Install](#install) · [Plugins, Scripts & Languages](#native-rust-plugin-sdk-v2-scripts--language-packs) · [Controls](#controls) · [Changelog](CHANGELOG.md) · [Known Issues](docs/KNOWN_ISSUES.md) · [Discord](https://discord.gg/P5yrCNCDFT)

</div>

---

Universal DirectX 12 mod menu overlay & trainer framework in pure Rust. Drop-in **`dxgi.dll`** works across DX12 games, multi-fork runners, and Streamline / FSR 3 Frame-Gen / ReShade / OptiScaler layers (`dxgi.dll.bak` chaining, SDR, HDR10, scRGB FP16) with true `0.00 ms` closed-menu GPU passthrough, a **4-slot ring-buffered partial `D3D12_BOX` renderer** (`0.518 ms` warm Modern UI / `0.041 ms` HUD, `-88.4%` to `-99.4%` upload bandwidth), **TRUE Rainbomizer v2** *(mission-safe `4/4` ambient traffic & `4/4` ambient ped hooks, RAM-safe `<= 2` Wild Pre-Streamer for boats/aircraft/animals on streets & 1-for-1 In-Place Street Swap)*, **Experimental IPv6 / UDP P2P Free-Roam Co-Op** *(zero-Hamachi dual-stack `[::]:7788`, `<= 8` peers, Empty World mode, Host Time/Weather sync, floating 3D nametags & `[::1]` loopback test peer, `0.00 ms` idle)*, **Native Plugin SDK v2 (`API_VERSION = 2`, 100% v1 backwards-compatible, nested submenus, world actions & 2D HUD overlay draw queue)**, **Zero-Compile Embedded `.ms` Script Runner**, **Community Language Packs (`pt-BR`, `fr-FR`, `es-ES`, `364` strings each, `0.00 ms` atomic English bypass)**, **Object Spooner 6-DOF Attachments & Stunt Maps (`menyooStuff/Maps/*.json`)**, **Fixed Waypoint & Map Pin Teleport**, **5-Stage UIApp Mission Selector**, **NPC & Animal Melee/Bite Attacks + 3-Engine Real Voices + Keep Weapons on Model Change**, **True Gym Fat/Muscle/Cardio/Focus Levels (`1–5`)**, **9 Functional Item-Carrying Backpacks & Duffel Bags**, **Reveal Entire Map (No Fog of War)**, **Movement Animation Style Swap**, **HD Outfit & Wardrobe Textures (`0x0f` LOD3 + live variation browser)**, **Saved Outfits & Saved Vehicle Garage**, **Dynamic Vehicle Mods**, **22 Fun Gun Mods + Sync 3D WorldProbe Raycast + Engine Rapid Fire + One-Hit Kill**, **Custom Teleport Bookmarks & 152-Location World Atlas**, **True `SET_TIME_SCALE` (`0.10x–2.00x`) + Cinema FreeCam Roll + Keyframe Dolly Cam + Wave Survival Arena**, **322 Native Hair Colors**, **Native PS5 DualSense / PS4 DS4 / DirectInput Controller Support**, **Persistent Startup Presets**, **Vehicle Tracker Removal**, **241-Item Inventory & Consumables Spawner**, **Gender & Grooming-Filtered Wardrobe (`9,987` items / `353` outfits) with Stack Mode**, **Opt-In 3D Ghost Vehicle Preview**, **Modern Revamp Rounded Glass UI** *(23 cleanroom SDF vector icons & 16 themes)*, Schema **v23** (`678` external RVAs) & Schema **v6** `names.json` (`14,185` entries), **Vehicle Keyless Bypass**, **27-Slider Body Sculptor & 1,458-Item Tattoo Studio**, **Save-Persisted Profiles**, **23,808-Entry Live Stats**, **Play As Animals (`261` Wildlife)**, **Water & Sea Level**, and **Zombie Apocalypse Mode**.

## Gallery

<img src="docs/screenshots/ui_01_overview.png" width="100%"/>

<table>
  <tr>
    <td><img src="docs/screenshots/ui_02_customs_neon.png" width="100%"/></td>
    <td><img src="docs/screenshots/ui_03_armory_squad.png" width="100%"/></td>
  </tr>
</table>

<img src="docs/screenshots/ui_04_world_themes.png" width="100%"/>

## Install (3 Steps — All-In-One, No Rust Needed)

1. Download **`Menyoo-DX12-v3.0.0-Windows-x64.zip`** from **[Releases](https://github.com/joeplenty/menyoo-dx12/releases)** and unzip it.
2. Double-click **`Install-Menyoo.cmd`** and press **`1`**.
3. Pick the folder containing your Windows DirectX 12 **engine / game `.exe`** *(if you use a desktop GUI launcher that unpacks or runs the engine `.exe` in another folder, `Install-Menyoo.cmd` automatically detects the real DirectX 12 engine folder and offers to redirect there!)*, then launch normally and press **`F7`** (or **`RB + D-Pad Left`** on Xbox / **`R1 + D-Pad Left`** on PS5 DualSense & PS4 DualShock).

- **Everything is included** in the Release zip (`dxgi.dll`, `menyooStuff\rvas.json`, `menyooStuff\names.json`, `menyooConfig.ini`, starter language packs `menyooStuff\languages\`, demo script `menyooStuff\scripts\demo_stunt_boost.ms`, `menyooStuff\Maps\`, 32 studio preview cards, `Install-Menyoo.cmd`, and root **`Uninstall-Menyoo.cmd`**). You can also **drag-and-drop** `dxgi.dll` + `menyooStuff\` straight into your runner/game `.exe` folder manually.
- **ReShade / OptiScaler / Special K:** Any existing `dxgi.dll` backed up as `dxgi.dll.bak` (or named `dxgi_chain.dll`) is automatically chain-loaded!
- **Uninstall:** Double-click **`Uninstall-Menyoo.cmd`** right inside the unzipped Release folder (or inside your game folder) — it auto-detects installed engine folders and cleanly removes `dxgi.dll`, `menyooStuff`, and `Uninstall-Menyoo.cmd` without touching your game files or saves!
- **Desktop preview (no game):** Run `Install-Menyoo.cmd` and pick **`2`**.
- **Building from source:** Install [Rust](https://rustup.rs/) and run `Install-Menyoo.cmd`.

See **[docs/INSTALL.md](docs/INSTALL.md)** for CLI flags / Rust crate embedding and **[docs/KNOWN_ISSUES.md](docs/KNOWN_ISSUES.md)** for fixes.

## Native Rust Plugin SDK v2, Scripts & Language Packs

Extend and customize Menyoo DX12 without recompiling `dxgi.dll`:

- **Native Plugins (`menyooStuff/plugins/*.dll` — SDK v2, 100% v1 Backwards-Compatible):**
  - Drop compiled 64-bit Windows `*.dll` plugins into **`menyooStuff/plugins/`** (controlled by `[plugins] enabled = true`; diagnostics log to **`menyooStuff/plugins.log`**; **`0.00 ms`** overhead when empty).
  - Cleanroom **`crates/menyoo-plugin-sdk`** (`MENYOO_PLUGIN_API_VERSION = 2`) appends 10 new C-ABI callbacks onto v1's 14 callbacks: **nested child submenus (`register_child_submenu`)**, live world actions (`spawn_vehicle`, `spawn_ped`, `give_item`, `equip_wardrobe_item`, `set_weather`, `set_time`, `set_time_scale`), and **custom 2D HUD overlays (`draw_overlay_rect`, `draw_overlay_text`)**.
  - Build the updated v2 template (`examples/hello-plugin`, showcasing nested `"SDK v2 Live Toys"` + live 2D HUD overlay badge) with:
    ```powershell
    cargo build --release -p hello-plugin
    ```
- **Zero-Compile Embedded `.ms` Script Runner (`menyooStuff/scripts/*.ms` & `*.txt`):**
  - Drop plain-text macro scripts into **`menyooStuff/scripts/`** and run them tick-by-tick from **`Main Menu → Scripts & Macros`** (`0.00 ms` idle; supports `notify`, `wait`, `teleport`, `spawn_vehicle`, `spawn_ped`, `give_item`, `equip_item`, `set_weather`, `set_time`, `set_time_scale`, `god_mode`, `never_wanted`, `rainbomizer_traffic`, `rainbomizer_peds`, and nested `repeat <N> ... end`). Ships with **`demo_stunt_boost.ms`**.
- **Community Language Packs (`menyooStuff/languages/*.json`):**
  - Switch live in **`Settings → Menu Language`** (`0.00 ms` atomic English bypass; hot-reload with **`Ctrl + F7`**). Ships with cleanroom **Português (BR) `pt-BR.json`**, **Français `fr-FR.json`**, and **Español `es-ES.json`** (`364` strings each).

## Controls

| Action | Keyboard | Controller (Xbox / PlayStation) |
| :--- | :--- | :--- |
| Open / Close | `F7` *(customizable)* | `RB + D-Pad Left` / `R1 + D-Pad Left` |
| Navigate *(isolated from game)* | Arrows / Numpad `8 2 4 6` | `D-Pad` |
| Select / Back *(isolated from game)* | `Enter` / `Backspace` | `A` / `B` · `✕` / `◯` |
| Page Scroll | `PageUp` / `PageDown` | `LB` / `RB` · `L1` / `R1` |
| Search / Text Prompt | Type normally *(game keyboard locked; `Esc` closes prompt without pausing)* | — |
| Warp to Waypoint / Manager | `F6` / `Shift + F6` *(works with menu closed)* | — |
| Reload `rvas.json`, `names.json`, languages & scripts | `Ctrl + F7` | — |
| FreeCam / Photo Cam & Roll | `WASD` + `Space`/`Ctrl` · Roll `Q`/`E` *(rebindable in Settings → FreeCam Keybinds)* | Left Stick + Triggers · Roll `LB`/`RB` · `L1`/`R1` |
| First-Person Mode | **Player Options → First-Person & Camera** | Same |
| Fun Gun | `LMB` | `RT` / `R2` |

## Tests

The bundled portrait information pack includes 600 vehicle cards and 207 weapon
cards. Enable **Show Item Preview PNGs** to display them. See
[Information cards](docs/INFO_CARDS.md) for installation, name matching, local
overrides, cache reload and fallback behavior.
The Pulsebike uses a contributor-supplied gameplay screenshot. Incomplete online
model renders were withdrawn after visual review.

```powershell
cargo build --release
cargo test
```
