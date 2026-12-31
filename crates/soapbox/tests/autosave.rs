//! A score game that has no inventory, controls or network requirements.
#![cfg(all(feature = "save-games", feature = "playtest"))]

use serde::{Deserialize, Serialize};
use soapbox::playtest::Playtest;
use soapbox::prelude::*;

#[derive(Serialize, Deserialize, Debug, PartialEq)]
struct Score(u32);

impl SaveGame for Score {
    const VERSION: u32 = 1;
}

#[derive(Resource, Default)]
struct Round {
    score: u32,
    captures: usize,
    failures: Vec<u32>,
}

fn game(dir: &tempfile::TempDir) -> Playtest {
    Playtest::new(Game::new("score", "Score", "1"), |app| {
        app.insert_resource(SaveGames::in_dir(dir.path()))
            .init_resource::<Round>()
            .add_autosave(7, |mut round: ResMut<Round>| {
                round.captures += 1;
                match round.score {
                    0 => Ok(None),
                    1..=100 => Ok(Some(Score(round.score))),
                    _ => Err(SaveError::Invalid("Score exceeds 100".into())),
                }
            })
            .add_observer(|failure: On<AutosaveFailed>, mut round: ResMut<Round>| {
                round.failures.push(failure.slot);
            });
    })
}

#[test]
fn several_actions_and_a_timer_in_one_frame_capture_once() {
    let dir = tempfile::tempdir().unwrap();
    let mut play = game(&dir);
    play.start();
    play.world_mut().insert_resource(AutosaveSettings { trigger: AutosaveTrigger::Both, seconds: 5 });
    play.ticks(319);
    for score in [10, 20, 30] {
        play.world_mut().resource_mut::<Round>().score = score;
        play.world_mut().write_message(AutosaveRequested);
    }
    play.ticks(1);
    assert_eq!(play.world().resource::<Round>().captures, 1);
    assert_eq!(play.world().resource::<SaveGames>().load::<Score>(7).unwrap(), Score(30));
    play.ticks(320);
    assert_eq!(play.world().resource::<Round>().captures, 2);
}

#[test]
fn skipped_and_failed_captures_preserve_the_last_score() {
    let dir = tempfile::tempdir().unwrap();
    let mut play = game(&dir);
    play.start();
    for score in [42, 0, 101] {
        play.world_mut().resource_mut::<Round>().score = score;
        play.world_mut().write_message(AutosaveRequested);
        play.ticks(1);
        assert_eq!(play.world().resource::<SaveGames>().load::<Score>(7).unwrap(), Score(42));
    }
    assert_eq!(play.world().resource::<Round>().failures, [7]);
}

#[test]
fn ignored_requests_do_not_carry_into_play_or_survive_reenabling() {
    let dir = tempfile::tempdir().unwrap();
    let mut play = game(&dir);
    play.world_mut().write_message(AutosaveRequested);
    play.ticks(1);
    play.start();
    play.world_mut().resource_mut::<AutosaveSettings>().trigger = AutosaveTrigger::Off;
    play.world_mut().write_message(AutosaveRequested);
    play.ticks(1);
    play.world_mut().resource_mut::<AutosaveSettings>().trigger = AutosaveTrigger::Actions;
    play.ticks(1);
    assert_eq!(play.world().resource::<Round>().captures, 0);
}
