# Multiplayer Guide (Co-Op, Room Codes & Relay)

Open **`Main Menu -> Online (P2P Co-Op)`** in-game. When you are offline, networking stays completely off (no open sockets and zero CPU/GPU overhead).

The networking protocol (`crates/menyoo-mp-proto`) and relay server (`crates/menyoo-relay`, also bundled as `relay\menyoo-relay.exe`) are MIT open-source.

## Ways to Connect

### 1. Room Codes & Public Lobbies via Relay (Easiest — No Port Forwarding)
- **Built-In Local Relay (Zero Separate Terminal):** Click **`Start / Stop Built-in Local Relay :27019`** directly inside Menyoo to run a local relay without opening a separate terminal.
- **Playit.gg Internet Tunnel (Host Only!):** **Joining friends NEVER need Playit.gg or a relay.** Only the Host starts the built-in local relay (or `relay\menyoo-relay.exe`), points a Playit.gg UDP tunnel at `127.0.0.1:27019`, and shares their Playit.gg `host:port` + Room Code (or sets the room to **Public** so friends can join from **`Browse Public Lobbies`**!).
- **Hosted Relay (PC or VPS):** Run `relay\menyoo-relay.exe --bind 0.0.0.0:27019`. In Menyoo, set **`Relay Server (...)`** to `<server-ip>:27019`, click **`Create Room (Generates Code)`** (share the 6-character code, e.g. `K7M-9P2`), or let friends join via **`Browse Public Lobbies`** / **`Join by Room Code...`**.
- **1-Click Clipboard Quick-Join:** Copy a host's `<ip>:<port> <ROOM-CODE>` (or just `<ip>:<port>` or `<ROOM-CODE>`) and click **`Paste IP:Port / Room Code from Clipboard`** inside **Online (P2P Co-Op)** — whitespace and newlines are trimmed automatically and live status messages show `Connecting...`, `Timeout`, or `Room not found`.

### 2. Direct LAN / VPN Host (No Room Code)
- **LAN (Same Wi-Fi / Ethernet):** Host clicks **`Direct LAN / VPN Host (No Room Code)`** (`Host Lobby`). Friends join from **`Nearby LAN Hosts`** (auto-discovered on UDP `27016`) or by entering the host's local IP.
- **ZeroTier, Hamachi, or Tailscale:** Connect everyone to the same virtual LAN; Host starts a lobby (Direct LAN/VPN Host or Built-in Local Relay) and friends connect using the host's virtual IP (`<ip>:7788` for direct join, or `<ip>:27019` as the relay address).

### 3. Direct Internet / Port Forwarding
- Forward **UDP `7788`** (gameplay), **UDP `27016`** (optional discovery), and **UDP `27019`** (relay; or TCP/UDP if using a tunnel), or connect directly over IPv6 `[addr]:7788`.
- **Windows Firewall:** Run **`Install-Menyoo.cmd`** and press **`[4]`** to allow UDP `7788`, `27016`, and `27019` (removed automatically on uninstall).

## Relay Server CLI

```powershell
# Listen on IPv4 (default port 27019)
.\relay\menyoo-relay.exe --bind 0.0.0.0:27019

# Dual-stack IPv6 + IPv4
.\relay\menyoo-relay.exe --bind [::]:27019
```

## Free-Roam Lobbies, Fair Play, HUD & Party Modes

- **Public Lobbies Browser (`Browse Public Lobbies`):** Mark lobbies **Public** or **Private**, set a custom lobby name, configure **`2–16` max players** (default `8`), and refresh or join open rooms in 1 click.
- **Fair Play & Host Moderation:** Toggle **`Fair Play (Disable God Mode in Lobby)`** to enforce fair PvP automatically (your local toggles restore cleanly when leaving the lobby), track per-player **`K/D`** and **`RTT ms`** on the live scoreboard, and moderate lobbies with **`Kick`** and **`Ban IP`**.
- **Free-Roam Multiplayer HUD (Multi-Rect 4K GPU Accelerated, Toggleable in `[coop]`):**
  - **Top-Center Session Bar:** Shows `PUBLIC/PRIVATE N/M • Lobby Name • FAIR PLAY • Players • RTT ms`.
  - **Minimap Player Blips:** Renders colored player circles, vehicle diamonds, and host rings accurately inside the bottom-left minimap.
  - **Live Killfeed:** Top-right killfeed pills displaying weapon and headshot kills cleanly.
- **Story Mode Co-Op (`Online -> Story Mode Co-Op`):** Syncs host mission objectives, wanted level, and shared mission-enemy damage, pauses forced warps/PvP during cutscenes so story scripts stay stable, and adds **`Vote Skip Cutscene`**.
- **PvP & Quick Actions:** Toggle **`Friendly Fire`** for live weapon damage and ragdolls between players; use **`Auto-Teleport to Host on Join`**, **`Summon All Friends Here`**, **`Teleport to Friend`**, and **`Board Friend's Car`**.
- **Party Modes (`Online -> Party Modes`):** **`Chaos Together (Synced)`**, **`Waypoint Street Race`**, **`Car Sumo / Infected Tag`**, and **`Sync Spooner Stunt Map to Friends`**.
- **Chat & Compass:** Press **`T`** anytime while connected for live text chat. Screen-edge arrows point toward friends, mission objectives, and race finishes.
- **Solo Test:** Toggle **`Loopback Test Peer ([::1] IPv6)`** to test locally on one PC.

## Stability, High-Latency Desync & Performance

- **High-Latency Desync & `#52` Fixes:** Live RTT measurement (`RLY_PING` / `RLY_PONG`) feeds an adaptive jitter buffer (`55–260 ms`), Cubic Hermite spline interpolation, damped extrapolation (`<= 180 ms`), and smooth spring-damper convergence (`<= 12 m`). Remote players animate walking and running natively up to `12 m` (eliminating statue sliding), stay visible with periodic physics/portal tracker refreshes and outfit guards (eliminating invisible peers), and seat-warp reliably with stationary vehicle hold (eliminating vehicle-inside-ped clipping).
- **Crash-Hardened 60 Hz Sync:** Live-pool guards protect every remote vehicle, player, seat, damage, and ragdoll update, paired with a 250 m streaming bubble and safe player-detach before removing ride-along vehicles.
- **Smooth Remote Players & Visible Peer Vehicles:** Remote characters stay locked out of ambient panic/flee AI with smooth velocity-predicted locomotion and automatic model streaming, while peer vehicles use dedicated streaming slots, full 3D orientation sync, and automatic **`Board Friend's Car`** retry once a vehicle finishes loading.
- **Reliable PvP & Unkillable God Mode:** Host **`Friendly Fire`** state syncs cleanly to clients with reliable deduplicated hit packets and death/respawn state sync, while enabling **God Mode** blocks incoming PvP hits and lethal bypasses cleanly (unless **Fair Play** disables God Mode in that lobby).
- **Lower Lag & 17× Lighter 4K Co-Op HUD:** **Proximity Traffic Sync** defaults to **OFF** to prevent background pool stalls, **`Synced NPC Cap`** (`0–32`, default `12`) lets you tune ambient NPC sync load, and scattered Co-Op HUD widgets (session bar, minimap blips, killfeed, nametags, compass, chat, party pills) upload via multi-rect DX12 dirty regions instead of copying a full 4K frame.
- **Shared-IP Tunnel & Clean Disconnect Handling:** `menyoo-relay.exe` rate-limits per endpoint (`ip:port`, `1200 pps`, `60s` peer timeout) so shared-IP tunnels like Playit.gg never starve or drop early, and expired/closed rooms trigger a single clean auto-disconnect toast with zero `"room code not found"` spam.
- **Firewall & Connection Troubleshooting:** See [Troubleshooting Guide](TROUBLESHOOTING.md#4-co-op-quick-join-clipboard-paste--firewall) for quick-join, Playit.gg host-only setup, and UDP port checks.

## What Syncs Today vs. Not Synced Yet

| Synced Live | Not Synced Yet |
| :--- | :--- |
| Player position, stance (stand/crouch/prone), aiming, ragdoll, skins & outfits | Ambient street traffic and random pedestrians (local unless Proximity Sync is enabled) |
| Live vehicles (steering, lights, sirens, doors, paint, mods, multi-seat passengers) | Breakable props, interior doors & local weather particles |
| PvP weapon fire & damage (`Friendly Fire`), wanted level, mission objectives & shared mission-enemy damage | Automatic cutscene triggers on clients |
| `T` chat, friend compass, street races, Chaos Together, Infected Tag & shared Spooner maps | Built-in voice chat (use Discord alongside `T` chat) |
