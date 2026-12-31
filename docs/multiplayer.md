# Prediction and authority

Start with one player holding right. A round trip to the host on every
step would make steering feel late. Letting every player report their own
score would let them skip the track. Relay uses different answers for
movement and points.

## Decide who can write

| Session | Runs authoritative rules | Has a local player |
| --- | --- | --- |
| `Local` | Yes | Yes |
| `Hosting` | Yes | Yes |
| `Dedicated` | Yes | No |
| `Joined` | No | Yes |

`Session::None` and `Joining` are outside this table. Use the
`in_charge` run condition for rules such as scoring and damage. A host is
both a player and the authority. Spawning once for each role gives the host
two runners.

## Give the player one entity

On the copy in charge, observe `PlayerEnters`. It fires when the match starts
and for people who join later. Use
`commands.spawn_for_player(&enters.player, bundle)`. The owner predicts
movement, the other players see interpolated movement and the runner goes
away on departure or at match end.

A shared round timer has no player owner. Spawn it once on the copy in
charge with `commands.spawn_playing((timer, Replicate::to_clients(NetworkTarget::All)))`.
Register the timer's component type for replication on every copy. A Bevy
resource on the host isn't automatically shared.

## Walk through one tick

1. The guest writes a direction into its own `ActionState<Steer>`. The
   networking layer associates the input with a tick.
2. The guest runs `walk` immediately on its predicted runner. The host runs
   `walk` for the authoritative runners. The `Simulated` query filter selects
   what each copy should move. `With<Controlled>` would miss other players
   on the host.
3. The host scores after movement. In `replicate!(app; Runs, Place => predict())`
   the prediction method applies only to `Place`. A guest waiting for its
   first point may see the runner across the line before the label changes.
4. Fresh state can make the guest correct a position and run earlier ticks
   again. Keep these rules repeatable. Play feedback through [cues](feedback.md)
   and issue irreversible decisions on the authority.
5. A third player sees that runner between received positions via
   `app.linear_interpolate::<Place>()`. Interpolation needs a way to blend
   two values. Relay's `Ease` implementation interpolates the inner vector.

## Choose the data that travels

| Need | Send | Reader |
| --- | --- | --- |
| Steering during a tick | Registered player input | Simulation through `ActionState` |
| Current health, points or stock | Replicated component | Anyone receiving that entity, including late joiners |
| A brief effect tied to an action | Registered cue | Client observer |
| A request to buy a kit | `commands.send_to_server(order)` | `MessageReader<FromPlayer<Order>>` |
| Private acknowledgement | `commands.send_to(To::Player(player), receipt)` | `MessageReader<FromServer<Receipt>>` |

Register requests and replies with `add_player_message` and
`add_server_message`. Resolve the sender through `FromPlayer.player` and
check what that player may do. A request can name an offer. The authority
looks up the price and [settles the trade](economy.md).

## Keep copies compatible

Put shared types and registration in the game's library. Register components,
input, cues and messages in the same order in every binary. Derive
`MapEntities` for input and mark entity fields with `#[entities]`. Keep
device types, sprites and optional client imports out of that library.

By default the game version separates incompatible players. Use
`Game::online_version` only when two builds actually agree on the protocol
and rules. Test a new registration with both a guest and a headless server.
