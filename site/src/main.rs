//! Generate a static front page alongside the book's existing chapter URLs.
use std::{env, fs, path::Path};
use stucco::{Delivery, Meta, prelude::*, theme::Scheme};

const REPO: &str = "https://github.com/mcaveniathor/soapbox";
struct Game {
    id: &'static str,
    name: &'static str,
    genre: &'static str,
    about: &'static str,
    keys: &'static str,
}

const GAMES: [Game; 5] = [
    Game {
        id: "town",
        name: "Alder Bay",
        genre: "City builder",
        about: "Grow a coastal town. Lay roads, connect sawmills and earn a charter before upkeep eats into your budget.",
        keys: "Click to build · Right-click to select Remove",
    },
    Game {
        id: "night-shift",
        name: "Night Shift",
        genre: "Stealth",
        about: "Slip past patrols and carry two bags out of the vault. A quiet getaway earns an extra $5,000.",
        keys: "WASD move · Shift sneak · E use · F whistle",
    },
    Game {
        id: "salvage",
        name: "Drift Salvage",
        genre: "Space repair",
        about: "Recover scrap, trade for a patch and repair the relay. Watch your air near the leaking deck.",
        keys: "WASD fly · E use · Q drop",
    },
    Game {
        id: "arena",
        name: "Arena",
        genre: "Survival",
        about: "Dodge six waves of falling fire. For a change of pace, try holding the center in domination mode.",
        keys: "WASD move · Avoid the red squares",
    },
    Game {
        id: "outfitter",
        name: "Summit Supply",
        genre: "Inventory puzzle",
        about: "Pack three expeditions under a six-kilo limit. Split supplies, cut bandages and trade with the guild.",
        keys: "Shift-click transfer · Right-click split",
    },
];

fn link(text: &str, href: &str) -> el::Element<'static> {
    el::a().href(href.to_owned()).text(text)
}

fn brand() -> el::Element<'static> {
    el::a().class("brand").href("./").child(el::img().src("art/box.svg").attr("alt", "")).text("Soapbox")
}

fn game_card(game: &Game, root: &Path) -> el::Element<'static> {
    let Game { id, name, genre, about, keys } = *game;
    let url = format!("play/{id}/");
    let dir = root.join(&url);
    let bytes = fs::metadata(dir.join("game.bin")).expect("package the games before building the gallery").len();
    assert!(dir.join("index.html").is_file() && dir.join("game.js").is_file());
    let shot = format!("art/{id}.png");
    assert!(root.join(&shot).is_file(), "missing {shot}");
    let action = el::a()
        .class("launch")
        .href(url.clone())
        .aria("label", format!("Play {name}"))
        .child(el::img().src(shot).attr("alt", "").attr("loading", "lazy"))
        .child(el::span().class("play-icon").text("▶"));
    let mut body = el::div()
        .class("details")
        .child(
            el::div()
                .class("meta")
                .child(el::span().text(genre))
                .child(el::span().text(format!("{:.1} MiB", bytes as f64 / 1048576.))),
        )
        .child(Heading::new(3, name))
        .child(Text::new(about))
        .child(el::p().class("keys").text(keys));
    if id == "arena" {
        body = body.child(link("Play domination →", "play/arena/?mode=domination").class("alt"))
    }
    el::article().child(action).child(body).child(
        el::div()
            .class("foot")
            .child(link("▶  Play", &url))
            .child(link("Source ↗", &format!("{REPO}/tree/main/examples/{id}"))),
    )
}

fn home(root: &Path) -> String {
    let bundle = Bundle::new(Preset::Slate);
    let nav = el::nav()
        .class("wrap")
        .child(brand())
        .child(link("Games", "#games"))
        .child(link("Book", "introduction.html"))
        .child(link("API", "soapbox/"))
        .child(link("GitHub ↗", REPO).class("repo"));
    let hero = el::section().class("hero").child(
        el::div()
            .class("wrap")
            .child(el::div().class("eyebrow").text("Rust  /  Bevy 0.20"))
            .child(Heading::new(1, "Soapbox"))
            .child(Text::new(
                "A toolkit for Bevy games. Add menus, saves, combat and multiplayer while keeping your own game rules.",
            ))
            .child(
                el::div()
                    .class("actions")
                    .child(ButtonLink::new("▶   Play the games", "#games"))
                    .child(ButtonLink::new("Start building  →", "start.html")),
            ),
    );
    let games = el::section()
        .id("games")
        .class("wrap")
        .child(el::div().class("eyebrow").text("Playable examples"))
        .child(Heading::new(2, "Try it in your browser"))
        .child(Text::new("Five solo games. Pick one to download it. Use a keyboard and mouse in a WebGL2 browser."))
        .child(el::div().class("cards").children(GAMES.iter().map(|g| game_card(g, root))));
    let learn = el::section()
        .class("learn wrap")
        .child(el::div().class("eyebrow").text("Under the hood"))
        .child(Heading::new(2, "Build your own game"))
        .child(
            el::div().class("guides").children(
                [
                    ("Start a project", "Generate a game or add Soapbox to a Bevy app.", "start.html"),
                    ("Explore the rules", "Follow a repair, a revive or a capture tick by tick.", "gameplay.html"),
                    ("Browse the API", "Look up the traits, systems and feature flags.", "soapbox/"),
                ]
                .map(|(title, desc, url)| {
                    el::a().href(url).child(el::strong().text(format!("{title}  →"))).child(Text::new(desc))
                }),
            ),
        );
    let footer = el::footer()
        .class("wrap")
        .child(brand())
        .child(link("Made with Stucco ↗", "https://github.com/mcaveniathor/stucco"))
        .child(link("GitHub ↗", REPO));
    let content = el::div()
        .class("site")
        .child(el::header().child(nav))
        .child(el::main().child(hero).child(games).child(learn))
        .child(footer);
    let description =
        "Play five open-source Rust games and learn how Soapbox adds gameplay, menus, saves and multiplayer to Bevy.";
    Page::new(&bundle, "Soapbox · A toolkit for Bevy games")
        .server_theme(Some(Scheme::Dark))
        .delivery(Delivery::Inline)
        .meta(Meta::description(description))
        .head((
            el::link().attr("rel", "icon").href("art/box.svg"),
            el::link().attr("rel", "stylesheet").href("art/site.css"),
        ))
        .body(content)
        .render()
}

fn main() -> std::io::Result<()> {
    let root = env::args_os().nth(1).expect("pass the built book directory");
    let root = Path::new(&root);
    assert!(root.join("introduction.html").is_file(), "run tools/docs.sh first");
    let assets = root.join("art");
    fs::create_dir_all(&assets)?;
    for entry in fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/assets"))? {
        let entry = entry?;
        fs::copy(entry.path(), assets.join(entry.file_name()))?;
    }
    fs::write(root.join("index.html"), home(root))
}
