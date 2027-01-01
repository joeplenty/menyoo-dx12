# Controller wheel locker

In **Weapon Options → Weapon Locker**, enable **L1/LB Wheel Locker**. The default is off. The INI setting is `wheel_locker` under `[weapons]`.

Use this in story mode with controller shortcuts enabled, the game build 1.0.2.1 RVA map and a running VISE loader with ViceHook script support. Check **Wheel Status** if the panel does not appear. No second trainer menu is required. Back up your save before trying grants or refits. Disabling the shortcut leaves completed inventory changes in place.

## Choosing a weapon

1. Hold L1 or LB. Point the right stick at a category. If the game does not show the wheel, keep holding for about 0.6 seconds to bring up the separate panel.
2. Press D-pad Left or Right to choose an entry. Hold to repeat. On a fresh long-gun selection, Left starts at the sniper end. Check the action under the name. A gold name or badge identifies a special model or named variant.
3. Release L1 or LB to apply. Press Circle or B before releasing to cancel. Moving the stick alone never requests an item.

| Direction | Entries |
| --- | --- |
| 12 and 1:30 | Sidearms |
| 9 and 6 | Long guns |
| 7:30 | Reusable melee weapons |
| 3 | Temporary clubs and tools |
| 10:30 | Carried throwables and fuel can |
| 4:30 | Reserved for the game |

The stick selects a category. The game assigns the physical slot. When **Fill slot** is offered, press Down to request a free slot instead of exchanging a carried weapon. Some missions defer drawing or supply a temporary inventory. The panel reports the current action. A grant may persist in the personal locker even if the game refuses to equip it.

An existing gun keeps its own attachments. When a different body is needed for a named variant on a stored gun, **Down** explicitly confirms the refit. This can hide or disable attachments until the original body is active again. Releasing without that confirmation cancels the refit. Cards with an uncertain identity stay preview-only. Pictures come from local previews when available.

## Reviewing the code

- `src/wheel/locker.rs` joins controller samples to the script runner. `choice.rs` binds the displayed choice to a specific owner, item and gesture. `panel.rs` renders the card.
- `api.rs` manages registration and the script call context. `carry.rs` uses the original carry type during a drive-by override. `wire.rs` handles inventory records and attachment snapshots.
- `fill.rs` and the exchange state machine in `locker.rs` check both ends of a transfer. `grant.rs`, `stock.rs` and the MSVC adapter in `booking.cpp` handle one new item and its initial assembly. A delayed draw must never repeat that grant.
- `refit.rs` handles explicit body changes. `variant_fit.rs` handles a newly granted weapon. `gear.rs` handles temporary inventory and non-firearm actions.
- Unit tests use simulated inventory replies, controller samples and synthetic images. Run `cargo test -p menyoo-dx12 --lib -- wheel --test-threads=1` from a Windows x64 MSVC development shell. In-game checks should cover a modded gun round trip, a full loadout, an empty slot, a mission inventory, a vehicle, releasing without selecting, and a controller disconnect.

The locker and catalog work adapts the Harbor wheel and uses conventions and tables from [Kerosene](https://github.com/ACDevkit/Kerosene). See [LICENSE-Kerosene](../LICENSE-Kerosene) for attribution.
