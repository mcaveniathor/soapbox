//! What happens in the game, and nothing about how it looks. The same rules
//! run alone, for a host and on a server.

use serde::{Deserialize, Serialize};
use soapbox::prelude::*;

/// Tells this game's matches from others'. Change it only with a new game.
pub const ID: &str = env!("CARGO_PKG_NAME");
pub const TITLE: &str = "My Game";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const MAX_PLAYERS: usize = 8;

/// Where `server --service` runs, such as "https://play.example.com", once it
/// does. It lists your servers and keeps ranks.
pub const SERVICE: &str = "";

/// What a player moves. Delete it once the game has something better.
#[derive(Component, Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Piece {
    /// The [`Player::slot`] it belongs to, for its colour.
    pub slot: usize,
}

/// Where it is, in metres from the middle.
#[derive(Component, Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
pub struct Place(pub Vec2);

/// Lets others' pieces glide between two updates.
impl Ease for Place {
    fn interpolating_curve_unbounded(from: Self, to: Self) -> impl Curve<Self> {
        FunctionCurve::new(Interval::EVERYWHERE, move |t| Place(from.0.lerp(to.0, t)))
    }
}

/// What a player wants. It comes from their computer, so check it.
#[derive(Serialize, Deserialize, Reflect, Clone, PartialEq, Debug, Default)]
pub struct Steer(pub Vec2);

impl bevy::ecs::entity::MapEntities for Steer {
    fn map_entities<M: EntityMapper>(&mut self, _: &mut M) {}
}

pub fn plugin(app: &mut App) {
    // What is sent. Every copy of the game needs the same, in the same order.
    app.component::<Piece>().replicate();
    app.component::<Place>().replicate().predict();
    app.linear_interpolate::<Place>();
    app.add_player_input::<Steer>();
    app.add_observer(give_piece).add_systems(FixedUpdate, walk);
}

/// Only happens on the copy in charge. The others get what it spawns.
fn give_piece(enters: On<PlayerEnters>, mut commands: Commands) {
    let slot = enters.player.slot;
    let place = Place(Vec2::new(slot as f32 * 1.5 - 1.5, 0.0));
    commands.spawn((Piece { slot }, place, enters.player.owns(), DespawnOnExit(Screen::Playing)));
}

/// Runs on the copy in charge, and early for your own piece.
fn walk(mut pieces: Query<(&mut Place, &ActionState<Steer>), Simulated>, time: Res<Time>) {
    for (mut place, input) in &mut pieces {
        if input.0.0.is_finite() {
            place.0 += input.0.0.clamp_length_max(1.0) * 4.0 * time.delta_secs();
        }
    }
}
