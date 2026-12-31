//! Saved settings, and the rows that let the player change them.

use std::ops::RangeInclusive;
use std::sync::Arc;

use bevy::ecs::component::Mutable;
use bevy::prelude::*;
use bevy::reflect::GetTypeRegistration;
use bevy::settings::{SaveSettingsDeferred, SaveSettingsSync, SettingsGroup, SettingsPlugin};

use super::live::LivePage;

/// What a settings group must be to be saved and edited here. Implemented for
/// every type that fits. Use [`settings!`](crate::settings) or derive
/// `Resource, SettingsGroup, Reflect, Clone, PartialEq` and add
/// `#[reflect(Resource, SettingsGroup, Default)]`.
pub trait Settings: SettingsGroup + Resource<Mutability = Mutable> + GetTypeRegistration + Clone + PartialEq {}
impl<G: SettingsGroup + Resource<Mutability = Mutable> + GetTypeRegistration + Clone + PartialEq> Settings for G {}

/// Declare a saved settings group, its defaults and its menu rows together.
///
/// Import `soapbox::prelude::*` for Bevy's reflection types. After `=>`, use
/// [`toggle`](Row::toggle), [`slider`](Row::slider) or [`choice`](Row::choice)
/// without the field closure. Fields without a row are saved too. The game
/// still needs to check values from a hand-edited file when it uses them.
///
/// ```no_run
/// use soapbox::prelude::*;
///
/// settings! {
///     pub struct Gameplay {
///         pub auto_aim: bool = false => toggle("Auto aim"),
///         pub speed: f32 = 1.0 => slider("Aim speed", 0.1..=2.0, 0.1)
///             .help("How fast the view turns.")
///             .inactive_when(|s| s.auto_aim.then_some("Auto aim on")),
///         pub last_level: u32 = 1,
///     }
/// }
///
/// Game::new("my_game", "My Game", "1.0")
///     .settings::<Gameplay>()
///     .build()
///     .add_settings_rows(Tab::new("Gameplay"), Gameplay::rows());
/// ```
#[macro_export]
macro_rules! settings {
    (
        $(#[$group:meta])*
        $vis:vis struct $name:ident {
            $(
                $(#[$attr:meta])*
                $field_vis:vis $field:ident: $ty:ty = $default:expr
                $(=> $kind:ident($($arg:expr),+ $(,)?) $(.$edit:ident($value:expr))*)?
            ),+ $(,)?
        }
    ) => {
        #[derive($crate::prelude::Resource, $crate::prelude::SettingsGroup, $crate::prelude::Reflect, Clone, PartialEq)]
        #[reflect(Resource, SettingsGroup, Default)]
        $(#[$group])*
        $vis struct $name {
            $($(#[$attr])* $field_vis $field: $ty,)+
        }

        impl ::core::default::Default for $name {
            fn default() -> Self {
                Self { $($field: $default,)+ }
            }
        }

        impl $name {
            /// The menu rows in field order.
            $vis fn rows() -> impl IntoIterator<Item = $crate::client::Row<Self>> {
                [
                    $($(
                        $crate::client::Row::$kind($($arg),+, |s: &mut Self| &mut s.$field)
                            $(.$edit($value))*,
                    )?)+
                ]
            }
        }
    };
}

/// The settings groups to load, collected before the app exists.
#[derive(Default)]
pub(crate) struct SettingsSetup {
    groups: Vec<Group>,
}

struct Group {
    register: fn(&mut App),
    use_defaults: fn(&mut App),
    save_changes: fn(&mut App),
}

impl SettingsSetup {
    pub fn add<G: Settings>(&mut self) {
        self.groups.push(Group {
            register: |app| {
                app.register_type::<G>();
            },
            use_defaults: |app| {
                app.init_resource::<G>();
            },
            save_changes: |app| {
                app.add_systems(Last, save_on_change::<G>.before(save_on_exit));
            },
        });
    }

    /// Read the settings file, and fill in whatever isn't in it.
    pub fn load(&self, app: &mut App, id: &str) {
        for group in &self.groups {
            (group.register)(app);
        }
        app.add_plugins(SettingsPlugin::new(id));
        super::window::first_run_defaults(app);
        #[cfg(feature = "graphics")]
        crate::graphics::first_run_defaults(app);
        self.use_defaults(app);
        for group in &self.groups {
            (group.save_changes)(app);
        }
        app.add_systems(Last, save_on_exit);
    }

    pub fn use_defaults(&self, app: &mut App) {
        for group in &self.groups {
            (group.use_defaults)(app);
        }
    }
}

/// Save a second after the last change, off the main thread.
fn save_on_change<G: Settings>(settings: Res<G>, mut commands: Commands) {
    if settings.is_changed() && !settings.is_added() {
        commands.queue(SaveSettingsDeferred::default());
    }
}

/// Also save on quit, in case that second hasn't passed yet.
fn save_on_exit(mut exit: MessageReader<AppExit>, mut commands: Commands) {
    if exit.read().next().is_some() {
        commands.queue(SaveSettingsSync::IfChanged);
    }
}

/// A tab of the settings page. Two tabs with the same name are the same tab.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Tab(&'static str);

impl Tab {
    /// Where the library puts its window settings.
    pub const DISPLAY: Tab = Tab("Display");
    /// How much work the graphics card does.
    pub const QUALITY: Tab = Tab("Quality");
    /// Looks that are a matter of taste.
    pub const EFFECTS: Tab = Tab("Effects");
    /// Which keys and buttons do what, with the `controls` feature. Good for
    /// things like how fast the mouse turns the view, too.
    pub const CONTROLS: Tab = Tab("Controls");
    /// Volumes.
    pub const AUDIO: Tab = Tab("Audio");

    /// A tab with this name on it.
    pub const fn new(name: &'static str) -> Self {
        Tab(name)
    }

    /// The name on the tab.
    pub fn name(self) -> &'static str {
        self.0
    }
}

type Text<G> = Box<dyn Fn(&mut G) -> String + Send + Sync>;
type Step<G> = Box<dyn Fn(&mut G, i32) + Send + Sync>;
type Reset<G> = Box<dyn Fn(&mut G, &mut G) + Send + Sync>;
type Inactive<G> = Box<dyn Fn(&G, &World) -> Option<&'static str> + Send + Sync>;

/// One line of the settings page: a name and a value the player can change.
pub struct Row<G> {
    label: String,
    help: String,
    text: Text<G>,
    step: Step<G>,
    reset: Reset<G>,
    slider: Option<Arc<Slider<G>>>,
    inactive: Option<Inactive<G>>,
}

struct Slider<G> {
    lo: f32,
    hi: f32,
    step: f32,
    field: Box<dyn Fn(&mut G) -> &mut f32 + Send + Sync>,
}

impl<G: Settings> Slider<G> {
    /// The value, or the nearest allowed one: the file can be edited by hand.
    fn get(&self, group: &mut G) -> f32 {
        let v = *(self.field)(group);
        if v.is_finite() { v.clamp(self.lo, self.hi) } else { self.lo }
    }

    fn set(&self, group: &mut G, v: f32) {
        *(self.field)(group) = snap(v, self.lo, self.hi, self.step);
    }
}

/// The nearest whole number of steps from `lo`, within range.
fn snap(v: f32, lo: f32, hi: f32, step: f32) -> f32 {
    let v = lo + ((v - lo) / step).round() * step;
    // Steps like 0.05 can't be stored exactly; don't let the error build up.
    ((v * 1000.0).round() / 1000.0).clamp(lo, hi)
}

impl<G: Settings> Row<G> {
    /// ON or OFF.
    pub fn toggle(label: &str, field: impl Fn(&mut G) -> &mut bool + Send + Sync + 'static) -> Self {
        Self::choice(label, [(false, "Off"), (true, "On")], field)
    }

    /// One of a few named values. A value that isn't in the list (from a file
    /// edited by hand) shows as "Custom".
    ///
    /// # Panics
    ///
    /// If `options` is empty.
    pub fn choice<T: Clone + PartialEq + Send + Sync + 'static>(
        label: &str,
        options: impl IntoIterator<Item = (T, &'static str)>,
        field: impl Fn(&mut G) -> &mut T + Send + Sync + 'static,
    ) -> Self {
        let options: Arc<[(T, &'static str)]> = options.into_iter().collect();
        assert!(!options.is_empty(), "settings row {label:?} has nothing to choose from");
        let field = Arc::new(field);
        let (o, f) = (options.clone(), field.clone());
        let text = move |g: &mut G| {
            let now = f(g);
            o.iter().find(|(v, _)| v == now).map_or("Custom", |(_, name)| name).to_string()
        };
        let f = field.clone();
        let step = move |g: &mut G, dir: i32| {
            let now = f(g);
            let i = options.iter().position(|(v, _)| v == now);
            let next = i.map_or(0, |i| (i as i32 + dir).rem_euclid(options.len() as i32) as usize);
            *now = options[next].0.clone();
        };
        Self::custom(label, text, step, move |g, defaults| *field(g) = field(defaults).clone())
    }

    /// A number between two others, changed in steps. Shown with as many
    /// decimals as the step has; change that with [`shown_as`](Self::shown_as).
    ///
    /// # Panics
    ///
    /// If the range is empty or `step` is not positive.
    pub fn slider(
        label: &str,
        range: RangeInclusive<f32>,
        step: f32,
        field: impl Fn(&mut G) -> &mut f32 + Send + Sync + 'static,
    ) -> Self {
        let (lo, hi) = range.into_inner();
        assert!(lo < hi && step > 0.0, "settings row {label:?} needs a range and a step");
        let whole = |d: &i32| {
            let s = step * 10f32.powi(*d);
            (s - s.round()).abs() < 1e-3
        };
        let decimals = (0..3).find(whole).unwrap_or(3);
        let slider = Arc::new(Slider { lo, hi, step, field: Box::new(field) });
        let (stepped, reset) = (slider.clone(), slider.clone());
        let row = Self::custom(
            label,
            |_| String::new(),
            move |g, dir| {
                let now = stepped.get(g);
                stepped.set(g, now + stepped.step * dir as f32);
            },
            move |g, defaults| *(reset.field)(g) = *(reset.field)(defaults),
        );
        Self { slider: Some(slider), ..row }.shown_as(move |v| format!("{v:.*}", decimals as usize))
    }

    /// Anything else: say what it shows, how a step left (-1) or right (1)
    /// changes it, and how to copy it back from the defaults.
    pub fn custom(
        label: &str,
        text: impl Fn(&mut G) -> String + Send + Sync + 'static,
        step: impl Fn(&mut G, i32) + Send + Sync + 'static,
        reset: impl Fn(&mut G, &mut G) + Send + Sync + 'static,
    ) -> Self {
        Self {
            label: label.into(),
            help: String::new(),
            text: Box::new(text),
            step: Box::new(step),
            reset: Box::new(reset),
            slider: None,
            inactive: None,
        }
    }

    /// How a slider's number is written, such as `|v| format!("{v:.0}%")`.
    /// Does nothing on other rows.
    pub fn shown_as(mut self, text: impl Fn(f32) -> String + Send + Sync + 'static) -> Self {
        if let Some(slider) = self.slider.clone() {
            self.text = Box::new(move |g| text(slider.get(g)));
        }
        self
    }

    /// A sentence shown while the row is selected.
    pub fn help(mut self, help: &str) -> Self {
        self.help = help.into();
        self
    }

    /// Grey the row out, with a few words saying why, while this returns
    /// them. The player can still change it.
    pub fn inactive_when(self, why: impl Fn(&G) -> Option<&'static str> + Send + Sync + 'static) -> Self {
        self.inactive_in(move |g, _| why(g))
    }

    /// Like [`inactive_when`](Self::inactive_when), when the reason lies outside the settings group.
    pub fn inactive_in(mut self, why: impl Fn(&G, &World) -> Option<&'static str> + Send + Sync + 'static) -> Self {
        self.inactive = Some(Box::new(why));
        self
    }
}

/// A row with its settings group hidden, so rows for different groups can
/// share a page. Changes are made on a copy and written back only if they
/// changed something, so nothing reacts to a change that wasn't one.
pub(super) trait AnyRow: Send + Sync {
    fn label(&self) -> &str;
    fn help(&self) -> &str;
    /// Lowest value, highest value and step, if this row is a slider.
    fn slider(&self) -> Option<(f32, f32, f32)>;
    fn view(&self, world: &World) -> RowView;
    fn step(&self, world: &mut World, dir: i32);
    fn set_slider(&self, world: &mut World, value: f32);
    fn reset(&self, world: &mut World);
    /// The page this row opens, if it is there for that and has no value.
    fn page(&self) -> Option<Arc<LivePage>> {
        None
    }
}

/// A row that opens a page.
#[cfg(feature = "controls")]
pub(super) struct PageRow {
    pub label: String,
    pub help: String,
    pub page: Arc<LivePage>,
    /// Put everything on that page back to its default.
    pub reset: Box<dyn Fn(&mut World) + Send + Sync>,
}

#[cfg(feature = "controls")]
impl AnyRow for PageRow {
    fn label(&self) -> &str {
        &self.label
    }

    fn help(&self) -> &str {
        &self.help
    }

    fn slider(&self) -> Option<(f32, f32, f32)> {
        None
    }

    fn view(&self, _: &World) -> RowView {
        RowView { value: "Change".into(), inactive: None, slider: None }
    }

    fn step(&self, _: &mut World, _: i32) {}

    fn set_slider(&self, _: &mut World, _: f32) {}

    fn reset(&self, world: &mut World) {
        (self.reset)(world);
    }

    fn page(&self) -> Option<Arc<LivePage>> {
        Some(self.page.clone())
    }
}

/// What a row shows right now.
#[derive(Clone, PartialEq, Debug)]
pub(super) struct RowView {
    pub value: String,
    pub inactive: Option<&'static str>,
    pub slider: Option<f32>,
}

fn edit<G: Settings>(world: &mut World, change: impl FnOnce(&mut G)) {
    let mut settings = world.resource_mut::<G>();
    let mut copy = settings.clone();
    change(&mut copy);
    settings.set_if_neq(copy);
}

impl<G: Settings> AnyRow for Row<G> {
    fn label(&self) -> &str {
        &self.label
    }

    fn help(&self) -> &str {
        &self.help
    }

    fn slider(&self) -> Option<(f32, f32, f32)> {
        self.slider.as_ref().map(|s| (s.lo, s.hi, s.step))
    }

    fn view(&self, world: &World) -> RowView {
        let mut copy = world.resource::<G>().clone();
        RowView {
            inactive: self.inactive.as_ref().and_then(|why| why(&copy, world)),
            slider: self.slider.as_ref().map(|s| s.get(&mut copy)),
            value: (self.text)(&mut copy),
        }
    }

    fn step(&self, world: &mut World, dir: i32) {
        edit(world, |g| (self.step)(g, dir));
    }

    fn set_slider(&self, world: &mut World, value: f32) {
        if let Some(slider) = &self.slider {
            edit(world, |g| slider.set(g, value));
        }
    }

    fn reset(&self, world: &mut World) {
        edit(world, |g| (self.reset)(g, &mut G::default()));
    }
}

/// Every tab and row of the settings page. Add to it with
/// [`add_settings_rows`](super::AppClientExt::add_settings_rows).
#[derive(Resource, Clone)]
pub struct SettingsPage {
    pub(super) tabs: Vec<(Tab, Vec<Arc<dyn AnyRow>>)>,
}

impl Default for SettingsPage {
    fn default() -> Self {
        // Always first, whichever plugin adds its rows first.
        Self { tabs: vec![(Tab::DISPLAY, Vec::new())] }
    }
}

impl SettingsPage {
    /// Take out a row the game has no use for, such as one of the library's.
    /// Its setting keeps its default. A tab with no rows left disappears.
    pub fn remove(&mut self, tab: Tab, label: &str) {
        for (_, rows) in self.tabs.iter_mut().filter(|(t, _)| *t == tab) {
            rows.retain(|r| r.label() != label);
        }
        self.tabs.retain(|(t, rows)| *t == Tab::DISPLAY || !rows.is_empty());
    }

    pub(super) fn add<G: Settings>(&mut self, tab: Tab, rows: impl IntoIterator<Item = Row<G>>) {
        self.tab(tab).extend(rows.into_iter().map(|r| Arc::new(r) as Arc<dyn AnyRow>));
    }

    #[cfg(feature = "controls")]
    pub(super) fn add_page(&mut self, tab: Tab, row: PageRow) {
        self.tab(tab).push(Arc::new(row));
    }

    /// The rows of a tab, which is added if there is none.
    fn tab(&mut self, tab: Tab) -> &mut Vec<Arc<dyn AnyRow>> {
        let i = self.tabs.iter().position(|(t, _)| *t == tab).unwrap_or_else(|| {
            self.tabs.push((tab, Vec::new()));
            self.tabs.len() - 1
        });
        &mut self.tabs[i].1
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::settings::ReflectSettingsGroup;

    #[derive(Resource, SettingsGroup, Reflect, Clone, PartialEq, Debug)]
    #[reflect(Resource, SettingsGroup, Default)]
    struct Sample {
        on: bool,
        speed: f32,
        size: u32,
    }

    impl Default for Sample {
        fn default() -> Self {
            Self { on: true, speed: 1.0, size: 2 }
        }
    }

    fn world(sample: Sample) -> World {
        let mut world = World::new();
        world.insert_resource(sample);
        world
    }

    #[test]
    fn toggles_flip_and_reset() {
        let row = Row::toggle("On", |s: &mut Sample| &mut s.on);
        let mut w = world(Sample::default());
        assert_eq!(row.view(&w).value, "On");
        row.step(&mut w, 1);
        assert_eq!(row.view(&w).value, "Off");
        row.reset(&mut w);
        assert_eq!(*w.resource::<Sample>(), Sample::default());
    }

    #[test]
    fn choices_wrap_and_recover_from_unknown_values() {
        let row = Row::choice("Size", [(1, "S"), (2, "M"), (3, "L")], |s: &mut Sample| &mut s.size);
        let mut w = world(Sample { size: 3, ..Sample::default() });
        row.step(&mut w, 1);
        assert_eq!(row.view(&w).value, "S");
        row.step(&mut w, -1);
        assert_eq!(row.view(&w).value, "L");
        w.resource_mut::<Sample>().size = 99;
        assert_eq!(row.view(&w).value, "Custom");
        row.step(&mut w, 1);
        assert_eq!(row.view(&w).value, "S");
    }

    #[test]
    fn sliders_stay_on_steps_and_in_range() {
        let row = Row::slider("Speed", 0.1..=2.0, 0.05, |s: &mut Sample| &mut s.speed);
        let mut w = world(Sample::default());
        for _ in 0..100 {
            row.step(&mut w, 1);
        }
        assert_eq!(w.resource::<Sample>().speed, 2.0);
        row.set_slider(&mut w, 0.512);
        assert_eq!(w.resource::<Sample>().speed, 0.5);
        assert_eq!(row.view(&w).value, "0.50");
        // A hand-edited file can hold anything.
        w.resource_mut::<Sample>().speed = f32::NAN;
        assert_eq!(row.view(&w).slider, Some(0.1));
        row.step(&mut w, 1);
        assert_eq!(w.resource::<Sample>().speed, 0.15);
    }

    #[test]
    fn a_change_that_changes_nothing_is_not_a_change() {
        let row = Row::slider("Speed", 0.0..=1.0, 0.1, |s: &mut Sample| &mut s.speed);
        let mut w = world(Sample::default());
        w.clear_trackers();
        row.step(&mut w, 1); // Already at the top.
        assert!(!w.is_resource_changed::<Sample>());
        row.step(&mut w, -1);
        assert!(w.is_resource_changed::<Sample>());
    }

    #[test]
    fn generated_rows_keep_their_order() {
        use crate::client::AppClientExt;

        let mut app = App::new();
        let rows = ["First", "Second"].into_iter().map(|label| Row::toggle(label, |s: &mut Sample| &mut s.on));
        app.init_resource::<Sample>().add_settings_rows(Tab::DISPLAY, rows);
        let page = app.world().resource::<SettingsPage>();
        let labels: Vec<_> = page.tabs[0].1.iter().map(|row| row.label()).collect();
        assert_eq!(labels, ["First", "Second"]);
    }

    #[test]
    fn declared_rows_edit_only_their_own_fields_and_reset_to_the_declared_defaults() {
        settings! {
            #[settings_group(group = "game")]
            struct Gameplay {
                enabled: bool = true => toggle("Enabled"),
                last_level: u32 = 7,
                speed: f32 = 1.5 => slider("Speed", 0.0..=3.0, 0.5)
                    .help("Movement speed")
                    .shown_as(|v| format!("{v}x"))
                    .inactive_when(|s| (!s.enabled).then_some("Disabled")),
                size: u32 = 2 => choice("Size", [(1, "Small"), (2, "Big")]),
            }
        }
        assert_eq!(Gameplay::settings_group_name(), "game");
        let mut world = World::new();
        world.insert_resource(Gameplay { last_level: 9, ..default() });
        let mut rows = Gameplay::rows().into_iter();
        let enabled = rows.next().unwrap();
        let speed = rows.next().unwrap();
        let size = rows.next().unwrap();
        assert!(rows.next().is_none());
        assert_eq!(AnyRow::help(&speed), "Movement speed");
        assert_eq!(speed.view(&world).value, "1.5x");
        enabled.step(&mut world, 1);
        assert_eq!(speed.view(&world).inactive, Some("Disabled"));
        speed.set_slider(&mut world, 2.5);
        size.step(&mut world, 1);
        speed.reset(&mut world);
        let game = world.resource::<Gameplay>();
        assert_eq!((game.enabled, game.speed, game.size, game.last_level), (false, 1.5, 1, 9));
    }

    #[test]
    fn display_is_the_first_tab() {
        let mut page = SettingsPage::default();
        page.add(Tab::new("Gameplay"), [Row::toggle("On", |s: &mut Sample| &mut s.on)]);
        page.add(Tab::DISPLAY, [Row::toggle("On", |s: &mut Sample| &mut s.on)]);
        let names = |page: &SettingsPage| page.tabs.iter().map(|(t, rows)| (t.name(), rows.len())).collect::<Vec<_>>();
        assert_eq!(names(&page), [("Display", 1), ("Gameplay", 1)]);
        page.remove(Tab::new("Gameplay"), "On");
        assert_eq!(names(&page), [("Display", 1)]);
    }
}
