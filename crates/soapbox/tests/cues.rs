//! Cues between several copies of a small game: everyone sees each once.
#![cfg(all(feature = "direct-connect", feature = "playtest"))]

use std::collections::BTreeMap;
use std::time::Duration;

use bevy::ecs::entity::MapEntities;
use serde::{Deserialize, Serialize};
use soapbox::multiplayer::*;
use soapbox::playtest::{OnlinePlaytest, Playtest};
use soapbox::prelude::*;

/// How many shots it fired, and until when it can't.
#[derive(Component, Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
struct Ship {
    slot: usize,
    shots: u32,
    reload: u8,
    /// Changed by the copy in charge only, so that the owner's copy is wrong
    /// about it and has to play its last ticks again.
    drift: u32,
}

#[derive(Serialize, Deserialize, Reflect, Clone, PartialEq, Debug, Default)]
struct Steer(bool);

impl MapEntities for Steer {
    fn map_entities<M: EntityMapper>(&mut self, _: &mut M) {}
}

/// Whose shot, and which of theirs.
#[derive(Serialize, Deserialize, Clone, Debug)]
struct Shot(usize, u32);

/// Only the copy in charge knows.
#[derive(Serialize, Deserialize, Clone, Debug)]
struct Hurt(usize);

#[derive(Resource, Default)]
struct Seen {
    /// How often each shot was shown.
    shots: BTreeMap<(usize, u32), u32>,
    /// Of whom, and whether that is this copy's player.
    hurt: Vec<(usize, bool)>,
    /// Shots whose ship this copy didn't know, or was wrong about being its own.
    odd: u32,
    /// Ticks that were played again.
    again: u32,
}

fn rules(app: &mut App) {
    app.component::<Ship>().replicate().predict();
    app.add_player_input::<Steer>().add_cue::<Shot>().add_cue::<Hurt>().init_resource::<Seen>();
    app.add_observer(|enters: On<PlayerEnters>, mut commands: Commands| {
        let ship = Ship { slot: enters.player.slot, ..default() };
        commands.spawn((ship, enters.player.owns(), DespawnOnExit(Screen::Playing)));
    });
    app.add_systems(FixedUpdate, (shoot, drift.run_if(in_charge)).chain());
    app.add_systems(FixedUpdate, |mut seen: ResMut<Seen>, again: Option<Res<lightyear::prelude::Rollback>>| {
        seen.again += u32::from(again.is_some());
    });
    app.add_observer(|shot: On<Cue<Shot>>, ships: Query<(&Ship, Has<Controlled>)>, mut seen: ResMut<Seen>| {
        *seen.shots.entry((shot.what.0, shot.what.1)).or_default() += 1;
        let ship = shot.by.and_then(|by| ships.get(by).ok());
        let fits = ship.is_some_and(|(ship, mine)| ship.slot == shot.what.0 && mine == shot.mine);
        seen.odd += u32::from(!fits);
    });
    app.add_observer(|hurt: On<Cue<Hurt>>, mut seen: ResMut<Seen>| seen.hurt.push((hurt.what.0, hurt.mine)));
}

fn shoot(mut ships: Query<(Entity, &mut Ship, &ActionState<Steer>), Simulated>, mut commands: Commands) {
    for (entity, mut ship, input) in &mut ships {
        if ship.reload > 0 {
            ship.reload -= 1;
        } else if input.0.0 {
            ship.reload = 7;
            ship.shots += 1;
            commands.play_cue(entity, Shot(ship.slot, ship.shots));
        }
    }
}

fn drift(mut ships: Query<&mut Ship>, mut tick: Local<u32>) {
    *tick += 1;
    if tick.is_multiple_of(20) {
        for mut ship in &mut ships {
            ship.drift += 1;
        }
    }
}

fn start(bad: Option<BadNetwork>) -> OnlinePlaytest {
    let copies = (0..3).map(|_| {
        let mut copy = Playtest::new(Game::new("test", "Test", "1").max_players(4), rules);
        // Before it connects, because each connection keeps the one it started with.
        copy.world_mut().resource_mut::<MultiplayerSettings>().bad_network = bad;
        copy
    });
    let mut online = OnlinePlaytest::of(copies);
    online.host();
    online.join(1);
    online.join(2);
    online.start();
    online.until("everyone has a ship", 20.0, |copies| {
        copies.iter_mut().all(|copy| copy.all::<Ship>().len() == 3 && copy.mine::<Ship>().is_some())
    });
    online.run(0.5);
    online
}

fn seen(copy: &Playtest) -> &Seen {
    copy.world().resource::<Seen>()
}

/// Everyone fires for a while, then what each copy showed is compared.
fn everyone_sees_each_shot_once(bad: Option<BadNetwork>) {
    let mut online = start(bad);
    for copy in online.copies() {
        copy.input(Steer(true));
    }
    online.run(3.0);
    for copy in online.copies() {
        copy.input(Steer(false));
    }
    online.run(1.5);
    let fired: BTreeMap<(usize, u32), u32> =
        online[0].all::<Ship>().iter().flat_map(|s| (1..=s.shots).map(|n| ((s.slot, n), 1))).collect();
    assert!(fired.len() > 30, "only {} shots", fired.len());
    for (i, copy) in online.copies().iter().enumerate() {
        assert_eq!(seen(copy).shots, fired, "copy {i}");
        assert_eq!(seen(copy).odd, 0, "copy {i}");
    }
    assert!(seen(&online[1]).again > 20, "nothing was played again, so this tested little");
}

#[test]
fn everyone_sees_each_shot_once_nearby() {
    everyone_sees_each_shot_once(None);
}

#[test]
fn everyone_sees_each_shot_once_on_a_bad_network() {
    let bad = BadNetwork { delay: Duration::from_millis(60), jitter: Duration::from_millis(15), loss: 0.05 };
    everyone_sees_each_shot_once(Some(bad));
}

#[test]
fn your_own_shot_does_not_wait_for_the_network() {
    let bad = BadNetwork { delay: Duration::from_millis(150), ..default() };
    let mut online = start(Some(bad));
    online[1].input(Steer(true));
    online.until("the shooter sees it", 0.1, |copies| !seen(&copies[1]).shots.is_empty());
    assert!(seen(&online[0]).shots.is_empty() && seen(&online[2]).shots.is_empty(), "it can't be there yet");
    online.until("the others see it", 5.0, |copies| copies.iter().all(|copy| !seen(copy).shots.is_empty()));
}

#[test]
fn what_only_the_host_knows_reaches_everyone_once() {
    let mut online = start(None);
    let world = online[0].world_mut();
    let hurt = world.query::<(Entity, &Ship)>().iter(world).find(|(_, s)| s.slot == 1).unwrap().0;
    world.commands().play_cue(hurt, Hurt(1));
    world.flush();
    online.run(1.0);
    let hurt: Vec<_> = online.copies().iter().map(|copy| seen(copy).hurt.clone()).collect();
    assert_eq!(hurt, [vec![(1, false)], vec![(1, true)], vec![(1, false)]]);
}
