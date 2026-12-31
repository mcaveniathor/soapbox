//! The ways a match can be reached.
// With none of them turned on, nobody can be.
#![cfg_attr(not(any(feature = "steam", udp)), allow(unreachable_code))]

#[cfg(udp)]
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr};

use std::time::Duration;

use bevy::prelude::*;
use lightyear::prelude::server::{Start, Started};
use lightyear::prelude::*;

use super::players::Refusal;
use super::session::{HostOn, JoinTo, MultiplayerSettings};

/// A worse network, for testing. It counts for what this copy receives, so
/// set it on both sides.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct BadNetwork {
    /// How long everything takes to arrive.
    pub delay: Duration,
    /// How much earlier or later than that some of it arrives.
    pub jitter: Duration,
    /// The share of packets that never arrives, from 0 to 1.
    pub loss: f32,
}

fn conditioner(world: &World) -> Option<RecvLinkConditioner> {
    world.resource::<MultiplayerSettings>().bad_network.map(|bad| {
        RecvLinkConditioner::new(LinkConditionerConfig {
            incoming_latency: bad.delay,
            incoming_jitter: bad.jitter,
            good_loss: bad.loss,
            bad_loss: bad.loss,
            good_to_bad: 0.0,
            bad_to_good: 1.0,
        })
    })
}

/// One side of a connection that is no longer in use, and how many frames it
/// has had to tell the other side.
#[derive(Component, Default)]
pub(super) struct Closing(u8);

pub(super) fn close(mut ends: Query<(Entity, &mut Closing)>, mut commands: Commands) {
    for (end, mut closing) in &mut ends {
        closing.0 += 1;
        if closing.0 > 3 {
            commands.entity(end).try_despawn();
        }
    }
}

/// What passes for this server are written with. Without one, anyone with the
/// game can write their own.
#[cfg(feature = "service")]
#[derive(Resource)]
#[cfg_attr(not(feature = "dedicated-server"), allow(dead_code))]
pub(crate) struct PassKey(pub crate::service::api::Key);

/// How a server proves to browsers who it is.
#[cfg(all(feature = "web", feature = "dedicated-server"))]
#[derive(Resource)]
pub(crate) struct WebIdentity(pub Identity);

#[cfg(udp)]
fn netcode_server(world: &World) -> lightyear::prelude::server::NetcodeServer {
    #[cfg(feature = "service")]
    let private_key = world.get_resource::<PassKey>().map(|k| k.0).unwrap_or_default();
    #[cfg(not(feature = "service"))]
    let private_key = [0; 32];
    lightyear::prelude::server::NetcodeServer::new(lightyear::prelude::server::NetcodeConfig {
        protocol_id: protocol_id(&world.resource::<crate::GameInfo>().id),
        private_key,
        // Players have to get through to be told that the match is full.
        max_clients: 256,
        // The address they typed is rarely the one this is bound to.
        server_addr_check: false,
        ..default()
    })
}

/// Tells apart what a program listens for on Steam. This library uses one.
#[cfg(feature = "steam")]
const STEAM_PORT: i32 = 0;

/// Start listening. Returns the server's entity.
pub(super) fn open(world: &mut World, on: HostOn) -> Result<Entity, Refusal> {
    let conditioner = conditioner(world);
    let server = world.spawn((Server, Endpoint::new(conditioner))).id();
    match on {
        HostOn::Nothing => {
            // Nothing to wait for.
            world.entity_mut(server).insert(Started);
            world.flush();
            return Ok(server);
        }
        #[cfg(udp)]
        HostOn::Port(port) => {
            // Returning to the menu can take fewer frames than closing the old
            // socket. It has already sent its goodbye in PostUpdate.
            use lightyear::prelude::server::ServerUdpIo;
            let mut closing = world.query_filtered::<(Entity, &LocalAddr), (With<Closing>, With<ServerUdpIo>)>();
            if let Some((old, _)) = closing.iter(world).find(|(_, addr)| addr.0.port() == port) {
                world.despawn(old);
            }
            // Find out now whether it's free. Lightyear only logs it.
            let address = SocketAddr::new(Ipv4Addr::UNSPECIFIED.into(), port);
            if let Err(e) = std::net::UdpSocket::bind(address) {
                world.despawn(server);
                return Err(Refusal::Other(format!("Can't use port {port}: {e}.")));
            }
            let netcode = netcode_server(world);
            world.entity_mut(server).insert((netcode, LocalAddr(address), ServerUdpIo));
        }
        #[cfg(all(feature = "web", feature = "dedicated-server"))]
        HostOn::Web(port) => {
            let Some(identity) = world.get_resource::<WebIdentity>() else {
                world.despawn(server);
                return Err(Refusal::Other("Browsers need a certificate to join.".into()));
            };
            let certificate = identity.0.clone_identity();
            let netcode = netcode_server(world);
            world.entity_mut(server).insert((
                netcode,
                LocalAddr(SocketAddr::new(Ipv4Addr::UNSPECIFIED.into(), port)),
                lightyear::prelude::server::WebTransportEndpoint { certificate },
            ));
        }
        #[cfg(not(udp))]
        HostOn::Port(_) => {
            world.despawn(server);
            return Err(Refusal::Other("This game can't be joined by address.".into()));
        }
        #[cfg(feature = "steam")]
        _ => {
            let ready = world.contains_resource::<SteamworksSockets>();
            if let (false, Err(why)) = (ready, super::steam::needs_steam(world)) {
                world.despawn(server);
                return Err(why);
            }
            world.entity_mut(server).insert(lightyear::prelude::server::SteamEndpoint {
                target: lightyear::prelude::server::ListenTarget::Peer { virtual_port: STEAM_PORT },
                config: SessionConfig::default(),
            });
        }
    }
    world.trigger(Start { entity: server });
    world.flush();
    Ok(server)
}

/// This computer's address on its own network and the port, for others to type in.
pub(super) fn reached_at(on: HostOn) -> String {
    #[cfg(udp)]
    if let HostOn::Port(port) = on {
        // Nothing is sent. The system only picks the address it would send from.
        let ours = std::net::UdpSocket::bind("0.0.0.0:0").and_then(|socket| {
            socket.connect("192.0.2.1:9")?;
            socket.local_addr()
        });
        return ours.map(|address| format!("{}:{port}", address.ip())).unwrap_or_default();
    }
    let _ = on;
    String::new()
}

/// The address someone typed: a number or a name, with or without a port.
#[cfg(all(udp, feature = "client"))]
pub(super) fn resolve(text: &str, port: u16) -> Result<SocketAddr, String> {
    use std::net::{IpAddr, ToSocketAddrs};
    let text = text.trim();
    if text.is_empty() {
        return Err("Enter the address of a match first.".into());
    }
    if let Ok(ip) = text.parse::<IpAddr>() {
        return Ok(SocketAddr::new(ip, port));
    }
    let found = if text.contains(':') { text.to_socket_addrs() } else { (text, port).to_socket_addrs() };
    // Hosts listen on IPv4.
    let found: Vec<SocketAddr> = found.map(Iterator::collect).unwrap_or_default();
    let v4 = found.iter().find(|a| a.is_ipv4()).or(found.first());
    v4.copied().ok_or_else(|| format!("There is no address called {text}."))
}

/// Get ready to connect. Returns the client's entity.
pub(super) fn connect(world: &mut World, to: JoinTo) -> Result<Entity, Refusal> {
    let conditioner = conditioner(world);
    let client = world.spawn(Link::default().with_conditioner(conditioner)).id();
    match to {
        #[cfg(udp)]
        JoinTo::Address(address) => {
            use lightyear::prelude::client::{NetcodeClient, NetcodeConfig};
            let auth = Authentication::Manual {
                server_addr: address,
                client_id: random_id(),
                // Not a secret: anyone with the game has it. Passwords and Steam keep people out.
                private_key: [0; 32],
                protocol_id: protocol_id(&world.resource::<crate::GameInfo>().id),
            };
            let config = NetcodeConfig { client_timeout_secs: 5, token_expire_secs: -1, ..default() };
            let netcode = NetcodeClient::new(auth, config).map_err(|e| Refusal::Other(e.to_string()))?;
            let any = if address.is_ipv4() { Ipv4Addr::UNSPECIFIED.into() } else { Ipv6Addr::UNSPECIFIED.into() };
            world.entity_mut(client).insert((
                netcode,
                LocalAddr(SocketAddr::new(any, 0)),
                PeerAddr(address),
                UdpIo::default(),
            ));
        }
        #[cfg(not(udp))]
        JoinTo::Address(_) => {
            world.despawn(client);
            return Err(Refusal::Other("This game can't join by address.".into()));
        }
        #[cfg(feature = "steam")]
        JoinTo::Steam(id) => {
            if let Err(why) = super::steam::needs_steam(world) {
                world.despawn(client);
                return Err(why);
            }
            world.entity_mut(client).insert(lightyear::prelude::client::SteamClientIo {
                target: lightyear::prelude::client::ConnectTarget::Peer {
                    steam_id: SteamId::from_raw(id),
                    virtual_port: STEAM_PORT,
                },
                config: SessionConfig::default(),
            });
        }
        #[cfg(feature = "steam")]
        JoinTo::Lobby(_) => {
            world.despawn(client);
            return Err(Refusal::Other("Enter the lobby first.".into()));
        }
        #[cfg(feature = "service")]
        JoinTo::Listed(_) => {
            world.despawn(client);
            return Err(Refusal::Other("Get a pass first.".into()));
        }
    }
    Ok(client)
}

/// Get ready to connect to a server that the service wrote a pass for.
#[cfg(feature = "service")]
pub(super) fn connect_with_pass(world: &mut World, pass: crate::service::api::Pass) -> Result<Entity, Refusal> {
    use crate::service::api::{Pass, from_hex};
    use lightyear::netcode::ConnectToken;
    use lightyear::prelude::client::{NetcodeClient, NetcodeConfig};

    let Pass::Token { token, web } = pass else {
        return Err(Refusal::Other("This server is on Steam, which this version of the game doesn't use.".into()));
    };
    let token = from_hex(&token).and_then(|bytes| ConnectToken::try_from_bytes(&bytes).ok());
    let token = token.ok_or(Refusal::Other("Can't read the pass for this server.".into()))?;
    let config = NetcodeConfig { client_timeout_secs: 5, ..default() };
    let netcode =
        NetcodeClient::new(Authentication::Token(token), config).map_err(|e| Refusal::Other(e.to_string()))?;
    let link = Link::default().with_conditioner(conditioner(world));
    match web {
        #[cfg(feature = "web")]
        Some(web) => {
            // A browser checks a real certificate by itself, and only wants to
            // be told about one that nobody else vouches for.
            let told = cfg!(not(target_family = "wasm")) || web.certificate.self_signed;
            let certificate_digest = if told { web.certificate.hash } else { String::new() };
            let io = lightyear::prelude::client::WebTransportClientIo { certificate_digest, target: Some(web.url) };
            Ok(world.spawn((link, netcode, io)).id())
        }
        #[cfg(udp)]
        None => Ok(world.spawn((link, netcode, LocalAddr(SocketAddr::from(([0, 0, 0, 0], 0))), UdpIo::default())).id()),
        #[allow(unreachable_patterns)]
        _ => {
            let _ = (link, netcode);
            Err(Refusal::Other("This version of the game can't join that server.".into()))
        }
    }
}

/// 32 bytes that nobody can guess.
#[cfg(all(feature = "service", feature = "dedicated-server"))]
pub(crate) fn random_key() -> crate::service::api::Key {
    lightyear::netcode::generate_key()
}

/// Keeps other games from answering. The game's version isn't part of it, so
/// that a different one gets a proper answer.
#[cfg(udp)]
pub(crate) fn protocol_id(id: &str) -> u64 {
    // FNV-1a: the same in every build, unlike the standard library's hasher.
    id.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, b| (hash ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3))
}

#[cfg(udp)]
fn random_id() -> u64 {
    // The standard library's hasher starts from the system's randomness.
    use std::hash::{BuildHasher, RandomState};
    RandomState::new().hash_one(std::process::id())
}

#[cfg(all(test, udp, feature = "client"))]
mod tests {
    use super::*;

    #[test]
    fn addresses_work_with_and_without_a_port() {
        let at = |text: &str| resolve(text, 7777).map(|a| a.to_string());
        assert_eq!(at(" 10.0.0.5 ").as_deref(), Ok("10.0.0.5:7777"));
        assert_eq!(at("10.0.0.5:9").as_deref(), Ok("10.0.0.5:9"));
        assert_eq!(at("::1").as_deref(), Ok("[::1]:7777"));
        assert!(at("").is_err() && at("10.0.0.5:x").is_err());
    }
}
