# Multiplayer Guide (Menyoo Online, 1:1 Shared World & Multi-Region Relay)

Open **`Main Menu -> Online (Co-Op)`** in-game. When you are offline (or installed in **Trainer Only** mode), networking stays completely off with zero open sockets and zero CPU/GPU overhead.

The networking protocol (`crates/menyoo-mp-proto`, including the C99 cross-play header [`docs/MP_WIRE_PROTOCOL.md`](MP_WIRE_PROTOCOL.md)) and relay server (`crates/menyoo-relay`, bundled as `relay\menyoo-relay.exe` + `scripts\deploy-relay-ubuntu.sh`) are MIT open-source.

## Ways to Connect

### 1. Built-In Official Public Relay & Automatic UDP NAT Hole-Punching (Easiest — Zero Port Forwarding)
- **Official Public Relay Ready Out of the Box (`147.224.15.4:27019` + Alt STUN `:27020`):** Leave **Region** on **`Auto (Best Ping)`** for instant 1-click **`Create Room`**, **`Join by Code`**, **`Browse Public Lobbies`**, and real Cone/Symmetric NAT detection — zero port forwarding and zero third-party tunnel apps needed!
- **Custom & Community Relays:** Enter bare hostnames (e.g. `play.example.com`, auto-defaulting to `:27019`) or `host:port`, with dual-stack IPv4/IPv6 DNS matching and a 1-click **Recent Custom Relays** list (up to 5 saved endpoints in `Online -> Direct LAN & Relay`).
- **Join-Time Distance Coaching & Story Mission Assist:** When joining friends `> 150 m` away, Menyoo shows their exact distance and a 1-click `Teleport to Friend` shortcut; Host proximity sync prioritizes armed, hostile, and mission NPCs (`<= 100 m`) with synced Client-to-Host damage so friends can fight mission enemies together!
- **Self-Hosted VPS or Windows Relay:** Want your own dedicated relay? Deploy on Ubuntu 24.04 in 1 command with `sudo bash scripts/deploy-relay-ubuntu.sh --region us-east` (auto-downloads the zero-dependency static `menyoo-relay-linux-x86_64` ELF!), or run `relay\menyoo-relay.exe --bind 0.0.0.0:27019 --region custom` on Windows (or **`Start / Stop Built-in Local Relay :27019`** inside Menyoo). See [Relay Hosting Guide](RELAY_HOSTING.md).

### 2. Direct LAN / VPN Host (No Room Code)
- **Custom Display Name:** Edit **`Display Name`** directly on the top-level **`Online`** menu (right below `Region`, persisted automatically to `menyooConfig.ini`) so friends see your custom name instead of `Player`.
- **LAN (Same Wi-Fi / Ethernet):** Host clicks **`Direct LAN / VPN Host (No Room Code)`** (`Host Lobby`). Friends join from **`Nearby LAN Hosts`** (auto-discovered on UDP `27016`) or by entering the host's local IP.
- **Radmin VPN, ZeroTier, Hamachi, or Tailscale:** Connect everyone to the same virtual LAN; Host starts a lobby and friends connect directly using the host's virtual IP (`<ip>:7788` or custom port for direct join, or `<ip>:27019` as a Custom relay). Automatic IPv4 virtual-NIC detection, dual-stack socket draining, NAT port-drift rebinding, and a 30-second join streaming grace prevent mid-join disconnects.

### 3. Direct Internet / Port Forwarding
- Forward **UDP `7788`** (gameplay), **UDP `27016`** (optional discovery), and **UDP `27019`** (self-hosted relay), or connect directly over IPv6 `[addr]:7788`.
- **Windows Firewall:** Run **`Install-Menyoo.cmd`** and press **`[5]`** to allow UDP `7788`, `27016`, and `27019` (removed automatically on uninstall).

## Relay Server CLI

```powershell
# Windows (default UDP port 27019)
.\relay\menyoo-relay.exe --bind 0.0.0.0:27019 --region custom

# Dual-stack IPv4 + IPv6 with optional secondary STUN port
.\relay\menyoo-relay.exe --bind 0.0.0.0:27019 --bind-v6 [::]:27019 --stun-port 27020 --region custom
```

For Ubuntu 24.04 systemd + UFW VPS deployment, see [Relay Hosting Guide](RELAY_HOSTING.md).

## Free-Roam Lobbies, Fair Play, HUD & Party Modes

- **Public Lobbies Browser (`Browse Public Lobbies`):** Mark lobbies **Public** or **Private**, set a custom lobby name, configure **`2–16` max players** (default `8`), and refresh or join open rooms in 1 click.
- **Fair Play & Host Moderation:** Toggle **`Fair Play (Disable God Mode in Lobby)`** to enforce fair PvP automatically (your local toggles restore cleanly when leaving the lobby), track per-player **`K/D`** and **`RTT ms`** on the live scoreboard, and moderate lobbies with **`Kick`** and **`Ban IP`**.
- **Free-Roam Multiplayer HUD (Multi-Rect 4K GPU Accelerated, Toggleable in `[coop]`):**
  - **Top-Center Session Bar:** Shows `PUBLIC/PRIVATE N/M • Lobby Name • FAIR PLAY • Players • RTT ms`.
  - **Minimap Player Blips:** Renders colored player circles, vehicle diamonds, and host rings accurately inside the bottom-left minimap.
  - **Live Killfeed:** Top-right killfeed pills displaying weapon and headshot kills cleanly.
- **Story Mode Co-Op (`Online -> Story Mode Co-Op`):** Syncs host mission objectives, wanted level, and shared mission-enemy damage, pauses forced warps/PvP during cutscenes so story scripts stay stable, and adds **`Vote Skip Cutscene`**.
- **PvP & Quick Actions:** Toggle **`Friendly Fire`** for live weapon damage and ragdolls between players; use **`Auto-Teleport to Host on Join`**, **`Summon All Friends Here`**, and **`Teleport to Friend`**. Walk up to any friend's car and press your normal enter-vehicle button (**`F`** / **`Y`** / **`Triangle`**) to ride passenger and press it again to step out — zero menu toggles needed!
- **Party Modes (`Online -> Party Modes`):** **`Chaos Together (Synced)`**, **`Waypoint Street Race`**, **`Car Sumo / Infected Tag`**, and **`Sync Spooner Stunt Map to Friends`**.
- **Chat & Compass:** Press **`T`** anytime while connected for live text chat. Screen-edge arrows point toward friends, mission objectives, and race finishes.
- **Solo Test:** Toggle **`Loopback Test Peer ([::1] IPv6)`** to test locally on one PC.

## Stability, High-Latency Desync & Performance

- **High-Latency Desync & `#52` Fixes:** Live RTT measurement (`RLY_PING` / `RLY_PONG`) feeds an adaptive jitter buffer (`55–260 ms`), Cubic Hermite spline interpolation, damped extrapolation (`<= 180 ms`), and smooth spring-damper convergence (`<= 12 m`). Remote players animate walking and running natively up to `12 m` (eliminating statue sliding), stay visible with periodic physics/portal tracker refreshes and outfit guards (eliminating invisible peers), and seat-warp reliably with stationary vehicle hold (eliminating vehicle-inside-ped clipping).
- **Crash-Hardened 60 Hz Sync:** Live-pool guards protect every remote vehicle, player, seat, damage, and ragdoll update, paired with a 250 m streaming bubble and safe player-detach before removing ride-along vehicles.
- **Smooth Remote Players & Visible Peer Vehicles:** Remote characters and vehicles use immediate join state bursts, guaranteed-resident streaming fallback models with seamless hot-upgrade once custom models finish loading, stale-entity auto-recovery, unlocked doors with non-jackable friend drivers, backward-compatible door/hood/trunk open-state sync (preserved even after a friend parks and exits), and seamless natural **`F`** / **`Y`** / **`Triangle`** passenger entry and exit.
- **Reliable PvP & Unkillable God Mode:** Host **`Friendly Fire`** state syncs cleanly to clients with reliable deduplicated hit packets and death/respawn state sync, while enabling **God Mode** blocks incoming PvP hits and lethal bypasses cleanly (unless **Fair Play** disables God Mode in that lobby).
- **1:1 Automatic Shared World (ON by Default) & Personal Autonomy:** Creating or joining a lobby automatically enables shared traffic, nearby pedestrians (tunable **`Synced NPC Cap`** `0–32`, default `12`, delta-filtered `< 8 KB/s`), time of day, and weather — while strictly keeping every player's **Wanted Level / Stars, Cash, Loadout, Health/Armor, and Personal Vehicles** completely independent in Free-Roam! Scattered Co-Op HUD widgets (session bar, minimap blips, killfeed, nametags, compass, chat, party pills) upload via multi-rect DX12 dirty regions instead of copying a full 4K frame.
- **Zero-Drop Transport & Clean Disconnects:** `menyoo-relay` rate-limits per endpoint (`ip:port`, `1200 pps`, `60s` peer timeout), upgrades sessions seamlessly from relay to direct UDP (`0 ms` hop) with `< 2.5s` automatic fallback, and handles expired/closed rooms cleanly with zero error spam.
- **Firewall & Connection Troubleshooting:** See [Troubleshooting Guide](TROUBLESHOOTING.md#4-co-op-quick-join-clipboard-paste--firewall), [Relay Hosting Guide](RELAY_HOSTING.md), and [Wire Protocol Reference](MP_WIRE_PROTOCOL.md).

## What Syncs Today vs. Kept Independent / Not Synced

| Synced Live (1:1 Shared World) | Independent Per Player / Not Synced Yet |
| :--- | :--- |
| Player position, stance (stand/crouch/prone), aiming, ragdoll, skins & outfits | **Independent:** Wanted Level / Stars, Cash / Bank, Weapons / Ammo Loadout & Personal Vehicles (in Free-Roam) |
| Live vehicles (HD LOD0 models, steering, lights, sirens, doors, paint, mods, multi-seat passengers) | Breakable props, interior doors & local weather particles |
| Shared proximity traffic, nearby NPCs, time of day & weather (ON by default) | Automatic cutscene triggers on clients |
| PvP weapon fire & damage (`Friendly Fire`), `T` chat, compass, street races, Chaos Together, Infected Tag & shared Spooner maps | Built-in voice chat (use Discord alongside `T` chat) |
