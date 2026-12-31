use serde::{Deserialize, Serialize};
use soapbox::playtest::Playtest;
use soapbox::prelude::*;

#[derive(Component, Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Distance(u32);

#[derive(Clone, Debug, Default, PartialEq, Reflect, MapEntities, Serialize, Deserialize)]
struct Walk {
    forward: bool,
}

fn rules(app: &mut App) {
    replicate!(app; Distance => predict());
    app.add_player_input::<Walk>()
        .add_observer(|joined: On<PlayerEnters>, mut commands: Commands| {
            commands.spawn_for_player(&joined.player, Distance(0));
        })
        .add_systems(FixedUpdate, walk);
}

fn walk(mut players: Query<(&mut Distance, &ActionState<Walk>), Simulated>) {
    for (mut distance, input) in &mut players {
        if input.0.forward {
            distance.0 += 1;
        }
    }
}

fn main() {
    let mut game = Playtest::online(2, || Game::new("track", "Track", "1").max_players(2), rules);
    game.start();
    game[1].input(Walk { forward: true });
    game.until("the host sees movement", 5.0, |copies| {
        copies[0].all::<Distance>().iter().any(|distance| distance.0 >= 3)
    });
    game[1].input(Walk::default());
}
