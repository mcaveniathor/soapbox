//! The parts of a building or a ship, and the openings between them: which can
//! be seen from where, which lamps matter there, and how a sound gets from one
//! to another.
//!
//! Put [`Areas`] on the entity that everything in the building is a child of.
//! Each [`Lamp`](crate::scene::Lamp) below it is then only lit while its light
//! can get to something that can be seen, so that the shadows that the player's
//! settings pay for are never spent behind a wall.
//!
//! ```no_run
//! # use soapbox::prelude::*;
//! # fn spawn(mut commands: Commands) {
//! let hall = Area(vec![Aabb3d::new(Vec3::ZERO, Vec3::new(4.0, 2.0, 4.0))]);
//! let cellar = Area(vec![Aabb3d::new(Vec3::new(0.0, -4.2, 0.0), Vec3::new(4.0, 2.0, 4.0))]);
//! let hatch = Opening {
//!     at: Aabb3d::new(Vec3::new(0.0, -2.1, 0.0), Vec3::new(0.5, 0.1, 0.5)),
//!     between: [Some(0), Some(1)],
//!     open: 1.0,
//!     glass: false,
//! };
//! commands.spawn((
//!     Areas { areas: vec![hall, cellar], openings: vec![hatch] },
//!     Transform::default(),
//!     Visibility::default(),
//! ));
//! # }
//! ```

use bevy::prelude::*;
use bevy::shape::Aabb3d;

/// What is left of a sound behind a shut door, and how much that muffles it.
const SHUT: (f32, f32) = (0.15, 0.75);
/// The same right through the walls.
const WALL: (f32, f32) = (0.04, 0.95);

/// Eyes this close to an opening see everything behind it, in metres.
const IN_IT: f32 = 0.35;

/// A part of the building: the boxes that its air fills.
#[derive(Clone, Debug, Default)]
pub struct Area(pub Vec<Aabb3d>);

impl Area {
    /// In cubic metres.
    pub fn volume(&self) -> f32 {
        self.0.iter().map(|b| Vec3::from(b.max - b.min).element_product()).sum()
    }

    /// Whether a place is in it.
    pub fn contains(&self, at: Vec3) -> bool {
        self.0.iter().any(|b| at.cmpge(b.min.into()).all() && at.cmple(b.max.into()).all())
    }
}

/// A door, a window, or a hole between two areas.
#[derive(Clone, Copy, Debug)]
pub struct Opening {
    /// It counts as a rectangle across the direction in which this is thinnest.
    pub at: Aabb3d,
    /// The numbers of the areas on both sides. `None` is outside.
    pub between: [Option<usize>; 2],
    /// From 0 to 1. With 0, nothing is seen through it, and sounds are muffled.
    /// Change it as a door moves.
    pub open: f32,
    /// A window: light gets through, and sound only as through a shut door.
    pub glass: bool,
}

/// The areas of what it is on, seen from there.
#[derive(Component, Clone, Debug, Default)]
pub struct Areas {
    /// Each is known by its place in this list.
    pub areas: Vec<Area>,
    /// What joins them.
    pub openings: Vec<Opening>,
}

/// How a sound gets to someone's ears. See [`Areas::heard_from`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Heard {
    /// Where it seems to come from, such as the door that it comes through.
    pub towards: Vec3,
    /// How long its way is.
    pub distance: f32,
    /// What is left of it besides that, from 0 to 1.
    pub gain: f32,
    /// How dull it gets on the way, from 0 to 1.
    pub muffled: f32,
}

impl Heard {
    fn loudness(&self) -> f32 {
        self.gain / self.distance.max(1.0)
    }
}

/// Two things that muffle, one after the other.
pub(crate) fn both(a: f32, b: f32) -> f32 {
    1.0 - (1.0 - a.clamp(0.0, 1.0)) * (1.0 - b.clamp(0.0, 1.0))
}

impl Areas {
    /// The area that a place is in, if it isn't outside.
    pub fn at(&self, place: Vec3) -> Option<usize> {
        self.areas.iter().position(|area| area.contains(place))
    }

    /// For each area, whether any of it can be seen by eyes in this place,
    /// whichever way they look. Never says no by mistake, but walls within an
    /// area don't count.
    pub fn seen_from(&self, eyes: Vec3) -> Vec<bool> {
        let mut seen = vec![false; self.areas.len()];
        self.mark_seen(eyes, &mut seen);
        seen
    }

    fn mark_seen(&self, eyes: Vec3, seen: &mut [bool]) {
        let start = self.nearest(eyes);
        if let Some(area) = start {
            seen[area] = true;
        }
        self.look(eyes, start, None, &mut vec![start], seen, &mut Vec::new());
    }

    /// For each area, whether light in it can get to one that is seen: those
    /// themselves, and what is open to them.
    pub fn lights_up(&self, seen: &[bool]) -> Vec<bool> {
        let is_seen = |area: usize| seen.get(area).copied().unwrap_or(false);
        let mut lit: Vec<bool> = (0..self.areas.len()).map(is_seen).collect();
        for opening in self.openings.iter().filter(|o| o.open > 0.0) {
            if let [Some(a), Some(b)] = opening.between {
                for (from, to) in [(a, b), (b, a)] {
                    if is_seen(to) && from < lit.len() {
                        lit[from] = true;
                    }
                }
            }
        }
        lit
    }

    /// How something at `source` sounds to ears in another place. It takes the
    /// loudest way through the openings, or through the walls if that is louder.
    pub fn heard_from(&self, ears: Vec3, source: Vec3) -> Heard {
        let straight = |(gain, muffled)| Heard {
            towards: (source - ears).normalize_or_zero(),
            distance: ears.distance(source),
            gain,
            muffled,
        };
        let (from, to) = (self.nearest(ears), self.nearest(source));
        if from == to {
            return straight((1.0, 0.0));
        }
        let mut best = straight(WALL);
        self.listen(ears, source, from, to, &mut vec![from], SoundPath::new(ears), &mut best);
        best
    }

    #[allow(clippy::too_many_arguments)]
    fn listen(
        &self,
        ears: Vec3,
        source: Vec3,
        from: Option<usize>,
        to: Option<usize>,
        way: &mut Vec<Option<usize>>,
        path: SoundPath,
        best: &mut Heard,
    ) {
        for opening in &self.openings {
            let next = match opening.between {
                [a, b] if a == from => b,
                [a, b] if b == from => a,
                _ => continue,
            };
            if way.contains(&next) {
                continue;
            }
            let branch = path.through(ears, source, opening);
            // The straight last leg bounds how loud any continuation can be.
            let heard = branch.finish(ears, source);
            if heard.loudness() > best.loudness() {
                if next == to {
                    *best = heard;
                } else {
                    way.push(next);
                    self.listen(ears, source, next, to, way, branch, best);
                    way.pop();
                }
            }
        }
    }

    /// Whoever stands in a doorway is in no area, but not outside either.
    fn nearest(&self, eyes: Vec3) -> Option<usize> {
        self.at(eyes).or_else(|| {
            let near = |o: &&Opening| distance(o.at, eyes) < IN_IT;
            self.openings.iter().filter(near).find_map(|o| o.between[0].or(o.between[1]))
        })
    }

    /// Goes on through every opening of an area that is in view. `view` is the
    /// last opening's visible part, and `way` the areas on the way there.
    fn look(
        &self,
        eyes: Vec3,
        from: Option<usize>,
        view: Option<&[Vec3]>,
        way: &mut Vec<Option<usize>>,
        seen: &mut [bool],
        scratch: &mut Vec<Vec3>,
    ) {
        for opening in self.openings.iter().filter(|o| o.open > 0.0) {
            let to = match opening.between {
                [a, b] if a == from => b,
                [a, b] if b == from => a,
                _ => continue,
            };
            if way.contains(&to) {
                continue;
            }
            let clipped;
            let part = if distance(opening.at, eyes) < IN_IT {
                // It fills the view, so that it doesn't narrow it.
                view
            } else {
                clipped = clip(corners(opening.at), eyes, view.unwrap_or_default(), scratch);
                if clipped.len() < 3 {
                    continue;
                }
                Some(clipped.as_slice())
            };
            if let Some(area) = to
                && let Some(seen) = seen.get_mut(area)
            {
                *seen = true;
            }
            way.push(to);
            self.look(eyes, to, part, way, seen, scratch);
            way.pop();
        }
    }
}

/// Sound up to the last opening, shared by all routes that continue from it.
#[derive(Clone, Copy)]
struct SoundPath {
    at: Vec3,
    heard: Heard,
}

impl SoundPath {
    fn new(ears: Vec3) -> Self {
        Self { at: ears, heard: Heard { towards: Vec3::ZERO, distance: 0.0, gain: 1.0, muffled: 0.0 } }
    }

    fn through(self, ears: Vec3, source: Vec3, opening: &Opening) -> Self {
        let Self { at, mut heard } = self;
        // As straight on as the opening allows.
        let half = Vec3::from(opening.at.max - opening.at.min) / 2.0;
        let middle = Vec3::from(opening.at.max + opening.at.min) / 2.0;
        let thin = half.min_position();
        let part = (middle[thin] - at[thin]) / (source[thin] - at[thin]);
        // Someone in the doorway is through it already.
        let straight = at.lerp(source, part.clamp(0.0, 1.0));
        let next = if part < 0.0 { at } else { straight.clamp(opening.at.min.into(), opening.at.max.into()) };
        if heard.towards == Vec3::ZERO && next.distance(ears) > 0.001 {
            heard.towards = (next - ears).normalize_or_zero();
        }
        heard.distance += at.distance(next);
        // A door that is a little open lets most of it through.
        let open = if opening.glass { 0.0 } else { opening.open.clamp(0.0, 1.0).sqrt() };
        heard.gain *= SHUT.0.lerp(1.0, open);
        heard.muffled = both(heard.muffled, SHUT.1 * (1.0 - open));
        Self { at: next, heard }
    }

    fn finish(self, ears: Vec3, source: Vec3) -> Heard {
        let Self { at, mut heard } = self;
        if heard.towards == Vec3::ZERO {
            heard.towards = (source - ears).normalize_or_zero();
        }
        heard.distance += at.distance(source);
        heard
    }
}

fn distance(of: Aabb3d, at: Vec3) -> f32 {
    at.distance(at.clamp(of.min.into(), of.max.into()))
}

/// The rectangle through the middle of a thin box, in order around it.
fn corners(of: Aabb3d) -> Vec<Vec3> {
    let (middle, half) = (Vec3::from(of.min + of.max) / 2.0, Vec3::from(of.max - of.min) / 2.0);
    let thin = half.min_position();
    let mut a = Vec3::ZERO;
    let mut b = Vec3::ZERO;
    a[(thin + 1) % 3] = half[(thin + 1) % 3];
    b[(thin + 2) % 3] = half[(thin + 2) % 3];
    vec![middle - a - b, middle + a - b, middle + a + b, middle - a + b]
}

/// What is left of a shape when it is seen through another one.
fn clip(mut shape: Vec<Vec3>, eyes: Vec3, through: &[Vec3], scratch: &mut Vec<Vec3>) -> Vec<Vec3> {
    if through.is_empty() {
        return shape;
    }
    let middle = through.iter().sum::<Vec3>() / through.len() as f32;
    for (i, a) in through.iter().enumerate() {
        let b = through[(i + 1) % through.len()];
        let mut side = (*a - eyes).cross(b - eyes).normalize_or_zero();
        if side.dot(middle - eyes) < 0.0 {
            side = -side;
        }
        // A little generous, as this must never hide what can be seen.
        let inside = |at: Vec3| side.dot(at - eyes) + 0.01;
        if shape.iter().all(|&point| inside(point) >= 0.0) {
            continue;
        }
        scratch.clear();
        let mut from = shape[0];
        let mut here = inside(from);
        for &to in shape[1..].iter().chain(&shape[..1]) {
            let there = inside(to);
            if here >= 0.0 {
                scratch.push(from);
            }
            if (here < 0.0) != (there < 0.0) {
                scratch.push(from.lerp(to, here / (here - there)));
            }
            from = to;
            here = there;
        }
        std::mem::swap(&mut shape, scratch);
        if shape.is_empty() {
            break;
        }
    }
    shape
}

#[cfg(feature = "graphics")]
pub(crate) mod lamps {
    use super::*;
    use crate::scene::{Lamp, MainCamera};

    type Buildings = bevy::ecs::entity::EntityHashMap<(bevy::math::Affine3A, Vec<bool>)>;

    /// Hides the lamps whose light nobody can see.
    pub(crate) fn light_up(
        buildings: Query<(&Areas, &GlobalTransform)>,
        cameras: Query<&GlobalTransform, With<MainCamera>>,
        mut lamps: Query<(Entity, &GlobalTransform, &mut Visibility), With<Lamp>>,
        parents: Query<&ChildOf>,
        mut known: Local<Buildings>,
    ) {
        known.clear();
        for (lamp, at, mut visible) in &mut lamps {
            let Some((building, (areas, place))) =
                parents.iter_ancestors(lamp).find_map(|parent| Some((parent, buildings.get(parent).ok()?)))
            else {
                continue;
            };
            let (inside, lit) = known.entry(building).or_insert_with(|| {
                let inside = place.affine().inverse();
                let mut seen = vec![false; areas.areas.len()];
                for camera in &cameras {
                    areas.mark_seen(inside.transform_point3(camera.translation()), &mut seen);
                }
                (inside, areas.lights_up(&seen))
            });
            // One that hangs in no area shines everywhere.
            let shines = areas.at(inside.transform_point3(at.translation())).is_none_or(|area| lit[area]);
            visible.set_if_neq(if shines { Visibility::Inherited } else { Visibility::Hidden });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(low: [f32; 3], high: [f32; 3]) -> Aabb3d {
        Aabb3d { min: Vec3::from(low).into(), max: Vec3::from(high).into() }
    }

    /// Three rooms in a row along x, each 4 metres long, with doors 1 metre
    /// wide: the first in the middle, and the second at the side given. The
    /// last room has a window at its end.
    fn row(second: f32) -> Areas {
        let room = |i: usize| Area(vec![block([i as f32 * 4.1, 0.0, -2.0], [i as f32 * 4.1 + 4.0, 2.5, 2.0])]);
        let door = |x: f32, z: f32, between| Opening {
            at: block([x, 0.0, z - 0.5], [x + 0.1, 2.0, z + 0.5]),
            between,
            open: 1.0,
            glass: false,
        };
        Areas {
            areas: (0..3).map(room).collect(),
            openings: vec![
                door(4.0, 0.0, [Some(0), Some(1)]),
                door(8.1, second, [Some(2), Some(1)]),
                door(12.2, 0.0, [Some(2), None]),
            ],
        }
    }

    #[test]
    fn a_door_shows_the_next_room_until_it_is_shut() {
        let mut areas = row(0.0);
        let eyes = Vec3::new(1.0, 1.6, 0.0);
        assert_eq!(areas.at(eyes), Some(0));
        assert_eq!(areas.seen_from(eyes), [true, true, true], "straight through both");
        areas.openings[1].open = 0.0;
        assert_eq!(areas.seen_from(eyes), [true, true, false]);
        areas.openings[0].open = 0.0;
        assert_eq!(areas.seen_from(eyes), [true, false, false]);
    }

    #[test]
    fn a_second_door_counts_only_where_the_first_one_shows_it() {
        let areas = row(1.6);
        // From far back, the first door shows only the middle of the wall behind it.
        assert_eq!(areas.seen_from(Vec3::new(0.2, 1.6, 0.0)), [true, true, false]);
        // From the other side of the room, it shows the way to the second one.
        assert_eq!(areas.seen_from(Vec3::new(2.0, 1.6, -1.0)), [true, true, true]);
        // And someone in the doorway sees both.
        assert_eq!(areas.seen_from(Vec3::new(4.05, 1.6, 0.0)), [true, true, true]);
    }

    #[test]
    fn it_never_hides_what_a_straight_line_reaches() {
        let areas = row(1.0);
        let mut rng = crate::rng::Rng::new(5);
        let mut far = 0;
        for _ in 0..20_000 {
            let mut any = |areas: std::ops::Range<f32>| {
                Vec3::new(rng.range_f32(areas.start, areas.end), rng.range_f32(0.1, 2.4), rng.range_f32(-1.9, 1.9))
            };
            let (from, to) = (any(0.1..12.0), any(0.1..12.0));
            let (Some(a), Some(b)) = (areas.at(from), areas.at(to)) else { continue };
            // Every wall between them has to be crossed in its door.
            let free = areas.openings[..2].iter().all(|door| {
                let x = (door.at.min.x + door.at.max.x) / 2.0;
                let part = (x - from.x) / (to.x - from.x);
                !(0.0..=1.0).contains(&part) || distance(door.at, from.lerp(to, part)) == 0.0
            });
            if free {
                assert!(areas.seen_from(from)[b], "{from} sees {to}");
                far += usize::from(a.abs_diff(b) == 2);
            }
        }
        assert!(far > 20, "only {far} lines went through both doors");
    }

    #[test]
    fn from_outside_it_is_seen_through_the_window() {
        let mut areas = row(0.0);
        assert_eq!(areas.seen_from(Vec3::new(20.0, 1.6, 0.0)), [true, true, true]);
        areas.openings[1].open = 0.0;
        assert_eq!(areas.seen_from(Vec3::new(20.0, 1.6, 0.0)), [false, false, true]);
        areas.openings[2].open = 0.0;
        assert_eq!(areas.seen_from(Vec3::new(20.0, 1.6, 0.0)), [false; 3]);
    }

    #[test]
    fn light_comes_through_one_more_door_than_eyes_do() {
        let mut areas = row(1.6);
        let seen = areas.seen_from(Vec3::new(0.2, 1.6, 0.0));
        assert_eq!(areas.lights_up(&seen), [true, true, true]);
        areas.openings[1].open = 0.0;
        assert_eq!(areas.lights_up(&seen), [true, true, false]);
    }

    #[test]
    fn a_sound_comes_through_the_open_door_and_is_dull_behind_a_shut_one() {
        let mut areas = row(1.5);
        let (ears, near, far) = (Vec3::new(2.0, 1.6, -1.5), Vec3::new(2.0, 1.6, 1.5), Vec3::new(10.0, 1.6, -1.5));
        let same = areas.heard_from(ears, near);
        assert_eq!((same.distance, same.gain, same.muffled), (3.0, 1.0, 0.0));

        let open = areas.heard_from(ears, far);
        assert!(open.distance > 9.0, "a detour through both doors: {open:?}");
        assert!(open.towards.z > 0.2, "from the first door, not straight through the wall: {open:?}");
        assert_eq!((open.gain, open.muffled), (1.0, 0.0));

        areas.openings[1].open = 0.0;
        let shut = areas.heard_from(ears, far);
        assert!(shut.gain < 0.2 && shut.muffled > 0.7, "{shut:?}");
        areas.openings[0].open = 0.0;
        let both = areas.heard_from(ears, far);
        assert!(both.gain < shut.gain && both.gain > 0.0 && both.muffled > shut.muffled, "{both:?}");
    }

    #[test]
    fn a_door_that_opens_gets_louder_all_the_way_and_glass_stays_shut() {
        let mut areas = row(0.0);
        let mut last = 0.0;
        for step in 0..=20 {
            areas.openings[0].open = step as f32 / 20.0;
            let heard = areas.heard_from(Vec3::new(1.0, 1.6, 0.0), Vec3::new(6.0, 1.6, 0.0));
            assert!(heard.loudness() > last, "{step}: {heard:?}");
            last = heard.loudness();
        }
        areas.openings[0].glass = true;
        assert!(areas.heard_from(Vec3::new(1.0, 1.6, 0.0), Vec3::new(6.0, 1.6, 0.0)).loudness() < last / 4.0);
    }

    #[test]
    fn nothing_jumps_for_someone_who_walks_through_a_door() {
        let areas = row(0.0);
        let source = Vec3::new(7.0, 1.6, 1.0);
        let mut before: Option<Heard> = None;
        for step in 0..200 {
            let heard = areas.heard_from(Vec3::new(2.0 + step as f32 * 0.02, 1.6, -0.2), source);
            if let Some(before) = before {
                assert!((heard.distance - before.distance).abs() < 0.05, "{before:?} {heard:?}");
                assert!(heard.towards.distance(before.towards) < 0.1, "{before:?} {heard:?}");
            }
            before = Some(heard);
        }
    }

    #[test]
    fn a_blocked_branch_does_not_muffle_or_hide_an_open_route() {
        let mut areas = row(0.0);
        let ears = Vec3::new(1.0, 1.6, 0.0);
        let source = Vec3::new(10.0, 1.6, 0.0);
        let sound = areas.heard_from(ears, source);
        let seen = areas.seen_from(ears);
        let mut side = row(1.6).openings[1];
        side.glass = true;
        areas.openings.insert(1, side);
        assert_eq!(areas.heard_from(ears, source), sound);
        assert_eq!(areas.seen_from(ears), seen);
        areas.openings.swap(1, 2);
        assert_eq!(areas.heard_from(ears, source), sound);
        assert_eq!(areas.seen_from(ears), seen);
    }

    #[cfg(feature = "graphics")]
    #[test]
    fn lamps_follow_moving_buildings_and_all_cameras() {
        use crate::scene::{Lamp, MainCamera};

        let mut app = App::new();
        app.add_systems(Update, lamps::light_up);
        let mut areas = row(0.0);
        areas.openings.clear();
        let at = |x| GlobalTransform::from_translation(Vec3::new(x, 1.0, 0.0));
        let building = app.world_mut().spawn((areas, GlobalTransform::IDENTITY)).id();
        app.world_mut().spawn((MainCamera, at(6.0)));
        let lamps = [2.0, 6.0, 10.0]
            .map(|x| app.world_mut().spawn((Lamp, at(x), Visibility::Inherited, ChildOf(building))).id());
        let lights = |app: &App| lamps.map(|id| *app.world().get::<Visibility>(id).unwrap());
        app.update();
        assert_eq!(lights(&app), [Visibility::Hidden, Visibility::Inherited, Visibility::Hidden]);

        app.world_mut().entity_mut(building).insert(GlobalTransform::from_translation(Vec3::X * 4.1));
        app.update();
        assert_eq!(lights(&app), [Visibility::Inherited, Visibility::Inherited, Visibility::Hidden]);

        app.world_mut().spawn((MainCamera, at(10.0)));
        app.update();
        assert_eq!(lights(&app), [Visibility::Inherited; 3]);
    }
}
