//! A simple computer player: walk towards the nearest one and shoot. It plays
//! through the same input as a person, so it can also join as a guest.

use soapbox::prelude::*;

use crate::rules::{Fighter, FighterTarget, Gun, SHOT_SPEED, SPEED, Steer, Weapon};

impl MovingTarget for FighterTarget<&LinearVelocity> {
    fn velocity(&self) -> Vec2 {
        self.data.0
    }
}

struct Bot {
    at: Vec2,
    motion: Vec2,
}

impl SteeringAgent for Bot {
    type Position = Vec2;
    fn position(&self) -> Vec2 {
        self.at
    }
    fn velocity(&self) -> Vec2 {
        self.motion
    }
    fn max_speed(&self) -> f32 {
        SPEED
    }
    fn max_acceleration(&self) -> f32 {
        SPEED * 12.
    }
}

/// Let the computer play for this copy's player.
pub fn plugin(app: &mut App) {
    app.add_input_systems(play);
}

fn play(
    mut mine: Query<
        (&Position, &LinearVelocity, &Gun, &mut ActionState<Steer>),
        (With<Fighter>, With<InputMarker<Steer>>),
    >,
    others: Query<(&Fighter, &Position, &LinearVelocity), Without<InputMarker<Steer>>>,
    mut tick: Local<u32>,
    time: Res<Time<Fixed>>,
) {
    *tick += 1;
    for (me, velocity, gun, mut input) in &mut mine {
        let targets = others.iter().map(|(fighter, at, velocity)| fighter.target(at, velocity));
        let Some(them) = nearest_target(me.0, targets) else {
            input.0 = Steer { go: Vec2::from_angle(*tick as f32 / 80.0), ..default() };
            continue;
        };
        let way = them.at - me.0;
        let bot = Bot { at: me.0, motion: velocity.0 };
        let dt = time.delta_secs();
        // Occasionally break pursuit to skirt the walls.
        let go = match *tick % 600 {
            0..60 => orbit(&bot, them.at, way.length().max(1.), false, dt),
            _ if way.length() > 220. => pursue(&bot, &them, 0.15, dt),
            _ if gun.reloading() => evade(&bot, &them, 0.1, dt),
            phase => orbit(&bot, them.at, 165., phase < 330, dt),
        };
        let lead = intercept_direction(me.0, SHOT_SPEED, &them).unwrap_or(way);
        let carbine = gun.weapon() != Weapon::Sidearm;
        input.0 = Steer {
            go: go / SPEED,
            aim: lead.to_angle(),
            fire: carbine || tick.is_multiple_of(20),
            reload: carbine && gun.is_empty() && !gun.reloading(),
            ..default()
        };
    }
}
