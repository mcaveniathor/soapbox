# Inventories and hotbars

Run `cargo run -p outfitter` from a checkout with the inventory features.
In Summit Supply, choose **Play** and pack for Pine Pass. Shift-click the rope.
Right-click the rations to halve the stack, then Shift-click one half. Do
the same for the flasks. The team leaves when its order matches exactly.

## Choose what owns the slots

Enable `inventory` for rules, including servers. Put `Inventory<Supply>` on a
player or chest. For a backpack that can change hands, put it on the same
entity as an [Item](items.md). If the player only cares about total amounts
and location never matters, a [stockpile](resources.md) may be enough.

Equal values can share a stack. Include quality, wear or a unique ID in
equality whenever a difference matters. The default limit is one.

```rust
use soapbox::prelude::*;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Supply { Rope, Rations }

impl Stackable for Supply {
    fn max_stack(&self) -> u32 {
        match self { Self::Rope => 1, Self::Rations => 8 }
    }
}

fn load() -> Result<Inventory<Supply>, InventoryError> {
    let mut pack = Inventory::new(12);
    pack.insert(Supply::Rations, 8)?;
    pack.split(0, 1, 4)?;
    pack.set_locked(0, true)?;
    pack.compact();
    Ok(pack)
}
```

Use `insert` or `transfer` for an exact quantity. Failure leaves both sides
unchanged. The `_partial` variants report how many fit. Use `available` and
`consume` to spend across unlocked stacks. Lock a slot to protect it from
changes, including physical sorting with `sort_by_key` and compaction.

Inventories serialize when their contents do. Loading rejects empty or
oversized stacks. Migrate older saves before lowering a stack limit.

## Show two views of the same slots

Enable `inventory-ui` on the client. It includes `inventory` and `controls`.
Register `app.add_plugins(soapbox::inventory_ui::views::<Supply>)` after
`Game::build`. Implement `InventoryLabel` on the game type.

```rust
impl InventoryLabel for Supply {
    fn label(&self) -> &str {
        match self { Self::Rope => "Rope", Self::Rations => "Rations" }
    }
    fn category(&self) -> &str {
        match self { Self::Rope => "Gear", Self::Rations => "Food" }
    }
}

fn panels(parent: &mut ChildSpawnerCommands, pack: Entity, chest: Entity) {
    use InventoryLayout::*;
    let width = || Node { width: percent(100), ..default() };
    parent.spawn((width(), InventoryView::new::<Supply>(pack, Grid(4)).browse().transfer_to(chest)));
    parent.spawn((width(), InventoryView::new::<Supply>(pack, Hotbar).slots(0..4)));
    parent.spawn((width(), InventoryView::new::<Supply>(chest, List).transfer_to(pack)));
}
```

Give the parent a column layout. The views own their children and run
during play. The grid's tabs, search and A–Z button change just that view.
The hotbar still points to slots 0 through 3. Use `Grouped` for category
headings or `Radial` for a small ring. For equipment, set `slot_names` on a
list and check both sides of swaps against your equipment rules.

Use `Added<InventorySlot>` to decorate generated nodes with your own icons.
Give decorative children `Pickable::IGNORE` so clicks reach the slot.
Read `InventoryFocus` for the cursor, selected source, hotbar and tooltip.
Suspend gameplay shortcuts while `typing` is true.

## Handle player requests

| Action | Mouse or keyboard | Gamepad |
| --- | --- | --- |
| Move the cursor | Arrows | D-pad |
| Change view | Tab | Right shoulder |
| Pick up or place | Click twice, drag, or Enter | South |
| Cancel selection | Backspace | East |
| Split half into a free slot | Right-click or X | West |
| Transfer what fits | Shift-click or T | North |
| Use | Space | Left shoulder |
| Select on the first hotbar | 1 through 0 or wheel | Navigate while another panel is open |

Middle-click an item for its actions. Right-click a single unit for the same
menu. Splitting uses the first free slot in the view's physical range. Both
halves match the same category and search text. Click Search to type, Backspace to
erase and Enter to finish. Rebind actions in Settings. A lone hotbar leaves
navigation and action keys to gameplay.

Observe `InventoryRequest` and queue requests for `FixedUpdate`. Handle
`Use` in the game. Call `request.apply(&mut bags)` for standard moves,
splits and transfers with a `Query<&mut Inventory<Supply>>`. Summit Supply's
`pack` system shows the complete path. Its tests run with `cargo test -p outfitter`.

Online, send the intended operation with game-defined container IDs, slot
indices and the expected contents or revision. Local UI entities have no
meaning on a server. Check access, reach and stale requests on the copy in
charge before changing storage. Register
`app.component::<Inventory<Supply>>().replicate()` on every copy with
a serializable supply type. Choose replication targets that can see the
contents. A hidden panel alone gives no privacy.
