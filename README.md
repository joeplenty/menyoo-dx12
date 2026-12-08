<div align="center">

<img src="docs/hero.svg" alt="Menyoo DX12" width="100%"/>

[![Rust 2024](https://img.shields.io/badge/Rust-2024-f74c00?style=flat-square&logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![DirectX 12](https://img.shields.io/badge/DirectX_12-Universal_Proxy-00d4ff?style=flat-square&logo=windows&logoColor=white)](docs/INSTALL.md)
[![Schema v44](https://img.shields.io/badge/Schema-v44_(1,256_Built--In_Definitions)-ff2e9f?style=flat-square)](config/rvas.example.json)
[![Plugin SDK v2](https://img.shields.io/badge/Plugin_SDK-v2_(MIT)-10b981?style=flat-square)](crates/menyoo-plugin-sdk/src/lib.rs)
[![Discord](https://img.shields.io/badge/Discord-Join-5865F2?style=flat-square&logo=discord&logoColor=white)](https://discord.gg/P5yrCNCDFT)
[![License](https://img.shields.io/badge/License-Core_Closed_%7C_SDK_%26_Scripts_MIT-7c4dff?style=flat-square)](LICENSE)

[Gallery](#gallery) · **[Beginner's Addons & Customization Guide](docs/ADDONS_AND_CUSTOMIZATION_GUIDE.md)** · [Install](#install-3-steps--all-in-one-no-rust-needed) · [Co-Op Guide](#how-to-test--play-online-p2p-co-op-experimental) · [Plugins, Scripts & Languages](#native-rust-plugin-sdk-v2-scripts--language-packs) · [Controls](#controls) · [Changelog](CHANGELOG.md) · [Known Issues](docs/KNOWN_ISSUES.md) · [Discord](https://discord.gg/P5yrCNCDFT)

</div>

> [!TIP]
> **New to modding or want to customize Menyoo?** Read our plain-English **[Beginner's Guide to Addons, Scripts, Themes, Sounds, Languages & Plugins](docs/ADDONS_AND_CUSTOMIZATION_GUIDE.md)** — zero coding required for `.ms` scripts, custom keybinds, themes, custom `.wav` sounds, translations, or sharing outfits/vehicles/maps!
>
> **Open Addons, Hardened Core (`v3.1.9+`):** Starting with `v3.1.9`, the compiled `dxgi.dll` core binary is closed-source and ships with all **1,256 Schema v44 definitions packed inside a zero-string binary table** (no plain-text `rvas.json` needed — optional disk overrides still supported!). Our **Plugin SDK v2, cross-platform `menyoo-mp-proto` (`MYCP` v3 / `MYRL` v1 + C99 header), standalone `menyoo-relay` server, starter `.ms` scripts, 100%-complete `en-US.json` + 5 translated language packs (`es-ES`, `fr-FR`, `pt-BR`, `tr-TR`, `zh-CN` — `3,449` strings each), installer, and guides remain 100% open & free (MIT)**.

---

Universal DirectX 12 mod menu overlay & trainer framework in pure Rust. Drop-in **`dxgi.dll`** works across DX12 games, multi-fork runners, and **DLSS-FG / FSR 3 Frame-Gen / Multi-Frame-Gen / Streamline / Fullscreen / ReShade / OptiScaler / Ultrawide** proxy layers (`dxgi_chain.dll` / `dxgi_orig.dll` / `dxgi.dll.bak` self-forwarder-safe chaining + direct `System32\dxgi.dll` VRAM adapter factory polling, zero static `d3d12.dll` boot import, direct swapchain `WM_KEYDOWN` `F7` trigger, CWD-independent asset resolution, SDR, HDR10, scRGB FP16 with peak-preserving Post-FX) with true `0.00 ms` closed-menu GPU passthrough, **Built-In Zero-String Packed Binary Schema v44 Table (`1,256` active definitions, `< 0.02 ms` load, zero plain-text `rvas.json` required + optional disk override)**, **Multiplayer v4 (`MYCP` v3 + `MYRL` v1 — 6-character Room Codes, 1-click Built-In Local Relay + standalone `relay\menyoo-relay.exe`, NAT hole-punching + transparent relay fallback, Auto-Teleport to Host on Join, 3-tier velocity-blended jitter-buffer physics, live vehicle steering/throttle/brake/lights/siren/doors + change-driven custom mods/paint/outfit state bags, Stand/Crouch/Prone stance, upper-body aiming IK, clean ragdoll, multi-seat boarding, real PvP weapon damage, TRUE Story Mode Co-Op with Cutscene Safety Guard & shared mission-enemy damage, Instant "Together" HUD with Off-Screen Friend Compass & Press `T` Live In-Game Chat, Fun Party Modes [Chaos Together, Instant Waypoint Street Race 3-2-1-GO!, Car Sumo / Infected Tag `[IT]`, Shared Spooner Stunt Maps], and `[PC]`/`[PS5]` cross-play wire readiness)**, **Native Built-In First-Person Camera (Real Legs & Viewmodel)**, **GameSir & Axis-Less WinMM Anti-Drift Fix**, **Anti-Overflow `$250M`/Container (`$1.0B` Total) Cash Caps with Legacy `$2B` Save Auto-Repair & Multi-Account Remove Cash**, **Real Bullet-Impact Explosive/Fire Ammo, Explosive Melee & Jump-Edge Super Jump**, **God Mode `Keep Dirt / Blood / Wounds`, `Allow Weapons Everywhere (Clubs / Interiors)`, `Hurt Protected NPCs`, `Reset Tiredness / Clear Eye-Bags` & `NPC Health / Toughness (1.0x–10.0x)`**, **Custom Per-Feature Single-Key Hotkeys (`Settings -> Custom Keybinds`)**, **Weapon Loadout Presets & Save**, **Separated Ped Skin Categories + 1-Click Copy Hash (`0x...`) + Apply Wardrobe Component Hash/ID**, **MPH / KM/H Speedometer**, **10x / 25x Flight Speed Ceiling**, **zero boot-time render/skin hooks**, & **non-blocking Idle `GpuSurface` Reclamation (`0.0 MB` VRAM ~10s after closing — even with Post-FX/Telemetry ON — instant `0 ms` reopen with ABA-free unconditional `B8G8R8A8_TYPELESS` SRVs)** + **Pure Non-Blocking Async Vehicle/Ped/Prop Model Streaming** *(eliminates re-entrant streaming/render flushes on uncached vehicle spawns across frame-gen & multi-fork runners, paired with zero-heap non-VEH `[Menyoo Crash]` RVA & `[Menyoo VehSpawn]` breadcrumbs)* + **lazy `waveOutOpen` / 20s idle `waveOutClose` click-free audio** *(immediate close on mute/disable)*, a **4-slot ring-buffered partial `D3D12_BOX` renderer** (`0.518 ms` warm Modern UI / `0.041 ms` HUD, `-88.4%` to `-99.4%` upload bandwidth, `0` idle Modern UI glare redraws, balanced long-title layout & 2-line ellipsis footer across all 6 languages), **True Zero-Explosion Crosshair-Lock Aimbot (`camOrbitController` + `SKEL_Head` in 3P & 1P) & Real-Shot Triggerbot**, **Focus-Only Infinite Focus & Stamina-Only Infinite Stamina**, **Save-Persisted Live Gym Cardio / Strength / Focus Modifiers (`Lv.1–5` / `100/100`)**, **Live Reversible Sky & Atmosphere Color (`RGB`) + Wind Speed (`0–40 m/s`) & Wind Direction (`0–345°`)**, **3 Superpowers** *(**Super Punch**, **Control-Style Telekinesis** with unarmed-`LT` NPC-greeting protection, plus **Spawn Random Small Prop Above Crosshair**)*, **Animated Clickable Header Magnifying Glass Search Button**, **Direct-HID DualSense & DualShock 4 Phone-Bleed Isolation + `Block ALL Game Input While Menu Open` Default ON**, **Native `No Vehicle Camera Auto-Center` (Verified ON/OFF Restore + Passenger Support)**, **Real Native Gym `Muscle Definition (Abs/Flex)`**, **True Center-Locked No-Clip Flight**, **Native Seamless Player Height / Scale (`0.35x–3.00x`)**, **Motorbike Seatbelt & Windscreen Immunity**, **1-Click `Become Nearest NPC (Swap Model)`**, **Data-Driven `VIP Nightlife & Party Hub`**, **Reorganized `Menyoo Customs` with 160 Named Classic Paints, Curated `211`-Category Auto-Scanned Body/LSC Mods & Named Performance Upgrades**, **Master 1-Click `Reset Everything to Default (Vanilla)`**, **Live Criminal Profiles (Both Protagonists + Verified Native Lock)**, **`Disable Cinematic Slow-Mo Cams`**, **Direct In-VM Story Mission Replay Launcher**, **True World-Flooding Sea Level**, **Live Front & Rear License Plate Editor**, **Global Menu Search (`Ctrl + F`)**, **TRUE Rainbomizer v3**, **Native Plugin SDK v2 (`API_VERSION = 2`) & Zero-Compile `.ms` Script Runner**, **6 Full Language Packs (`en-US`, `es-ES`, `fr-FR`, `pt-BR`, `tr-TR`, `zh-CN` — `3,449` strings each, `0.00 ms` atomic English bypass)**, **Object Spooner 6-DOF Attachments & Stunt Maps**, **Live Pause Menu Map Fog of War Unlock**, **Visible Dual-Layer 3D Backpack & Duffel Carry Bags**, **Real `LocoController` Movement Styles**, **22 Fun Gun Mods**, **Custom Teleport Bookmarks & 152-Location World Atlas**, **Gender & Grooming-Filtered Wardrobe (`9,987` items / `353` outfits)**, **Modern Revamp Rounded Glass UI** *(23 SDF vector icons & 16 themes)*, Schema **v44** (`1,256` built-in active definitions, `211` curated vehicle mod categories) & Schema **v6** `names.json` (`15,969` entries), **27-Slider Body Sculptor & 1,458-Item Tattoo Studio**, **Play As Animals (`261` Wildlife)**, and **Zombie Apocalypse Mode**.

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

> [!IMPORTANT]
> **Where `dxgi.dll` MUST go:** Drop **`dxgi.dll`** + **`menyooStuff\`** directly next to your DirectX 12 **engine `.exe`**! If your setup has a **`\bin\`** subfolder containing the DX12 `.exe`, install into **`\bin\`** — **NOT** the outer game-data folder. Or simply double-click **`Install-Menyoo.cmd`** and press **`1`** to auto-detect **`\bin\`** and chain any existing third-party `dxgi.dll` (camera / ultrawide / ReShade / OptiScaler) safely as **`dxgi_chain.dll`** automatically!

1. Download **`Menyoo-DX12-v3.3.4-Windows-x64.zip`** from **[Releases](https://github.com/joeplenty/menyoo-dx12/releases)** and unzip it.
2. Double-click **`Install-Menyoo.cmd`** and press **`1`** *(auto-detects your DirectX 12 `.exe` and `\bin\` folders in `~1 s`, clears Windows Mark-of-the-Web automatically, handles `[brackets]`/spaces safely, preserves any existing third-party `dxgi.dll` as `dxgi_chain.dll` for auto-chaining, protects `launch.ps1`/`menu.ps1`/`start.ps1` launchers from auto-deleting `dxgi.dll` with automatic backup/uninstall restore, detects conflicting `ultrawide\dxgi.dll` files with 1-key chaining, and offers an optional Co-Op UDP `7788/27016/27019` Windows Firewall rule `[4]`)*.
3. Pick the folder containing your Windows DirectX 12 **engine / game `.exe`** *(if you use a desktop GUI launcher that unpacks or runs the engine `.exe` in another folder, `Install-Menyoo.cmd` automatically detects the real DirectX 12 engine folder and offers to redirect there!)*, then launch normally and press **`F7`** (or **`RB + D-Pad Down`** on Xbox / **`R1 + D-Pad Down`** on PS5 DualSense & PS4 DualShock — customizable or toggleable OFF in **`Settings → Controller Open Combo`**!).

- **Everything is included** in the Release zip (`dxgi.dll` with built-in Schema v44 definitions, native-DPI 1440p & 4K UI rasterization, zero static `d3d12.dll` boot import, standalone **`relay\menyoo-relay.exe`** room-code relay server, `menyooStuff\names.json` with `9,155` named vehicle mods & `151` weapons, `menyooConfig.ini`, complete English master `en-US.json` + 5 full language packs `menyooStuff\languages\` incl. Simplified Chinese `zh-CN` at `3,464` strings each, starter scripts `menyooStuff\scripts\`, `docs\ADDONS_AND_CUSTOMIZATION_GUIDE.md`, `menyooStuff\Maps\`, 32 studio preview cards with per-item PNG override support, `Install-Menyoo.cmd` with automatic `launch.ps1`/`menu.ps1`/`start.ps1` protection, and root **`Uninstall-Menyoo.cmd`**). You can also **drag-and-drop** `dxgi.dll` + `menyooStuff\` straight into your runner/game `.exe` folder manually.
- **Optional `320×512` Portrait Info Cards Add-On Pack (PR `#10` by `@NovoLokoLabs`):** Download **`Menyoo-DX12-InfoCards-Pack-v1.0.zip`** from Releases (`600` vehicle + `207` weapon offline portrait cards), drop its `menyooStuff\Cards\` folder next to `dxgi.dll` (or extract into your Release folder before running `Install-Menyoo.cmd`), and turn ON **`Settings → Show Item Preview PNGs`** in-game!
- **Third-Party `dxgi.dll` Mods (Camera / Ultrawide / ReShade / OptiScaler / Special K):** Any existing non-Menyoo `dxgi.dll` is automatically preserved as **`dxgi_chain.dll`** (or `dxgi.dll.bak`) and chain-loaded on startup so both mods work together, then cleanly restored if you uninstall!
- **Uninstall:** Double-click **`Uninstall-Menyoo.cmd`** right inside the unzipped Release folder (or inside your game folder) — it auto-detects installed engine folders and cleanly removes `dxgi.dll`, `menyooStuff`, and `Uninstall-Menyoo.cmd` without touching your game files or saves!
- **Desktop preview (no game):** Run `Install-Menyoo.cmd` and pick **`2`**.
- **Building from source:** Install [Rust](https://rustup.rs/) and run `Install-Menyoo.cmd`.

See **[docs/INSTALL.md](docs/INSTALL.md)** for CLI flags / Rust crate embedding and **[docs/KNOWN_ISSUES.md](docs/KNOWN_ISSUES.md)** for fixes.

## How to Test & Play Online (P2P Co-Op) `[EXPERIMENTAL]`

Open **`Main Menu → Online (P2P Co-Op)`** (`Multiplayer v4`, `0.00 ms` solo / offline overhead, unified `MYCP` v3 + `MYRL` v1 protocol with `[PC]`/`[PS5]` cross-play wire readiness):

1. **Instant 6-Character Room Codes (Easiest — Zero Port Forwarding!):**
   - **Host (1-Click Embedded Relay):** Select **`Start Local Relay + Create Room`** — spins up a built-in local relay server, generates a 6-character code (e.g. `K7M-9P2`), and copies it straight to your clipboard!
   - **Host (Dedicated Relay Server):** Run **`relay\menyoo-relay.exe --bind 0.0.0.0:27019`** on any PC/VPS, point **`Relay Server (...)`** to `<ip>:27019`, and click **`Create Room (6-Char Code)`**.
   - **Friends Join:** Click **`Join by Room Code...`**, enter `K7M-9P2` (automatic UDP NAT hole-punching with transparent relay fallback), and **`Auto-Teleport to Host on Join`** warps you right beside your friend!
2. **Instant "Together" HUD, Press `T` Live Chat & Real PvP:**
   - **Off-Screen Friend Compass:** Sleek screen-edge directional arrows track friends (`[PC]`/`[PS5]`), yellow Story objectives, and cyan Race finish lines without blocking the HUD.
   - **Live In-Game Chat (`T`):** Press **`T`** anytime in-game while connected to chat (6 fading bottom-left lines, cleanly above toasts).
   - **Real PvP (`Friendly Fire`):** Toggle ON for live weapon damage & lethal ragdoll between friends; use 1-click **`Summon All Friends Here`**, **`Teleport to Friend`**, and **`Board Friend's Car`**.
3. **Story Mode Co-Op & Fun Party Modes:**
   - **`Online → Story Mode Co-Op`:** Syncs Host mission objectives, wanted level, shared `pop_type == 5` mission-enemy damage, automatic **Cutscene Safety Guard** (pauses warps/PvP during cutscenes so scripts never desync), and **`Vote Skip Cutscene`**.
   - **`Online → Party Modes`:** 1-click **`Start Chaos Together (Synced)`**, **`Start Waypoint Street Race`** (`3... 2... 1... GO!` + live `1st / 2nd / 3rd` standings), **`Start Car Sumo / Infected Tag`** (`[IT]` crown tag), and **`Sync Spooner Stunt Map to Friends`**.
4. **Same-Wi-Fi LAN / Direct IPv6 / Solo `[::1]` Loopback:**
   - Click **`Host Lobby (LAN + IPv6)`** for 1-click **`Nearby LAN Hosts`** discovery (`UDP 27016`) or direct IPv4/IPv6 join, or toggle **`Loopback Test Peer ([::1] IPv6)`** for solo local verification. *(Need Windows Firewall access? Run **`Install-Menyoo.cmd`** → **`[4]`** to allow UDP `7788, 27016 & 27019`.)*

## Native Rust Plugin SDK v2, Scripts & Language Packs

Extend and customize Menyoo DX12 without recompiling `dxgi.dll` — pick **Option A** (30 seconds, Notepad only) or **Option B** (full native Rust or C/C++ `.dll` plugin):

### Option A: Zero-Compile `.ms` Scripts (30 Seconds — Notepad Only!)
1. Create a plain-text file **`menyooStuff\scripts\my_script.ms`** in Notepad:
   ```text
   # My First Menyoo Script
   notify My Script | Engaging Golden Hour & God Mode!
   god_mode on
   never_wanted on
   set_time 18 30
   repeat 2
     set_time_scale 0.50
     wait 500
     set_time_scale 1.00
     wait 350
   end
   notify My Script | Done!
   ```
2. Press **`Ctrl + F7`** in-game to hot-reload, then run it from **`Main Menu → Scripts & Macros`** (`0.00 ms` idle; ships with **`demo_stunt_boost.ms`**; supports `notify`, `wait`, `teleport`, `spawn_vehicle`, `spawn_ped`, `give_item`, `equip_item`, `set_weather`, `set_time`, `set_time_scale`, `god_mode`, `never_wanted`, `rainbomizer_traffic`, `rainbomizer_peds`, and nested `repeat <N> ... end`).

### Option B: Native 64-Bit `.dll` Plugins (`menyooStuff/plugins/` — SDK v2)
- Drop any compiled 64-bit Windows **`*.dll`** into **`menyooStuff/plugins/`** (auto-loaded when `[plugins] enabled = true`; hot-reload/unload live from **`Main Menu → Plugins`**; diagnostics in **`menyooStuff/plugins.log`**; **`0.00 ms`** overhead when empty).
- **Rust (Recommended — Safe SDK v2):** Cleanroom **`crates/menyoo-plugin-sdk`** (`MENYOO_PLUGIN_API_VERSION = 2`, 100% v1 backwards-compatible) exposes 24 C-ABI callbacks including **nested child submenus (`register_child_submenu`)**, world/spawn/time/weather actions (`spawn_vehicle`, `spawn_ped`, `give_item`, `equip_wardrobe_item`, `set_weather`, `set_time`, `set_time_scale`), and **custom 2D HUD overlays (`draw_overlay_rect`, `draw_overlay_text`)**. Copy or edit **`examples/hello-plugin/src/lib.rs`** and run:
  ```powershell
  cargo build --release -p hello-plugin
  ```
  Then drop **`target\release\hello_plugin.dll`** into **`menyooStuff\plugins\`**!
- **C / C++ (Zero Dependencies — Direct C-ABI v2):** Export `menyoo_plugin_init(const MenyooPluginApi* api, MenyooPluginInfo* out_info)` (returning `0` on success; optional `menyoo_plugin_tick()` and `menyoo_plugin_shutdown()`), call `api->register_submenu(...)` + `api->add_action(...)` against the exact struct layout in `crates/menyoo-plugin-sdk/src/lib.rs`, compile with `cl /LD /O2 my_plugin.c` (MSVC) or `gcc -shared -O2 my_plugin.c -o my_plugin.dll` (MinGW x64), and drop the DLL into **`menyooStuff\plugins\`** (a complete copy-pasteable 25-line C template is also included in **`menyooStuff\plugins\README.txt`**!).

### Community Language Packs (`menyooStuff/languages/*.json`)
- Switch live in **`Settings → Menu Language`** (`0.00 ms` atomic English bypass; hot-reload with **`Ctrl + F7`**). Ships with 100%-complete **English (`en-US.json`)**, **Español (`es-ES.json`)**, **Français (`fr-FR.json`)**, **Português (BR) (`pt-BR.json`)**, **Türkçe (`tr-TR.json`)**, and **Simplified Chinese (`zh-CN.json`)** (**`3,449`** strings each, 100% key parity across all 6 packs).
- Want to customize scripts, sounds, themes, translations, or build your first addon? See our step-by-step **[Beginner's Guide to Addons & Customization](docs/ADDONS_AND_CUSTOMIZATION_GUIDE.md)**!

## Controls

| Action | Keyboard | Controller (Xbox / PlayStation) |
| :--- | :--- | :--- |
| Open / Close | `F7` *(customizable)* | `RB + D-Pad Down` / `R1 + D-Pad Down` *(rebindable or toggleable OFF in Settings)* |
| Navigate *(isolated from game)* | Arrows / Numpad `8 2 4 6` | `D-Pad` |
| Select / Back *(isolated from game)* | `Enter` / `Backspace` | `A` / `B` · `✕` / `◯` |
| Page Scroll | `PageUp` / `PageDown` | `LB` / `RB` · `L1` / `R1` |
| Search / Text Prompt | Type normally *(game keyboard locked; `Esc` closes prompt without pausing)* | — |
| Warp to Waypoint / Manager | `F6` / `Shift + F6` *(works with menu closed)* | — |
| Reload `rvas.json`, `names.json`, languages & scripts | `Ctrl + F7` | — |
| Live In-Game Co-Op Chat *(while connected)* | `T` *(menu closed; Enter sends, Esc cancels)* | — |
| FreeCam / Photo Cam & Roll | `WASD` + `Space`/`Ctrl` · Roll `Q`/`E` · **Mouse-Look** *(rebindable in Settings → FreeCam Keybinds)* | Left Stick + Triggers · Roll `LB`/`RB` · `L1`/`R1` |
| First-Person Mode | **Player Options → First-Person & Camera** | Same |
| Fun Gun | `LMB` | `RT` / `R2` |

## Tests
```powershell
cargo build --release
cargo test
```
