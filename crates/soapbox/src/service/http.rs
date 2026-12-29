//! Requests that don't hold up the game.

use std::sync::{Arc, Mutex};

use serde::Serialize;
use serde::de::DeserializeOwned;

/// Why there is no answer.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) enum Failed {
    /// The service said no, in words for the player.
    Refused(String),
    /// It isn't there, or something is wrong with it.
    Unreachable(String),
}

impl std::fmt::Display for Failed {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Failed::Refused(why) => f.write_str(why),
            Failed::Unreachable(_) => f.write_str("Couldn't reach the game's service. Try again later."),
        }
    }
}

/// An answer that arrives some time later.
pub(crate) struct Answer<T>(Arc<Mutex<Option<Result<T, Failed>>>>);

impl<T> Answer<T> {
    /// The answer, once it is there. After that, nothing.
    pub fn take(&self) -> Option<Result<T, Failed>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).take()
    }
}

/// How to ask. `key` says who is asking.
pub(crate) struct Ask<'a> {
    pub url: String,
    pub key: &'a str,
}

impl Ask<'_> {
    pub fn get<T: DeserializeOwned + Send + 'static>(self) -> Answer<T> {
        self.send(ehttp::Request::get(&self.url))
    }

    pub fn post<T: DeserializeOwned + Send + 'static>(self, body: &impl Serialize) -> Answer<T> {
        // What we send can always be written as JSON.
        let request = ehttp::Request::post_json(&self.url, body).unwrap_or_else(|_| ehttp::Request::get(&self.url));
        self.send(request)
    }

    fn send<T: DeserializeOwned + Send + 'static>(&self, mut request: ehttp::Request) -> Answer<T> {
        if !self.key.is_empty() {
            request.headers.insert("Authorization", format!("Bearer {}", self.key));
        }
        let answer = Answer(Arc::new(Mutex::new(None)));
        let slot = answer.0.clone();
        ehttp::fetch(request, move |got| {
            *slot.lock().unwrap_or_else(|e| e.into_inner()) = Some(read(got));
        });
        answer
    }
}

fn read<T: DeserializeOwned>(got: ehttp::Result<ehttp::Response>) -> Result<T, Failed> {
    let got = got.map_err(Failed::Unreachable)?;
    if got.ok {
        return serde_json::from_slice(&got.bytes).map_err(|e| Failed::Unreachable(format!("can't read it: {e}")));
    }
    // What the service says itself is plain text. Whatever stands in front of
    // it when it's down says so in its own way, often a whole page.
    match got.text() {
        Some(why) if (400..500).contains(&got.status) && !why.is_empty() && !why.contains('<') => {
            Err(Failed::Refused(why.into()))
        }
        _ => Err(Failed::Unreachable(format!("{} {}", got.status, got.status_text))),
    }
}
