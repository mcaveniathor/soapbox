//! One-off messages between a player and the copy in charge.

use bevy::prelude::*;
use lightyear::connection::client_of::ClientOf;
use lightyear::connection::host::HostClient;
use lightyear::prelude::{
    AppChannelExt, AppMessageExt as _, Channel, ChannelMode, ChannelSettings, Message as NetMessage, MessageReceiver,
    MessageSender, MessageSystems, NetworkDirection, ReliableSettings,
};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use super::{Player, Session};

/// The channel for messages: they arrive once each, in order.
pub(super) struct Ordered;

pub(super) fn plugin(app: &mut App) {
    app.add_channel::<Ordered>(ChannelSettings {
        mode: ChannelMode::OrderedReliable(ReliableSettings::default()),
        ..default()
    })
    .add_direction(NetworkDirection::Bidirectional);
}

/// A message a player sent, read on the copy in charge.
#[derive(Message, Clone, Debug)]
pub struct FromPlayer<M: Send + Sync + 'static> {
    /// The sender's [`Player`] entity.
    pub player: Entity,
    /// What they sent. It comes from someone else's computer, so check it.
    pub message: M,
}

/// A message from the copy in charge.
#[derive(Message, Clone, Debug)]
pub struct FromServer<M: Send + Sync + 'static>(pub M);

/// Who gets a message.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum To {
    /// Every player.
    All,
    /// One player, by their [`Player`] entity.
    Player(Entity),
    /// Every player but one.
    AllExcept(Entity),
}

/// What is really sent, so that the same type can go both ways.
#[derive(Serialize, Deserialize)]
struct Up<M>(M);
#[derive(Serialize, Deserialize)]
struct Down<M>(M);

/// Register the messages a game sends. Every copy has to register the same
/// ones, in the same order.
///
/// State that lasts, such as a score, is better sent as a component: whoever
/// joins later gets it too.
pub trait AppMessageExt {
    /// Players can send this. The copy in charge reads it with
    /// `MessageReader<FromPlayer<M>>`.
    fn add_player_message<M: NetMessage + Serialize + DeserializeOwned + Clone>(&mut self) -> &mut Self;
    /// The copy in charge can send this. Players read it with
    /// `MessageReader<FromServer<M>>`.
    fn add_server_message<M: NetMessage + Serialize + DeserializeOwned + Clone>(&mut self) -> &mut Self;
}

impl AppMessageExt for App {
    fn add_player_message<M: NetMessage + Serialize + DeserializeOwned + Clone>(&mut self) -> &mut Self {
        self.register_message::<Up<M>>().add_direction(NetworkDirection::ClientToServer);
        self.add_message::<FromPlayer<M>>()
            .add_systems(PreUpdate, receive_from_players::<M>.after(MessageSystems::Receive))
    }

    fn add_server_message<M: NetMessage + Serialize + DeserializeOwned + Clone>(&mut self) -> &mut Self {
        self.register_message::<Down<M>>().add_direction(NetworkDirection::ServerToClient);
        self.add_message::<FromServer<M>>()
            .add_systems(PreUpdate, receive_from_server::<M>.after(MessageSystems::Receive))
    }
}

fn receive_from_players<M: NetMessage + Clone>(
    mut links: Query<(Entity, &mut MessageReceiver<Up<M>>), With<ClientOf>>,
    players: Query<(Entity, &Player)>,
    mut out: MessageWriter<FromPlayer<M>>,
) {
    for (link, mut receiver) in &mut links {
        let player = players.iter().find(|(_, p)| p.link == Some(link)).map(|(player, _)| player);
        for Up(message) in receiver.receive() {
            // Without a player, they haven't been let in.
            if let Some(player) = player {
                out.write(FromPlayer { player, message });
            }
        }
    }
}

fn receive_from_server<M: NetMessage + Clone>(
    mut links: Query<&mut MessageReceiver<Down<M>>, Without<ClientOf>>,
    mut out: MessageWriter<FromServer<M>>,
) {
    for mut receiver in &mut links {
        out.write_batch(receiver.receive().map(|Down(message)| FromServer(message)));
    }
}

/// Sending messages.
pub trait MessageCommands {
    /// Send to the copy in charge, which may be this one. Does nothing outside a match.
    fn send_to_server<M: NetMessage + Clone>(&mut self, message: M);
    /// Send to players, from the copy in charge.
    fn send_to<M: NetMessage + Clone>(&mut self, to: To, message: M);
}

impl MessageCommands for Commands<'_, '_> {
    fn send_to_server<M: NetMessage + Clone>(&mut self, message: M) {
        self.queue(move |world: &mut World| up::<Ordered, _>(world, message));
    }

    fn send_to<M: NetMessage + Clone>(&mut self, to: To, message: M) {
        self.queue(move |world: &mut World| down::<Ordered, _>(world, to, message));
    }
}

/// Send to the copy in charge over a channel.
pub(super) fn up<C: Channel, M: NetMessage + Clone>(world: &mut World, message: M) {
    if world.resource::<Session>().in_charge() {
        let mut me = world.query::<(Entity, &Player)>();
        let link = world.query_filtered::<Entity, With<HostClient>>().iter(world).next();
        if let Some((player, _)) = me.iter(world).find(|(_, p)| link.is_some() && p.link == link) {
            world.write_message(FromPlayer { player, message });
        }
    } else {
        let mut link = world.query_filtered::<&mut MessageSender<Up<M>>, Without<ClientOf>>();
        if let Ok(mut sender) = link.single_mut(world) {
            sender.send::<C>(Up(message));
        }
    }
}

/// Send to players over a channel.
pub(super) fn down<C: Channel, M: NetMessage + Clone>(world: &mut World, to: To, message: M) {
    if !world.resource::<Session>().in_charge() {
        warn!("Only the copy in charge can send to players");
        return;
    }
    let mut players = world.query::<(Entity, &Player)>();
    let links: Vec<Entity> = players
        .iter(world)
        .filter(|(player, _)| match to {
            To::All => true,
            To::Player(p) => p == *player,
            To::AllExcept(p) => p != *player,
        })
        .filter_map(|(_, p)| p.link)
        .collect();
    for link in links {
        let Ok(mut link) = world.get_entity_mut(link) else { continue };
        if link.contains::<HostClient>() {
            world.write_message(FromServer(message.clone()));
        } else if let Some(mut sender) = link.get_mut::<MessageSender<Down<M>>>() {
            sender.send::<C>(Down(message.clone()));
        }
    }
}
