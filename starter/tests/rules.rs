//! Plays the rules without a window, tick by tick. Change these along with the
//! game; `Playtest` in soapbox's README says what else they can do.

use soapbox::playtest::Playtest;
use soapbox::prelude::*;
use {{crate_name}}::rules::{self, Place, Steer};

fn play() -> Playtest {
    let mut play = Playtest::new(Game::new(rules::ID, rules::TITLE, rules::VERSION), rules::plugin);
    play.start();
    play
}

#[test]
fn steering_right_moves_the_piece() {
    let mut play = play();
    let start = play.one::<Place>().0;
    play.input(Steer(Vec2::X));
    play.ticks(64);
    let end = play.one::<Place>().0;
    assert!(end.x > start.x + 3.0, "from {start} to {end}");
}

#[test]
fn nobody_can_cheat_with_their_input() {
    let mut play = play();
    let start = play.one::<Place>().0;
    play.input(Steer(Vec2::splat(f32::NAN)));
    play.ticks(8);
    assert_eq!(play.one::<Place>().0, start);
    play.input(Steer(Vec2::X * 1000.0));
    play.ticks(64);
    let end = play.one::<Place>().0;
    assert!(end.distance(start) < 5.0, "from {start} to {end}");
}
