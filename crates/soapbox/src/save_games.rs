//! Local checkpoints. Save stable game data such as a level and an inventory.
//! Rebuild entities and connections when loading. Call these synchronous
//! operations from a menu or another point outside predicted simulation.
//!
//! Register [`AppAutosaveExt::add_autosave`] to save automatically. The
//! default trigger listens for [`AutosaveRequested`] messages. For example,
//! a game can send one when it finishes a level.
//!
//! ```
//! use soapbox::prelude::*;
//! use serde::{Serialize, Deserialize};
//!
//! #[derive(Resource, Clone, Serialize, Deserialize)]
//! struct Progress { level: u32 }
//!
//! impl SaveGame for Progress {
//!     const VERSION: u32 = 1;
//! }
//!
//! fn rules(app: &mut App) {
//!     app.insert_resource(Progress { level: 1 })
//!         .add_autosave(1, |progress: Res<Progress>| Ok(Some(progress.clone())));
//! }
//!
//! fn advance(mut progress: ResMut<Progress>, mut saves: MessageWriter<AutosaveRequested>) {
//!     progress.level += 1;
//!     saves.write(AutosaveRequested);
//! }
//! ```

mod autosave;
pub use autosave::{AppAutosaveExt, AutosaveFailed, AutosaveRequested, AutosaveSettings, AutosaveTrigger};

#[cfg(not(target_family = "wasm"))]
use std::fs;
use std::{io, path::PathBuf};

use bevy::prelude::*;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::value::RawValue;

/// The data a game stores in one slot.
pub trait SaveGame: Serialize + DeserializeOwned {
    /// Change this when an old file can no longer be read safely.
    const VERSION: u32;

    /// Reject impossible states before writing or accepting a checkpoint.
    fn validate(&self) -> Result<(), String> {
        Ok(())
    }
}

/// Why a checkpoint could not be read or written.
#[derive(Debug, thiserror::Error)]
pub enum SaveError {
    /// No preferences folder or browser storage is available.
    #[error("No save storage is available")]
    Unavailable,
    /// The slot has never been saved or was removed.
    #[error("No saved game in slot {0}")]
    Missing(u32),
    /// The game uses another version of the file format.
    #[error("Save version {found} is incompatible with version {expected}")]
    Version {
        /// Version in the file.
        found: u32,
        /// Version the game reads.
        expected: u32,
    },
    /// The game rejected the checkpoint.
    #[error("Invalid checkpoint: {0}")]
    Invalid(String),
    /// JSON encoding or decoding failed.
    #[error("Cannot process save data: {0}")]
    Format(#[from] serde_json::Error),
    /// The operating system or browser rejected a storage operation.
    #[error("Cannot access save file: {0}")]
    Io(#[from] io::Error),
}

/// Numbered files under the game's preferences folder, in `saves`.
/// In browsers each slot uses one localStorage entry scoped to the game ID.
/// The player can clear these saves by removing site data.
/// Installed by [`Game`](crate::Game) on clients and servers.
#[derive(Resource, Debug)]
pub struct SaveGames(Option<PathBuf>);

pub(crate) fn plugin(app: &mut App) {
    let id = &app.world().resource::<crate::GameInfo>().id;
    #[cfg(target_family = "wasm")]
    let directory = Some(PathBuf::from(format!("soapbox/{id}/saves")));
    #[cfg(not(target_family = "wasm"))]
    let directory = bevy::platform::dirs::preferences_dir().map(|root| root.join(id).join("saves"));
    app.insert_resource(SaveGames(directory));
}

#[derive(Serialize, Deserialize)]
struct File<T> {
    version: u32,
    data: T,
}

impl SaveGames {
    #[cfg(target_family = "wasm")]
    fn storage() -> Result<web_sys::Storage, SaveError> {
        web_sys::window().and_then(|w| w.local_storage().ok().flatten()).ok_or(SaveError::Unavailable)
    }

    /// Use a different directory, for instance for a test or a dedicated server.
    /// In a browser the directory is the key prefix in localStorage.
    pub fn in_dir(directory: impl Into<PathBuf>) -> Self {
        Self(Some(directory.into()))
    }

    fn path(&self, slot: u32) -> Result<PathBuf, SaveError> {
        Ok(self.0.as_ref().ok_or(SaveError::Unavailable)?.join(format!("{slot}.json")))
    }

    /// Check for a file without decoding it. Loading can still fail.
    pub fn exists(&self, slot: u32) -> Result<bool, SaveError> {
        #[cfg(target_family = "wasm")]
        return Ok(Self::storage()?
            .get_item(&self.path(slot)?.to_string_lossy())
            .map_err(|_| SaveError::Unavailable)?
            .is_some());
        #[cfg(not(target_family = "wasm"))]
        Ok(self.path(slot)?.try_exists()?)
    }

    /// Validate and replace one slot atomically. A failed write leaves the old file intact.
    pub fn save<T: SaveGame>(&self, slot: u32, data: &T) -> Result<(), SaveError> {
        let path = self.path(slot)?;
        data.validate().map_err(SaveError::Invalid)?;
        let json = serde_json::to_string(&File { version: T::VERSION, data })?;
        #[cfg(target_family = "wasm")]
        return Self::storage()?
            .set_item(&path.to_string_lossy(), &json)
            .map_err(|_| SaveError::Io(io::Error::other("Check available browser storage and site permissions")));
        #[cfg(not(target_family = "wasm"))]
        Self::replace(path, json.as_bytes())
    }

    #[cfg(not(target_family = "wasm"))]
    fn replace(path: PathBuf, bytes: &[u8]) -> Result<(), SaveError> {
        let directory = path.parent().unwrap();
        fs::create_dir_all(directory)?;
        let mut temp = tempfile::NamedTempFile::new_in(directory)?;
        io::Write::write_all(&mut temp, bytes)?;
        temp.as_file().sync_all()?;
        temp.persist(path).map_err(|e| e.error)?;
        Ok(())
    }

    /// Check the version before decoding the game's data, then validate it.
    pub fn load<T: SaveGame>(&self, slot: u32) -> Result<T, SaveError> {
        #[cfg(target_family = "wasm")]
        let bytes = Self::storage()?
            .get_item(&self.path(slot)?.to_string_lossy())
            .map_err(|_| SaveError::Unavailable)?
            .ok_or(SaveError::Missing(slot))?
            .into_bytes();
        #[cfg(not(target_family = "wasm"))]
        let bytes = fs::read(self.path(slot)?).map_err(|e| match e.kind() {
            io::ErrorKind::NotFound => SaveError::Missing(slot),
            _ => SaveError::Io(e),
        })?;
        let file: File<&RawValue> = serde_json::from_slice(&bytes)?;
        if file.version != T::VERSION {
            return Err(SaveError::Version { found: file.version, expected: T::VERSION });
        }
        let data: T = serde_json::from_str(file.data.get())?;
        data.validate().map_err(SaveError::Invalid)?;
        Ok(data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Serialize, Deserialize, PartialEq)]
    struct Level(u8);

    impl SaveGame for Level {
        const VERSION: u32 = 2;
        fn validate(&self) -> Result<(), String> {
            if self.0 == 0 { Err("Level starts at one".into()) } else { Ok(()) }
        }
    }

    #[test]
    fn slots_survive_reopening_and_failed_replacements() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("saves");
        let files = SaveGames::in_dir(&dir);
        assert!(!files.exists(0).unwrap());
        assert!(matches!(files.load::<Level>(0), Err(SaveError::Missing(0))));
        assert!(!dir.exists());
        files.save(0, &Level(3)).unwrap();
        files.save(1, &Level(4)).unwrap();
        files.save(0, &Level(5)).unwrap();
        assert!(matches!(files.save(0, &Level(0)), Err(SaveError::Invalid(_))));
        let reopened = SaveGames::in_dir(dir);
        assert!(reopened.exists(0).unwrap());
        assert_eq!(reopened.load::<Level>(0).unwrap(), Level(5));
        assert_eq!(reopened.load::<Level>(1).unwrap(), Level(4));
    }

    #[test]
    fn incompatible_invalid_and_truncated_files_report_different_errors() {
        let root = tempfile::tempdir().unwrap();
        let files = SaveGames::in_dir(root.path());
        let path = files.path(1).unwrap();
        fs::write(&path, r#"{"version":1,"data":{}}"#).unwrap();
        assert!(matches!(files.load::<Level>(1), Err(SaveError::Version { found: 1, expected: 2 })));
        fs::write(&path, r#"{"version":2,"data":0}"#).unwrap();
        assert!(matches!(files.load::<Level>(1), Err(SaveError::Invalid(_))));
        fs::write(&path, "{").unwrap();
        assert!(matches!(files.load::<Level>(1), Err(SaveError::Format(_))));
    }
}
