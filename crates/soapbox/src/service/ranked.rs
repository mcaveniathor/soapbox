//! Ranked matches, on the servers that play them.

use std::path::{Path, PathBuf};
use std::time::Duration;

use bevy::platform::collections::HashMap;
use bevy::prelude::*;

use super::announce::Announce;
use super::api::{PlayerReport, Report};
use super::http::Answer;
use super::{RankedMatch, RankedResult, RankedStarts, Service};
use crate::multiplayer::{OnlyAccounts, Player, Refusal, send_away};

/// This server plays ranked matches and nothing else.
#[derive(Resource, Default)]
pub(crate) struct RankedServer {
    stage: Stage,
    /// How long each account has been away, without a break.
    away: HashMap<u64, Duration>,
    /// Matches that are over, so that late orders don't start them again.
    done: Vec<u64>,
    unsent: Vec<(Report, PathBuf)>,
    sending: Option<Answer<()>>,
    next: Duration,
}

#[derive(Default, PartialEq, Debug)]
enum Stage {
    #[default]
    Idle,
    /// Players are on their way. Holds for how long.
    Gathering(Duration),
    Playing,
    /// Everyone can look at the result for a moment.
    Over(Duration),
}

/// How long everyone has to arrive.
const ARRIVE_WITHIN: Duration = Duration::from_secs(60);
/// How long someone can be away and still come back.
const BACK_WITHIN: Duration = Duration::from_secs(120);
/// How long the result stays on the screen.
const LOOK: Duration = Duration::from_secs(8);
/// How often to try to send a result.
const SEND_EVERY: Duration = Duration::from_secs(10);
/// Where results wait until the service has them.
const FOLDER: &str = "results";

pub(crate) fn plugin(app: &mut App) {
    app.insert_resource(RankedServer { unsent: read_unsent(Path::new(FOLDER)), ..default() })
        .insert_resource(OnlyAccounts::default())
        .add_systems(Update, (attend, send_reports).chain());
}

/// Results from before the server was restarted.
fn read_unsent(folder: &Path) -> Vec<(Report, PathBuf)> {
    let files = std::fs::read_dir(folder).into_iter().flatten().filter_map(|f| Some(f.ok()?.path()));
    let read = |path: PathBuf| match serde_json::from_slice(&std::fs::read(&path).ok()?) {
        Ok(report) => Some((report, path)),
        Err(e) => {
            error!("Can't read the result in {}: {e}", path.display());
            None
        }
    };
    files.filter(|p| p.extension().is_some_and(|e| e == "json")).filter_map(read).collect()
}

/// The service has a match for us, or none.
pub(super) fn take_orders(world: &mut World, orders: Option<RankedMatch>) {
    let Some(orders) = orders else { return };
    let ranked = world.resource::<RankedServer>();
    if ranked.stage != Stage::Idle || ranked.done.contains(&orders.id) {
        return;
    }
    info!(
        "Ranked match {}: {}",
        orders.id,
        orders.players.iter().map(|p| p.name.as_str()).collect::<Vec<_>>().join(", ")
    );
    let mut ranked = world.resource_mut::<RankedServer>();
    ranked.stage = Stage::Gathering(default());
    ranked.away.clear();
    world.insert_resource(OnlyAccounts(orders.players.iter().map(|p| (p.account, p.steam_id)).collect()));
    world.insert_resource(orders);
}

/// Keep track of who is there, and act on it.
fn attend(
    ranked_match: Option<Res<RankedMatch>>,
    mut ranked: ResMut<RankedServer>,
    players: Query<&Player>,
    time: Res<Time<Real>>,
    mut commands: Commands,
) {
    let Some(ranked_match) = ranked_match else { return };
    let ranked = &mut *ranked;
    let here = |account: u64| players.iter().any(|p| p.account == Some(account));
    for player in &ranked_match.players {
        let away = ranked.away.entry(player.account).or_default();
        *away = if here(player.account) { default() } else { *away + time.delta() };
    }
    let away = |account: u64| ranked.away.get(&account).copied().unwrap_or_default();
    // Teams with anyone who is there, or may still come back.
    let teams_left = |within: Duration| {
        let mut teams: Vec<usize> =
            ranked_match.players.iter().filter(|p| away(p.account) <= within).map(|p| p.team).collect();
        teams.sort();
        teams.dedup();
        teams
    };
    match &mut ranked.stage {
        Stage::Idle => {}
        Stage::Gathering(so_far) => {
            *so_far += time.delta();
            if *so_far < ARRIVE_WITHIN && !ranked_match.players.iter().all(|p| here(p.account)) {
                return;
            }
            if teams_left(Duration::ZERO).len() < 2 {
                info!("Ranked match {} is called off: too few came", ranked_match.id);
                commands.queue(|world: &mut World| end(world, RankedResult::default()));
                return;
            }
            info!("Ranked match {} starts", ranked_match.id);
            ranked.stage = Stage::Playing;
            // Whoever isn't there by now can still come, but not for long.
            commands.trigger(RankedStarts);
        }
        Stage::Playing => {
            let left = teams_left(BACK_WITHIN);
            if left.len() < 2 {
                info!("Ranked match {} ends: the others left", ranked_match.id);
                let places = (0..ranked_match.teams()).map(|t| if left.contains(&t) { 1 } else { 2 }).collect();
                // If nobody is left, nobody won.
                let places = if left.is_empty() { Vec::new() } else { places };
                commands.queue(|world: &mut World| end(world, RankedResult { places, ..default() }));
            }
        }
        Stage::Over(left) => {
            *left = left.saturating_sub(time.delta());
            if left.is_zero() {
                ranked.stage = Stage::Idle;
                commands.queue(|world: &mut World| {
                    world.insert_resource(OnlyAccounts::default());
                    send_away(world, Refusal::Over);
                    world.remove_resource::<RankedMatch>();
                });
            }
        }
    }
}

/// Write the result down, and leave everyone a moment to see it.
pub(super) fn end(world: &mut World, result: RankedResult) {
    let Some(ranked_match) = world.get_resource::<RankedMatch>().cloned() else {
        return warn!("There is no ranked match to end");
    };
    let mut ranked = world.resource_mut::<RankedServer>();
    if !matches!(ranked.stage, Stage::Gathering(_) | Stage::Playing) {
        return;
    }
    let teams = ranked_match.teams();
    if !result.places.is_empty() && result.places.len() != teams {
        return error!("The result has {} places for {teams} teams", result.places.len());
    }
    // Before it started, everyone who isn't there never came.
    let patience = if ranked.stage == Stage::Playing { BACK_WITHIN } else { Duration::ZERO };
    let players = ranked_match.players.iter().map(|player| PlayerReport {
        account: player.account,
        left: ranked.away.get(&player.account).is_some_and(|away| *away > patience),
        stats: result.stats.get(&player.account).cloned().unwrap_or_default(),
    });
    let report = Report { id: ranked_match.id, places: result.places, players: players.collect() };
    let path = Path::new(FOLDER).join(format!("{}.json", report.id));
    // In a file first, so that it survives whatever happens next.
    let written = std::fs::create_dir_all(FOLDER)
        .and_then(|()| std::fs::write(&path, serde_json::to_vec_pretty(&report).unwrap_or_default()));
    if let Err(e) = written {
        error!("Can't write {}: {e}", path.display());
    }
    ranked.done.push(report.id);
    ranked.unsent.push((report, path));
    ranked.next = default();
    ranked.stage = Stage::Over(LOOK);
}

fn send_reports(
    mut ranked: ResMut<RankedServer>,
    service: Res<Service>,
    announce: Res<Announce>,
    time: Res<Time<Real>>,
) {
    let ranked = &mut *ranked;
    if let Some(answer) = ranked.sending.as_ref().and_then(Answer::take) {
        ranked.sending = None;
        let (report, path) = &ranked.unsent[0];
        match answer {
            Ok(()) => {
                info!("The service has the result of ranked match {}", report.id);
                let _ = std::fs::remove_file(path);
                ranked.unsent.remove(0);
                ranked.next = default();
            }
            Err(why) => warn!("The service doesn't have the result of ranked match {} yet: {why:?}", report.id),
        }
    }
    if ranked.sending.is_some() || time.elapsed() < ranked.next {
        return;
    }
    if let Some((report, _)) = ranked.unsent.first() {
        ranked.sending = Some(service.ask("server/report", &announce.key).post(report));
        ranked.next = time.elapsed() + SEND_EVERY;
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;

    #[test]
    fn a_result_survives_a_restart() {
        let folder = std::env::temp_dir().join(format!("soapbox-results-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let stats = BTreeMap::from([("kills".to_string(), 2)]);
        let report =
            Report { id: 4, places: vec![2, 1], players: vec![PlayerReport { account: 9, left: true, stats }] };
        std::fs::write(folder.join("4.json"), serde_json::to_vec(&report).unwrap()).unwrap();
        std::fs::write(folder.join("5.json"), "half of a").unwrap();
        let found = read_unsent(&folder);
        std::fs::remove_dir_all(&folder).unwrap();
        assert_eq!(found, [(report, folder.join("4.json"))]);
    }
}
