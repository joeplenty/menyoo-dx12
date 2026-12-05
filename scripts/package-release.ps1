<#
.SYNOPSIS
    Packages a standalone prebuilt Release .zip (zero Rust required for end users).
#>
[CmdletBinding()]
param(
    [string]$Version = "v3.0.0",
    [string]$OutDir = "",
    [string]$RvasPath = "",
    [string]$NamesPath = "",
    [switch]$SkipBuild
)

$ErrorActionPreference = 'Stop'
$RepoRoot = (Resolve-Path "$PSScriptRoot\..").Path
if (-not $OutDir) { $OutDir = Join-Path $RepoRoot "dist" }

if (-not $SkipBuild) {
    Push-Location $RepoRoot
    try {
        & cargo build --release
        if ($LASTEXITCODE -ne 0) { throw "cargo build --release failed" }
    } finally {
        Pop-Location
    }
}

$pkgName = "Menyoo-DX12-$Version-Windows-x64"
$stage   = Join-Path $OutDir $pkgName
$zipPath = Join-Path $OutDir "$pkgName.zip"

Remove-Item $stage, $zipPath -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Path "$stage\scripts", "$stage\config", "$stage\config\languages", "$stage\config\scripts", "$stage\menyooStuff\Previews", "$stage\menyooStuff\Outfits", "$stage\menyooStuff\Vehicles", "$stage\menyooStuff\Spooner", "$stage\menyooStuff\Maps", "$stage\menyooStuff\Sounds", "$stage\menyooStuff\Fonts", "$stage\menyooStuff\Screenshots", "$stage\menyooStuff\plugins", "$stage\menyooStuff\languages", "$stage\menyooStuff\scripts" -Force | Out-Null

@"
MENYOO DX12 - Native Plugins Folder (menyooStuff\plugins\)
==========================================================

HOW TO INSTALL PLUGINS:
- Drop compiled 64-bit Windows plugin DLLs (*.dll) directly into this folder.
- Menyoo DX12 automatically loads every *.dll here on startup (when `[plugins] enabled = true`
  in menyooStuff\menyooConfig.ini) and exposes their submenus under Main Menu -> Plugins.
- Use Main Menu -> Plugins -> Reload Plugins to hot-reload updated DLLs without restarting,
  or Unload All Plugins to unload them cleanly.
- Load/reload diagnostics are written to menyooStuff\plugins.log.
- When this folder contains zero *.dll files, the plugin runtime adds 0.00 ms overhead.

HOW TO BUILD YOUR OWN PLUGIN (Rust / C-ABI):
- See `crates/menyoo-plugin-sdk` and the complete working template in `examples/hello-plugin`
  in the menyoo-dx12 repository (https://github.com/joeplenty/menyoo-dx12).
- Quick build from source:
    cargo build --release -p hello-plugin
  Then copy `target\release\hello_plugin.dll` into `menyooStuff\plugins\`.
- Only load plugin DLLs from authors you trust — native DLLs run in-process.
"@ | Set-Content -LiteralPath "$stage\menyooStuff\plugins\README.txt" -Encoding ASCII

Copy-Item "$RepoRoot\Install-Menyoo.cmd"               "$stage\Install-Menyoo.cmd" -Force
@"
@echo off
title Menyoo DX12 - Universal Uninstaller
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\install.ps1" -Uninstall
if errorlevel 1 (
    echo.
    echo Uninstaller stopped with an error. Check the message above.
)
echo.
pause
"@ | Set-Content -LiteralPath "$stage\Uninstall-Menyoo.cmd" -Encoding ASCII
Copy-Item "$RepoRoot\scripts\install.ps1"              "$stage\scripts\install.ps1" -Force
Copy-Item "$RepoRoot\target\release\dxgi.dll"          "$stage\dxgi.dll" -Force
if (Test-Path -LiteralPath "$RepoRoot\assets\Cards") {
    Copy-Item -LiteralPath "$RepoRoot\assets\Cards" -Destination "$stage\menyooStuff\Cards" -Recurse -Force
}
Copy-Item "$RepoRoot\target\release\menyoo-preview.exe" "$stage\menyoo-preview.exe" -Force
Copy-Item "$RepoRoot\config\menyooConfig.example.ini"  "$stage\config\menyooConfig.example.ini" -Force
Copy-Item "$RepoRoot\config\menyooConfig.example.ini"  "$stage\menyooStuff\menyooConfig.ini" -Force
Copy-Item "$RepoRoot\config\rvas.example.json"         "$stage\config\rvas.example.json" -Force
Copy-Item "$RepoRoot\config\rvas.example.json"         "$stage\menyooStuff\rvas.example.json" -Force
if (Test-Path -LiteralPath "$RepoRoot\config\names.example.json") {
    Copy-Item "$RepoRoot\config\names.example.json"    "$stage\config\names.example.json" -Force
    Copy-Item "$RepoRoot\config\names.example.json"    "$stage\menyooStuff\names.example.json" -Force
}
if (Test-Path -LiteralPath "$RepoRoot\config\languages" -PathType Container) {
    Copy-Item "$RepoRoot\config\languages\*"           "$stage\config\languages" -Recurse -Force
    Copy-Item "$RepoRoot\config\languages\*"           "$stage\menyooStuff\languages" -Recurse -Force
}
if (Test-Path -LiteralPath "$RepoRoot\config\scripts" -PathType Container) {
    Copy-Item "$RepoRoot\config\scripts\*"             "$stage\config\scripts" -Recurse -Force
    Copy-Item "$RepoRoot\config\scripts\*"             "$stage\menyooStuff\scripts" -Recurse -Force
}
if ($RvasPath) {
    if (-not (Test-Path -LiteralPath $RvasPath)) {
        throw "RvasPath not found: $RvasPath"
    }
    $rvaJson = Get-Content -LiteralPath $RvasPath -Raw | ConvertFrom-Json
    $nzCount = 0
    foreach ($sec in @("globals", "functions", "hooks")) {
        if ($rvaJson.$sec) {
            foreach ($p in $rvaJson.$sec.PSObject.Properties) {
                if ($p.Value -and ($p.Value -ne "0x0") -and ($p.Value -ne 0)) { $nzCount++ }
            }
        }
    }
    if ($nzCount -lt 10) {
        throw "Refusing to bundle empty rvas.json ($nzCount non-zero entries): $RvasPath"
    }
    Copy-Item -LiteralPath $RvasPath -Destination "$stage\menyooStuff\rvas.json" -Force
    Copy-Item -LiteralPath $RvasPath -Destination "$stage\config\rvas.json" -Force
    Write-Host "[Bundle] Bundled rvas.json ($nzCount active RVAs) in menyooStuff/ and config/." -ForegroundColor Green
}
if ($NamesPath) {
    if (-not (Test-Path -LiteralPath $NamesPath)) {
        throw "NamesPath not found: $NamesPath"
    }
    $namesRaw = Get-Content -LiteralPath $NamesPath -Raw -Encoding UTF8
    $namesCount = 0
    try {
        $namesJson = $namesRaw | ConvertFrom-Json
        foreach ($sec in @("peds", "vehicles", "weapons", "outfits", "animations", "wardrobe_items", "missions", "stats", "body_morphs", "tattoos", "items", "locations")) {
            $obj = $namesJson.$sec
            if ($obj) {
                if ($obj -is [System.Array]) {
                    foreach ($entry in $obj) {
                        if ($sec -eq "locations") {
                            if ($entry.name -and (([double]$entry.x -ne 0.0) -or ([double]$entry.y -ne 0.0) -or ([double]$entry.z -ne 0.0))) {
                                $namesCount++
                            }
                            continue
                        }
                        $h = $entry.item_hash
                        if (-not $h) { $h = $entry.expr_hash }
                        if (-not $h) { $h = $entry.dict_hash }
                        if (-not $h) { $h = $entry.script_hash }
                        if (-not $h) { $h = $entry.script_hash32 }
                        if (-not $h) { $h = $entry.hash64 }
                        if (-not $h) { $h = $entry.hash32 }
                        if (-not $h) { $h = $entry.hash }
                        $hs = "$h".Trim()
                        if ($hs -and ($hs -notmatch '^(0x)?0+$')) { $namesCount++ }
                    }
                } else {
                    foreach ($p in $obj.PSObject.Properties) {
                        $k = "$($p.Name)".Trim()
                        if ($k -and ($k -notmatch '^(0x)?0+$')) { $namesCount++ }
                    }
                }
            }
        }
    } catch {
        # Fallback for very large names.json files (>2 MB on Windows PowerShell 5.1).
        foreach ($hit in [regex]::Matches($namesRaw, '"0[xX][0-9a-fA-F]{1,16}"')) {
            if ($hit.Value -notmatch '"0[xX]0+"') { $namesCount++ }
        }
    }
    if ($namesCount -lt 10) {
        throw "Refusing to bundle empty names.json ($namesCount entries): $NamesPath"
    }
    Copy-Item -LiteralPath $NamesPath -Destination "$stage\menyooStuff\names.json" -Force
    Copy-Item -LiteralPath $NamesPath -Destination "$stage\config\names.json" -Force
    Write-Host "[Bundle] Bundled names.json ($namesCount catalog names) in menyooStuff/ and config/." -ForegroundColor Green
}
Copy-Item "$RepoRoot\assets\Previews\*"                "$stage\menyooStuff\Previews" -Recurse -Force
Copy-Item "$RepoRoot\LICENSE"                          "$stage\LICENSE" -Force

@"
MENYOO DX12 ($Version) - All-In-One Quick Start (No Rust Needed!)
=================================================================

EASIEST WAY (Automatic Installer):
1. Unzip this entire folder anywhere on your PC.
2. Double-click Install-Menyoo.cmd and press 1.
3. Select the folder that contains your Windows DirectX 12 engine or game .exe
   (NOT a game data folder, and NOT a desktop GUI launcher shortcut folder —
   if you pick a GUI launcher folder, Install-Menyoo.cmd auto-detects the
   real DirectX 12 engine folder and offers to install directly there!).

OR MANUAL DRAG-AND-DROP:
- Copy BOTH `dxgi.dll` AND the entire `menyooStuff` folder into the same folder as your DirectX 12 engine/game .exe!

TO UNINSTALL:
- Double-click Uninstall-Menyoo.cmd right here in this folder (auto-detects installed engine folders and cleanly removes dxgi.dll, menyooStuff & Uninstall-Menyoo.cmd without touching game files or saves!).

IN-GAME:
- Press F7 (or RB + D-Pad Left on controller) to open/close.
- Press F6 to warp straight to your map waypoint (Shift+F6 opens Waypoint Manager).
- Press Ctrl + F7 to hot-reload config, rvas.json, names.json, languages & scripts live.
- Troubleshooting: check menyooStuff\menyoo_proxy.log right after launching!
- Discord: https://discord.gg/P5yrCNCDFT
"@ | Set-Content -LiteralPath "$stage\README.txt" -Encoding ASCII

Compress-Archive -Path $stage -DestinationPath $zipPath -Force
$szMB = [math]::Round((Get-Item $zipPath).Length / 1MB, 2)
Write-Host "Packaged Release ZIP: $zipPath ($szMB MB)" -ForegroundColor Green
