//! Which key does what. bevy_enhanced_input turns keys, mouse and gamepads
//! into actions. This gives its bindings a name, so that players can change
//! them, and remembers what they chose.

use std::collections::BTreeMap;

use bevy::ecs::component::Component;
use bevy::input::InputSystems;
use bevy::input::keyboard::KeyboardInput;
use bevy::prelude::*;
use bevy::settings::{ReflectSettingsGroup, SettingsGroup};
use bevy_enhanced_input::prelude::*;

use super::key_names;
use super::menu::{Menu, MenuInput, menu_closed};

pub(super) struct ControlsPlugin;

impl Plugin for ControlsPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<EnhancedInputPlugin>() {
            app.add_plugins(EnhancedInputPlugin);
        }
        app.init_resource::<Controls>()
            .add_input_modifier::<FromMenu>()
            // After the menu, so that a new key counts from the frame after the one it was pressed in.
            .add_systems(
                PreUpdate,
                (learn_names, find, bind.run_if(resource_changed::<ControlSettings>.or_else(any_new)))
                    .chain()
                    .after(InputSystems)
                    .after(MenuInput::Apply)
                    .before(EnhancedInputSystems::Prepare),
            )
            .add_plugins(super::rebind::RebindPlugin);
    }
}

/// Lets the player change a key. [`buttons!`](crate::buttons) adds this for
/// you. For other actions put it next to a [`Binding`], with the name that
/// the page for it shows:
///
/// ```no_run
/// use bevy_enhanced_input::prelude::{Press, *};
/// use soapbox::prelude::*;
///
/// #[derive(Component, Default, Clone)]
/// struct OnFoot;
///
/// #[derive(InputAction)]
/// #[action_output(bool)]
/// struct Jump;
///
/// fn controls(mut commands: Commands) {
///     commands.spawn_scene(bsn! {
///         OnFoot
///         Actions<OnFoot> [
///             Action::<Jump>::new()
///             Bindings [
///                 Binding(KeyCode::Space) Control("Jump")
///                 --
///                 Binding(GamepadButton::South) Control("Jump")
///             ]
///         ]
///     });
/// }
///
/// let mut app = Game::new("my_game", "My Game", "1.0").build();
/// app.add_controls::<OnFoot>().add_systems(Startup, controls);
/// ```
///
/// Each binding is a place on the page that holds one key, mouse button or
/// gamepad button. For a second key, add another with the same name, or
/// [`Binding::None`] for one that starts out empty. Bindings with the same
/// name in different contexts change together.
///
/// The page lists what it has seen, so spawn the controls when the program
/// starts. Sticks and mouse movement can't be changed; leave the name out there.
#[derive(Component, Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Control(pub &'static str);

/// Declare button actions and their default bindings, in settings page order.
///
/// Each action is a boolean [`InputAction`]. Its `LABEL` is the name used for
/// rebinding, saved keys and [prompts](crate::client::Prompt::control).
/// Keep it stable across releases. A binding can have a condition after `=>`.
///
/// The list is a function you can use alongside other actions in `bsn!`.
/// Add `bevy_enhanced_input` to the game's dependencies and register the
/// context with [`add_controls`](crate::client::AppClientExt::add_controls).
///
/// ```
/// use soapbox::prelude::*;
/// use bevy_enhanced_input::prelude::{Actions, Down};
///
/// #[derive(Component, Clone, Default)]
/// struct OnFoot;
///
/// buttons! {
///     on_foot {
///         Jump("Jump") => [KeyCode::Space, GamepadButton::South],
///         Shoot("Shoot") => [MouseButton::Left, GamepadButton::RightTrigger2 => Down::new(0.5)],
///     }
/// }
///
/// fn choose_keys(mut commands: Commands) {
///     commands.spawn_scene(bsn! { OnFoot Actions<OnFoot> [{on_foot()}] });
/// }
/// # assert_eq!(Jump::LABEL, "Jump");
/// ```
#[macro_export]
macro_rules! buttons {
    ($vis:vis $list:ident {
        $(
            $(#[$attr:meta])*
            $action:ident($label:expr) => [$($key:expr $(=> $condition:expr)?),+ $(,)?]
        ),+ $(,)?
    }) => {
        $(
            $(#[$attr])*
            #[doc = "A button action in the game's controls."]
            #[derive(::bevy_enhanced_input::prelude::InputAction)]
            #[action_output(bool)]
            $vis struct $action;

            impl $action {
                /// The name used for rebinding and prompts.
                $vis const LABEL: &'static str = $label;
            }
        )+

        /// The button actions and their default bindings.
        $vis fn $list() -> impl $crate::prelude::SceneList {
            use ::bevy_enhanced_input::prelude::{Action, Binding, Bindings};
            use $crate::client::Control;
            use $crate::prelude::bsn;

            // Nest pairs so a game can have more actions than fit in one Bevy tuple.
            let actions = ();
            $(
                let bindings = ($(
                    bsn! { Binding($key) Control($action::LABEL) $(~{$condition})? },
                )+);
                let actions = (actions, bsn! {
                    Action::<$action>::new() Bindings [{bindings}]
                });
            )+
            actions
        }
    };
}

/// Saved to the `[controls]` section of the settings file: what the player
/// changed, and nothing else, so that a new version of the game can change
/// the rest.
#[derive(Resource, SettingsGroup, Reflect, Clone, PartialEq, Debug, Default)]
#[reflect(Resource, SettingsGroup, Default)]
#[settings_group(group = "controls")]
pub struct ControlSettings {
    /// Keys and mouse buttons, such as `KeyF` or `MouseLeft`, by the name of
    /// the control. The second one for `Jump` is `Jump (2)`.
    pub keys: BTreeMap<String, String>,
    /// Gamepad buttons, such as `South`, in the same way.
    pub buttons: BTreeMap<String, String>,
    /// What is printed on keys that aren't the same as on an American
    /// keyboard, as far as the player has pressed them.
    pub key_names: BTreeMap<String, String>,
}

impl ControlSettings {
    fn chosen(&self, gamepad: bool) -> &BTreeMap<String, String> {
        if gamepad { &self.buttons } else { &self.keys }
    }

    pub(super) fn any_chosen(&self) -> bool {
        !self.keys.is_empty() || !self.buttons.is_empty()
    }

    /// Put every key and button back to what the game came with.
    pub fn reset(&mut self) {
        self.keys.clear();
        self.buttons.clear();
    }
}

/// Where a key can go: the first or second one of a control, on keyboard and
/// mouse or on a gamepad.
#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct Place {
    pub control: &'static str,
    pub gamepad: bool,
    /// From 1.
    number: usize,
}

impl Place {
    /// Its name in the settings file.
    pub fn name(&self) -> String {
        match self.number {
            1 => self.control.into(),
            n => format!("{} ({n})", self.control),
        }
    }
}

#[derive(Clone, PartialEq, Debug)]
struct Slot {
    place: Place,
    default: Binding,
    now: Binding,
}

/// Every [`Control`] there has been so far, and the keys it has now.
#[derive(Resource, Default)]
pub struct Controls {
    slots: Vec<Slot>,
}

impl Controls {
    /// The keys and mouse buttons for a control, or its gamepad buttons. Empty
    /// places are left out.
    pub fn get(&self, control: &str, gamepad: bool) -> impl Iterator<Item = Binding> {
        let slots = self.slots.iter().filter(move |s| s.place.control == control && s.place.gamepad == gamepad);
        slots.map(|s| s.now).filter(|b| *b != Binding::None)
    }

    /// The names of all controls, in the order of the page.
    pub fn names(&self) -> Vec<&'static str> {
        let mut names = Vec::new();
        for slot in &self.slots {
            if !names.contains(&slot.place.control) {
                names.push(slot.place.control);
            }
        }
        names
    }

    pub(super) fn places(&self, control: &str, gamepad: bool) -> impl Iterator<Item = (Place, Binding)> {
        let slots = self.slots.iter().filter(move |s| s.place.control == control && s.place.gamepad == gamepad);
        slots.map(|s| (s.place, s.now))
    }

    /// Other controls that use a key of this one. The ones that also do in the
    /// game's own choice of keys don't count, such as those for walking and
    /// for driving.
    pub fn clashes(&self, control: &str, gamepad: bool) -> Vec<&'static str> {
        let of = |name: &str, key: fn(&Slot) -> Binding| -> Vec<Binding> {
            let slots = self.slots.iter().filter(|s| s.place.control == name && s.place.gamepad == gamepad);
            slots.map(key).filter(|b| *b != Binding::None).collect()
        };
        let share = |name: &str, key: fn(&Slot) -> Binding| of(control, key).iter().any(|b| of(name, key).contains(b));
        let others = self.names().into_iter().filter(|name| *name != control);
        others.filter(|name| share(name, |s| s.now) && !share(name, |s| s.default)).collect()
    }

    /// Give a place another key, or [`Binding::None`]. If this control already
    /// has that key in another place, it moves.
    pub(super) fn choose(&self, settings: &mut ControlSettings, place: Place, binding: Binding) {
        let same = |s: &&Slot| s.place.control == place.control && s.place.gamepad == place.gamepad;
        for slot in self.slots.iter().filter(same) {
            let new = if slot.place == place {
                binding
            } else if binding != Binding::None && slot.now == binding {
                Binding::None
            } else {
                continue;
            };
            let chosen = if place.gamepad { &mut settings.buttons } else { &mut settings.keys };
            match key_names::write(new).filter(|_| new != slot.default) {
                Some(text) => chosen.insert(slot.place.name(), text),
                None => chosen.remove(&slot.place.name()),
            };
        }
    }
}

/// Give new bindings their place, and list the ones there weren't before.
fn find(
    actions: Query<(Entity, &Bindings)>,
    new: Query<(), (With<Control>, Without<Place>)>,
    bindings: Query<(&Control, &Binding, Option<&Place>, Has<SwizzleAxis>, Has<Negate>)>,
    mut controls: ResMut<Controls>,
    mut commands: Commands,
) {
    if new.is_empty() {
        return;
    }
    // In the order in which the game spawned them, which is also the order of the page.
    for (_, siblings) in actions.iter().sort_unstable_by_key::<Entity, _>(|e| e.index()) {
        let mut places: Vec<Place> = siblings.iter().filter_map(|e| bindings.get(e).ok()?.2.copied()).collect();
        let mut found = Vec::new();
        for entity in siblings.iter().filter(|e| new.contains(*e)) {
            let Ok((control, binding, _, upright, negated)) = bindings.get(entity) else { continue };
            let gamepad = match binding {
                Binding::GamepadButton(_) => true,
                Binding::Keyboard { .. } | Binding::MouseButton { .. } | Binding::None => false,
                _ => {
                    warn!("players can't change `{binding}`, so it can't be the control {:?}", control.0);
                    commands.entity(entity).remove::<Control>();
                    continue;
                }
            };
            let number = 1 + places.iter().filter(|p| p.control == control.0 && p.gamepad == gamepad).count();
            let place = Place { control: control.0, gamepad, number };
            places.push(place);
            commands.entity(entity).insert(place);
            // The presets for moving go right, left, up, down. On the page, up is first.
            let order = match (upright, negated) {
                (true, false) => 0,
                (true, true) => 1,
                (false, true) => 2,
                (false, false) => 3,
            };
            found.push((order, Slot { place, default: *binding, now: *binding }));
        }
        found.sort_by_key(|(order, _)| *order);
        for (_, slot) in found {
            if !controls.slots.iter().any(|s| s.place == slot.place) {
                controls.slots.push(slot);
            }
        }
    }
}

fn any_new(new: Query<(), Added<Place>>) -> bool {
    !new.is_empty()
}

/// Put what the player chose on the bindings.
fn bind(
    settings: Res<ControlSettings>,
    mut controls: ResMut<Controls>,
    bindings: Query<(Entity, &Place, &Binding)>,
    mut commands: Commands,
) {
    let now = |slot: &Slot| {
        let chosen = settings.chosen(slot.place.gamepad).get(&slot.place.name());
        chosen.and_then(|text| key_names::read(text, slot.place.gamepad)).unwrap_or(slot.default)
    };
    // Prompts are drawn again when this changes. What a key is called may have, too.
    for slot in &mut controls.slots {
        slot.now = now(slot);
    }
    for (entity, place, binding) in &bindings {
        if let Some(slot) = controls.slots.iter().find(|s| s.place == *place)
            && slot.now != *binding
        {
            commands.entity(entity).insert(slot.now);
        }
    }
}

/// Remember what is printed on the player's keys.
fn learn_names(
    mut pressed: MessageReader<KeyboardInput>,
    keys: Res<ButtonInput<KeyCode>>,
    mut settings: ResMut<ControlSettings>,
) {
    use KeyCode as K;
    // With one of these, keys type something else.
    let held = [K::ShiftLeft, K::ShiftRight, K::AltLeft, K::AltRight, K::ControlLeft, K::ControlRight];
    if keys.any_pressed(held) {
        pressed.clear();
        return;
    }
    for (name, text) in pressed.read().filter_map(key_names::learn) {
        let known = settings.key_names.get(name);
        if known.is_some_and(|known| *known != text) || (known.is_none() && !key_names::is_usual(name, &text)) {
            if key_names::is_usual(name, &text) {
                settings.key_names.remove(name);
            } else {
                settings.key_names.insert(name.into(), text);
            }
        }
    }
}

/// A context that is off because a menu is open.
#[derive(Component)]
pub(super) struct Rests<C: Component>(std::marker::PhantomData<C>);

/// Turn a context off while a menu is open, and on again if this turned it off.
pub(super) fn rest<C: Component>(
    menu: Res<Menu>,
    contexts: Query<(Entity, &ContextActivity<C>, &Actions<C>, Has<Rests<C>>)>,
    actions: Query<&Bindings>,
    bindings: Query<&Binding>,
    mut commands: Commands,
) {
    let closed = menu_closed(menu);
    for (entity, active, its_actions, rests) in &contexts {
        if !closed && **active {
            commands.entity(entity).insert((ContextActivity::<C>::INACTIVE, Rests::<C>(default())));
        } else if closed && rests {
            commands.entity(entity).insert(ContextActivity::<C>::ACTIVE).remove::<Rests<C>>();
            let its_bindings = its_actions.iter().filter_map(|a| actions.get(a).ok()).flat_map(|b| b.iter());
            for binding in its_bindings.filter(|b| bindings.get(*b).is_ok_and(|b| works_in_menus(*b))) {
                commands.entity(binding).insert(FromMenu { held: true });
            }
        }
    }
}

/// Whether this can pick a line in a menu or close it.
fn works_in_menus(binding: Binding) -> bool {
    use GamepadButton as B;
    use KeyCode as K;
    match binding {
        Binding::Keyboard { key, .. } => {
            matches!(key, K::Enter | K::NumpadEnter | K::Space | K::Escape | K::Backspace)
        }
        Binding::MouseButton { button, .. } => button == MouseButton::Left,
        Binding::GamepadButton(button) => matches!(button, B::South | B::East | B::Start),
        _ => false,
    }
}

/// Keeps the press that closed a menu, such as (A) on "Resume", from also
/// doing something in the game. It counts again once it was let go.
#[derive(Component, Debug)]
struct FromMenu {
    held: bool,
}

impl InputModifier for FromMenu {
    fn transform(&mut self, _: &ActionsQuery, _: &ContextTime, value: ActionValue) -> ActionValue {
        self.held &= value.as_bool();
        if self.held { ActionValue::zero(value.dim()) } else { value }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Component, Default, Clone)]
    struct OnFoot;

    #[derive(InputAction)]
    #[action_output(Vec2)]
    struct Walk;

    buttons! {
        on_foot {
            Jump("Jump") => [KeyCode::Space, GamepadButton::South, Binding::None],
        }
    }

    fn app(settings: ControlSettings) -> App {
        start(|app| {
            app.insert_resource(settings);
        })
    }

    fn start(load: impl FnOnce(&mut App)) -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::input::InputPlugin, AssetPlugin::default(), bevy::scene::ScenePlugin));
        load(&mut app);
        app.init_resource::<Menu>()
            .init_resource::<super::super::SettingsPage>()
            .init_resource::<super::super::ActiveDevice>()
            .add_plugins(ControlsPlugin)
            .add_systems(PreUpdate, rest::<OnFoot>.after(MenuInput::Apply).before(EnhancedInputSystems::Update))
            .add_input_context::<OnFoot>();
        app.finish();
        spawn(app.world_mut());
        app.update();
        app
    }

    fn spawn(world: &mut World) -> Entity {
        let scene = bsn! {
            OnFoot
            Actions<OnFoot> [
                Action::<Walk>::new()
                Bindings [
                    {preset::cardinal::new(
                        (KeyCode::KeyW, Control("Up")),
                        (KeyCode::KeyD, Control("Right")),
                        (KeyCode::KeyS, Control("Down")),
                        (KeyCode::KeyA, Control("Left")),
                    )}
                    --
                    Binding(GamepadAxis::LeftStickX) Control("Up")
                ]
                --
                {on_foot()}
            ]
        };
        world.spawn_scene(scene).unwrap().id()
    }

    fn chosen(keys: &[(&str, &str)]) -> ControlSettings {
        ControlSettings { keys: keys.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(), ..default() }
    }

    fn keys(app: &App, control: &str) -> Vec<Binding> {
        app.world().resource::<Controls>().get(control, false).collect()
    }

    fn jumps(app: &mut App, key: KeyCode) -> bool {
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(key);
        app.update();
        let jumps = app.world_mut().query::<&Action<Jump>>().iter(app.world()).any(|jump| **jump);
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().release(key);
        app.update();
        jumps
    }

    #[cfg(feature = "interactions")]
    #[test]
    fn interaction_hints_follow_rebinding_and_clear_when_the_target_leaves() {
        use crate::interactions::{InteractionHint, Interactions};
        let mut app = app(default());
        app.init_resource::<super::super::ButtonArt>();
        crate::interactions::plugin(&mut app);
        let mut search = Interactions::new(Vec2::ZERO, 1.);
        search.offer(Vec2::X, 0, (), "Vault");
        let mut hint = InteractionHint::new("Jump");
        hint.show(search.finish().as_ref());
        let id = app.world_mut().spawn(hint).id();
        app.update();
        assert_eq!(app.world().get::<Text>(id).unwrap().0, "[SPACE]  Vault");
        app.insert_resource(chosen(&[("Jump", "KeyF")]));
        app.update();
        assert_eq!(app.world().get::<Text>(id).unwrap().0, "[F]  Vault");
        let mut blocked = Interactions::<_, _, ()>::new(Vec2::ZERO, 1.);
        blocked.blocked(Vec2::X, 0, "Too high");
        app.world_mut().get_mut::<InteractionHint>(id).unwrap().show(blocked.finish().as_ref());
        app.update();
        assert_eq!(app.world().get::<Text>(id).unwrap().0, "Too high");
        app.world_mut().get_mut::<InteractionHint>(id).unwrap().show::<()>(None);
        app.update();
        assert!(app.world().get::<Text>(id).unwrap().0.is_empty());
    }

    #[test]
    fn a_text_can_say_what_a_key_is_called() {
        use super::super::{ActiveDevice, ButtonArt, KeyNames, PadStyle};
        use bevy::ecs::system::RunSystemOnce;

        let called = |app: &mut App, control: &'static str| {
            app.world_mut().run_system_once(move |keys: KeyNames| keys.name(control)).unwrap()
        };
        let mut app = app(chosen(&[("Up", "KeyI")]));
        app.init_resource::<ButtonArt>();
        assert_eq!(["Jump", "Up", "Fly"].map(|control| called(&mut app, control)), ["SPACE", "I", "–"]);
        let mut device = app.world_mut().resource_mut::<ActiveDevice>();
        (device.gamepad, device.style) = (true, PadStyle::PlayStation);
        assert_eq!(called(&mut app, "Jump"), "CROSS");
    }

    #[test]
    fn the_page_starts_with_up_and_leaves_out_sticks() {
        let app = app(default());
        let controls = app.world().resource::<Controls>();
        assert_eq!(controls.names(), ["Up", "Down", "Left", "Right", "Jump"]);
        assert_eq!(controls.places("Up", true).count(), 0);
        let places: Vec<String> = controls.places("Jump", false).map(|(place, _)| place.name()).collect();
        assert_eq!(places, ["Jump", "Jump (2)"]);
    }

    #[test]
    fn quitting_immediately_after_rebinding_saves_the_new_action_and_preferences() {
        use crate::client::{SettingsSetup, WindowSettings};

        let dir = std::env::temp_dir().join(format!("soapbox-controls-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let mut setup = SettingsSetup::default();
        setup.add::<ControlSettings>();
        setup.add::<WindowSettings>();
        let launch = || start(|app| setup.load(app, dir.to_str().unwrap()));
        let mut first = launch();
        assert!(jumps(&mut first, KeyCode::Space));
        let world = first.world_mut();
        world.resource_mut::<WindowSettings>().ui_scale = 1.25;
        world.resource_scope(|world, mut settings: Mut<ControlSettings>| {
            let controls = world.resource::<Controls>();
            let place = controls.places("Jump", false).next().unwrap().0;
            controls.choose(&mut settings, place, KeyCode::KeyF.into());
        });
        world.write_message(AppExit::Success);
        first.update();
        drop(first);

        let mut second = launch();
        assert_eq!(second.world().resource::<WindowSettings>().ui_scale, 1.25);
        assert!(jumps(&mut second, KeyCode::KeyF));
        assert!(!jumps(&mut second, KeyCode::Space));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn saved_keys_replace_the_games_own() {
        let mut app = app(chosen(&[("Jump", "KeyF"), ("Jump (2)", "KeyG"), ("Up", "Banana"), ("Gone", "KeyX")]));
        assert!(!jumps(&mut app, KeyCode::Space) && jumps(&mut app, KeyCode::KeyF) && jumps(&mut app, KeyCode::KeyG));
        assert_eq!(keys(&app, "Up"), [KeyCode::KeyW.into()], "nonsense in the file changes nothing");
    }

    #[test]
    fn buttons_keep_their_order_and_only_the_trigger_gets_a_threshold() {
        buttons! {
            tools {
                Use("Use or hold") => [KeyCode::KeyE, GamepadButton::West],
                Fire("Fire") => [
                    MouseButton::Left,
                    KeyCode::KeyF,
                    GamepadButton::RightTrigger2 => Down::new(0.6),
                ],
            }
        }
        let mut app = app(chosen(&[("Fire (2)", "KeyG")]));
        app.world_mut().spawn_scene(bsn! { OnFoot Actions<OnFoot> [{tools()}] }).unwrap();
        app.update();
        let names = app.world().resource::<Controls>().names();
        assert!(names.ends_with(&[Use::LABEL, Fire::LABEL]));
        assert_eq!(keys(&app, "Fire"), [MouseButton::Left.into(), KeyCode::KeyG.into()]);
        let world = app.world_mut();
        let (binding, down) = world.query::<(&Binding, &Down)>().single(world).unwrap();
        assert_eq!((*binding, down.actuation), (GamepadButton::RightTrigger2.into(), 0.6));
    }

    #[test]
    fn a_new_key_counts_at_once_and_for_everyone_who_comes_later() {
        let mut app = app(default());
        assert!(jumps(&mut app, KeyCode::Space));
        app.insert_resource(chosen(&[("Jump", "KeyF")]));
        app.update();
        assert!(!jumps(&mut app, KeyCode::Space) && jumps(&mut app, KeyCode::KeyF));

        // A game may give each new character its own controls.
        let mut all = app.world_mut().query_filtered::<Entity, With<OnFoot>>();
        let old = all.single(app.world()).unwrap();
        app.world_mut().despawn(old);
        spawn(app.world_mut());
        app.update();
        assert!(!jumps(&mut app, KeyCode::Space) && jumps(&mut app, KeyCode::KeyF));
        assert_eq!(app.world().resource::<Controls>().names().len(), 5, "nothing is listed twice");

        app.world_mut().resource_mut::<ControlSettings>().reset();
        app.update();
        assert!(jumps(&mut app, KeyCode::Space) && !jumps(&mut app, KeyCode::KeyF));
    }

    #[test]
    fn only_what_differs_from_the_game_is_saved() {
        let app = app(default());
        let controls = app.world().resource::<Controls>();
        let place = |n: usize| controls.places("Jump", false).nth(n).unwrap().0;
        let mut settings = ControlSettings::default();
        controls.choose(&mut settings, place(0), KeyCode::Space.into());
        assert_eq!(settings, default());
        controls.choose(&mut settings, place(0), MouseButton::Right.into());
        assert_eq!(settings, chosen(&[("Jump", "MouseRight")]));
        // The key that the first place has moves to the second.
        let mut settings = ControlSettings::default();
        controls.choose(&mut settings, place(1), KeyCode::Space.into());
        assert_eq!(settings, chosen(&[("Jump", "None"), ("Jump (2)", "Space")]));
    }

    #[test]
    fn two_controls_on_one_key_clash_unless_the_game_wants_that() {
        let clashes = |app: &App, name| app.world().resource::<Controls>().clashes(name, false);
        let mut app = app(chosen(&[("Jump", "KeyW")]));
        assert_eq!((clashes(&app, "Jump"), clashes(&app, "Up")), (vec!["Up"], vec!["Jump"]));
        assert!(clashes(&app, "Down").is_empty());
        for slot in &mut app.world_mut().resource_mut::<Controls>().slots {
            slot.default = KeyCode::KeyW.into();
        }
        assert!(clashes(&app, "Jump").is_empty());
    }

    #[test]
    fn a_menu_turns_controls_off_and_only_back_on_if_they_were() {
        let mut app = app(default());
        assert!(jumps(&mut app, KeyCode::Space));
        let world = app.world_mut();
        let context = world.query_filtered::<Entity, With<OnFoot>>().single(world).unwrap();
        Menu::notice(world, "Hello", "");
        assert!(!jumps(&mut app, KeyCode::Space));
        app.world_mut().insert_resource(Menu::default());
        app.update();
        assert!(jumps(&mut app, KeyCode::Space));

        app.world_mut().entity_mut(context).insert(ContextActivity::<OnFoot>::INACTIVE);
        Menu::notice(app.world_mut(), "Hello", "");
        app.update();
        app.world_mut().insert_resource(Menu::default());
        app.update();
        assert!(!jumps(&mut app, KeyCode::Space));
    }

    #[test]
    fn the_press_that_closes_a_menu_does_nothing_in_the_game() {
        let mut app = app(default());
        let press = |app: &mut App, key, down| {
            let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            if down { keys.press(key) } else { keys.release(key) }
        };
        let now = |app: &mut App| {
            app.update();
            let world = app.world_mut();
            let jump = **world.query::<&Action<Jump>>().single(world).unwrap();
            (jump, **world.query::<&Action<Walk>>().single(world).unwrap())
        };
        Menu::notice(app.world_mut(), "Hello", "");
        app.update();
        press(&mut app, KeyCode::Space, true);
        press(&mut app, KeyCode::KeyW, true);
        app.world_mut().insert_resource(Menu::default());
        for _ in 0..3 {
            assert_eq!(now(&mut app), (false, Vec2::Y), "walking goes on, as no menu closes with that key");
        }
        press(&mut app, KeyCode::Space, false);
        assert!(!now(&mut app).0);
        press(&mut app, KeyCode::Space, true);
        assert!(now(&mut app).0);
    }

    #[test]
    fn prompts_can_say_what_is_printed_on_a_french_keyboard() {
        use bevy::input::ButtonState;
        use bevy::input::keyboard::Key;
        let mut app = app(default());
        let mut press = |key_code, text: &str| {
            let logical_key = Key::Character(text.into());
            let (state, window) = (ButtonState::Pressed, Entity::PLACEHOLDER);
            app.world_mut().write_message(KeyboardInput {
                key_code,
                logical_key,
                state,
                text: None,
                repeat: false,
                window,
            });
            app.update();
            app.world().resource::<ControlSettings>().key_names.clone()
        };
        assert!(press(KeyCode::KeyE, "e").is_empty() && press(KeyCode::Digit1, "&").is_empty());
        assert_eq!(press(KeyCode::KeyW, "z"), BTreeMap::from([("KeyW".to_string(), "Z".to_string())]));
        // Another keyboard.
        assert!(press(KeyCode::KeyW, "w").is_empty());
    }
}
