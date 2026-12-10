# Full Feature Reference

## Overlay & Performance

- **Native 1080p / 1440p / 4K UI:** Crisp native-resolution rendering (no blurry upscale) with Modern and Classic themes plus SDR/HDR10/scRGB brightness support.
- **Zero Idle Cost:** Closing the menu drops GPU overhead to zero and frees overlay VRAM after ~10 seconds of idle time; audio opens lazily so there are no startup clicks.
- **Bundled Portrait Stat Cards:** Ships with **807 offline `320x512` portrait stat cards** (600 vehicles + 207 weapons, contributed by `@NovoLokoLabs`, PR `#10`) installed automatically to `menyooStuff\Cards\` and enabled by default with clean 1080p/1440p/4K screen bounds and safe list handling (toggle anytime under **Settings -> Show Item Preview PNGs**).
- **Inline Live Favourites, Reordering & Fast Paging (`#47`, `#57`, `#62`):** Quick-Pin or unpin any option with **`Tab`** (or controller **`Y` / `Triangle`** / **`X` / `Square`**), execute actions, flip toggles (with live ON/OFF status dots), and adjust sliders directly inside **Favourites** without jumping away, keep `[Source]` tags visible on long names, reorder pinned entries directly inside **Favourites** (grab-reorder or Move Up/Down, persisted immediately), and jump ±10 items with **`PgUp` / `PgDn`** on keyboard or shoulder buttons on controller. **Clear All Favourites** sits safely under **Settings** with 2-step inline confirmation on destructive actions, and **Remember Last Menu Location** (`#62`) restores your exact submenu and cursor position across close/reopen.
- **Mod & Launcher Compatibility + 1-Click Auto-Updater:** Universal across all DirectX 12 runners — chains existing `dxgi.dll` mods via `dxgi_chain.dll`, chains safely onto companion DX12 tick hooks, guards launcher `.ps1` scripts with PowerShell 5.1 UTF-8 BOM safety & AST verification, skips generic `*launcher.exe` GUI wrappers, auto-redacts Windows usernames in `menyoo_proxy.log`, ships with a built-in **`Update-Menyoo.cmd`** 1-click auto-updater (preserving 100% of user configs, saves, plugins, scripts, and chained DLLs), and runs as `mods\MenyooDX12.dll` (including mid-game injection via late-attach DX12 discovery) without touching `dxgi.dll`.

## Vehicles, Cash & Gameplay

- **Vehicle Mod Shop (`Menyoo Customs`), Driving & Persistence (`#51`, `#63`, `#65`):** Install mod-shop parts outside garages backed by **`27,400` humanized vehicle mod & slot names** (clean body-kit replacement with zero stacking, safe bitfield preservation, and wrecked/burnt mod filtering), **Auto-Drive to Waypoint & Cruise Mode** (tracks live map waypoints with status readout and automatic disengagement on arrival or vehicle exit), **Manual Transmission** (native gearbox min/max gear clamping with zero auto-shift fighting, `]`/`PageUp` Shift Up, `[`/`PageDown` Shift Down, and a live Speedometer gear pill `G1..G8`/`R` / `M1..M8`/`MR`), **Infinite Nitro / Rocket Boost** (throttle-gated zero-creep exhaust flames & high-speed acceleration without fuel-rate corruption), 1-Click Max Out with lowered suspension, Infinite Fuel, Enter Nearest RV Interior, custom RGB paint, neon underglow, license plates, safe window tint, tire grip, cosmetic + engine Auto-Repair (fixes mirrors, bumpers, windows, and deformation with zero pristine-car spam), immediately drivable spawned cars with GPS theft alarms disarmed and anti-despawn persistence, 1-click **Claim / Make Vehicle Personal** (with native player ownership) + **Auto-Claim Spawned Vehicles**, and **Saved Vehicles** with diff-only mod replay preserving RGB paint, custom plate text, and all installed upgrades.
- **4-Account Cash & Phone Banking (`Player Options -> Cash & Bank`):** Edit **Pocket Cash**, **Checking / Wallet**, **Phone Savings** (updates the Phone Banking UI immediately), and **Safe / Stash Bag** independently, with live cap readouts, persisted custom caps, save/reload preservation for over-cap balances, and Pocket Cash preservation across model swaps.
- **Cameras, Visuals & HUD (`#45`, `#49`, `#57`, `#59`):** Built-in First-Person mode with real legs and viewmodels, **First-Person in Vehicle Only** (auto-switches cleanly between driving and on-foot), zero-overhead **Disable Vignette** (clears all active vignette slots) and **Disable Depth of Field (DoF)** PostFX toggles, **Minimap / Radar Zoom** (`0.25x–4.00x`) + **Enhanced Radar**, **Reveal Full Map** (`#45`), **Speedometer In-Vehicle Only**, **Ultrawide Edge** (`16:9 Safe Edge` / `Full Screen Edge`), **Auto Weather Cycle** (`30s–60m`), per-scenario Walk/Armed/Aim/Drive camera offsets and FOV, detached Photo/Drone camera with roll and mouse-look, No-Clip flight, and toggleable vehicle camera auto-center.
- **Superpowers, Weapons, Loadouts, Animals & World:** Control-style telekinesis, Super Punch, 360° Super Run, native Super Jump & Explosive/Fire Ammo/Melee, No Recoil & Perfect Accuracy, **Saved Weapon Loadouts** (save/equip/delete 4-weapon presets under `menyooStuff\Loadouts\`), **Remove Current Weapon**, Skyfall, 22 Fun Guns, Aimbot/Triggerbot, deadlock-free Unlimited Dismemberment with Head/Limb separation & weapon-group filtering, **Native Per-Species Animal Attack Animations & Roar/Warn** (with crash-free animal-to-human swaps), **Recruit Closest NPC as Bodyguard**, **Rank-Pinned Karma** (pin Karma to any chosen rank/score continuously without forcing native Irredeemable lock), **Population Density** controls, reliable ground-snapping **Waypoint Teleport**, experimental Fallen Snow GPU override + Hail weather, Carry Dismembered Corpses, Zombie Apocalypse, and a 6-DOF Object Spooner with shareable stunt maps.
- **Wardrobe, Body Profiles & Appearance (`#38`, `#44`):** Wear NPC appearances while keeping protagonist animations, **Separate Protagonist Body Profiles** (independent height/physique per character slot), **Head Scale Anti-Shrink Protection** across hats, glasses, and two-handed weapons, **Full Outfit Save & Load** (46+ appearance slots + body/grooming/tattoos), searchable NPCs, walk styles + Combat Walk/Jog/Sprint, gender-filtered wardrobe, full native outfit composition for stripped NPCs with skin-tone matching, tattoo clarity, LOD persistence, and preserved custom protagonist appearance on restore, plus Rainbomizer and Timed Randomizer Chaos Events.
- **Quality of Life:** Unlocking cars protects your personal vehicle's ownership and trunk, and `Tap R3 for Random Voice` is opt-in (OFF by default).

## Controllers & Languages

- **Native Controller Isolation, Keyboard-Only Mode & Passthrough (`#60`):** Works with DualSense (USB & Bluetooth, including hardened closed-to-open combo detection), DualShock 4, XInput, Switch Pro, 8BitDo, GameSir, and Hall-Effect keyboards without DS4Windows. Game input is blocked while the menu is open (or enable **Controller Passthrough While Open** to keep triggers/sticks active), and **Keyboard-Only Mode** (`controller_support = false`) skips all controller/HID hooks and polling completely.
- **Order-Sensitive Custom Hotkeys (`#48`):** Rebind the keyboard open key (default `F7`) or controller combo (default `RB + D-Pad Down` / `R1 + D-Pad Down`, or turn controller toggle OFF) in **Settings**. Asymmetric combos respect press order (`RB + D-Pad Left` is distinct from `D-Pad Left + RB`), while symmetric combos (`LB + RB`, `L3 + R3`) work in either order.
- **Multiplayer Free-Roam & Public Lobbies (`#52`, `#54`):** Built-in Local Relay (`:27019`), Public Lobbies Browser (`2–16` players), 1-click Clipboard Quick-Join, Fair Play (`Disable God Mode in Lobby`), Host Kick/Ban + K/D & RTT scoreboard, Minimap Player Blips, top-center Session Bar, Live Killfeed, adjustable Synced NPC Cap (`0–32`), adaptive high-latency interpolation, and smooth animated peer walking and vehicle seating. See [Multiplayer Guide](MULTIPLAYER.md).
- **Expanded Catalog & 7 Complete Languages:** External catalog bundles **`43,747`** curated entries (`27,400` vehicle mods & live hashes, `10,259` wardrobe items, `2,714` characters including searchable Alien ped, and `379` stats, enriched with NotHGM's MIT hash database). Switch live under **Settings -> Menu Language** between English (`en-US`), Español (`es-ES`), Français (`fr-FR`), Italiano (`it-IT`), Português BR (`pt-BR`), Türkçe (`tr-TR`), and Simplified Chinese (`zh-CN`) (`3,861` keys × 7, 100% parity).

## Scripts & Plugins

### `.ms` Scripts (No Compiler Needed)

Drop a plain-text `.ms` file into `menyooStuff\scripts\` (example: `my_script.ms`):

```text
# My First Script
notify My Script | Starting!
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

Press **`Ctrl + F7`** in-game to hot-reload, then run it from **Main Menu -> Scripts & Macros**.

### Native `.dll` Plugins (`menyooStuff\plugins\`)

- **Rust:** Use the MIT SDK v3 in [`crates/menyoo-plugin-sdk`](../crates/menyoo-plugin-sdk) (see `examples/hello-plugin`), build with `cargo build --release -p hello-plugin`, and drop `hello_plugin.dll` into `menyooStuff\plugins\`.
- **C / C++:** Export `menyoo_plugin_init` (see the copy-paste example in `menyooStuff\plugins\README.txt`), compile as a 64-bit DLL, and drop it into `menyooStuff\plugins\`.
- Hot-reload or unload plugins live from **Main Menu -> Plugins**.

## Screenshots

<img src="screenshots/ui_01_overview.png" width="100%"/>

<table>
  <tr>
    <td><img src="screenshots/ui_02_customs_neon.png" width="100%"/></td>
    <td><img src="screenshots/ui_03_armory_squad.png" width="100%"/></td>
  </tr>
</table>

<img src="screenshots/ui_04_world_themes.png" width="100%"/>

## More Docs

- [Install Guide](INSTALL.md)
- [Multiplayer Guide](MULTIPLAYER.md)
- [Addons & Customization Guide](ADDONS_AND_CUSTOMIZATION_GUIDE.md)
- [Known Issues](KNOWN_ISSUES.md)
