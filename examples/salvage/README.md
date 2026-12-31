# Drift Salvage

Restore the relay alone or with up to three other pilots. Run from the Soapbox workspace.

```sh
cargo run -p salvage
```

Choose **Play** for a solo mission. For a crew, choose **Play online → Host a match**.
Other players choose **Play online → Join by address** and enter the host's address.
On the same computer use `127.0.0.1` with the default port. Start the match from the lobby.

![The deck with two scrap piles, an exchange, a fuel can, a spanner and the relay](deck.png)

| Action | Keyboard | Gamepad |
| --- | --- | --- |
| Fly | WASD or arrows | Left stick |
| Use | E | South |
| Pass | F | West |
| Drop | Q | East |

Change the bindings in Settings. Move within reach and press **Use** once per action.

1. Collect the two scrap piles. Either pilot can spend the crew's shared scrap.
2. Trade both scrap for one patch at the exchange.
3. Pick up the fuel can and use it at the relay. You can do this before trading.
   Carrying the can reduces flight speed by 25% until you deliver, drop or pass it.
4. Carry the spanner to the fueled relay and press **Use**. Stay in reach with
   the spanner for two seconds. Moving away, passing or dropping the tool
   cancels the repair and keeps both supplies available.
5. Once the signal is back, the host presses **Use** to return everyone to the lobby.
   Solo play returns to the main menu.

The escort drone follows the pilot carrying the fuel can, then the pilot
with the spanner. The repair prompt and the host check the same requirements
for distance, supplies and the tool.

Each pilot has one pair of hands. Pass to the nearest free-handed pilot in reach,
or drop the tool for someone else. If its holder leaves, the tool becomes available
where it was last picked up.

## Save and continue

Choose **Settings → Gameplay → Autosave trigger**. The game remembers
your choice. In multiplayer, only the host's settings apply.

- **Off** stops automatic saves. You can still use **Save mission** and
  **Continue autosave**. Turning the timer back on starts a full interval.
- **Actions** (default) saves after collecting scrap, trading, fueling the
  relay, picking up gear, dropping it or passing it. Guest actions count too.
- **Timer** saves every 10 seconds, 30 seconds, 1 minute (default),
  2 minutes or 5 minutes. Choose **Autosave interval** to change it.
  The timer starts fresh each mission and stops while solo play is paused.
  Opening the host's menu leaves the online match and timer running.
- **Both** saves after actions and on schedule. An action leaves the timer
  running. When both triggers fire in the same frame, the game saves once.

Choose **Continue autosave** from the main menu to play alone or from a host
lobby to bring the current crew. For a separate checkpoint, open the pause
menu and choose **Save mission**. Load it with **Continue mission**.

Each slot is shared between solo and hosted games. **Play** and **Start**
give you a fresh deck. The first autosave in a new mission replaces the
previous autosave, even if you have only been flying when the timer expires.
Finishing the repair keeps both checkpoints. If an automatic write fails,
the game shows a warning and tries again at the next trigger.

Soapbox supplies the settings rows and timer through `save-games`.
Drift Salvage registers `app.add_autosave(AUTOSAVE_SLOT, capture)` and
sends `AutosaveRequested` from the crew action observer. The game returns
`Ok(None)` when the relay is already repaired.

The [checkpoint](src/checkpoint.rs) records the remaining wrecks, trade,
fuel, gear and host position. The host keeps what they were holding.
A repair in progress must be started again after loading.
Guest gear rests where its carrier was at save time. Guests can join from
another machine without a copy of the file. If loading fails, the menu
stays open and shows the error.

## Nearby interactions

A prompt above the controls shows the nearest available action. If you have
no scrap at the exchange, it tells you how much you need. Drop the spanner
beside a relay without fuel and you can still pick it back up. An available
pickup takes precedence over a blocked repair.

The `interactions` feature works without a window or physics. See
[`Deck::use_nearby` and `Deck::pass`](src/lib.rs) for two independent
searches. The client shows each result with `InteractionHint` and the
player's current binding. The host receives only the button choice. It
repeats the search after movement and after any earlier requests in the
same tick. If you move away, the old prompt can't authorize a pickup.

## How it works

- [Rules](src/lib.rs) predict flight locally. The host checks the sender's position
  and resolves requests in fixed ticks. The can carries its own stockpile.
  The exchange trades with the crew in one operation. The relay consumes the
  patch and fuel together when the timed action finishes. `RoundRules`
  waits for the host to confirm the end of the mission.
- [Controls](src/controls.rs) send a direction and rebindable actions.
- [Presentation](src/main.rs) reads replicated state and shows temporary messages
  from cues. [Deck art](src/art.rs) uses coloured sprites and the bundled font.
- [Playtests](tests/rules.rs) complete the mission, reject invalid movement and
  check a guest handoff with a late joiner. The online test uses local UDP.

```sh
cargo test -p salvage --no-default-features --test rules
```
