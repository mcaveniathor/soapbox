# Night Shift

Open the vault and load both bags into the van, alone or with up to three
friends. Run from the Soapbox workspace.

```sh
cargo run -p night-shift
```

Choose **Play** for a solo job. For a crew, choose **Play online → Host a match**.
Friends can **Join by address**. On the same computer use `127.0.0.1` and the
default port. The host starts the job from the lobby.

![Choosing Scout and a speed loader at the getaway on seed 17](floor.png)

| Action | Keyboard | Gamepad |
| --- | --- | --- |
| Cycle role in the getaway | C | D-pad left |
| Cycle equipment in the getaway | V | D-pad right |
| Support nearby crew | G | D-pad up |
| Move | WASD or arrows | Left stick |
| Sneak at half speed | Hold Left Shift | Hold left shoulder |
| Use or revive | E | South |
| Drop | Q | East |
| Whistle | F | West |
| Fire one shot | Space | Right shoulder |
| Reload | R | North |

Follow the mint trail. Walk through the dotted openings between rooms.
Solid red bars mark locked doors. Furniture is decorative.

1. Use the gold keycard in the security office. The whole crew gets access.
2. Use any red door at the vault. All vault doors open together.
3. Pick up a bag. Each player can carry one. Drop it for a friend if needed.
4. Use the marked loading area beside the van to secure the bag. Return for
   the second bag or split the work with a crewmate.
5. Load both bags and gather everyone in the bay for one second.
   The host presses Use after extraction to return to the
   lobby. In solo play, Use returns to the menu.

## Choosing your crew

Pick one role and one accessory before you leave the getaway. Your choices
lock on your first step outside, even if you return for ammunition. The four
player slots start as Medic, Scout, Tech and Enforcer. Roles can repeat.
Every runner can use the sidearm, take the card, carry a bag and revive a
teammate. You can finish solo with any loadout.

| Role | Support action |
| --- | --- |
| Medic | Restore up to two HP to each injured runner still standing. |
| Scout | Hide from guards for three seconds and break their aim. Guards can still hear you. |
| Tech | Hide from cameras for seven seconds. Guards still see you. |
| Enforcer | Give each recipient armor that blocks one hit and expires after six seconds. |

Outside the bay, press **Support** to help yourself and standing teammates
within 44 units, about half a room wide. You need a clear line through any
doors. The number beside the prompt counts who can benefit, including you.
Effects stay with recipients as they move. Pair Scout with Tech to cross
both kinds of sight line, or have an Enforcer protect the runner going for
a revive. A second copy of the same protection cannot extend it.

Each use costs one charge for the whole group and starts an eight-second
cooldown. If nobody benefits, it costs nothing. Each job gives you two
charges. Choose one accessory to go with them.

- **Battery** is the default. It adds a third support charge.
- **Speed loader** cuts a reload from 1.25 seconds to 0.75 seconds.
- **Ammo pouch** adds a third spare magazine, including when you restock.

The van replenishes magazines only. A revive preserves your remaining
charges and cooldown.

## Keeping the bonus

Each bag pays $10,000. Bring both home without an alarm for an extra $5,000.
If the alarm goes off, you can still finish the job. Guards move faster.
Each time a camera detects someone, it sends guards without a direct
sighting to search that room, even after the alarm.

- Orange cones belong to guards. Purple cones belong to sweeping cameras.
  A red cone means suspicion or an alarm. Each observer needs 1.5 seconds
  of sight from zero to raise the alarm. Duck behind a wall or a closed door
  to let the meter fall. The getaway room is safe.
- Sneaking silences your footsteps. Guards also hear whistles, dropped bags
  and the vault opening. White rings show where you made noise. Sound can
  turn corners through open doors. Only guards investigate it.
- Whistle up to once a second to draw guards to your room. A moving guard
  finishes the trip to the next room before turning toward a new sound.
  A guard marked `?` is investigating a noise or the last room where they
  saw someone. Leave before they arrive. They'll look around for two
  seconds and resume patrol.

## Fighting your way out

Gold brackets mark the nearest guard you can hit. Tap Fire to shoot that
guard. A clear shot immediately raises the alarm and draws nearby guards.
If you have no target, you keep the round and stay quiet. You can't shoot
cameras, teammates or anyone through the getaway shutters.

- The sidearm reaches as far as a guard can see. Fire up to once every
  18 ticks (about 0.28 seconds). Four hits disable a guard for eight seconds.
  Watch the **OUT** timer. When they wake up, they resume patrol at full health.
- The standard sidearm starts with six rounds loaded and two spare magazines.
  A standard reload takes 1.25 seconds and spends a spare, even if you reload early.
  An empty gun reloads automatically if you have a spare. Return to the
  getaway room to restock.
- After the alarm, a guard needs a second of uninterrupted sight of the
  same runner to fire. **INCOMING** shows the shortest countdown for the
  whole crew. Break sight to interrupt the shot.
- Four hits down a runner and leave their bag where they fell. Get close
  and press Use. Stay in reach with a clear line of sight for half a second
  to revive a teammate with two health points. A revive
  takes priority over every other Use action, including the keycard, vault
  doors, bag pickup and loading the van. If nobody is left standing, the
  crew loses even the bags already loaded. The host can press Use to leave
  the results screen.

## Replaying a floor

Each new job gets a fresh seed. To replay the number in the top left, set
it for the first job on the host or in solo play.

```sh
NIGHT_SHIFT_SEED=17 cargo run -p night-shift
```

## Reuse the floor and routing tools

Enable Soapbox's `generation` and `navigation` features independently or
together. The sight check below also uses `perception`. All three work
without a window or physics.

```rust
use soapbox::prelude::*;

let start = IVec2::ZERO;
let mut rng = Rng::new(17);
let footprint = |p: IVec2| p.x.abs() <= 2 && p.y.abs() <= 1;
let map = RoomLayout::grow(start, 12, 2, footprint, &mut rng).unwrap();
let routes = routes_from(start, |room| map.neighbors(room));
let (farthest, steps) = routes.reachable().next_back().unwrap();
let path = routes.path_to(farthest).unwrap();
assert_eq!(path.len(), steps + 1);
assert_eq!(path.first(), Some(&start));
assert_eq!(routes.next_step_to(farthest), Some(path[1]));

let grid = RoomGrid::new(Vec2::new(84., 62.), 6., 26.).unwrap();
let [a, b] = map.doors()[0].map(|cell| grid.center(cell));
let door = a.midpoint(b);
assert!(grid.can_stand(&map, door, 5., |_| true));
let shutters = grid.wall_sections(&map, |_| false);
assert!(!shutters.clear_between(a, b));
```

- [Generation](../../crates/soapbox/src/generation.rs) grows one connected
  floor, with up to two extra doors here. It returns `None` if the rooms
  won't fit. For a 3D building map the cells to X/Z coordinates, generate
  a layout per floor and add your own stairs. Loading a layout checks for
  duplicate or disconnected rooms and invalid doors. `RoomGrid` gives the
  cells world dimensions. Pass a door rule to `can_stand` for each small
  movement step and to `wall_sections` when building the walls for sight.
  Here the crew can enter the bay even though its shutters block sight.
- [Navigation](../../crates/soapbox/src/navigation.rs) takes a function
  that lists exits. Each link costs one step. A node can be a room, a tile,
  a 3D coordinate or an ID. `reachable()` lists the start first and then
  each destination in order of distance. The trail uses `nearest_by_key`
  to choose a bag or vault door. Guards ask `next_step_to` for just the
  next room. Run the search again when the exits change.
- [Night Shift's rules](src/lib.rs) choose a farthest room for the vault.
  Locking it leaves a route to every other room, including the office. The
  same door check drives collision and the trail. The host sends the floor
  to players including late arrivals. It checks each press against current
  positions, access and bag ownership. A disconnected player's bag becomes
  available at its last pickup spot.

## Reuse the security rules

The `perception` and `patrol` features each work on their own without a
window, audio or physics. Call them on fixed ticks on the copy in charge.

- [Perception](../../crates/soapbox/src/perception.rs) checks a `VisionCone`
  against a `Vec2` or `Vec3` position. Supply a function that checks for cover.
  The `LineOfSight` trait gives slices of Bevy boxes both `clear_between`
  for the rules and `sight_distance` for drawing the visible part of a ray.
  `loudest_noise` takes the distance sound travels to a listener, including
  any muffling you choose. Return `None` for a blocked path. `Awareness`
  reports the tick when suspicion crosses the detection threshold.
- [Patrol](../../crates/soapbox/src/patrol.rs) takes room IDs, waypoints or
  other nodes. Call `tick` at a node for the next destination. `investigate`
  temporarily redirects the patrol and preserves its remaining wait.
- [Night Shift's security](src/security.rs) chooses two routes from the
  floor seed and places two cameras. The host checks sight against the same
  wall sections used to draw the cones. It sends the crew each observer's
  position, facing and suspicion, plus the shared alarm in `Job`.

## Reuse the combat rules

Soapbox's [`combat` feature](../../crates/soapbox/src/combat.rs) works
independently of rendering, physics and the game's coordinate system.
`HitPoints` implements `HasHealth` and `Damageable`. `Magazine` implements
`HasCharges` for ammunition and `HasProgress` for reloads. Call its `tick`
once per fixed step before handling input. The firing delay and reload
run independently. Use `reload_duration()` for the full delay and
`percent()` for the progress bar.

`AimLock` takes a stable target ID and resets when the target changes or
disappears. Use `required()` and `remaining()` for a countdown. For a lock
in a Bevy component, `AimLock::tick_tracked` avoids marking idle ticks
as changes. Loading saved combat state checks health, ammunition and timer
bounds.

```rust
use soapbox::prelude::*;

let mut lock = AimLock::new(2);
let mut gun = Magazine::new(6);
let mut hp = HitPoints::new(3);
for seen in [Some(0), None, Some(1), Some(1)] {
    gun.tick();
    if lock.tick(seen) == Some(1) && gun.fire(12) {
        damage(&mut hp, 1);
    }
}
assert_eq!((gun.charges(), hp.current()), (5, 2));
```

[Night Shift](src/combat.rs) chooses the target on the host. Clients send
button presses and render the replicated results. Combat shares the same
wall checks as the security cones.

## Reuse the ability rules

Enable [`abilities`](../../crates/soapbox/src/abilities.rs) on its own.
`AbilityCharges` implements `HasCharges` and `HasCooldown`. Call `tick`
before taking requests on each fixed tick. Use `try_activate` for one
action or `activate_for` for a group. Return true for each successful
application. A charge is spent once if any succeeded. `TimedEffect` works
with the existing `StatusEffect` and `HasLifetime` traits.

```rust
use soapbox::prelude::*;

let mut ability = AbilityCharges::new(2, 64);
let mut crew = [Vec::new(), Vec::new()];
let helped = ability.activate_for(&mut crew, |effects| {
    apply_effect(effects, TimedEffect::new("armor", 32, Stacking::Ignore))
});
assert_eq!(helped, 2);
assert_eq!(ability.charges(), 1);
assert_eq!(ability.remaining(), 64);
tick_effects(&mut crew[0]);
assert_eq!(crew[0][0].ticks_left(), 31);
```

[Night Shift's crew rules](src/crew.rs) run on the host. The game decides
which teammates qualify and what their protections do. The host sends the
loadouts, cooldowns and active effects to guests, including late arrivals.
Only players present at activation see the pulse.

## Check a job

```sh
cargo test -p night-shift --no-default-features
cargo test -p night-shift --bin night-shift
```

The [security tests](src/security.rs) check patrols and cameras on 2,048
floors, sight lines, sound, searches and alarm speed. The [playtests](tests/rules.rs)
replay the same inputs twice and check both payouts on seed 0. Online tests
use local UDP ports to check guest whistles, alarm cues, late arrivals,
locked doors and bag recovery after a disconnect.
The [combat playtests](tests/combat.rs) check shot timing, resupply,
guard recovery and the cost of fighting both guards on seed 17. Online
cases cover a two-player wipe, losing the last standing player to a
disconnect and rescuing a guest with simulated network delay.
The [crew tests](tests/crew.rs) check equipment, blocked support, combined
protections, guest requests, charge costs and late arrivals. The binary tests cover route guidance,
security visuals and clipping at the screen edges.
To watch the first pickup on a desktop
with default controls, run the following from the workspace.

```sh
mkdir -p target/night-shift
NIGHT_SHIFT_SEED=17 SOAPBOX_PRESS=2:Enter,3:hold:D:3.94,7.5:E \
    SOAPBOX_SHOTS=$PWD/target/night-shift:2.9,7.3,8.4 SOAPBOX_EXIT=10 \
    cargo run -p night-shift --features dev-tools
```
