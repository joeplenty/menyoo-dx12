# Menyoo DX12

A modular DirectX 12 trainer, overlay, and 1:1 shared-world co-op mod menu for Windows.

[Download Latest](https://github.com/joeplenty/menyoo-dx12/releases/latest) · [Install Guide](docs/INSTALL.md) · [Features](docs/FEATURES.md) · [Multiplayer](docs/MULTIPLAYER.md) · [Changelog](CHANGELOG.md) · [Discord](https://discord.gg/P5yrCNCDFT)

<img src="docs/screenshots/ui_01_overview.png" alt="Menyoo DX12" width="100%"/>

## Install

1. Download **`Menyoo-DX12-v4.1.1-Windows-x64.zip`** from [Releases](https://github.com/joeplenty/menyoo-dx12/releases/latest) (NOT GitHub's "Code -> Download ZIP" — no Rust or `Cargo.toml` needed) and extract it.
2. Double-click **`Install-Menyoo.cmd`**, pick **`[1] Trainer`**, **`[2] Online Co-Op`**, or **`[3] Both`** (with optional Chaos & Fun Pack addon), and select your launcher / runner folder — or copy `dxgi.dll` as **`MenyooDX12.dll`** into a runner's `mods\` folder with `menyooStuff\`.
3. Launch normally and press **`F7`** (or **`RB + D-Pad Down`** / **`R1 + D-Pad Down`** on controller).

### Using alongside OptiScaler or another mod menu
- Run **`Install-Menyoo.cmd`** and pick **`[1] Install as version.dll`** when prompted — it leaves your existing `dxgi.dll` (OptiScaler, ReShade, another mod menu, or multiplayer loader) untouched so both run together automatically.
- **Never rename `dxgi.dll` to a random DLL name:** Windows checks DLL export tables, so arbitrary names will not load; always use **`version.dll`** (or **`mods\MenyooDX12.dll`** for `mods\` / ASI loaders) instead.
- **`Update-Menyoo.cmd`** hot-swaps updates in 1 click (preserving mode & saves) and **`Uninstall-Menyoo.cmd`** removes cleanly and restores all backups.

## Highlights

- **Menyoo Online (1:1 Shared World & Story Co-Op):** Ultra-clean 5-row menu with 1-click zero-config hosting (Official US & EU Relays, UPnP/NAT-PMP, Global IPv6, per-NIC LAN beacons), 1:1 gunfire, explosions, mission objectives, vehicle sirens/boarding/radio, 64+64 world sync, PvP, races, and `T` chat. See [docs/MULTIPLAYER.md](docs/MULTIPLAYER.md).
- **Native 4K / Ultrawide DX12 Overlay & Clean Menu:** Zero idle FPS/VRAM cost, HDR, unstretched 32:9 edge layout, top `Search` + `Favourites` navigation, live 3D hover preview, and zero AI clutter.
- **Vehicles, Cash & Banking:** Mod-shop parts (`27,400` named items), manual transmission (cars & bikes), auto-drive, nitrous, RGB paint, neon, plus live Pocket, Checking, Phone Savings, and Safe balances.
- **First-Person, Spooner, Plugins, Controllers & Languages:** Built-in first-person camera, 6-DOF object spooner, opt-in Chaos & Fun Pack (`addons\menyoo_chaos_pack.dll`), Rust/C/C++ SDK v5 plugins, `.ms` scripts, `keybinds.ini` (`F1–F24`), native DualSense without DS4Windows, and 8 languages.

## Controls

| Action | Keyboard | Controller |
| :--- | :--- | :--- |
| Open / Close | `F7` | `RB + D-Pad Down` / `R1 + D-Pad Down` |
| Navigate | Arrows / Numpad `8 2 4 6` | `D-Pad` |
| Select / Back | `Enter` / `Backspace` | `A` / `B` · `Cross` / `Circle` |
| Waypoint / FreeCam / Chat | `F6` / `WASD` + Mouse / `T` | Left Stick + Triggers |

If your launcher already uses `F7`, change `open_key` under `[settings]` in `menyooStuff\menyooConfig.ini` (for example `open_key = F4` or `Insert`) or rebind it in-game under **Settings**.

## Docs & Source

- Guides: [Install](docs/INSTALL.md) · [Features](docs/FEATURES.md) · [Multiplayer](docs/MULTIPLAYER.md) · [Plugin SDK](docs/PLUGIN_SDK.md) · [Relay Hosting](docs/RELAY_HOSTING.md) · [Wire Protocol](docs/MP_WIRE_PROTOCOL.md) · [Troubleshooting](docs/TROUBLESHOOTING.md) · [Addons](docs/ADDONS_AND_CUSTOMIZATION_GUIDE.md) · [Known Issues](docs/KNOWN_ISSUES.md)
- Source & License: The prebuilt `dxgi.dll` core is closed-source ([LICENSE](LICENSE)); the plugin SDK ([`crates/menyoo-plugin-sdk`](crates/menyoo-plugin-sdk)), multiplayer protocol & relay (`crates/menyoo-mp-proto`, `crates/menyoo-relay`), scripts, language packs, installer, and docs are MIT open-source.

Optional tips to support development: https://ko-fi.com/joetty
