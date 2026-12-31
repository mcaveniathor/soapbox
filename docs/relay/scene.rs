use crate::GameplaySettings;
use relay::rules::{Crossed, GATE, Place, Runs};
use soapbox::prelude::*;

pub fn plugin(app: &mut App) {
    app.add_systems(Startup, camera)
        .add_systems(OnEnter(Screen::Playing), track)
        .add_systems(Update, (draw, follow, show_score).chain().run_if(in_state(Screen::Playing)))
        .add_observer(celebrate);
}

fn camera(mut commands: Commands) {
    commands.insert_resource(ClearColor(Color::srgb(0.05, 0.09, 0.16)));
    commands.spawn((MainCamera, Camera2dRig::new(16.0, 9.0)));
}

#[derive(Component)]
struct Score;

fn track(mut commands: Commands, ui: Res<Ui>) {
    for x in [-GATE, GATE] {
        commands.spawn_playing((
            Sprite::from_color(Color::srgb(0.18, 0.65, 0.66), Vec2::new(0.1, 8.0)),
            Transform::from_xyz(x, 0.0, -1.0),
        ));
    }
    commands.spawn_playing((
        Score,
        Text::new(""),
        ui.bold(22.0),
        TextColor(Color::WHITE),
        Node { position_type: PositionType::Absolute, top: px(12), left: px(16), ..default() },
    ));
}

fn draw(mut commands: Commands, new: Query<(Entity, Has<Controlled>), (With<Place>, Without<Sprite>)>) {
    for (runner, mine) in &new {
        let color = if mine { Color::srgb(1.0, 0.75, 0.2) } else { Color::WHITE };
        commands.entity(runner).insert(Sprite::from_color(color, Vec2::splat(0.6)));
    }
}

fn follow(mut pieces: Query<(&Place, &mut Transform)>, settings: Res<GameplaySettings>, time: Res<Time>) {
    let speed = settings.turn();
    for (place, mut shown) in &mut pieces {
        shown.translation = place.0.extend(0.0);
        if speed.is_finite() {
            shown.rotate_z(speed.clamp(-3.0, 3.0) * time.delta_secs());
        }
    }
}

fn show_score(mine: Query<&Runs, With<Controlled>>, mut label: Single<&mut Text, With<Score>>) {
    if let Ok(runs) = mine.single() {
        let next = if runs.target() > 0.0 { "right" } else { "left" };
        label.set_if_neq(Text(format!("Runs {}    Go {next}", runs.0)));
    }
}

fn celebrate(crossing: On<Cue<Crossed>>) {
    if crossing.mine {
        info!("Gate reached!");
    }
}
