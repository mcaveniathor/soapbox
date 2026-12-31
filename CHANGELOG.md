# Soapbox release notes

## 0.4.0

Games can now share rules for combat, movement, objectives and equipment
while keeping their own Bevy components. The core gameplay traits work
with default features disabled. Bevy stays at 0.20.1 and the minimum Rust
version stays at 1.97.1.

### Upgrading from 0.3.0

- Update `soapbox` and `soapbox-build` together, including any copies in
  `[dev-dependencies]`. The default feature set is unchanged.
- If a glob import now makes a name ambiguous, explicitly import the type
  you use. Check both client and headless builds.
- For games made from the starter, bring over the [shell](starter/tools/package.sh)
  and [PowerShell](starter/tools/package.ps1) packaging scripts. Rebuild the
  client and server separately. Each gets its own manifest of individual
  assets, so a server build no longer replaces the client's file list.
  The helper still writes `<package>.files` for older scripts.
- Removing a `Carrier` releases its items immediately on the host. A new
  player joining the same slot starts without the previous player's gear.
  Make any deliberate handoff before removing the carrier.

### Gameplay and saves

- Use the [gameplay traits](crates/soapbox/src/gameplay.rs) for scores,
  rounds, targeting, steering, timed actions, pickups, loot and status
  effects. The `2d` feature adds health and progress bars.
- Enable `interactions` to choose a nearby action and explain why it is
  unavailable. The `resources` feature adds recipes, trade offers and
  shortage checks. The `items` feature adds equipment placement.
- Enable `save-games` to validate versioned checkpoints, replace saves
  atomically and autosave on a timer or after a game action.
- Choose `generation`, `navigation`, `patrol` and `perception` independently
  for connected rooms, routes, guard behavior, sight and hearing. The
  `combat` and `abilities` features add health, reloads, target locks,
  limited uses and timed effects.

### Examples

[Arena](examples/arena) demonstrates weapon swaps, shields and pickups.
[Drift Salvage](examples/salvage) shares tools and repair work between
players. [Alder Bay](examples/town) simulates a town and saves its progress.
[Night Shift](examples/night-shift) combines generated floors, stealth and
cooperative combat. All four games are private workspace packages.
