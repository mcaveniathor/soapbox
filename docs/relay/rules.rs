use serde::{Deserialize, Serialize};
use soapbox::prelude::*;

pub const ID: &str = env!("CARGO_PKG_NAME");
pub const TITLE: &str = "Relay";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const MAX_PLAYERS: usize = 8;
pub const SERVICE: &str = "";

/// Distance from the middle to either gate.
pub const GATE: f32 = 5.0;

#[derive(Component, Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
pub struct Place(pub Vec2);

impl Ease for Place {
    fn interpolating_curve_unbounded(from: Self, to: Self) -> impl Curve<Self> {
        FunctionCurve::new(Interval::EVERYWHERE, move |t| Place(from.0.lerp(to.0, t)))
    }
}

#[derive(Serialize, Deserialize, Reflect, Clone, PartialEq, Debug, Default, MapEntities)]
pub struct Steer(pub Vec2);

#[derive(Component, Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
pub struct Runs(pub u32);

impl Runs {
    pub fn target(&self) -> f32 {
        if self.0.is_multiple_of(2) { GATE } else { -GATE }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Crossed;

pub fn plugin(app: &mut App) {
    replicate!(app; Runs, Place => predict());
    app.linear_interpolate::<Place>()
        .add_player_input::<Steer>()
        .add_cue::<Crossed>()
        .add_observer(enter)
        .add_systems(FixedUpdate, (walk, score.run_if(in_charge)).chain());
}

fn enter(enters: On<PlayerEnters>, mut commands: Commands) {
    let lane = enters.player.slot as f32 - 3.5;
    commands.spawn_for_player(&enters.player, (Place(Vec2::new(0.0, lane)), Runs::default()));
}

fn walk(mut pieces: Query<(&mut Place, &ActionState<Steer>), Simulated>, time: Res<Time>) {
    for (mut place, input) in &mut pieces {
        let direction = input.0.0;
        if direction.is_finite() {
            let step = direction.clamp_length_max(1.0) * 4.0 * time.delta_secs();
            let edge = Vec2::new(7.0, 3.5);
            place.0 = (place.0 + step).clamp(-edge, edge);
        }
    }
}

fn score(mut runners: Query<(Entity, &Place, &mut Runs)>, mut commands: Commands) {
    for (runner, place, mut runs) in &mut runners {
        let target = runs.target();
        if place.0.x * target.signum() >= GATE {
            runs.0 += 1;
            commands.play_cue(runner, Crossed);
        }
    }
}
