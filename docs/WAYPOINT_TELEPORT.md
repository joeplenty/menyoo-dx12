# Collision-ready waypoint teleport

The waypoint menu action and F6 now queue `TeleportToWaypointSafe` on the game
thread. They no longer query terrain on the UI thread, report a completed warp
before it happens, or fall back to direct coordinate writes when the hook is off.
Auto-teleport uses the same pending operation and counts completed moves.

The implementation ports the local trainer's working sequence:

1. Read the active player pin from the native waypoint manager. Its XY fields
   are at `+0x14` / `+0x18`; activity is indicated by the blip pointer at `+0x08`
   or the byte at `+0x2e`. Do not treat a map cursor as a destination.
2. Sample the world height map to choose the streaming focus elevation.
3. Save the previous streaming focus and set focus to the destination.
4. On subsequent game ticks, request destination collision and query ground
   from 100 units above the sampled elevation. Do not move while the query fails.
5. When ground is available, use the existing entity teleport helper and reset
   velocity. Restore the previous streaming focus if this operation still owns it.

Preparation expires after 15 seconds. A removed/moved pin, changed player or
vehicle, replaced streaming focus, a new request, or hook unload cancels the
operation. Cancellation does not move the player. Cleanup preserves focus that
another game system has claimed. Coordinate/preset teleports retain their
existing implementation.

## Native profile and limits

The new native calls currently support the byte-matched Xbox Series 1.0.2.1
profile used by the local trainer. Every entry point is checked against its
expected instruction bytes before any native is called. The waypoint-manager
global and streaming-focus global are decoded from the matching instructions'
RIP-relative displacements, rather than calling the getter on the UI thread.

Unrecognized builds are rejected by the waypoint action instead of guessing
addresses or using the old immediate-warp fallback. Additional game profiles
require their own verified entry points and ABI/layout checks.

The local trainer's original on-foot sequence has user-reported live success.
The Rust port and its use of Menyoo's existing vehicle teleport helper still
require in-game validation. A successful ground query is not a guarantee of a
safe destination: water, interiors, unusual map pins and ongoing missions need
separate testing. This change does not infer a special interior or water landing.

## Validation

Unit tests cover active/inactive manager records, invalid coordinates, profile
rejection, waiting for collision, returned ground clearance, timeout, changed
player/vehicle, changed pin coordinates and focus ownership/restoration.

Before marking the PR ready, test menu/F6 and auto-teleport on nearby and distant
pins, on foot and in a vehicle; no pin; moving/removing a pin during preparation;
hook off; and cancellation after timeout. Confirm camera/streaming focus recovers
after success and cancellation. The PR is independent of the information-card PR.
