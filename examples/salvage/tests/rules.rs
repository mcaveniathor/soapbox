use salvage::{Fly, Kind, Mission, OBJECTIVES, Order, Pilot, Salvage, Step, Supply::*, game, rules};
use soapbox::playtest::Playtest;
use soapbox::prelude::*;

fn ask(play: &mut Playtest, order: Order) {
    let world = play.world_mut();
    world.commands().send_to_server(order);
    world.flush();
}

fn use_at(play: &mut Playtest, x: f32, y: f32) {
    let delta = Vec2::new(x, y) - play.one::<Pilot>().at;
    let world = play.world_mut();
    let carrying_can =
        world.query::<(&Salvage, &Item)>().iter(world).any(|(s, i)| s.kind == Kind::Can && i.in_hands_of() == Some(0));
    let per_tick = if carrying_can { 0.75 } else { 1. };
    for step in [delta.x * Vec2::X, delta.y * Vec2::Y] {
        play.input(Fly(step.normalize_or_zero()));
        play.ticks((step.length() / per_tick).round() as u32);
    }
    play.input(Fly::default());
    ask(play, Order::Use);
    play.ticks(2);
}

#[test]
fn the_crew_trades_once_and_needs_both_supplies_to_restore_the_relay() {
    let mut play = Playtest::new(game(), rules);
    play.start();
    assert_eq!(
        active_objectives(&OBJECTIVES, play.one::<Mission>()).collect::<Vec<_>>(),
        [Step::Collect, Step::FuelRelay]
    );
    use_at(&mut play, -64., -40.);
    assert_eq!(objective_progress(&OBJECTIVES, play.one::<Mission>()), 0.125);
    use_at(&mut play, -112., 32.);
    assert_eq!(play.one::<Mission>().cargo.amount(Scrap), 1);
    assert_eq!(play.one::<Mission>().shop.amount(Patch), 1);
    use_at(&mut play, 64., -40.);
    use_at(&mut play, -112., 32.);
    let mission = play.one::<Mission>();
    assert_eq!(active_objectives(&OBJECTIVES, mission).collect::<Vec<_>>(), [Step::FuelRelay]);
    assert_eq!(objective_progress(&OBJECTIVES, mission), 0.5);
    assert_eq!((mission.shop.amount(Scrap), mission.shop.amount(Patch)), (2, 0));
    assert_eq!((mission.cargo.amount(Scrap), mission.cargo.amount(Patch)), (0, 1));
    use_at(&mut play, 0., 40.);
    use_at(&mut play, 112., 8.);
    assert!(!play.one::<Mission>().restored());
    assert_eq!(play.one::<Mission>().cargo.amount(Patch), 1);
    ask(&mut play, Order::Drop);
    play.ticks(2);
    use_at(&mut play, -112., -8.);
    use_at(&mut play, 112., 8.);
    assert_eq!(play.one::<Mission>().cargo.amount(Fuel), 1);
    use_at(&mut play, 112., 8.);
    use_at(&mut play, 112., 8.);
    assert_eq!(play.one::<Mission>().action(), Some((0, 127)));
    assert_eq!(choice(&mut play), Some(InteractionChoice::blocked("Repair in progress")));
    ask(&mut play, Order::Use);
    play.ticks(63);
    assert_eq!(action_progress(play.one::<Mission>()), 0.5);
    let (_, left) = play.one::<Mission>().action().unwrap();
    play.ticks(left - 1);
    assert!(!play.one::<Mission>().restored());
    assert_eq!(play.one::<Mission>().cargo.amount(Patch), 1);
    play.ticks(1);
    let mission = play.one::<Mission>();
    assert!(mission.restored());
    assert_eq!(mission.phase, RoundPhase::Celebrating(0));
    assert_eq!(objective_progress(&OBJECTIVES, mission), 1.);
    assert!(active_objectives(&OBJECTIVES, mission).next().is_none());
    assert_eq!((mission.cargo.amount(Patch), mission.cargo.amount(Fuel)), (0, 0));
    ask(&mut play, Order::Use);
    play.ticks(3);
    assert_eq!(*play.world().resource::<State<Screen>>().get(), Screen::Menu);
    assert!(play.all::<Mission>().is_empty());
}

#[test]
fn the_guest_can_pass_the_spanner_and_a_late_arrival_sees_who_has_it() {
    let mut online = Playtest::online(2, game, rules);
    online.start();
    online[1].input(Fly(Vec2::Y));
    online.until("guest reaches spanner", 8., |all| all[0].all::<Pilot>().iter().any(|p| p.slot == 1 && p.at.y >= 37.));
    online[1].input(Fly::default());
    ask(&mut online[1], Order::Use);
    let holds = |copy: &mut Playtest, slot| {
        let world = copy.world_mut();
        world
            .query::<(&Salvage, &Item)>()
            .iter(world)
            .any(|(s, i)| s.kind == Kind::Spanner && i.in_hands_of() == Some(slot))
    };
    online.until("both see guest carrying gear", 8., |all| all.iter_mut().all(|p| holds(p, 1)));
    online[1].input(Fly(Vec2::NEG_Y));
    online.until("the guest returns", 8., |all| all[0].all::<Pilot>().iter().any(|p| p.slot == 1 && p.at.y <= -4.));
    online[1].input(Fly::default());
    ask(&mut online[1], Order::Pass);
    online.until("the host has the spanner", 8., |all| all.iter_mut().all(|p| holds(p, 0)));
    let late = online.add(Playtest::new(game(), rules));
    online.join(late);
    online.until("new arrival sees one holder", 8., |all| {
        all[late].all::<Item>().len() == 2 && holds(&mut all[late], 0) && !holds(&mut all[late], 1)
    });
}

#[test]
fn orders_out_of_reach_and_nonfinite_input_cannot_move_gear_or_collect_scrap() {
    let mut play = Playtest::new(game(), rules);
    play.start();
    let start = play.one::<Pilot>().at;
    play.input(Fly(Vec2::splat(f32::NAN)));
    ask(&mut play, Order::Use);
    play.ticks(5);
    assert_eq!(play.one::<Pilot>().at, start);
    assert_eq!(play.one::<Mission>().cargo.amount(Scrap), 0);
    assert_eq!(play.all::<Item>().len(), 2);
    assert!(play.all::<Item>().iter().all(|i| i.held.is_none()));
    play.input(Fly(Vec2::X * 1000.));
    play.ticks(16);
    assert_eq!(play.one::<Pilot>().at, start + Vec2::X * 16.);
}

fn choice(play: &mut Playtest) -> Option<InteractionChoice<salvage::Task>> {
    use bevy::ecs::system::RunSystemOnce;
    play.world_mut()
        .run_system_once(|deck: salvage::Deck, pilot: Single<&Pilot>, mission: Single<&Mission>| {
            deck.use_nearby(&pilot, &mission)
        })
        .unwrap()
}

#[test]
fn the_relay_explains_which_ingredient_is_still_missing() {
    let mut play = Playtest::new(game(), rules);
    play.start();
    use_at(&mut play, 112., 8.);
    assert_eq!(choice(&mut play), Some(InteractionChoice::blocked("Bring the fuel can")));
    use_at(&mut play, -112., -8.);
    use_at(&mut play, 112., 8.);
    assert_eq!(choice(&mut play), Some(InteractionChoice::blocked("Buy a patch at the exchange")));
    assert_eq!(play.one::<Mission>().cargo.amount(Fuel), 1);
}

#[test]
fn prompts_explain_blocked_trades_and_the_host_rechecks_reach_before_pickup() {
    use salvage::Task;

    let mut play = Playtest::new(game(), rules);
    play.start();
    assert!(choice(&mut play).is_none());
    use_at(&mut play, -112., 32.);
    let blocked = choice(&mut play).unwrap();
    assert_eq!(blocked.prompt(), "Need 2 scrap");
    assert_eq!(blocked.action(), None);
    assert_eq!(play.one::<Mission>().shop.amount(Patch), 1);

    // Stop exactly at the edge of the can's reach, then move one tick away.
    play.input(Fly(Vec2::NEG_Y));
    play.ticks(21);
    let can = choice(&mut play).unwrap();
    assert_eq!(can.prompt(), "Take fuel can");
    assert!(matches!(can.action(), Some(Task::Take(_))));
    play.input(Fly(Vec2::Y));
    ask(&mut play, Order::Use);
    play.ticks(1);
    assert!(choice(&mut play).is_none());
    assert!(play.all::<Item>().iter().all(|item| item.held.is_none()));
}

fn saving_rules(app: &mut App) {
    rules(app);
    salvage::autosave(app);
}

fn with_saves(dir: &tempfile::TempDir) -> Playtest {
    let mut play = Playtest::new(game(), saving_rules);
    assert!(play.world().contains_resource::<SaveGames>());
    play.world_mut().insert_resource(SaveGames::in_dir(dir.path()));
    play
}

#[test]
fn a_new_copy_can_finish_a_saved_mission_without_buying_or_fueling_twice() {
    let dir = tempfile::tempdir().unwrap();
    let mut play = with_saves(&dir);
    play.start();
    use_at(&mut play, -64., -40.);
    use_at(&mut play, -112., -8.);
    salvage::save_mission(play.world_mut()).unwrap();
    let pilot = play.one::<Pilot>().clone();
    drop(play);
    let mut play = with_saves(&dir);
    salvage::resume_mission(play.world_mut()).unwrap();
    play.ticks(4);
    assert_eq!(play.one::<Pilot>(), &pilot);
    assert_eq!(play.all::<Salvage>().len(), 3);
    assert_eq!(play.one::<Mission>().cargo.amount(Scrap), 1);
    use_at(&mut play, 112., 8.);
    assert_eq!(play.one::<Mission>().cargo.amount(Fuel), 1);
    use_at(&mut play, 64., -40.);
    use_at(&mut play, -112., 32.);
    use_at(&mut play, 0., 40.);
    salvage::save_mission(play.world_mut()).unwrap();
    let mission = play.one::<Mission>().clone();
    drop(play);
    let mut play = with_saves(&dir);
    salvage::resume_mission(play.world_mut()).unwrap();
    play.ticks(4);
    assert_eq!(play.one::<Mission>(), &mission);
    assert_eq!(active_objectives(&OBJECTIVES, play.one::<Mission>()).collect::<Vec<_>>(), [Step::Restore]);
    assert_eq!(objective_progress(&OBJECTIVES, play.one::<Mission>()), 0.75);
    assert_eq!(play.one::<Salvage>().kind, Kind::Spanner);
    assert_eq!(play.one::<Item>().in_hands_of(), Some(0));
    use_at(&mut play, 112., 8.);
    play.ticks(63);
    assert_eq!(action_progress(play.one::<Mission>()), 0.5);
    salvage::save_mission(play.world_mut()).unwrap();
    drop(play);

    // Save the supplies and the held tool. A new crew must initiate the repair.
    let mut play = with_saves(&dir);
    salvage::resume_mission(play.world_mut()).unwrap();
    play.ticks(130);
    assert_eq!(play.one::<Mission>(), &mission);
    assert_eq!(play.one::<Item>().in_hands_of(), Some(0));
    ask(&mut play, Order::Use);
    play.ticks(1);
    assert_eq!(play.one::<Mission>().action(), Some((0, 128)));
    play.ticks(128);
    assert!(play.one::<Mission>().restored());
    assert!(salvage::save_mission(play.world_mut()).is_err());
    ask(&mut play, Order::Use);
    play.ticks(4);
    play.start();
    assert_eq!(play.all::<Salvage>().len(), 4);
    assert_eq!(play.one::<Mission>().shop.amount(Patch), 1);
}

#[test]
fn a_damaged_checkpoint_leaves_the_menu_and_new_game_intact() {
    let dir = tempfile::tempdir().unwrap();
    let mut play = with_saves(&dir);
    std::fs::write(dir.path().join("0.json"), "{").unwrap();
    assert!(matches!(salvage::resume_mission(play.world_mut()), Err(SaveError::Format(_))));
    play.ticks(3);
    assert_eq!(*play.world().resource::<State<Screen>>().get(), Screen::Menu);
    play.start();
    assert_eq!(play.all::<Salvage>().len(), 4);
}

#[test]
fn a_new_crew_finds_guest_gear_on_the_deck() {
    let dir = tempfile::tempdir().unwrap();
    let guest_dir = tempfile::tempdir().unwrap();
    let mut online = Playtest::online(2, game, saving_rules);
    online[0].world_mut().insert_resource(SaveGames::in_dir(dir.path()));
    online[1].world_mut().insert_resource(SaveGames::in_dir(guest_dir.path()));
    online.start();
    assert!(salvage::save_mission(online[1].world_mut()).is_err());
    online[1].input(Fly(Vec2::Y));
    online.until("guest reaches spanner", 8., |all| all[0].all::<Pilot>().iter().any(|p| p.slot == 1 && p.at.y >= 37.));
    online[1].input(Fly::default());
    ask(&mut online[1], Order::Use);
    online.until("guest holds tool", 8., |all| all[0].all::<Item>().iter().any(|i| i.in_hands_of() == Some(1)));
    online[1].input(Fly(Vec2::X));
    online.until("guest moves away", 8., |all| all[0].all::<Pilot>().iter().any(|p| p.slot == 1 && p.at.x > 25.));
    assert!(online[0].world().resource::<SaveGames>().exists(salvage::AUTOSAVE_SLOT).unwrap());
    assert!(!online[1].world().resource::<SaveGames>().exists(salvage::AUTOSAVE_SLOT).unwrap());
    let at = online[0].all::<Pilot>().into_iter().find(|p| p.slot == 1).unwrap().at;
    salvage::save_mission(online[0].world_mut()).unwrap();
    drop(online);
    let mut online = Playtest::online(2, game, rules);
    online[0].world_mut().insert_resource(SaveGames::in_dir(dir.path()));
    assert!(salvage::resume_mission(online[1].world_mut()).is_err());
    salvage::resume_mission(online[0].world_mut()).unwrap();
    online.until("both see loose spanner at guest position", 8., |all| {
        all.iter_mut().all(|copy| {
            copy.all::<Salvage>().iter().any(|s| s.kind == Kind::Spanner && s.at == at)
                && copy.all::<Item>().len() == 2
                && copy.all::<Item>().iter().all(|i| i.held.is_none())
        })
    });
}

#[test]
fn successful_actions_advance_only_the_automatic_checkpoint() {
    let dir = tempfile::tempdir().unwrap();
    let mut play = with_saves(&dir);
    play.start();
    use_at(&mut play, -112., 32.);
    assert!(!play.world().resource::<SaveGames>().exists(salvage::AUTOSAVE_SLOT).unwrap());
    use_at(&mut play, -64., -40.);
    assert!(play.world().resource::<SaveGames>().exists(salvage::AUTOSAVE_SLOT).unwrap());
    salvage::save_mission(play.world_mut()).unwrap();
    use_at(&mut play, 64., -40.);
    use_at(&mut play, -112., 32.);
    use_at(&mut play, -112., -8.);
    drop(play);

    let mut fresh = with_saves(&dir);
    fresh.start();
    use_at(&mut fresh, 0., 0.);
    drop(fresh);

    let mut automatic = with_saves(&dir);
    salvage::resume_autosave(automatic.world_mut()).unwrap();
    automatic.ticks(4);
    assert_eq!(automatic.one::<Mission>().cargo.amount(Patch), 1);
    assert_eq!(automatic.one::<Pilot>().at, Vec2::new(-112., -8.));
    use_at(&mut automatic, 112., 8.);
    assert_eq!(automatic.one::<Mission>().cargo.amount(Fuel), 1);

    let mut manual = with_saves(&dir);
    salvage::resume_mission(manual.world_mut()).unwrap();
    manual.ticks(4);
    assert_eq!(manual.one::<Mission>().cargo.amount(Scrap), 1);
    assert_eq!(manual.one::<Mission>().shop.amount(Patch), 1);
    assert_eq!(manual.one::<Pilot>().at, Vec2::new(-64., -40.));
}

#[test]
fn a_failed_autosave_keeps_progress_and_the_next_action_retries() {
    let dir = tempfile::tempdir().unwrap();
    let mut play = with_saves(&dir);
    let blocked = dir.path().join("file");
    std::fs::write(&blocked, "busy").unwrap();
    play.world_mut().insert_resource(SaveGames::in_dir(blocked));
    #[derive(Resource, Default)]
    struct Failures(u32);
    play.world_mut().init_resource::<Failures>();
    play.world_mut().add_observer(|_: On<AutosaveFailed>, mut count: ResMut<Failures>| count.0 += 1);
    play.start();
    use_at(&mut play, -64., -40.);
    assert_eq!(play.one::<Mission>().cargo.amount(Scrap), 1);
    play.world_mut().insert_resource(SaveGames::in_dir(dir.path()));
    use_at(&mut play, 64., -40.);
    assert_eq!(play.world().resource::<Failures>().0, 1);
    let mut resumed = with_saves(&dir);
    salvage::resume_autosave(resumed.world_mut()).unwrap();
    resumed.ticks(4);
    assert_eq!(resumed.one::<Mission>().cargo.amount(Scrap), 2);
}

#[test]
fn timer_only_saves_on_schedule_and_repeats_without_interactions() {
    use salvage::AUTOSAVE_SLOT;
    let dir = tempfile::tempdir().unwrap();
    let mut play = with_saves(&dir);
    play.start();
    play.world_mut().insert_resource(AutosaveSettings { trigger: AutosaveTrigger::Timer, seconds: 10 });
    let start = play.tick();
    use_at(&mut play, -64., -40.);
    let elapsed = play.tick() - start;
    play.ticks(639 - elapsed as u32);
    assert!(!play.world().resource::<SaveGames>().exists(AUTOSAVE_SLOT).unwrap());
    play.ticks(1);
    assert!(play.world().resource::<SaveGames>().exists(AUTOSAVE_SLOT).unwrap());
    play.input(Fly(Vec2::X));
    play.ticks(24);
    play.input(Fly::default());
    play.ticks(616);
    let mut resumed = with_saves(&dir);
    salvage::resume_autosave(resumed.world_mut()).unwrap();
    resumed.ticks(4);
    assert_eq!(resumed.one::<Mission>().cargo.amount(Scrap), 1);
    assert_eq!(resumed.one::<Pilot>().at, Vec2::new(-40., -40.));
}

#[test]
fn combined_mode_saves_actions_without_postponing_the_timer() {
    use salvage::AUTOSAVE_SLOT;
    let dir = tempfile::tempdir().unwrap();
    let mut play = with_saves(&dir);
    play.start();
    play.world_mut().insert_resource(AutosaveSettings { trigger: AutosaveTrigger::Both, seconds: 5 });
    let start = play.tick();
    use_at(&mut play, 0., 40.);
    assert!(play.world().resource::<SaveGames>().exists(AUTOSAVE_SLOT).unwrap());
    play.input(Fly(Vec2::X));
    play.ticks(32);
    play.input(Fly::default());
    play.ticks(320 - (play.tick() - start) as u32);
    let mut resumed = with_saves(&dir);
    salvage::resume_autosave(resumed.world_mut()).unwrap();
    resumed.ticks(4);
    assert_eq!(resumed.one::<Pilot>().at, Vec2::new(32., 40.));
    assert!(resumed.all::<Item>().iter().any(|item| item.in_hands_of() == Some(0)));
}

#[test]
fn turning_autosave_off_preserves_the_last_checkpoint_and_allows_manual_saves() {
    let dir = tempfile::tempdir().unwrap();
    let mut play = with_saves(&dir);
    play.start();
    play.world_mut().insert_resource(AutosaveSettings { trigger: AutosaveTrigger::Both, seconds: 5 });
    use_at(&mut play, -64., -40.);
    play.world_mut().resource_mut::<AutosaveSettings>().trigger = AutosaveTrigger::Off;
    use_at(&mut play, 64., -40.);
    play.ticks(320);
    salvage::save_mission(play.world_mut()).unwrap();

    let mut automatic = with_saves(&dir);
    automatic.world_mut().resource_mut::<AutosaveSettings>().trigger = AutosaveTrigger::Off;
    salvage::resume_autosave(automatic.world_mut()).unwrap();
    automatic.ticks(4);
    assert_eq!(automatic.one::<Mission>().cargo.amount(Scrap), 1);

    let mut manual = with_saves(&dir);
    salvage::resume_mission(manual.world_mut()).unwrap();
    manual.ticks(4);
    assert_eq!(manual.one::<Mission>().cargo.amount(Scrap), 2);
}

#[test]
fn only_the_pilot_carrying_fuel_slows_down_until_it_is_dropped() {
    let mut play = Playtest::new(game(), rules);
    play.start();
    use_at(&mut play, -112., -8.);
    let start = play.one::<Pilot>().at;
    play.input(Fly(Vec2::X));
    play.ticks(16);
    assert_eq!(play.one::<Pilot>().at, start + 12. * Vec2::X);
    play.input(Fly::default());
    ask(&mut play, Order::Drop);
    play.ticks(2);
    play.input(Fly(Vec2::X));
    play.ticks(16);
    assert_eq!(play.one::<Pilot>().at, start + 28. * Vec2::X);
}

#[test]
fn leaving_the_relay_or_dropping_the_tool_on_the_last_tick_preserves_supplies() {
    let mut play = Playtest::new(game(), rules);
    play.start();
    for (x, y) in [(-64., -40.), (64., -40.), (-112., 32.), (-112., -8.), (112., 8.), (0., 40.), (112., 8.)] {
        use_at(&mut play, x, y);
    }
    assert!(play.one::<Mission>().action().is_some());
    play.input(Fly(Vec2::NEG_X));
    play.ticks(20);
    assert!(play.one::<Mission>().action().is_none());
    use_at(&mut play, 112., 8.);
    let (_, left) = play.one::<Mission>().action().unwrap();
    play.ticks(left - 1);
    ask(&mut play, Order::Drop);
    play.ticks(2);
    let mission = play.one::<Mission>();
    assert_eq!(mission.action(), None);
    assert!(!mission.restored());
    assert_eq!((mission.cargo.amount(Patch), mission.cargo.amount(Fuel), mission.cargo.amount(Signal)), (1, 1, 0));
}

#[test]
fn the_drone_catches_up_and_brakes_beside_the_pilot() {
    let mut play = Playtest::new(game(), rules);
    play.start();
    play.input(Fly(Vec2::X));
    play.ticks(64);
    play.input(Fly::default());
    let dock = play.one::<Pilot>().at + Vec2::new(-15., 6.);
    assert!(play.one::<salvage::Drone>().at.distance(dock) > 5.);
    play.ticks(128);
    let drone = play.one::<salvage::Drone>();
    assert!(drone.at.distance(dock) < 0.1);
    assert!(drone.velocity().length() < 0.1);
}

#[test]
fn idle_pilots_lose_air_in_the_leak_and_can_still_escape() {
    let mut play = Playtest::new(game(), rules);
    play.start();
    play.input(Fly(Vec2::NEG_Y));
    play.ticks(48);
    play.input(Fly::default());
    play.ticks(salvage::AIR);
    let pilot = play.one::<Pilot>();
    assert_eq!((pilot.air.0, pilot.frost.0), (0, 64));
    play.input(Fly(Vec2::Y));
    play.ticks(160);
    let pilot = play.one::<Pilot>();
    assert_eq!(pilot.air.0, salvage::AIR);
    assert_eq!(pilot.frost.0, 0);
}

#[test]
fn original_checkpoints_load_with_full_air_and_no_frost() {
    let dir = tempfile::tempdir().unwrap();
    let mut p = with_saves(&dir);
    std::fs::write(dir.path().join("0.json"),r#"{"version":1,"data":{"host":[0,-8],"wrecks":[true,true],"traded":false,"can":{"Deck":[-112,-8]},"spanner":{"Deck":[0,40]}}}"#).unwrap();
    salvage::resume_mission(p.world_mut()).unwrap();
    p.ticks(4);
    let pilot = p.one::<Pilot>();
    assert_eq!((pilot.air.0, pilot.frost.0), (salvage::AIR, 0));
}
