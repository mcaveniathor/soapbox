//! What makes a server one of the game's own: it tells the service about
//! itself, and only lets in players whom the service wrote a pass for.

use bevy::prelude::*;

use super::ServerConfig;
use crate::multiplayer::{HostOn, PassKey, random_key};
use crate::service::Service;
use crate::service::announce::{self, Announce};
use crate::service::api::Reach;

/// Set up everything that has to do with the service. Returns how players
/// reach the server, which may have changed.
pub(super) fn start(app: &mut App, config: &ServerConfig, on: HostOn) -> Result<HostOn, String> {
    if !config.service_url.is_empty() {
        app.insert_resource(Service::new(&config.service_url));
    }
    if config.service_key.is_empty() {
        return match (config.web, config.ranked) {
            (true, _) => Err("Browsers can only join with a service_key.".into()),
            (_, true) => Err("Ranked matches need a service_key.".into()),
            _ => Ok(on),
        };
    }
    if !app.world().contains_resource::<Service>() {
        return Err("This server has a service_key, but doesn't know where the service is. Set service_url.".into());
    }
    if config.ranked {
        app.add_plugins(crate::service::ranked::plugin);
    }
    let key = random_key();
    let (host, port) = (config.public_host.clone(), config.port);
    let (on, reach) = match on {
        HostOn::Port(_) if config.web => web(app, config, key)?,
        HostOn::Port(_) => (on, Reach::Address { host, port, key }),
        // Steam says which ID this server has once it has logged in.
        _ => (on, Reach::Steam(0)),
    };
    app.insert_resource(PassKey(key)).add_plugins(announce::plugin).insert_resource(Announce {
        id: u64::from_le_bytes(random_key()[..8].try_into().unwrap_or_default()),
        name: config.name.clone(),
        key: config.service_key.clone(),
        reach,
        answer: None,
        heard: None,
    });
    Ok(on)
}

#[cfg(not(feature = "web"))]
fn web(_: &mut App, _: &ServerConfig, _: crate::service::api::Key) -> Result<(HostOn, Reach), String> {
    Err("This server was built without the web feature, so browsers can't join it. Set web = false.".into())
}

#[cfg(feature = "web")]
use browsers::web;

#[cfg(feature = "web")]
mod browsers {
    use std::time::Duration;

    use lightyear::prelude::Identity;

    use super::*;
    use crate::multiplayer::{Player, WebIdentity, reopen_dedicated};
    use crate::service::api::{Certificate, Key, to_hex};

    const DAY: Duration = Duration::from_secs(24 * 60 * 60);
    /// Browsers don't accept a certificate that a server made itself for more days than this.
    const LONGEST: u32 = 14;

    /// Read the certificate, or make one.
    fn certificate(config: &ServerConfig) -> Result<(Identity, Certificate), String> {
        let own = config.web_certificate.as_os_str().is_empty();
        let identity = if own {
            let name = if config.public_host.is_empty() { "localhost" } else { &config.public_host };
            let builder = Identity::self_signed_builder().subject_alt_names([name]).from_now_utc();
            builder.validity_days(LONGEST).build().map_err(|e| format!("{name} can't be in a certificate: {e}"))?
        } else {
            let runtime = tokio::runtime::Builder::new_current_thread().build().map_err(|e| e.to_string())?;
            let read = Identity::load_pemfiles(&config.web_certificate, &config.web_key);
            runtime.block_on(read).map_err(|e| format!("Can't read the certificate or its key: {e}"))?
        };
        let first = identity.certificate_chain().as_slice().first().ok_or("There is no certificate in the file.")?;
        let hash = to_hex(first.hash().as_ref());
        Ok((identity, Certificate { hash, self_signed: own }))
    }

    pub(super) fn web(app: &mut App, config: &ServerConfig, key: Key) -> Result<(HostOn, Reach), String> {
        let (identity, certificate) = certificate(config)?;
        let (host, port) = (config.public_host.clone(), config.port);
        app.insert_resource(WebIdentity(identity)).add_systems(Update, renew);
        Ok((HostOn::Web(port), Reach::Web { host, port, key, certificate }))
    }

    /// Certificates run out. Take the next one while nobody is playing, or
    /// at the last moment.
    fn renew(world: &mut World, mut last: Local<Duration>) {
        let now = world.resource::<Time<Real>>().elapsed();
        let age = now - *last;
        let playing = world.query::<&Player>().iter(world).len() > 0;
        if age < DAY * (LONGEST - 2) || (playing && age < DAY * (LONGEST - 1)) {
            return;
        }
        *last = now;
        let config = world.resource::<crate::server::Server>().0.clone();
        let (identity, new) = match certificate(&config) {
            Ok(new) => new,
            Err(why) => return error!("{why}"),
        };
        world.insert_resource(WebIdentity(identity));
        if let Reach::Web { certificate, .. } = &mut world.resource_mut::<Announce>().reach {
            *certificate = new;
        }
        match reopen_dedicated(world, HostOn::Web(config.port), config.name) {
            Ok(()) => info!("Took a new certificate"),
            Err(why) => error!("{why}"),
        }
    }
}
