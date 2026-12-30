//! Who moves where, who hits whom, and who wins.

use bevy::ecs::entity::MapEntities;
use serde::{Deserialize, Serialize};
use soapbox::prelude::*;

/// Half the size of the arena.
pub const ARENA: Vec2 = Vec2::new(700.0, 450.0);
pub const RADIUS: f32 = 18.0;
const SPEED: f32 = 260.0;
/// How far a shot flies in a second.
pub const SHOT_SPEED: f32 = 900.0;
const HEALTH: u8 = 4;
/// Ticks between two shots.
const RELOAD: u8 = 16;
const POINTS_TO_WIN: u32 = 10;
/// Ticks between winning and what comes after.
const CELEBRATE: u16 = 64 * 5;

/// The walls inside the arena: middle and half size.
pub const WALLS: [(Vec2, Vec2); 6] = [
    (Vec2::new(0.0, 170.0), Vec2::new(130.0, 14.0)),
    (Vec2::new(0.0, -170.0), Vec2::new(130.0, 14.0)),
    (Vec2::new(-330.0, 0.0), Vec2::new(14.0, 120.0)),
    (Vec2::new(330.0, 0.0), Vec2::new(14.0, 120.0)),
    (Vec2::new(-480.0, 260.0), Vec2::new(60.0, 60.0)),
    (Vec2::new(480.0, -260.0), Vec2::new(60.0, 60.0)),
];

/// What a player moves.
#[derive(Component, Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Fighter {
    /// The [`Player::slot`] it belongs to.
    pub slot: usize,
    pub name: String,
}

#[derive(Component, Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
pub struct Health(pub u8);

#[derive(Component, Serialize, Deserialize, Clone, Copy, PartialEq, Debug, Default)]
pub struct Points(pub u32);

/// Ticks until the next shot, and how many there were.
#[derive(Component, Serialize, Deserialize, Clone, Copy, PartialEq, Debug, Default)]
pub struct Gun {
    pub reload: u8,
    pub shots: u32,
}

/// Someone fired. A [`Cue`] by their fighter.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
pub struct Shot {
    /// The end of the gun.
    pub from: Vec2,
    /// Which way, with a length of 1.
    pub towards: Vec2,
}

/// Someone was hit. A [`Cue`] by their fighter, which only the copy in charge plays.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
pub struct Struck {
    pub at: Vec2,
    /// Whether that was their last bit of health.
    pub down: bool,
}

/// How the round stands. There is one on every copy.
#[derive(Component, Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
pub struct Round {
    pub winner: Option<String>,
    left: u16,
}

/// What a player presses in one tick.
#[derive(Serialize, Deserialize, Reflect, Clone, PartialEq, Debug, Default)]
pub struct Steer {
    pub go: Vec2,
    /// Which way to look, in radians.
    pub aim: f32,
    pub fire: bool,
}

impl MapEntities for Steer {
    fn map_entities<M: EntityMapper>(&mut self, _: &mut M) {}
}

/// Someone went down.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Down {
    pub who: String,
    pub by: String,
}

/// Written on the copy in charge when a round has been won.
#[derive(Message, Clone, Debug)]
pub struct RoundOver {
    /// Everyone's [`Player::slot`] and points, best first.
    pub standings: Vec<(usize, u32)>,
}

pub fn plugin(app: &mut App) {
    app.component::<Fighter>().replicate();
    app.component::<Health>().replicate();
    app.component::<Points>().replicate();
    app.component::<Round>().replicate();
    app.component::<Gun>().replicate().predict();
    app.add_cue::<Shot>().add_cue::<Struck>();
    app.add_player_input::<Steer>()
        .add_server_message::<Down>()
        .add_message::<RoundOver>()
        .insert_resource(Gravity(Vec2::ZERO))
        .add_observer(give_fighter)
        .add_observer(start_over)
        .add_observer(hurt)
        .add_systems(OnEnter(Screen::Playing), (build_walls, start_round.run_if(in_charge)))
        .add_systems(PreUpdate, give_body)
        .add_systems(FixedUpdate, (walk, shoot, finish_round.run_if(in_charge)).chain());
}

fn build_walls(mut commands: Commands) {
    let edge = 20.0;
    let (w, h) = (ARENA.x + edge, ARENA.y + edge);
    let edges = [
        (Vec2::new(0.0, h), Vec2::new(w + edge, edge)),
        (Vec2::new(0.0, -h), Vec2::new(w + edge, edge)),
        (Vec2::new(w, 0.0), Vec2::new(edge, h + edge)),
        (Vec2::new(-w, 0.0), Vec2::new(edge, h + edge)),
    ];
    for (middle, half) in WALLS.into_iter().chain(edges) {
        commands.spawn((
            Wall(half),
            RigidBody::Static,
            Collider::rectangle(half.x * 2.0, half.y * 2.0),
            Position(middle),
            Rotation::default(),
            DespawnOnExit(Screen::Playing),
        ));
    }
}

/// Half its size.
#[derive(Component)]
pub struct Wall(pub Vec2);

fn start_round(mut commands: Commands) {
    commands.spawn((Round::default(), Replicate::to_clients(NetworkTarget::All), DespawnOnExit(Screen::Playing)));
}

/// Somewhere near the edge, different for each player and each time.
fn starting_place(slot: usize, times: u32) -> Vec2 {
    let turn = |try_: u32| (slot as f32 * 0.381_966 + times as f32 * 0.27 + try_ as f32 * 0.05).fract();
    let place = |try_| Vec2::from_angle(turn(try_) * std::f32::consts::TAU) * (ARENA - RADIUS * 3.0);
    let free = |at: &Vec2| WALLS.iter().all(|(middle, half)| ((at - middle).abs() - half).max_element() > RADIUS);
    (0..20).map(place).find(free).unwrap_or_default()
}

fn give_fighter(enters: On<PlayerEnters>, mut commands: Commands) {
    let player = &enters.player;
    commands.spawn((
        Fighter { slot: player.slot, name: player.name.clone() },
        Position(starting_place(player.slot, 0)),
        Rotation::default(),
        LinearVelocity::default(),
        Health(HEALTH),
        Points::default(),
        Gun::default(),
        Projectiles::default(),
        player.owns(),
        DespawnOnExit(Screen::Playing),
    ));
}

/// Everyone can be bumped into and shot at, but this copy only moves what it simulates.
fn give_body(
    new: Query<Entity, (With<Fighter>, Without<Collider>)>,
    ours: Query<Entity, (With<Fighter>, Simulated, Without<RigidBody>)>,
    mut commands: Commands,
) {
    for fighter in &new {
        commands.entity(fighter).insert((Collider::circle(RADIUS), Shootable));
    }
    for fighter in &ours {
        commands.entity(fighter).insert((RigidBody::Dynamic, LockedAxes::ROTATION_LOCKED));
    }
}

fn walk(mut fighters: Query<(&ActionState<Steer>, &mut LinearVelocity, &mut Rotation), (With<Fighter>, Simulated)>) {
    for (input, mut velocity, mut rotation) in &mut fighters {
        velocity.0 = input.0.go.clamp_length_max(1.0) * SPEED;
        if input.0.aim.is_finite() {
            rotation.set_if_neq(Rotation::radians(input.0.aim));
        }
    }
}

fn shoot(
    mut fighters: Query<
        (Entity, &ActionState<Steer>, &Position, &mut Gun, &mut Projectiles),
        (With<Fighter>, Simulated),
    >,
    rounds: Query<&Round>,
    mut commands: Commands,
) {
    let over = rounds.iter().any(|r| r.winner.is_some());
    for (shooter, input, from, mut gun, mut projectiles) in &mut fighters {
        if gun.reload > 0 {
            gun.reload -= 1;
            continue;
        }
        if !input.0.fire || over || !input.0.aim.is_finite() {
            continue;
        }
        gun.reload = RELOAD;
        gun.shots += 1;
        let towards = Vec2::from_angle(input.0.aim);
        // Seen from above, nothing falls. Elsewhere, `with_gravity` lets it.
        projectiles.launch(Projectile::new(from.0, towards * SHOT_SPEED));
        // Their own copy and the one in charge both say so, and everyone sees it once.
        commands.play_cue(shooter, Shot { from: from.0 + towards * RADIUS * 1.6, towards });
    }
}

/// A shot arrived. Only the copy in charge hears of it, so it alone says who was hurt.
fn hurt(
    hit: On<ProjectileHit>,
    mut everyone: Query<(&Fighter, &mut Health, &mut Points, &Gun)>,
    rounds: Query<&Round>,
    mut commands: Commands,
) {
    // Some are still in the air when the round is over.
    if rounds.iter().any(|r| r.winner.is_some()) {
        return;
    }
    let Ok((victim, mut health, ..)) = everyone.get_mut(hit.target) else { return };
    health.0 = health.0.saturating_sub(1);
    commands.play_cue(hit.target, Struck { at: hit.at, down: health.0 == 0 });
    if health.0 > 0 {
        return;
    }
    health.0 = HEALTH;
    let (who, slot) = (victim.name.clone(), victim.slot);
    let Ok((fighter, _, mut points, gun)) = everyone.get_mut(hit.shooter) else { return };
    points.0 += 1;
    commands.entity(hit.target).insert(Position(starting_place(slot, gun.shots)));
    commands.send_to(To::All, Down { who, by: fighter.name.clone() });
}

/// Someone has enough points: let that sink in, then go on.
/// The round as the service wants to know it: teams by their place, and how
/// many points each player made. Players who left have none.
fn ranked_result(standings: &[(usize, u32)], ranked: Option<&RankedMatch>, players: &Query<&Player>) -> RankedResult {
    let Some(ranked) = ranked else { return default() };
    let points = |account: u64| {
        let slot = players.iter().find(|p| p.account == Some(account))?.slot;
        standings.iter().find(|(s, _)| *s == slot).map(|(_, points)| *points)
    };
    let points: Vec<u32> = ranked.players.iter().map(|p| points(p.account).unwrap_or_default()).collect();
    // Everyone is their own team. Those with as many points share a place.
    let mut places = vec![1; ranked.teams()];
    for (player, own) in ranked.players.iter().zip(&points) {
        places[player.team] = 1 + points.iter().filter(|p| *p > own).count() as u32;
    }
    let result = RankedResult::new(places);
    ranked.players.iter().zip(points).fold(result, |r, (p, n)| r.count(p.account, "takedowns", n.into()))
}

/// Nobody keeps points from before everyone was there.
fn start_over(_: On<RankedStarts>, mut rounds: Query<&mut Round>, mut points: Query<&mut Points>) {
    for mut round in &mut rounds {
        *round = Round::default();
    }
    for mut points in &mut points {
        points.0 = 0;
    }
}

fn finish_round(
    mut rounds: Query<&mut Round>,
    mut fighters: Query<(&Fighter, &mut Points)>,
    session: Res<Session>,
    ranked: Option<Res<RankedMatch>>,
    players: Query<&Player>,
    mut over: MessageWriter<RoundOver>,
    mut commands: Commands,
) {
    let Ok(mut round) = rounds.single_mut() else { return };
    if round.winner.is_none() {
        if let Some((winner, _)) = fighters.iter().find(|(_, points)| points.0 >= POINTS_TO_WIN) {
            *round = Round { winner: Some(winner.name.clone()), left: CELEBRATE };
            let mut standings: Vec<_> = fighters.iter().map(|(f, p)| (f.slot, p.0)).collect();
            standings.sort_by_key(|&(slot, points)| (std::cmp::Reverse(points), slot));
            commands.end_ranked(ranked_result(&standings, ranked.as_deref(), &players));
            over.write(RoundOver { standings });
        }
        return;
    }
    round.left = round.left.saturating_sub(1);
    if round.left > 0 {
        return;
    }
    *round = Round::default();
    for (_, mut points) in &mut fighters {
        points.0 = 0;
    }
    // Friends go back to the lobby; alone or on a server the next round starts.
    if *session == Session::Hosting {
        commands.end_match();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nobody_starts_inside_a_wall() {
        for slot in 0..64 {
            for times in 0..20 {
                assert_ne!(starting_place(slot, times), Vec2::ZERO, "no place for {slot}");
            }
        }
    }
}
