//! Four copies of the game, each played by the computer, over this
//! computer's own network.
#![cfg(feature = "direct-connect")]

use arena::rules::{Fighter, Points};
use arena::{ID, VERSION, bot, rules};
use soapbox::playtest::Playtest;
use soapbox::prelude::*;

/// Everyone's name, place and points, in order.
fn state(app: &mut Playtest) -> Vec<(String, Vec2, u32)> {
    let mut fighters = app.world_mut().query::<(&Fighter, &Position, &Points)>();
    let mut all: Vec<_> = fighters.iter(app.world()).map(|(f, at, p)| (f.name.clone(), at.0, p.0)).collect();
    all.sort_by(|a, b| a.0.cmp(&b.0));
    all
}

#[test]
fn four_bots_fight() {
    let game = || Game::new(ID, "Arena", VERSION);
    let mut online = Playtest::online(4, game, |app| {
        app.add_plugins((rules::plugin, bot::plugin));
    });
    online.start();
    online.run(1.0);
    let before = state(&mut online[0]);
    assert_eq!(
        before.iter().map(|f| f.0.as_str()).collect::<Vec<_>>(),
        ["Player 0", "Player 1", "Player 2", "Player 3"]
    );
    online.run(10.0);
    let after = state(&mut online[0]);
    for (then, now) in before.iter().zip(&after) {
        assert!(then.1.distance(now.1) > 1.0, "{} never moved", now.0);
        assert!(now.1.abs().cmple(rules::ARENA).all(), "{} left the arena: {}", now.0, now.1);
    }
    assert!(after.iter().map(|f| f.2).sum::<u32>() > 0, "nobody was hit: {after:?}");
    // Whoever just went down is somewhere else for a moment.
    let mut agreed = [false; 4];
    for _ in 0..10 {
        online.run(0.1);
        let all: Vec<_> = online.copies().iter_mut().map(state).collect();
        for (i, agreed) in agreed.iter_mut().enumerate() {
            *agreed |= all.iter().all(|seen| seen[i].1.distance(all[0][i].1) < 60.0);
        }
    }
    assert_eq!(agreed, [true; 4], "everyone sees everyone in the same place");
}
