use super::{SaveError, SaveGame, SaveGames};
use crate::Screen;
#[cfg(feature = "client")]
use crate::client::Row;
use bevy::prelude::*;
#[cfg(feature = "client")]
use bevy::settings::{ReflectSettingsGroup, SettingsGroup};

/// When to write an automatic checkpoint.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AutosaveTrigger {
    /// Save after successful interactions.
    #[default]
    Actions,
    /// Save at regular intervals of game time.
    Timer,
    /// Keep the timer running independently of successful interactions.
    Both,
    /// Keep the existing checkpoint and save only on manual request.
    Off,
}

impl AutosaveTrigger {
    /// Whether the autosave interval applies to this mode.
    pub fn uses_timer(self) -> bool {
        matches!(self, Self::Timer | Self::Both)
    }
}

/// Local preferences for automatic checkpoints.
#[derive(Resource, Reflect, Clone, Debug, PartialEq)]
#[cfg_attr(feature = "client", derive(SettingsGroup))]
#[cfg_attr(feature = "client", reflect(Resource, SettingsGroup, Default))]
#[cfg_attr(feature = "client", settings_group(group = "autosave"))]
pub struct AutosaveSettings {
    /// Which events request a save.
    pub trigger: AutosaveTrigger,
    /// Seconds of play between timed saves, clamped to 5 through 600.
    pub seconds: u32,
}

impl Default for AutosaveSettings {
    fn default() -> Self {
        Self { trigger: AutosaveTrigger::Actions, seconds: 60 }
    }
}

#[cfg(feature = "client")]
impl AutosaveSettings {
    /// Trigger and interval controls for a settings tab. Register this group
    /// with [`Game::settings`](crate::Game::settings) before building the app.
    pub fn rows() -> [Row<Self>; 2] {
        [
            Row::choice(
                "Autosave trigger",
                [
                    (AutosaveTrigger::Off, "Off"),
                    (AutosaveTrigger::Actions, "Actions"),
                    (AutosaveTrigger::Timer, "Timer"),
                    (AutosaveTrigger::Both, "Both"),
                ],
                |s: &mut AutosaveSettings| &mut s.trigger,
            )
            .help("Choose when to autosave. Off keeps your last autosave and allows manual saves."),
            Row::choice(
                "Autosave interval",
                [(10, "10 seconds"), (30, "30 seconds"), (60, "1 minute"), (120, "2 minutes"), (300, "5 minutes")],
                |s: &mut AutosaveSettings| &mut s.seconds,
            )
            .help("Counts time in play. Pausing game time stops the timer.")
            .inactive_when(|s| (!s.trigger.uses_timer()).then_some("Timer off")),
        ]
    }
}

/// Send this message after a successful action, for instance from a cue
/// observer. The trigger setting decides whether it requests a checkpoint.
#[derive(Message)]
pub struct AutosaveRequested;

/// Capturing or writing an automatic checkpoint failed. Play can continue.
#[derive(Event)]
pub struct AutosaveFailed {
    /// The slot the game tried to update.
    pub slot: u32,
    /// Why the checkpoint could not be saved.
    pub error: SaveError,
}

/// Add automatic checkpoints to a game using [`SaveGames`].
pub trait AppAutosaveExt {
    /// Run a capture system when an action or timer requests a checkpoint.
    /// Return `Ok(Some(data))` to replace the slot, `Ok(None)` to skip it,
    /// or an error to report [`AutosaveFailed`]. Writes are synchronous.
    ///
    /// Only the copy in charge saves, during [`Screen::Playing`]. Each
    /// registration runs at most once per frame in [`PostUpdate`]. Send
    /// [`AutosaveRequested`] by the end of [`Update`] for a same-frame save.
    /// All registrations use the same [`AutosaveSettings`].
    fn add_autosave<T: SaveGame + 'static, M>(
        &mut self,
        slot: u32,
        capture: impl IntoSystem<(), Result<Option<T>, SaveError>, M>,
    ) -> &mut Self;
}

impl AppAutosaveExt for App {
    fn add_autosave<T: SaveGame + 'static, M>(
        &mut self,
        slot: u32,
        capture: impl IntoSystem<(), Result<Option<T>, SaveError>, M>,
    ) -> &mut Self {
        let write =
            move |In(result): In<Result<Option<T>, SaveError>>, files: Res<SaveGames>, mut commands: Commands| {
                let result = result.and_then(|data| match data {
                    Some(data) => files.save(slot, &data),
                    None => Ok(()),
                });
                if let Err(error) = result {
                    warn!("Autosave to slot {slot} failed: {error}");
                    commands.trigger(AutosaveFailed { slot, error });
                }
            };
        self.init_resource::<AutosaveSettings>()
            .add_message::<AutosaveRequested>()
            .add_systems(PostUpdate, capture.pipe(write).run_if(autosave_due))
    }
}

fn autosave_due(
    mut clock: Local<Option<Timer>>,
    time: Res<Time<Virtual>>,
    screen: Res<State<Screen>>,
    #[cfg(feature = "multiplayer")] session: Res<crate::multiplayer::Session>,
    settings: Res<AutosaveSettings>,
    mut requests: MessageReader<AutosaveRequested>,
) -> bool {
    // Consume even ignored requests so they cannot spill into a later match.
    let requested = !requests.is_empty();
    requests.clear();
    let playing = *screen.get() == Screen::Playing;
    #[cfg(feature = "multiplayer")]
    let playing = playing && session.in_charge();
    if !playing || !settings.trigger.uses_timer() {
        *clock = None;
        return playing && settings.trigger == AutosaveTrigger::Actions && requested;
    }
    let interval = std::time::Duration::from_secs(settings.seconds.clamp(5, 600).into());
    let timer = clock.get_or_insert_with(|| Timer::new(interval, TimerMode::Repeating));
    if timer.duration() != interval {
        timer.set_duration(interval);
        timer.reset();
    }
    let elapsed = !time.is_paused() && timer.tick(time.delta()).just_finished();
    elapsed || (requested && settings.trigger == AutosaveTrigger::Both)
}
