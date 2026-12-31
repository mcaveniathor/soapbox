#[test]
fn staying_beyond_a_gate_only_scores_once() {
    let mut play = play();
    play.input(Steer(Vec2::X));
    play.ticks(79);
    assert_eq!(play.one::<rules::Runs>().0, 0);
    play.ticks(1);
    assert_eq!(play.one::<rules::Runs>().0, 1);
    play.ticks(64);
    assert_eq!(play.one::<rules::Runs>().0, 1);
    play.input(Steer(Vec2::NEG_X));
    play.ticks(192);
    assert_eq!(play.one::<rules::Runs>().0, 2);
}

#[test]
fn both_players_see_the_guests_run() {
    let game = || Game::new(rules::ID, rules::TITLE, rules::VERSION);
    let mut online = Playtest::online(2, game, rules::plugin);
    online.start();
    online[1].input(Steer(Vec2::X));
    online.until("both see one run", 8.0, |copies| {
        copies.iter_mut().enumerate().all(|(player, copy)| {
            let mut scores: Vec<_> = copy.all::<rules::Runs>().iter().map(|runs| runs.0).collect();
            scores.sort_unstable();
            scores == [0, 1] && copy.mine::<rules::Runs>().is_some_and(|runs| runs.0 == player as u32)
        })
    });
}
