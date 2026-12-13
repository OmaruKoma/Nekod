//! L2 Profile Manager with SQLite persistence for player profiles, hotkeys, and custom paths.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Mutex;

use nekod_runtime_api::FeatureValue;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Saved player configuration for a specific game & trainer pairing.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GameProfile {
    pub game_id: String,
    pub trainer_id: String,
    pub hotkeys: BTreeMap<String, String>,
    pub saved_feature_states: BTreeMap<String, FeatureValue>,
    #[serde(default)]
    pub presets: BTreeMap<String, BTreeMap<String, FeatureValue>>,
}

impl GameProfile {
    /// Serializes the profile into portable formatted JSON for community/player sharing.
    pub fn to_portable_json(&self) -> Result<String, ProfileError> {
        serde_json::to_string_pretty(self).map_err(|e| ProfileError::Storage(e.to_string()))
    }

    /// Parses and validates an imported portable profile JSON document.
    pub fn from_portable_json(raw: &str) -> Result<Self, ProfileError> {
        let profile: Self =
            serde_json::from_str(raw).map_err(|e| ProfileError::Storage(e.to_string()))?;
        if profile.game_id.trim().is_empty() || profile.trainer_id.trim().is_empty() {
            return Err(ProfileError::Storage(
                "imported profile requires non-empty game_id and trainer_id".to_owned(),
            ));
        }
        Ok(profile)
    }
}

/// Custom local game folder persisted by the player.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomGamePathRecord {
    pub path: String,
    pub label: Option<String>,
}

/// User remark and auto-captured live window title persisted per library game key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameDisplayMeta {
    pub library_key: String,
    pub remark: Option<String>,
    pub captured_title: Option<String>,
}

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum ProfileError {
    #[error("profile not found for game '{0}'")]
    NotFound(String),

    #[error("storage error: {0}")]
    Storage(String),
}

/// Trait abstracting profile persistence.
pub trait ProfileStore: Send + Sync {
    fn load_profile(
        &self,
        game_id: &str,
        trainer_id: &str,
    ) -> Result<Option<GameProfile>, ProfileError>;
    fn save_profile(&self, profile: &GameProfile) -> Result<(), ProfileError>;
}

/// SQLite-backed implementation for player profiles, custom game paths, and settings.
pub struct SqliteProfileStore {
    conn: Mutex<Connection>,
}

impl SqliteProfileStore {
    pub fn open(path: impl AsRef<Path>) -> Result<Self, ProfileError> {
        let conn = Connection::open(path).map_err(|e| ProfileError::Storage(e.to_string()))?;
        let store = Self {
            conn: Mutex::new(conn),
        };
        store.init_schema()?;
        Ok(store)
    }

    pub fn open_in_memory() -> Result<Self, ProfileError> {
        let conn =
            Connection::open_in_memory().map_err(|e| ProfileError::Storage(e.to_string()))?;
        let store = Self {
            conn: Mutex::new(conn),
        };
        store.init_schema()?;
        Ok(store)
    }

    fn init_schema(&self) -> Result<(), ProfileError> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| ProfileError::Storage("database mutex poisoned".to_owned()))?;
        conn.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS profiles (
                game_id TEXT NOT NULL,
                trainer_id TEXT NOT NULL,
                hotkeys_json TEXT NOT NULL,
                feature_states_json TEXT NOT NULL,
                presets_json TEXT NOT NULL DEFAULT '{}',
                updated_at INTEGER NOT NULL DEFAULT (unixepoch()),
                PRIMARY KEY (game_id, trainer_id)
            );
            CREATE TABLE IF NOT EXISTS custom_game_paths (
                path TEXT PRIMARY KEY,
                label TEXT,
                added_at INTEGER NOT NULL DEFAULT (unixepoch())
            );
            CREATE TABLE IF NOT EXISTS app_settings (
                key TEXT PRIMARY KEY,
                value_json TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS game_display_meta (
                library_key TEXT PRIMARY KEY,
                remark TEXT,
                captured_title TEXT,
                updated_at INTEGER NOT NULL DEFAULT (unixepoch())
            );
            ",
        )
        .map_err(|e| ProfileError::Storage(e.to_string()))?;
        let _ = conn.execute(
            "ALTER TABLE profiles ADD COLUMN presets_json TEXT NOT NULL DEFAULT '{}'",
            [],
        );
        Ok(())
    }

    pub fn add_custom_game_path(
        &self,
        path: &str,
        label: Option<&str>,
    ) -> Result<(), ProfileError> {
        let trimmed = path.trim();
        if trimmed.is_empty() {
            return Err(ProfileError::Storage(
                "custom game path cannot be empty".to_owned(),
            ));
        }
        let conn = self
            .conn
            .lock()
            .map_err(|_| ProfileError::Storage("database mutex poisoned".to_owned()))?;
        conn.execute(
            "INSERT INTO custom_game_paths (path, label) VALUES (?1, ?2)
             ON CONFLICT(path) DO UPDATE SET label = excluded.label",
            params![trimmed, label],
        )
        .map_err(|e| ProfileError::Storage(e.to_string()))?;
        Ok(())
    }

    pub fn remove_custom_game_path(&self, path: &str) -> Result<(), ProfileError> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| ProfileError::Storage("database mutex poisoned".to_owned()))?;
        conn.execute(
            "DELETE FROM custom_game_paths WHERE path = ?1",
            params![path],
        )
        .map_err(|e| ProfileError::Storage(e.to_string()))?;
        Ok(())
    }

    pub fn list_custom_game_paths(&self) -> Result<Vec<CustomGamePathRecord>, ProfileError> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| ProfileError::Storage("database mutex poisoned".to_owned()))?;
        let mut stmt = conn
            .prepare("SELECT path, label FROM custom_game_paths ORDER BY added_at ASC, path ASC")
            .map_err(|e| ProfileError::Storage(e.to_string()))?;
        let rows = stmt
            .query_map([], |row| {
                Ok(CustomGamePathRecord {
                    path: row.get(0)?,
                    label: row.get(1)?,
                })
            })
            .map_err(|e| ProfileError::Storage(e.to_string()))?;

        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| ProfileError::Storage(e.to_string()))
    }

    pub fn save_setting<T: Serialize>(&self, key: &str, value: &T) -> Result<(), ProfileError> {
        let json =
            serde_json::to_string(value).map_err(|e| ProfileError::Storage(e.to_string()))?;
        let conn = self
            .conn
            .lock()
            .map_err(|_| ProfileError::Storage("database mutex poisoned".to_owned()))?;
        conn.execute(
            "INSERT INTO app_settings (key, value_json) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json",
            params![key, json],
        )
        .map_err(|e| ProfileError::Storage(e.to_string()))?;
        Ok(())
    }

    pub fn load_setting<T: for<'de> Deserialize<'de>>(
        &self,
        key: &str,
    ) -> Result<Option<T>, ProfileError> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| ProfileError::Storage("database mutex poisoned".to_owned()))?;
        let raw: Option<String> = conn
            .query_row(
                "SELECT value_json FROM app_settings WHERE key = ?1",
                params![key],
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| ProfileError::Storage(e.to_string()))?;

        match raw {
            Some(json) => serde_json::from_str(&json)
                .map(Some)
                .map_err(|e| ProfileError::Storage(e.to_string())),
            None => Ok(None),
        }
    }

    pub fn list_game_display_meta(&self) -> Result<Vec<GameDisplayMeta>, ProfileError> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| ProfileError::Storage("database mutex poisoned".to_owned()))?;
        let mut stmt = conn
            .prepare(
                "SELECT library_key, remark, captured_title FROM game_display_meta ORDER BY library_key ASC",
            )
            .map_err(|e| ProfileError::Storage(e.to_string()))?;
        let rows = stmt
            .query_map([], |row| {
                Ok(GameDisplayMeta {
                    library_key: row.get(0)?,
                    remark: row.get(1)?,
                    captured_title: row.get(2)?,
                })
            })
            .map_err(|e| ProfileError::Storage(e.to_string()))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| ProfileError::Storage(e.to_string()))
    }

    pub fn get_game_display_meta(
        &self,
        library_key: &str,
    ) -> Result<Option<GameDisplayMeta>, ProfileError> {
        let key = library_key.trim();
        if key.is_empty() {
            return Ok(None);
        }
        let conn = self
            .conn
            .lock()
            .map_err(|_| ProfileError::Storage("database mutex poisoned".to_owned()))?;
        conn.query_row(
            "SELECT library_key, remark, captured_title FROM game_display_meta WHERE library_key = ?1",
            params![key],
            |row| {
                Ok(GameDisplayMeta {
                    library_key: row.get(0)?,
                    remark: row.get(1)?,
                    captured_title: row.get(2)?,
                })
            },
        )
        .optional()
        .map_err(|e| ProfileError::Storage(e.to_string()))
    }

    pub fn set_game_remark(
        &self,
        library_key: &str,
        remark: Option<&str>,
    ) -> Result<GameDisplayMeta, ProfileError> {
        let key = library_key.trim();
        if key.is_empty() {
            return Err(ProfileError::Storage(
                "library_key cannot be empty".to_owned(),
            ));
        }
        let cleaned = remark
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.chars().take(120).collect::<String>());
        let conn = self
            .conn
            .lock()
            .map_err(|_| ProfileError::Storage("database mutex poisoned".to_owned()))?;
        conn.execute(
            "INSERT INTO game_display_meta (library_key, remark, updated_at)
             VALUES (?1, ?2, unixepoch())
             ON CONFLICT(library_key) DO UPDATE SET
                remark = excluded.remark,
                updated_at = unixepoch()",
            params![key, cleaned],
        )
        .map_err(|e| ProfileError::Storage(e.to_string()))?;
        let captured_title: Option<String> = conn
            .query_row(
                "SELECT captured_title FROM game_display_meta WHERE library_key = ?1",
                params![key],
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| ProfileError::Storage(e.to_string()))?
            .flatten();
        Ok(GameDisplayMeta {
            library_key: key.to_owned(),
            remark: cleaned,
            captured_title,
        })
    }

    pub fn set_captured_window_title(
        &self,
        library_key: &str,
        title: &str,
    ) -> Result<GameDisplayMeta, ProfileError> {
        let key = library_key.trim();
        if key.is_empty() {
            return Err(ProfileError::Storage(
                "library_key cannot be empty".to_owned(),
            ));
        }
        let cleaned: String = title.trim().chars().take(180).collect();
        if cleaned.is_empty() {
            return Err(ProfileError::Storage(
                "captured window title cannot be empty".to_owned(),
            ));
        }
        let conn = self
            .conn
            .lock()
            .map_err(|_| ProfileError::Storage("database mutex poisoned".to_owned()))?;
        conn.execute(
            "INSERT INTO game_display_meta (library_key, captured_title, updated_at)
             VALUES (?1, ?2, unixepoch())
             ON CONFLICT(library_key) DO UPDATE SET
                captured_title = excluded.captured_title,
                updated_at = unixepoch()",
            params![key, cleaned],
        )
        .map_err(|e| ProfileError::Storage(e.to_string()))?;
        let remark: Option<String> = conn
            .query_row(
                "SELECT remark FROM game_display_meta WHERE library_key = ?1",
                params![key],
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| ProfileError::Storage(e.to_string()))?
            .flatten();
        Ok(GameDisplayMeta {
            library_key: key.to_owned(),
            remark,
            captured_title: Some(cleaned),
        })
    }
}

impl ProfileStore for SqliteProfileStore {
    fn load_profile(
        &self,
        game_id: &str,
        trainer_id: &str,
    ) -> Result<Option<GameProfile>, ProfileError> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| ProfileError::Storage("database mutex poisoned".to_owned()))?;
        let row: Option<(String, String, String)> = conn
            .query_row(
                "SELECT hotkeys_json, feature_states_json, presets_json FROM profiles WHERE game_id = ?1 AND trainer_id = ?2",
                params![game_id, trainer_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()
            .map_err(|e| ProfileError::Storage(e.to_string()))?;

        match row {
            Some((hotkeys_json, states_json, presets_json)) => {
                let hotkeys = serde_json::from_str(&hotkeys_json)
                    .map_err(|e| ProfileError::Storage(e.to_string()))?;
                let saved_feature_states = serde_json::from_str(&states_json)
                    .map_err(|e| ProfileError::Storage(e.to_string()))?;
                let presets = serde_json::from_str(&presets_json)
                    .map_err(|e| ProfileError::Storage(e.to_string()))?;
                Ok(Some(GameProfile {
                    game_id: game_id.to_owned(),
                    trainer_id: trainer_id.to_owned(),
                    hotkeys,
                    saved_feature_states,
                    presets,
                }))
            }
            None => Ok(None),
        }
    }

    fn save_profile(&self, profile: &GameProfile) -> Result<(), ProfileError> {
        let hotkeys_json = serde_json::to_string(&profile.hotkeys)
            .map_err(|e| ProfileError::Storage(e.to_string()))?;
        let states_json = serde_json::to_string(&profile.saved_feature_states)
            .map_err(|e| ProfileError::Storage(e.to_string()))?;
        let presets_json = serde_json::to_string(&profile.presets)
            .map_err(|e| ProfileError::Storage(e.to_string()))?;

        let conn = self
            .conn
            .lock()
            .map_err(|_| ProfileError::Storage("database mutex poisoned".to_owned()))?;
        conn.execute(
            "INSERT INTO profiles (game_id, trainer_id, hotkeys_json, feature_states_json, presets_json, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, unixepoch())
             ON CONFLICT(game_id, trainer_id) DO UPDATE SET
                hotkeys_json = excluded.hotkeys_json,
                feature_states_json = excluded.feature_states_json,
                presets_json = excluded.presets_json,
                updated_at = unixepoch()",
            params![
                profile.game_id,
                profile.trainer_id,
                hotkeys_json,
                states_json,
                presets_json
            ],
        )
        .map_err(|e| ProfileError::Storage(e.to_string()))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrips_profile_and_custom_paths_in_sqlite() {
        let store = SqliteProfileStore::open_in_memory().unwrap();
        let mut hotkeys = BTreeMap::new();
        hotkeys.insert("infinite-health".to_owned(), "F1".to_owned());
        let mut states = BTreeMap::new();
        states.insert("infinite-health".to_owned(), FeatureValue::Toggle(false));

        let mut story_mode = BTreeMap::new();
        story_mode.insert("infinite-health".to_owned(), FeatureValue::Toggle(true));
        let mut presets = BTreeMap::new();
        presets.insert("Story Mode".to_owned(), story_mode);

        let profile = GameProfile {
            game_id: "sample-singleplayer-rpg".to_owned(),
            trainer_id: "dev.example.sample-singleplayer-rpg".to_owned(),
            hotkeys,
            saved_feature_states: states,
            presets,
        };
        store.save_profile(&profile).unwrap();

        let loaded = store
            .load_profile(
                "sample-singleplayer-rpg",
                "dev.example.sample-singleplayer-rpg",
            )
            .unwrap()
            .expect("profile exists");
        assert_eq!(loaded, profile);

        let portable = loaded.to_portable_json().unwrap();
        let reimported = GameProfile::from_portable_json(&portable).unwrap();
        assert_eq!(reimported, profile);

        store
            .add_custom_game_path("D:\\Games\\SampleRPG", Some("Sample RPG"))
            .unwrap();
        let paths = store.list_custom_game_paths().unwrap();
        assert_eq!(paths.len(), 1);
        assert_eq!(paths[0].label.as_deref(), Some("Sample RPG"));

        let meta = store
            .set_game_remark("D:\\Games\\r1", Some("打巨人"))
            .unwrap();
        assert_eq!(meta.remark.as_deref(), Some("打巨人"));
        assert_eq!(meta.captured_title, None);

        let meta2 = store
            .set_captured_window_title("D:\\Games\\r1", "Resistance to giantess")
            .unwrap();
        assert_eq!(meta2.remark.as_deref(), Some("打巨人"));
        assert_eq!(
            meta2.captured_title.as_deref(),
            Some("Resistance to giantess")
        );

        let cleared = store.set_game_remark("D:\\Games\\r1", Some("   ")).unwrap();
        assert_eq!(cleared.remark, None);
        assert_eq!(
            cleared.captured_title.as_deref(),
            Some("Resistance to giantess")
        );
    }
}
