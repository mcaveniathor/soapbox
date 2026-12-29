use bevy::diagnostic::{DiagnosticsStore, FrameTimeDiagnosticsPlugin};
use bevy::prelude::*;

use super::GraphicsSettings;
use crate::client::Ui;

pub(super) struct FpsPlugin;

impl Plugin for FpsPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<FrameTimeDiagnosticsPlugin>() {
            app.add_plugins(FrameTimeDiagnosticsPlugin::default());
        }
        app.add_systems(Update, show_fps);
    }
}

/// Text in the top-left corner, only there while it's switched on.
#[derive(Component)]
struct FpsText;

fn show_fps(
    mut commands: Commands,
    settings: Res<GraphicsSettings>,
    ui: Res<Ui>,
    diagnostics: Res<DiagnosticsStore>,
    mut text: Query<(Entity, &mut Text), With<FpsText>>,
) {
    let Ok((entity, mut text)) = text.single_mut() else {
        if settings.show_fps {
            let place = Node { position_type: PositionType::Absolute, left: px(6), top: px(4), ..default() };
            let look =
                (ui.bold(13.0), TextColor(ui.theme.text), TextBackgroundColor(ui.theme.backdrop.with_alpha(0.7)));
            commands.spawn((Text::default(), look, place, GlobalZIndex(100), Pickable::IGNORE, FpsText));
        }
        return;
    };
    if !settings.show_fps {
        commands.entity(entity).despawn();
        return;
    }
    let fps = diagnostics.get(&FrameTimeDiagnosticsPlugin::FPS).and_then(|d| d.smoothed()).unwrap_or(0.0);
    text.set_if_neq(Text(format!("{fps:.0} FPS")));
}
