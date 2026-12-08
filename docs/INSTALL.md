# Install Guide

## 1. Easy Way (All-In-One Release ZIP — No Rust Needed)
1. Download **`Menyoo-DX12-v3.3.4-Windows-x64.zip`** from **[Releases](https://github.com/joeplenty/menyoo-dx12/releases)** and unzip it.
2. Double-click **`Install-Menyoo.cmd`** and press **`1`**.
3. Pick the folder containing your DirectX 12 game `.exe` (or runner `.exe`).
   - Copies the prebuilt `dxgi.dll`, sets up `menyooStuff/` (`rvas.json`, `menyooConfig.ini`, 32 preview PNGs), and drops `Uninstall-Menyoo.cmd` there.
4. Launch your game normally and press **`F7`** (or **`RB + D-Pad Down`** / **`R1 + D-Pad Down`** on controller — customizable or toggleable OFF in Settings).

*(Building from a git source clone instead? Install [Rust](https://rustup.rs/) first and `Install-Menyoo.cmd` will build automatically.)*

### PowerShell One-Liner (Optional)
```powershell
# Install into a game or runner folder
powershell -ExecutionPolicy Bypass -File .\scripts\install.ps1 -GameDir "C:\Path\To\YourGame"

# Uninstall cleanly
powershell -ExecutionPolicy Bypass -File .\scripts\install.ps1 -Uninstall -GameDir "C:\Path\To\YourGame"

# Desktop UI preview (no game needed)
powershell -ExecutionPolicy Bypass -File .\scripts\install.ps1 -LaunchPreview
```

## 2. Folder Layout (`menyooStuff/`)
```text
<game-folder>/
├── dxgi.dll               # Universal DX12 proxy (delete or run Uninstall-Menyoo.cmd to remove)
└── menyooStuff/
    ├── menyooConfig.ini   # Theme, HUD, sound & hotkeys
    ├── rvas.json          # (Optional) Your local offset schema (see rvas.example.json)
    ├── Previews/          # 320x180 PNG cards (auto-installed)
    ├── Cards/             # (Optional) 320x512 Portrait Info Cards pack (vehicles/ & weapons/)
    ├── Fonts/             # (Optional) Drop .ttf/.otf fonts (Pricedown, Chalet, etc.)
    ├── Sounds/            # (Optional) Custom .wav overrides
    └── Captures/ Outfits/ Vehicles/ Spooner/
```

## 3. Embed Directly in a Rust DX12 Host (Advanced)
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
Set `MENYOO_DX12=1` (and `MENYOO_DX12_LIVE_HOOKS=1` for hooks). In `dxgi.dll` proxy mode, both are automatic (`MENYOO_DX12=0` disables temporarily).

Problems? See **[KNOWN_ISSUES.md](KNOWN_ISSUES.md)**.
