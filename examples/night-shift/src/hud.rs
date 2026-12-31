//! Loadout, available support targets and temporary protection.
use super::*;

#[derive(Component)]
pub(super) enum Field {
    Role,
    Action,
    Gear,
    Bonus,
    Status,
}

pub(super) fn color(role: Role) -> u32 {
    match role {
        Role::Medic => MINT,
        Role::Scout => 0xbda3ff,
        Role::Tech => 0x66caff,
        Role::Enforcer => GOLD,
    }
}

#[derive(Component)]
pub(super) enum Badge {
    Role(Role),
    Item(Accessory),
}

pub(super) fn spawn(commands: &mut Commands, ui: &Ui, images: &mut Assets<Image>) {
    for (badge, pixels) in [
        (
            Badge::Role(Role::Medic),
            [
                "...ttt...",
                "...twt...",
                "...twt...",
                "ttttwtttt",
                "twwwwwwwt",
                "ttttwtttt",
                "...twt...",
                "...twt...",
                "...ttt...",
            ],
        ),
        (
            Badge::Role(Role::Scout),
            [
                ".......tw",
                "......tw.",
                "..ttttw..",
                ".t...w.t.",
                "t...w...t",
                ".t.w...t.",
                "..wtttt..",
                ".wt......",
                "wt.......",
            ],
        ),
        (
            Badge::Role(Role::Tech),
            [
                "..t.t.t..",
                ".ttttttt.",
                "tt.....tt",
                ".t.www.t.",
                "tt.wtw.tt",
                ".t.www.t.",
                "tt.....tt",
                ".ttttttt.",
                "..t.t.t..",
            ],
        ),
        (
            Badge::Role(Role::Enforcer),
            [
                "...ttt...",
                ".ttwwwtt.",
                "ttwwwwstt",
                "t.wwsss.t",
                "t.wssss.t",
                "tt.sss.tt",
                ".tt.s.tt.",
                "..tt.tt..",
                "....t....",
            ],
        ),
        (
            Badge::Item(Accessory::Battery),
            [
                "...www...",
                "..ttttt..",
                "..t...t..",
                "..twwwt..",
                "..t...t..",
                "..ttttt..",
                "..t...t..",
                "..ttttt..",
                "..ttttt..",
            ],
        ),
        (
            Badge::Item(Accessory::Loader),
            [
                ".....www.",
                "....wwt..",
                "...wwt...",
                "..wwtt...",
                ".ttttttt.",
                "....ttt..",
                "...ttt...",
                "..ttt....",
                ".tt......",
            ],
        ),
        (
            Badge::Item(Accessory::Pouch),
            [
                ".w..w..w.",
                ".w..w..w.",
                ".t..t..t.",
                ".t..t..t.",
                "sssssssss",
                "ttttttttt",
                "tttwwwttt",
                "tstttttst",
                ".sssssss.",
            ],
        ),
    ] {
        let (x, tint) = match badge {
            Badge::Role(role) => (-208., color(role)),
            Badge::Item(_) => (208., GOLD),
        };
        commands.spawn_playing((
            badge,
            Sprite::from_image(images.add(icon(&pixels, tint))),
            Visibility::Hidden,
            Transform::from_xyz(x, -112., 10.).with_scale(Vec3::splat(1.4)),
        ));
    }
    for x in [-162., 162.] {
        commands.spawn_playing((
            Sprite::from_color(ink(0x162035), Vec2::new(112., 18.)),
            Transform::from_xyz(x, -112., 8.),
        ));
    }
    for (field, x, y, size, tint) in [
        (Field::Role, -153., -108., 7., MINT),
        (Field::Action, -153., -116., 5.5, WHITE),
        (Field::Gear, 153., -108., 7., GOLD),
        (Field::Bonus, 153., -116., 5.5, WHITE),
        (Field::Status, 0., -116., 6., MINT),
    ] {
        commands.spawn_playing((field, label(ui, "", Vec2::new(x, y), size, tint)));
    }
}

fn description(role: Role) -> &'static str {
    match role {
        Role::Medic => "Restore 2 HP",
        Role::Scout => "Evade guards",
        Role::Tech => "Bypass cameras",
        Role::Enforcer => "Block one hit",
    }
}

fn status(kit: &Gear, at: Vec2, job: &Job) -> String {
    if job.finished() || kit.health.is_dead() {
        return String::new();
    }
    if room_at(at) == BAY {
        return "Support available outside".into();
    }
    kit.effects
        .iter()
        .map(|effect| {
            let label = match effect.kind() {
                Role::Scout => "HIDDEN",
                Role::Tech => "CAMERA LOOP",
                Role::Enforcer => "ARMOR",
                Role::Medic => "HEAL",
            };
            format!("{label} {}s", effect.ticks_left().div_ceil(64))
        })
        .collect::<Vec<_>>()
        .join("    ")
}

pub(super) fn update(
    keys: KeyNames,
    level: Single<(&Floor, &Job)>,
    local: Single<(&Runner, &Gear, &Loadout), With<Controlled>>,
    crew: Query<(&Runner, &Gear, &Loadout)>,
    mut badges: Query<(&Badge, &mut Visibility)>,
    mut fields: Query<(&Field, &mut Text2d, &mut TextColor)>,
) {
    let (floor, job) = *level;
    let (runner, kit, loadout) = *local;
    for (badge, mut visibility) in &mut badges {
        let active = match badge {
            Badge::Role(role) => *role == loadout.role,
            Badge::Item(item) => *item == loadout.accessory,
        };
        visibility.set_if_neq(if active { Visibility::Inherited } else { Visibility::Hidden });
    }
    let role = loadout.role;
    let ability = loadout.ability;
    let (name, bonus) = match loadout.accessory {
        Accessory::Battery => ("BATTERY", "+1 support charge"),
        Accessory::Loader => ("SPEED LOADER", "0.75s reload"),
        Accessory::Pouch => ("AMMO POUCH", "+1 spare magazine"),
    };
    for (field, mut text, mut tint) in &mut fields {
        let value = match field {
            Field::Role => {
                tint.set_if_neq(TextColor(ink(color(role))));
                if !loadout.locked {
                    format!("[{}]   {}", keys.name("Change role"), role.name())
                } else {
                    format!("{}    {}/{}", role.name(), ability.charges(), ability.capacity())
                }
            }
            Field::Action => {
                let action = description(role);
                if !loadout.locked {
                    let duration =
                        if role.duration() > 0 { format!("  {}s", role.duration() / 64) } else { String::new() };
                    format!("{action}{duration}   /   Crew")
                } else if job.finished() || kit.health.is_dead() || room_at(runner.at) == BAY {
                    action.into()
                } else if ability.is_empty() {
                    "No charges left".into()
                } else if !ability.ready() {
                    format!("Ready in {}s", ability.remaining().div_ceil(64))
                } else {
                    let walls = floor.walls(job.stage);
                    let count = crew
                        .iter()
                        .filter(|(other, gear, _)| gear.benefits(role) && in_support_range(runner.at, other.at, &walls))
                        .count();
                    if count == 0 {
                        let why = if role == Role::Medic { "No injuries in reach" } else { "Crew covered" };
                        format!("[{}]  {why}", keys.name("Support"))
                    } else {
                        format!("[{}]  {action}   /   x{count}", keys.name("Support"))
                    }
                }
            }
            Field::Gear if !loadout.locked => format!("[{}]   {name}", keys.name("Change gear")),
            Field::Gear => name.into(),
            Field::Bonus => bonus.into(),
            Field::Status if !loadout.locked && !job.finished() && crew.iter().len() > 1 => {
                let mut roles: Vec<_> = crew.iter().map(|(r, _, l)| (r.slot, l.role.name())).collect();
                roles.sort_unstable();
                roles.into_iter().map(|(slot, name)| format!("P{} {name}", slot + 1)).collect::<Vec<_>>().join("    ")
            }
            Field::Status if !loadout.locked && !job.finished() => {
                format!("[{}]   Support nearby crew    /    {} uses", keys.name("Support"), ability.charges())
            }
            Field::Status => status(kit, runner.at, job),
        };
        if text.0 != value {
            text.0 = value;
        }
    }
}
