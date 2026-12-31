use soapbox::playtest::Playtest;
use soapbox::prelude::*;

#[derive(Component)]
struct Bell(u8);

#[derive(Clone)]
struct Ring;

#[derive(Resource, Default)]
struct Rings(u32);

fn countdown(mut bells: Query<(Entity, &mut Bell)>, mut commands: Commands) {
    for (entity, mut bell) in &mut bells {
        if bell.0 > 0 {
            bell.0 -= 1;
            if bell.0 == 0 {
                commands.play_cue(entity, Ring);
            }
        }
    }
}

fn main() {
    let mut play = Playtest::new(Game::new("bell", "Bell", "1"), |app| {
        app.add_cue::<Ring>()
            .add_systems(FixedUpdate, countdown)
            .init_resource::<Rings>()
            .add_observer(|_: On<Cue<Ring>>, mut rings: ResMut<Rings>| rings.0 += 1);
    });
    play.start();
    play.world_mut().spawn(Bell(3));
    play.ticks(2);
    assert_eq!(play.world().resource::<Rings>().0, 0);
    play.ticks(1);
    assert_eq!(play.world().resource::<Rings>().0, 1);
    play.ticks(4);
    assert_eq!(play.world().resource::<Rings>().0, 1);
}
