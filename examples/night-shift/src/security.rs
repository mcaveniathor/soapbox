//! The host moves guards and scans for the crew. Guests need only the visible
//! positions, directions, suspicion meters and persistent alarm state.

use super::*;
use bevy::shape::Aabb2d;
use std::f32::consts::{FRAC_PI_2, TAU};

/// A mobile guard or a wall-mounted camera.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Sensor {
    /// Walks a beat and investigates sounds and lost sightings.
    Guard,
    /// Sweeps back and forth without responding to sound.
    Camera,
}

impl Sensor {
    /// The field of view used by both the rules and map.
    pub fn cone(self) -> VisionCone {
        match self {
            Self::Guard => VisionCone { range: 66., half_angle: 0.75 },
            Self::Camera => VisionCone { range: 80., half_angle: 0.52 },
        }
    }
}

/// What the crew can see of one security device or guard.
#[derive(Component, Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Watch {
    /// Kind of observer.
    pub sensor: Sensor,
    /// Origin of its line of sight.
    pub at: Vec2,
    /// Unit vector along the middle of the beam.
    pub facing: Vec2,
    /// Progress toward the next detection, from zero to one.
    pub suspicion: f32,
    /// Room being investigated, if the guard has left its beat.
    pub investigating: Option<IVec2>,
}

/// A brief visual signal. The job itself records whether the alarm has gone off.
#[derive(Clone, Copy, Serialize, Deserialize, Debug)]
pub enum Signal {
    /// A sound was made here.
    Sound(Vec2),
    /// Where security spotted the crew or a runner fired the first shot.
    Alarm(Vec2),
    /// A shot resolved by the host.
    Shot {
        /// Muzzle position.
        from: Vec2,
        /// Impact position.
        to: Vec2,
        /// True for guard fire.
        hostile: bool,
    },
    /// A teammate is back on their feet.
    Revived(Vec2),
    /// A standing runner received help from the crew.
    Support(Role, Vec2),
}

#[derive(Component)]
pub(super) struct Steps {
    last: Vec2,
    distance: f32,
    pub(super) cooldown: u32,
}

impl Steps {
    pub(super) fn new(at: Vec2) -> Self {
        Self { last: at, distance: 0., cooldown: 0 }
    }
}

#[derive(Message)]
pub(super) struct Disturbance {
    slot: usize,
    sound: Noise<Vec2>,
}

impl Disturbance {
    pub(super) fn new(runner: &Runner, range: f32) -> Self {
        Self { slot: runner.slot, sound: Noise { origin: runner.at, range } }
    }
}

#[derive(Component)]
pub(super) struct Mind {
    threat: Threat<usize>,
    awareness: Awareness,
    duty: Duty,
}

impl Mind {
    pub(super) fn knock_out(&mut self, watch: &mut Watch) {
        self.threat = default();
        self.awareness = Awareness::new(96);
        watch.suspicion = 0.;
        watch.investigating = None;
        if let Duty::Walk { patrol, next } = &mut self.duty {
            patrol.resume();
            *next = room_at(watch.at);
        }
    }
}

enum Duty {
    Sweep { phase: f32 },
    Walk { patrol: Patrol<IVec2>, next: IVec2 },
}

/// Solid wall sections for one snapshot of the doors.
pub struct Walls(Vec<Aabb2d>);

impl Walls {
    /// Distance to the first obstruction on a ray, capped at `range`.
    pub fn distance(&self, from: Vec2, direction: Dir2, range: f32) -> f32 {
        self.0.sight_distance(from, direction, range)
    }

    /// Whether two positions have a clear line of sight.
    pub fn clear(&self, from: Vec2, to: Vec2) -> bool {
        self.0.clear_between(from, to)
    }
}

impl Floor {
    // The loading bay is a safe zone. Its shutters screen the crew, and guards
    // cannot walk through it to reach another wing.
    fn security_access(&self, door: [IVec2; 2], stage: Stage) -> bool {
        !door.contains(&BAY) && self.unlocked(door, stage)
    }

    fn security_exits(&self, room: IVec2, stage: Stage) -> impl Iterator<Item = IVec2> + '_ {
        self.map.neighbors(room).filter(move |&next| self.security_access([room, next], stage))
    }

    /// Split open walls into two jambs. A locked door blocks the whole edge.
    pub fn walls(&self, stage: Stage) -> Walls {
        Walls(GRID.wall_sections(&self.map, |door| self.security_access(door, stage)))
    }

    fn security_routes(&self, room: IVec2, stage: Stage) -> Routes<IVec2> {
        routes_from(room, |r| self.security_exits(r, stage))
    }

    // Sound can turn corners. Follow the shortest room route through doorway
    // centers, losing a little more at every threshold.
    fn sound_path(routes: &Routes<IVec2>, ear: Vec2, source: Vec2) -> Option<f32> {
        let rooms = routes.path_to(room_at(source))?;
        let mut at = ear;
        let mut length = 0.;
        for pair in rooms.windows(2) {
            let door = center(pair[0]).midpoint(center(pair[1]));
            length += at.distance(door) + 6.;
            at = door;
        }
        Some(length + at.distance(source))
    }
}

pub(super) fn spawn(floor: &Floor, commands: &mut Commands) {
    // Keep the security draw order independent of room and loot generation.
    let mut rng = Rng::new(floor.seed ^ 0x5ec0_2179);
    let mut starts: Vec<_> = floor
        .map
        .rooms()
        .iter()
        .copied()
        .filter(|&r| r != floor.office && floor.security_exits(r, Stage::Search).next().is_some())
        .collect();
    rng.shuffle(&mut starts);
    let mut add = |sensor, at, facing, duty| {
        let mut observer = commands.spawn_playing((
            Watch { sensor, at, facing, suspicion: 0., investigating: None },
            Mind { threat: default(), awareness: Awareness::new(96), duty },
            Replicate::to_clients(NetworkTarget::All),
        ));
        if sensor == Sensor::Guard {
            observer.insert(Guard::new(room_at(at)));
        }
    };
    for &start in starts.iter().take(2) {
        let routes = floor.security_routes(start, Stage::Search);
        let (end, _) = routes.reachable().rev().find(|&(_, steps)| steps <= 3).unwrap();
        let stops = routes.path_to(end).unwrap();
        let facing = (stops[1] - start).as_vec2();
        let patrol = Patrol::new(stops, PatrolMode::PingPong, 36).unwrap();
        add(Sensor::Guard, center(start), facing, Duty::Walk { patrol, next: start });
    }
    let approach = floor.map.neighbors(floor.vault).find(|&r| r != floor.office).unwrap_or_else(|| starts[0]);
    for (room, phase) in [(floor.office, 0.), (approach, std::f32::consts::PI)] {
        add(Sensor::Camera, center(room) + Vec2::new(0., 23.), Vec2::NEG_Y, Duty::Sweep { phase });
    }
}

pub(super) fn footsteps(mut runners: Query<(&Runner, &mut Steps)>, mut sounds: MessageWriter<Disturbance>) {
    for (runner, mut steps) in &mut runners {
        steps.cooldown = steps.cooldown.saturating_sub(1);
        let traveled = steps.last.distance(runner.at);
        steps.last = runner.at;
        // At 64 ticks per second a full stride moves one unit per tick.
        if traveled > 0.51 && room_at(runner.at) != BAY {
            steps.distance += traveled;
            if steps.distance >= 22. {
                steps.distance -= 22.;
                sounds.write(Disturbance::new(runner, 38.));
            }
        }
    }
}

fn move_guard(
    watch: &mut Watch,
    patrol: &mut Patrol<IVec2>,
    next: &mut IVec2,
    floor: &Floor,
    job: &Job,
    sounds: &[&Disturbance],
) {
    let here = room_at(watch.at);
    let routes = std::cell::LazyCell::new(|| floor.security_routes(here, job.stage));
    if let Some(noise) = loudest_noise(sounds.iter().map(|d| d.sound), |at| Floor::sound_path(&routes, watch.at, at)) {
        // Remember the latest sound but finish this leg. Alternating noises
        // on opposite sides would otherwise keep the guard turning back.
        patrol.investigate(room_at(noise.origin), 128);
    }
    if watch.at == center(*next) {
        if let Some(goal) = patrol.tick(here) {
            let Some(step) = routes.next_step_to(goal) else {
                patrol.resume();
                return;
            };
            *next = step;
        } else {
            // Look around while searching the room.
            if patrol.investigation().is_some() {
                watch.facing = Vec2::from_angle(TAU / 128.).rotate(watch.facing).normalize();
            }
            return;
        }
    }
    let target = center(*next);
    watch.facing = (target - watch.at).normalize();
    let speed = if job.alarmed || patrol.investigation().is_some() { 32. } else { 20. };
    watch.at = watch.at.move_towards(target, speed / 64.);
}

pub(super) fn scan(
    mut commands: Commands,
    mut level: Single<(&Floor, &mut Job)>,
    mut observers: Query<(Entity, &mut Watch, &mut Mind, Option<&mut Guard>)>,
    crew: Query<(&Runner, &Gear)>,
    mut strikes: MessageWriter<combat::Strike>,
    mut sounds: MessageReader<Disturbance>,
) {
    let (floor, job) = &mut *level;
    let mut noises: Vec<_> = sounds.read().collect();
    if job.finished() {
        return;
    }
    noises.sort_by_key(|noise| noise.slot);
    for noise in &noises {
        commands.play_cue(None, Signal::Sound(noise.sound.origin));
    }
    let walls = floor.walls(job.stage);
    let mut report = None;
    let mut free_guards = Vec::new();
    for (id, mut published, mut mind, guard) in &mut observers {
        if guard.as_ref().is_some_and(|g| g.health.is_dead()) {
            continue;
        }
        // A waiting guard's internal timer changes without a network update.
        let mut watch = published.clone();
        let counter = match watch.sensor {
            Sensor::Guard => Role::Scout,
            Sensor::Camera => Role::Tech,
        };
        let visible = crew
            .iter()
            .filter_map(|(r, kit)| (!kit.health.is_dead() && kit.protection(counter) == 0).then_some(r))
            .filter(|runner| {
                room_at(runner.at) != BAY
                    && watch.sensor.cone().sees(watch.at, watch.facing, runner.at, |a, b| walls.clear(a, b))
            })
            .collect::<Vec<_>>();
        mind.threat.decay(1);
        for r in &visible {
            mind.threat.add(r.slot, 2);
        }
        let seen = mind.threat.select(visible, |r| r.slot);
        if mind.awareness.tick(seen.is_some()) {
            if !job.alarmed {
                job.alarmed = true;
                commands.play_cue(id, Signal::Alarm(watch.at));
            }
            if watch.sensor == Sensor::Camera
                && let Some(runner) = seen
                && report.is_none_or(|(slot, _)| runner.slot < slot)
            {
                report = Some((runner.slot, room_at(runner.at)));
            }
        }
        if let Some(guard) = guard {
            let target = seen.filter(|_| job.alarmed).map(|r| r.slot);
            if let Some(slot) = AimLock::tick_tracked(guard.map_unchanged(|g| &mut g.aim), target) {
                strikes.write(combat::Strike { shooter: id, from: watch.at, slot });
            }
        }
        watch.suspicion = mind.awareness.fraction();
        match &mut mind.duty {
            Duty::Sweep { phase } => {
                // Even at peak speed the beam crosses its own width in
                // over 96 ticks, long enough to catch a stationary runner.
                *phase = (*phase + TAU / 768.) % TAU;
                watch.facing = Vec2::from_angle(-FRAC_PI_2 + 1.15 * phase.sin());
            }
            Duty::Walk { patrol, next } => {
                if let Some(runner) = seen {
                    // Hold the sighting. Once it breaks we only know the last room.
                    patrol.investigate(room_at(runner.at), 128);
                    *next = room_at(watch.at);
                    if let Some(direction) = (runner.at - watch.at).try_normalize() {
                        watch.facing = direction;
                    }
                } else {
                    free_guards.push(id);
                    move_guard(&mut watch, patrol, next, floor, job, &noises);
                }
                watch.investigating = patrol.investigation();
            }
        }
        published.set_if_neq(watch);
    }
    // Dispatch after scanning so camera reports never depend on spawn order.
    // Direct sightings take priority and the bay can separate two wings.
    if let Some((_, room)) = report {
        for id in free_guards {
            let (_, mut watch, mut mind, _) = observers.get_mut(id).unwrap();
            if let Duty::Walk { patrol, .. } = &mut mind.duty
                && floor.security_routes(room_at(watch.at), job.stage).distance_to(room).is_some()
            {
                patrol.investigate(room, 128);
                watch.investigating = Some(room);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use soapbox::playtest::Playtest;

    #[test]
    fn every_seed_places_two_cameras_and_two_guards_on_walkable_beats() {
        let mut world = World::new();
        let mut observers = world.query::<(&Watch, &mut Mind)>();
        for seed in 0..2048 {
            world.clear_entities();
            let floor = Floor::generate(seed);
            spawn(&floor, &mut world.commands());
            world.flush();
            let mut guards = Vec::new();
            let mut cameras = Vec::new();
            for (watch, mut mind) in observers.iter_mut(&mut world) {
                let start = room_at(watch.at);
                assert_ne!(start, BAY, "seed {seed}");
                assert!(floor.walkable(watch.at, Stage::Search));
                match &mut mind.duty {
                    Duty::Sweep { .. } => {
                        assert_eq!(watch.sensor, Sensor::Camera);
                        cameras.push(start);
                    }
                    Duty::Walk { patrol, next } => {
                        assert_eq!(watch.sensor, Sensor::Guard);
                        assert_eq!(start, *next);
                        assert_ne!(start, floor.office);
                        guards.push(start);
                        // Walk the actual patrol out and back, including its pauses.
                        let mut here = start;
                        for _ in 0..6 {
                            let to = (0..=36).find_map(|_| patrol.tick(here)).expect("guard must leave its post");
                            assert!(floor.security_exits(here, Stage::Search).any(|r| r == to), "seed {seed}");
                            here = to;
                            if here == start {
                                break;
                            }
                        }
                        assert_eq!(here, start, "seed {seed}");
                    }
                }
            }
            assert_eq!((guards.len(), cameras.len()), (2, 2), "seed {seed}");
            assert_ne!(guards[0], guards[1]);
            assert_ne!(cameras[0], cameras[1]);
            assert!(cameras.contains(&floor.office));
        }
    }

    // Isolate one observer so a second sighting can't mask a broken response.
    fn post(sensor: Sensor, room: IVec2, facing: Vec2) -> Playtest {
        let mut play = Playtest::new(game(), rules);
        play.world_mut().insert_resource(Seed(17));
        play.start();
        let world = play.world_mut();
        let mut keep = None;
        let mut remove = Vec::new();
        for (id, watch) in world.query::<(Entity, &Watch)>().iter(world) {
            if keep.is_none() && watch.sensor == sensor && (sensor == Sensor::Guard || room_at(watch.at) == room) {
                keep = Some(id);
            } else {
                remove.push(id);
            }
        }
        for id in remove {
            world.despawn(id);
        }
        let id = keep.unwrap();
        if sensor == Sensor::Guard {
            let mut guard = world.get_mut::<Watch>(id).unwrap();
            guard.at = center(room);
            guard.facing = facing;
            let patrol = Patrol::new([room], PatrolMode::Loop, 0).unwrap();
            world.get_mut::<Mind>(id).unwrap().duty = Duty::Walk { patrol, next: room };
        }
        play
    }

    fn place_silently(play: &mut Playtest, at: Vec2) {
        let world = play.world_mut();
        let (mut runner, mut steps) = world.query::<(&mut Runner, &mut Steps)>().single_mut(world).unwrap();
        runner.at = at;
        *steps = Steps::new(at);
    }

    #[test]
    fn a_camera_catches_a_stationary_runner_in_one_sweep_but_cannot_see_behind_it() {
        let office = IVec2::X;
        let mut play = post(Sensor::Camera, office, Vec2::NEG_Y);
        let camera = play.one::<Watch>().clone();
        let eye = camera.at;
        let behind = center(office + IVec2::Y);
        assert!(play.one::<Floor>().walls(Stage::Search).clear(eye, behind));
        assert!(eye.distance(behind) < Sensor::Camera.cone().range);
        place_silently(&mut play, behind);
        for tick in 1..=768 {
            play.ticks(1);
            let watch = play.one::<Watch>();
            assert_eq!(watch.suspicion, 0.);
            match tick {
                192 => assert!(watch.facing.x > 0.9),
                576 => assert!(watch.facing.x < -0.9),
                768 => assert!(watch.facing.distance(camera.facing) < 0.001),
                _ => {}
            }
        }
        place_silently(&mut play, center(office));
        play.ticks(768);
        assert!(play.one::<Job>().alarmed);
    }

    fn support_as(play: &mut Playtest, role: Role) {
        let world = play.world_mut();
        world.query::<&mut Loadout>().single_mut(world).unwrap().role = role;
        world.commands().send_to_server(Order::Support);
        world.flush();
    }

    #[test]
    fn scout_breaks_an_incoming_shot_until_the_exact_expiry_tick() {
        let mut play = post(Sensor::Guard, IVec2::ZERO, Vec2::X);
        place_silently(&mut play, Vec2::X * 10.);
        let world = play.world_mut();
        world.query::<&mut Job>().single_mut(world).unwrap().alarmed = true;
        play.ticks(AIM - 1);
        assert_eq!(play.one::<Guard>().aim.remaining(), 1);
        support_as(&mut play, Role::Scout);
        play.ticks(1);
        assert_eq!(play.one::<Guard>().aim.elapsed(), 0);
        assert_eq!(play.one::<Gear>().health.current(), 4);
        play.ticks(191);
        assert_eq!(play.one::<Gear>().protection(Role::Scout), 1);
        assert_eq!(play.one::<Watch>().suspicion, 0.);
        // A guard can turn during its search. Face the runner again.
        let world = play.world_mut();
        world.query::<&mut Watch>().single_mut(world).unwrap().facing = Vec2::X;
        play.ticks(1);
        assert_eq!(play.one::<Gear>().protection(Role::Scout), 0);
        assert_eq!(play.one::<Guard>().aim.elapsed(), 1);
    }

    #[test]
    fn each_stealth_role_only_fools_its_own_sensor() {
        for (sensor, room, role, spotted) in [
            (Sensor::Guard, IVec2::ZERO, Role::Tech, true),
            (Sensor::Guard, IVec2::ZERO, Role::Scout, false),
            (Sensor::Camera, IVec2::X, Role::Tech, false),
            (Sensor::Camera, IVec2::X, Role::Scout, true),
        ] {
            let mut play = post(sensor, room, Vec2::X);
            place_silently(&mut play, center(room) + Vec2::X * 4.);
            support_as(&mut play, role);
            play.ticks(1);
            assert_eq!(play.one::<Watch>().suspicion > 0., spotted, "{sensor:?} {role:?}");
        }
    }

    #[test]
    fn cameras_still_dispatch_guards_after_the_alarm() {
        let office = IVec2::X;
        let mut play = post(Sensor::Camera, office, Vec2::NEG_Y);
        place_silently(&mut play, center(office));
        let world = play.world_mut();
        world.query::<&mut Job>().single_mut(world).unwrap().alarmed = true;
        let room = IVec2::NEG_X;
        let patrol = Patrol::new([room], PatrolMode::Loop, 0).unwrap();
        let guard = world
            .spawn((
                Watch {
                    at: center(room),
                    facing: Vec2::NEG_X,
                    sensor: Sensor::Guard,
                    suspicion: 0.,
                    investigating: None,
                },
                Mind { threat: default(), awareness: Awareness::new(96), duty: Duty::Walk { patrol, next: room } },
                Guard::new(room),
            ))
            .id();
        play.ticks(95);
        assert_eq!(play.world().get::<Watch>(guard).unwrap().investigating, None);
        play.until("camera reports the office", 12., |world| {
            world.get::<Watch>(guard).unwrap().investigating == Some(office)
        });
        play.ticks(1);
        assert!(play.world().get::<Watch>(guard).unwrap().at.x > center(room).x);
    }

    #[test]
    fn idle_ticks_leave_the_replicated_watch_and_aim_unchanged_until_the_guard_sees_someone() {
        let mut play = post(Sensor::Guard, IVec2::ZERO, Vec2::X);
        let changed = |play: &mut Playtest| {
            let world = play.world_mut();
            let (watch, guard) = world.query::<(Ref<Watch>, Ref<Guard>)>().single(world).unwrap();
            (watch.last_changed(), guard.last_changed())
        };
        let world = play.world_mut();
        world.query::<&mut Job>().single_mut(world).unwrap().alarmed = true;
        let initial = changed(&mut play);
        play.ticks(10);
        assert_eq!(changed(&mut play), initial);
        place_silently(&mut play, Vec2::X * 10.);
        play.ticks(1);
        let active = changed(&mut play);
        assert_ne!(active.0, initial.0);
        assert_ne!(active.1, initial.1);
    }

    #[test]
    fn a_guard_searches_the_last_seen_room_for_two_seconds_then_returns() {
        let mut play = post(Sensor::Guard, IVec2::NEG_X, Vec2::X);
        let offset = Vec2::new(54., 5.);
        place_silently(&mut play, center(IVec2::NEG_X) + offset);
        play.ticks(1);
        assert_eq!(play.one::<Watch>().suspicion, 1. / 96.);
        assert_eq!(play.one::<Watch>().facing, offset.normalize());
        assert_eq!(play.one::<Watch>().investigating, Some(IVec2::ZERO));
        place_silently(&mut play, center(BAY));
        play.ticks(168);
        assert_eq!(play.one::<Watch>().at, Vec2::ZERO);
        play.ticks(32);
        assert!(play.one::<Watch>().facing.distance(Vec2::Y) < 0.001);
        play.ticks(96);
        assert_eq!(play.one::<Watch>().investigating, Some(IVec2::ZERO));
        assert_eq!(play.one::<Watch>().at, Vec2::ZERO);
        play.ticks(1);
        assert_eq!(play.one::<Watch>().investigating, None);
        assert_eq!(play.one::<Watch>().at.x, -20. / 64.);
        play.ticks(268);
        assert_eq!(play.one::<Watch>().at, center(IVec2::NEG_X));
    }

    #[test]
    fn an_alarm_speeds_up_a_patrol_even_without_an_investigation() {
        let floor = Floor::generate(17);
        let mut patrol = Patrol::new([IVec2::ZERO, IVec2::X], PatrolMode::PingPong, 0).unwrap();
        let mut next = IVec2::ZERO;
        let mut watch =
            Watch { at: Vec2::ZERO, facing: Vec2::X, sensor: Sensor::Guard, suspicion: 0., investigating: None };
        let mut job = Job::default();
        move_guard(&mut watch, &mut patrol, &mut next, &floor, &job, &[]);
        assert_eq!(watch.at.x, 20. / 64.);
        job.alarmed = true;
        move_guard(&mut watch, &mut patrol, &mut next, &floor, &job, &[]);
        assert_eq!(watch.at.x, (20. + 32.) / 64.);
    }

    #[test]
    fn a_guard_facing_away_hears_the_vault_open_and_a_bag_drop_through_the_door() {
        let approach = IVec2::ONE;
        let mut play = post(Sensor::Guard, approach, Vec2::NEG_X);
        let vault = play.one::<Floor>().vault;
        assert_eq!(vault, approach + IVec2::X);
        let use_item = |play: &mut Playtest, order| {
            play.world_mut().commands().send_to_server(order);
            play.world_mut().flush();
            play.ticks(2);
        };
        place_silently(&mut play, center(IVec2::X));
        use_item(&mut play, Order::Use);
        place_silently(&mut play, center(approach) + Vec2::X * 34.);
        use_item(&mut play, Order::Use);
        assert_eq!(play.one::<Job>().stage, Stage::Open);
        assert_eq!(play.one::<Watch>().investigating, Some(approach));
        place_silently(&mut play, center(BAY));
        play.ticks(130);
        assert_eq!(play.one::<Watch>().investigating, None);
        // The west bag is out of sight and just within hearing through the open door.
        place_silently(&mut play, center(vault) - Vec2::X * 10.);
        use_item(&mut play, Order::Use);
        assert_eq!(play.one::<Watch>().investigating, None);
        use_item(&mut play, Order::Drop);
        assert_eq!(play.one::<Watch>().investigating, Some(vault));
        assert_eq!(play.one::<Watch>().suspicion, 0.);
    }

    #[test]
    fn sight_and_sound_respect_the_bay_the_vault_and_the_jambs() {
        for seed in 0..32 {
            let floor = Floor::generate(seed);
            for stage in [Stage::Card, Stage::Open] {
                let walls = floor.walls(stage);
                for &[a, b] in floor.map.doors() {
                    let pass = ![a, b].contains(&BAY) && (stage == Stage::Open || ![a, b].contains(&floor.vault));
                    let (from, to) = (center(a), center(b));
                    let across = (a - b).as_vec2().perp();
                    assert_eq!(walls.clear(from, to), pass);
                    assert_eq!(walls.clear(to, from), pass);
                    for offset in [-14., 14.] {
                        assert!(!walls.clear(from + across * offset, to + across * offset));
                    }
                    let routes = floor.security_routes(a, stage);
                    assert_eq!(Floor::sound_path(&routes, from, to), pass.then_some(from.distance(to) + 6.));
                }
            }
        }
    }

    #[test]
    fn a_guard_hears_a_whistle_around_a_corner_without_seeing_through_it() {
        let floor = Floor::generate(17);
        let origin = IVec2::new(1, 0);
        let listener = IVec2::new(0, 1);
        let routes = floor.security_routes(listener, Stage::Search);
        let (ear, at) = (center(listener), center(origin));
        assert!(!floor.walls(Stage::Search).clear(ear, at));
        let length = Floor::sound_path(&routes, ear, at).unwrap();
        assert!(length > ear.distance(at) && length < 145.);
        assert_eq!(Floor::sound_path(&routes, ear, ear + Vec2::Y), Some(1.));
    }

    #[test]
    fn alternating_whistles_cannot_keep_a_guard_between_rooms() {
        let floor = Floor::generate(17);
        let mut next = IVec2::ZERO;
        let mut patrol = Patrol::new([next], PatrolMode::Loop, 0).unwrap();
        let mut watch =
            Watch { at: Vec2::ZERO, facing: Vec2::Y, sensor: Sensor::Guard, suspicion: 0., investigating: None };
        let whistle = |slot, room| Disturbance::new(&Runner { slot, at: center(room), ..default() }, 145.);
        let lures = [whistle(0, IVec2::X), whistle(1, IVec2::NEG_X)];
        // Each player whistles once per second, half a second apart.
        for tick in 0..168 {
            let sound = (tick % 32 == 0).then_some(&lures[tick / 32 % 2]);
            move_guard(&mut watch, &mut patrol, &mut next, &floor, &Job::default(), sound.as_slice());
            if tick == 32 {
                assert_eq!(patrol.investigation(), Some(IVec2::NEG_X));
            }
        }
        assert_eq!(watch.at, center(IVec2::X));
    }

    #[test]
    fn repeated_sounds_ahead_do_not_send_a_moving_guard_backwards() {
        let floor = Floor::generate(17);
        let start = IVec2::NEG_X;
        let end = IVec2::ZERO;
        let mut next = start;
        let mut patrol = Patrol::new([start], PatrolMode::Loop, 0).unwrap();
        let mut watch =
            Watch { at: center(start), facing: Vec2::NEG_X, sensor: Sensor::Guard, suspicion: 0., investigating: None };
        let lure = Disturbance::new(&Runner { at: center(end), slot: 1, ..default() }, 145.);
        let job = Job::default();
        for tick in 1..=168 {
            let sounds = if tick == 1 || tick == 65 { vec![&lure] } else { vec![] };
            move_guard(&mut watch, &mut patrol, &mut next, &floor, &job, &sounds);
            assert_eq!(watch.at, center(start) + Vec2::X * (tick as f32 / 2.));
        }
        for _ in 0..128 {
            move_guard(&mut watch, &mut patrol, &mut next, &floor, &job, &[]);
            assert_eq!(watch.at, center(end));
        }
        move_guard(&mut watch, &mut patrol, &mut next, &floor, &job, &[]);
        assert_eq!(patrol.investigation(), None);
        assert_eq!(watch.facing, Vec2::NEG_X);
        assert!(watch.at.x < 0.);
    }
}
