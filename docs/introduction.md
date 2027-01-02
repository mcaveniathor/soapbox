# The Soapbox Book

Soapbox takes a Bevy game from its first menu to a match on a dedicated
server. You still write Bevy systems. The useful question, especially once
there's a second player, is **which copy of the game should run each system?**

[Play the example games](https://mcaveniathor.github.io/soapbox/#games) with a keyboard and mouse.

In [Relay](start.md) you'll steer a square across a track. Each crossing
scores a point and changes the direction you need to go. You'll see why
movement can respond immediately, why the host awards the point and how to
test both without opening a window.

| If you already have a project | Start here |
| --- | --- |
| Keep your own plugins and add menus | [Adopt Soapbox](start.md#add-soapbox-to-a-bevy-app) |
| Save an option or let players change keys | [Settings](menus.md) and [controls](controls.md) |
| Make a level look and sound right | [Cameras and lighting](scene.md) and [sound](feedback.md) |
| Take a solo game online | [Prediction and authority](multiplayer.md), then [follow a shot through Arena](shots.md) |
| Give players something to carry or trade | [Items](items.md), [stockpiles](resources.md) and [trades](economy.md) |
| Try the example games | [Gameplay in four games](gameplay.md) |
| Prepare a build | [Desktop and Steam](shipping.md) or [servers and browsers](servers.md) |
| Work with a coding agent | [Agent guide](agents.md) |

## Versions and reference

The tutorial and release examples use [Soapbox 0.4.0](https://github.com/mcaveniathor/soapbox/tree/v0.4.0)
with Bevy 0.20.1. You should be comfortable reading Rust functions and Bevy
queries. The [feature guide](features.md) explains which dependencies to turn on.

Use the [0.4.0 API reference](https://docs.rs/soapbox/0.4.0/soapbox/) for exact
signatures. The same site as this book also hosts the repository build of
[soapbox](soapbox/index.html) and [soapbox-build](soapbox_build/index.html).
Those can differ from the release. To read a complete game, open
[Arena at the release tag](https://github.com/mcaveniathor/soapbox/tree/v0.4.0/examples/arena).
