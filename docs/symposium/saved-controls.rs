use bevy_enhanced_input::prelude::Actions;
use soapbox::prelude::*;

settings! {
    struct Gameplay {
        hints: bool = true => toggle("Show hints"),
    }
}

#[derive(Component, Clone, Default)]
struct OnFoot;

buttons! {
    on_foot {
        Jump("Jump") => [KeyCode::Space, GamepadButton::South],
    }
}

fn main() -> AppExit {
    Game::new("ridge", "Ridge", env!("CARGO_PKG_VERSION"))
        .settings::<Gameplay>()
        .build()
        .add_settings_rows(Tab::new("Gameplay"), Gameplay::rows())
        .add_controls::<OnFoot>()
        .add_systems(Startup, |mut commands: Commands| {
            commands.spawn(Camera2d);
            commands.spawn_scene(bsn! { OnFoot Actions<OnFoot> [{on_foot()}] });
        })
        .run()
}
