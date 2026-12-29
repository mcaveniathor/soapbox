//! A server tells the service that it is there.

use std::time::Duration;

use bevy::prelude::*;

use super::Service;
use super::api::{Announcement, Orders, Reach};
use super::http::Answer;
use super::ranked::{RankedServer, take_orders};
use crate::GameInfo;
use crate::multiplayer::{MultiplayerSettings, Player};

/// What there is to announce, and the key that says this is one of your servers.
#[derive(Resource)]
pub(crate) struct Announce {
    pub id: u64,
    pub name: String,
    pub key: String,
    pub reach: Reach,
    pub answer: Option<Answer<Orders>>,
    /// Whether the last announcement arrived, once there was one.
    pub heard: Option<bool>,
}

/// The service forgets a server it hasn't heard from in three times this long.
pub(crate) const EVERY: Duration = Duration::from_secs(4);
/// Servers for ranked matches ask more often, because players are waiting for them.
const EVERY_RANKED: Duration = Duration::from_secs(1);

pub(crate) fn plugin(app: &mut App) {
    app.add_systems(Update, announce);
}

fn announce(
    mut announce: ResMut<Announce>,
    service: Res<Service>,
    settings: Res<MultiplayerSettings>,
    players: Query<(), With<Player>>,
    game: Res<GameInfo>,
    time: Res<Time<Real>>,
    ranked: Option<Res<RankedServer>>,
    mut commands: Commands,
    mut next: Local<Duration>,
) {
    if let Some(answer) = announce.answer.as_ref().and_then(Answer::take) {
        announce.answer = None;
        let heard = answer.is_ok();
        if let Ok(orders) = &answer {
            let ranked = orders.ranked.clone();
            commands.queue(move |world: &mut World| {
                if world.contains_resource::<RankedServer>() {
                    take_orders(world, ranked);
                }
            });
        }
        // Once is enough, or it fills the log.
        if announce.heard.replace(heard) != Some(heard) {
            match answer {
                Ok(_) => info!("The service at {} lists this server", service.url),
                Err(why) => error!("The service at {} doesn't list this server: {why:?}", service.url),
            }
        }
    }
    let now = time.elapsed();
    if announce.answer.is_some() || now < *next || announce.reach == Reach::Steam(0) {
        return;
    }
    *next = now + if ranked.is_some() { EVERY_RANKED } else { EVERY };
    let message = Announcement {
        id: announce.id,
        name: announce.name.clone(),
        version: game.online_version.clone(),
        players: players.iter().len(),
        max_players: settings.max_players,
        password: !settings.password.is_empty(),
        reach: announce.reach.clone(),
        ranked: ranked.is_some(),
    };
    announce.answer = Some(service.ask("server/announce", &announce.key).post(&message));
}
