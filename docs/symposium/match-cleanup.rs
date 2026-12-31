use soapbox::playtest::Playtest;
use soapbox::prelude::*;

#[derive(Component)]
struct Flag;

fn main() {
    let mut play = Playtest::new(Game::new("flags", "Flags", "1"), |app| {
        app.add_systems(OnEnter(Screen::Playing), |mut commands: Commands| {
            commands.spawn_playing(Flag);
        });
    });
    let persistent = play.world_mut().spawn(Name::new("Profile")).id();
    play.start();
    assert_eq!(play.all::<Flag>().len(), 1);
    play.world_mut().resource_mut::<NextState<Screen>>().set(Screen::Menu);
    play.ticks(1);
    assert!(play.all::<Flag>().is_empty());
    assert!(play.world().get_entity(persistent).is_ok());
    play.start();
    assert_eq!(play.all::<Flag>().len(), 1);
}
