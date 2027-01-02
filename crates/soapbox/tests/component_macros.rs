//! Use the field macros as a downstream game, without the prelude.
use soapbox::gameplay::{HasCharges, HasCooldown, HasLifetime, MovementInput, PlayerOwned};

struct Actor {
    slot: usize,
    cells: u32,
    wait: u32,
}
struct Walk(bevy::prelude::Vec3);
struct Boost(u32);

soapbox::player_owned!(Actor, slot);
soapbox::charges!(Actor, cells, 2);
soapbox::cooldown!(Actor, wait, 2 * 64);
soapbox::movement_input!(Walk, 0, bevy::prelude::Vec3);
soapbox::lifetime!(Boost, 0);

#[test]
fn fields_obey_the_same_rules_as_manual_implementations() {
    let mut actor = Actor { slot: 4, cells: 0, wait: 0 };
    assert_eq!(actor.player_slot(), 4);
    actor.set_charges(10);
    assert_eq!(actor.charges(), 2);
    assert!(!actor.try_consume(3));
    actor.restart();
    assert_eq!(actor.remaining(), 128);
    let mut boost = Boost(1);
    boost.set_ticks_left(0);
    assert!(boost.expired());
    assert_eq!(Walk(2. * bevy::prelude::Vec3::X).limited_direction(), bevy::prelude::Vec3::X);
}

#[test]
fn cue_lists_accept_a_borrowed_app_without_importing_the_extension_trait() {
    fn register(app: &mut bevy::prelude::App) {
        soapbox::cues!(app; u8, u16,);
        soapbox::cues!(app; u32);
    }
    let mut app = soapbox::Game::new("cues", "Cues", "1").build_headless();
    register(&mut app);
}
