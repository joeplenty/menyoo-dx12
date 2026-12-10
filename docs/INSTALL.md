# Install Guide

## 1. Quick Install (Recommended)

1. Download **`Menyoo-DX12-v3.4.5-Windows-x64.zip`** from [Releases](https://github.com/joeplenty/menyoo-dx12/releases/latest) (NOT GitHub's "Code -> Download ZIP" — no Rust or `Cargo.toml` needed) and extract it.
2. Double-click **`Install-Menyoo.cmd`** and press **`1`** (option **`[2]`** is strictly a desktop-only UI preview, not for gameplay).
3. Pick your launcher / runner folder containing your Windows DirectX 12 `.exe` — **NOT** your raw game files folder (`MicrosoftGame.Config` / `*.rpf`). If your runner keeps its `.exe` inside `\bin\`, the installer redirects there automatically.
4. Launch normally and press **`F7`** (or **`RB + D-Pad Down`** / **`R1 + D-Pad Down`** on controller).

To update to a newer release anytime, double-click **`Update-Menyoo.cmd`** (in either the extracted Release folder or directly inside your DirectX 12 runner folder beside `Uninstall-Menyoo.cmd`) or choose **`[U] Check & Update to Latest Release`** inside `Install-Menyoo.cmd`. It fetches the official GitHub Release over TLS 1.2, verifies `dxgi.dll` and `menyooStuff\names.json`, and updates in place while preserving 100% of your `menyooConfig.ini`, saved vehicles, outfits, weapon loadouts, spooner maps, plugins, scripts, custom language edits, and chained DLLs.

To uninstall, run **`Uninstall-Menyoo.cmd`**. It removes `dxgi.dll`, `Update-Menyoo.cmd`, and `menyooStuff\` and restores any chained DLLs or launcher backups without touching game files or saves.

## 2. Multi-Launcher Compatibility

Menyoo DX12 supports two install methods so it works across any DirectX 12 game or third-party launcher:

- **Drop-In `dxgi.dll` (via `Install-Menyoo.cmd`):**
  - Checks for prebuilt `dxgi.dll` immediately before scanning folders and auto-diagnoses 3 common setup issues: running directly inside an unextracted `.zip`, antivirus / Windows Defender quarantine (with exact 3-step Restore instructions), or downloading GitHub's `Code -> Download ZIP` source archive instead of the Release ZIP.
  - Uses pure generic PE `d3d12.dll`/`dxgi.dll` import scanning across all DirectX 12 runners: skips GUI wrapper launchers (`*launcher.exe`, `*setup.exe`), detects `\bin\` subfolders, redirects out of `D3D12\` Agility SDK subfolders up to the parent runner folder, auto-discovers DirectX 12 engine builds across `Desktop`, `Downloads`, `Documents`, `Games`, `LAUNCHERS`, `%LOCALAPPDATA%\*\builds|versions|runtime\*`, and running DX12 processes, and blocks accidental installs into raw game-data folders (`MicrosoftGame.Config` / `*.rpf`).
  - Installs the bundled **807 Vehicle & Weapon Portrait Stat Cards** (`menyooStuff\Cards\`) automatically alongside `dxgi.dll` (enabled by default; toggleable under **Settings -> Show Item Preview PNGs**).
  - Preserves any existing `dxgi.dll` (ReShade, OptiScaler, camera, ultrawide, upscalers) as **`dxgi_chain.dll`** and chains it on startup, while checking your monitor aspect ratio so dormant `ultrawide\dxgi.dll` subfolders are **never** recommended for chaining on standard `16:9` displays (`#23` — avoids map misalignment).
  - Guards launcher `.ps1` scripts in the target and parent folders that try to delete `dxgi.dll` on boot — preserving UTF-16 BOM or writing UTF-8 with BOM for Windows PowerShell 5.1 safety, auto-healing previously patched BOM-less scripts, running mandatory post-write AST verification with automatic `.menyoo.bak` rollback on error — and warns if a `.bat`/`.cmd` script deletes `dxgi.dll`.
- **`mods\` Folder Mode (No `dxgi.dll` Needed — Great for ReShade / OptiScaler / DLSS 5):**
  - Copy and rename `dxgi.dll` to **`menyoo.dll`** (or **`MenyooDX12.dll`**) inside your runner's `mods\` folder.
  - Place `menyooStuff\` either inside `mods\` or in the parent runner folder.
  - When loaded under a name other than `dxgi.dll`, Menyoo hooks DXGI automatically without touching `dxgi.dll` — including late-attach fallback if injected mid-game after the swapchain already exists.

### Changing the Open Hotkey

If your launcher or another overlay already uses `F7` or `F8`, rebind it in-game under **Settings -> Open / Close Hotkey**, or edit `menyooStuff\menyooConfig.ini` before launching:

```ini
[settings]
open_key = F4
```

Valid names include `F4`, `F5`, `F6`, `F7`, `F8`, `F9`, `F10`, `Insert`, or Windows VK codes.

## 3. Command-Line Install (Optional)

```powershell
# Install into a game or runner folder
powershell -ExecutionPolicy Bypass -File .\scripts\install.ps1 -GameDir "C:\Path\To\YourGame"

# Check & update to the latest official GitHub release
powershell -ExecutionPolicy Bypass -File .\scripts\install.ps1 -Update

# Uninstall cleanly
powershell -ExecutionPolicy Bypass -File .\scripts\install.ps1 -Uninstall -GameDir "C:\Path\To\YourGame"

# Desktop UI preview (no game needed)
powershell -ExecutionPolicy Bypass -File .\scripts\install.ps1 -LaunchPreview
```

## 4. Folder Layout

```text
<game-or-runner-exe-folder>/
├── dxgi.dll               # Drop-in proxy (or mods\MenyooDX12.dll in mods-folder mode)
├── dxgi_chain.dll         # Auto-created if another dxgi.dll mod was already present
├── Update-Menyoo.cmd      # 1-click in-place auto-updater (preserves all user data)
├── Uninstall-Menyoo.cmd   # 1-click uninstaller (restores backups cleanly)
└── menyooStuff/           # Also found in parent folder when loaded from mods\
    ├── version.txt        # Installed release version tag (used by Update-Menyoo.cmd)
    ├── menyooConfig.ini   # Theme, HUD, audio, and hotkeys
    ├── names.json         # Catalog names
    ├── rvas.json          # Optional local override (not needed for normal play)
    ├── languages/         # 7 language packs (en-US, es-ES, fr-FR, it-IT, pt-BR, tr-TR, zh-CN)
    ├── scripts/           # .ms macro scripts
    ├── plugins/           # Native 64-bit .dll plugins
    ├── Previews/          # Bundled preview PNGs
    ├── Cards/             # Bundled 320x512 vehicle & weapon portrait stat cards (807 cards, enabled by default)
    ├── Fonts/             # Optional .ttf/.otf fonts
    ├── Sounds/            # Optional .wav overrides
    └── Captures/ Outfits/ Vehicles/ Loadouts/ Spooner/ Maps/
```

## 5. Rust Host Embedding (Advanced)

```toml
[dependencies]
menyoo-dx12 = { git = "https://github.com/joeplenty/menyoo-dx12.git" }
```

```rust
menyoo_dx12::note_present_frame();
menyoo_dx12::record_present_postfx(&device, &cmd_list, &backbuffer, format);
if menyoo_dx12::has_overlay_to_draw() {
    menyoo_dx12::record_present_overlay(&device, &cmd_list, &backbuffer, format, (w, h));
}
```

Set `MENYOO_DX12=1` (and `MENYOO_DX12_LIVE_HOOKS=1` for hooks). Both are enabled automatically in proxy and `mods\` mode; set `MENYOO_DX12=0` to disable temporarily.

After updating your DirectX 12 runner, re-run **`Install-Menyoo.cmd` -> `[1]`** (runner auto-updaters often replace or clear `dxgi.dll`), and verify third-party mods are enabled in your runner's settings if loading from a `mods\` folder. Having trouble? Check **Session & Game Info -> Trainer Attach / RVA Trainer Map** in-game, inspect `menyooStuff\menyoo_proxy.log`, and see [Troubleshooting Guide](TROUBLESHOOTING.md) and [Known Issues](KNOWN_ISSUES.md).
