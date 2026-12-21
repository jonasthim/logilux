use crate::{
    devices::{
        assignment_controls::{DiversionRecovery, MappingRecovery},
        script_inputs::{ScriptInputKind, ScriptInputRoute},
    },
    model::{MAX_PROFILE_JSON, MacroDefinition, PROFILE_SCHEMA, Profile},
};
use rusqlite::OptionalExtension;
use std::path::Path;
use uuid::Uuid;

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("Item was changed elsewhere; reload before saving")]
    Conflict,
    #[error(
        "This macro is assigned in profile {0:?}. Remove the assignment and save the profile before deleting the macro."
    )]
    MacroAssigned(String),
    #[error("Item not found")]
    NotFound,
    #[error("Invalid data: {0}")]
    Invalid(String),
    #[error(transparent)]
    Sql(#[from] rusqlite::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error(transparent)]
    Model(#[from] crate::model::ModelError),
}
pub type Result<T> = std::result::Result<T, StoreError>;
// Leave ample wire space for device/audio metadata and JSON envelopes.
const MAX_SAVED_DATA: i64 = 8 * 1024 * 1024;
fn validate_capacity(transaction: &rusqlite::Transaction<'_>) -> Result<()> {
    let size: i64 = transaction.query_row("SELECT (SELECT coalesce(sum(length(CAST(body AS BLOB))),0) FROM profiles) + (SELECT coalesce(sum(length(CAST(body AS BLOB))),0) FROM macros)", [], |r| r.get(0))?;
    if size > MAX_SAVED_DATA {
        return Err(StoreError::Invalid(
            "Saved profiles and macros exceed 8 MiB; export and remove unused items first".into(),
        ));
    }
    Ok(())
}
// Normalize the portable schema at every read/export boundary, without
// changing stored identities or optimistic revisions. Old rows remain readable.
fn decode_profile(body: &str) -> Result<Profile> {
    let mut profile: Profile = serde_json::from_str(body)?;
    profile.validate()?;
    profile.schema_version = PROFILE_SCHEMA;
    Ok(profile)
}
fn decode_macro(body: &str) -> Result<MacroDefinition> {
    let definition: MacroDefinition = serde_json::from_str(body)?;
    definition.validate()?;
    Ok(definition)
}

pub(crate) struct StoredButtonDiversion {
    pub key: String,
    pub recovery: DiversionRecovery,
}

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(untagged)]
pub(crate) enum MappingJournal {
    Suppressed { recovery: MappingRecovery },
    Pending(MappingRecovery),
}

fn mapping_recovery_key(device: &str, control: u16) -> String {
    format!("profile_button_mapping:{device}:{control:04x}")
}

fn script_input_journal_key(kind: ScriptInputKind) -> &'static str {
    match kind {
        ScriptInputKind::Keyboard => "gaming_key_diversion",
        ScriptInputKind::Mouse => "mouse_button_spy",
    }
}

#[derive(serde::Deserialize, serde::Serialize)]
pub(crate) struct OnboardWriteRecord {
    pub(crate) boot_id: String,
    pub(crate) usb: crate::devices::video::UsbInstance,
}

pub struct Store {
    connection: rusqlite::Connection,
}
impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        let mut connection = rusqlite::Connection::open(path)?;
        connection.busy_timeout(std::time::Duration::from_secs(2))?;
        let version: u32 = connection.pragma_query_value(None, "user_version", |r| r.get(0))?;
        if version > PROFILE_SCHEMA {
            return Err(StoreError::Invalid(
                "Database was created by a newer application".into(),
            ));
        }
        connection.pragma_update(None, "journal_mode", "WAL")?;
        connection.pragma_update(None, "foreign_keys", true)?;
        let transaction =
            connection.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        transaction.execute_batch("CREATE TABLE IF NOT EXISTS profiles(id TEXT PRIMARY KEY, name TEXT NOT NULL, revision INTEGER NOT NULL, body TEXT NOT NULL);
            CREATE TABLE IF NOT EXISTS macros(id TEXT PRIMARY KEY, name TEXT NOT NULL, body TEXT NOT NULL);
            CREATE TABLE IF NOT EXISTS metadata(key TEXT PRIMARY KEY, value TEXT NOT NULL);")?;
        transaction.pragma_update(None, "user_version", PROFILE_SCHEMA)?;
        transaction.commit()?;
        Ok(Self { connection })
    }
    pub(crate) fn pending_onboard_write(
        &self,
        device_id: &str,
    ) -> Result<Option<OnboardWriteRecord>> {
        let body = self
            .connection
            .query_row(
                "SELECT value FROM metadata WHERE key=?1",
                [format!("onboard_write:{device_id}")],
                |row| row.get::<_, String>(0),
            )
            .optional()?;
        body.map(|body| serde_json::from_str(&body).map_err(Into::into))
            .transpose()
    }

    pub(crate) fn record_onboard_write(
        &self,
        device_id: &str,
        record: &OnboardWriteRecord,
    ) -> Result<()> {
        self.connection.execute(
            "INSERT INTO metadata(key,value) VALUES(?1,?2)
             ON CONFLICT(key) DO UPDATE SET value=excluded.value",
            rusqlite::params![
                format!("onboard_write:{device_id}"),
                serde_json::to_string(record)?
            ],
        )?;
        Ok(())
    }

    pub(crate) fn clear_onboard_write(&self, device_id: &str) -> Result<()> {
        self.connection.execute(
            "DELETE FROM metadata WHERE key=?1",
            [format!("onboard_write:{device_id}")],
        )?;
        Ok(())
    }

    pub(crate) fn button_diversions(&self) -> Result<Vec<StoredButtonDiversion>> {
        let mut query = self.connection.prepare(
            "SELECT key,value FROM metadata
             WHERE key='button_diversion' OR key GLOB 'button_diversion:*'
             ORDER BY key",
        )?;
        query
            .query_map([], |row| Ok((row.get(0)?, row.get::<_, String>(1)?)))?
            .map(|row| {
                let (key, body) = row?;
                Ok(StoredButtonDiversion {
                    key,
                    recovery: serde_json::from_str(&body)?,
                })
            })
            .collect()
    }

    pub(crate) fn record_button_diversion(&self, recovery: &DiversionRecovery) -> Result<String> {
        let (device_id, control_id) = recovery.target();
        let key = format!("button_diversion:{device_id}:{control_id}");
        self.connection.execute(
            "INSERT INTO metadata(key,value) VALUES(?1,?2)",
            rusqlite::params![key, serde_json::to_string(recovery)?],
        )?;
        Ok(key)
    }

    pub(crate) fn clear_button_diversion(&self, key: &str) -> Result<()> {
        self.connection
            .execute("DELETE FROM metadata WHERE key=?1", [key])?;
        Ok(())
    }

    pub(crate) fn script_input_route(
        &self,
        kind: ScriptInputKind,
    ) -> Result<Option<ScriptInputRoute>> {
        let mut query = self
            .connection
            .prepare("SELECT value FROM metadata WHERE key=?1")?;
        let mut rows = query.query([script_input_journal_key(kind)])?;
        rows.next()?
            .map(|row| {
                let body: String = row.get(0)?;
                Ok(serde_json::from_str(&body)?)
            })
            .transpose()
    }

    pub(crate) fn record_script_input_route(
        &self,
        kind: ScriptInputKind,
        recovery: &ScriptInputRoute,
    ) -> Result<()> {
        self.connection.execute(
            "INSERT INTO metadata(key,value) VALUES(?1,?2)",
            rusqlite::params![
                script_input_journal_key(kind),
                serde_json::to_string(recovery)?
            ],
        )?;
        Ok(())
    }

    pub(crate) fn clear_script_input_route(&self, kind: ScriptInputKind) -> Result<()> {
        self.connection.execute(
            "DELETE FROM metadata WHERE key=?1",
            [script_input_journal_key(kind)],
        )?;
        Ok(())
    }

    pub(crate) fn mapping_journal(&self) -> Result<Vec<MappingJournal>> {
        let mut query = self.connection.prepare(
            "SELECT value FROM metadata WHERE key GLOB 'profile_button_mapping:*' ORDER BY key",
        )?;
        query
            .query_map([], |row| row.get::<_, String>(0))?
            .map(|body| Ok(serde_json::from_str(&body?)?))
            .collect()
    }

    pub(crate) fn record_mapping_recovery(&self, recovery: &MappingRecovery) -> Result<()> {
        let (device, control) = recovery.control();
        self.connection.execute(
            "INSERT INTO metadata(key,value) VALUES(?1,?2)",
            rusqlite::params![
                mapping_recovery_key(device, control),
                serde_json::to_string(recovery)?
            ],
        )?;
        Ok(())
    }

    pub(crate) fn suppress_mapping_recovery(&self, recovery: &MappingRecovery) -> Result<()> {
        let (device, control) = recovery.control();
        let suppressed = MappingJournal::Suppressed {
            recovery: recovery.clone(),
        };
        self.connection.execute(
            "UPDATE metadata SET value=?2 WHERE key=?1",
            rusqlite::params![
                mapping_recovery_key(device, control),
                serde_json::to_string(&suppressed)?
            ],
        )?;
        Ok(())
    }

    pub(crate) fn clear_mapping_recovery(&self, device: &str, control: u16) -> Result<()> {
        self.connection.execute(
            "DELETE FROM metadata WHERE key=?1",
            [mapping_recovery_key(device, control)],
        )?;
        Ok(())
    }

    pub fn profiles(&self) -> Result<Vec<Profile>> {
        read_profiles(&self.connection)
    }
    pub fn profile(&self, id: Uuid) -> Result<Profile> {
        use rusqlite::OptionalExtension;
        let body: Option<String> = self
            .connection
            .query_row(
                "SELECT body FROM profiles WHERE id=?1",
                [id.to_string()],
                |r| r.get(0),
            )
            .optional()?;
        decode_profile(&body.ok_or(StoreError::NotFound)?)
    }
    pub fn save_profile(&mut self, profile: &Profile, expected_revision: u64) -> Result<Profile> {
        profile.validate()?;
        if expected_revision >= i64::MAX as u64 || profile.revision != expected_revision {
            return Err(StoreError::Conflict);
        }
        let mut saved = profile.clone();
        saved.schema_version = PROFILE_SCHEMA;
        saved.revision = expected_revision + 1;
        let body = serde_json::to_string(&saved)?;
        if body.len() > MAX_PROFILE_JSON {
            return Err(StoreError::Invalid("Profile exceeds 1 MiB".into()));
        }
        let transaction = self
            .connection
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let changed = if expected_revision == 0 {
            transaction.execute("INSERT INTO profiles(id,name,revision,body) VALUES(?1,?2,?3,?4) ON CONFLICT(id) DO NOTHING",rusqlite::params![saved.id.to_string(),saved.name,saved.revision as i64,body])?
        } else {
            transaction.execute(
                "UPDATE profiles SET name=?2,revision=?3,body=?4 WHERE id=?1 AND revision=?5",
                rusqlite::params![
                    saved.id.to_string(),
                    saved.name,
                    saved.revision as i64,
                    body,
                    expected_revision as i64
                ],
            )?
        };
        if changed != 1 {
            return Err(StoreError::Conflict);
        }
        validate_capacity(&transaction)?;
        transaction.commit()?;
        Ok(saved)
    }
    pub fn duplicate_profile(&mut self, id: Uuid, name: &str) -> Result<Profile> {
        let identity = Profile::new(name)?;
        let mut copy = self.profile(id)?;
        copy.id = identity.id;
        copy.name = identity.name;
        copy.revision = 0;
        copy.persistent = false;
        copy.disable_automatic_activation();
        self.save_profile(&copy, 0)
    }
    pub fn delete_profile(&mut self, id: Uuid) -> Result<()> {
        let transaction = self
            .connection
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        if transaction.execute("DELETE FROM profiles WHERE id=?1", [id.to_string()])? != 1 {
            return Err(StoreError::NotFound);
        }
        transaction.execute("UPDATE metadata SET value='true' WHERE key='profile_auto_switching' AND EXISTS (SELECT 1 FROM metadata WHERE key='selected_profile' AND value=?1)", [id.to_string()])?;
        transaction.execute(
            "DELETE FROM metadata WHERE key='selected_profile' AND value=?1",
            [id.to_string()],
        )?;
        transaction.commit()?;
        Ok(())
    }
    pub fn select_profile(&mut self, id: Uuid) -> Result<()> {
        self.profile(id)?;
        let transaction = self
            .connection
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        transaction.execute("INSERT INTO metadata(key,value) VALUES('selected_profile',?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value",[id.to_string()])?;
        transaction.execute("INSERT INTO metadata(key,value) VALUES('profile_auto_switching','true') ON CONFLICT(key) DO UPDATE SET value=excluded.value", [])?;
        transaction.commit()?;
        Ok(())
    }
    pub fn selected_profile(&self) -> Result<Option<Uuid>> {
        use rusqlite::OptionalExtension;
        let id: Option<String> = self
            .connection
            .query_row(
                "SELECT value FROM metadata WHERE key='selected_profile'",
                [],
                |r| r.get(0),
            )
            .optional()?;
        id.map(|id| Uuid::parse_str(&id).map_err(|e| StoreError::Invalid(e.to_string())))
            .transpose()
    }
    pub fn persistent_profile(&self) -> Result<Option<Uuid>> {
        use rusqlite::OptionalExtension;
        let switching: Option<String> = self
            .connection
            .query_row(
                "SELECT value FROM metadata WHERE key='profile_auto_switching'",
                [],
                |r| r.get(0),
            )
            .optional()?;
        match switching.as_deref() {
            None | Some("true") => Ok(None),
            Some("false") => {
                let selected = self.selected_profile()?.ok_or_else(|| {
                    StoreError::Invalid("Persistent mode has no selected profile".into())
                })?;
                self.profile(selected)?;
                Ok(Some(selected))
            }
            _ => Err(StoreError::Invalid(
                "Invalid profile switching metadata".into(),
            )),
        }
    }
    pub fn set_persistent_profile(&mut self, id: Option<Uuid>) -> Result<()> {
        use rusqlite::OptionalExtension;
        let transaction = self
            .connection
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        if let Some(id) = id {
            let body: Option<String> = transaction
                .query_row(
                    "SELECT body FROM profiles WHERE id=?1",
                    [id.to_string()],
                    |r| r.get(0),
                )
                .optional()?;
            decode_profile(&body.ok_or(StoreError::NotFound)?)?;
            transaction.execute("INSERT INTO metadata(key,value) VALUES('selected_profile',?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value", [id.to_string()])?;
        }
        transaction.execute("INSERT INTO metadata(key,value) VALUES('profile_auto_switching',?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value", [if id.is_some() { "false" } else { "true" }])?;
        transaction.commit()?;
        Ok(())
    }
    pub fn export_profile(&self, id: Uuid) -> Result<Vec<u8>> {
        Ok(serde_json::to_vec(&self.profile(id)?)?)
    }
    pub fn import_profile(&mut self, bytes: &[u8]) -> Result<Profile> {
        if bytes.len() > MAX_PROFILE_JSON {
            return Err(StoreError::Invalid("Import exceeds 1 MiB".into()));
        }
        let mut profile: Profile = serde_json::from_slice(bytes)?;
        profile.validate()?;
        profile.revision = 0;
        profile.disable_automatic_activation();
        self.save_profile(&profile, 0)
    }
    pub fn save_macro(&mut self, definition: &MacroDefinition) -> Result<()> {
        definition.validate()?;
        use rusqlite::OptionalExtension;
        let transaction = self
            .connection
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let existing: Option<String> = transaction
            .query_row(
                "SELECT body FROM macros WHERE id=?1",
                [definition.id.to_string()],
                |r| r.get(0),
            )
            .optional()?;
        let revision = existing
            .map(|body| serde_json::from_str::<MacroDefinition>(&body))
            .transpose()?
            .map(|m| m.revision);
        if revision.is_some_and(|r| r != definition.revision)
            || revision.is_none() && definition.revision != 0
            || definition.revision == u64::MAX
        {
            return Err(StoreError::Conflict);
        }
        let mut saved = definition.clone();
        saved.revision += 1;
        let body = serde_json::to_string(&saved)?;
        if body.len() > 1048576 {
            return Err(StoreError::Invalid("Macro exceeds 1 MiB".into()));
        }
        transaction.execute("INSERT INTO macros(id,name,body) VALUES(?1,?2,?3) ON CONFLICT(id) DO UPDATE SET name=excluded.name,body=excluded.body",rusqlite::params![saved.id.to_string(),saved.name,body])?;
        validate_capacity(&transaction)?;
        transaction.commit()?;
        Ok(())
    }
    pub(crate) fn macro_by_id(&self, id: Uuid) -> Result<MacroDefinition> {
        use rusqlite::OptionalExtension;
        let body: String = self
            .connection
            .query_row(
                "SELECT body FROM macros WHERE id=?1",
                [id.to_string()],
                |row| row.get(0),
            )
            .optional()?
            .ok_or(StoreError::NotFound)?;
        decode_macro(&body)
    }

    pub(crate) fn unique_macro_by_name(&self, name: &str) -> Result<Option<MacroDefinition>> {
        let mut query = self
            .connection
            .prepare("SELECT body FROM macros WHERE name=?1 COLLATE BINARY LIMIT 2")?;
        let mut rows = query.query([name])?;
        let Some(row) = rows.next()? else {
            return Ok(None);
        };
        let body: String = row.get(0)?;
        if rows.next()?.is_some() {
            return Ok(None);
        }
        Ok(Some(decode_macro(&body)?))
    }

    pub fn macros(&self) -> Result<Vec<MacroDefinition>> {
        let mut query = self
            .connection
            .prepare("SELECT body FROM macros ORDER BY name COLLATE NOCASE,id")?;
        let bodies = query
            .query_map([], |r| r.get::<_, String>(0))?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        bodies.into_iter().map(|body| decode_macro(&body)).collect()
    }
    pub(crate) fn require_unassigned_macro(&self, id: Uuid) -> Result<()> {
        require_unassigned_macro(&self.connection, id)
    }
    pub fn delete_macro(&mut self, id: Uuid) -> Result<()> {
        let transaction = self
            .connection
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        if transaction.execute("DELETE FROM macros WHERE id=?1", [id.to_string()])? != 1 {
            return Err(StoreError::NotFound);
        }
        require_unassigned_macro(&transaction, id)?;
        transaction.commit()?;
        Ok(())
    }
}

fn read_profiles(connection: &rusqlite::Connection) -> Result<Vec<Profile>> {
    let mut query =
        connection.prepare("SELECT body FROM profiles ORDER BY name COLLATE NOCASE, id")?;
    let bodies = query
        .query_map([], |row| row.get::<_, String>(0))?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    bodies
        .into_iter()
        .map(|body| decode_profile(&body))
        .collect()
}

fn require_unassigned_macro(connection: &rusqlite::Connection, id: Uuid) -> Result<()> {
    for profile in read_profiles(connection)? {
        if profile.references_macro(id) {
            return Err(StoreError::MacroAssigned(profile.name));
        }
    }
    Ok(())
}
