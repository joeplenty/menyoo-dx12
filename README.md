<div align="center">

<img src="docs/hero.svg" alt="Menyoo DX12" width="100%"/>

[![Rust 2024](https://img.shields.io/badge/Rust-2024-f74c00?style=flat-square&logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![DirectX 12](https://img.shields.io/badge/DirectX_12-Universal_Proxy-00d4ff?style=flat-square&logo=windows&logoColor=white)](docs/INSTALL.md)
[![Schema v12](https://img.shields.io/badge/Schema-v12_(210_RVAs)-ff2e9f?style=flat-square)](config/rvas.example.json)
[![Discord](https://img.shields.io/badge/Discord-Join-5865F2?style=flat-square&logo=discord&logoColor=white)](https://discord.gg/P5yrCNCDFT)
[![MIT](https://img.shields.io/badge/License-MIT-7c4dff?style=flat-square)](LICENSE)

[Gallery](#gallery) · [Install](#install) · [Controls](#controls) · [Changelog](CHANGELOG.md) · [Known Issues](docs/KNOWN_ISSUES.md) · [Discord](https://discord.gg/P5yrCNCDFT)

</div>

---

Universal DirectX 12 mod menu overlay & trainer framework in pure Rust. Drop-in **`dxgi.dll`** works on any DX12 game or runner (SDR, HDR10, scRGB FP16, and ReShade/OptiScaler chaining) with `0.00 ms` closed-menu GPU overhead, **First-Person Mode**, **Detached Photo/Drone FreeCam**, customizable **FreeCam Keybinds**, native DX12 Vision Hax filters, studio preview cards, and external JSON offset schema (`Ctrl+F7` hot-reload).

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

1. Download **`Menyoo-DX12-v2.0.1-Windows-x64.zip`** from **[Releases](https://github.com/joeplenty/menyoo-dx12/releases)** and unzip it.
2. Double-click **`Install-Menyoo.cmd`** and press **`1`**.
3. Pick the folder containing your Windows DirectX 12 **runner / game `.exe`** *(if using an emulator/runner, pick the **runner `.exe` folder**, NOT the game data folder)*, then launch normally and press **`F7`** (or **`RB + D-Pad Left`**).

- **Everything is included** in the Release zip (`dxgi.dll`, `menyooStuff\rvas.json`, `menyooConfig.ini`, 32 studio preview cards, and `Uninstall-Menyoo.cmd`). You can also **drag-and-drop** `dxgi.dll` + `menyooStuff\` straight into your runner/game `.exe` folder manually.
- **ReShade / OptiScaler / Special K:** A third-party `dxgi.dll` backed up as `dxgi.dll.bak` (or named `dxgi_chain.dll`) is chain-loaded. A previous Menyoo proxy backup is detected and skipped to prevent loading two Menyoo overlays.
- **Uninstall:** Double-click `Uninstall-Menyoo.cmd` in your game folder (or delete `dxgi.dll`).
- **Desktop preview (no game):** Run `Install-Menyoo.cmd` and pick **`2`**.
- **Building from source:** Install [Rust](https://rustup.rs/) and run `Install-Menyoo.cmd`.

See **[docs/INSTALL.md](docs/INSTALL.md)** for CLI flags / Rust crate embedding and **[docs/KNOWN_ISSUES.md](docs/KNOWN_ISSUES.md)** for fixes.

## Controls

| Action | Keyboard | Controller |
| :--- | :--- | :--- |
| Open / Close | `F7` *(customizable)* | `RB + D-Pad Left` |
| Navigate | Arrows / Numpad `8 2 4 6` | `D-Pad` |
| Select / Back | `Enter` / `Backspace` | `A` / `B` |
| Reload `rvas.json` | `Ctrl + F7` | — |
| FreeCam / Photo Cam | `WASD` + `Space`/`Ctrl` *(rebindable in Settings → FreeCam Keybinds)* | Left Stick + Triggers |
| First-Person Mode | **Player Options → First-Person & Camera** | Same |
| Fun Gun | `LMB` | `RT` |

## Ped Model Names

The live ped catalog uses verified names joined to the game's 64-bit model IDs.
Unknown models keep their category and hash instead of receiving a guessed name.
The bundled catalog covers 582 confirmed models from the current game data,
including 124 verified in-game display names.

## Tests
```powershell
cargo build --release
cargo test
```
