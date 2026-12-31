//! Game-defined components work with the same player entities used for messages.
#![cfg(all(feature = "playtest", feature = "multiplayer"))]

use bevy::ecs::system::RunSystemOnce;
use soapbox::playtest::Playtest;
use soapbox::prelude::*;

#[derive(Component)]
struct Ship(usize);

impl PlayerOwned for Ship {
    fn player_slot(&self) -> usize {
        self.0
    }
}

#[test]
fn a_sender_only_resolves_to_their_own_ship_while_both_exist() {
    let mut play = Playtest::new(Game::new("ships", "Ships", "1"), |_| {});
    play.start();
    let world = play.world_mut();
    let (player, owner) = world.query::<(Entity, &Player)>().single(world).unwrap();
    let slot = owner.player_slot();
    let other = world.spawn(Ship(slot + 1)).id();
    let lookup = |world: &mut World, sender| {
        world.run_system_once(move |ships: OwnedEntities<Ship>| ships.for_player(sender).map(|(id, _)| id)).unwrap()
    };
    assert_eq!(lookup(world, player), None);
    let mine = world.spawn(Ship(slot)).id();
    assert_eq!(lookup(world, player), Some(mine));
    assert_eq!(lookup(world, other), None);
    world.despawn(mine);
    assert_eq!(lookup(world, player), None);
    world.spawn(Ship(slot));
    world.despawn(player);
    assert_eq!(lookup(world, player), None);
}

#[cfg(feature = "voice-chat")]
#[test]
fn voice_follows_a_player_changing_and_leaving_teams() {
    #[derive(Component)]
    struct Side(u8);

    impl TeamMember for Side {
        type Team = u8;

        fn team(&self) -> u8 {
            self.0
        }
    }

    let mut play = Playtest::new(Game::new("teams", "Teams", "1"), |app| {
        app.add_systems(FixedUpdate, sync_team_voice::<Side>.run_if(in_charge));
    });
    play.start();
    let world = play.world_mut();
    let player = world.query_filtered::<Entity, With<Player>>().single(world).unwrap();
    let npc = world.spawn(Side(1)).id();
    for team in [1, 2] {
        play.world_mut().entity_mut(player).insert(Side(team));
        play.ticks(1);
        assert_eq!(play.world().get::<VoiceGroup>(player), Some(&VoiceGroup(team.into())));
        assert!(play.world().get::<VoiceGroup>(npc).is_none());
    }
    play.world_mut().entity_mut(player).remove::<Side>();
    play.ticks(1);
    assert!(play.world().get::<VoiceGroup>(player).is_none());
}
