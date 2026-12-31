//! A simple computer player: walk towards the nearest one and shoot. It plays
//! through the same input as a person, so it can also join as a guest.

use soapbox::prelude::*;

use crate::rules::{Fighter, SHOT_SPEED, Steer};

/// Let the computer play for this copy's player.
pub fn plugin(app: &mut App) {
    app.add_systems(FixedPreUpdate, play.in_set(WriteInput));
}

fn play(
    mut mine: Query<(&Position, &mut ActionState<Steer>), (With<Fighter>, With<InputMarker<Steer>>)>,
    others: Query<(&Position, &LinearVelocity), (With<Fighter>, Without<InputMarker<Steer>>)>,
    mut tick: Local<u32>,
) {
    *tick += 1;
    for (me, mut input) in &mut mine {
        let nearest =
            others.iter().min_by(|(a, _), (b, _)| a.distance_squared(me.0).total_cmp(&b.distance_squared(me.0)));
        let Some((them, velocity)) = nearest else {
            input.0 = Steer { go: Vec2::from_angle(*tick as f32 / 80.0), ..default() };
            continue;
        };
        let way = them.0 - me.0;
        // Circle around them once close, or everyone ends up in one heap. Now and
        // then the other way around, also from afar, to get out from behind walls.
        let go = match *tick % 600 {
            0..60 => -way.perp(),
            _ if way.length() > 220.0 => way,
            60..330 => way.perp(),
            _ => -way.perp(),
        };
        // Aim at where they will be when the shot arrives, or it always passes behind them.
        let mut lead = way;
        for _ in 0..3 {
            lead = way + velocity.0 * (lead.length() / SHOT_SPEED);
        }
        input.0 = Steer { go: go.normalize_or_zero(), aim: lead.to_angle(), fire: tick.is_multiple_of(20) };
    }
}
