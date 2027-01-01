# A shot in Arena

[Arena](https://github.com/mcaveniathor/soapbox/tree/v0.4.0/examples/arena)
uses 2D Avian physics. The shooter should see a muzzle flash immediately.
The target’s shield or health changes only when the projectile arrives.
Those events can be many ticks apart.

For magazines, rechargeable shields and round resets, see
[Gameplay in four games](gameplay.md).

## Follow the trigger

| Where to look | What happens |
| --- | --- |
| [controls.rs](https://github.com/mcaveniathor/soapbox/blob/v0.4.0/examples/arena/src/controls.rs), `steer` | Writes movement, aim, fire and one-time weapon actions to `Steer`. |
| [rules.rs](https://github.com/mcaveniathor/soapbox/blob/v0.4.0/examples/arena/src/rules.rs), `give_fighter` and `give_body` | Spawns a gun and projectile list with the fighter. Adds a collider and `Shootable` on every copy. Only simulated fighters get a dynamic body. |
| `shoot` | Handles reloading and checks the firing delay, aim and ammunition. A valid shot launches a projectile and plays a `Shot` cue. |
| `hurt` | Receives `ProjectileHit` on the authority. Ignores hits after the round ends. Spends a shield charge or reduces health, sends `Struck` and awards points on a knockout. |
| [look.rs](https://github.com/mcaveniathor/soapbox/blob/v0.4.0/examples/arena/src/look.rs), `draw_shot` and `draw_struck` | Turns those two cues into separate effects. Neither observer changes health. |

The reload counter is part of the predicted `Gun` component. A second
trigger press during reload has to be rejected on the player's own copy
as well as on the host. A single host-only score prevents two players
from each deciding which shot won.

## Pick a kind of shot

Enable one physics dimension. Use `Shots::ray` for an instant trace.
Pass the shooter, origin, unit direction and reach. An intervening wall
can be the first hit. Check the returned entity before awarding damage.

For a moving projectile, attach `Projectiles::default()` to the shooter.
Arena uses this pair of calls in the firing rule.

```rust
projectiles.launch(Projectile::new(from.0, towards * SHOT_SPEED));
let muzzle = if gun.weapon() == Weapon::Sidearm { 1.6 } else { 2.2 };
commands.play_cue(shooter, Shot { from: from.0 + towards * RADIUS * muzzle, towards });
```

The muzzle effect begins ahead of the centre. The projectile starts at
the centre. Measuring flight time from the flash would give the wrong
answer. Add `.with_gravity(1.0)` to the projectile to follow the world's
gravity. Arena sets gravity to zero for its top-down view.

Online, the library uses a shootable target's position history to account
for where the shooter saw it. Give targets a collider on the same entity.
Drive moving bodies through `Position`, `Rotation` or velocity. With
multiplayer, editing the displayed `Transform` alone can put the drawing
and the hit test in different places.

## Check the time of impact

In a checkout at the release tag, run these tests.

```sh
cargo test -p arena --no-default-features --test rules
cargo test -p soapbox --no-default-features --features playtest,direct-connect,physics-2d \
    --test nearby --test shots --test projectiles
```

[Arena's test](https://github.com/mcaveniathor/soapbox/blob/v0.4.0/examples/arena/tests/rules.rs)
puts an unshielded stationary target 180 units away. Its radius is 18 and
the shot travels 900 units per second. The expected time is (180 − 18) / 900,
or 0.18 seconds. After four ticks the target must still have all its
health. Then the test waits for damage and allows a small timing error.

The library tests cover what a solo test can't show, including another
player's view of the shot. Use the explicit feature list above. Enabling
both physics dimensions skips these 2D cases.
