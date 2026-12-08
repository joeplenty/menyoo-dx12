# Full Feature Reference

## Overlay & Performance

- **Native 1080p / 1440p / 4K UI:** Crisp native-resolution rendering (no blurry upscale) with Modern and Classic themes plus SDR/HDR10/scRGB brightness support.
- **Zero Idle Cost:** Closing the menu drops GPU overhead to zero and frees overlay VRAM after ~10 seconds of idle time; audio opens lazily so there are no startup clicks.
- **Bundled Portrait Stat Cards:** Ships with **807 offline `320x512` portrait stat cards** (600 vehicles + 207 weapons, contributed by `@NovoLokoLabs`, PR `#10`) installed automatically to `menyooStuff\Cards\` and enabled by default (toggle anytime under **Settings -> Show Item Preview PNGs**).
- **Favourites UX & Fast Paging (`#47`):** Quick-Pin or unpin any option with **`Tab`** (or **`Y`** / **`Triangle`**), grab and reorder pinned entries directly inside **Favourites** with **`Space`** (or **`X`** / **`Square`**) using the live **`[MOVING]`** badge and **`Drop` / `Move`** prompt, and jump ±10 items with **`PgUp` / `PgDn`** (or **`LB` / `RB`** / **`L1` / `R1`**).
- **Mod & Launcher Compatibility:** Universal across all DirectX 12 runners — chains existing `dxgi.dll` mods via `dxgi_chain.dll`, chains safely onto companion DX12 tick hooks, guards launcher `.ps1` scripts with PowerShell 5.1 UTF-8 BOM safety & AST verification, skips GUI wrapper launchers, reports live attach diagnostics in **Session & Game Info**, and runs as `mods\MenyooDX12.dll` (including mid-game injection via late-attach DX12 discovery) without touching `dxgi.dll`.

## Vehicles, Cash & Gameplay

- **Vehicle Mod Shop (`Menyoo Customs`):** Install mod-shop parts outside garages (with wrecked/burnt mod filtering), real Nitrous Boost (`L3 + RT`), 1-Click Max Out with lowered suspension, Infinite Fuel, Enter Nearest RV Interior, custom RGB paint, neon underglow, license plates, window tint, tire grip, native damage/door/wheel Auto-Repair (zero pristine-car spam), immediately drivable spawned cars even with `Unlock All Cars` OFF, and Saved Vehicles.
- **4-Account Cash & Phone Banking (`Player Options -> Cash & Bank`):** Edit **Pocket Cash**, **Checking / Wallet**, **Phone Savings** (updates the Phone Banking UI immediately), and **Safe / Stash Bag** independently, with live cap readouts, persisted custom caps, and save/reload preservation for over-cap balances.
- **Cameras:** Built-in First-Person mode with real legs and viewmodels, per-scenario Walk/Armed/Aim/Drive camera offsets and FOV, detached Photo/Drone camera with roll and mouse-look, No-Clip flight, and toggleable vehicle camera auto-center.
- **Superpowers, Weapons & Spooner:** Control-style telekinesis, Super Punch, native Super Jump & Explosive/Fire Ammo/Melee, No Recoil & Perfect Accuracy, Skyfall, 22 Fun Guns, Aimbot/Triggerbot, deadlock-free Unlimited Dismemberment with Head/Limb separation & weapon-group filtering, Carry Dismembered Corpses, Zombie Apocalypse, and a 6-DOF Object Spooner with shareable stunt maps.
- **Wardrobe, NPCs & Randomizer:** Wear NPC appearances while keeping protagonist animations, searchable NPCs, walk styles + Combat Walk/Jog/Sprint, gender-filtered wardrobe + Saved Outfits, full native outfit composition for stripped NPCs (including Strip Club Dancers) and protagonist body details without stripping hair/beard/makeup/tattoos, Rainbomizer, and Timed Randomizer Chaos Events.
- **Quality of Life:** Unlocking cars protects your personal vehicle's ownership and trunk, and `Tap R3 for Random Voice` is opt-in (OFF by default).

## Controllers & Languages

- **Native Controller Isolation:** Works with DualSense (USB & Bluetooth), DualShock 4, XInput, Switch Pro, 8BitDo, GameSir, and Hall-Effect keyboards without DS4Windows. Game input is blocked while the menu is open so navigating never opens the phone or fires weapons.
- **Order-Sensitive Custom Hotkeys (`#48`):** Rebind the keyboard open key (default `F7`) or controller combo (default `RB + D-Pad Down` / `R1 + D-Pad Down`, or turn controller toggle OFF) in **Settings**. Asymmetric combos respect press order (`RB + D-Pad Left` is distinct from `D-Pad Left + RB`), while symmetric combos (`LB + RB`, `L3 + R3`) work in either order.
- **6 Complete Languages:** Switch live under **Settings -> Menu Language** between English (`en-US`), Español (`es-ES`), Français (`fr-FR`), Português BR (`pt-BR`), Türkçe (`tr-TR`), and Simplified Chinese (`zh-CN`) (`3,553` keys × 6, 100% parity).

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
