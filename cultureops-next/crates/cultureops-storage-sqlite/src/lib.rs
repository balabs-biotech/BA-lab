//! SQLite-backed device-local storage.
//!
//! The adapter is deliberately outside the domain crate. It stores opaque
//! serialized payloads under a mandatory user + organization partition; domain
//! serialization and validation remain the responsibility of higher adapters.

use cultureops_core::{ApplicationTransaction, LocalStorageScope, LocalStorageUnitOfWork};
use rusqlite::{params, Connection, OptionalExtension};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Errors returned by the SQLite local-storage adapter.
#[derive(Debug)]
pub enum SqliteStorageError {
    Sqlite(rusqlite::Error),
    UnsupportedSchemaVersion { found: i64, supported: i64 },
    InvalidRecordType,
    InvalidRecordId,
}

impl std::fmt::Display for SqliteStorageError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Sqlite(error) => write!(formatter, "SQLite storage error: {error}"),
            Self::UnsupportedSchemaVersion { found, supported } => write!(
                formatter,
                "database schema version {found} is newer than supported version {supported}"
            ),
            Self::InvalidRecordType => formatter.write_str("record type must not be blank"),
            Self::InvalidRecordId => formatter.write_str("record ID must not be blank"),
        }
    }
}

impl std::error::Error for SqliteStorageError {}

impl From<rusqlite::Error> for SqliteStorageError {
    fn from(error: rusqlite::Error) -> Self {
        Self::Sqlite(error)
    }
}

/// Opens the database at a path supplied by the host platform.
///
/// Android and desktop hosts should pass a private application-data path.
/// The adapter never chooses a global or shared filesystem location itself.
pub struct SqliteLocalStore {
    path: PathBuf,
}

const CURRENT_SCHEMA_VERSION: i64 = 1;

impl SqliteLocalStore {
    pub fn open(path: impl AsRef<Path>) -> Result<Self, SqliteStorageError> {
        let path = path.as_ref().to_path_buf();
        let mut connection = Connection::open(&path)?;
        connection.busy_timeout(Duration::from_secs(5))?;
        connection.pragma_update(None, "foreign_keys", "ON")?;

        let schema_version: i64 =
            connection.pragma_query_value(None, "user_version", |row| row.get(0))?;
        if schema_version > CURRENT_SCHEMA_VERSION {
            return Err(SqliteStorageError::UnsupportedSchemaVersion {
                found: schema_version,
                supported: CURRENT_SCHEMA_VERSION,
            });
        }

        connection.pragma_update(None, "journal_mode", "WAL")?;

        if schema_version < 1 {
            let migration =
                connection.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
            migration.execute_batch(
                "
                CREATE TABLE IF NOT EXISTS local_storage_metadata (
                    key TEXT PRIMARY KEY NOT NULL,
                    value TEXT NOT NULL
                ) WITHOUT ROWID;

                CREATE TABLE IF NOT EXISTS local_records (
                    user_id TEXT NOT NULL CHECK(length(trim(user_id)) > 0),
                    organization_id TEXT NOT NULL CHECK(length(trim(organization_id)) > 0),
                    record_type TEXT NOT NULL CHECK(length(trim(record_type)) > 0),
                    record_id TEXT NOT NULL CHECK(length(trim(record_id)) > 0),
                    payload TEXT NOT NULL,
                    PRIMARY KEY (user_id, organization_id, record_type, record_id)
                ) WITHOUT ROWID;

                INSERT INTO local_storage_metadata (key, value)
                VALUES ('schema_version', '1')
                ON CONFLICT(key) DO NOTHING;
                ",
            )?;
            migration.pragma_update(None, "user_version", CURRENT_SCHEMA_VERSION)?;
            migration.commit()?;
        }

        Ok(Self { path })
    }

    fn open_connection(&self) -> Result<Connection, SqliteStorageError> {
        let connection = Connection::open(&self.path)?;
        connection.busy_timeout(Duration::from_secs(5))?;
        connection.pragma_update(None, "foreign_keys", "ON")?;
        Ok(connection)
    }

    /// Starts an immediate SQLite write transaction in the supplied partition.
    pub fn begin_local(
        &self,
        scope: &LocalStorageScope,
    ) -> Result<SqliteTransaction, SqliteStorageError> {
        let connection = self.open_connection()?;
        connection.execute_batch("BEGIN IMMEDIATE")?;
        Ok(SqliteTransaction {
            connection,
            user_id: scope.user_id().as_str().to_owned(),
            organization_id: scope.organization_id().as_str().to_owned(),
            active: true,
        })
    }
}

impl LocalStorageUnitOfWork for SqliteLocalStore {
    type Error = SqliteStorageError;
    type Transaction = SqliteTransaction;

    fn begin_local(&self, scope: &LocalStorageScope) -> Result<Self::Transaction, Self::Error> {
        SqliteLocalStore::begin_local(self, scope)
    }
}

/// An explicit transaction bound to one user + organization partition.
///
/// Dropping this value without calling commit rolls back every write.
pub struct SqliteTransaction {
    connection: Connection,
    user_id: String,
    organization_id: String,
    active: bool,
}

impl SqliteTransaction {
    /// Inserts an opaque serialized record without overwriting an existing key.
    pub fn put_record(
        &mut self,
        record_type: &str,
        record_id: &str,
        payload: &str,
    ) -> Result<(), SqliteStorageError> {
        if record_type.trim().is_empty() {
            return Err(SqliteStorageError::InvalidRecordType);
        }
        if record_id.trim().is_empty() {
            return Err(SqliteStorageError::InvalidRecordId);
        }

        self.connection.execute(
            "
            INSERT INTO local_records
                (user_id, organization_id, record_type, record_id, payload)
            VALUES (?1, ?2, ?3, ?4, ?5)
            ",
            params![
                self.user_id,
                self.organization_id,
                record_type,
                record_id,
                payload
            ],
        )?;
        Ok(())
    }

    /// Reads a record only from the transaction's bound user + organization.
    pub fn get_record(
        &self,
        record_type: &str,
        record_id: &str,
    ) -> Result<Option<String>, SqliteStorageError> {
        if record_type.trim().is_empty() {
            return Err(SqliteStorageError::InvalidRecordType);
        }
        if record_id.trim().is_empty() {
            return Err(SqliteStorageError::InvalidRecordId);
        }

        self.connection
            .query_row(
                "
                SELECT payload
                FROM local_records
                WHERE user_id = ?1
                  AND organization_id = ?2
                  AND record_type = ?3
                  AND record_id = ?4
                ",
                params![self.user_id, self.organization_id, record_type, record_id],
                |row| row.get(0),
            )
            .optional()
            .map_err(Into::into)
    }
}

impl ApplicationTransaction for SqliteTransaction {
    type Error = SqliteStorageError;

    fn commit(mut self) -> Result<(), Self::Error> {
        self.connection.execute_batch("COMMIT")?;
        self.active = false;
        Ok(())
    }
}

impl Drop for SqliteTransaction {
    fn drop(&mut self) {
        if self.active {
            let _ = self.connection.execute_batch("ROLLBACK");
            self.active = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::SqliteLocalStore;
    use cultureops_core::{ApplicationTransaction, LocalStorageScope, OrganizationId, UserId};
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_DB: AtomicU64 = AtomicU64::new(0);

    fn database_path() -> std::path::PathBuf {
        let id = NEXT_DB.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!("cultureops-sqlite-{}-{id}.db", std::process::id()))
    }

    fn scope(user: &str, organization: &str) -> LocalStorageScope {
        LocalStorageScope::from_context(&cultureops_core::ApplicationContext::new(
            UserId::parse(user).unwrap(),
            OrganizationId::parse(organization).unwrap(),
            cultureops_core::RequestId::parse("sqlite-test-request").unwrap(),
        ))
    }

    #[test]
    fn committed_records_survive_reopening_the_local_store() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let mut transaction = store.begin_local(&scope("user-a", "org-a")).unwrap();

        transaction
            .put_record("measurement", "measurement-1", r#"{"value":24.5}"#)
            .unwrap();
        transaction.commit().unwrap();

        let reopened = SqliteLocalStore::open(&path).unwrap();
        let read = reopened.begin_local(&scope("user-a", "org-a")).unwrap();
        assert_eq!(
            read.get_record("measurement", "measurement-1").unwrap(),
            Some(r#"{"value":24.5}"#.to_owned())
        );
        read.commit().unwrap();

        drop(reopened);
        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn dropping_an_uncommitted_transaction_rolls_back_its_records() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        {
            let mut transaction = store.begin_local(&scope("user-a", "org-a")).unwrap();
            transaction
                .put_record("measurement", "measurement-rollback", r#"{"value":19}"#)
                .unwrap();
        }

        let read = store.begin_local(&scope("user-a", "org-a")).unwrap();
        assert_eq!(
            read.get_record("measurement", "measurement-rollback")
                .unwrap(),
            None
        );
        read.commit().unwrap();

        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn records_are_isolated_by_both_user_and_organization() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let mut writer = store.begin_local(&scope("user-a", "org-a")).unwrap();
        writer
            .put_record("measurement", "same-id", r#"{"value":24.5}"#)
            .unwrap();
        writer.commit().unwrap();

        let other_user = store.begin_local(&scope("user-b", "org-a")).unwrap();
        assert_eq!(
            other_user.get_record("measurement", "same-id").unwrap(),
            None
        );
        other_user.commit().unwrap();

        let other_org = store.begin_local(&scope("user-a", "org-b")).unwrap();
        assert_eq!(
            other_org.get_record("measurement", "same-id").unwrap(),
            None
        );
        other_org.commit().unwrap();

        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn duplicate_record_keys_do_not_silently_overwrite_existing_payloads() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let mut transaction = store.begin_local(&scope("user-a", "org-a")).unwrap();
        transaction
            .put_record("measurement", "duplicate", "first")
            .unwrap();
        assert!(transaction
            .put_record("measurement", "duplicate", "second")
            .is_err());
        transaction.commit().unwrap();

        let read = store.begin_local(&scope("user-a", "org-a")).unwrap();
        assert_eq!(
            read.get_record("measurement", "duplicate").unwrap(),
            Some("first".to_owned())
        );
        read.commit().unwrap();

        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn opening_a_new_database_applies_schema_version_one() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        drop(store);

        let connection = rusqlite::Connection::open(&path).unwrap();
        let version: i64 = connection
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        assert_eq!(version, 1);
        drop(connection);

        let reopened = SqliteLocalStore::open(&path).unwrap();
        drop(reopened);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn opening_a_database_with_a_newer_schema_version_is_rejected() {
        let path = database_path();
        let connection = rusqlite::Connection::open(&path).unwrap();
        connection.pragma_update(None, "user_version", 999).unwrap();
        drop(connection);

        let result = SqliteLocalStore::open(&path);
        assert!(matches!(
            result,
            Err(super::SqliteStorageError::UnsupportedSchemaVersion {
                found: 999,
                supported: 1
            })
        ));

        let connection = rusqlite::Connection::open(&path).unwrap();
        let version: i64 = connection
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        let local_records_table_count: i64 = connection
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'local_records'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        let journal_mode: String = connection
            .pragma_query_value(None, "journal_mode", |row| row.get(0))
            .unwrap();
        assert_eq!(version, 999);
        assert_eq!(local_records_table_count, 0);
        assert_eq!(journal_mode, "delete");
        drop(connection);

        let _ = std::fs::remove_file(path);
    }

    use cultureops_core::{
        ApplicationContext, CultureId, MeasurementHistoryPort, MeasurementId, MeasurementRecord,
        ObservationTarget, RequestId, SampleId, UserId, OrganizationId,
    };

    fn context(user: &str, organization: &str) -> ApplicationContext {
        ApplicationContext::new(
            UserId::parse(user).unwrap(),
            OrganizationId::parse(organization).unwrap(),
            RequestId::parse("sqlite-history-test").unwrap(),
        )
    }

    fn history_target(id: &str) -> ObservationTarget {
        ObservationTarget::Culture(CultureId::parse(id).unwrap())
    }

    fn history_measurement(
        id: &str,
        target: ObservationTarget,
        measured_at: i64,
        value: f64,
    ) -> MeasurementRecord {
        MeasurementRecord::new(
            MeasurementId::parse(id).unwrap(),
            target,
            "temperature",
            value,
            "Cel",
            measured_at,
            Some("probe".to_owned()),
            Some("sensor-01".to_owned()),
        )
        .unwrap()
    }

    #[test]
    fn measurement_history_round_trips_typed_records_in_append_order() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let context = context("history-user", "history-org");
        let target = history_target("culture-history-1");
        let scope = LocalStorageScope::from_context(&context);
        let mut transaction = store.begin_local(&scope).unwrap();

        assert_eq!(
            store.append(
                &mut transaction,
                &context,
                history_measurement("measurement-later", target.clone(), 200, 25.0),
                0,
            ),
            Ok(1)
        );
        assert_eq!(
            store.append(
                &mut transaction,
                &context,
                history_measurement("measurement-earlier", target.clone(), 100, 23.5),
                1,
            ),
            Ok(2)
        );
        transaction.commit().unwrap();

        let mut read = store.begin_local(&scope).unwrap();
        let snapshot = store
            .load_for_target(&mut read, &context, &target)
            .unwrap()
            .unwrap();
        assert_eq!(snapshot.revision(), 2);
        assert_eq!(
            snapshot
                .measurements()
                .iter()
                .map(|item| item.id().as_str())
                .collect::<Vec<_>>(),
            vec!["measurement-later", "measurement-earlier"]
        );
        assert_eq!(snapshot.measurements()[0].value(), 25.0);
        assert_eq!(snapshot.measurements()[0].method_code(), Some("probe"));
        assert_eq!(snapshot.measurements()[0].instrument_id(), Some("sensor-01"));
        assert_eq!(
            snapshot
                .chronological_measurements()
                .iter()
                .map(|item| item.id().as_str())
                .collect::<Vec<_>>(),
            vec!["measurement-earlier", "measurement-later"]
        );
        read.commit().unwrap();

        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn measurement_history_rejects_stale_revision_and_duplicate_id_without_mutation() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let context = context("history-user", "history-org");
        let target = history_target("culture-history-2");
        let scope = LocalStorageScope::from_context(&context);
        let mut write = store.begin_local(&scope).unwrap();
        store
            .append(
                &mut write,
                &context,
                history_measurement("measurement-unique", target.clone(), 100, 24.0),
                0,
            )
            .unwrap();
        write.commit().unwrap();

        let mut update = store.begin_local(&scope).unwrap();
        assert!(matches!(
            store.append(
                &mut update,
                &context,
                history_measurement("measurement-stale", target.clone(), 200, 25.0),
                0,
            ),
            Err(SqliteStorageError::RevisionConflict {
                expected: 0,
                actual: 1
            })
        ));
        assert!(matches!(
            store.append(
                &mut update,
                &context,
                history_measurement("measurement-unique", target.clone(), 300, 26.0),
                1,
            ),
            Err(SqliteStorageError::DuplicateMeasurementId)
        ));
        update.commit().unwrap();

        let mut read = store.begin_local(&scope).unwrap();
        let snapshot = store
            .load_for_target(&mut read, &context, &target)
            .unwrap()
            .unwrap();
        assert_eq!(snapshot.revision(), 1);
        assert_eq!(snapshot.measurements().len(), 1);
        assert_eq!(snapshot.measurements()[0].value(), 24.0);
        read.commit().unwrap();

        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn measurement_history_rejects_context_outside_transaction_scope() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let owner = context("history-owner", "history-org");
        let other = context("history-other", "history-org");
        let scope = LocalStorageScope::from_context(&owner);
        let mut transaction = store.begin_local(&scope).unwrap();

        assert!(matches!(
            store.load_for_target(&mut transaction, &other, &history_target("culture-history-3")),
            Err(SqliteStorageError::ContextScopeMismatch)
        ));
        transaction.commit().unwrap();

        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn measurement_history_rolls_back_when_transaction_is_dropped() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let context = context("history-user", "history-org");
        let target = history_target("culture-history-4");
        let scope = LocalStorageScope::from_context(&context);
        {
            let mut transaction = store.begin_local(&scope).unwrap();
            store
                .append(
                    &mut transaction,
                    &context,
                    history_measurement("measurement-rollback", target.clone(), 100, 24.0),
                    0,
                )
                .unwrap();
        }

        let mut read = store.begin_local(&scope).unwrap();
        assert!(store
            .load_for_target(&mut read, &context, &target)
            .unwrap()
            .is_none());
        read.commit().unwrap();

        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn measurement_history_supports_sample_targets() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let context = context("history-user", "history-org");
        let target = ObservationTarget::Sample(SampleId::parse("sample-history-1").unwrap());
        let scope = LocalStorageScope::from_context(&context);
        let mut transaction = store.begin_local(&scope).unwrap();
        store
            .append(
                &mut transaction,
                &context,
                history_measurement("measurement-sample", target.clone(), 100, 7.2),
                0,
            )
            .unwrap();
        transaction.commit().unwrap();

        let mut read = store.begin_local(&scope).unwrap();
        let snapshot = store
            .load_for_target(&mut read, &context, &target)
            .unwrap()
            .unwrap();
        assert_eq!(snapshot.target(), &target);
        assert_eq!(snapshot.measurements()[0].unit_code(), "Cel");
        read.commit().unwrap();

        drop(store);
        let _ = std::fs::remove_file(path);
    }

}
