//! A bird's-eye view of the job. The host supplies the floor and its contents.
mod art;
mod controls;
mod hud;
mod lookout;

use art::*;
use night_shift::*;
use soapbox::{client::KeyNames, prelude::*};

fn main() -> AppExit {
    let mut app = game()
        .theme(Theme {
            primary: ink(MINT),
            primary_text: ink(NIGHT),
            backdrop: ink(NIGHT).with_alpha(0.25),
            panel: ink(0x22334c),
            focus: ink(GOLD),
            uppercase: true,
            corner: 2.,
            ..default()
        })
        .build();
    if let Ok(value) = std::env::var("NIGHT_SHIFT_SEED") {
        app.insert_resource(Seed(value.parse().expect("NIGHT_SHIFT_SEED must be an unsigned integer")));
    }
    app.add_plugins((rules, controls::plugin, lookout::plugin))
        .add_systems(Startup, |mut commands: Commands| {
            commands.insert_resource(ClearColor(ink(NIGHT)));
            commands.spawn((MainCamera, Camera2dRig::new(480., 270.)));
        })
        .add_systems(OnEnter(Screen::Menu), |mut commands: Commands, mut images: ResMut<Assets<Image>>| {
            commands.spawn((DespawnOnExit(Screen::Menu), Sprite::from_image(images.add(skyline()))));
        })
        .add_systems(Update, (draw, follow, guide, hud::update).chain().run_if(in_state(Screen::Playing)))
        .run()
}

fn label(ui: &Ui, title: &str, at: Vec2, size: f32, color: u32) -> impl Bundle {
    (
        Text2d::new(title),
        ui.bold(36.),
        TextColor(ink(color)),
        Transform::from_translation(at.extend(10.)).with_scale(Vec3::splat(size / 36.)),
    )
}

#[derive(Component)]
enum Sign {
    Card,
    Gate,
    Goal,
    Count,
    Vitals,
    Prompt,
    Controls,
}

#[derive(Component, Default)]
struct Trail(Vec<Vec2>);

#[derive(Component)]
struct Dot(usize);

fn draw(
    mut commands: Commands,
    ui: Res<Ui>,
    mut images: ResMut<Assets<Image>>,
    floors: Query<&Floor, Added<Floor>>,
    runners: Query<(Entity, &Runner), Without<Transform>>,
    bags: Query<Entity, (With<Bag>, Without<Transform>)>,
) {
    for floor in &floors {
        hud::spawn(&mut commands, &ui, &mut images);
        commands.spawn_playing((Trail::default(), Sprite::from_image(images.add(building(floor)))));
        commands.spawn_playing(label(&ui, "NIGHT SHIFT", Vec2::new(-178., 121.), 12., MINT));
        commands.spawn_playing(label(&ui, &format!("SEED   {}", floor.seed), Vec2::new(-178., 111.), 5., SLATE));
        commands.spawn_playing(label(&ui, "GETAWAY", center(BAY) - Vec2::Y * 18., 6., MINT));
        commands.spawn_playing(label(&ui, "VAULT", center(floor.vault) - Vec2::Y * 18., 6., RED));
        commands.spawn_playing((Sign::Card, label(&ui, "KEYCARD", center(floor.office) - Vec2::Y * 18., 6., GOLD)));
        commands.spawn_playing((
            Sign::Card,
            Sprite::from_image(images.add(icon(CARD, GOLD))),
            Transform::from_translation(center(floor.office).extend(3.)),
        ));
        for at in floor.locks() {
            let size = if at.x == center(floor.vault).x { Vec2::new(WIDTH, WALL) } else { Vec2::new(WALL, WIDTH) };
            commands.spawn_playing((
                Sign::Gate,
                Sprite::from_color(ink(RED), size),
                Transform::from_translation(at.extend(2.)),
            ));
        }
        for (kind, at, size, color) in [
            (Sign::Goal, Vec2::new(0., 121.), 9., WHITE),
            (Sign::Count, Vec2::new(178., 121.), 9., GOLD),
            (Sign::Vitals, Vec2::new(178., 110.), 6., MINT),
            (Sign::Prompt, Vec2::new(0., -107.), 7., GOLD),
            (Sign::Controls, Vec2::new(0., -128.), 6., SLATE),
        ] {
            commands.spawn_playing((kind, label(&ui, "", at, size, color)));
        }
    }
    for (id, runner) in &runners {
        let tint = [MINT, 0xff8880, 0xbda3ff, 0x66caff][runner.slot];
        commands.entity(id).insert(Sprite::from_image(images.add(icon(RUNNER, tint))));
        commands.spawn((ChildOf(id), CrewLabel, label(&ui, "", Vec2::Y * 11., 6., tint)));
    }
    for id in &bags {
        commands.entity(id).insert(Sprite::from_image(images.add(icon(BAG, GOLD))));
    }
}

#[derive(Component)]
struct CrewLabel;

fn follow(
    mut labels: Query<(&ChildOf, &mut Text2d, &mut TextColor), With<CrewLabel>>,
    mut runners: Query<(&Runner, &Gear, &Loadout, &mut Transform, &mut Sprite)>,
    mut bags: Query<(&Bag, &Item, &mut Transform), Without<Runner>>,
    time: Res<Time>,
) {
    for (parent, mut text, mut color) in &mut labels {
        let Ok((runner, kit, loadout, _, _)) = runners.get(parent.parent()) else { continue };
        let down = kit.health.is_dead();
        let crowded = runners.iter().any(|(other, ..)| {
            let delta = (other.at - runner.at).abs();
            runner.slot != other.slot && delta.x < 40. && delta.y < 8.
        });
        let value = if down {
            format!("P{} DOWN", runner.slot + 1)
        } else if crowded {
            format!("P{}", runner.slot + 1)
        } else {
            format!("P{} {}", runner.slot + 1, loadout.role.name())
        };
        if text.0 != value {
            text.0 = value;
            color.0 = ink(if down { RED } else { [MINT, 0xff8880, 0xbda3ff, 0x66caff][runner.slot] });
        }
    }
    for (runner, kit, _, mut transform, mut sprite) in &mut runners {
        sprite.color = if kit.health.is_dead() {
            ink(RED).with_alpha(0.65)
        } else if kit.protection(Role::Scout) > 0 {
            Color::WHITE.with_alpha(0.6)
        } else {
            Color::WHITE
        };
        transform.translation = runner.at.extend(5.);
        transform.translation.y += (time.elapsed_secs() * 4. + runner.slot as f32).sin() * 0.6;
    }
    for (bag, item, mut transform) in &mut bags {
        let carrier = runners.iter().find(|(r, _, _, _, _)| Some(r.slot) == item.in_hands_of());
        if let Some((runner, _, _, _, _)) = carrier {
            transform.translation = (runner.at + Vec2::new(8., -3.)).extend(6.);
            transform.scale = Vec3::splat(0.8);
        } else {
            transform.translation = bag.at.extend(3.);
            transform.scale = Vec3::ONE;
        }
    }
}

// Equal distances use the door order or bag number, independent of query order.
fn nearest_reachable(routes: &Routes<IVec2>, targets: impl Iterator<Item = (usize, Vec2)>) -> Option<Vec2> {
    routes.nearest_by_key(targets, |&(key, at)| (room_at(at), key)).map(|(_, at)| at)
}

fn guide(
    mut commands: Commands,
    keys: KeyNames,
    session: Res<Session>,
    time: Res<Time>,
    floor: Single<(&Floor, &Job)>,
    local: Single<(&Runner, &Gear, &Loadout), With<Controlled>>,
    crew: Query<(Entity, &Runner, &Gear)>,
    bags: Query<(Entity, &Bag, &Item)>,
    mut signs: Query<(&Sign, Option<&mut Text2d>, &mut Visibility)>,
    mut trail: Single<&mut Trail>,
    mut dots: Query<(Entity, &Dot, &mut Sprite)>,
) {
    let (floor, job) = *floor;
    let (mine, kit, loadout) = *local;
    let from = room_at(mine.at);
    let routes = floor.routes(from, job.stage);
    let carrying = bags.iter().any(|(_, _, item)| item.in_hands_of() == Some(mine.slot));
    let (goal, destination, target) = match job.stage {
        Stage::Search => ("Find the security keycard", floor.office, center(floor.office)),
        Stage::Card => {
            let approaches = floor.map.neighbors(floor.vault).map(center).enumerate();
            if let Some(outside) = nearest_reachable(&routes, approaches) {
                ("Unlock the vault", room_at(outside), outside.midpoint(center(floor.vault)))
            } else {
                ("No route to the vault", from, center(from))
            }
        }
        Stage::Open if job.complete() => ("Job complete", BAY, center(BAY)),
        Stage::Open if carrying => ("Carry the bag to the van", BAY, center(BAY)),
        Stage::Open if job.stowed == [true; 2] => {
            if let Some((_, r, _)) = crew.iter().find(|(_, r, k)| k.health.is_dead() && room_at(r.at) != BAY) {
                ("Revive your crew", room_at(r.at), r.at)
            } else {
                ("Meet your crew at the van", BAY, center(BAY))
            }
        }
        Stage::Open => {
            let loose = bags
                .iter()
                .filter(|(_, bag, item)| !job.stowed[bag.number] && item.held.is_none())
                .map(|(_, bag, _)| (bag.number, bag.at));
            if let Some(at) = nearest_reachable(&routes, loose) {
                ("Pick up a bag", room_at(at), at)
            } else {
                ("Meet your crew at the van", BAY, center(BAY))
            }
        }
    };
    let use_key = keys.name("Use");
    let goal = if job.failed {
        "Crew down"
    } else if !job.complete() && kit.health.is_dead() {
        "Waiting for a revive"
    } else {
        goal
    };
    let prompt = if job.finished() {
        match *session {
            Session::Hosting => format!("[{use_key}]   Return to lobby"),
            Session::Local => format!("[{use_key}]   Return to menu"),
            _ => "Waiting for the host".into(),
        }
    } else if job.extraction.elapsed > 0 {
        format!("Stay in the bay   {}%", job.extraction.elapsed * 100 / 64)
    } else if kit.health.is_dead() {
        "A teammate can revive you nearby".into()
    } else if let Some(work) = kit.revive {
        format!("Reviving P{}   {:.0}%   Stay close", work.target() + 1, 100. * work.progress())
    } else if let Some(id) = rescue(mine.at, &floor.walls(job.stage), crew.iter()) {
        format!("[{use_key}]   Revive P{}", crew.get(id).unwrap().1.slot + 1)
    } else if let Some(choice) = job.action(floor, mine, bags.iter()) {
        if choice.action().is_some() { format!("[{use_key}]   {}", choice.prompt()) } else { choice.prompt().into() }
    } else if !loadout.locked {
        "Choose before leaving the bay".into()
    } else {
        String::new()
    };
    let movement = if keys.gamepad() {
        "Left stick".into()
    } else {
        ["Move up", "Move left", "Move down", "Move right"].map(|name| keys.name(name)).join(" ")
    };
    for (sign, text, mut visible) in &mut signs {
        let value = match sign {
            Sign::Card | Sign::Gate => {
                let hide =
                    if matches!(sign, Sign::Gate) { job.stage == Stage::Open } else { job.stage != Stage::Search };
                *visible = if hide { Visibility::Hidden } else { Visibility::Inherited };
                continue;
            }
            Sign::Goal => goal.into(),
            Sign::Count => format!("BAGS    {} / 2", job.stowed.iter().filter(|&&s| s).count()),
            Sign::Vitals => {
                let ammo = if kit.gun.reload_remaining() > 0 {
                    format!("RELOAD {}%", kit.gun.percent())
                } else if kit.gun.is_empty() {
                    "EMPTY   /   RESUPPLY AT VAN".into()
                } else {
                    format!("AMMO {}/{}    MAGS {}", kit.gun.charges(), kit.gun.capacity(), kit.spares)
                };
                format!("HP  {}/{}      {ammo}", kit.health.current(), kit.health.maximum())
            }
            Sign::Prompt => prompt.clone(),
            Sign::Controls => {
                format!(
                    "[{movement}]   Move        [{}]   Sneak        [{use_key}]   Use        [{}]   Drop        [{}]   Whistle        [{}]   Fire        [{}]   Reload",
                    keys.name("Sneak"),
                    keys.name("Drop"),
                    keys.name("Whistle"),
                    keys.name("Fire"),
                    keys.name("Reload")
                )
            }
        };
        if let Some(mut text) = text
            && text.0 != value
        {
            text.0 = value;
        }
    }

    // End the route on the near side of a locked door.
    let mut points: Vec<_> = routes.path_to(destination).unwrap_or_default().into_iter().map(center).collect();
    if !job.finished() && !kit.health.is_dead() {
        points.push(target);
    } else {
        points.clear();
    }
    if trail.0 != points {
        for (id, _, _) in &dots {
            commands.entity(id).despawn();
        }
        let mut index = 0;
        for leg in points.windows(2) {
            let steps = (leg[0].distance(leg[1]) / 8.).round() as usize;
            for n in 0..steps {
                let at = leg[0].lerp(leg[1], n as f32 / steps as f32);
                commands.spawn_playing((
                    Dot(index),
                    Sprite::from_color(ink(MINT), Vec2::splat(2.)),
                    Transform::from_translation(at.extend(1.)),
                ));
                index += 1;
            }
        }
        trail.0 = points;
    }
    for (_, dot, mut sprite) in &mut dots {
        let pulse = (time.elapsed_secs() * 5. - dot.0 as f32 * 0.55).cos();
        sprite.color = ink(MINT).with_alpha(0.65 + 0.35 * pulse);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guidance_skips_unreachable_targets_and_breaks_ties_by_key() {
        let routes = routes_from(IVec2::ZERO, |_| [IVec2::X, IVec2::Y]);
        let blocked = center(IVec2::NEG_X);
        let east = center(IVec2::X) + Vec2::X * 10.;
        let north = center(IVec2::Y);
        let choose = |targets: &[(usize, Vec2)]| nearest_reachable(&routes, targets.iter().copied());
        assert_eq!(choose(&[(0, blocked)]), None);
        assert_eq!(choose(&[(0, blocked), (2, north), (1, east)]), Some(east));
        assert_eq!(choose(&[(1, east), (2, north), (0, blocked)]), Some(east));
        assert_eq!(choose(&[(1, east), (2, Vec2::ZERO)]), Some(Vec2::ZERO));
    }
}
