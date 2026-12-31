use night_shift::*;
use soapbox::{playtest::Playtest, prelude::*};

fn press(play: &mut Playtest, order: Order) {
    let world = play.world_mut();
    world.commands().send_to_server(order);
    world.flush();
}

fn solo() -> Playtest {
    let mut play = Playtest::new(game(), rules);
    play.world_mut().insert_resource(Seed(17));
    play.start();
    play
}

fn position(play: &mut Playtest, slot: usize, at: Vec2) {
    let world = play.world_mut();
    world.query::<&mut Runner>().iter_mut(world).find(|r| r.slot == slot).unwrap().at = at;
}

fn leave(play: &mut Playtest) {
    play.input(Walk(Vec2::X));
    play.ticks(68);
    play.input(Walk::default());
    assert!(play.one::<Loadout>().locked);
}

#[test]
fn changing_gear_preserves_role_and_returning_to_the_bay_cannot_reset_charges() {
    let mut play = solo();
    press(&mut play, Order::NextRole);
    press(&mut play, Order::NextAccessory);
    press(&mut play, Order::NextAccessory);
    press(&mut play, Order::Support);
    play.ticks(1);
    let kit = play.one::<Loadout>();
    assert_eq!(kit.role, Role::Scout);
    assert_eq!(kit.accessory, Accessory::Pouch);
    assert_eq!(kit.ability.charges(), 2);
    assert_eq!(play.one::<Gear>().spares, 3);
    leave(&mut play);
    press(&mut play, Order::Support);
    press(&mut play, Order::Support);
    play.ticks(1);
    assert_eq!(play.one::<Loadout>().ability.charges(), 1);
    assert_eq!(play.one::<Gear>().protection(Role::Scout), 192);
    position(&mut play, 0, center(BAY));
    let world = play.world_mut();
    world.query::<&mut Gear>().single_mut(world).unwrap().spares = 0;
    press(&mut play, Order::NextRole);
    press(&mut play, Order::NextAccessory);
    play.ticks(1);
    let kit = play.one::<Loadout>();
    assert!(kit.locked);
    assert_eq!(kit.role, Role::Scout);
    assert_eq!(kit.accessory, Accessory::Pouch);
    assert_eq!(kit.ability.charges(), 1);
    assert_eq!(play.one::<Gear>().spares, 3);
}

#[test]
fn a_loader_trades_one_charge_for_a_shorter_reload() {
    let mut play = solo();
    press(&mut play, Order::NextAccessory);
    leave(&mut play);
    assert_eq!(play.one::<Loadout>().ability.charges(), 2);
    press(&mut play, Order::Fire);
    play.ticks(1);
    press(&mut play, Order::Reload);
    play.ticks(48);
    assert_eq!(play.one::<Gear>().gun.reload_remaining(), 1);
    play.ticks(1);
    assert!(play.one::<Gear>().gun.is_full());
    assert_eq!(play.one::<Gear>().spares, 1);
}

#[test]
fn healing_requires_an_injury_and_cannot_be_repeated_during_cooldown() {
    let mut play = solo();
    leave(&mut play);
    press(&mut play, Order::Support);
    play.ticks(1);
    assert_eq!(play.one::<Loadout>().ability, AbilityCharges::new(3, 512));
    let world = play.world_mut();
    damage(&mut world.query::<&mut Gear>().single_mut(world).unwrap().health, 3);
    press(&mut play, Order::Support);
    press(&mut play, Order::Support);
    play.ticks(1);
    assert_eq!(play.one::<Gear>().health.current(), 3);
    assert_eq!(play.one::<Loadout>().ability.charges(), 2);
    assert_eq!(play.one::<Loadout>().ability.remaining(), 512);
}

#[test]
fn the_enforcers_plate_stops_exactly_one_hit_even_under_crossfire() {
    let mut play = solo();
    for _ in 0..3 {
        press(&mut play, Order::NextRole);
    }
    play.ticks(1);
    position(&mut play, 0, Vec2::X * 10.);
    let world = play.world_mut();
    world.query::<&mut Job>().single_mut(world).unwrap().alarmed = true;
    for mut guard in world.query_filtered::<&mut Watch, With<Guard>>().iter_mut(world) {
        guard.at = Vec2::ZERO;
        guard.facing = Vec2::X;
    }
    press(&mut play, Order::Support);
    play.ticks(AIM - 1);
    assert_eq!(play.one::<Gear>().protection(Role::Enforcer), 6 * 64 - AIM + 2);
    play.ticks(1);
    assert_eq!(play.one::<Gear>().health.current(), 3);
    assert_eq!(play.one::<Gear>().protection(Role::Enforcer), 0);
}

#[test]
fn support_reaches_the_edge_of_its_radius_but_respects_the_jamb_and_the_bay_shutter() {
    let walls = Floor::generate(17).walls(Stage::Search);
    assert!(in_support_range(Vec2::ZERO, Vec2::X * 44., &walls));
    assert!(!in_support_range(Vec2::ZERO, Vec2::X * 44.1, &walls));
    assert!(!in_support_range(Vec2::new(34., 18.), Vec2::new(50., 18.), &walls));
    assert!(!in_support_range(Vec2::new(-136., 0.), Vec2::new(-116., 0.), &walls));
}

#[derive(Resource, Default)]
struct Helped(Vec<Role>);

fn record(app: &mut App) {
    rules(app);
    app.init_resource::<Helped>().add_observer(|cue: On<Cue<Signal>>, mut log: ResMut<Helped>| {
        if let Signal::Support(role, _) = cue.what {
            log.0.push(role);
        }
    });
}

#[test]
fn a_guest_and_host_combine_protection_and_a_late_joiner_gets_state_without_old_cues() {
    let mut online = Playtest::online(2, game, record);
    online[0].world_mut().insert_resource(Seed(17));
    online.start();
    online.until("crew is outfitted", 5., |all| all.iter_mut().all(|p| p.all::<Loadout>().len() == 2));
    assert_eq!(online[1].mine::<Loadout>().unwrap().role, Role::Scout);
    press(&mut online[1], Order::NextRole);
    press(&mut online[1], Order::NextAccessory);
    press(&mut online[0], Order::NextRole);
    online.until("both see the guest's equipment", 5., |all| {
        all.iter_mut().all(|p| {
            let world = p.world_mut();
            world.query::<(&Runner, &Loadout)>().iter(world).all(|(r, l)| match r.slot {
                0 => l.role == Role::Scout && l.accessory == Accessory::Battery,
                1 => l.role == Role::Tech && l.accessory == Accessory::Loader,
                _ => false,
            })
        })
    });
    for slot in 0..2 {
        position(&mut online[0], slot, center(IVec2::X) + Vec2::X * slot as f32 * 12.);
    }
    online
        .until("both players deployed", 4., |all| all.iter_mut().all(|p| p.all::<Loadout>().iter().all(|l| l.locked)));
    press(&mut online[1], Order::NextRole);
    press(&mut online[1], Order::NextAccessory);
    press(&mut online[1], Order::Support);
    press(&mut online[0], Order::Support);
    online.until("both effects applied to both runners", 3., |all| {
        all.iter_mut().all(|p| {
            let helped = &p.world().resource::<Helped>().0;
            helped.len() == 4
                && p.all::<Gear>().iter().all(|kit| kit.protection(Role::Scout) > 0 && kit.protection(Role::Tech) > 0)
        })
    });
    for p in &online {
        let log = &p.world().resource::<Helped>().0;
        assert_eq!(log.iter().filter(|&&role| role == Role::Tech).count(), 2);
        assert_eq!(log.iter().filter(|&&role| role == Role::Scout).count(), 2);
    }
    let guest = online[1].mine::<Loadout>().unwrap();
    assert_eq!((guest.role, guest.accessory, guest.ability.charges()), (Role::Tech, Accessory::Loader, 1));
    let late = online.add(Playtest::new(game(), record));
    online.join(late);
    online.until("new arrival sees the active camera loop", 4., |all| {
        let p = &mut all[late];
        p.all::<Gear>().iter().filter(|kit| kit.protection(Role::Tech) > 0).count() == 2
            && p.all::<Loadout>().iter().filter(|l| l.locked).count() == 2
            && p.mine::<Loadout>().is_some_and(|l| !l.locked)
    });
    assert!(online[late].world().resource::<Helped>().0.is_empty());
}

#[test]
fn the_medic_heals_a_guest_through_an_open_door_but_cannot_replace_a_revive() {
    let mut online = Playtest::online(2, game, rules);
    online[0].world_mut().insert_resource(Seed(17));
    online.start();
    online.until("both kits received", 5., |all| all.iter_mut().all(|p| p.all::<Gear>().len() == 2));
    let world = online[0].world_mut();
    // Keep the doorway clear of other damage while the guest receives the updates.
    for entity in world.query_filtered::<Entity, With<Watch>>().iter(world).collect::<Vec<_>>() {
        world.despawn(entity);
    }
    for (runner, mut kit) in world.query::<(&Runner, &mut Gear)>().iter_mut(world) {
        if runner.slot == 1 {
            damage(&mut kit.health, 3);
        }
    }
    position(&mut online[0], 0, Vec2::new(34., 18.));
    position(&mut online[0], 1, Vec2::new(50., 18.));
    press(&mut online[0], Order::Support);
    online.run(0.2);
    assert_eq!(online[0].mine::<Loadout>().unwrap().ability.charges(), 3);
    assert_eq!(online[1].mine::<Gear>().unwrap().health.current(), 1);

    position(&mut online[0], 0, Vec2::new(34., 0.));
    position(&mut online[0], 1, Vec2::new(50., 0.));
    press(&mut online[0], Order::Support);
    online.until("guest healed from one to three", 3., |all| all[1].mine::<Gear>().unwrap().health.current() == 3);
    assert_eq!(online[0].mine::<Loadout>().unwrap().ability.charges(), 2);

    let world = online[0].world_mut();
    for (runner, mut kit, mut loadout) in world.query::<(&Runner, &mut Gear, &mut Loadout)>().iter_mut(world) {
        if runner.slot == 1 {
            damage(&mut kit.health, 3);
        } else {
            loadout.ability.set_remaining(0);
        }
    }
    online.until("guest down", 3., |all| all[1].mine::<Runner>().unwrap().down);
    for player in &mut online {
        press(player, Order::Support);
    }
    online.run(0.2);
    assert!(online[1].mine::<Runner>().unwrap().down);
    assert_eq!(online[0].mine::<Loadout>().unwrap().ability.charges(), 2);
    assert_eq!(online[1].mine::<Loadout>().unwrap().ability.charges(), 3);
    assert!(online[0].mine::<Gear>().unwrap().effects.is_empty());
    press(&mut online[0], Order::Use);
    online.until("revived with Use", 3., |all| all[1].mine::<Gear>().unwrap().health.current() == 2);
}
