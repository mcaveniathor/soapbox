//! Lets a person play. The keys belong to actions, which players can change,
//! and the actions fill in `Steer`, which is all that the rules know about.

use bevy_enhanced_input::prelude::{
    Action, ActionEvents, Actions, Bindings, Down, EnhancedInputSystems, InputAction, InputContextAppExt, preset,
};
use soapbox::client::{Menu, Prompt, hint};
use soapbox::prelude::*;

use crate::rules::Steer;

settings! {
    /// What help to show during a match.
    pub struct HintSettings {
        show: bool = true => toggle("Show control hints"),
    }
}

#[derive(Component)]
struct Hints;

pub fn plugin(app: &mut App) {
    app.add_controls::<Fighting>()
        // Unlike the rest, talking also works in the lobby and in menus.
        .add_input_context::<Talking>()
        .add_systems(Startup, choose_keys)
        .add_systems(OnEnter(Screen::Playing), draw_hints)
        .init_resource::<Presses>()
        .add_systems(PreUpdate, remember_presses.after(EnhancedInputSystems::Apply))
        .add_input_systems(steer)
        .add_systems(Update, (push_to_talk, show_hints));
}

#[derive(Component, Default, Clone)]
struct Fighting;
#[derive(Component, Default, Clone)]
struct Talking;

#[derive(InputAction)]
#[action_output(Vec2)]
struct Go;
/// Only with a stick. The mouse points at a place instead.
#[derive(InputAction)]
#[action_output(Vec2)]
struct Aim;

buttons! {
    pub(crate) fighting_buttons {
        Shoot("Shoot") => [
            MouseButton::Left,
            KeyCode::Space,
            GamepadButton::RightTrigger2 => Down::new(0.5),
            GamepadButton::South,
        ],
        Reload("Reload") => [KeyCode::KeyR, GamepadButton::West],
        Switch("Switch") => [KeyCode::KeyQ, GamepadButton::North],
        DropCarbine("Drop carbine") => [KeyCode::KeyG, GamepadButton::East],
    }
}

buttons! {
    talking_buttons {
        Talk("Talk") => [KeyCode::KeyV, GamepadButton::LeftTrigger],
    }
}

/// What the keys are until the player changes them. What has no `Control`
/// can't be changed.
fn choose_keys(mut commands: Commands) {
    commands.spawn_scene(bsn! {
        Fighting
        Actions<Fighting> [
            Action::<Go>::new()
            Bindings [
                {preset::cardinal::new(
                    (KeyCode::KeyW, Control("Move up")),
                    (KeyCode::KeyD, Control("Move right")),
                    (KeyCode::KeyS, Control("Move down")),
                    (KeyCode::KeyA, Control("Move left")),
                )}
                --
                {preset::cardinal::new(
                    (KeyCode::ArrowUp, Control("Move up")),
                    (KeyCode::ArrowRight, Control("Move right")),
                    (KeyCode::ArrowDown, Control("Move down")),
                    (KeyCode::ArrowLeft, Control("Move left")),
                )}
                --
                {preset::axial::left_stick()}
            ]
            --
            Action::<Aim>::new()
            Bindings [
                {preset::axial::right_stick()}
            ]
            --
            {fighting_buttons()}
        ]
    });
    commands.spawn_scene(bsn! { Talking Actions<Talking> [{talking_buttons()}] });
}

fn push_to_talk(talk: Single<&Action<Talk>>, mut voice: ResMut<Voice>) {
    voice.mic_wanted = ***talk;
}

// Several frames can pass before Lightyear asks for the next tick of input.
#[derive(Resource, Default)]
struct Presses {
    reload: bool,
    drop_carbine: bool,
    switch: bool,
    fire: bool,
}

fn remember_presses(
    mut pressed: ResMut<Presses>,
    menu: Res<Menu>,
    screen: Res<State<Screen>>,
    reload: Single<&ActionEvents, With<Action<Reload>>>,
    drop_carbine: Single<&ActionEvents, With<Action<DropCarbine>>>,
    switch: Single<&ActionEvents, With<Action<Switch>>>,
    shoot: Single<&ActionEvents, With<Action<Shoot>>>,
) {
    if *screen.get() != Screen::Playing || !menu_closed(menu) {
        *pressed = default();
        return;
    }
    pressed.reload |= reload.contains(ActionEvents::START);
    pressed.drop_carbine |= drop_carbine.contains(ActionEvents::START);
    pressed.switch |= switch.contains(ActionEvents::START);
    pressed.fire |= shoot.contains(ActionEvents::START);
}

fn steer(
    mut mine: Query<(&Transform, &mut ActionState<Steer>), With<InputMarker<Steer>>>,
    go: Single<&Action<Go>>,
    stick: Single<&Action<Aim>>,
    shoot: Single<&Action<Shoot>>,
    switch: Single<&Action<Switch>>,
    mut pending: ResMut<Presses>,
    mut stick_cursor: Local<Option<Vec2>>,
    menu: Res<Menu>,
    pads: Query<(), With<Gamepad>>,
    window: Single<&Window>,
    camera: Single<(&Camera, &GlobalTransform)>,
) {
    let pressed = std::mem::take(&mut *pending);
    let cursor = window.cursor_position();
    // A stationary cursor should not pull aim back when the stick springs to center.
    let aiming = stick.length() > 0.3;
    if aiming {
        *stick_cursor = cursor;
    } else if cursor != *stick_cursor || pads.is_empty() {
        *stick_cursor = None;
    }
    let pointer = cursor
        .filter(|_| !menu.is_open() && stick_cursor.is_none())
        .and_then(|p| camera.0.viewport_to_world_2d(camera.1, p).ok());
    for (place, mut input) in &mut mine {
        let aim = if aiming {
            stick.to_angle()
        } else if let Some(at) = pointer {
            (at - place.translation.xy()).to_angle()
        } else {
            input.0.aim
        };
        input.0 = Steer {
            go: ***go,
            aim,
            fire: ***shoot || pressed.fire,
            reload: pressed.reload,
            switch: ***switch || pressed.switch,
            drop_carbine: pressed.drop_carbine,
        };
    }
}

/// Whichever keys the player has for these right now.
fn draw_hints(ui: Res<Ui>, mut commands: Commands) {
    let place = Node { position_type: PositionType::Absolute, bottom: px(16), left: px(20), ..default() };
    commands.spawn_playing((Hints, place)).with_children(|hints| {
        hint(hints, &ui, &[Prompt::control(Shoot::LABEL)], Shoot::LABEL);
        hint(hints, &ui, &[Prompt::control(Reload::LABEL)], Reload::LABEL);
        hint(hints, &ui, &[Prompt::control(Switch::LABEL)], Switch::LABEL);
        hint(hints, &ui, &[Prompt::control(DropCarbine::LABEL)], "Drop");
        hint(hints, &ui, &[Prompt::control(Talk::LABEL)], Talk::LABEL);
    });
}

fn show_hints(settings: Res<HintSettings>, mut hints: Single<&mut Visibility, With<Hints>>) {
    hints.set_if_neq(if settings.show { Visibility::Inherited } else { Visibility::Hidden });
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::camera::{CameraProjection, RenderTargetInfo};
    use bevy_enhanced_input::prelude::EnhancedInputPlugin;

    // Run real action evaluation and fixed input collection independently.
    fn controls() -> App {
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            bevy::input::InputPlugin,
            AssetPlugin::default(),
            bevy::scene::ScenePlugin,
            EnhancedInputPlugin,
        ))
        .init_resource::<Menu>()
        .insert_resource(State::new(Screen::Playing))
        .add_plugins(plugin);
        app.finish();
        let world = app.world_mut();
        world.run_schedule(Startup);
        world.spawn((InputMarker::<Steer>::default(), ActionState::<Steer>::default(), Transform::default()));
        let mut window = Window::default();
        window.set_cursor_position(Some(Vec2::new(640., 180.)));
        world.spawn(window);
        let mut camera = Camera::default();
        camera.computed.target_info = Some(RenderTargetInfo { physical_size: UVec2::new(1280, 720), scale_factor: 1. });
        let mut projection = OrthographicProjection::default_2d();
        projection.update(1280., 720.);
        camera.computed.clip_from_view = projection.get_clip_from_view();
        world.spawn((camera, GlobalTransform::default()));
        world.run_schedule(PreUpdate);
        app
    }

    fn tick(world: &mut World) -> Steer {
        world.run_schedule(FixedPreUpdate);
        world.query::<&ActionState<Steer>>().single(world).unwrap().0.clone()
    }

    #[test]
    fn quick_presses_survive_frames_without_a_tick_and_are_consumed_once() {
        let mut app = controls();
        let world = app.world_mut();
        for key in [KeyCode::KeyR, KeyCode::KeyG, KeyCode::KeyQ, KeyCode::Space] {
            world.resource_mut::<ButtonInput<KeyCode>>().press(key);
            world.run_schedule(PreUpdate);
            world.resource_mut::<ButtonInput<KeyCode>>().release(key);
            world.run_schedule(PreUpdate);
            let first = tick(world);
            assert_eq!(
                (first.reload, first.drop_carbine, first.switch, first.fire),
                (key == KeyCode::KeyR, key == KeyCode::KeyG, key == KeyCode::KeyQ, key == KeyCode::Space)
            );
            let next = tick(world);
            assert!(!next.reload && !next.drop_carbine && !next.switch && !next.fire);
        }
    }

    #[test]
    fn holding_shoot_keeps_firing_but_holding_reload_or_drop_does_not_repeat() {
        let mut app = controls();
        let world = app.world_mut();
        for key in [KeyCode::KeyR, KeyCode::KeyG, KeyCode::Space] {
            world.resource_mut::<ButtonInput<KeyCode>>().press(key);
        }
        world.run_schedule(PreUpdate);
        let first = tick(world);
        assert!(first.reload && first.drop_carbine && first.fire);
        world.run_schedule(PreUpdate);
        let next = tick(world);
        assert!(!next.reload && !next.drop_carbine && next.fire);
    }

    #[test]
    fn opening_a_menu_cancels_a_pending_drop() {
        let mut app = controls();
        let world = app.world_mut();
        world.resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::KeyG);
        world.run_schedule(PreUpdate);
        world.resource_mut::<ButtonInput<KeyCode>>().release(KeyCode::KeyG);
        Menu::notice(world, "Paused", "");
        world.run_schedule(PreUpdate);
        world.insert_resource(Menu::default());
        world.run_schedule(PreUpdate);
        assert!(!tick(world).drop_carbine);
    }

    #[test]
    fn an_idle_pad_allows_mouse_aim_and_releasing_the_stick_keeps_its_direction() {
        let mut app = controls();
        let world = app.world_mut();
        world.spawn(Gamepad::default());
        assert_eq!(tick(world).aim, Vec2::Y.to_angle());
        **world.query::<&mut Action<Aim>>().single_mut(world).unwrap() = Vec2::X;
        assert_eq!(tick(world).aim, 0.);
        **world.query::<&mut Action<Aim>>().single_mut(world).unwrap() = Vec2::ZERO;
        assert_eq!(tick(world).aim, 0.);
        world.query::<&mut Window>().single_mut(world).unwrap().set_cursor_position(Some(Vec2::new(640., 540.)));
        assert_eq!(tick(world).aim, Vec2::NEG_Y.to_angle());
    }
}
