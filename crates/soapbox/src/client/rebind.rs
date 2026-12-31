//! The page where players change their keys, and waiting for the new one.

use std::sync::Arc;

use bevy::prelude::*;
use bevy_enhanced_input::prelude::Binding;

use super::controls::{ControlSettings, Controls, Place};
use super::input::ActiveDevice;
use super::key_names;
use super::live::{Kind, Line, LivePage};
use super::menu::{Menu, MenuInput};
use super::prompts::{Cap, Prompt};
use super::settings::{PageRow, SettingsPage, Tab};

const CLEAR: Prompt = Prompt::new("DELETE", GamepadButton::North);

pub(super) struct RebindPlugin;

impl Plugin for RebindPlugin {
    fn build(&self, app: &mut App) {
        let page = Arc::new(LivePage::new("Keys and buttons", lines).hint(CLEAR, "Clear"));
        app.insert_resource(Rebinding { page: page.clone(), waiting: None, clicked: None })
            // Between them: what is pressed for a control isn't also a press in the menu.
            .add_systems(PreUpdate, wait_for_key.after(MenuInput::Read).before(MenuInput::Apply));
        app.world_mut().get_resource_or_init::<SettingsPage>().add_page(
            Tab::CONTROLS,
            PageRow {
                label: "Keys and buttons".into(),
                help: "Choose which key or button does what.".into(),
                page,
                reset: Box::new(reset),
            },
        );
    }
}

/// The page, and the place on it that waits for a key.
#[derive(Resource)]
pub(super) struct Rebinding {
    page: Arc<LivePage>,
    waiting: Option<Place>,
    /// The mouse button that was just chosen. Letting go of it is no click.
    clicked: Option<MouseButton>,
}

/// Run condition: the menu can have the player's presses.
pub(super) fn not_waiting(rebinding: Option<Res<Rebinding>>) -> bool {
    rebinding.is_none_or(|r| r.waiting.is_none())
}

fn reset(world: &mut World) {
    if world.resource::<ControlSettings>().any_chosen() {
        world.resource_mut::<ControlSettings>().reset();
    }
}

fn lines(world: &World) -> Vec<Line> {
    let controls = world.resource::<Controls>();
    let waiting = world.resource::<Rebinding>().waiting;
    // A press on the other device doesn't change what is being chosen.
    let gamepad = waiting.map_or(world.resource::<ActiveDevice>().gamepad, |place| place.gamepad);
    let names = controls.names();
    let any = names.iter().any(|name| controls.places(name, gamepad).next().is_some());
    let mut lines = vec![Line::text(match (waiting, gamepad) {
        (None, false) if !any => "This game has no keys to change. To change gamepad buttons, press one first.",
        (None, true) if !any => "This game has no buttons to change. To change keys, press one first.",
        (None, false) => "Pick a key to change it. To change gamepad buttons, press one first.",
        (None, true) => "Pick a button to change it. To change keys, press one first.",
        (Some(_), false) => "Press the new key or mouse button. Escape keeps the old one.",
        (Some(_), true) => "Press the new button. Start keeps the old one.",
    })];
    for name in names {
        let mut places = controls.places(name, gamepad).peekable();
        if places.peek().is_none() {
            continue;
        }
        let clashes = controls.clashes(name, gamepad);
        let note = if clashes.is_empty() { String::new() } else { format!("Same as {}", clashes.join(", ")) };
        lines.push(Line::control(name, note));
        for (place, binding) in places {
            let cap = match binding {
                Binding::GamepadButton(button) => Cap::Button(button),
                key => Cap::Key(key_names::shown(key, &world.resource::<ControlSettings>().key_names)),
            };
            let pick = move |commands: &mut Commands| {
                commands.queue(move |world: &mut World| world.resource_mut::<Rebinding>().waiting = Some(place));
            };
            let clear = move |commands: &mut Commands| {
                commands.queue(move |world: &mut World| choose(world, place, Binding::None));
            };
            lines.push(Line::place(place.name(), cap, waiting == Some(place), pick, clear));
        }
    }
    let same = !world.resource::<ControlSettings>().any_chosen();
    lines.push(Line::button("Reset all", |commands| commands.queue(reset)).at_bottom().disabled_if(same));
    lines
}

fn choose(world: &mut World, place: Place, binding: Binding) {
    let mut settings = world.resource::<ControlSettings>().clone();
    world.resource::<Controls>().choose(&mut settings, place, binding);
    world.resource_mut::<ControlSettings>().set_if_neq(settings);
}

fn wait_for_key(
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    pads: Query<&Gamepad>,
    mut rebinding: ResMut<Rebinding>,
    mut menu: ResMut<Menu>,
    mut commands: Commands,
) {
    if let Some(button) = rebinding.clicked {
        // The click comes in the frame in which it is let go, or the one after.
        menu.drop_input();
        if !mouse.pressed(button) && !mouse.just_released(button) {
            rebinding.clicked = None;
        }
    }
    if !menu.shows(&rebinding.page) {
        if rebinding.waiting.is_some() {
            rebinding.waiting = None;
        }
        return;
    }
    let pressed = |button| pads.iter().any(|p| p.just_pressed(button));
    let Some(place) = rebinding.waiting else {
        if (keys.just_pressed(KeyCode::Delete) || pressed(CLEAR.button))
            && let Some(Kind::Place { clear, .. }) = menu.selected_line().map(|line| &line.kind)
        {
            clear(&mut commands);
        }
        return;
    };
    menu.drop_input();
    // These open and close the menu, whatever else they would do.
    if keys.just_pressed(KeyCode::Escape) || pressed(GamepadButton::Start) {
        rebinding.waiting = None;
        return;
    }
    let button = mouse.get_just_pressed().next().copied();
    let new = if place.gamepad {
        // The middle one belongs to Steam or the console.
        let mut buttons = pads.iter().flat_map(|p| p.get_just_pressed()).filter(|b| **b != GamepadButton::Mode);
        buttons.next().map(|b| Binding::from(*b))
    } else {
        keys.get_just_pressed().next().map(|k| Binding::from(*k)).or(button.map(Binding::from))
    };
    // A key without a name couldn't be saved.
    let Some(new) = new.filter(|new| key_names::write(*new).is_some()) else { return };
    rebinding.waiting = None;
    if matches!(new, Binding::MouseButton { .. }) {
        rebinding.clicked = button;
    }
    commands.queue(move |world: &mut World| choose(world, place, new));
}

#[cfg(test)]
mod tests {
    use super::super::menu::{Act, Focus, MenuPlugin};
    use super::super::prompts::PromptsPlugin;
    use super::super::{Control, PadNav, Theme, Ui};
    use super::*;
    use crate::Screen;
    use bevy_enhanced_input::prelude::*;

    #[derive(Component, Default, Clone)]
    struct OnFoot;

    #[derive(InputAction)]
    #[action_output(bool)]
    struct Jump;

    #[derive(InputAction)]
    #[action_output(bool)]
    struct Duck;

    /// A game with the page open and the first key of `Jump` selected.
    fn app() -> App {
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            bevy::input::InputPlugin,
            AssetPlugin::default(),
            bevy::scene::ScenePlugin,
            bevy::state::app::StatesPlugin,
        ))
        .init_state::<Screen>()
        .add_message::<bevy::window::WindowFocused>()
        .init_resource::<PadNav>()
        .init_resource::<ActiveDevice>()
        .init_resource::<ControlSettings>()
        .insert_resource(Ui {
            theme: Theme::default(),
            bold: default(),
            italic: default(),
            heading: default(),
            slanted_heading: default(),
        })
        .add_plugins((MenuPlugin, super::super::controls::ControlsPlugin, PromptsPlugin))
        .add_input_context::<OnFoot>();
        app.finish();
        let scene = bsn! {
            OnFoot
            Actions<OnFoot> [
                Action::<Jump>::new()
                Bindings [
                    Binding(KeyCode::Space) Control("Jump")
                    --
                    Binding(GamepadButton::South) Control("Jump")
                ]
                --
                Action::<Duck>::new()
                Bindings [ Binding(KeyCode::KeyC) Control("Duck") ]
            ]
        };
        app.world_mut().spawn_scene(scene).unwrap();
        app.update();
        let page = app.world().resource::<Rebinding>().page.clone();
        Menu::show(app.world_mut(), page);
        app.update();
        assert_eq!(selected(&app), "Jump");
        app
    }

    fn selected(app: &App) -> String {
        app.world().resource::<Menu>().selected_line().unwrap().label.clone()
    }

    fn waiting(app: &App) -> bool {
        app.world().resource::<Rebinding>().waiting.is_some()
    }

    /// Press a key for one frame.
    fn press(app: &mut App, key_code: KeyCode) {
        use bevy::input::ButtonState::{Pressed, Released};
        use bevy::input::keyboard::{Key, KeyboardInput};
        for state in [Pressed, Released] {
            let (logical_key, window) = (Key::Dead(None), Entity::PLACEHOLDER);
            app.world_mut().write_message(KeyboardInput {
                key_code,
                logical_key,
                state,
                text: None,
                repeat: false,
                window,
            });
            app.update();
        }
    }

    fn mouse(app: &mut App, state: bevy::input::ButtonState) {
        let input =
            bevy::input::mouse::MouseButtonInput { button: MouseButton::Left, state, window: Entity::PLACEHOLDER };
        app.world_mut().write_message(input);
        app.update();
    }

    fn keys(app: &App, control: &str) -> Vec<Binding> {
        app.world().resource::<Controls>().get(control, false).collect()
    }

    #[test]
    fn the_next_press_becomes_the_key_and_nothing_else() {
        let mut app = app();
        press(&mut app, KeyCode::Enter);
        assert!(waiting(&app));
        // In a menu, S moves down.
        press(&mut app, KeyCode::KeyS);
        assert_eq!((waiting(&app), selected(&app).as_str()), (false, "Jump"));
        assert_eq!(keys(&app, "Jump"), [KeyCode::KeyS.into()]);
        assert_eq!(app.world().resource::<ControlSettings>().keys["Jump"], "KeyS");
        press(&mut app, KeyCode::KeyS);
        assert_eq!(selected(&app), "Duck");
    }

    #[test]
    fn escape_keeps_the_old_key_and_delete_leaves_none() {
        let mut app = app();
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::Escape);
        assert!(!waiting(&app) && app.world().resource::<Menu>().is_open());
        assert_eq!(keys(&app, "Jump"), [KeyCode::Space.into()]);
        press(&mut app, KeyCode::Delete);
        assert!(keys(&app, "Jump").is_empty());
        reset(app.world_mut());
        app.update();
        assert_eq!(keys(&app, "Jump"), [KeyCode::Space.into()]);
    }

    #[test]
    fn a_click_can_be_the_new_key_without_clicking_what_it_is_over() {
        use bevy::input::ButtonState::{Pressed, Released};
        let mut app = app();
        press(&mut app, KeyCode::Enter);
        mouse(&mut app, Pressed);
        assert_eq!(keys(&app, "Jump"), [MouseButton::Left.into()]);
        // What the interface makes of letting go, over the same place.
        app.world_mut().resource_mut::<Menu>().pending.push(Act::Press(Focus::Item(2)));
        mouse(&mut app, Released);
        app.world_mut().resource_mut::<Menu>().pending.push(Act::Press(Focus::Item(2)));
        app.update();
        assert!(!waiting(&app));
        app.update();
        app.world_mut().resource_mut::<Menu>().pending.push(Act::Press(Focus::Item(2)));
        app.update();
        assert!(waiting(&app), "a later click counts again");
    }

    #[test]
    fn a_key_that_is_taken_says_so_on_both() {
        let mut app = app();
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::KeyC);
        let notes: Vec<_> = lines(app.world()).into_iter().map(|l| l.note).filter(|n| !n.is_empty()).collect();
        assert_eq!(notes, ["Same as Duck", "Same as Jump"]);
    }

    #[test]
    fn an_empty_page_explains_which_device_has_no_bindings() {
        let mut app = app();
        app.insert_resource(Controls::default());
        assert!(lines(app.world())[0].label.contains("no keys to change"));
        app.world_mut().resource_mut::<ActiveDevice>().gamepad = true;
        assert!(lines(app.world())[0].label.contains("no buttons to change"));
    }

    #[test]
    fn each_device_has_its_own_page_and_prompts_follow_changes() {
        let mut app = app();
        let hint = app.world_mut().spawn(Node::default()).id();
        app.world_mut().commands().entity(hint).with_children(|p| {
            super::super::keycap(p, Prompt::control("Jump"), 15.0);
        });
        let shown = |app: &mut App| {
            app.update();
            let world = app.world_mut();
            world.query::<&Text>().iter(world).map(|t| t.0.clone()).collect::<Vec<_>>()
        };
        assert_eq!(shown(&mut app), ["SPACE"]);
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::KeyF);
        assert_eq!(shown(&mut app), ["F"]);
        app.world_mut().resource_mut::<ActiveDevice>().gamepad = true;
        assert_eq!(shown(&mut app), ["A"]);
        let places = lines(app.world()).iter().filter(|l| matches!(l.kind, Kind::Place { .. })).count();
        assert_eq!(places, 1, "nothing on the gamepad ducks");
    }
}
