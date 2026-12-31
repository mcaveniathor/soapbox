# Alder Bay

Build a coastal town and earn a charter. This single-player example tests a game
where the player issues plans and the world keeps running between clicks.

```sh
cargo run -p town
```

![Alder Bay after extending the eastern road and building a cottage](town.png)

Choose **Play**. With **Road** selected, click the first empty tile to the
right of the long road. Choose **Cottage** and click the tile directly above
your new road. Check the new bed count, then watch the population grow.

- **Left click** selects a tool or applies it to one lot. Hover over a lot
  to see why a plan might fail. Building in woods yields 2–5 timber once.
- **Right click** selects **Remove**. Left click to take down a road or
  building and recover half the coin cost, rounded down.
- **Pause** freezes production, population and taxes. You can keep building.
  Choose **1x** or **3x** to run the simulation. At 1x a day lasts five seconds.
- **Esc → Save town** replaces the one manual save. Pick **Continue town**
  from the main menu to resume, including the time left in the day.

## Earning the charter

Keep every building next to town hall or a road connected to it. Only edges
count. Red exclamation marks show disconnected lots. Restore access to bring
them back into service.

| Building | Effect while connected | Daily upkeep |
| --- | --- | --- |
| Cottage | Houses four people, or six with a park within two blocks | Free |
| Farm | Feeds eight people | 2 coins |
| Sawmill | Supplies two extra timber every two simulation seconds | 3 coins |
| Market | Lets the town tax eight more residents | 2 coins |
| Park | Improves nearby cottages once, even if several parks overlap | 1 coin |
| Road | Extends access from town hall | 1 coin per three road tiles |

Town hall collects five coins per day plus two per taxable resident. It can
tax two residents on its own. It also produces one timber every two seconds.
The town stores up to 120 timber.

Every day, up to two people arrive or leave as food and housing allow. Support
**32 residents**, connect **three markets** and **two parks**, and finish a
day with a **positive balance for that day**. You can keep building afterward.

## Running the simulation without a window

```sh
cargo test -p town --no-default-features --test rules
```

[The client](src/main.rs) sends building and speed orders. [The rules](src/lib.rs)
check each order in sequence in `FixedUpdate`. Placement previews and purchases
share the same `Requirement` checks. A `TriggerZone` measures park coverage in
city blocks. A seeded `LootTable` determines each grove's yield, and
`Regenerating` controls timber production. The road network is derived from the
map so a saved town can rebuild it on load.

[The tests](tests/rules.rs) play through the charter, break and repair a street,
compare clock speeds and resume a town partway through production.
