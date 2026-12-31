use soapbox::playtest::Playtest;
use soapbox::prelude::*;

#[derive(Resource, Default)]
struct Impacts(Vec<Vec2>);

fn main() {
    let mut play = Playtest::new(Game::new("range", "Range", "1"), |app| {
        app.init_resource::<Impacts>()
            .add_observer(|hit: On<ProjectileHit>, mut impacts: ResMut<Impacts>| impacts.0.push(hit.at));
    });
    play.start();
    let world = play.world_mut();
    world.spawn((RigidBody::Static, Collider::rectangle(1.0, 4.0), Position::from_xy(10.5, 0.0)));
    let gun = world.spawn((Projectiles::default(), Position::default(), Collider::circle(0.5))).id();
    play.ticks(4);
    let shot = Projectile::new(Vec2::ZERO, Vec2::X * 20.0);
    play.world_mut().get_mut::<Projectiles>(gun).unwrap().launch(shot);

    play.ticks(16);
    assert!(play.world().resource::<Impacts>().0.is_empty());
    play.until("the shot hits the wall", 0.5, |world| !world.resource::<Impacts>().0.is_empty());
    play.ticks(2);
    let hits = &play.world().resource::<Impacts>().0;
    assert_eq!(hits.len(), 1);
    assert!(hits[0].distance(Vec2::new(10.0, 0.0)) < 0.01);
    assert!(play.all::<FlyingProjectile>().is_empty());
}
