//! Things that people pick up, carry, hand over and put down.
//!
//! The game says what its items are and what they do. This keeps track of who
//! has which, the same for everyone in the match:
//!
//! - Whoever can carry something has a [`Carrier`], with a number of their own
//!   and as many places as the game likes. The first place is their [`HANDS`].
//!   The others are a belt, a bag or a row of slots.
//! - Everything they can carry has an [`Item`], which says who holds it, and in
//!   which place.
//! - Rules use [`Items`] to move them. It changes them at once, so when two
//!   people reach for the same thing in one tick, the first to ask gets it.
//!
//! ```no_run
//! # use soapbox::prelude::*;
//! # #[derive(Component)] struct Torch;
//! # #[derive(Component)] struct Hand { reaches: Option<Entity>, drops: bool }
//! fn begin(mut commands: Commands) {
//!     commands.spawn((Torch, Item::default(), Replicate::to_clients(NetworkTarget::All)));
//! }
//!
//! // Only on the copy in charge, which sends the outcome to the others.
//! fn use_hands(people: Query<(&Carrier, &Hand)>, mut items: Items) {
//!     for (who, hand) in &people {
//!         if let Some(item) = hand.reaches {
//!             items.take(who.number, item);
//!         } else if hand.drops {
//!             items.put_down(who.number);
//!         }
//!     }
//! }
//! # fn rules(app: &mut App) { app.add_systems(FixedUpdate, use_hands.run_if(in_charge)); }
//! ```
//!
//! Whether something is within reach, where it lies, what it weighs and what
//! it looks like is up to the game. When somebody's `Carrier` is gone, because
//! they left the match, all they had is free again. For someone who falls,
//! call [`Items::drop_all`].

use bevy::ecs::system::SystemParam;
use bevy::platform::collections::HashSet;
use bevy::prelude::*;
use lightyear::prelude::AppComponentExt;
use serde::{Deserialize, Serialize};

use crate::multiplayer::{Session, in_charge};

/// The place for what someone has in their hands.
pub const HANDS: usize = 0;

/// Something that can be carried.
#[derive(Component, Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Item {
    /// Who has it, if anyone does. Change it with [`Items`].
    pub held: Option<Held>,
    /// It only fits in someone's hands.
    pub bulky: bool,
}

impl Item {
    /// The number of whoever has it in their hands.
    pub fn in_hands_of(&self) -> Option<usize> {
        self.held.filter(|held| held.place == HANDS).map(|held| held.by)
    }
}

/// Where someone carries an item.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Held {
    /// Their [`Carrier::number`].
    pub by: usize,
    /// [`HANDS`], or another of their places.
    pub place: usize,
}

/// Someone who can carry items. Only the copy in charge needs it.
#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
pub struct Carrier {
    /// Tells them from everyone else in the match, on every copy.
    /// [`Player::slot`](crate::multiplayer::Player::slot) does, for players.
    pub number: usize,
    /// How much they can carry, with what is in their hands.
    pub places: usize,
}

/// Who carries what, and the ways to change it. Change it on the copy in charge.
#[derive(SystemParam)]
pub struct Items<'w, 's> {
    items: Query<'w, 's, (Entity, &'static mut Item)>,
    carriers: Query<'w, 's, &'static Carrier>,
}

impl Items<'_, '_> {
    /// Who has this item and where, if anyone does.
    pub fn held(&self, item: Entity) -> Option<Held> {
        self.items.get(item).ok()?.1.held
    }

    /// What someone has in this place.
    pub fn at(&self, by: usize, place: usize) -> Option<Entity> {
        let held = Some(Held { by, place });
        self.items.iter().find(|(_, item)| item.held == held).map(|(entity, _)| entity)
    }

    /// What someone has in their hands.
    pub fn in_hands(&self, by: usize) -> Option<Entity> {
        self.at(by, HANDS)
    }

    /// Everything that someone has, and in which place.
    pub fn of(&self, by: usize) -> impl Iterator<Item = (usize, Entity)> {
        self.items.iter().filter_map(move |(entity, item)| {
            let held = item.held.filter(|held| held.by == by)?;
            Some((held.place, entity))
        })
    }

    /// Put an unheld item directly into a compatible, empty carrier place.
    /// Pass the game's equipment description for this entity. Bulky items
    /// still require [`HANDS`]. This never moves another item out of the way.
    pub fn equip(
        &mut self,
        by: usize,
        place: usize,
        item: Entity,
        gear: &impl crate::gameplay::Equippable<Slot = usize>,
    ) -> bool {
        if !gear.compatible_with(&place)
            || !self.carrier(by).is_some_and(|carrier| place < carrier.places)
            || self.at(by, place).is_some()
        {
            return false;
        }
        let Ok((_, mut object)) = self.items.get_mut(item) else { return false };
        if object.held.is_some() || (object.bulky && place != HANDS) {
            return false;
        }
        object.held = Some(Held { by, place });
        true
    }

    /// Takes something that nobody has. What is in their hands goes to a free
    /// place first. Says whether they have it now.
    pub fn take(&mut self, by: usize, item: Entity) -> bool {
        let free = self.items.get(item).is_ok_and(|(_, item)| item.held.is_none());
        let takes = free && self.free_hands(by);
        if takes {
            self.put(item, Some(Held { by, place: HANDS }));
        }
        takes
    }

    /// Makes room in someone's hands: what is in them goes to a free place.
    /// Says whether their hands are empty now.
    pub fn free_hands(&mut self, by: usize) -> bool {
        let Some(carrier) = self.carrier(by) else { return false };
        if self.in_hands(by).is_none() {
            return true;
        }
        (1..carrier.places).find(|place| self.at(by, *place).is_none()).is_some_and(|place| self.swap(by, place))
    }

    /// What is in someone's hands goes to that place, and what is there into
    /// their hands. Either can be nothing. Says whether anything changed.
    pub fn swap(&mut self, by: usize, place: usize) -> bool {
        let (hands, there) = (self.in_hands(by), self.at(by, place));
        let bulky = hands.and_then(|item| self.items.get(item).ok()).is_some_and(|(_, item)| item.bulky);
        let exists = self.carrier(by).is_some_and(|carrier| (1..carrier.places).contains(&place));
        if !exists || bulky || (hands, there) == (None, None) {
            return false;
        }
        for (item, place) in [(hands, place), (there, HANDS)] {
            if let Some(item) = item {
                self.put(item, Some(Held { by, place }));
            }
        }
        true
    }

    /// Lets go of what is in someone's hands, and says what that was.
    pub fn put_down(&mut self, by: usize) -> Option<Entity> {
        let item = self.in_hands(by)?;
        self.put(item, None);
        Some(item)
    }

    /// From someone's hands into another's, who puts away what they have in
    /// theirs if they can. Says whether that worked.
    pub fn give(&mut self, from: usize, to: usize) -> bool {
        let Some(item) = self.in_hands(from).filter(|_| from != to) else { return false };
        let gives = self.free_hands(to);
        if gives {
            self.put(item, Some(Held { by: to, place: HANDS }));
        }
        gives
    }

    /// Lets go of everything that someone has, and says what that was.
    pub fn drop_all(&mut self, by: usize) -> Vec<Entity> {
        let all: Vec<Entity> = self.of(by).map(|(_, item)| item).collect();
        for item in &all {
            self.put(*item, None);
        }
        all
    }

    fn carrier(&self, number: usize) -> Option<Carrier> {
        self.carriers.iter().find(|carrier| carrier.number == number).copied()
    }

    fn put(&mut self, item: Entity, held: Option<Held>) {
        if let Ok((_, mut item)) = self.items.get_mut(item) {
            item.held = held;
        }
    }
}

pub(crate) fn plugin(app: &mut App) {
    app.component::<Item>().replicate();
    app.add_observer(release_on_removal);
    app.add_systems(FixedPreUpdate, let_go.run_if(in_charge));
}

// Another player can take the same slot before the next fixed tick.
fn release_on_removal(gone: On<Remove<Carrier>>, session: Res<Session>, mut items: Items) {
    if session.in_charge()
        && let Ok(carrier) = items.carriers.get(gone.entity)
    {
        items.drop_all(carrier.number);
    }
}

/// Whoever is gone holds nothing, also not what was only just made for them.
fn let_go(mut items: Query<&mut Item>, carriers: Query<&Carrier>) {
    let there: HashSet<usize> = carriers.iter().map(|carrier| carrier.number).collect();
    for mut item in &mut items {
        if item.held.is_some_and(|held| !there.contains(&held.by)) {
            item.held = None;
        }
    }
}
