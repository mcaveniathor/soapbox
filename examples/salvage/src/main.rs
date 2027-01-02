//! The deck, pilots and instruments. All gameplay lives in the headless library.
mod art;
mod controls;

use art::*;
use salvage::Supply::*;
use salvage::*;
use soapbox::client::{Prompt, hint};
use soapbox::prelude::*;

fn main() -> AppExit {
    game()
        .settings::<AutosaveSettings>()
        .build()
        .add_settings_rows(Tab::new("Gameplay"), AutosaveSettings::rows())
        .add_plugins((rules, autosave, controls::plugin))
        .add_menu_item(MenuItem::run("Continue mission", resume(resume_mission)).only_if(has_save(SLOT)))
        .add_menu_item(MenuItem::run("Continue autosave", resume(resume_autosave)).only_if(has_save(AUTOSAVE_SLOT)))
        .add_pause_item(
            MenuItem::run("Save mission", |commands| {
                commands.queue(|world: &mut World| match save_mission(world) {
                    Ok(()) => {
                        world.commands().show_notice("Mission saved", "Continue from the main menu or host lobby.")
                    }
                    Err(error) => world.commands().show_notice("Could not save", error.to_string()),
                });
            })
            .only_if(|world| world.resource::<Session>().in_charge()),
        )
        .add_lobby_lines(|world| {
            let mut lines = vec![];
            if *world.resource::<Session>() == Session::Hosting {
                if has_save(SLOT)(world) {
                    lines.push(Line::button("Continue mission", resume(resume_mission)));
                }
                if has_save(AUTOSAVE_SLOT)(world) {
                    lines.push(Line::button("Continue autosave", resume(resume_autosave)));
                }
            }
            lines
        })
        .add_observer(|_: On<AutosaveFailed>, mut toast: Single<(&mut Text2d, &mut Toast)>| {
            toast.0.0 = "AUTOSAVE FAILED".into();
            toast.1.0 = 3.;
        })
        .add_systems(Startup, |mut commands: Commands| {
            commands.insert_resource(ClearColor(ink(SPACE)));
            commands.spawn((MainCamera, Camera2dRig::new(320., 180.)));
        })
        .add_systems(OnEnter(Screen::Playing), (deck, hud))
        .add_systems(Update, (draw, follow, status).chain().run_if(in_state(Screen::Playing)))
        .add_observer(feedback)
        .run()
}

#[derive(Component)]
struct Goal;
#[derive(Component)]
struct Counts;
#[derive(Component)]
struct Toast(f32);

fn hud(mut commands: Commands, ui: Res<Ui>) {
    commands.spawn_playing((Goal, label(&ui, "", 0., 67., 5., WHITE)));
    commands.spawn_playing((Counts, label(&ui, "", 75., 80., 5., CYAN)));
    commands.spawn_playing((Toast(0.), label(&ui, "", 0., -70., 5., GOLD)));
    commands
        .spawn_playing(Node {
            position_type: PositionType::Absolute,
            bottom: percent(9.),
            width: percent(100.),
            column_gap: px(24.),
            justify_content: JustifyContent::Center,
            ..default()
        })
        .with_children(|row| {
            for (control, order) in [("Use", Order::Use), ("Pass", Order::Pass)] {
                row.spawn((InteractionHint::new(control), Hint(order), ui.bold(20.), TextColor(ink(CYAN))));
            }
        });
    commands
        .spawn_playing(Node {
            position_type: PositionType::Absolute,
            bottom: px(8.),
            width: percent(100.),
            justify_content: JustifyContent::Center,
            ..default()
        })
        .with_children(|row| {
            hint(
                row,
                &ui,
                &[
                    Prompt::control("Move up"),
                    Prompt::control("Move left"),
                    Prompt::control("Move down"),
                    Prompt::control("Move right"),
                ],
                "Move",
            );
            for name in ["Use", "Pass", "Drop"] {
                hint(row, &ui, &[Prompt::control(name)], name);
            }
        });
}

fn draw(
    mut commands: Commands,
    ui: Res<Ui>,
    pilots: Query<(Entity, &Pilot), Without<Transform>>,
    cargo: Query<(Entity, &Salvage), Without<Transform>>,
    drones: Query<Entity, (With<Drone>, Without<Transform>)>,
) {
    for id in &drones {
        pixel_art(&mut commands, id, DRONE, CYAN);
    }
    for (id, pilot) in &pilots {
        let color = [GOLD, CYAN, CORAL, 0xb699ff][pilot.slot % 4];
        pixel_art(&mut commands, id, PILOT, color);
        commands.spawn((label(&ui, &format!("P{}", pilot.slot + 1), 0., 12., 4., color), ChildOf(id)));
    }
    for (id, loot) in &cargo {
        let (pattern, color, title) = match loot.kind {
            Kind::Wreck => (WRECK, GOLD, "SCRAP"),
            Kind::Can => (CAN, CORAL, "FUEL"),
            Kind::Spanner => (TOOL, CYAN, "SPANNER"),
        };
        pixel_art(&mut commands, id, pattern, color);
        commands.spawn((label(&ui, title, 0., -11., 4., color), ChildOf(id), Tag(id)));
    }
}

#[derive(Component)]
struct Tag(Entity);

fn follow(
    mut pilots: Query<(&Pilot, &mut Transform)>,
    mut drones: Query<(&Drone, &mut Transform), (Without<Pilot>, Without<Salvage>)>,
    mut cargo: Query<(&Salvage, Option<&Item>, &mut Transform), Without<Pilot>>,
    mut tags: Query<(&Tag, &mut Visibility)>,
    items: Query<&Item>,
    time: Res<Time>,
) {
    for (drone, mut pos) in &mut drones {
        pos.translation = drone.at.extend(9.);
        pos.translation.y += (time.elapsed_secs() * 4.).sin();
    }
    for (pilot, mut pos) in &mut pilots {
        pos.translation = pilot.at.extend(5.);
        pos.translation.y += (time.elapsed_secs() * 3. + pilot.slot as f32).sin();
    }
    for (loot, item, mut pos) in &mut cargo {
        let carrier = item.and_then(Item::in_hands_of).and_then(|slot| pilots.iter().find(|(p, _)| p.slot == slot));
        if let Some((pilot, _)) = carrier {
            pos.translation = (pilot.at + Vec2::new(10., 1.)).extend(8.);
            pos.scale = Vec3::splat(0.75);
        } else {
            pos.translation = loot.at.extend(2.);
            pos.scale = Vec3::ONE;
        }
    }
    for (tag, mut shown) in &mut tags {
        *shown =
            if items.get(tag.0).is_ok_and(|i| i.held.is_some()) { Visibility::Hidden } else { Visibility::Inherited };
    }
}

fn feedback(event: On<Cue<Notice>>, mut toast: Single<(&mut Text2d, &mut Toast)>) {
    let text = match event.what {
        Notice::Collected => "+1 SCRAP",
        Notice::Traded => "PATCH RECEIVED",
        Notice::Fueled => "RELAY FUELED",
        Notice::Repaired => "SIGNAL RESTORED",
        Notice::Passed => "HANDOFF COMPLETE",
        Notice::Dropped => "DROPPED",
        Notice::PickedUp => "PICKED UP",
    };
    toast.0.0 = text.into();
    toast.1.0 = 1.4;
}

#[derive(Component)]
struct Hint(Order);

fn status(
    deck: Deck,
    mut hints: Query<(&Hint, &mut InteractionHint)>,
    mission: Single<&Mission>,
    session: Res<Session>,
    time: Res<Time>,
    mut goal: Single<&mut Text2d, With<Goal>>,
    mut counts: Single<&mut Text2d, (With<Counts>, Without<Goal>)>,
    mut toast: Single<(&mut Text2d, &mut Toast), (Without<Goal>, Without<Counts>)>,
    mine: Single<&Pilot, With<Controlled>>,
    gear: Query<(&Salvage, &Item)>,
    mut lamps: Query<&mut Sprite, With<art::Lamp>>,
) {
    let stock = &mission.cargo;
    let (scrap, patch, fuel) = (stock.amount(Scrap), stock.amount(Patch), stock.amount(Fuel));
    let held = gear.iter().find(|(_, i)| i.in_hands_of() == Some(mine.slot)).map(|(s, _)| s.kind);
    let carried = |kind| gear.iter().any(|(s, i)| s.kind == kind && i.held.is_some());
    let next = active_objectives(&OBJECTIVES, &**mission).next();
    let task = if mission.restored() {
        if *session == Session::Hosting {
            "Relay online!  Use to return to the lobby"
        } else if *session == Session::Local {
            "Relay online!  Use to return to the menu"
        } else {
            "Relay online!  Waiting for the host"
        }
    } else if let Some((slot, _)) = mission.action() {
        if slot == mine.slot { "Keep the spanner near the relay" } else { "Move near the relay to help" }
    } else if held == Some(Kind::Can) {
        "Heavy load • Bring the fuel can to the relay"
    } else if next == Some(Step::Collect) {
        "Collect both scrap piles to buy a patch"
    } else if next == Some(Step::Buy) {
        "Trade 2 scrap for a patch at the exchange"
    } else if next == Some(Step::FuelRelay) && carried(Kind::Can) {
        "Fuel is on the way. Bring the spanner to the relay"
    } else if next == Some(Step::FuelRelay) && held.is_some() {
        "Drop or pass the spanner, then pick up fuel"
    } else if next == Some(Step::FuelRelay) {
        "Take the fuel can to the relay"
    } else if held != Some(Kind::Spanner) && carried(Kind::Spanner) {
        "Relay fueled! Your crewmate has the spanner"
    } else if held != Some(Kind::Spanner) {
        "Pick up the spanner to repair the relay"
    } else {
        "Use the spanner at the relay"
    };
    if goal.0 != task {
        goal.0 = task.into();
    }
    let values = if mine.frost.0 > 0 || mine.air.0 < AIR {
        format!(
            "FROST {}%   AIR {}%   {}",
            mine.frost.0 * 100 / 64,
            mine.air.0 * 100 / AIR,
            if mine.at.y < LEAK_EDGE { "Move up" } else { "Refilling" }
        )
    } else if mission.action().is_some() {
        format!("REPAIR   {}%", (action_progress(&**mission) * 100.) as u32)
    } else {
        format!("SCRAP   {scrap}/2       PATCH   {patch}/1       FUEL   {fuel}/1")
    };
    if counts.0 != values {
        counts.0 = values;
    }
    for mut lamp in &mut lamps {
        lamp.color = ink(if mission.restored() {
            CYAN
        } else if fuel == 1 {
            GOLD
        } else {
            CORAL
        });
    }
    for (hint, mut label) in &mut hints {
        let choice = match hint.0 {
            _ if mission.restored() || toast.1.0 > 0. => None,
            Order::Use => deck.use_nearby(&mine, &mission),
            Order::Pass => deck.pass(&mine),
            Order::Drop => None,
        };
        label.show(choice.as_ref());
    }
    toast.1.0 -= time.delta_secs();
    if toast.1.0 <= 0. && !toast.0.0.is_empty() {
        toast.0.0.clear();
    }
}

fn has_save(slot: u32) -> impl Fn(&World) -> bool {
    move |world| world.resource::<SaveGames>().exists(slot).unwrap_or(false)
}

fn resume(load: fn(&mut World) -> Result<(), SaveError>) -> impl Fn(&mut Commands) {
    move |commands| {
        commands.queue(move |world: &mut World| {
            if let Err(error) = load(world) {
                world.commands().show_notice("Could not continue", error.to_string());
            }
        })
    }
}
