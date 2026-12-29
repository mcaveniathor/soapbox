//! The same menus in three looks, switched while they are open:
//!
//! ```sh
//! cargo run -p soapbox --example looks -F 2d
//! ```
//!
//! `LOOK=paper` or `LOOK=neon` starts with that one.

use soapbox::client::{Entrance, MenuPart, Shadow};
use soapbox::prelude::*;

#[derive(Resource, Clone, Copy, PartialEq, Debug)]
enum Look {
    Plain,
    Paper,
    Neon,
}

#[derive(Resource, Default)]
struct Pilot {
    name: String,
    hard: bool,
}

fn main() -> AppExit {
    let look = match std::env::var("LOOK").as_deref() {
        Ok("paper") => Look::Paper,
        Ok("neon") => Look::Neon,
        _ => Look::Plain,
    };
    let mut app = Game::new("soapbox_looks", "Night Ferry", "1.0").theme(theme(look)).build();
    app.insert_resource(look)
        .init_resource::<Pilot>()
        .add_menu_item(MenuItem::live("New game", LivePage::new("New game", new_game)))
        .add_menu_item(MenuItem::run("Continue", |_| {}).unusable_when(|_| Some("Nothing saved")))
        .add_systems(Startup, |mut commands: Commands| {
            commands.spawn((Camera2d, Camera { clear_color: Color::srgb(0.16, 0.22, 0.27).into(), ..default() }));
        })
        // All it takes to change the look of a page that is already open.
        .add_systems(Update, |look: Res<Look>, mut ui: ResMut<Ui>| {
            if look.is_changed() && !look.is_added() {
                ui.theme = theme(*look);
            }
        });
    app.run()
}

fn new_game(world: &World) -> Vec<Line> {
    let now = *world.resource::<Look>();
    let card = |look: Look, text: &str, color: Color| {
        Line::card(format!("{look:?}"), text, color, look == now, move |commands| commands.insert_resource(look))
    };
    let pilot = world.resource::<Pilot>();
    vec![
        Line::text("Pick a look. The menus change right away."),
        card(Look::Plain, "What you get\nwithout a theme.", Color::srgb(0.22, 0.36, 0.62)),
        card(Look::Paper, "Colours, corners\nand a soft shadow.", Color::srgb(0.55, 0.33, 0.22)),
        card(Look::Neon, "Single parts\nrestyled.", Color::srgb(0.48, 0.10, 0.46)),
        Line::field("Name", &pilot.name, |world, text| world.resource_mut::<Pilot>().name = text).hint("Captain"),
        Line::choice("Calm sea", !pilot.hard, |commands| {
            commands.queue(|w: &mut World| w.resource_mut::<Pilot>().hard = false)
        }),
        Line::choice("Storm", pilot.hard, |commands| {
            commands.queue(|w: &mut World| w.resource_mut::<Pilot>().hard = true)
        }),
        Line::button("Set sail", |commands| commands.set_state(Screen::Playing)).at_bottom(),
    ]
}

fn theme(look: Look) -> Theme {
    match look {
        Look::Plain => Theme::default(),
        Look::Paper => paper(),
        Look::Neon => neon(),
    }
}

/// Dark text on light panels, with nothing but the fields of [`Theme`].
fn paper() -> Theme {
    let ink = Color::srgb(0.20, 0.16, 0.13);
    let paper = Color::srgb(0.96, 0.93, 0.87);
    Theme {
        text: paper,
        muted: Color::srgb(0.52, 0.47, 0.41),
        backdrop: Color::srgb(0.13, 0.10, 0.08),
        panel: paper,
        panel_text: ink,
        disabled: Color::srgb(0.85, 0.81, 0.74),
        primary: Color::srgb(0.62, 0.26, 0.16),
        primary_text: paper,
        secondary: Color::srgb(0.30, 0.40, 0.36),
        secondary_text: paper,
        highlight: Color::srgb(0.93, 0.80, 0.55),
        highlight_text: ink,
        field: Color::WHITE,
        field_text: ink,
        note: Color::srgb(0.62, 0.26, 0.16),
        outline: Color::srgb(0.74, 0.67, 0.57),
        focus: Color::srgb(0.62, 0.26, 0.16),
        corner: 14.0,
        shadow: Shadow::soft(Color::BLACK.with_alpha(0.45), 12.0),
        ..default()
    }
}

/// In the middle of the screen, with glowing lines, and buttons that differ
/// from everything else.
fn neon() -> Theme {
    let pink = Color::srgb(1.0, 0.25, 0.75);
    let cyan = Color::srgb(0.25, 0.95, 1.0);
    Theme {
        text: cyan,
        panel: Color::srgba(0.07, 0.02, 0.13, 0.9),
        panel_text: cyan,
        backdrop: Color::srgb(0.05, 0.0, 0.09),
        primary: pink,
        secondary: Color::srgb(0.32, 0.12, 0.55),
        highlight: Color::srgb(0.32, 0.12, 0.55),
        note: pink,
        outline: cyan.with_alpha(0.5),
        focus: pink,
        border: 2.0,
        corner: 0.0,
        uppercase: true,
        slanted: true,
        entrance: Entrance::Pop,
        main_menu: AlignItems::Center,
        ..default()
    }
    .restyle(move |part, state, style| match part {
        MenuPart::GameTitle | MenuPart::Title => {
            style.text = pink;
            style.letter_spacing = 10.0;
        }
        MenuPart::Item => {
            style.corner = 27.0;
            style.letter_spacing = 3.0;
            if state.selected {
                style.scale = 1.08;
                style.shadow = Shadow { color: pink.with_alpha(0.7), offset: Vec2::ZERO, blur: 24.0 };
            }
        }
        _ => {}
    })
}
