//! Talking to each other.
//!
//! The game decides when the microphone is on; everything else is taken care
//! of. A push-to-talk key:
//!
//! ```no_run
//! # use soapbox::prelude::*;
//! fn push_to_talk(keys: Res<ButtonInput<KeyCode>>, mut voice: ResMut<Voice>) {
//!     voice.mic_wanted = keys.pressed(KeyCode::KeyV);
//! }
//!
//! // Whoever is talking has `Speaking`.
//! fn show_who_talks(talking: Query<&Player, With<Speaking>>) {}
//! ```
//!
//! Players choose in the settings whom they talk with: friends, unless they
//! change it. That goes both ways, so nobody is heard by someone they
//! wouldn't hear. The copy in charge passes voice along only between two
//! players who both agree, and doesn't listen in.
//!
//! Voices sound like a radio. In 3D, `VoiceFrom` on a player's own entity lets
//! theirs come from the head of their figure, through doors and walls.
//!
//! The microphone is Steam's, so without Steam a player hears the others but
//! can't talk. Browsers can't do either: only Steam can read its own format.

#[cfg_attr(not(feature = "audio"), allow(dead_code))]
mod buffer;
#[cfg(all(feature = "client", feature = "audio"))]
mod play;
#[cfg(feature = "steam")]
mod steam;

#[cfg(all(feature = "audio", feature = "3d"))]
pub use play::VoiceFrom;
#[cfg(feature = "audio")]
pub(crate) use play::play_voices;

use std::sync::{Arc, Mutex};

use bevy::platform::cell::SyncCell;
use bevy::platform::collections::HashSet;
use bevy::prelude::*;
#[cfg(feature = "client")]
use bevy::settings::{ReflectSettingsGroup, SettingsGroup};
use lightyear::prelude::{AppChannelExt, ChannelMode, ChannelSettings, Controlled, NetworkDirection, PeerId};
use ringbuf::traits::{Producer, Split};
use ringbuf::{HeapCons, HeapProd, HeapRb};
use serde::{Deserialize, Serialize};

use super::messages::{self, FromPlayer, FromServer, To};
use super::session::{Session, in_charge};
use super::{AppMessageExt, Player};
use buffer::Newer;

/// Whom the player talks with, saved to the `[voice]` section of the settings file.
#[derive(Resource, Reflect, Clone, Default, PartialEq, Debug)]
#[cfg_attr(feature = "client", derive(SettingsGroup))]
#[cfg_attr(feature = "client", reflect(Resource, SettingsGroup, Default))]
#[cfg_attr(feature = "client", settings_group(group = "voice"))]
pub struct VoiceSettings {
    /// Who can hear the player, and whom they hear.
    pub talk_with: TalkWith,
}

/// Whom a player talks with. Never with someone they blocked on Steam.
#[derive(Reflect, Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum TalkWith {
    /// Nobody.
    Off,
    /// Only their friends on Steam.
    #[default]
    Friends,
    /// Everyone in the match.
    Everyone,
}

/// The microphone, and who is muted.
#[derive(Resource, Default, Debug)]
pub struct Voice {
    /// Set by the game: whether the microphone should be on. It only goes on
    /// when there is someone to talk to.
    pub mic_wanted: bool,
    /// Send a tone of this many hertz instead of the microphone. To try voice
    /// chat without Steam.
    pub tone: Option<f32>,
    mic_on: bool,
    muted: HashSet<PeerId>,
    told: Agreed,
    sent: u16,
    /// Of the tone.
    phase: f32,
    owed: f32,
}

impl Voice {
    /// Whether the microphone is on right now, for a light on the screen.
    pub fn mic_on(&self) -> bool {
        self.mic_on
    }

    /// Stop hearing a player, or hear them again. For as long as the game runs.
    pub fn mute(&mut self, player: &Player, mute: bool) {
        if mute {
            self.muted.insert(player.id);
        } else {
            self.muted.remove(&player.id);
        }
    }

    /// Whether the player doesn't want to hear someone.
    pub fn is_muted(&self, player: &Player) -> bool {
        self.muted.contains(&player.id)
    }
}

/// On the [`Player`] of everyone who can be heard talking right now, your own included.
#[derive(Component, Default, Debug)]
pub struct Speaking;

/// Put players in different groups, on the copy in charge, to keep teams from
/// hearing each other. Players without one hear everyone without one.
#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
pub struct VoiceGroup(pub u32);

/// Keep every [`Player`]'s [`VoiceGroup`] in sync with their team component.
/// Players without a team return to the ungrouped channel. This system owns
/// all player voice groups. Map each team to a distinct `u32`.
///
/// Run on the copy in charge after assigning teams, before voice is forwarded
/// in `Update`, for example in `FixedUpdate` with `.run_if(in_charge)`.
pub fn sync_team_voice<T>(
    players: Query<(Entity, Option<&T>, Option<&VoiceGroup>), With<Player>>,
    mut commands: Commands,
) where
    T: Component + crate::gameplay::TeamMember,
    T::Team: Into<u32>,
{
    for (entity, member, current) in &players {
        let group = member.map(|member| VoiceGroup(member.team().into()));
        if group == current.copied() {
            continue;
        }
        if let Some(group) = group {
            commands.entity(entity).insert(group);
        } else {
            commands.entity(entity).remove::<VoiceGroup>();
        }
    }
}

/// The players someone talks with, on the copy in charge.
#[derive(Component, Message, Serialize, Deserialize, Clone, Default, PartialEq, Eq, Debug)]
struct Agreed {
    /// May hear them.
    to: Vec<PeerId>,
    /// They want to hear.
    from: Vec<PeerId>,
}

/// How sound is packed.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
enum Codec {
    Steam,
    /// Whole numbers of 16 bits, low byte first, at [`TONE_RATE`].
    Plain,
}

/// A moment of someone's voice.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
struct Said {
    number: u16,
    codec: Codec,
    data: Vec<u8>,
}

/// The same, on its way to someone else.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
struct Heard {
    who: PeerId,
    said: Said,
}

/// Late voice is worthless, so nothing is sent twice.
struct Live;

/// On a [`Player`] whose voice came in.
#[derive(Component)]
struct Mouth {
    /// Into a queue that the sound thread empties without waiting for anything.
    said: SyncCell<HeapProd<f32>>,
    /// The other end of it, until the sound thread takes it.
    #[cfg_attr(not(all(feature = "client", feature = "audio")), allow(dead_code))]
    heard: Arc<Mutex<Option<HeapCons<f32>>>>,
    #[cfg_attr(not(all(feature = "client", feature = "audio")), allow(dead_code))]
    rate: u32,
    codec: Codec,
    newer: Newer,
}

impl Mouth {
    fn new(rate: u32, codec: Codec) -> Self {
        // Half a second, which is more than is ever played late.
        let (said, heard) = HeapRb::new(rate as usize / 2).split();
        Self {
            said: SyncCell::new(said),
            heard: Arc::new(Mutex::new(Some(heard))),
            rate,
            codec,
            newer: Newer::default(),
        }
    }

    /// What doesn't fit is lost, such as while there is no sound device.
    fn say(&mut self, said: &Said, samples: &[f32]) -> bool {
        let new = self.newer.accept(said.number);
        if new {
            self.said.get().push_slice(samples);
        }
        new
    }
}

/// When a [`Player`] last said something.
#[derive(Component)]
struct LastWord(f32);

/// How much voice someone may still send, in bytes.
#[derive(Component)]
struct Allowance(f32);

/// More than Steam's voice ever takes, and the most anyone can send.
const BYTES_PER_SECOND: f32 = 32_000.0;
/// The largest single piece the copy in charge passes along.
const LARGEST: usize = 16_000;
/// The sample rate of the tone.
const TONE_RATE: u32 = 11_025;
/// How long after the last sound someone still counts as talking.
const PAUSE: f32 = 0.4;

pub(super) fn plugin(app: &mut App) {
    // Every copy has these, also one that can't record or play, or it wouldn't
    // understand the others.
    app.add_channel::<Live>(ChannelSettings { mode: ChannelMode::UnorderedUnreliable, ..default() })
        .add_direction(NetworkDirection::Bidirectional);
    app.add_player_message::<Agreed>().add_player_message::<Said>().add_server_message::<Heard>();
    app.init_resource::<Voice>()
        .init_resource::<VoiceSettings>()
        .add_systems(Update, (agree, pass_along).chain().run_if(in_charge))
        .add_systems(Update, (tell, talk, listen, show_speaking).chain());
    #[cfg(feature = "steam")]
    app.add_systems(Startup, steam::start);
}

// ------------------------------------------------------------ in charge

fn agree(mut asked: MessageReader<FromPlayer<Agreed>>, mut commands: Commands) {
    for asked in asked.read() {
        // It comes from someone else's computer. No match has this many players.
        if asked.message.to.len() <= 256 && asked.message.from.len() <= 256 {
            commands.entity(asked.player).try_insert(asked.message.clone());
        }
    }
}

fn pass_along(
    mut said: MessageReader<FromPlayer<Said>>,
    players: Query<(Entity, &Player, &Agreed, Option<&VoiceGroup>)>,
    mut allowances: Query<&mut Allowance>,
    time: Res<Time<Real>>,
    mut commands: Commands,
) {
    for mut allowance in &mut allowances {
        allowance.0 = (allowance.0 + time.delta_secs() * BYTES_PER_SECOND).min(BYTES_PER_SECOND);
    }
    for said in said.read() {
        let Ok((_, speaker, theirs, group)) = players.get(said.player) else { continue };
        let size = said.message.data.len();
        let Ok(mut left) = allowances.get_mut(said.player) else {
            // What they say before the next frame is lost, which nobody hears.
            commands.entity(said.player).try_insert(Allowance(BYTES_PER_SECOND));
            continue;
        };
        if size > LARGEST || size as f32 > left.0 {
            continue;
        }
        left.0 -= size as f32;
        for (listener, player, agreed, other_group) in &players {
            let both = theirs.to.contains(&player.id) && agreed.from.contains(&speaker.id);
            if listener != said.player && both && group == other_group {
                let heard = Heard { who: speaker.id, said: said.message.clone() };
                commands.queue(move |world: &mut World| messages::down::<Live, _>(world, To::Player(listener), heard));
            }
        }
    }
}

// ------------------------------------------------------------ every player

/// Tell the copy in charge whom we talk with, when it changes.
fn tell(
    players: Query<(&Player, Has<Controlled>)>,
    settings: Res<VoiceSettings>,
    session: Res<Session>,
    #[cfg(feature = "steam")] steam: Option<Res<crate::steam::Steam>>,
    mut voice: ResMut<Voice>,
    mut commands: Commands,
) {
    if !session.online() || players.iter().all(|(_, me)| !me) {
        voice.told = default();
        return;
    }
    let mut to = Vec::new();
    for (player, me) in &players {
        #[cfg(feature = "steam")]
        let known = steam::known(steam.as_deref(), player);
        #[cfg(not(feature = "steam"))]
        let known = Known::default();
        if !me && settings.talk_with.allows(known) {
            to.push(player.id);
        }
    }
    let from = to.iter().filter(|id| !voice.muted.contains(*id)).copied().collect();
    let agreed = Agreed { to, from };
    if voice.told != agreed {
        voice.told = agreed.clone();
        super::MessageCommands::send_to_server(&mut commands, agreed);
    }
}

/// What Steam knows about another player.
#[derive(Clone, Copy, Default)]
struct Known {
    friend: bool,
    blocked: bool,
}

impl TalkWith {
    fn allows(self, them: Known) -> bool {
        !them.blocked
            && match self {
                TalkWith::Off => false,
                TalkWith::Friends => them.friend,
                TalkWith::Everyone => true,
            }
    }
}

/// Send what the microphone picks up.
fn talk(
    mut voice: ResMut<Voice>,
    mut me: Query<(Entity, Option<&mut LastWord>), (With<Player>, With<Controlled>)>,
    #[cfg(feature = "steam")] steam: Option<NonSendMut<steam::SteamVoice>>,
    time: Res<Time<Real>>,
    mut commands: Commands,
) {
    let on = voice.mic_wanted && !voice.told.to.is_empty();
    let mut packed: Vec<(Codec, Vec<u8>)> = Vec::new();
    let mut works = false;
    if let Some(pitch) = voice.tone {
        works = true;
        if on {
            packed.extend(tone(&mut voice, pitch, time.delta_secs()).map(|data| (Codec::Plain, data)));
        }
    }
    #[cfg(feature = "steam")]
    if let Some(mut steam) = steam {
        works = true;
        let recorded = steam.record(on && voice.tone.is_none());
        packed.extend(recorded.into_iter().map(|data| (Codec::Steam, data)));
    }
    voice.mic_on = on && works;
    if packed.is_empty() {
        return;
    }
    if let Ok((me, last)) = me.single_mut() {
        note(&mut commands, me, last, time.elapsed_secs());
    }
    for (codec, data) in packed {
        voice.sent = voice.sent.wrapping_add(1);
        let said = Said { number: voice.sent, codec, data };
        commands.queue(move |world: &mut World| messages::up::<Live, _>(world, said));
    }
}

/// The next piece of the tone, once there is a twentieth of a second of it.
fn tone(voice: &mut Voice, pitch: f32, passed: f32) -> Option<Vec<u8>> {
    let rate = TONE_RATE as f32;
    voice.owed = (voice.owed + passed.min(0.25) * rate).min(rate / 4.0);
    if voice.owed < rate / 20.0 {
        return None;
    }
    let count = voice.owed as usize;
    voice.owed -= count as f32;
    let samples = (0..count).map(|_| {
        voice.phase = (voice.phase + pitch / rate).fract();
        (voice.phase * std::f32::consts::TAU).sin() * 0.3
    });
    Some(buffer::to_bytes(samples))
}

fn note(commands: &mut Commands, player: Entity, last: Option<Mut<LastWord>>, now: f32) {
    match last {
        Some(mut last) => last.0 = now,
        None => _ = commands.entity(player).try_insert((LastWord(now), Speaking)),
    }
}

/// Unpack what the others say.
fn listen(
    mut heard: MessageReader<FromServer<Heard>>,
    mut players: Query<(Entity, &Player, Option<&mut Mouth>, Option<&mut LastWord>)>,
    voice: Res<Voice>,
    #[cfg(feature = "steam")] steam: Option<NonSend<steam::SteamVoice>>,
    time: Res<Time<Real>>,
    mut commands: Commands,
) {
    for FromServer(Heard { who, said }) in heard.read() {
        // Some may still be on its way when someone is muted.
        if !voice.told.from.contains(who) || voice.muted.contains(who) {
            continue;
        }
        let Some((player, _, mouth, last)) = players.iter_mut().find(|(_, p, ..)| p.id == *who) else { continue };
        let rate = match said.codec {
            Codec::Plain => TONE_RATE,
            #[cfg(feature = "steam")]
            Codec::Steam => match &steam {
                Some(steam) => steam.rate(),
                None => continue,
            },
            #[cfg(not(feature = "steam"))]
            Codec::Steam => continue,
        };
        let samples = match said.codec {
            Codec::Plain => buffer::from_bytes(&said.data),
            #[cfg(feature = "steam")]
            Codec::Steam => match steam.as_ref().and_then(|steam| steam.unpack(&said.data)) {
                Some(samples) => samples,
                None => continue,
            },
            #[cfg(not(feature = "steam"))]
            Codec::Steam => continue,
        };
        let Some(mut mouth) = mouth.filter(|m| m.codec == said.codec) else {
            // Two pieces in one frame make two of these, and the last one stays.
            let mut made = Mouth::new(rate, said.codec);
            made.say(said, &samples);
            commands.entity(player).try_insert(made);
            note(&mut commands, player, last, time.elapsed_secs());
            continue;
        };
        if mouth.say(said, &samples) {
            note(&mut commands, player, last, time.elapsed_secs());
        }
    }
}

fn show_speaking(players: Query<(Entity, &LastWord, Has<Speaking>)>, time: Res<Time<Real>>, mut commands: Commands) {
    for (player, last, speaking) in &players {
        let now = time.elapsed_secs() - last.0 < PAUSE;
        if now && !speaking {
            commands.entity(player).try_insert(Speaking);
        } else if !now && speaking {
            commands.entity(player).remove::<Speaking>();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn friends_only_unless_changed() {
        let (friend, stranger) = (Known { friend: true, blocked: false }, Known::default());
        let blocked = Known { friend: true, blocked: true };
        assert_eq!(TalkWith::default(), TalkWith::Friends);
        assert!(TalkWith::Friends.allows(friend) && !TalkWith::Friends.allows(stranger));
        assert!(TalkWith::Everyone.allows(stranger) && !TalkWith::Everyone.allows(blocked));
        assert!(!TalkWith::Off.allows(friend) && !TalkWith::Friends.allows(blocked));
    }

    #[test]
    fn the_tone_takes_as_long_as_the_time_that_passed() {
        let mut voice = Voice::default();
        let bytes: usize = (0..60).filter_map(|_| tone(&mut voice, 440.0, 1.0 / 60.0)).map(|b| b.len()).sum();
        let seconds = bytes as f32 / 2.0 / TONE_RATE as f32;
        assert!((0.94..=1.0).contains(&seconds), "{seconds}");
    }
}
