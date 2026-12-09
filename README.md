# Menyoo DX12

A DirectX 12 trainer, overlay, and co-op mod menu for Windows.

[Download Latest](https://github.com/joeplenty/menyoo-dx12/releases/latest) · [Install Guide](docs/INSTALL.md) · [Features](docs/FEATURES.md) · [Multiplayer](docs/MULTIPLAYER.md) · [Changelog](CHANGELOG.md) · [Discord](https://discord.gg/P5yrCNCDFT)

<img src="docs/screenshots/ui_01_overview.png" alt="Menyoo DX12" width="100%"/>

## Install

1. Download **`Menyoo-DX12-v3.4.3-Windows-x64.zip`** from [Releases](https://github.com/joeplenty/menyoo-dx12/releases/latest) (NOT GitHub's "Code -> Download ZIP" — no Rust or `Cargo.toml` needed) and extract it.
2. Double-click **`Install-Menyoo.cmd`**, press **`1`**, and pick your launcher / runner folder (NOT your raw game files folder) — or copy `dxgi.dll` as **`MenyooDX12.dll`** into a runner's `mods\` folder along with `menyooStuff\`.
3. Launch normally and press **`F7`** (or **`RB + D-Pad Down`** / **`R1 + D-Pad Down`** on controller).

Existing `dxgi.dll` mods (ultrawide, camera, ReShade, upscalers) are chained automatically, and `Uninstall-Menyoo.cmd` removes Menyoo and restores backups cleanly.

## Highlights

- **Multiplayer Co-Op:** Play with friends using 6-character room codes, PvP, street races, car sumo, and `T` chat over LAN, ZeroTier, Hamachi, Tailscale, port forwarding, or a hosted relay. See [docs/MULTIPLAYER.md](docs/MULTIPLAYER.md).
- **Native 4K DX12 Overlay:** Renders cleanly inside the game with no idle FPS or VRAM cost, HDR support, and 807 bundled vehicle and weapon portrait stat cards (by `@NovoLokoLabs`) enabled out of the box.
- **Vehicle Customization:** Apply mod-shop parts, nitrous, RGB paint, and neon anywhere outside garages.
- **Cash & Phone Banking:** Edit Pocket, Checking, Phone Savings, and Safe balances live with custom caps.
- **First-Person, Telekinesis & Spooner:** Built-in first-person camera, superpowers, fun guns, and a 6-DOF object spooner.
- **Plugins, Scripts & Controllers:** Supports Rust and C/C++ plugins, `.ms` scripts, native DualSense without DS4Windows, and 6 languages.

## Controls

| Action | Keyboard | Controller |
| :--- | :--- | :--- |
| Open / Close | `F7` | `RB + D-Pad Down` / `R1 + D-Pad Down` |
| Navigate | Arrows / Numpad `8 2 4 6` | `D-Pad` |
| Select / Back | `Enter` / `Backspace` | `A` / `B` · `Cross` / `Circle` |
| Waypoint Warp / FreeCam | `F6` / `WASD` + Mouse | Left Stick + Triggers |
| Co-Op Chat | `T` | — |

If your launcher already uses `F7`, change `open_key` under `[settings]` in `menyooStuff\menyooConfig.ini` (for example `open_key = F4` or `Insert`) or rebind it in-game under **Settings**.

## Docs & Source

- Guides: [Install Guide](docs/INSTALL.md) · [Full Features](docs/FEATURES.md) · [Multiplayer Guide](docs/MULTIPLAYER.md) · [Troubleshooting](docs/TROUBLESHOOTING.md) · [Addons & Scripts](docs/ADDONS_AND_CUSTOMIZATION_GUIDE.md) · [Known Issues](docs/KNOWN_ISSUES.md)
- Source & License: The prebuilt `dxgi.dll` core is closed-source ([LICENSE](LICENSE)); the plugin SDK ([`crates/menyoo-plugin-sdk`](crates/menyoo-plugin-sdk)), multiplayer protocol & relay (`crates/menyoo-mp-proto`, `crates/menyoo-relay`), scripts, language packs, installer, and docs are MIT open-source.

Optional tips to support development: https://ko-fi.com/joetty
