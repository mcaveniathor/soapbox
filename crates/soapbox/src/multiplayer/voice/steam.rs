//! Steam's microphone and voice format. steamworks-rs has no functions for
//! them, so these call Steam's own. All `unsafe` for voice is in this file.

use bevy::prelude::*;
use steamworks::{Client, FriendFlags, SteamId, sys};

use super::Known;
use crate::multiplayer::Player;
use crate::steam::Steam;

/// Steam's recorder. Only for the main thread.
pub(super) struct SteamVoice {
    user: *mut sys::ISteamUser,
    /// Steam stays up for as long as this exists.
    _client: Client,
    recording: bool,
    complained: bool,
}

pub(super) fn start(world: &mut World) {
    let Some(client) = world.get_resource::<Steam>().and_then(Steam::client).cloned() else { return };
    // SAFETY: Steam was started, or there would be no `Client`. This only returns
    // where its functions are, or null.
    let user = unsafe { sys::SteamAPI_SteamUser_v023() };
    if user.is_null() {
        return warn!("This Steam has no voice chat");
    }
    world.insert_non_send(SteamVoice { user, _client: client, recording: false, complained: false });
}

/// What the player's Steam says about someone.
pub(super) fn known(steam: Option<&Steam>, player: &Player) -> Known {
    let (Some(client), Some(id)) = (steam.and_then(Steam::client), player.steam_id) else { return Known::default() };
    let friend = client.friends().get_friend(SteamId::from_raw(id));
    let blocked = FriendFlags::BLOCKED | FriendFlags::IGNORED | FriendFlags::IGNORED_FRIEND;
    Known { friend: friend.has_friend(FriendFlags::IMMEDIATE), blocked: friend.has_friend(blocked) }
}

impl SteamVoice {
    /// The sample rate Steam unpacks voice at with the least work.
    pub fn rate(&self) -> u32 {
        // SAFETY: `user` is valid while `_client` exists.
        unsafe { sys::SteamAPI_ISteamUser_GetVoiceOptimalSampleRate(self.user) }.clamp(11_025, 48_000)
    }

    /// Turn the microphone on or off, and take what it picked up.
    pub fn record(&mut self, on: bool) -> Vec<Vec<u8>> {
        if on != self.recording {
            self.recording = on;
            // SAFETY: as in `rate`.
            unsafe {
                if on {
                    sys::SteamAPI_ISteamUser_StartVoiceRecording(self.user);
                } else {
                    sys::SteamAPI_ISteamUser_StopVoiceRecording(self.user);
                }
            }
        }
        let mut pieces = Vec::new();
        // Steam still has a little after it is told to stop. Nobody should hear that.
        for _ in 0..8 {
            match self.read() {
                Ok(piece) if piece.is_empty() => break,
                Ok(piece) if on => pieces.push(piece),
                Ok(_) => {}
                Err(why) => {
                    self.complain("record", why);
                    break;
                }
            }
        }
        pieces
    }

    fn read(&self) -> Result<Vec<u8>, sys::EVoiceResult> {
        use sys::EVoiceResult as Is;
        let mut size = 0;
        // SAFETY: as in `rate`. `size` can be written to, and the last two are no longer used.
        let is = unsafe { sys::SteamAPI_ISteamUser_GetAvailableVoice(self.user, &mut size, std::ptr::null_mut(), 0) };
        match is {
            Is::k_EVoiceResultOK => {}
            Is::k_EVoiceResultNoData | Is::k_EVoiceResultNotRecording => return Ok(Vec::new()),
            why => return Err(why),
        }
        let mut piece = vec![0; size as usize];
        let mut written = 0;
        // SAFETY: as in `rate`. `piece` has room for `size` bytes, `written` can be written
        // to, and the outputs for unpacked sound are turned off.
        let is = unsafe {
            sys::SteamAPI_ISteamUser_GetVoice(
                self.user,
                true,
                piece.as_mut_ptr().cast(),
                size,
                &mut written,
                false,
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                0,
            )
        };
        match is {
            Is::k_EVoiceResultOK => {
                piece.truncate(written as usize);
                Ok(piece)
            }
            Is::k_EVoiceResultNoData | Is::k_EVoiceResultNotRecording => Ok(Vec::new()),
            why => Err(why),
        }
    }

    /// Someone else's voice, as samples at [`rate`](Self::rate).
    pub fn unpack(&self, data: &[u8]) -> Option<Vec<f32>> {
        use sys::EVoiceResult as Is;
        // Steam's own advice for the size to start with. It says so if it needs more.
        let mut sound = vec![0u8; 20 * 1024];
        for _ in 0..2 {
            let mut written = 0;
            // SAFETY: as in `rate`. `data` can be read and `sound` written for the sizes
            // given, and `written` can be written to.
            let is = unsafe {
                sys::SteamAPI_ISteamUser_DecompressVoice(
                    self.user,
                    data.as_ptr().cast(),
                    data.len() as u32,
                    sound.as_mut_ptr().cast(),
                    sound.len() as u32,
                    &mut written,
                    self.rate(),
                )
            };
            match is {
                Is::k_EVoiceResultOK => return sound.get(..written as usize).map(super::buffer::from_bytes),
                // No more than a second of sound comes in one piece.
                Is::k_EVoiceResultBufferTooSmall if written < 200_000 => sound.resize(written as usize, 0),
                why => {
                    debug!("Steam can't unpack voice: {why:?}");
                    return None;
                }
            }
        }
        None
    }

    /// Once is enough: this would come back every frame.
    fn complain(&mut self, what: &str, why: sys::EVoiceResult) {
        if !std::mem::replace(&mut self.complained, true) {
            warn!("Steam can't {what} voice: {why:?}");
        }
    }
}
