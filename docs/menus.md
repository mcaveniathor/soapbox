# Menus and saved settings

A player who changes the speed of Relay's spinning square expects two things.
The square should change immediately and the choice should survive a restart.
The rules for crossing a gate should stay the same for everyone.

## Add a page

In Relay's `main.rs`, insert this call on the app after `.build()` and
before `.run()`. It adds a button above Settings.

```rust
.add_menu_item(MenuItem::run("How to play", |commands| {
    commands.show_notice("Relay", "Reach the right gate, then the left. Keep alternating.");
}))
```

Use `add_pause_item` to offer help during a match. A notice is enough
for a sentence. Use `MenuItem::page` to lay out children yourself or a
`LivePage` for choices that change while the page is open, such as a list
of available levels. `commands.menu_back()` returns one page.
`commands.close_pause_menu()` resumes play from the pause menu.

To change the built-in buttons, edit `soapbox::client::MenuItems` before
the page opens. Verify that a player using only a gamepad can reach the
new button, open it and back out to the same selection.

## Declare a preference once

Relay already has a `GameplaySettings` group. To add a separate group,
put this next to it in `main.rs`.

```rust
settings! {
    struct HudSettings {
        show_score: bool = true => toggle("Show score"),
        size: f32 = 22.0 => slider("Score size", 14.0..=36.0, 2.0)
            .help("Height of the score text."),
        last_page: u32 = 0,
    }
}
```

Add `.settings::<HudSettings>()` **before** `.build()`. Add
`.add_settings_rows(Tab::new("Gameplay"), HudSettings::rows())` **after**
it. The first call arranges loading from disk. The second puts the two
visible fields on the Gameplay tab. The game can update `last_page` in
code and save it with the group without giving it a menu row.

A row alone doesn't change the scene. In `scene.rs`, add this system to
the tuple that contains `show_score`. It also handles a label created
after the settings were loaded.

```rust
fn style_score(
    settings: Res<crate::HudSettings>,
    mut labels: Query<(&mut Visibility, &mut TextFont), With<Score>>,
) {
    let size = if settings.size.is_finite() { settings.size.clamp(14.0, 36.0) } else { 22.0 };
    for (mut visible, mut font) in &mut labels {
        visible.set_if_neq(if settings.show_score { Visibility::Inherited } else { Visibility::Hidden });
        font.font_size = bevy::text::FontSize::Px(size);
    }
}
```

The file can be edited by hand. Check values as you use them even if
the slider has limits. Look for `settings.toml` under the game ID in
`~/.config` on Linux, `~/Library/Preferences` on macOS or `%LocalAppData%`
on Windows. Test with a separate game ID if you need to try a broken file.

## Match the rest of the game

Choose a `Theme` with `Game::theme` before startup. For a live change,
update `Ui::theme`. Use `Ui::style` for your own interface and
`Theme::restyle` for individual menu parts. For a picture or other custom
decoration, find the entity by `soapbox::client::MenuPart`.

From a Soapbox checkout run `cargo run -p soapbox --example looks -F 2d`
to compare three themes. Check long labels and focus outlines as well as
the idle menu.
