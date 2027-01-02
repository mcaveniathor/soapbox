//! A mouse-driven planning board. Only the simulation changes the town.
mod art;

use bevy::{sprite::Anchor, window::WindowEvent};
use soapbox::client::Menu;
use soapbox::prelude::*;
use town::{HEIGHT, Lot, Order, Pace, SLOT, TOOLS, Town, WIDTH};

fn main() -> AppExit {
    town::game()
        .build()
        .add_plugins(town::rules)
        .add_menu_item(
            MenuItem::run("Continue town", |commands| {
                commands.queue(|world: &mut World| {
                    if let Err(error) = town::resume(world) {
                        world.commands().show_notice("Could not load", error.to_string());
                    }
                });
            })
            .only_if(|world| world.resource::<SaveGames>().exists(SLOT).unwrap_or(false)),
        )
        .add_pause_item(MenuItem::run("Save town", |commands| {
            commands.queue(|world: &mut World| {
                let Ok(town) = world.query::<&Town>().single(world) else { return };
                match world.resource::<SaveGames>().save(SLOT, town) {
                    Ok(()) => world.commands().show_notice("Town saved", "Choose Continue town on the main menu."),
                    Err(error) => world.commands().show_notice("Could not save", error.to_string()),
                }
            });
        }))
        .add_systems(Startup, |mut commands: Commands| {
            commands.insert_resource(ClearColor(ink(DEEP)));
            commands.spawn((MainCamera, Camera2dRig::new(1280., 720.)));
        })
        .add_systems(OnEnter(Screen::Playing), layout)
        .add_systems(Update, (input, paint).chain().run_if(in_state(Screen::Playing)))
        .run()
}

const DEEP: u32 = 0x112b34;
const PANEL: u32 = 0x1b3c45;
const ROW: u32 = 0x244b52;
const MINT: u32 = 0x86ebbf;
const MILK: u32 = 0xfff4d5;
const GOLD: u32 = 0xffce68;
const SOFT: u32 = 0xabceca;
const RED: u32 = 0xff9075;
const MAP: Vec2 = Vec2::new(24., 96.);
const TILE: f32 = 72.;
const SIZE: Vec2 = Vec2::new(WIDTH as f32 * TILE, HEIGHT as f32 * TILE);

fn ink(n: u32) -> Color {
    Color::srgb_u8((n >> 16) as u8, (n >> 8) as u8, n as u8)
}

fn at(x: f32, y: f32, z: f32) -> Transform {
    Transform::from_xyz(x - 640., 360. - y, z)
}

#[derive(Resource)]
struct Plan {
    tool: Lot,
    pointer: Option<Vec2>,
}

#[derive(Component)]
struct Board(Vec<Lot>, Vec<usize>);

#[derive(Component)]
struct Preview;

#[derive(Component)]
struct Caption(u32);

#[derive(Component, Clone, Copy, PartialEq)]
enum Choice {
    Tool(Lot),
    Speed(Pace),
}

#[derive(Component)]
enum Readout {
    Date,
    Coins,
    Wood,
    Residents,
    Food,
    Goal,
    Progress,
    Help,
    Status,
}

fn layout(mut commands: Commands, ui: Res<Ui>, mut images: ResMut<Assets<Image>>) {
    commands.insert_resource(Plan { tool: Lot::Road, pointer: None });
    let label =
        |s: &str, x, y, size, c| (Text2d::new(s), ui.bold(size), TextColor(ink(c)), Anchor::CENTER_LEFT, at(x, y, 5.));
    let rect = |x, y, w, h, z, c| (Sprite::from_color(ink(c), Vec2::new(w, h)), at(x, y, z));
    let mut icon = |lot, x, y, size| {
        (Sprite { image: images.add(art::icon(lot)), custom_size: Some(Vec2::splat(size)), ..default() }, at(x, y, 4.))
    };
    commands.spawn_playing(rect(640., 38., 1280., 76., 0., PANEL));
    commands.spawn_playing(icon(Lot::Hall, 48., 37., 54.));
    commands.spawn_playing(label("Alder Bay", 88., 25., 28., MILK));
    commands.spawn_playing((Readout::Date, label("", 89., 55., 16., MINT)));
    for (x, field, title, color) in [
        (275., Readout::Coins, "COINS", GOLD),
        (470., Readout::Wood, "TIMBER", MILK),
        (645., Readout::Residents, "RESIDENTS / BEDS", MILK),
        (847., Readout::Food, "FOOD", MINT),
    ] {
        commands.spawn_playing(rect(x - 22., 38., 2., 40., 1., ROW));
        commands.spawn_playing(label(title, x, 21., 14., SOFT));
        commands.spawn_playing((field, label("", x, 49., 22., color)));
    }
    for (i, (pace, name)) in [(Pace::Paused, "Pause"), (Pace::Normal, "1x"), (Pace::Fast, "3x")].into_iter().enumerate()
    {
        let x = 1030. + i as f32 * 91.;
        let choice = Choice::Speed(pace);
        commands.spawn_playing((choice, rect(x, 38., 83., 42., 2., ROW)));
        commands.spawn_playing((
            choice,
            Caption(MILK),
            Text2d::new(name),
            ui.bold(18.),
            TextColor(ink(MILK)),
            at(x, 38., 4.),
        ));
    }
    let mid = MAP + SIZE / 2.;
    commands.spawn_playing(rect(mid.x, mid.y, SIZE.x + 8., SIZE.y + 8., 0., ROW));
    commands.spawn_playing((
        Board(vec![], vec![]),
        Sprite { custom_size: Some(SIZE), ..default() },
        at(mid.x, mid.y, 1.),
    ));
    commands.spawn_playing((Preview, rect(0., 0., TILE - 3., TILE - 3., 2., MINT)));

    commands.spawn_playing(rect(1120., 311., 280., 438., 0., PANEL));
    commands.spawn_playing(label("Build", 998., 119., 23., MILK));
    commands.spawn_playing(label("Coin", 1145., 120., 15., GOLD));
    commands.spawn_playing(label("Wood", 1200., 120., 15., SOFT));
    for (i, tool) in TOOLS.into_iter().enumerate() {
        let choice = Choice::Tool(tool);
        let y = 168. + i as f32 * 54.;
        commands.spawn_playing((choice, rect(1120., y, 264., 48., 1., ROW)));
        commands.spawn_playing(icon(tool, 1014., y, 42.));
        commands.spawn_playing((choice, Caption(MILK), label(tool.name(), 1044., y, 18., MILK)));
        let (coins, wood) = tool.cost();
        for (amount, x, color) in [(coins, 1160., GOLD), (wood, 1220., SOFT)] {
            if amount > 0 {
                commands.spawn_playing((
                    choice,
                    Caption(color),
                    Text2d::new(amount.to_string()),
                    ui.bold(17.),
                    TextColor(ink(color)),
                    at(x, y, 5.),
                ));
            }
        }
    }
    commands.spawn_playing(rect(1120., 609., 280., 134., 0., PANEL));
    commands.spawn_playing((Readout::Goal, label("", 999., 567., 21., GOLD)));
    commands.spawn_playing((Readout::Progress, label("", 999., 623., 17., MILK)));
    commands.spawn_playing((Readout::Help, label("", 24., 698., 17., MILK)));
    commands.spawn_playing((Readout::Status, label("", 594., 698., 17., MINT)));
    commands.spawn_playing(label("Esc    Menu & save", 998., 698., 16., SOFT));
}

fn cell(p: Vec2) -> Option<usize> {
    let v = p - MAP;
    (v.cmpge(Vec2::ZERO).all() && v.cmplt(SIZE).all()).then(|| (v.y / TILE) as usize * WIDTH + (v.x / TILE) as usize)
}

fn input(
    menu: Res<Menu>,
    window: Single<&Window>,
    camera: Single<(&Camera, &GlobalTransform), With<MainCamera>>,
    mut events: MessageReader<WindowEvent>,
    mut plan: ResMut<Plan>,
    mut orders: MessageWriter<Order>,
    buttons: Query<(&Choice, &Transform, &Sprite)>,
) {
    if !menu_closed(menu) {
        events.clear();
        plan.pointer = None;
        return;
    }
    let project =
        |position| camera.0.viewport_to_world_2d(camera.1, position).ok().map(|p| Vec2::new(p.x + 640., 360. - p.y));
    // A keyboard dismissal can leave the cursor still until the next click.
    if plan.pointer.is_none() {
        plan.pointer = window.cursor_position().and_then(project);
    }
    for event in events.read() {
        match event {
            WindowEvent::CursorMoved(motion) => plan.pointer = project(motion.position),
            WindowEvent::CursorLeft(_) => plan.pointer = None,
            WindowEvent::MouseButtonInput(button) if button.state.is_pressed() => {
                if button.button == MouseButton::Right {
                    plan.tool = Lot::Grass;
                    continue;
                }
                let Some(p) = plan.pointer.filter(|_| button.button == MouseButton::Left) else { continue };
                if let Some(i) = cell(p) {
                    orders.write(Order::Build(i, plan.tool));
                } else {
                    for (&choice, t, s) in &buttons {
                        if over(p, t, s) {
                            match choice {
                                Choice::Tool(tool) => plan.tool = tool,
                                Choice::Speed(pace) => {
                                    orders.write(Order::Speed(pace));
                                }
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

fn over(p: Vec2, t: &Transform, s: &Sprite) -> bool {
    (at(p.x, p.y, 0.).translation - t.translation).truncate().abs().cmplt(s.custom_size.unwrap() / 2.).all()
}

fn paint(
    town: Single<&Town>,
    plan: Res<Plan>,
    mut images: ResMut<Assets<Image>>,
    mut board: Single<(&mut Board, &mut Sprite), (Without<Preview>, Without<Choice>)>,
    mut hover: Single<(&mut Transform, &mut Sprite), (With<Preview>, Without<Choice>)>,
    mut buttons: Query<(&Choice, &Transform, &mut Sprite)>,
    mut captions: Query<(&Choice, &Caption, &mut TextColor)>,
    mut labels: Query<(&Readout, &mut Text2d, &mut TextColor), Without<Choice>>,
) {
    let sites = town.projects().map(|j| j.output.0);
    if board.0.0 != town.lots() || !board.0.1.iter().copied().eq(sites.clone()) {
        board.0.1 = sites.collect();
        board.1.image = images.add(art::map(&town));
        board.0.0 = town.lots().to_vec();
    }
    let selected = |c: Choice| c == Choice::Tool(plan.tool) || c == Choice::Speed(town.pace);
    for (&choice, t, mut sprite) in &mut buttons {
        sprite.color = ink(if selected(choice) {
            MINT
        } else if plan.pointer.is_some_and(|p| over(p, t, &sprite)) {
            0x396366
        } else {
            ROW
        });
    }
    for (&choice, caption, mut color) in &mut captions {
        color.0 = ink(if selected(choice) { DEEP } else { caption.0 });
    }
    let e = town.network().economy;
    let mut status =
        if e.offline == 0 { String::new() } else { format!("{} disconnected • Restore roads", e.offline) };
    let mut tint = if e.offline == 0 { MINT } else { RED };
    hover.1.color = Color::NONE;
    if let Some(i) = plan.pointer.and_then(cell) {
        let lot = town.lots()[i];
        // Keep a successful placement visible under the pointer.
        let placed = lot == plan.tool && lot != Lot::Grass;
        let reason = town.check(i, plan.tool).err();
        let name = if lot == Lot::Grass { "Meadow" } else { lot.name() };
        tint = if reason.is_some() { RED } else { MINT };
        status = match reason {
            _ if town.projects().any(|j| j.output.0 == i) && plan.tool == Lot::Grass => {
                "Cancel construction and refund materials".into()
            }
            _ if placed && town.network().active[i] => {
                tint = MINT;
                format!("{name}  ·  Connected")
            }
            _ if placed => format!("{name}  ·  Needs a road"),
            Some(reason) => format!("{name}  ·  {reason}"),
            None if lot == Lot::Grove => "Woods  ·  Gain 2–5 timber".into(),
            None if plan.tool == Lot::Grass => format!("{name}  ·  Refund {} coins", lot.cost().0 / 2),
            None => format!("{name}  ·  Click to build"),
        };
        *hover.0 = at(MAP.x + (i % WIDTH) as f32 * TILE + TILE / 2., MAP.y + (i / WIDTH) as f32 * TILE + TILE / 2., 2.);
        if !placed {
            hover.1.color = ink(tint).with_alpha(0.48);
        }
    }
    for (field, mut text, mut color) in &mut labels {
        let value = match field {
            Readout::Date => {
                let (year, season, day) = town::CALENDAR.date(town.day);
                format!("Y{year}  {} {day}", ["SPR", "SUM", "AUT", "WIN"][(season - 1) as usize])
            }
            Readout::Coins => format!("{}  {:+}/day", town.coins, e.net),
            Readout::Wood => format!("{} / {}", town.lumber.charges(), town.lumber.capacity()),
            Readout::Residents => format!("{} / {}", town.residents, e.beds),
            Readout::Food => e.food.to_string(),
            Readout::Goal => if town.chartered { "Charter granted!" } else { "Town charter" }.into(),
            Readout::Progress => format!(
                "{} / 32 residents\n{} / 3 markets      {} / 2 parks\nDaily profit   {:+}",
                town.residents, e.markets, e.parks, e.net
            ),
            Readout::Help => {
                if let Some(j) = town.projects().next() {
                    format!(
                        "{}  {}%   •   {} queued   •   Remove to cancel",
                        j.output.1.name(),
                        100 - j.remaining * 100 / 64,
                        town.projects().len() - 1
                    )
                } else {
                    plan.tool.help().into()
                }
            }
            Readout::Status => {
                color.0 = ink(tint);
                status.clone()
            }
        };
        if text.0 != value {
            text.0 = value;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::{
        camera::{CameraProjection, RenderTargetInfo},
        input::{ButtonState, mouse::MouseButtonInput},
    };

    #[test]
    fn a_stationary_click_after_the_menu_closes_uses_the_current_cursor() {
        let mut app = App::new();
        app.init_resource::<Menu>()
            .add_message::<WindowEvent>()
            .add_message::<Order>()
            .insert_resource(Plan { tool: Lot::Road, pointer: None })
            .add_systems(Update, input);
        let world = app.world_mut();
        let mut camera = Camera::default();
        camera.computed.target_info = Some(RenderTargetInfo { physical_size: UVec2::new(1280, 720), scale_factor: 1. });
        let mut projection = OrthographicProjection::default_2d();
        projection.update(1280., 720.);
        camera.computed.clip_from_view = projection.get_clip_from_view();
        world.spawn((MainCamera, camera, GlobalTransform::default()));
        let mut window = Window::default();
        window.set_cursor_position(Some(Vec2::new(780., 420.)));
        let window = world.spawn(window).id();
        let click = || {
            WindowEvent::MouseButtonInput(MouseButtonInput {
                button: MouseButton::Left,
                state: ButtonState::Pressed,
                window,
            })
        };
        Menu::notice(world, "Paused", "");
        world.write_message(click());
        world.run_schedule(Update);
        assert!(world.resource::<Messages<Order>>().is_empty());
        world.insert_resource(Menu::default());
        world.write_message(click());
        world.run_schedule(Update);
        let orders = world.resource_mut::<Messages<Order>>().drain().collect::<Vec<_>>();
        assert!(matches!(orders.as_slice(), [Order::Build(i, Lot::Road)] if *i == 4 * WIDTH + 10));
    }
}
