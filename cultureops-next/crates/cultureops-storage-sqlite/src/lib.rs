//! SQLite-backed device-local storage.
//!
//! The adapter is deliberately outside the domain crate. Generic local records
//! remain opaque payloads; measurement histories use typed relational tables so
//! revisions, append order, and domain validation stay explicit.

use cultureops_core::{
    ApplicationContext, ApplicationTransaction, ApplicationUnitOfWork, LocalStorageScope,
    LocalStorageUnitOfWork, MeasurementHistoryPort, MeasurementHistorySnapshot,
    MeasurementHistorySnapshotError, MeasurementId, MeasurementRecord, ObservationTarget,
    OfflineSyncQueuePort, StockFulfillmentAppend, StockFulfillmentPort, SyncAcknowledgement,
    SyncConflict, SyncConflictKind, SyncConflictResolution, SyncConflictResolutionOutcome,
    SyncDeliveryLease, SyncEnqueueOutcome, SyncOperation, SyncOperationId, SyncOperationPhaseKind,
    SyncPayloadDigest, SyncPayloadMetadata, SyncQueueEntry, SyncServerRejectionCode,
};
mod cultivation_store;
mod environmental_device_store;
mod environmental_observation_store;
mod satellite_ndmi_store;
mod satellite_ndvi_store;
pub use satellite_ndvi_store::ModisNdviQualityProvenance;

use cultureops_laboratory::{
    MaterialLot, MaterialLotRegister, MaterialLotRegisterError, MaterialRegister,
    MeasurementRecord as LaboratoryMeasurementRecord,
};
use rusqlite::{params, Connection, OptionalExtension};
use std::path::{Path, PathBuf};
use std::time::Duration;

type StoredSyncOutboxRow = (
    String,
    Option<String>,
    Option<i64>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<Vec<u8>>,
);
type StoredSyncPayloadMetadataRow = (
    Option<String>,
    Option<i64>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<Vec<u8>>,
);

fn digest_to_hex(digest: &SyncPayloadDigest) -> String {
    let mut encoded = String::with_capacity(64);
    for byte in digest.as_bytes() {
        use std::fmt::Write as _;
        let _ = write!(&mut encoded, "{byte:02x}");
    }
    encoded
}

fn digest_from_hex(value: &str) -> Option<[u8; 32]> {
    if value.len() != 64 || !value.is_ascii() {
        return None;
    }
    let mut bytes = [0_u8; 32];
    for (index, byte) in bytes.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&value[index * 2..index * 2 + 2], 16).ok()?;
    }
    Some(bytes)
}

fn decode_payload_metadata(
    payload_kind: Option<String>,
    schema_version: Option<i64>,
    digest_algorithm: Option<String>,
    canonicalization: Option<String>,
    payload_digest: Option<String>,
    canonical_payload: Option<Vec<u8>>,
) -> Result<Option<SyncPayloadMetadata>, SqliteStorageError> {
    match (
        payload_kind,
        schema_version,
        digest_algorithm,
        canonicalization,
        payload_digest,
        canonical_payload,
    ) {
        (None, None, None, None, None, None) => Ok(None),
        (
            Some(kind),
            Some(version),
            Some(algorithm),
            Some(canonicalization),
            Some(digest),
            canonical_payload,
        ) => {
            let version = u16::try_from(version)
                .map_err(|_| SqliteStorageError::InvalidStoredSyncOperation)?;
            let digest =
                digest_from_hex(&digest).ok_or(SqliteStorageError::InvalidStoredSyncOperation)?;
            let stored_digest = SyncPayloadDigest::new(digest);
            let metadata = match canonical_payload {
                Some(bytes) => {
                    let verified = SyncPayloadMetadata::from_canonical_bytes(
                        kind,
                        version,
                        algorithm,
                        canonicalization,
                        &bytes,
                    )
                    .map_err(|_| SqliteStorageError::InvalidStoredSyncOperation)?;
                    if verified.digest() != &stored_digest {
                        return Err(SqliteStorageError::InvalidStoredSyncOperation);
                    }
                    verified
                }
                None => SyncPayloadMetadata::new(
                    kind,
                    version,
                    algorithm,
                    canonicalization,
                    stored_digest,
                )
                .map_err(|_| SqliteStorageError::InvalidStoredSyncOperation)?,
            };
            Ok(Some(metadata))
        }
        _ => Err(SqliteStorageError::InvalidStoredSyncOperation),
    }
}

#[doc(hidden)]
pub trait SqliteSyncPayload: Sized {
    fn encode_for_storage(
        &self,
        metadata: Option<&SyncPayloadMetadata>,
    ) -> Result<String, SqliteStorageError>;

    fn decode_from_storage(
        stored: &str,
        metadata: Option<SyncPayloadMetadata>,
    ) -> Result<Self, SqliteStorageError>;
}

impl SqliteSyncPayload for String {
    fn encode_for_storage(
        &self,
        _metadata: Option<&SyncPayloadMetadata>,
    ) -> Result<String, SqliteStorageError> {
        Ok(self.clone())
    }

    fn decode_from_storage(
        stored: &str,
        _metadata: Option<SyncPayloadMetadata>,
    ) -> Result<Self, SqliteStorageError> {
        Ok(stored.to_owned())
    }
}

impl SqliteSyncPayload for MeasurementRecord {
    fn encode_for_storage(
        &self,
        metadata: Option<&SyncPayloadMetadata>,
    ) -> Result<String, SqliteStorageError> {
        let metadata = metadata.ok_or(SqliteStorageError::InvalidStoredSyncOperation)?;
        if metadata.payload_kind() != cultureops_core::MEASUREMENT_PAYLOAD_KIND_V1
            || metadata.schema_version()
                != cultureops_core::MEASUREMENT_PAYLOAD_SCHEMA_VERSION_V1 as u16
            || metadata.canonicalization() != cultureops_core::MEASUREMENT_CANONICALIZATION_V1
            || !metadata.canonical_bytes_verified()
        {
            return Err(SqliteStorageError::InvalidStoredSyncOperation);
        }
        let canonical = cultureops_core::canonical_measurement_v1(self)
            .map_err(|_| SqliteStorageError::InvalidStoredSyncOperation)?;
        if metadata.canonical_payload_bytes() != Some(canonical.as_slice()) {
            return Err(SqliteStorageError::SyncOperationPayloadMismatch);
        }
        Ok(self.id().as_str().to_owned())
    }

    fn decode_from_storage(
        stored: &str,
        metadata: Option<SyncPayloadMetadata>,
    ) -> Result<Self, SqliteStorageError> {
        let metadata = metadata.ok_or(SqliteStorageError::InvalidStoredSyncOperation)?;
        if metadata.payload_kind() != cultureops_core::MEASUREMENT_PAYLOAD_KIND_V1
            || metadata.schema_version()
                != cultureops_core::MEASUREMENT_PAYLOAD_SCHEMA_VERSION_V1 as u16
            || metadata.canonicalization() != cultureops_core::MEASUREMENT_CANONICALIZATION_V1
            || !metadata.canonical_bytes_verified()
        {
            return Err(SqliteStorageError::InvalidStoredSyncOperation);
        }
        let bytes = metadata
            .canonical_payload_bytes()
            .ok_or(SqliteStorageError::InvalidStoredSyncOperation)?;
        let measurement = cultureops_core::decode_measurement_v1(bytes)
            .map_err(|_| SqliteStorageError::InvalidStoredSyncOperation)?;
        if measurement.id().as_str() != stored {
            return Err(SqliteStorageError::SyncOperationPayloadMismatch);
        }
        Ok(measurement)
    }
}

impl SqliteSyncPayload for LaboratoryMeasurementRecord {
    fn encode_for_storage(
        &self,
        metadata: Option<&SyncPayloadMetadata>,
    ) -> Result<String, SqliteStorageError> {
        let metadata = metadata.ok_or(SqliteStorageError::InvalidStoredSyncOperation)?;
        if metadata.payload_kind() != cultureops_core::MEASUREMENT_PAYLOAD_KIND_V1
            || metadata.schema_version()
                != cultureops_core::MEASUREMENT_PAYLOAD_SCHEMA_VERSION_V2 as u16
            || metadata.canonicalization() != cultureops_core::MEASUREMENT_CANONICALIZATION_V2
            || !metadata.canonical_bytes_verified()
        {
            return Err(SqliteStorageError::InvalidStoredSyncOperation);
        }
        let canonical = cultureops_core::canonical_measurement_v2(self)
            .map_err(|_| SqliteStorageError::InvalidStoredSyncOperation)?;
        if metadata.canonical_payload_bytes() != Some(canonical.as_slice()) {
            return Err(SqliteStorageError::SyncOperationPayloadMismatch);
        }
        Ok(self.id().to_owned())
    }

    fn decode_from_storage(
        stored: &str,
        metadata: Option<SyncPayloadMetadata>,
    ) -> Result<Self, SqliteStorageError> {
        let metadata = metadata.ok_or(SqliteStorageError::InvalidStoredSyncOperation)?;
        if metadata.payload_kind() != cultureops_core::MEASUREMENT_PAYLOAD_KIND_V1
            || metadata.schema_version()
                != cultureops_core::MEASUREMENT_PAYLOAD_SCHEMA_VERSION_V2 as u16
            || metadata.canonicalization() != cultureops_core::MEASUREMENT_CANONICALIZATION_V2
            || !metadata.canonical_bytes_verified()
        {
            return Err(SqliteStorageError::InvalidStoredSyncOperation);
        }
        let bytes = metadata
            .canonical_payload_bytes()
            .ok_or(SqliteStorageError::InvalidStoredSyncOperation)?;
        let measurement = cultureops_core::decode_measurement_v2(bytes)
            .map_err(|_| SqliteStorageError::InvalidStoredSyncOperation)?;
        if measurement.id() != stored {
            return Err(SqliteStorageError::SyncOperationPayloadMismatch);
        }
        Ok(measurement)
    }
}

fn build_sync_operation<Payload: SqliteSyncPayload>(
    id: String,
    payload: String,
    scope: &LocalStorageScope,
    metadata: Option<SyncPayloadMetadata>,
) -> Result<SyncOperation<Payload>, SqliteStorageError> {
    let id =
        SyncOperationId::parse(id).map_err(|_| SqliteStorageError::InvalidStoredSyncOperation)?;
    let decoded = Payload::decode_from_storage(&payload, metadata.clone())?;
    Ok(match metadata {
        Some(metadata) => SyncOperation::new_versioned(id, scope.clone(), decoded, metadata),
        None => SyncOperation::new(id, scope.clone(), decoded),
    })
}

/// Errors returned by the SQLite local-storage adapter.
#[derive(Debug)]
pub enum SqliteStorageError {
    Sqlite(rusqlite::Error),
    UnsupportedSchemaVersion {
        found: i64,
        supported: i64,
    },
    SchemaVersionMetadataMismatch {
        user_version: i64,
        metadata_version: Option<i64>,
    },
    InvalidRecordType,
    InvalidRecordId,
    ContextScopeMismatch,
    RevisionConflict {
        expected: u64,
        actual: u64,
    },
    DuplicateMeasurementId,
    RevisionExhausted,
    InvalidStoredMeasurement,
    InvalidStoredSyncOperation,
    SyncOperationPayloadMismatch,
    SyncOperationNotFound,
    SyncAttemptTimestampRegression,
    InvalidSyncAttemptTimestamp,
    SyncAttemptCounterOverflow,
    SyncConflictAlreadyResolved,
    InvalidSyncDeliveryClaim,
    SyncDeliveryClaimNotOwned,
    SyncRetryDeadlineOverflow,
    InvalidStoredMaterialLot,
    InvalidStoredStockFulfillment,
    InvalidStoredEnvironmentalObservation,
    InvalidStoredEnvironmentalSensor,
    InvalidStoredEnvironmentalTelemetry,
    InvalidStoredCultivationRegister,
    InvalidStockFulfillmentAppend,
    InvalidStoredSatelliteEvidence,
    InvalidStoredSatelliteNdmi,
    InvalidStoredSatelliteNdvi,
    InvalidSatelliteAssetReference,
}

#[test]
fn sqlite_contention_errors_are_classified_as_retryable_only_for_busy_and_locked() {
    let busy = SqliteStorageError::Sqlite(rusqlite::Error::SqliteFailure(
        rusqlite::ffi::Error {
            code: rusqlite::ffi::ErrorCode::DatabaseBusy,
            extended_code: rusqlite::ffi::SQLITE_BUSY,
        },
        None,
    ));
    let locked = SqliteStorageError::Sqlite(rusqlite::Error::SqliteFailure(
        rusqlite::ffi::Error {
            code: rusqlite::ffi::ErrorCode::DatabaseLocked,
            extended_code: rusqlite::ffi::SQLITE_LOCKED,
        },
        None,
    ));
    let constraint = SqliteStorageError::Sqlite(rusqlite::Error::SqliteFailure(
        rusqlite::ffi::Error {
            code: rusqlite::ffi::ErrorCode::ConstraintViolation,
            extended_code: rusqlite::ffi::SQLITE_CONSTRAINT_UNIQUE,
        },
        None,
    ));

    assert!(busy.is_retryable_contention());
    assert!(locked.is_retryable_contention());
    assert!(!constraint.is_retryable_contention());
    assert!(!SqliteStorageError::InvalidRecordId.is_retryable_contention());
}

impl SqliteStorageError {
    /// Returns true only for SQLite lock-contention errors that may be retried
    /// after the competing transaction releases its lock.
    ///
    /// Constraint violations, malformed data, I/O failures, and domain errors
    /// are not transient contention and must not be retried automatically.
    pub fn is_retryable_contention(&self) -> bool {
        match self {
            Self::Sqlite(rusqlite::Error::SqliteFailure(error, _)) => matches!(
                error.code,
                rusqlite::ffi::ErrorCode::DatabaseBusy | rusqlite::ffi::ErrorCode::DatabaseLocked
            ),
            _ => false,
        }
    }
}

impl std::fmt::Display for SqliteStorageError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Sqlite(error) => write!(formatter, "SQLite storage error: {error}"),
            Self::UnsupportedSchemaVersion { found, supported } => write!(
                formatter,
                "database schema version {found} is newer than supported version {supported}"
            ),
            Self::SchemaVersionMetadataMismatch { user_version, metadata_version } => write!(
                formatter,
                "SQLite user_version {user_version} does not match local metadata schema version {metadata_version:?}"
            ),
            Self::InvalidRecordType => formatter.write_str("record type must not be blank"),
            Self::InvalidRecordId => formatter.write_str("record ID must not be blank"),
            Self::ContextScopeMismatch => formatter.write_str(
                "application context does not match the transaction's local storage scope",
            ),
            Self::RevisionConflict { expected, actual } => write!(
                formatter,
                "measurement history revision conflict: expected {expected}, found {actual}"
            ),
            Self::DuplicateMeasurementId => {
                formatter.write_str("measurement ID already exists in this target history")
            }
            Self::RevisionExhausted => {
                formatter.write_str("measurement history revision is exhausted")
            }
            Self::InvalidStoredMeasurement => {
                formatter.write_str("stored measurement data failed domain validation")
            }
            Self::InvalidStoredSyncOperation => {
                formatter.write_str("stored synchronization operation is invalid")
            }
            Self::SyncOperationPayloadMismatch => formatter
                .write_str("synchronization operation ID already exists with a different payload"),
            Self::SyncOperationNotFound => {
                formatter.write_str("synchronization operation does not exist in this scope")
            }
            Self::SyncAttemptTimestampRegression => {
                formatter.write_str("synchronization attempt timestamp cannot move backwards")
            }
            Self::InvalidSyncAttemptTimestamp => formatter.write_str(
                "synchronization attempt timestamp must be a non-negative Unix timestamp",
            ),
            Self::SyncAttemptCounterOverflow => {
                formatter.write_str("synchronization attempt counter is exhausted")
            }
            Self::SyncConflictAlreadyResolved => {
                formatter.write_str("synchronization conflict already has a different resolution")
            }
            Self::InvalidSyncDeliveryClaim => formatter.write_str(
                "synchronization delivery claim requires a non-empty owner and a positive lease",
            ),
            Self::SyncDeliveryClaimNotOwned => formatter.write_str(
                "synchronization delivery claim is expired or owned by another worker",
            ),
            Self::SyncRetryDeadlineOverflow => formatter.write_str(
                "server retry deadline exceeds the supported Unix timestamp range",
            ),
            Self::InvalidStoredMaterialLot => formatter.write_str(
                "stored material lot is invalid or references an unknown catalogue material",
            ),
            Self::InvalidStoredStockFulfillment => formatter.write_str(
                "stored stock fulfillment data failed domain validation",
            ),
            Self::InvalidStoredEnvironmentalObservation => formatter.write_str(
                "stored environmental observation failed domain validation",
            ),
            Self::InvalidStoredEnvironmentalSensor => {
                formatter.write_str("stored environmental sensor failed domain validation")
            }
            Self::InvalidStoredEnvironmentalTelemetry => {
                formatter.write_str("stored environmental telemetry failed domain validation")
            }
            Self::InvalidStoredCultivationRegister => {
                formatter.write_str("stored cultivation register failed domain validation")
            }
            Self::InvalidStockFulfillmentAppend => formatter.write_str(
                "stock fulfillment append failed domain validation",
            ),
            Self::InvalidStoredSatelliteEvidence => {
                formatter.write_str("stored satellite scene evidence failed domain validation")
            },
            Self::InvalidStoredSatelliteNdmi => {
                formatter.write_str("stored satellite NDMI product failed domain validation")
            }
            Self::InvalidStoredSatelliteNdvi => {
                formatter.write_str("stored satellite NDVI product failed domain validation")
            },
            Self::InvalidSatelliteAssetReference => {
                formatter.write_str("stored satellite asset reference is invalid")
            }
        }
    }
}

impl std::error::Error for SqliteStorageError {}

impl From<rusqlite::Error> for SqliteStorageError {
    fn from(error: rusqlite::Error) -> Self {
        Self::Sqlite(error)
    }
}

/// A path-free reference to an immutable content-addressed satellite asset.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StoredSatelliteAssetReference {
    scene_id: String,
    asset_key: String,
    sha256: String,
    size_bytes: u64,
}

impl StoredSatelliteAssetReference {
    pub fn scene_id(&self) -> &str {
        &self.scene_id
    }
    pub fn asset_key(&self) -> &str {
        &self.asset_key
    }
    pub fn sha256(&self) -> &str {
        &self.sha256
    }
    pub fn size_bytes(&self) -> u64 {
        self.size_bytes
    }
}

fn satellite_asset_record_id(scene_id: &str, asset_key: &str) -> String {
    format!(
        "{}:{}{}:{}",
        scene_id.len(),
        scene_id,
        asset_key.len(),
        asset_key
    )
}

fn validate_satellite_asset_reference(
    scene_id: &str,
    asset_key: &str,
    sha256: &str,
) -> Result<(), SqliteStorageError> {
    if scene_id.trim().is_empty()
        || scene_id.chars().any(char::is_control)
        || asset_key.trim().is_empty()
        || asset_key.chars().any(char::is_control)
        || sha256.len() != 64
        || !sha256
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        return Err(SqliteStorageError::InvalidSatelliteAssetReference);
    }
    Ok(())
}

/// Opens the database at a path supplied by the host platform.
///
/// Android and desktop hosts should pass a private application-data path.
/// The adapter never chooses a global or shared filesystem location itself.
pub struct SqliteLocalStore {
    path: PathBuf,
}

/// Safe, payload-free projection of one durable outbox operation for a local inbox.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SqliteSyncInboxEntry {
    pub operation_id: String,
    pub phase: SyncOperationPhaseKind,
    pub attempt_count: u32,
    pub last_attempt_at: Option<i64>,
    pub delivery_lease_expires_at: Option<i64>,
    pub retry_not_before: Option<i64>,
}

/// Exact compare-and-swap inputs for persisting a server retry deadline.
pub struct SqliteRetryClaimSchedule<'a> {
    pub scope: &'a LocalStorageScope,
    pub operation_id: &'a SyncOperationId,
    pub owner_token: &'a str,
    pub expected_lease_expires_at: i64,
    pub response_received_at: i64,
    pub retry_after_seconds: Option<u64>,
}

const CURRENT_SCHEMA_VERSION: i64 = 12;

impl SqliteLocalStore {
    pub fn open(path: impl AsRef<Path>) -> Result<Self, SqliteStorageError> {
        let path = path.as_ref().to_path_buf();
        let mut connection = Connection::open(&path)?;
        connection.busy_timeout(Duration::from_secs(5))?;
        connection.pragma_update(None, "foreign_keys", "ON")?;

        // Reject databases created by a newer application before changing
        // persistent journal settings or attempting any migration.
        let observed_version: i64 =
            connection.pragma_query_value(None, "user_version", |row| row.get(0))?;
        if observed_version > CURRENT_SCHEMA_VERSION {
            return Err(SqliteStorageError::UnsupportedSchemaVersion {
                found: observed_version,
                supported: CURRENT_SCHEMA_VERSION,
            });
        }

        // The common case must remain read-only: opening an already-current
        // database must not contend with an unrelated writer.
        connection.pragma_update(None, "journal_mode", "WAL")?;
        if observed_version == CURRENT_SCHEMA_VERSION {
            let metadata_version: Option<String> = connection
                .query_row(
                    "SELECT value FROM local_storage_metadata WHERE key = 'schema_version'",
                    [],
                    |row| row.get(0),
                )
                .optional()?;
            let metadata_version = metadata_version.and_then(|value| value.parse::<i64>().ok());
            if metadata_version != Some(CURRENT_SCHEMA_VERSION) {
                return Err(SqliteStorageError::SchemaVersionMetadataMismatch {
                    user_version: observed_version,
                    metadata_version,
                });
            }
            return Ok(Self { path });
        }

        // For migrations, acquire the write lock first and re-read the version
        // under that lock. Another opener may have completed migration since
        // the preliminary read above.
        let migration =
            connection.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let schema_version: i64 =
            migration.pragma_query_value(None, "user_version", |row| row.get(0))?;
        if schema_version > CURRENT_SCHEMA_VERSION {
            return Err(SqliteStorageError::UnsupportedSchemaVersion {
                found: schema_version,
                supported: CURRENT_SCHEMA_VERSION,
            });
        }
        if schema_version == CURRENT_SCHEMA_VERSION {
            let metadata_version: Option<String> = migration
                .query_row(
                    "SELECT value FROM local_storage_metadata WHERE key = 'schema_version'",
                    [],
                    |row| row.get(0),
                )
                .optional()?;
            let metadata_version = metadata_version.and_then(|value| value.parse::<i64>().ok());
            if metadata_version != Some(CURRENT_SCHEMA_VERSION) {
                return Err(SqliteStorageError::SchemaVersionMetadataMismatch {
                    user_version: schema_version,
                    metadata_version,
                });
            }
            migration.commit()?;
            return Ok(Self { path });
        }

        if schema_version < 1 {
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
                ",
            )?;
        }

        if schema_version < 2 {
            migration.execute_batch(
                "
                CREATE TABLE IF NOT EXISTS measurement_histories (
                    user_id TEXT NOT NULL CHECK(length(trim(user_id)) > 0),
                    organization_id TEXT NOT NULL CHECK(length(trim(organization_id)) > 0),
                    target_type TEXT NOT NULL CHECK(target_type IN ('culture', 'sample')),
                    target_id TEXT NOT NULL CHECK(length(trim(target_id)) > 0),
                    revision INTEGER NOT NULL CHECK(revision >= 0),
                    PRIMARY KEY (user_id, organization_id, target_type, target_id)
                ) WITHOUT ROWID;

                CREATE TABLE IF NOT EXISTS measurement_records (
                    user_id TEXT NOT NULL,
                    organization_id TEXT NOT NULL,
                    target_type TEXT NOT NULL,
                    target_id TEXT NOT NULL,
                    measurement_id TEXT NOT NULL CHECK(length(trim(measurement_id)) > 0),
                    append_order INTEGER NOT NULL CHECK(append_order >= 0),
                    variable_code TEXT NOT NULL CHECK(length(trim(variable_code)) > 0),
                    value REAL NOT NULL,
                    unit_code TEXT NOT NULL CHECK(length(trim(unit_code)) > 0),
                    measured_at INTEGER NOT NULL,
                    method_code TEXT,
                    instrument_id TEXT,
                    PRIMARY KEY (
                        user_id, organization_id, target_type, target_id, measurement_id
                    ),
                    UNIQUE (
                        user_id, organization_id, target_type, target_id, append_order
                    ),
                    UNIQUE (user_id, organization_id, measurement_id),
                    FOREIGN KEY (user_id, organization_id, target_type, target_id)
                        REFERENCES measurement_histories (
                            user_id, organization_id, target_type, target_id
                        ) ON DELETE CASCADE
                ) WITHOUT ROWID;

                INSERT INTO local_storage_metadata (key, value)
                VALUES ('schema_version', '2')
                ON CONFLICT(key) DO UPDATE SET value = excluded.value;
                ",
            )?;
            migration.pragma_update(None, "user_version", 2)?;
        }

        if schema_version < 3 {
            migration.execute_batch(
                "
                CREATE TABLE IF NOT EXISTS sync_outbox (
                    sequence INTEGER PRIMARY KEY AUTOINCREMENT,
                    user_id TEXT NOT NULL CHECK(length(trim(user_id)) > 0),
                    organization_id TEXT NOT NULL CHECK(length(trim(organization_id)) > 0),
                    operation_id TEXT NOT NULL CHECK(length(trim(operation_id)) > 0),
                    payload TEXT NOT NULL,
                    state TEXT NOT NULL CHECK(state IN ('pending', 'acknowledged', 'conflicted')),
                    conflict_kind TEXT CHECK(
                        conflict_kind IS NULL OR conflict_kind IN (
                            'concurrent_modification', 'deleted_remotely', 'permission_revoked'
                        )
                    ),
                    UNIQUE (user_id, organization_id, operation_id),
                    CHECK (
                        (state = 'conflicted' AND conflict_kind IS NOT NULL)
                        OR (state <> 'conflicted' AND conflict_kind IS NULL)
                    )
                );
                CREATE INDEX IF NOT EXISTS sync_outbox_pending_order
                    ON sync_outbox(user_id, organization_id, state, sequence);
                INSERT INTO local_storage_metadata (key, value)
                VALUES ('schema_version', '3')
                ON CONFLICT(key) DO UPDATE SET value = excluded.value;
                ",
            )?;
            migration.pragma_update(None, "user_version", 3)?;
        }

        if schema_version < 4 {
            migration.execute_batch(
                "
                ALTER TABLE sync_outbox
                    ADD COLUMN attempt_count INTEGER NOT NULL DEFAULT 0
                    CHECK(attempt_count >= 0 AND attempt_count <= 4294967295);
                ALTER TABLE sync_outbox
                    ADD COLUMN last_attempt_at INTEGER
                    CHECK(last_attempt_at IS NULL OR last_attempt_at >= 0);
                INSERT INTO local_storage_metadata (key, value)
                VALUES ('schema_version', '4')
                ON CONFLICT(key) DO UPDATE SET value = excluded.value;
                ",
            )?;
            migration.pragma_update(None, "user_version", 4)?;
        }

        if schema_version < 5 {
            migration.execute_batch(
                "
                CREATE TABLE IF NOT EXISTS sync_conflict_resolutions (
                    user_id TEXT NOT NULL,
                    organization_id TEXT NOT NULL,
                    conflicted_operation_id TEXT NOT NULL,
                    resolution_kind TEXT NOT NULL CHECK(
                        resolution_kind IN ('retry_with_replacement', 'discard_local')
                    ),
                    replacement_operation_id TEXT,
                    resolved_at INTEGER NOT NULL CHECK(resolved_at >= 0),
                    PRIMARY KEY (user_id, organization_id, conflicted_operation_id),
                    FOREIGN KEY (user_id, organization_id, conflicted_operation_id)
                        REFERENCES sync_outbox(user_id, organization_id, operation_id),
                    FOREIGN KEY (user_id, organization_id, replacement_operation_id)
                        REFERENCES sync_outbox(user_id, organization_id, operation_id),
                    CHECK (
                        (
                            resolution_kind = 'retry_with_replacement'
                            AND replacement_operation_id IS NOT NULL
                        )
                        OR (resolution_kind = 'discard_local' AND replacement_operation_id IS NULL)
                    ),
                    CHECK (
                        replacement_operation_id IS NULL
                        OR replacement_operation_id <> conflicted_operation_id
                    )
                ) WITHOUT ROWID;
                INSERT INTO local_storage_metadata (key, value)
                VALUES ('schema_version', '5')
                ON CONFLICT(key) DO UPDATE SET value = excluded.value;
                ",
            )?;
            migration.pragma_update(None, "user_version", 5)?;
        }

        if schema_version < 6 {
            migration.execute_batch(
                "
                ALTER TABLE sync_outbox ADD COLUMN payload_kind TEXT;
                ALTER TABLE sync_outbox ADD COLUMN payload_schema_version INTEGER
                    CHECK(payload_schema_version IS NULL OR payload_schema_version > 0);
                ALTER TABLE sync_outbox ADD COLUMN digest_algorithm TEXT;
                ALTER TABLE sync_outbox ADD COLUMN canonicalization TEXT;
                ALTER TABLE sync_outbox ADD COLUMN payload_digest TEXT
                    CHECK(payload_digest IS NULL OR length(payload_digest) = 64);
                INSERT INTO local_storage_metadata (key, value)
                VALUES ('schema_version', '6')
                ON CONFLICT(key) DO UPDATE SET value = excluded.value;
                ",
            )?;
            migration.pragma_update(None, "user_version", 6)?;
        }

        if schema_version < 7 {
            migration.execute_batch(
                "
                ALTER TABLE sync_outbox ADD COLUMN canonical_payload BLOB;
                INSERT INTO local_storage_metadata (key, value)
                VALUES ('schema_version', '7')
                ON CONFLICT(key) DO UPDATE SET value = excluded.value;
                ",
            )?;
            migration.pragma_update(None, "user_version", 7)?;
        }

        if schema_version < 8 {
            migration.execute_batch(
                "
                ALTER TABLE sync_outbox ADD COLUMN claim_token TEXT
                    CHECK(claim_token IS NULL OR length(trim(claim_token)) > 0);
                ALTER TABLE sync_outbox ADD COLUMN claim_expires_at INTEGER
                    CHECK(claim_expires_at IS NULL OR claim_expires_at >= 0);
                CREATE TRIGGER sync_outbox_claim_pair_insert
                BEFORE INSERT ON sync_outbox
                WHEN (NEW.claim_token IS NULL) <> (NEW.claim_expires_at IS NULL)
                BEGIN
                    SELECT RAISE(ABORT, 'sync delivery claim fields must be set together');
                END;
                CREATE TRIGGER sync_outbox_claim_pair_update
                BEFORE UPDATE OF claim_token, claim_expires_at ON sync_outbox
                WHEN (NEW.claim_token IS NULL) <> (NEW.claim_expires_at IS NULL)
                BEGIN
                    SELECT RAISE(ABORT, 'sync delivery claim fields must be set together');
                END;
                INSERT INTO local_storage_metadata (key, value)
                VALUES ('schema_version', '8')
                ON CONFLICT(key) DO UPDATE SET value = excluded.value;
                ",
            )?;
            migration.pragma_update(None, "user_version", 8)?;
        }

        if schema_version < 9 {
            migration.execute_batch(
                "
                CREATE TABLE sync_outbox_rejections (
                    user_id TEXT NOT NULL,
                    organization_id TEXT NOT NULL,
                    operation_id TEXT NOT NULL,
                    rejection_code TEXT NOT NULL CHECK(rejection_code IN (
                        'unsupported_protocol_version',
                        'unsupported_payload_schema',
                        'invalid_envelope',
                        'payload_digest_mismatch',
                        'operation_id_payload_mismatch'
                    )),
                    rejected_at INTEGER NOT NULL CHECK(rejected_at >= 0),
                    PRIMARY KEY (user_id, organization_id, operation_id),
                    FOREIGN KEY (user_id, organization_id, operation_id)
                        REFERENCES sync_outbox(user_id, organization_id, operation_id)
                        ON DELETE CASCADE
                ) WITHOUT ROWID;
                INSERT INTO local_storage_metadata (key, value)
                VALUES ('schema_version', '9')
                ON CONFLICT(key) DO UPDATE SET value = excluded.value;
                ",
            )?;
            migration.pragma_update(None, "user_version", 9)?;
        }

        if schema_version < 10 {
            migration.execute_batch(
                "
                CREATE TABLE material_lots (
                    user_id TEXT NOT NULL CHECK(length(trim(user_id)) > 0),
                    organization_id TEXT NOT NULL CHECK(length(trim(organization_id)) > 0),
                    lot_id TEXT NOT NULL CHECK(length(trim(lot_id)) > 0),
                    material_id TEXT NOT NULL CHECK(length(trim(material_id)) > 0),
                    lot_code TEXT NOT NULL CHECK(length(trim(lot_code)) > 0),
                    received_at INTEGER NOT NULL,
                    expires_at INTEGER,
                    quantity REAL NOT NULL CHECK(quantity > 0),
                    unit_code TEXT NOT NULL CHECK(length(trim(unit_code)) > 0),
                    PRIMARY KEY (user_id, organization_id, lot_id),
                    CHECK(expires_at IS NULL OR expires_at >= received_at)
                ) WITHOUT ROWID;
                INSERT INTO local_storage_metadata (key, value)
                VALUES ('schema_version', '10')
                ON CONFLICT(key) DO UPDATE SET value = excluded.value;
                ",
            )?;
            migration.pragma_update(None, "user_version", 10)?;
        }

        if schema_version < 11 {
            migration.execute_batch(
                "
                CREATE TABLE stock_fulfillment_revisions (
                    user_id TEXT NOT NULL CHECK(length(trim(user_id)) > 0),
                    organization_id TEXT NOT NULL CHECK(length(trim(organization_id)) > 0),
                    revision INTEGER NOT NULL CHECK(revision >= 0),
                    PRIMARY KEY (user_id, organization_id)
                ) WITHOUT ROWID;

                CREATE TABLE stock_movements (
                    append_order INTEGER PRIMARY KEY AUTOINCREMENT,
                    user_id TEXT NOT NULL CHECK(length(trim(user_id)) > 0),
                    organization_id TEXT NOT NULL CHECK(length(trim(organization_id)) > 0),
                    movement_id TEXT NOT NULL CHECK(length(trim(movement_id)) > 0),
                    lot_id TEXT NOT NULL CHECK(length(trim(lot_id)) > 0),
                    kind TEXT NOT NULL CHECK(kind IN ('consumed', 'lost', 'adjustment')),
                    quantity_delta REAL NOT NULL CHECK(quantity_delta <> 0),
                    occurred_at INTEGER NOT NULL,
                    reason TEXT,
                    UNIQUE (user_id, organization_id, movement_id),
                    UNIQUE (user_id, organization_id, append_order),
                    FOREIGN KEY (user_id, organization_id, lot_id)
                        REFERENCES material_lots (user_id, organization_id, lot_id)
                );

                CREATE TABLE stock_reservation_events (
                    append_order INTEGER PRIMARY KEY AUTOINCREMENT,
                    user_id TEXT NOT NULL CHECK(length(trim(user_id)) > 0),
                    organization_id TEXT NOT NULL CHECK(length(trim(organization_id)) > 0),
                    event_id TEXT NOT NULL CHECK(length(trim(event_id)) > 0),
                    reservation_id TEXT NOT NULL CHECK(length(trim(reservation_id)) > 0),
                    lot_id TEXT NOT NULL CHECK(length(trim(lot_id)) > 0),
                    kind TEXT NOT NULL CHECK(kind IN ('reserved', 'released')),
                    quantity REAL NOT NULL CHECK(quantity >= 0),
                    occurred_at INTEGER NOT NULL,
                    UNIQUE (user_id, organization_id, event_id),
                    UNIQUE (user_id, organization_id, append_order),
                    FOREIGN KEY (user_id, organization_id, lot_id)
                        REFERENCES material_lots (user_id, organization_id, lot_id)
                );

                CREATE TABLE stock_allocation_events (
                    append_order INTEGER PRIMARY KEY AUTOINCREMENT,
                    user_id TEXT NOT NULL CHECK(length(trim(user_id)) > 0),
                    organization_id TEXT NOT NULL CHECK(length(trim(organization_id)) > 0),
                    event_id TEXT NOT NULL CHECK(length(trim(event_id)) > 0),
                    allocation_id TEXT NOT NULL CHECK(length(trim(allocation_id)) > 0),
                    reservation_id TEXT NOT NULL CHECK(length(trim(reservation_id)) > 0),
                    operation_id TEXT NOT NULL CHECK(length(trim(operation_id)) > 0),
                    kind TEXT NOT NULL CHECK(kind IN ('allocated', 'released')),
                    quantity REAL NOT NULL CHECK(quantity >= 0),
                    occurred_at INTEGER NOT NULL,
                    UNIQUE (user_id, organization_id, event_id),
                    UNIQUE (user_id, organization_id, append_order)
                );

                CREATE TABLE stock_consumption_links (
                    append_order INTEGER PRIMARY KEY AUTOINCREMENT,
                    user_id TEXT NOT NULL CHECK(length(trim(user_id)) > 0),
                    organization_id TEXT NOT NULL CHECK(length(trim(organization_id)) > 0),
                    allocation_id TEXT NOT NULL CHECK(length(trim(allocation_id)) > 0),
                    movement_id TEXT NOT NULL CHECK(length(trim(movement_id)) > 0),
                    UNIQUE (user_id, organization_id, movement_id),
                    UNIQUE (user_id, organization_id, append_order),
                    FOREIGN KEY (user_id, organization_id, movement_id)
                        REFERENCES stock_movements (user_id, organization_id, movement_id)
                );

                CREATE INDEX stock_movements_scope_order
                    ON stock_movements(user_id, organization_id, append_order);
                CREATE INDEX stock_reservation_events_scope_order
                    ON stock_reservation_events(user_id, organization_id, append_order);
                CREATE INDEX stock_allocation_events_scope_order
                    ON stock_allocation_events(user_id, organization_id, append_order);
                CREATE INDEX stock_consumption_links_scope_order
                    ON stock_consumption_links(user_id, organization_id, append_order);

                INSERT INTO local_storage_metadata (key, value)
                VALUES ('schema_version', '11')
                ON CONFLICT(key) DO UPDATE SET value = excluded.value;
                ",
            )?;
            migration.pragma_update(None, "user_version", 11)?;
        }

        if schema_version < 12 {
            migration.execute_batch(
                "
                ALTER TABLE sync_outbox ADD COLUMN retry_not_before INTEGER
                    CHECK(retry_not_before IS NULL OR retry_not_before >= 0);
                INSERT INTO local_storage_metadata (key, value)
                VALUES ('schema_version', '12')
                ON CONFLICT(key) DO UPDATE SET value = excluded.value;
                ",
            )?;
            migration.pragma_update(None, "user_version", 12)?;
        }

        let metadata_version: Option<String> = migration
            .query_row(
                "SELECT value FROM local_storage_metadata WHERE key = 'schema_version'",
                [],
                |row| row.get(0),
            )
            .optional()?;
        let metadata_version = metadata_version.and_then(|value| value.parse::<i64>().ok());
        if metadata_version != Some(CURRENT_SCHEMA_VERSION) {
            return Err(SqliteStorageError::SchemaVersionMetadataMismatch {
                user_version: CURRENT_SCHEMA_VERSION,
                metadata_version,
            });
        }

        migration.commit()?;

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

impl SqliteLocalStore {
    /// Lists durable outbox operations without exposing payloads or claim-owner tokens.
    ///
    /// Rows are returned in original enqueue order and remain scoped to the
    /// supplied user/organization partition.
    pub fn sync_inbox_entries(
        &self,
        transaction: &mut SqliteTransaction,
        scope: &LocalStorageScope,
        limit: usize,
    ) -> Result<Vec<SqliteSyncInboxEntry>, SqliteStorageError> {
        ensure_sync_scope(transaction, scope)?;
        let limit = i64::try_from(limit).unwrap_or(i64::MAX);
        let mut statement = transaction.connection.prepare(
            "SELECT operation_id, attempt_count, last_attempt_at,
                    claim_expires_at, retry_not_before
             FROM sync_outbox
             WHERE user_id = ?1 AND organization_id = ?2
             ORDER BY sequence ASC
             LIMIT ?3",
        )?;
        let rows = statement.query_map(
            params![transaction.user_id, transaction.organization_id, limit],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, Option<i64>>(2)?,
                    row.get::<_, Option<i64>>(3)?,
                    row.get::<_, Option<i64>>(4)?,
                ))
            },
        )?;
        let rows = rows.collect::<Result<Vec<_>, _>>()?;
        drop(statement);
        let mut entries = Vec::new();
        for (operation_id, attempts, last_attempt_at, lease_expires_at, retry_not_before) in rows {
            let attempt_count = u32::try_from(attempts)
                .map_err(|_| SqliteStorageError::InvalidStoredSyncOperation)?;
            let id = SyncOperationId::parse(&operation_id)
                .map_err(|_| SqliteStorageError::InvalidStoredSyncOperation)?;
            let phase = self
                .sync_operation_phase(transaction, scope, &id)?
                .ok_or(SqliteStorageError::InvalidStoredSyncOperation)?;
            entries.push(SqliteSyncInboxEntry {
                operation_id,
                phase,
                attempt_count,
                last_attempt_at,
                delivery_lease_expires_at: lease_expires_at,
                retry_not_before,
            });
        }
        Ok(entries)
    }

    /// Reads the durable phase of one operation inside the caller's fresh transaction.
    /// The result distinguishes pending, acknowledged, conflicted, rejected, and missing
    /// operations. Only rejection timestamps are stored in schema v9; this phase-kind
    /// projection never fabricates acknowledgement or conflict timestamps.
    pub fn sync_operation_phase(
        &self,
        transaction: &mut SqliteTransaction,
        scope: &LocalStorageScope,
        operation_id: &SyncOperationId,
    ) -> Result<Option<SyncOperationPhaseKind>, SqliteStorageError> {
        ensure_sync_scope(transaction, scope)?;
        let row: Option<(String, Option<String>, Option<String>)> = transaction
            .connection
            .query_row(
                "SELECT state, conflict_kind,
                    (SELECT rejection_code FROM sync_outbox_rejections
                     WHERE user_id = sync_outbox.user_id
                       AND organization_id = sync_outbox.organization_id
                       AND operation_id = sync_outbox.operation_id)
                 FROM sync_outbox
                 WHERE user_id = ?1 AND organization_id = ?2 AND operation_id = ?3",
                params![
                    transaction.user_id,
                    transaction.organization_id,
                    operation_id.as_str()
                ],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()?;

        let Some((state, conflict_kind, rejection_code)) = row else {
            return Ok(None);
        };
        let phase = if let Some(code) = rejection_code.as_deref() {
            let code = match code {
                "unsupported_protocol_version" => {
                    SyncServerRejectionCode::UnsupportedProtocolVersion
                }
                "unsupported_payload_schema" => SyncServerRejectionCode::UnsupportedPayloadSchema,
                "invalid_envelope" => SyncServerRejectionCode::InvalidEnvelope,
                "payload_digest_mismatch" => SyncServerRejectionCode::PayloadDigestMismatch,
                "operation_id_payload_mismatch" => {
                    SyncServerRejectionCode::OperationIdPayloadMismatch
                }
                _ => return Err(SqliteStorageError::InvalidStoredSyncOperation),
            };
            SyncOperationPhaseKind::Rejected { code }
        } else {
            match state.as_str() {
                "pending" if conflict_kind.is_none() => SyncOperationPhaseKind::Pending,
                "acknowledged" if conflict_kind.is_none() => SyncOperationPhaseKind::Acknowledged,
                "conflicted" => {
                    let kind = match conflict_kind.as_deref() {
                        Some("concurrent_modification") => SyncConflictKind::ConcurrentModification,
                        Some("deleted_remotely") => SyncConflictKind::DeletedRemotely,
                        Some("permission_revoked") => SyncConflictKind::PermissionRevoked,
                        _ => return Err(SqliteStorageError::InvalidStoredSyncOperation),
                    };
                    SyncOperationPhaseKind::Conflicted { kind }
                }
                _ => return Err(SqliteStorageError::InvalidStoredSyncOperation),
            }
        };
        Ok(Some(phase))
    }

    /// Atomically reserves one pending outbox operation for a worker.
    ///
    /// The claim and retry-attempt metadata are committed by the caller's
    /// transaction before any network dispatch. An expired claim can be
    /// replaced; a live claim cannot. Owner tokens must be unique per worker
    /// attempt and must be generated by the runtime, not by this storage layer.
    pub fn claim_delivery(
        &self,
        transaction: &mut SqliteTransaction,
        scope: &LocalStorageScope,
        operation_id: &SyncOperationId,
        owner_token: &str,
        now: i64,
        lease_duration_seconds: i64,
    ) -> Result<bool, SqliteStorageError> {
        ensure_sync_scope(transaction, scope)?;
        if owner_token.trim().is_empty() || lease_duration_seconds <= 0 {
            return Err(SqliteStorageError::InvalidSyncDeliveryClaim);
        }
        if now < 0 {
            return Err(SqliteStorageError::InvalidSyncAttemptTimestamp);
        }
        let expires_at = now
            .checked_add(lease_duration_seconds)
            .filter(|expires_at| *expires_at > now)
            .ok_or(SqliteStorageError::InvalidSyncDeliveryClaim)?;

        let changed = transaction.connection.execute(
            "
            UPDATE sync_outbox
            SET claim_token = ?4,
                claim_expires_at = ?5,
                retry_not_before = NULL,
                attempt_count = attempt_count + 1,
                last_attempt_at = ?6
            WHERE user_id = ?1 AND organization_id = ?2
              AND operation_id = ?3 AND state = 'pending'
              AND NOT EXISTS (SELECT 1 FROM sync_outbox_rejections r
                  WHERE r.user_id = sync_outbox.user_id
                    AND r.organization_id = sync_outbox.organization_id
                    AND r.operation_id = sync_outbox.operation_id)
              AND attempt_count < 4294967295
              AND (last_attempt_at IS NULL OR last_attempt_at <= ?6)
              AND (claim_token IS NULL OR claim_expires_at <= ?6)
              AND (retry_not_before IS NULL OR retry_not_before <= ?6)
              AND NOT EXISTS (
                  SELECT 1 FROM sync_outbox AS earlier
                  WHERE earlier.user_id = sync_outbox.user_id
                    AND earlier.organization_id = sync_outbox.organization_id
                    AND earlier.state = 'pending'
                    AND NOT EXISTS (SELECT 1 FROM sync_outbox_rejections r
                        WHERE r.user_id = earlier.user_id
                          AND r.organization_id = earlier.organization_id
                          AND r.operation_id = earlier.operation_id)
                    AND earlier.sequence < sync_outbox.sequence
              )
            ",
            params![
                transaction.user_id,
                transaction.organization_id,
                operation_id.as_str(),
                owner_token,
                expires_at,
                now
            ],
        )?;
        Ok(changed == 1)
    }

    /// Persists the server's absolute retry deadline and releases this exact
    /// live claim in one conditional update. A missing hint clears any previous
    /// server deadline while preserving local exponential backoff.
    pub fn schedule_retry_claimed(
        &self,
        transaction: &mut SqliteTransaction,
        schedule: SqliteRetryClaimSchedule<'_>,
    ) -> Result<i64, SqliteStorageError> {
        let SqliteRetryClaimSchedule {
            scope,
            operation_id,
            owner_token,
            expected_lease_expires_at,
            response_received_at,
            retry_after_seconds,
        } = schedule;
        ensure_sync_scope(transaction, scope)?;
        if owner_token.trim().is_empty() {
            return Err(SqliteStorageError::InvalidSyncDeliveryClaim);
        }
        if response_received_at < 0 {
            return Err(SqliteStorageError::InvalidSyncAttemptTimestamp);
        }
        let retry_not_before = retry_after_seconds
            .map(|seconds| {
                let seconds = i64::try_from(seconds)
                    .map_err(|_| SqliteStorageError::SyncRetryDeadlineOverflow)?;
                response_received_at
                    .checked_add(seconds)
                    .ok_or(SqliteStorageError::SyncRetryDeadlineOverflow)
            })
            .transpose()?;

        let changed = transaction.connection.execute(
            "
            UPDATE sync_outbox
            SET retry_not_before = ?5, last_attempt_at = ?6,
                claim_token = NULL, claim_expires_at = NULL
            WHERE user_id = ?1 AND organization_id = ?2
              AND operation_id = ?3 AND state = 'pending'
              AND claim_token = ?4 AND claim_expires_at = ?7
              AND claim_expires_at > ?6 AND last_attempt_at <= ?6
              AND NOT EXISTS (SELECT 1 FROM sync_outbox_rejections r
                  WHERE r.user_id = sync_outbox.user_id
                    AND r.organization_id = sync_outbox.organization_id
                    AND r.operation_id = sync_outbox.operation_id)
            ",
            params![
                transaction.user_id,
                transaction.organization_id,
                operation_id.as_str(),
                owner_token,
                retry_not_before,
                response_received_at,
                expected_lease_expires_at
            ],
        )?;
        if changed != 1 {
            return Err(SqliteStorageError::SyncDeliveryClaimNotOwned);
        }
        Ok(retry_not_before.unwrap_or(response_received_at))
    }

    /// Acknowledges an operation only while the supplied worker still owns a
    /// live lease. Clearing the lease and changing the terminal state are one
    /// atomic SQLite update.
    pub fn acknowledge_claimed(
        &self,
        transaction: &mut SqliteTransaction,
        scope: &LocalStorageScope,
        operation_id: &SyncOperationId,
        owner_token: &str,
        acknowledged_at: i64,
    ) -> Result<(), SqliteStorageError> {
        ensure_sync_scope(transaction, scope)?;
        if owner_token.trim().is_empty() {
            return Err(SqliteStorageError::InvalidSyncDeliveryClaim);
        }
        if acknowledged_at < 0 {
            return Err(SqliteStorageError::InvalidSyncAttemptTimestamp);
        }
        let changed = transaction.connection.execute(
            "
            UPDATE sync_outbox
            SET state = 'acknowledged', claim_token = NULL, claim_expires_at = NULL
            WHERE user_id = ?1 AND organization_id = ?2
              AND operation_id = ?3 AND state = 'pending'
              AND NOT EXISTS (SELECT 1 FROM sync_outbox_rejections r
                  WHERE r.user_id = sync_outbox.user_id
                    AND r.organization_id = sync_outbox.organization_id
                    AND r.operation_id = sync_outbox.operation_id)
              AND claim_token = ?4 AND claim_expires_at > ?5
              AND last_attempt_at <= ?5
            ",
            params![
                transaction.user_id,
                transaction.organization_id,
                operation_id.as_str(),
                owner_token,
                acknowledged_at
            ],
        )?;
        if changed == 1 {
            Ok(())
        } else {
            Err(SqliteStorageError::SyncDeliveryClaimNotOwned)
        }
    }

    /// Records a conflict only for the current live lease owner.
    pub fn mark_conflict_claimed(
        &self,
        transaction: &mut SqliteTransaction,
        scope: &LocalStorageScope,
        conflict: SyncConflict,
        owner_token: &str,
        conflicted_at: i64,
    ) -> Result<(), SqliteStorageError> {
        ensure_sync_scope(transaction, scope)?;
        if owner_token.trim().is_empty() {
            return Err(SqliteStorageError::InvalidSyncDeliveryClaim);
        }
        if conflicted_at < 0 {
            return Err(SqliteStorageError::InvalidSyncAttemptTimestamp);
        }
        let kind = match conflict.kind() {
            SyncConflictKind::ConcurrentModification => "concurrent_modification",
            SyncConflictKind::DeletedRemotely => "deleted_remotely",
            SyncConflictKind::PermissionRevoked => "permission_revoked",
        };
        let changed = transaction.connection.execute(
            "
            UPDATE sync_outbox
            SET state = 'conflicted', conflict_kind = ?5,
                claim_token = NULL, claim_expires_at = NULL
            WHERE user_id = ?1 AND organization_id = ?2
              AND operation_id = ?3 AND state = 'pending'
              AND NOT EXISTS (SELECT 1 FROM sync_outbox_rejections r
                  WHERE r.user_id = sync_outbox.user_id
                    AND r.organization_id = sync_outbox.organization_id
                    AND r.operation_id = sync_outbox.operation_id)
              AND claim_token = ?4 AND claim_expires_at > ?6
              AND last_attempt_at <= ?6
            ",
            params![
                transaction.user_id,
                transaction.organization_id,
                conflict.operation_id().as_str(),
                owner_token,
                kind,
                conflicted_at
            ],
        )?;
        if changed == 1 {
            Ok(())
        } else {
            Err(SqliteStorageError::SyncDeliveryClaimNotOwned)
        }
    }

    /// Persists a permanent server rejection separately from conflict state.
    /// The marker is durable, scope-bound, and excludes the operation from all retries.
    pub fn mark_rejected_claimed(
        &self,
        transaction: &mut SqliteTransaction,
        scope: &LocalStorageScope,
        operation_id: &SyncOperationId,
        owner_token: &str,
        code: SyncServerRejectionCode,
        rejected_at: i64,
    ) -> Result<(), SqliteStorageError> {
        ensure_sync_scope(transaction, scope)?;
        if owner_token.trim().is_empty() {
            return Err(SqliteStorageError::InvalidSyncDeliveryClaim);
        }
        if rejected_at < 0 {
            return Err(SqliteStorageError::InvalidSyncAttemptTimestamp);
        }
        let rejection_code = match code {
            SyncServerRejectionCode::UnsupportedProtocolVersion => "unsupported_protocol_version",
            SyncServerRejectionCode::UnsupportedPayloadSchema => "unsupported_payload_schema",
            SyncServerRejectionCode::InvalidEnvelope => "invalid_envelope",
            SyncServerRejectionCode::PayloadDigestMismatch => "payload_digest_mismatch",
            SyncServerRejectionCode::OperationIdPayloadMismatch => "operation_id_payload_mismatch",
        };
        let changed = transaction.connection.execute(
            "
            INSERT INTO sync_outbox_rejections
                (user_id, organization_id, operation_id, rejection_code, rejected_at)
            SELECT user_id, organization_id, operation_id, ?5, ?6
            FROM sync_outbox
            WHERE user_id = ?1 AND organization_id = ?2 AND operation_id = ?3
              AND state = 'pending' AND claim_token = ?4
              AND claim_expires_at > ?6 AND last_attempt_at <= ?6
            ",
            params![
                transaction.user_id,
                transaction.organization_id,
                operation_id.as_str(),
                owner_token,
                rejection_code,
                rejected_at
            ],
        )?;
        if changed != 1 {
            return Err(SqliteStorageError::SyncDeliveryClaimNotOwned);
        }
        transaction.connection.execute(
            "UPDATE sync_outbox SET claim_token = NULL, claim_expires_at = NULL
             WHERE user_id = ?1 AND organization_id = ?2 AND operation_id = ?3",
            params![
                transaction.user_id,
                transaction.organization_id,
                operation_id.as_str()
            ],
        )?;
        Ok(())
    }
}

impl ApplicationUnitOfWork for SqliteLocalStore {
    type Error = SqliteStorageError;
    type Transaction = SqliteTransaction;

    fn begin(&self, context: &ApplicationContext) -> Result<Self::Transaction, Self::Error> {
        self.begin_local(&LocalStorageScope::from_context(context))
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

fn satellite_json_string_field<'a>(
    object: &'a serde_json::Value,
    key: &str,
) -> Result<&'a str, SqliteStorageError> {
    object
        .get(key)
        .and_then(serde_json::Value::as_str)
        .ok_or(SqliteStorageError::InvalidStoredSatelliteEvidence)
}

fn decode_satellite_scene_evidence(
    payload: &str,
) -> Result<cultureops_green_tech::SatelliteSceneEvidence, SqliteStorageError> {
    use cultureops_green_tech::{
        EnvironmentalProvider, SatelliteAssetDescriptor, SatelliteScene, SatelliteSceneEvidence,
    };

    let value: serde_json::Value = serde_json::from_str(payload)
        .map_err(|_| SqliteStorageError::InvalidStoredSatelliteEvidence)?;
    if value
        .get("schema_version")
        .and_then(serde_json::Value::as_u64)
        != Some(1)
    {
        return Err(SqliteStorageError::InvalidStoredSatelliteEvidence);
    }
    let scene_value = value
        .get("scene")
        .ok_or(SqliteStorageError::InvalidStoredSatelliteEvidence)?;
    let provider = match satellite_json_string_field(scene_value, "provider")? {
        "copernicus_sentinel2" => EnvironmentalProvider::CopernicusSentinel2,
        "earth_search_aws" => EnvironmentalProvider::EarthSearchAws,
        "nasa_modis" => EnvironmentalProvider::NasaModis,
        _ => return Err(SqliteStorageError::InvalidStoredSatelliteEvidence),
    };
    let acquired_at = scene_value
        .get("acquired_at")
        .and_then(serde_json::Value::as_i64)
        .ok_or(SqliteStorageError::InvalidStoredSatelliteEvidence)?;
    let cloud_cover_pct = match scene_value.get("cloud_cover_pct") {
        Some(serde_json::Value::Null) | None => None,
        Some(value) => Some(
            value
                .as_f64()
                .ok_or(SqliteStorageError::InvalidStoredSatelliteEvidence)?,
        ),
    };
    let bbox_values = scene_value
        .get("bbox_wgs84")
        .and_then(serde_json::Value::as_array)
        .ok_or(SqliteStorageError::InvalidStoredSatelliteEvidence)?;
    if bbox_values.len() != 4 {
        return Err(SqliteStorageError::InvalidStoredSatelliteEvidence);
    }
    let mut bbox = [0.0_f64; 4];
    for (index, value) in bbox_values.iter().enumerate() {
        bbox[index] = value
            .as_f64()
            .ok_or(SqliteStorageError::InvalidStoredSatelliteEvidence)?;
    }
    let scene = SatelliteScene::new(
        satellite_json_string_field(scene_value, "id")?,
        provider,
        satellite_json_string_field(scene_value, "collection")?,
        acquired_at,
        cloud_cover_pct,
        bbox,
        satellite_json_string_field(scene_value, "source_url")?,
    )
    .map_err(|_| SqliteStorageError::InvalidStoredSatelliteEvidence)?;

    let asset_values = value
        .get("assets")
        .and_then(serde_json::Value::as_array)
        .ok_or(SqliteStorageError::InvalidStoredSatelliteEvidence)?;
    let mut assets = Vec::with_capacity(asset_values.len());
    for asset in asset_values {
        let key = satellite_json_string_field(asset, "key")?;
        let media_type = match asset.get("media_type") {
            Some(serde_json::Value::Null) | None => None,
            Some(value) => Some(
                value
                    .as_str()
                    .ok_or(SqliteStorageError::InvalidStoredSatelliteEvidence)?
                    .to_owned(),
            ),
        };
        let role_values = asset
            .get("roles")
            .and_then(serde_json::Value::as_array)
            .ok_or(SqliteStorageError::InvalidStoredSatelliteEvidence)?;
        let roles = role_values
            .iter()
            .map(|role| {
                role.as_str()
                    .map(str::to_owned)
                    .ok_or(SqliteStorageError::InvalidStoredSatelliteEvidence)
            })
            .collect::<Result<Vec<_>, _>>()?;
        assets.push(
            SatelliteAssetDescriptor::new(key, media_type, roles)
                .map_err(|_| SqliteStorageError::InvalidStoredSatelliteEvidence)?,
        );
    }

    SatelliteSceneEvidence::new(scene, assets)
        .map_err(|_| SqliteStorageError::InvalidStoredSatelliteEvidence)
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

    /// Verifies that a product-owned adapter is using the transaction's authenticated
    /// user/organization partition. The transaction remains the authority for scope;
    /// adapters must not compare caller-provided tenant IDs themselves.
    pub fn ensure_scope(&self, scope: &LocalStorageScope) -> Result<(), SqliteStorageError> {
        ensure_sync_scope(self, scope)
    }

    /// Verifies that an application context matches this transaction's bound scope.
    ///
    /// Product-owned storage adapters use this guard before reading or writing
    /// records so a caller cannot accidentally mix a context with another
    /// user's or organization's transaction.
    pub fn ensure_bound_context_scope(
        &self,
        context: &ApplicationContext,
    ) -> Result<(), SqliteStorageError> {
        if self.user_id != context.user_id().as_str()
            || self.organization_id != context.organization_id().as_str()
        {
            return Err(SqliteStorageError::ContextScopeMismatch);
        }
        Ok(())
    }

    /// Replaces one record in this transaction's exact user/organization scope.
    /// Intended for revision-aware caches, never append-only user records.
    pub fn upsert_record(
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
            "INSERT INTO local_records
                (user_id, organization_id, record_type, record_id, payload)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT (user_id, organization_id, record_type, record_id)
             DO UPDATE SET payload = excluded.payload",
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

    /// Applies an upsert batch under one savepoint; a failed row rolls back
    /// every replacement and insertion made by this batch.
    pub fn upsert_records_batch(
        &mut self,
        record_type: &str,
        records: &[(String, String)],
    ) -> Result<(), SqliteStorageError> {
        if record_type.trim().is_empty() {
            return Err(SqliteStorageError::InvalidRecordType);
        }
        self.connection
            .execute_batch("SAVEPOINT local_record_upsert_batch")?;
        let result = records.iter().try_for_each(|(record_id, payload)| {
            self.upsert_record(record_type, record_id, payload)
        });
        if let Err(error) = result {
            self.connection.execute_batch(
                "ROLLBACK TO local_record_upsert_batch; RELEASE local_record_upsert_batch",
            )?;
            return Err(error);
        }
        self.connection
            .execute_batch("RELEASE local_record_upsert_batch")?;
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

    /// Lists records of one type, ordered by their immutable identifier.
    pub fn list_records(
        &self,
        record_type: &str,
    ) -> Result<Vec<(String, String)>, SqliteStorageError> {
        if record_type.trim().is_empty() {
            return Err(SqliteStorageError::InvalidRecordType);
        }
        let mut statement = self.connection.prepare(
            "SELECT record_id, payload FROM local_records
             WHERE user_id = ?1 AND organization_id = ?2 AND record_type = ?3
             ORDER BY record_id",
        )?;
        let rows = statement.query_map(
            params![self.user_id, self.organization_id, record_type],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    /// Inserts a batch under a savepoint so a duplicate cannot leave partial rows.
    pub fn put_records_batch(
        &mut self,
        record_type: &str,
        records: &[(String, String)],
    ) -> Result<(), SqliteStorageError> {
        if record_type.trim().is_empty() {
            return Err(SqliteStorageError::InvalidRecordType);
        }
        self.connection
            .execute_batch("SAVEPOINT local_record_batch")?;
        let result = records
            .iter()
            .try_for_each(|(record_id, payload)| self.put_record(record_type, record_id, payload));
        if let Err(error) = result {
            self.connection
                .execute_batch("ROLLBACK TO local_record_batch; RELEASE local_record_batch")?;
            return Err(error);
        }
        self.connection
            .execute_batch("RELEASE local_record_batch")?;
        Ok(())
    }
}

impl SqliteTransaction {
    /// Stores an immutable association between a satellite scene asset and its blob.
    /// The digest is lowercase SHA-256; filesystem paths and signed URLs are never stored.
    pub fn put_satellite_asset_reference(
        &mut self,
        scene_id: &str,
        asset_key: &str,
        sha256: &str,
        size_bytes: u64,
    ) -> Result<(), SqliteStorageError> {
        validate_satellite_asset_reference(scene_id, asset_key, sha256)?;
        let evidence = self
            .load_satellite_scene_evidence(scene_id)?
            .ok_or(SqliteStorageError::InvalidSatelliteAssetReference)?;
        if !evidence
            .assets()
            .iter()
            .any(|asset| asset.key() == asset_key)
        {
            return Err(SqliteStorageError::InvalidSatelliteAssetReference);
        }
        let payload = serde_json::json!({
            "schema_version": 1,
            "scene_id": scene_id,
            "asset_key": asset_key,
            "sha256": sha256,
            "size_bytes": size_bytes,
        })
        .to_string();
        self.put_record(
            "satellite_asset_blob_reference",
            &satellite_asset_record_id(scene_id, asset_key),
            &payload,
        )
    }

    /// Loads and validates a path-free blob reference from this transaction's scope.
    pub fn load_satellite_asset_reference(
        &self,
        scene_id: &str,
        asset_key: &str,
    ) -> Result<Option<StoredSatelliteAssetReference>, SqliteStorageError> {
        if scene_id.trim().is_empty()
            || scene_id.chars().any(char::is_control)
            || asset_key.trim().is_empty()
            || asset_key.chars().any(char::is_control)
        {
            return Err(SqliteStorageError::InvalidSatelliteAssetReference);
        }
        let Some(payload) = self.get_record(
            "satellite_asset_blob_reference",
            &satellite_asset_record_id(scene_id, asset_key),
        )?
        else {
            return Ok(None);
        };
        let value: serde_json::Value = serde_json::from_str(&payload)
            .map_err(|_| SqliteStorageError::InvalidSatelliteAssetReference)?;
        if value
            .get("schema_version")
            .and_then(serde_json::Value::as_u64)
            != Some(1)
        {
            return Err(SqliteStorageError::InvalidSatelliteAssetReference);
        }
        let stored_scene = value
            .get("scene_id")
            .and_then(serde_json::Value::as_str)
            .ok_or(SqliteStorageError::InvalidSatelliteAssetReference)?;
        let stored_key = value
            .get("asset_key")
            .and_then(serde_json::Value::as_str)
            .ok_or(SqliteStorageError::InvalidSatelliteAssetReference)?;
        let sha256 = value
            .get("sha256")
            .and_then(serde_json::Value::as_str)
            .ok_or(SqliteStorageError::InvalidSatelliteAssetReference)?;
        let size_bytes = value
            .get("size_bytes")
            .and_then(serde_json::Value::as_u64)
            .ok_or(SqliteStorageError::InvalidSatelliteAssetReference)?;
        validate_satellite_asset_reference(stored_scene, stored_key, sha256)?;
        if stored_scene != scene_id || stored_key != asset_key {
            return Err(SqliteStorageError::InvalidSatelliteAssetReference);
        }
        Ok(Some(StoredSatelliteAssetReference {
            scene_id: stored_scene.to_owned(),
            asset_key: stored_key.to_owned(),
            sha256: sha256.to_owned(),
            size_bytes,
        }))
    }

    /// Lists validated asset blob references for one scene in asset-key order.
    /// Results are restricted to this transaction's user/organization partition.
    pub fn list_satellite_asset_references(
        &self,
        scene_id: &str,
    ) -> Result<Vec<StoredSatelliteAssetReference>, SqliteStorageError> {
        if scene_id.trim().is_empty() || scene_id.chars().any(char::is_control) {
            return Err(SqliteStorageError::InvalidSatelliteAssetReference);
        }

        let records = self.list_records("satellite_asset_blob_reference")?;
        let mut references = Vec::new();
        for (record_id, payload) in records {
            let value: serde_json::Value = serde_json::from_str(&payload)
                .map_err(|_| SqliteStorageError::InvalidSatelliteAssetReference)?;
            if value
                .get("schema_version")
                .and_then(serde_json::Value::as_u64)
                != Some(1)
            {
                return Err(SqliteStorageError::InvalidSatelliteAssetReference);
            }
            let stored_scene = value
                .get("scene_id")
                .and_then(serde_json::Value::as_str)
                .ok_or(SqliteStorageError::InvalidSatelliteAssetReference)?;
            let stored_key = value
                .get("asset_key")
                .and_then(serde_json::Value::as_str)
                .ok_or(SqliteStorageError::InvalidSatelliteAssetReference)?;
            if record_id != satellite_asset_record_id(stored_scene, stored_key) {
                return Err(SqliteStorageError::InvalidSatelliteAssetReference);
            }
            if stored_scene == scene_id {
                let reference = self
                    .load_satellite_asset_reference(stored_scene, stored_key)?
                    .ok_or(SqliteStorageError::InvalidSatelliteAssetReference)?;
                references.push(reference);
            }
        }
        references.sort_by(|left, right| left.asset_key().cmp(right.asset_key()));
        Ok(references)
    }

    /// Inserts durable satellite scene evidence under its provider scene ID.
    /// Asset hrefs are intentionally absent from the persisted representation.
    pub fn put_satellite_scene_evidence(
        &mut self,
        evidence: &cultureops_green_tech::SatelliteSceneEvidence,
    ) -> Result<(), SqliteStorageError> {
        let scene = evidence.scene();
        let provider = match scene.provider() {
            cultureops_green_tech::EnvironmentalProvider::CopernicusSentinel2 => {
                "copernicus_sentinel2"
            }
            cultureops_green_tech::EnvironmentalProvider::EarthSearchAws => "earth_search_aws",
            cultureops_green_tech::EnvironmentalProvider::NasaModis => "nasa_modis",
            cultureops_green_tech::EnvironmentalProvider::NasaPower => {
                return Err(SqliteStorageError::InvalidStoredSatelliteEvidence)
            }
        };
        let assets: Vec<serde_json::Value> = evidence
            .assets()
            .iter()
            .map(|asset| {
                serde_json::json!({
                    "key": asset.key(),
                    "media_type": asset.media_type(),
                    "roles": asset.roles(),
                })
            })
            .collect();
        let payload = serde_json::json!({
            "schema_version": 1,
            "scene": {
                "id": scene.id().as_str(),
                "provider": provider,
                "collection": scene.collection(),
                "acquired_at": scene.acquired_at(),
                "cloud_cover_pct": scene.cloud_cover_pct(),
                "bbox_wgs84": scene.bbox_wgs84(),
                "source_url": scene.source_url(),
            },
            "assets": assets,
        })
        .to_string();
        self.put_record("satellite_scene_evidence", scene.id().as_str(), &payload)
    }

    /// Inserts a complete evidence batch under a savepoint. If any scene
    /// conflicts with an existing ID or fails validation, no row from this
    /// batch remains visible, even if the caller later commits the transaction.
    pub fn put_satellite_scene_evidence_batch(
        &mut self,
        evidence: &[cultureops_green_tech::SatelliteSceneEvidence],
    ) -> Result<(), SqliteStorageError> {
        self.connection
            .execute_batch("SAVEPOINT satellite_scene_evidence_batch")?;
        let result = evidence
            .iter()
            .try_for_each(|scene| self.put_satellite_scene_evidence(scene));
        if let Err(error) = result {
            self.connection.execute_batch(
                "ROLLBACK TO satellite_scene_evidence_batch; RELEASE satellite_scene_evidence_batch",
            )?;
            return Err(error);
        }
        self.connection
            .execute_batch("RELEASE satellite_scene_evidence_batch")?;
        Ok(())
    }

    /// Loads and revalidates durable satellite evidence in this transaction's
    /// user/organization partition. Provider asset URLs are never reconstructed.
    pub fn load_satellite_scene_evidence(
        &self,
        scene_id: &str,
    ) -> Result<Option<cultureops_green_tech::SatelliteSceneEvidence>, SqliteStorageError> {
        let Some(payload) = self.get_record("satellite_scene_evidence", scene_id)? else {
            return Ok(None);
        };
        let evidence = decode_satellite_scene_evidence(&payload)?;
        if evidence.scene().id().as_str() != scene_id {
            return Err(SqliteStorageError::InvalidStoredSatelliteEvidence);
        }
        Ok(Some(evidence))
    }

    /// Lists validated satellite scene evidence newest acquisition first.
    /// The query remains bound to this transaction's user/organization scope.
    pub fn list_satellite_scene_evidence(
        &self,
    ) -> Result<Vec<cultureops_green_tech::SatelliteSceneEvidence>, SqliteStorageError> {
        let records = self.list_records("satellite_scene_evidence")?;
        let mut scenes = records
            .into_iter()
            .map(|(record_id, payload)| {
                let evidence = decode_satellite_scene_evidence(&payload)?;
                if evidence.scene().id().as_str() != record_id {
                    return Err(SqliteStorageError::InvalidStoredSatelliteEvidence);
                }
                Ok(evidence)
            })
            .collect::<Result<Vec<_>, SqliteStorageError>>()?;
        scenes.sort_by(|left, right| {
            right
                .scene()
                .acquired_at()
                .cmp(&left.scene().acquired_at())
                .then_with(|| left.scene().id().as_str().cmp(right.scene().id().as_str()))
        });
        Ok(scenes)
    }

    /// Persists one validated physical lot in this transaction's user/organization scope.
    /// Lot identifiers are immutable keys: a duplicate is rejected rather than overwritten.
    pub fn put_material_lot(&mut self, lot: &MaterialLot) -> Result<(), SqliteStorageError> {
        self.connection.execute(
            "INSERT INTO material_lots
                (user_id, organization_id, lot_id, material_id, lot_code,
                 received_at, expires_at, quantity, unit_code)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                self.user_id,
                self.organization_id,
                lot.id().as_str(),
                lot.material_id().as_str(),
                lot.lot_code(),
                lot.received_at(),
                lot.expires_at(),
                lot.quantity(),
                lot.unit_code()
            ],
        )?;
        Ok(())
    }

    /// Reconstructs the scoped lot register and validates every catalogue reference.
    pub fn load_material_lots(
        &self,
        materials: &MaterialRegister,
    ) -> Result<MaterialLotRegister, SqliteStorageError> {
        let mut statement = self.connection.prepare(
            "SELECT lot_id, material_id, lot_code, received_at, expires_at, quantity, unit_code
             FROM material_lots
             WHERE user_id = ?1 AND organization_id = ?2
             ORDER BY lot_id ASC",
        )?;
        let rows = statement.query_map(params![self.user_id, self.organization_id], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, i64>(3)?,
                row.get::<_, Option<i64>>(4)?,
                row.get::<_, f64>(5)?,
                row.get::<_, String>(6)?,
            ))
        })?;
        let mut lots = Vec::new();
        for row in rows {
            let (id, material_id, lot_code, received_at, expires_at, quantity, unit_code) = row?;
            lots.push(
                MaterialLot::new(
                    id,
                    material_id,
                    lot_code,
                    received_at,
                    expires_at,
                    quantity,
                    unit_code,
                )
                .map_err(|_| SqliteStorageError::InvalidStoredMaterialLot)?,
            );
        }

        MaterialLotRegister::new(lots, materials).map_err(|_error: MaterialLotRegisterError| {
            SqliteStorageError::InvalidStoredMaterialLot
        })
    }

    /// Reconstructs the complete, validated Core stock ledger in this transaction.
    /// Catalogue resolution and lot reads stay inside the caller's scoped snapshot.
    pub fn load_stock_fulfillment(
        &self,
        materials: &MaterialRegister,
    ) -> Result<Option<cultureops_core::StockFulfillmentSnapshot>, SqliteStorageError> {
        let revision: Option<i64> = self
            .connection
            .query_row(
                "SELECT revision FROM stock_fulfillment_revisions
             WHERE user_id = ?1 AND organization_id = ?2",
                params![self.user_id, self.organization_id],
                |row| row.get(0),
            )
            .optional()?;
        let Some(revision) = revision else {
            return Ok(None);
        };
        let revision = u64::try_from(revision)
            .map_err(|_| SqliteStorageError::InvalidStoredStockFulfillment)?;

        let stored_lots = self.load_material_lots(materials)?;
        let core_lots = stored_lots
            .lots()
            .iter()
            .map(|lot| {
                cultureops_core::MaterialLot::new(
                    cultureops_core::MaterialLotId::parse(lot.id().as_str())
                        .map_err(|_| SqliteStorageError::InvalidStoredMaterialLot)?,
                    cultureops_core::MaterialId::parse(lot.material_id().as_str())
                        .map_err(|_| SqliteStorageError::InvalidStoredMaterialLot)?,
                    lot.lot_code(),
                    lot.received_at(),
                    lot.expires_at(),
                    lot.quantity(),
                    lot.unit_code(),
                )
                .map_err(|_| SqliteStorageError::InvalidStoredMaterialLot)
            })
            .collect::<Result<Vec<_>, _>>()?;
        let lots = cultureops_core::MaterialLotRegister::from_catalog(core_lots, materials)
            .map_err(|_| SqliteStorageError::InvalidStoredMaterialLot)?;

        let mut movements = Vec::new();
        {
            let mut statement = self.connection.prepare(
                "SELECT movement_id, lot_id, kind, quantity_delta, occurred_at, reason
                 FROM stock_movements
                 WHERE user_id = ?1 AND organization_id = ?2
                 ORDER BY append_order ASC",
            )?;
            let rows = statement.query_map(params![self.user_id, self.organization_id], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, f64>(3)?,
                    row.get::<_, i64>(4)?,
                    row.get::<_, Option<String>>(5)?,
                ))
            })?;
            for row in rows {
                let (id, lot_id, kind, delta, occurred_at, reason) = row?;
                let kind = match kind.as_str() {
                    "consumed" => cultureops_core::StockMovementKind::Consumed,
                    "lost" => cultureops_core::StockMovementKind::Lost,
                    "adjustment" => cultureops_core::StockMovementKind::Adjustment,
                    _ => return Err(SqliteStorageError::InvalidStoredStockFulfillment),
                };
                movements.push(
                    cultureops_core::StockMovement::new(
                        cultureops_core::StockMovementId::parse(id)
                            .map_err(|_| SqliteStorageError::InvalidStoredStockFulfillment)?,
                        cultureops_core::MaterialLotId::parse(lot_id)
                            .map_err(|_| SqliteStorageError::InvalidStoredStockFulfillment)?,
                        kind,
                        delta,
                        occurred_at,
                        reason,
                    )
                    .map_err(|_| SqliteStorageError::InvalidStoredStockFulfillment)?,
                );
            }
        }

        let mut reservation_events = Vec::new();
        {
            let mut statement = self.connection.prepare(
                "SELECT event_id, reservation_id, lot_id, kind, quantity, occurred_at
                 FROM stock_reservation_events
                 WHERE user_id = ?1 AND organization_id = ?2
                 ORDER BY append_order ASC",
            )?;
            let rows = statement.query_map(params![self.user_id, self.organization_id], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, f64>(4)?,
                    row.get::<_, i64>(5)?,
                ))
            })?;
            for row in rows {
                let (id, reservation_id, lot_id, kind, quantity, occurred_at) = row?;
                let kind = match kind.as_str() {
                    "reserved" => cultureops_core::StockReservationEventKind::Reserved,
                    "released" => cultureops_core::StockReservationEventKind::Released,
                    _ => return Err(SqliteStorageError::InvalidStoredStockFulfillment),
                };
                reservation_events.push(
                    cultureops_core::StockReservationEvent::new(
                        cultureops_core::StockReservationEventId::parse(id)
                            .map_err(|_| SqliteStorageError::InvalidStoredStockFulfillment)?,
                        cultureops_core::StockReservationId::parse(reservation_id)
                            .map_err(|_| SqliteStorageError::InvalidStoredStockFulfillment)?,
                        cultureops_core::MaterialLotId::parse(lot_id)
                            .map_err(|_| SqliteStorageError::InvalidStoredStockFulfillment)?,
                        kind,
                        quantity,
                        occurred_at,
                    )
                    .map_err(|_| SqliteStorageError::InvalidStoredStockFulfillment)?,
                );
            }
        }

        let mut allocation_events = Vec::new();
        {
            let mut statement = self.connection.prepare(
                "SELECT event_id, allocation_id, reservation_id, operation_id,
                        kind, quantity, occurred_at
                 FROM stock_allocation_events
                 WHERE user_id = ?1 AND organization_id = ?2
                 ORDER BY append_order ASC",
            )?;
            let rows = statement.query_map(params![self.user_id, self.organization_id], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, String>(4)?,
                    row.get::<_, f64>(5)?,
                    row.get::<_, i64>(6)?,
                ))
            })?;
            for row in rows {
                let (id, allocation_id, reservation_id, operation_id, kind, quantity, occurred_at) =
                    row?;
                let kind = match kind.as_str() {
                    "allocated" => cultureops_core::StockAllocationEventKind::Allocated,
                    "released" => cultureops_core::StockAllocationEventKind::Released,
                    _ => return Err(SqliteStorageError::InvalidStoredStockFulfillment),
                };
                allocation_events.push(
                    cultureops_core::StockAllocationEvent::new(
                        cultureops_core::StockAllocationEventId::parse(id)
                            .map_err(|_| SqliteStorageError::InvalidStoredStockFulfillment)?,
                        cultureops_core::StockAllocationId::parse(allocation_id)
                            .map_err(|_| SqliteStorageError::InvalidStoredStockFulfillment)?,
                        cultureops_core::StockReservationId::parse(reservation_id)
                            .map_err(|_| SqliteStorageError::InvalidStoredStockFulfillment)?,
                        cultureops_core::ProductionOperationId::parse(operation_id)
                            .map_err(|_| SqliteStorageError::InvalidStoredStockFulfillment)?,
                        kind,
                        quantity,
                        occurred_at,
                    )
                    .map_err(|_| SqliteStorageError::InvalidStoredStockFulfillment)?,
                );
            }
        }

        let mut consumption_links = Vec::new();
        {
            let mut statement = self.connection.prepare(
                "SELECT allocation_id, movement_id
                 FROM stock_consumption_links
                 WHERE user_id = ?1 AND organization_id = ?2
                 ORDER BY append_order ASC",
            )?;
            let rows = statement.query_map(params![self.user_id, self.organization_id], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })?;
            for row in rows {
                let (allocation_id, movement_id) = row?;
                consumption_links.push(cultureops_core::StockConsumptionLink::new(
                    cultureops_core::StockAllocationId::parse(allocation_id)
                        .map_err(|_| SqliteStorageError::InvalidStoredStockFulfillment)?,
                    cultureops_core::StockMovementId::parse(movement_id)
                        .map_err(|_| SqliteStorageError::InvalidStoredStockFulfillment)?,
                ));
            }
        }

        let ledger = cultureops_core::StockFulfillmentLedger::new(
            movements,
            reservation_events,
            allocation_events,
            consumption_links,
            &lots,
        )
        .map_err(|_| SqliteStorageError::InvalidStoredStockFulfillment)?;
        Ok(Some(cultureops_core::StockFulfillmentSnapshot::new(
            ledger, revision,
        )))
    }
}

impl SqliteTransaction {
    fn ensure_context_scope(&self, context: &ApplicationContext) -> Result<(), SqliteStorageError> {
        if self.user_id != context.user_id().as_str()
            || self.organization_id != context.organization_id().as_str()
        {
            return Err(SqliteStorageError::ContextScopeMismatch);
        }
        Ok(())
    }
}

/// SQLite adapter for the complete stock, reservation, allocation and fulfillment ledger.
pub struct SqliteStockFulfillmentPort<'a> {
    materials: &'a MaterialRegister,
}

impl<'a> SqliteStockFulfillmentPort<'a> {
    pub fn new(materials: &'a MaterialRegister) -> Self {
        Self { materials }
    }
}

impl StockFulfillmentPort<SqliteTransaction> for SqliteStockFulfillmentPort<'_> {
    type Error = SqliteStorageError;

    fn load(
        &self,
        transaction: &mut SqliteTransaction,
        context: &ApplicationContext,
    ) -> Result<Option<cultureops_core::StockFulfillmentSnapshot>, Self::Error> {
        transaction.ensure_context_scope(context)?;
        transaction.load_stock_fulfillment(self.materials)
    }

    fn append(
        &self,
        transaction: &mut SqliteTransaction,
        context: &ApplicationContext,
        changes: StockFulfillmentAppend,
        expected_revision: u64,
    ) -> Result<u64, Self::Error> {
        transaction.ensure_context_scope(context)?;
        let current = transaction.load_stock_fulfillment(self.materials)?;
        let actual_revision = current.as_ref().map_or(0, |snapshot| snapshot.revision());
        if actual_revision != expected_revision {
            return Err(SqliteStorageError::RevisionConflict {
                expected: expected_revision,
                actual: actual_revision,
            });
        }
        let next_revision = expected_revision
            .checked_add(1)
            .ok_or(SqliteStorageError::RevisionExhausted)?;
        let expected_sql_revision =
            i64::try_from(expected_revision).map_err(|_| SqliteStorageError::RevisionExhausted)?;
        let next_sql_revision =
            i64::try_from(next_revision).map_err(|_| SqliteStorageError::RevisionExhausted)?;

        let stored_lots = transaction.load_material_lots(self.materials)?;
        let core_lots = stored_lots
            .lots()
            .iter()
            .map(|lot| {
                cultureops_core::MaterialLot::new(
                    cultureops_core::MaterialLotId::parse(lot.id().as_str())
                        .map_err(|_| SqliteStorageError::InvalidStoredMaterialLot)?,
                    cultureops_core::MaterialId::parse(lot.material_id().as_str())
                        .map_err(|_| SqliteStorageError::InvalidStoredMaterialLot)?,
                    lot.lot_code(),
                    lot.received_at(),
                    lot.expires_at(),
                    lot.quantity(),
                    lot.unit_code(),
                )
                .map_err(|_| SqliteStorageError::InvalidStoredMaterialLot)
            })
            .collect::<Result<Vec<_>, _>>()?;
        let lots = cultureops_core::MaterialLotRegister::from_catalog(core_lots, self.materials)
            .map_err(|_| SqliteStorageError::InvalidStoredMaterialLot)?;

        let mut movements = current
            .as_ref()
            .map(|snapshot| snapshot.ledger().stock().movements().to_vec())
            .unwrap_or_default();
        let mut reservation_events = current
            .as_ref()
            .map(|snapshot| snapshot.ledger().reservations().events().to_vec())
            .unwrap_or_default();
        let mut allocation_events = current
            .as_ref()
            .map(|snapshot| snapshot.ledger().allocations().events().to_vec())
            .unwrap_or_default();
        let mut consumption_links = current
            .as_ref()
            .map(|snapshot| snapshot.ledger().fulfillment().links().to_vec())
            .unwrap_or_default();
        movements.extend_from_slice(changes.movements());
        reservation_events.extend_from_slice(changes.reservation_events());
        allocation_events.extend_from_slice(changes.allocation_events());
        consumption_links.extend_from_slice(changes.consumption_links());

        cultureops_core::StockFulfillmentLedger::new(
            movements,
            reservation_events,
            allocation_events,
            consumption_links,
            &lots,
        )
        .map_err(|_| SqliteStorageError::InvalidStockFulfillmentAppend)?;

        transaction
            .connection
            .execute_batch("SAVEPOINT stock_fulfillment_append")?;
        let write_result = (|| -> Result<(), SqliteStorageError> {
            for movement in changes.movements() {
                let kind = match movement.kind() {
                    cultureops_core::StockMovementKind::Consumed => "consumed",
                    cultureops_core::StockMovementKind::Lost => "lost",
                    cultureops_core::StockMovementKind::Adjustment => "adjustment",
                };
                transaction.connection.execute(
                    "INSERT INTO stock_movements
                        (user_id, organization_id, movement_id, lot_id, kind,
                         quantity_delta, occurred_at, reason)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                    params![
                        transaction.user_id,
                        transaction.organization_id,
                        movement.id().as_str(),
                        movement.lot_id().as_str(),
                        kind,
                        movement.quantity_delta(),
                        movement.occurred_at(),
                        movement.reason()
                    ],
                )?;
            }
            for event in changes.reservation_events() {
                let kind = match event.kind() {
                    cultureops_core::StockReservationEventKind::Reserved => "reserved",
                    cultureops_core::StockReservationEventKind::Released => "released",
                };
                transaction.connection.execute(
                    "INSERT INTO stock_reservation_events
                        (user_id, organization_id, event_id, reservation_id, lot_id,
                         kind, quantity, occurred_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                    params![
                        transaction.user_id,
                        transaction.organization_id,
                        event.id().as_str(),
                        event.reservation_id().as_str(),
                        event.lot_id().as_str(),
                        kind,
                        event.quantity(),
                        event.occurred_at()
                    ],
                )?;
            }
            for event in changes.allocation_events() {
                let kind = match event.kind() {
                    cultureops_core::StockAllocationEventKind::Allocated => "allocated",
                    cultureops_core::StockAllocationEventKind::Released => "released",
                };
                transaction.connection.execute(
                    "INSERT INTO stock_allocation_events
                        (user_id, organization_id, event_id, allocation_id, reservation_id,
                         operation_id, kind, quantity, occurred_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                    params![
                        transaction.user_id,
                        transaction.organization_id,
                        event.id().as_str(),
                        event.allocation_id().as_str(),
                        event.reservation_id().as_str(),
                        event.operation_id().as_str(),
                        kind,
                        event.quantity(),
                        event.occurred_at()
                    ],
                )?;
            }
            for link in changes.consumption_links() {
                transaction.connection.execute(
                    "INSERT INTO stock_consumption_links
                        (user_id, organization_id, allocation_id, movement_id)
                     VALUES (?1, ?2, ?3, ?4)",
                    params![
                        transaction.user_id,
                        transaction.organization_id,
                        link.allocation_id().as_str(),
                        link.movement_id().as_str()
                    ],
                )?;
            }

            if current.is_some() {
                let changed = transaction.connection.execute(
                    "UPDATE stock_fulfillment_revisions SET revision = ?1
                     WHERE user_id = ?2 AND organization_id = ?3 AND revision = ?4",
                    params![
                        next_sql_revision,
                        transaction.user_id,
                        transaction.organization_id,
                        expected_sql_revision
                    ],
                )?;
                if changed != 1 {
                    return Err(SqliteStorageError::RevisionConflict {
                        expected: expected_revision,
                        actual: actual_revision,
                    });
                }
            } else {
                transaction.connection.execute(
                    "INSERT INTO stock_fulfillment_revisions
                        (user_id, organization_id, revision)
                     VALUES (?1, ?2, ?3)",
                    params![
                        transaction.user_id,
                        transaction.organization_id,
                        next_sql_revision
                    ],
                )?;
            }
            Ok(())
        })();

        if let Err(error) = write_result {
            let _ = transaction.connection.execute_batch(
                "ROLLBACK TO SAVEPOINT stock_fulfillment_append;
                 RELEASE SAVEPOINT stock_fulfillment_append;",
            );
            return Err(error);
        }
        if let Err(error) = transaction
            .connection
            .execute_batch("RELEASE SAVEPOINT stock_fulfillment_append")
        {
            let _ = transaction.connection.execute_batch(
                "ROLLBACK TO SAVEPOINT stock_fulfillment_append;
                 RELEASE SAVEPOINT stock_fulfillment_append;",
            );
            return Err(SqliteStorageError::Sqlite(error));
        }
        Ok(next_revision)
    }
}

fn encode_target(target: &ObservationTarget) -> (&'static str, &str) {
    match target {
        ObservationTarget::Culture(id) => ("culture", id.as_str()),
        ObservationTarget::Sample(id) => ("sample", id.as_str()),
    }
}

impl MeasurementHistoryPort<SqliteTransaction> for SqliteLocalStore {
    type Error = SqliteStorageError;

    fn load_for_target(
        &self,
        transaction: &mut SqliteTransaction,
        context: &ApplicationContext,
        target: &ObservationTarget,
    ) -> Result<Option<MeasurementHistorySnapshot>, Self::Error> {
        transaction.ensure_context_scope(context)?;
        let (target_type, target_id) = encode_target(target);
        let revision: Option<i64> = transaction
            .connection
            .query_row(
                "SELECT revision FROM measurement_histories
                 WHERE user_id = ?1 AND organization_id = ?2
                   AND target_type = ?3 AND target_id = ?4",
                params![
                    transaction.user_id,
                    transaction.organization_id,
                    target_type,
                    target_id
                ],
                |row| row.get(0),
            )
            .optional()?;

        let Some(revision) = revision else {
            return Ok(None);
        };
        let revision =
            u64::try_from(revision).map_err(|_| SqliteStorageError::InvalidStoredMeasurement)?;

        let records = {
            let mut statement = transaction.connection.prepare(
                "SELECT measurement_id, variable_code, value, unit_code, measured_at,
                        method_code, instrument_id
                 FROM measurement_records
                 WHERE user_id = ?1 AND organization_id = ?2
                   AND target_type = ?3 AND target_id = ?4
                 ORDER BY append_order ASC",
            )?;
            let rows = statement.query_map(
                params![
                    transaction.user_id,
                    transaction.organization_id,
                    target_type,
                    target_id
                ],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, f64>(2)?,
                        row.get::<_, String>(3)?,
                        row.get::<_, i64>(4)?,
                        row.get::<_, Option<String>>(5)?,
                        row.get::<_, Option<String>>(6)?,
                    ))
                },
            )?;
            rows.collect::<Result<Vec<_>, _>>()?
        };

        let mut measurements = Vec::with_capacity(records.len());
        for (id, variable, value, unit, measured_at, method, instrument) in records {
            let record = MeasurementRecord::new(
                MeasurementId::parse(id)
                    .map_err(|_| SqliteStorageError::InvalidStoredMeasurement)?,
                target.clone(),
                variable,
                value,
                unit,
                measured_at,
                method,
                instrument,
            )
            .map_err(|_| SqliteStorageError::InvalidStoredMeasurement)?;
            measurements.push(record);
        }

        MeasurementHistorySnapshot::new(target.clone(), measurements, revision)
            .map(Some)
            .map_err(|error| match error {
                MeasurementHistorySnapshotError::DuplicateMeasurementId
                | MeasurementHistorySnapshotError::TargetMismatch => {
                    SqliteStorageError::InvalidStoredMeasurement
                }
            })
    }

    fn append(
        &self,
        transaction: &mut SqliteTransaction,
        context: &ApplicationContext,
        measurement: MeasurementRecord,
        expected_revision: u64,
    ) -> Result<u64, Self::Error> {
        transaction.ensure_context_scope(context)?;
        let (target_type, target_id) = encode_target(measurement.target());
        let expected =
            i64::try_from(expected_revision).map_err(|_| SqliteStorageError::RevisionExhausted)?;

        let current: Option<i64> = transaction
            .connection
            .query_row(
                "SELECT revision FROM measurement_histories
                 WHERE user_id = ?1 AND organization_id = ?2
                   AND target_type = ?3 AND target_id = ?4",
                params![
                    transaction.user_id,
                    transaction.organization_id,
                    target_type,
                    target_id
                ],
                |row| row.get(0),
            )
            .optional()?;
        let actual = current.unwrap_or(0);
        let actual_revision =
            u64::try_from(actual).map_err(|_| SqliteStorageError::InvalidStoredMeasurement)?;
        if actual != expected {
            return Err(SqliteStorageError::RevisionConflict {
                expected: expected_revision,
                actual: actual_revision,
            });
        }
        let next_revision = actual
            .checked_add(1)
            .ok_or(SqliteStorageError::RevisionExhausted)?;

        let duplicate: bool = transaction.connection.query_row(
            "SELECT EXISTS(
                SELECT 1 FROM measurement_records
                WHERE user_id = ?1 AND organization_id = ?2
                  AND measurement_id = ?3
             )",
            params![
                transaction.user_id,
                transaction.organization_id,
                measurement.id().as_str()
            ],
            |row| row.get(0),
        )?;
        if duplicate {
            return Err(SqliteStorageError::DuplicateMeasurementId);
        }

        if current.is_none() {
            transaction.connection.execute(
                "INSERT INTO measurement_histories
                    (user_id, organization_id, target_type, target_id, revision)
                 VALUES (?1, ?2, ?3, ?4, 0)",
                params![
                    transaction.user_id,
                    transaction.organization_id,
                    target_type,
                    target_id
                ],
            )?;
        }

        transaction.connection.execute(
            "INSERT INTO measurement_records (
                user_id, organization_id, target_type, target_id, measurement_id,
                append_order, variable_code, value, unit_code, measured_at,
                method_code, instrument_id
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
            params![
                transaction.user_id,
                transaction.organization_id,
                target_type,
                target_id,
                measurement.id().as_str(),
                actual,
                measurement.variable_code(),
                measurement.value(),
                measurement.unit_code(),
                measurement.measured_at(),
                measurement.method_code(),
                measurement.instrument_id()
            ],
        )?;
        transaction.connection.execute(
            "UPDATE measurement_histories SET revision = ?1
             WHERE user_id = ?2 AND organization_id = ?3
               AND target_type = ?4 AND target_id = ?5 AND revision = ?6",
            params![
                next_revision,
                transaction.user_id,
                transaction.organization_id,
                target_type,
                target_id,
                actual
            ],
        )?;
        u64::try_from(next_revision).map_err(|_| SqliteStorageError::RevisionExhausted)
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

impl OfflineSyncQueuePort<SqliteTransaction, String> for SqliteLocalStore {
    type Error = SqliteStorageError;

    fn enqueue(
        &self,
        transaction: &mut SqliteTransaction,
        scope: &LocalStorageScope,
        operation: SyncOperation<String>,
    ) -> Result<SyncEnqueueOutcome, Self::Error> {
        ensure_sync_scope(transaction, scope)?;
        if operation.scope() != scope {
            return Err(SqliteStorageError::ContextScopeMismatch);
        }

        let metadata = operation.payload_metadata();
        let payload_kind = metadata.map(|value| value.payload_kind());
        let payload_schema_version = metadata.map(|value| i64::from(value.schema_version()));
        let digest_algorithm = metadata.map(|value| value.digest_algorithm());
        let canonicalization = metadata.map(|value| value.canonicalization());
        let payload_digest = metadata.map(|value| digest_to_hex(value.digest()));
        let canonical_payload = metadata.and_then(|value| value.canonical_payload_bytes());
        let stored_payload = operation.payload().clone();

        let inserted = transaction.connection.execute(
            "
            INSERT OR IGNORE INTO sync_outbox
                (user_id, organization_id, operation_id, payload, state, conflict_kind,
                 payload_kind, payload_schema_version, digest_algorithm, canonicalization, payload_digest, canonical_payload)
            VALUES (?1, ?2, ?3, ?4, 'pending', NULL, ?5, ?6, ?7, ?8, ?9, ?10)
            ",
            params![
                transaction.user_id,
                transaction.organization_id,
                operation.id().as_str(),
                stored_payload,
                payload_kind,
                payload_schema_version,
                digest_algorithm,
                canonicalization,
                payload_digest,
                canonical_payload
            ],
        )?;

        if inserted == 1 {
            return Ok(SyncEnqueueOutcome::Queued);
        }

        let existing: StoredSyncOutboxRow = transaction.connection.query_row(
            "
                SELECT payload, payload_kind, payload_schema_version, digest_algorithm,
                       canonicalization, payload_digest, canonical_payload
                FROM sync_outbox
                WHERE user_id = ?1 AND organization_id = ?2 AND operation_id = ?3
                ",
            params![
                transaction.user_id,
                transaction.organization_id,
                operation.id().as_str()
            ],
            |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                    row.get(5)?,
                    row.get(6)?,
                ))
            },
        )?;
        let existing_metadata = decode_payload_metadata(
            existing.1, existing.2, existing.3, existing.4, existing.5, existing.6,
        )?;
        if existing.0 == stored_payload && existing_metadata.as_ref() == metadata {
            Ok(SyncEnqueueOutcome::AlreadyQueued)
        } else {
            Err(SqliteStorageError::SyncOperationPayloadMismatch)
        }
    }

    fn pending(
        &self,
        transaction: &mut SqliteTransaction,
        scope: &LocalStorageScope,
        limit: usize,
    ) -> Result<Vec<SyncOperation<String>>, Self::Error> {
        ensure_sync_scope(transaction, scope)?;
        let limit = i64::try_from(limit).unwrap_or(i64::MAX);
        let mut statement = transaction.connection.prepare(
            "
            SELECT operation_id, payload, payload_kind, payload_schema_version,
                   digest_algorithm, canonicalization, payload_digest, canonical_payload
            FROM sync_outbox
            WHERE user_id = ?1 AND organization_id = ?2 AND state = 'pending'
               AND NOT EXISTS (SELECT 1 FROM sync_outbox_rejections r
                   WHERE r.user_id = sync_outbox.user_id
                     AND r.organization_id = sync_outbox.organization_id
                     AND r.operation_id = sync_outbox.operation_id)
             ORDER BY sequence ASC
            LIMIT ?3
            ",
        )?;
        let rows = statement.query_map(
            params![transaction.user_id, transaction.organization_id, limit],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, Option<String>>(2)?,
                    row.get::<_, Option<i64>>(3)?,
                    row.get::<_, Option<String>>(4)?,
                    row.get::<_, Option<String>>(5)?,
                    row.get::<_, Option<String>>(6)?,
                    row.get::<_, Option<Vec<u8>>>(7)?,
                ))
            },
        )?;

        let mut operations = Vec::new();
        for row in rows {
            let (
                id,
                payload,
                kind,
                version,
                algorithm,
                canonicalization,
                digest,
                canonical_payload,
            ) = row?;
            let metadata = decode_payload_metadata(
                kind,
                version,
                algorithm,
                canonicalization,
                digest,
                canonical_payload,
            )?;
            operations.push(build_sync_operation(id, payload, scope, metadata)?);
        }
        Ok(operations)
    }

    fn pending_entries(
        &self,
        transaction: &mut SqliteTransaction,
        scope: &LocalStorageScope,
        limit: usize,
    ) -> Result<Vec<SyncQueueEntry<String>>, Self::Error> {
        ensure_sync_scope(transaction, scope)?;
        let limit = i64::try_from(limit).unwrap_or(i64::MAX);
        let mut statement = transaction.connection.prepare(
            "
            SELECT operation_id, payload, attempt_count, last_attempt_at,
                   payload_kind, payload_schema_version, digest_algorithm, canonicalization,
                   payload_digest, canonical_payload, claim_expires_at, retry_not_before
            FROM sync_outbox
            WHERE user_id = ?1 AND organization_id = ?2 AND state = 'pending'
               AND NOT EXISTS (SELECT 1 FROM sync_outbox_rejections r
                   WHERE r.user_id = sync_outbox.user_id
                     AND r.organization_id = sync_outbox.organization_id
                     AND r.operation_id = sync_outbox.operation_id)
             ORDER BY sequence ASC
            LIMIT ?3
            ",
        )?;
        let rows = statement.query_map(
            params![transaction.user_id, transaction.organization_id, limit],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, i64>(2)?,
                    row.get::<_, Option<i64>>(3)?,
                    row.get::<_, Option<String>>(4)?,
                    row.get::<_, Option<i64>>(5)?,
                    row.get::<_, Option<String>>(6)?,
                    row.get::<_, Option<String>>(7)?,
                    row.get::<_, Option<String>>(8)?,
                    row.get::<_, Option<Vec<u8>>>(9)?,
                    row.get::<_, Option<i64>>(10)?,
                    row.get::<_, Option<i64>>(11)?,
                ))
            },
        )?;

        let mut entries = Vec::new();
        for row in rows {
            let (
                id,
                payload,
                attempts,
                last_attempt_at,
                kind,
                version,
                algorithm,
                canonicalization,
                digest,
                canonical_payload,
                lease_expires_at,
                retry_not_before,
            ) = row?;
            let metadata = decode_payload_metadata(
                kind,
                version,
                algorithm,
                canonicalization,
                digest,
                canonical_payload,
            )?;
            let operation = build_sync_operation(id, payload, scope, metadata)?;
            let attempt_count = u32::try_from(attempts)
                .map_err(|_| SqliteStorageError::InvalidStoredSyncOperation)?;
            let entry = SyncQueueEntry::new_with_retry_deadline(
                operation,
                attempt_count,
                last_attempt_at,
                lease_expires_at,
                retry_not_before,
            )
            .map_err(|_| SqliteStorageError::InvalidStoredSyncOperation)?;
            entries.push(entry);
        }
        Ok(entries)
    }
    fn claim_delivery(
        &self,
        transaction: &mut SqliteTransaction,
        scope: &LocalStorageScope,
        lease: &SyncDeliveryLease,
        claimed_at: i64,
    ) -> Result<bool, Self::Error> {
        if !lease.is_live_at(claimed_at) {
            return Err(SqliteStorageError::InvalidSyncDeliveryClaim);
        }
        let duration = lease
            .expires_at()
            .checked_sub(claimed_at)
            .filter(|duration| *duration > 0)
            .ok_or(SqliteStorageError::InvalidSyncDeliveryClaim)?;
        SqliteLocalStore::claim_delivery(
            self,
            transaction,
            scope,
            lease.operation_id(),
            lease.owner_token().as_str(),
            claimed_at,
            duration,
        )
    }

    fn schedule_retry_claimed(
        &self,
        transaction: &mut SqliteTransaction,
        scope: &LocalStorageScope,
        lease: &SyncDeliveryLease,
        response_received_at: i64,
        retry_after_seconds: Option<u64>,
    ) -> Result<(), Self::Error> {
        if !lease.is_live_at(response_received_at) {
            return Err(SqliteStorageError::SyncDeliveryClaimNotOwned);
        }
        self.schedule_retry_claimed(
            transaction,
            SqliteRetryClaimSchedule {
                scope,
                operation_id: lease.operation_id(),
                owner_token: lease.owner_token().as_str(),
                expected_lease_expires_at: lease.expires_at(),
                response_received_at,
                retry_after_seconds,
            },
        )?;
        Ok(())
    }

    fn acknowledge_claimed(
        &self,
        transaction: &mut SqliteTransaction,
        scope: &LocalStorageScope,
        lease: &SyncDeliveryLease,
        acknowledged_at: i64,
    ) -> Result<(), Self::Error> {
        if !lease.is_live_at(acknowledged_at) {
            return Err(SqliteStorageError::SyncDeliveryClaimNotOwned);
        }
        SqliteLocalStore::acknowledge_claimed(
            self,
            transaction,
            scope,
            lease.operation_id(),
            lease.owner_token().as_str(),
            acknowledged_at,
        )
    }

    fn mark_conflict_claimed(
        &self,
        transaction: &mut SqliteTransaction,
        scope: &LocalStorageScope,
        conflict: SyncConflict,
        lease: &SyncDeliveryLease,
        conflicted_at: i64,
    ) -> Result<(), Self::Error> {
        if conflict.operation_id() != lease.operation_id() || !lease.is_live_at(conflicted_at) {
            return Err(SqliteStorageError::SyncDeliveryClaimNotOwned);
        }
        SqliteLocalStore::mark_conflict_claimed(
            self,
            transaction,
            scope,
            conflict,
            lease.owner_token().as_str(),
            conflicted_at,
        )
    }

    fn mark_rejected_claimed(
        &self,
        transaction: &mut SqliteTransaction,
        scope: &LocalStorageScope,
        operation_id: &SyncOperationId,
        code: SyncServerRejectionCode,
        lease: &SyncDeliveryLease,
        rejected_at: i64,
    ) -> Result<(), Self::Error> {
        if operation_id != lease.operation_id() || !lease.is_live_at(rejected_at) {
            return Err(SqliteStorageError::SyncDeliveryClaimNotOwned);
        }
        SqliteLocalStore::mark_rejected_claimed(
            self,
            transaction,
            scope,
            operation_id,
            lease.owner_token().as_str(),
            code,
            rejected_at,
        )
    }

    fn operation_phase(
        &self,
        transaction: &mut SqliteTransaction,
        scope: &LocalStorageScope,
        operation_id: &SyncOperationId,
    ) -> Result<Option<SyncOperationPhaseKind>, Self::Error> {
        self.sync_operation_phase(transaction, scope, operation_id)
    }

    fn record_attempt(
        &self,
        transaction: &mut SqliteTransaction,
        scope: &LocalStorageScope,
        operation_id: &SyncOperationId,
        attempted_at: i64,
    ) -> Result<u32, Self::Error> {
        ensure_sync_scope(transaction, scope)?;
        if attempted_at < 0 {
            return Err(SqliteStorageError::InvalidSyncAttemptTimestamp);
        }

        let changed = transaction.connection.execute(
            "
            UPDATE sync_outbox
            SET attempt_count = attempt_count + 1, last_attempt_at = ?4
            WHERE user_id = ?1 AND organization_id = ?2
              AND operation_id = ?3 AND state = 'pending'
              AND NOT EXISTS (SELECT 1 FROM sync_outbox_rejections r
                  WHERE r.user_id = sync_outbox.user_id
                    AND r.organization_id = sync_outbox.organization_id
                    AND r.operation_id = sync_outbox.operation_id)
              AND claim_token IS NULL
              AND attempt_count < 4294967295
              AND (last_attempt_at IS NULL OR last_attempt_at <= ?4)
            ",
            params![
                transaction.user_id,
                transaction.organization_id,
                operation_id.as_str(),
                attempted_at
            ],
        )?;

        if changed == 1 {
            let attempts: i64 = transaction.connection.query_row(
                "SELECT attempt_count FROM sync_outbox
                 WHERE user_id = ?1 AND organization_id = ?2 AND operation_id = ?3",
                params![
                    transaction.user_id,
                    transaction.organization_id,
                    operation_id.as_str()
                ],
                |row| row.get(0),
            )?;
            return u32::try_from(attempts)
                .map_err(|_| SqliteStorageError::InvalidStoredSyncOperation);
        }

        let current: Option<(String, i64, Option<i64>, Option<String>)> = transaction
            .connection
            .query_row(
                "SELECT state, attempt_count, last_attempt_at, claim_token FROM sync_outbox
                 WHERE user_id = ?1 AND organization_id = ?2 AND operation_id = ?3",
                params![
                    transaction.user_id,
                    transaction.organization_id,
                    operation_id.as_str()
                ],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .optional()?;

        let Some((state, attempts, last_attempt_at, claim_token)) = current else {
            return Err(SqliteStorageError::SyncOperationNotFound);
        };
        if state != "pending" {
            return Err(SqliteStorageError::SyncOperationNotFound);
        }
        if claim_token.is_some() {
            return Err(SqliteStorageError::SyncDeliveryClaimNotOwned);
        }
        if attempts >= i64::from(u32::MAX) {
            return Err(SqliteStorageError::SyncAttemptCounterOverflow);
        }
        if last_attempt_at.is_some_and(|last| attempted_at < last) {
            return Err(SqliteStorageError::SyncAttemptTimestampRegression);
        }
        Err(SqliteStorageError::InvalidStoredSyncOperation)
    }

    fn acknowledge(
        &self,
        transaction: &mut SqliteTransaction,
        scope: &LocalStorageScope,
        acknowledgement: SyncAcknowledgement,
    ) -> Result<(), Self::Error> {
        ensure_sync_scope(transaction, scope)?;
        let changed = transaction.connection.execute(
            "
            UPDATE sync_outbox
            SET state = 'acknowledged'
            WHERE user_id = ?1 AND organization_id = ?2
              AND operation_id = ?3 AND state = 'pending'
              AND NOT EXISTS (SELECT 1 FROM sync_outbox_rejections r
                  WHERE r.user_id = sync_outbox.user_id
                    AND r.organization_id = sync_outbox.organization_id
                    AND r.operation_id = sync_outbox.operation_id)
              AND claim_token IS NULL
            ",
            params![
                transaction.user_id,
                transaction.organization_id,
                acknowledgement.operation_id().as_str()
            ],
        )?;
        if changed == 0 {
            let state: Option<String> = transaction
                .connection
                .query_row(
                    "SELECT state FROM sync_outbox
                     WHERE user_id = ?1 AND organization_id = ?2 AND operation_id = ?3",
                    params![
                        transaction.user_id,
                        transaction.organization_id,
                        acknowledgement.operation_id().as_str()
                    ],
                    |row| row.get(0),
                )
                .optional()?;
            if state.as_deref() == Some("acknowledged") {
                return Ok(());
            }
            return Err(SqliteStorageError::SyncOperationNotFound);
        }
        Ok(())
    }

    fn mark_conflict(
        &self,
        transaction: &mut SqliteTransaction,
        scope: &LocalStorageScope,
        conflict: SyncConflict,
    ) -> Result<(), Self::Error> {
        ensure_sync_scope(transaction, scope)?;
        let kind = match conflict.kind() {
            SyncConflictKind::ConcurrentModification => "concurrent_modification",
            SyncConflictKind::DeletedRemotely => "deleted_remotely",
            SyncConflictKind::PermissionRevoked => "permission_revoked",
        };
        let changed = transaction.connection.execute(
            "
            UPDATE sync_outbox
            SET state = 'conflicted', conflict_kind = ?4
            WHERE user_id = ?1 AND organization_id = ?2
              AND operation_id = ?3 AND state = 'pending'
              AND NOT EXISTS (SELECT 1 FROM sync_outbox_rejections r
                  WHERE r.user_id = sync_outbox.user_id
                    AND r.organization_id = sync_outbox.organization_id
                    AND r.operation_id = sync_outbox.operation_id)
              AND claim_token IS NULL
            ",
            params![
                transaction.user_id,
                transaction.organization_id,
                conflict.operation_id().as_str(),
                kind
            ],
        )?;
        if changed == 0 {
            return Err(SqliteStorageError::SyncOperationNotFound);
        }
        Ok(())
    }

    fn resolve_conflict(
        &self,
        transaction: &mut SqliteTransaction,
        scope: &LocalStorageScope,
        resolution: SyncConflictResolution<String>,
        resolved_at: i64,
    ) -> Result<SyncConflictResolutionOutcome, Self::Error> {
        ensure_sync_scope(transaction, scope)?;
        if resolved_at < 0 {
            return Err(SqliteStorageError::InvalidSyncAttemptTimestamp);
        }

        let original_id = resolution.conflicted_operation_id().as_str();
        let existing: Option<(String, Option<String>, i64, Option<String>)> =
            transaction.connection
                .query_row(
                    "SELECT resolution_kind, replacement_operation_id, resolved_at,
                            (SELECT payload FROM sync_outbox
                             WHERE user_id = sync_conflict_resolutions.user_id
                               AND organization_id = sync_conflict_resolutions.organization_id
                               AND operation_id = sync_conflict_resolutions.replacement_operation_id)
                     FROM sync_conflict_resolutions
                     WHERE user_id = ?1 AND organization_id = ?2
                       AND conflicted_operation_id = ?3",
                    params![transaction.user_id, transaction.organization_id, original_id],
                    |row| {
                        Ok((
                            row.get(0)?,
                            row.get(1)?,
                            row.get(2)?,
                            row.get(3)?,
                        ))
                    },
                )
                .optional()?;

        let (kind, replacement) = match &resolution {
            SyncConflictResolution::RetryWithReplacement { replacement, .. } => {
                if replacement.scope() != scope {
                    return Err(SqliteStorageError::ContextScopeMismatch);
                }
                ("retry_with_replacement", Some(replacement))
            }
            SyncConflictResolution::DiscardLocal { .. } => ("discard_local", None),
        };
        let replacement_id = replacement.map(|operation| operation.id().as_str().to_owned());

        if let Some((existing_kind, existing_replacement, existing_at, existing_payload)) = existing
        {
            let requested_payload = replacement.map(|operation| operation.payload());
            let existing_metadata = if let Some(existing_id) = existing_replacement.as_deref() {
                let stored: StoredSyncPayloadMetadataRow = transaction.connection.query_row(
                    "SELECT payload_kind, payload_schema_version, digest_algorithm,
                                canonicalization, payload_digest, canonical_payload
                         FROM sync_outbox
                         WHERE user_id = ?1 AND organization_id = ?2 AND operation_id = ?3",
                    params![
                        transaction.user_id,
                        transaction.organization_id,
                        existing_id
                    ],
                    |row| {
                        Ok((
                            row.get(0)?,
                            row.get(1)?,
                            row.get(2)?,
                            row.get(3)?,
                            row.get(4)?,
                            row.get(5)?,
                        ))
                    },
                )?;
                decode_payload_metadata(stored.0, stored.1, stored.2, stored.3, stored.4, stored.5)?
            } else {
                None
            };
            let requested_metadata = replacement.and_then(|operation| operation.payload_metadata());
            if existing_kind == kind
                && existing_replacement == replacement_id
                && existing_at == resolved_at
                && existing_payload.as_deref() == requested_payload.map(String::as_str)
                && existing_metadata.as_ref() == requested_metadata
            {
                return Ok(SyncConflictResolutionOutcome::AlreadyResolved);
            }
            return Err(SqliteStorageError::SyncConflictAlreadyResolved);
        }

        let state: Option<String> = transaction
            .connection
            .query_row(
                "SELECT state FROM sync_outbox
                 WHERE user_id = ?1 AND organization_id = ?2 AND operation_id = ?3",
                params![
                    transaction.user_id,
                    transaction.organization_id,
                    original_id
                ],
                |row| row.get(0),
            )
            .optional()?;
        if state.as_deref() != Some("conflicted") {
            return Err(SqliteStorageError::SyncOperationNotFound);
        }

        transaction
            .connection
            .execute_batch("SAVEPOINT resolve_sync_conflict")?;
        let result = (|| {
            if let Some(replacement) = replacement {
                let metadata = replacement.payload_metadata();
                let stored_payload = replacement.payload();
                transaction.connection.execute(
                    "INSERT INTO sync_outbox
                        (user_id, organization_id, operation_id, payload, state, conflict_kind,
                         payload_kind, payload_schema_version, digest_algorithm, canonicalization, payload_digest, canonical_payload)
                     VALUES (?1, ?2, ?3, ?4, 'pending', NULL, ?5, ?6, ?7, ?8, ?9, ?10)",
                    params![
                        transaction.user_id,
                        transaction.organization_id,
                        replacement.id().as_str(),
                        stored_payload,
                        metadata.map(|value| value.payload_kind()),
                        metadata.map(|value| i64::from(value.schema_version())),
                        metadata.map(|value| value.digest_algorithm()),
                        metadata.map(|value| value.canonicalization()),
                        metadata.map(|value| digest_to_hex(value.digest())),
                        metadata.and_then(|value| value.canonical_payload_bytes())
                    ],
                )?;
            }

            transaction.connection.execute(
                "INSERT INTO sync_conflict_resolutions
                    (user_id, organization_id, conflicted_operation_id,
                     resolution_kind, replacement_operation_id, resolved_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    transaction.user_id,
                    transaction.organization_id,
                    original_id,
                    kind,
                    replacement_id,
                    resolved_at
                ],
            )?;
            Ok::<(), SqliteStorageError>(())
        })();

        match result {
            Ok(()) => {
                transaction
                    .connection
                    .execute_batch("RELEASE SAVEPOINT resolve_sync_conflict")?;
                Ok(SyncConflictResolutionOutcome::Resolved)
            }
            Err(error) => {
                transaction.connection.execute_batch(
                    "ROLLBACK TO SAVEPOINT resolve_sync_conflict;
                     RELEASE SAVEPOINT resolve_sync_conflict",
                )?;
                Err(error)
            }
        }
    }
}

fn encode_measurement_operation(
    operation: SyncOperation<MeasurementRecord>,
) -> Result<SyncOperation<String>, SqliteStorageError> {
    let metadata = operation
        .payload_metadata()
        .cloned()
        .ok_or(SqliteStorageError::InvalidStoredSyncOperation)?;
    let stored = operation.payload().encode_for_storage(Some(&metadata))?;
    Ok(SyncOperation::new_versioned(
        operation.id().clone(),
        operation.scope().clone(),
        stored,
        metadata,
    ))
}

fn decode_measurement_operation(
    operation: SyncOperation<String>,
) -> Result<SyncOperation<MeasurementRecord>, SqliteStorageError> {
    let metadata = operation
        .payload_metadata()
        .cloned()
        .ok_or(SqliteStorageError::InvalidStoredSyncOperation)?;
    let measurement =
        MeasurementRecord::decode_from_storage(operation.payload(), Some(metadata.clone()))?;
    Ok(SyncOperation::new_versioned(
        operation.id().clone(),
        operation.scope().clone(),
        measurement,
        metadata,
    ))
}

fn encode_laboratory_measurement_operation(
    operation: SyncOperation<LaboratoryMeasurementRecord>,
) -> Result<SyncOperation<String>, SqliteStorageError> {
    let metadata = operation
        .payload_metadata()
        .cloned()
        .ok_or(SqliteStorageError::InvalidStoredSyncOperation)?;
    let stored = operation.payload().encode_for_storage(Some(&metadata))?;
    Ok(SyncOperation::new_versioned(
        operation.id().clone(),
        operation.scope().clone(),
        stored,
        metadata,
    ))
}

fn decode_laboratory_measurement_operation(
    operation: SyncOperation<String>,
) -> Result<SyncOperation<LaboratoryMeasurementRecord>, SqliteStorageError> {
    let metadata = operation
        .payload_metadata()
        .cloned()
        .ok_or(SqliteStorageError::InvalidStoredSyncOperation)?;
    let measurement = LaboratoryMeasurementRecord::decode_from_storage(
        operation.payload(),
        Some(metadata.clone()),
    )?;
    Ok(SyncOperation::new_versioned(
        operation.id().clone(),
        operation.scope().clone(),
        measurement,
        metadata,
    ))
}

/// Typed facade for measurement payloads. Keeping it separate from the
/// legacy string-payload store prevents ambiguous trait resolution at call sites.
pub struct SqliteMeasurementSyncQueue<'a> {
    store: &'a SqliteLocalStore,
}

impl<'a> SqliteMeasurementSyncQueue<'a> {
    pub fn new(store: &'a SqliteLocalStore) -> Self {
        Self { store }
    }
}

impl OfflineSyncQueuePort<SqliteTransaction, MeasurementRecord> for SqliteMeasurementSyncQueue<'_> {
    type Error = SqliteStorageError;

    fn enqueue(
        &self,
        transaction: &mut SqliteTransaction,
        scope: &LocalStorageScope,
        operation: SyncOperation<MeasurementRecord>,
    ) -> Result<SyncEnqueueOutcome, Self::Error> {
        let operation = encode_measurement_operation(operation)?;
        <SqliteLocalStore as OfflineSyncQueuePort<SqliteTransaction, String>>::enqueue(
            self.store,
            transaction,
            scope,
            operation,
        )
    }

    fn pending(
        &self,
        transaction: &mut SqliteTransaction,
        scope: &LocalStorageScope,
        limit: usize,
    ) -> Result<Vec<SyncOperation<MeasurementRecord>>, Self::Error> {
        <SqliteLocalStore as OfflineSyncQueuePort<SqliteTransaction, String>>::pending(
            self.store,
            transaction,
            scope,
            limit,
        )?
        .into_iter()
        .map(decode_measurement_operation)
        .collect()
    }

    fn pending_entries(
        &self,
        transaction: &mut SqliteTransaction,
        scope: &LocalStorageScope,
        limit: usize,
    ) -> Result<Vec<SyncQueueEntry<MeasurementRecord>>, Self::Error> {
        <SqliteLocalStore as OfflineSyncQueuePort<SqliteTransaction, String>>::pending_entries(
            self.store,
            transaction,
            scope,
            limit,
        )?
        .into_iter()
        .map(|entry| {
            let operation = decode_measurement_operation(entry.operation().clone())?;
            SyncQueueEntry::new_with_retry_deadline(
                operation,
                entry.attempt_count(),
                entry.last_attempt_at(),
                entry.delivery_lease_expires_at(),
                entry.server_retry_not_before(),
            )
            .map_err(|_| SqliteStorageError::InvalidStoredSyncOperation)
        })
        .collect()
    }

    fn record_attempt(
        &self,
        transaction: &mut SqliteTransaction,
        scope: &LocalStorageScope,
        operation_id: &SyncOperationId,
        attempted_at: i64,
    ) -> Result<u32, Self::Error> {
        <SqliteLocalStore as OfflineSyncQueuePort<SqliteTransaction, String>>::record_attempt(
            self.store,
            transaction,
            scope,
            operation_id,
            attempted_at,
        )
    }

    fn claim_delivery(
        &self,
        transaction: &mut SqliteTransaction,
        scope: &LocalStorageScope,
        lease: &SyncDeliveryLease,
        claimed_at: i64,
    ) -> Result<bool, Self::Error> {
        <SqliteLocalStore as OfflineSyncQueuePort<SqliteTransaction, String>>::claim_delivery(
            self.store,
            transaction,
            scope,
            lease,
            claimed_at,
        )
    }

    fn schedule_retry_claimed(
        &self,
        transaction: &mut SqliteTransaction,
        scope: &LocalStorageScope,
        lease: &SyncDeliveryLease,
        response_received_at: i64,
        retry_after_seconds: Option<u64>,
    ) -> Result<(), Self::Error> {
        <SqliteLocalStore as OfflineSyncQueuePort<SqliteTransaction, String>>::schedule_retry_claimed(
            self.store,
            transaction,
            scope,
            lease,
            response_received_at,
            retry_after_seconds,
        )
    }

    fn acknowledge_claimed(
        &self,
        transaction: &mut SqliteTransaction,
        scope: &LocalStorageScope,
        lease: &SyncDeliveryLease,
        acknowledged_at: i64,
    ) -> Result<(), Self::Error> {
        <SqliteLocalStore as OfflineSyncQueuePort<SqliteTransaction, String>>::acknowledge_claimed(
            self.store,
            transaction,
            scope,
            lease,
            acknowledged_at,
        )
    }

    fn mark_conflict_claimed(
        &self,
        transaction: &mut SqliteTransaction,
        scope: &LocalStorageScope,
        conflict: SyncConflict,
        lease: &SyncDeliveryLease,
        conflicted_at: i64,
    ) -> Result<(), Self::Error> {
        <SqliteLocalStore as OfflineSyncQueuePort<SqliteTransaction, String>>::mark_conflict_claimed(
            self.store,
            transaction,
            scope,
            conflict,
            lease,
            conflicted_at,
        )
    }

    fn mark_rejected_claimed(
        &self,
        transaction: &mut SqliteTransaction,
        scope: &LocalStorageScope,
        operation_id: &SyncOperationId,
        code: SyncServerRejectionCode,
        lease: &SyncDeliveryLease,
        rejected_at: i64,
    ) -> Result<(), Self::Error> {
        <SqliteLocalStore as OfflineSyncQueuePort<SqliteTransaction, String>>::mark_rejected_claimed(
            self.store,
            transaction,
            scope,
            operation_id,
            code,
            lease,
            rejected_at,
        )
    }

    fn acknowledge(
        &self,
        transaction: &mut SqliteTransaction,
        scope: &LocalStorageScope,
        acknowledgement: SyncAcknowledgement,
    ) -> Result<(), Self::Error> {
        <SqliteLocalStore as OfflineSyncQueuePort<SqliteTransaction, String>>::acknowledge(
            self.store,
            transaction,
            scope,
            acknowledgement,
        )
    }

    fn mark_conflict(
        &self,
        transaction: &mut SqliteTransaction,
        scope: &LocalStorageScope,
        conflict: SyncConflict,
    ) -> Result<(), Self::Error> {
        <SqliteLocalStore as OfflineSyncQueuePort<SqliteTransaction, String>>::mark_conflict(
            self.store,
            transaction,
            scope,
            conflict,
        )
    }

    fn resolve_conflict(
        &self,
        transaction: &mut SqliteTransaction,
        scope: &LocalStorageScope,
        resolution: SyncConflictResolution<MeasurementRecord>,
        resolved_at: i64,
    ) -> Result<SyncConflictResolutionOutcome, Self::Error> {
        let stored_resolution = match resolution {
            SyncConflictResolution::RetryWithReplacement {
                conflicted_operation_id,
                replacement,
            } => SyncConflictResolution::RetryWithReplacement {
                conflicted_operation_id,
                replacement: encode_measurement_operation(replacement)?,
            },
            SyncConflictResolution::DiscardLocal {
                conflicted_operation_id,
            } => SyncConflictResolution::DiscardLocal {
                conflicted_operation_id,
            },
        };
        <SqliteLocalStore as OfflineSyncQueuePort<SqliteTransaction, String>>::resolve_conflict(
            self.store,
            transaction,
            scope,
            stored_resolution,
            resolved_at,
        )
    }
}

/// Typed SQLite queue for the canonical Laboratory measurement model (BALM v2).
/// The legacy Core measurement queue remains v1-only and unchanged.
pub struct SqliteLaboratoryMeasurementSyncQueue<'a> {
    store: &'a SqliteLocalStore,
}

impl<'a> SqliteLaboratoryMeasurementSyncQueue<'a> {
    pub fn new(store: &'a SqliteLocalStore) -> Self {
        Self { store }
    }
}

impl OfflineSyncQueuePort<SqliteTransaction, LaboratoryMeasurementRecord>
    for SqliteLaboratoryMeasurementSyncQueue<'_>
{
    type Error = SqliteStorageError;

    fn enqueue(
        &self,
        transaction: &mut SqliteTransaction,
        scope: &LocalStorageScope,
        operation: SyncOperation<LaboratoryMeasurementRecord>,
    ) -> Result<SyncEnqueueOutcome, Self::Error> {
        let operation = encode_laboratory_measurement_operation(operation)?;
        <SqliteLocalStore as OfflineSyncQueuePort<SqliteTransaction, String>>::enqueue(
            self.store,
            transaction,
            scope,
            operation,
        )
    }

    fn pending(
        &self,
        transaction: &mut SqliteTransaction,
        scope: &LocalStorageScope,
        limit: usize,
    ) -> Result<Vec<SyncOperation<LaboratoryMeasurementRecord>>, Self::Error> {
        <SqliteLocalStore as OfflineSyncQueuePort<SqliteTransaction, String>>::pending(
            self.store,
            transaction,
            scope,
            limit,
        )?
        .into_iter()
        .map(decode_laboratory_measurement_operation)
        .collect()
    }

    fn pending_entries(
        &self,
        transaction: &mut SqliteTransaction,
        scope: &LocalStorageScope,
        limit: usize,
    ) -> Result<Vec<SyncQueueEntry<LaboratoryMeasurementRecord>>, Self::Error> {
        <SqliteLocalStore as OfflineSyncQueuePort<SqliteTransaction, String>>::pending_entries(
            self.store,
            transaction,
            scope,
            limit,
        )?
        .into_iter()
        .map(|entry| {
            let operation = decode_laboratory_measurement_operation(entry.operation().clone())?;
            SyncQueueEntry::new_with_retry_deadline(
                operation,
                entry.attempt_count(),
                entry.last_attempt_at(),
                entry.delivery_lease_expires_at(),
                entry.server_retry_not_before(),
            )
            .map_err(|_| SqliteStorageError::InvalidStoredSyncOperation)
        })
        .collect()
    }

    fn record_attempt(
        &self,
        transaction: &mut SqliteTransaction,
        scope: &LocalStorageScope,
        operation_id: &SyncOperationId,
        attempted_at: i64,
    ) -> Result<u32, Self::Error> {
        <SqliteLocalStore as OfflineSyncQueuePort<SqliteTransaction, String>>::record_attempt(
            self.store,
            transaction,
            scope,
            operation_id,
            attempted_at,
        )
    }

    fn claim_delivery(
        &self,
        transaction: &mut SqliteTransaction,
        scope: &LocalStorageScope,
        lease: &SyncDeliveryLease,
        claimed_at: i64,
    ) -> Result<bool, Self::Error> {
        <SqliteLocalStore as OfflineSyncQueuePort<SqliteTransaction, String>>::claim_delivery(
            self.store,
            transaction,
            scope,
            lease,
            claimed_at,
        )
    }

    fn schedule_retry_claimed(
        &self,
        transaction: &mut SqliteTransaction,
        scope: &LocalStorageScope,
        lease: &SyncDeliveryLease,
        response_received_at: i64,
        retry_after_seconds: Option<u64>,
    ) -> Result<(), Self::Error> {
        <SqliteLocalStore as OfflineSyncQueuePort<SqliteTransaction, String>>::schedule_retry_claimed(
            self.store,
            transaction,
            scope,
            lease,
            response_received_at,
            retry_after_seconds,
        )
    }

    fn acknowledge_claimed(
        &self,
        transaction: &mut SqliteTransaction,
        scope: &LocalStorageScope,
        lease: &SyncDeliveryLease,
        acknowledged_at: i64,
    ) -> Result<(), Self::Error> {
        <SqliteLocalStore as OfflineSyncQueuePort<SqliteTransaction, String>>::acknowledge_claimed(
            self.store,
            transaction,
            scope,
            lease,
            acknowledged_at,
        )
    }

    fn mark_conflict_claimed(
        &self,
        transaction: &mut SqliteTransaction,
        scope: &LocalStorageScope,
        conflict: SyncConflict,
        lease: &SyncDeliveryLease,
        conflicted_at: i64,
    ) -> Result<(), Self::Error> {
        <SqliteLocalStore as OfflineSyncQueuePort<SqliteTransaction, String>>::mark_conflict_claimed(
            self.store,
            transaction,
            scope,
            conflict,
            lease,
            conflicted_at,
        )
    }

    fn mark_rejected_claimed(
        &self,
        transaction: &mut SqliteTransaction,
        scope: &LocalStorageScope,
        operation_id: &SyncOperationId,
        code: SyncServerRejectionCode,
        lease: &SyncDeliveryLease,
        rejected_at: i64,
    ) -> Result<(), Self::Error> {
        <SqliteLocalStore as OfflineSyncQueuePort<SqliteTransaction, String>>::mark_rejected_claimed(
            self.store,
            transaction,
            scope,
            operation_id,
            code,
            lease,
            rejected_at,
        )
    }

    fn acknowledge(
        &self,
        transaction: &mut SqliteTransaction,
        scope: &LocalStorageScope,
        acknowledgement: SyncAcknowledgement,
    ) -> Result<(), Self::Error> {
        <SqliteLocalStore as OfflineSyncQueuePort<SqliteTransaction, String>>::acknowledge(
            self.store,
            transaction,
            scope,
            acknowledgement,
        )
    }

    fn mark_conflict(
        &self,
        transaction: &mut SqliteTransaction,
        scope: &LocalStorageScope,
        conflict: SyncConflict,
    ) -> Result<(), Self::Error> {
        <SqliteLocalStore as OfflineSyncQueuePort<SqliteTransaction, String>>::mark_conflict(
            self.store,
            transaction,
            scope,
            conflict,
        )
    }

    fn resolve_conflict(
        &self,
        transaction: &mut SqliteTransaction,
        scope: &LocalStorageScope,
        resolution: SyncConflictResolution<LaboratoryMeasurementRecord>,
        resolved_at: i64,
    ) -> Result<SyncConflictResolutionOutcome, Self::Error> {
        let stored_resolution = match resolution {
            SyncConflictResolution::RetryWithReplacement {
                conflicted_operation_id,
                replacement,
            } => SyncConflictResolution::RetryWithReplacement {
                conflicted_operation_id,
                replacement: encode_laboratory_measurement_operation(replacement)?,
            },
            SyncConflictResolution::DiscardLocal {
                conflicted_operation_id,
            } => SyncConflictResolution::DiscardLocal {
                conflicted_operation_id,
            },
        };
        <SqliteLocalStore as OfflineSyncQueuePort<SqliteTransaction, String>>::resolve_conflict(
            self.store,
            transaction,
            scope,
            stored_resolution,
            resolved_at,
        )
    }
}

fn ensure_sync_scope(
    transaction: &SqliteTransaction,
    scope: &LocalStorageScope,
) -> Result<(), SqliteStorageError> {
    if transaction.user_id != scope.user_id().as_str()
        || transaction.organization_id != scope.organization_id().as_str()
    {
        return Err(SqliteStorageError::ContextScopeMismatch);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{
        SqliteLocalStore, SqliteMeasurementSyncQueue, SqliteRetryClaimSchedule, SqliteStorageError,
        SqliteTransaction, StoredSyncOutboxRow,
    };
    use cultureops_core::{
        decide_next_sync_delivery, ApplicationContext, ApplicationTransaction, CultureId,
        LocalStorageScope, MeasurementHistoryPort, MeasurementId, MeasurementRecord,
        ObservationTarget, OfflineSyncQueuePort, OrganizationId, RequestId, SampleId,
        SyncAcknowledgement, SyncConflict, SyncConflictKind, SyncConflictResolution,
        SyncConflictResolutionOutcome, SyncDeliveryDecision, SyncDeliveryLease,
        SyncDeliveryOwnerToken, SyncEnqueueOutcome, SyncOperation, SyncOperationId,
        SyncOperationPhaseKind, SyncPayloadDigest, SyncPayloadMetadata, SyncRetryPolicy,
        SyncServerRejectionCode, UserId,
    };
    use cultureops_laboratory::{
        Material, MaterialCategory, MaterialLot, MaterialRegister, MeasurementSubject,
        MeasurementSubjectKind,
    };
    use rusqlite::params;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::Duration;

    struct OnePageStacTransport {
        response: String,
    }

    impl cultureops_application_adapters::StacHttpTransport for OnePageStacTransport {
        fn post_json(&self, _url: &str, _body: &str) -> Result<String, String> {
            Ok(self.response.clone())
        }

        fn get_json(&self, _url: &str) -> Result<String, String> {
            Err("unexpected pagination request".to_owned())
        }
    }

    type LegacySyncPayloadMetadataRow = (
        Option<String>,
        Option<i64>,
        Option<String>,
        Option<String>,
        Option<String>,
    );

    static NEXT_DB: AtomicU64 = AtomicU64::new(0);

    fn database_path() -> std::path::PathBuf {
        let id = NEXT_DB.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!("cultureops-sqlite-{}-{id}.db", std::process::id()))
    }

    #[test]
    fn product_adapter_scope_guard_accepts_only_the_transaction_partition() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let owner = ApplicationContext::new(
            UserId::parse("adapter-owner").unwrap(),
            OrganizationId::parse("adapter-org").unwrap(),
            RequestId::parse("adapter-request").unwrap(),
        );
        let foreign_user = ApplicationContext::new(
            UserId::parse("adapter-other-user").unwrap(),
            OrganizationId::parse("adapter-org").unwrap(),
            RequestId::parse("adapter-request").unwrap(),
        );
        let transaction = store
            .begin_local(&LocalStorageScope::from_context(&owner))
            .unwrap();

        assert!(transaction
            .ensure_scope(&LocalStorageScope::from_context(&owner))
            .is_ok());
        assert!(matches!(
            transaction.ensure_scope(&LocalStorageScope::from_context(&foreign_user)),
            Err(SqliteStorageError::ContextScopeMismatch)
        ));

        drop(transaction);
        drop(store);
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(path.with_extension("db-wal"));
        let _ = std::fs::remove_file(path.with_extension("db-shm"));
    }

    fn sync_operation(id: &str, scope: LocalStorageScope, payload: &str) -> SyncOperation<String> {
        SyncOperation::new(
            SyncOperationId::parse(id).unwrap(),
            scope,
            payload.to_owned(),
        )
    }

    fn versioned_sync_operation(
        id: &str,
        scope: LocalStorageScope,
        payload: &str,
        digest_byte: u8,
    ) -> SyncOperation<String> {
        let mut canonical_bytes = payload.as_bytes().to_vec();
        canonical_bytes.push(digest_byte);
        let metadata = SyncPayloadMetadata::from_canonical_bytes(
            "measurement",
            2,
            "sha256",
            "json-c14n-v1",
            &canonical_bytes,
        )
        .unwrap();
        SyncOperation::new_versioned(
            SyncOperationId::parse(id).unwrap(),
            scope,
            payload.to_owned(),
            metadata,
        )
    }

    fn scope(user: &str, organization: &str) -> LocalStorageScope {
        LocalStorageScope::from_context(&cultureops_core::ApplicationContext::new(
            UserId::parse(user).unwrap(),
            OrganizationId::parse(organization).unwrap(),
            cultureops_core::RequestId::parse("sqlite-test-request").unwrap(),
        ))
    }

    #[test]
    fn sqlite_v9_migration_preserves_material_lots_when_upgrading_to_current_schema() {
        let path = database_path();
        {
            let connection = rusqlite::Connection::open(&path).unwrap();
            connection
                .execute_batch(
                    "CREATE TABLE local_storage_metadata (
                    key TEXT PRIMARY KEY NOT NULL,
                    value TEXT NOT NULL
                ) WITHOUT ROWID;
                CREATE TABLE sync_outbox (
                    sequence INTEGER PRIMARY KEY AUTOINCREMENT,
                    user_id TEXT NOT NULL,
                    organization_id TEXT NOT NULL,
                    operation_id TEXT NOT NULL,
                    payload TEXT NOT NULL,
                    state TEXT NOT NULL,
                    conflict_kind TEXT,
                    attempt_count INTEGER NOT NULL DEFAULT 0,
                    last_attempt_at INTEGER,
                    payload_kind TEXT,
                    payload_schema_version INTEGER,
                    digest_algorithm TEXT,
                    canonicalization TEXT,
                    payload_digest TEXT,
                    canonical_payload BLOB,
                    claim_token TEXT,
                    claim_expires_at INTEGER
                );
                INSERT INTO sync_outbox (
                    user_id, organization_id, operation_id, payload, state
                ) VALUES (
                    'migration-user', 'migration-org', 'migration-op', 'preserved-v9-payload', 'pending'
                );
                INSERT INTO local_storage_metadata (key, value)
                VALUES ('schema_version', '9');
                PRAGMA user_version = 9;",
                )
                .unwrap();
        }

        let store = SqliteLocalStore::open(&path).unwrap();
        drop(store);

        let connection = rusqlite::Connection::open(&path).unwrap();
        let version: i64 = connection
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        let table_count: i64 = connection.query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'material_lots'",
            [],
            |row| row.get(0),
        ).unwrap();
        let preserved_payload: String = connection
            .query_row(
                "SELECT payload FROM sync_outbox WHERE operation_id = 'migration-op'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(version, 12);
        assert_eq!(table_count, 1);
        assert_eq!(preserved_payload, "preserved-v9-payload");
        drop(connection);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn sqlite_v10_to_v12_migration_creates_revisioned_stock_fulfillment_tables() {
        let path = database_path();
        {
            let connection = rusqlite::Connection::open(&path).unwrap();
            connection
                .execute_batch(
                    "CREATE TABLE local_storage_metadata (
                        key TEXT PRIMARY KEY NOT NULL,
                        value TEXT NOT NULL
                    ) WITHOUT ROWID;
                    CREATE TABLE material_lots (
                        user_id TEXT NOT NULL,
                        organization_id TEXT NOT NULL,
                        lot_id TEXT NOT NULL,
                        material_id TEXT NOT NULL,
                        lot_code TEXT NOT NULL,
                        received_at INTEGER NOT NULL,
                        expires_at INTEGER,
                        quantity REAL NOT NULL,
                        unit_code TEXT NOT NULL,
                        PRIMARY KEY (user_id, organization_id, lot_id)
                    ) WITHOUT ROWID;
                    CREATE TABLE sync_outbox (
                    sequence INTEGER PRIMARY KEY AUTOINCREMENT,
                    user_id TEXT NOT NULL,
                    organization_id TEXT NOT NULL,
                    operation_id TEXT NOT NULL,
                    payload TEXT NOT NULL,
                    state TEXT NOT NULL,
                    conflict_kind TEXT,
                    attempt_count INTEGER NOT NULL DEFAULT 0,
                    last_attempt_at INTEGER,
                    payload_kind TEXT,
                    payload_schema_version INTEGER,
                    digest_algorithm TEXT,
                    canonicalization TEXT,
                    payload_digest TEXT,
                    canonical_payload BLOB,
                    claim_token TEXT,
                    claim_expires_at INTEGER
                );
                    INSERT INTO local_storage_metadata (key, value)
                    VALUES ('schema_version', '10');
                    PRAGMA user_version = 10;",
                )
                .unwrap();
        }

        let store = SqliteLocalStore::open(&path).unwrap();
        drop(store);

        let connection = rusqlite::Connection::open(&path).unwrap();
        let version: i64 = connection
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        let tables: i64 = connection
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master
                 WHERE type = 'table' AND name IN (
                    'stock_fulfillment_revisions',
                    'stock_movements',
                    'stock_reservation_events',
                    'stock_allocation_events',
                    'stock_consumption_links'
                 )",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(version, 12);
        assert_eq!(tables, 5);
        drop(connection);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn typed_material_lots_are_isolated_by_user_and_organization() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let lot =
            MaterialLot::new("LOT-SCOPED", "MAT-GRAIN", "BATCH-A", 1, None, 3.0, "kg").unwrap();
        let mut writer = store.begin_local(&scope("user-a", "org-a")).unwrap();
        writer.put_material_lot(&lot).unwrap();
        writer.commit().unwrap();

        let materials = MaterialRegister::new(vec![Material::new(
            "MAT-GRAIN",
            "Grain",
            MaterialCategory::Substrate,
        )
        .unwrap()])
        .unwrap();
        let other_user = store.begin_local(&scope("user-b", "org-a")).unwrap();
        assert!(other_user
            .load_material_lots(&materials)
            .unwrap()
            .lots()
            .is_empty());
        other_user.commit().unwrap();
        let other_org = store.begin_local(&scope("user-a", "org-b")).unwrap();
        assert!(other_org
            .load_material_lots(&materials)
            .unwrap()
            .lots()
            .is_empty());
        other_org.commit().unwrap();

        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn typed_material_lots_survive_reopening_the_store_and_reconstruct_against_catalogue() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let materials = MaterialRegister::new(vec![Material::new(
            "MAT-GRAIN",
            "Grain",
            MaterialCategory::Substrate,
        )
        .unwrap()])
        .unwrap();
        let lot = MaterialLot::new(
            "LOT-001",
            "MAT-GRAIN",
            "SUPPLIER-2026-01",
            100,
            Some(500),
            12.5,
            "kg",
        )
        .unwrap();

        let mut writer = store.begin_local(&scope("user-a", "org-a")).unwrap();
        writer.put_material_lot(&lot).unwrap();
        writer.commit().unwrap();
        drop(store);

        let reopened = SqliteLocalStore::open(&path).unwrap();
        let reader = reopened.begin_local(&scope("user-a", "org-a")).unwrap();
        let lots = reader.load_material_lots(&materials).unwrap();
        let restored = lots
            .lot(&cultureops_laboratory::MaterialLotId::parse("LOT-001").unwrap())
            .unwrap();
        assert_eq!(restored.material_id().as_str(), "MAT-GRAIN");
        assert_eq!(restored.lot_code(), "SUPPLIER-2026-01");
        assert_eq!(restored.received_at(), 100);
        assert_eq!(restored.expires_at(), Some(500));
        assert_eq!(restored.quantity(), 12.5);
        assert_eq!(restored.unit_code(), "kg");
        reader.commit().unwrap();

        drop(reopened);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn duplicate_material_lot_id_is_rejected_without_overwriting_the_original() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let original =
            MaterialLot::new("LOT-DUP", "MAT-GRAIN", "BATCH-ORIGINAL", 1, None, 3.0, "kg").unwrap();
        let replacement = MaterialLot::new(
            "LOT-DUP",
            "MAT-GRAIN",
            "BATCH-REPLACEMENT",
            2,
            None,
            9.0,
            "kg",
        )
        .unwrap();

        let mut writer = store.begin_local(&scope("user-a", "org-a")).unwrap();
        writer.put_material_lot(&original).unwrap();
        assert!(writer.put_material_lot(&replacement).is_err());
        writer.commit().unwrap();

        let materials = MaterialRegister::new(vec![Material::new(
            "MAT-GRAIN",
            "Grain",
            MaterialCategory::Substrate,
        )
        .unwrap()])
        .unwrap();
        let reader = store.begin_local(&scope("user-a", "org-a")).unwrap();
        let lots = reader.load_material_lots(&materials).unwrap();
        let restored = lots
            .lot(&cultureops_laboratory::MaterialLotId::parse("LOT-DUP").unwrap())
            .unwrap();
        assert_eq!(restored.lot_code(), "BATCH-ORIGINAL");
        assert_eq!(restored.quantity(), 3.0);
        reader.commit().unwrap();

        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn dropping_uncommitted_material_lot_write_rolls_back() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        {
            let mut writer = store.begin_local(&scope("user-a", "org-a")).unwrap();
            let lot = MaterialLot::new("LOT-ROLLBACK", "MAT-GRAIN", "BATCH-R", 1, None, 3.0, "kg")
                .unwrap();
            writer.put_material_lot(&lot).unwrap();
        }

        let materials = MaterialRegister::new(vec![Material::new(
            "MAT-GRAIN",
            "Grain",
            MaterialCategory::Substrate,
        )
        .unwrap()])
        .unwrap();
        let reader = store.begin_local(&scope("user-a", "org-a")).unwrap();
        assert!(reader
            .load_material_lots(&materials)
            .unwrap()
            .lots()
            .is_empty());
        reader.commit().unwrap();

        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn material_lot_load_rejects_unknown_catalogue_references() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let lot =
            MaterialLot::new("LOT-UNKNOWN", "MAT-MISSING", "BATCH-U", 1, None, 3.0, "kg").unwrap();
        let mut writer = store.begin_local(&scope("user-a", "org-a")).unwrap();
        writer.put_material_lot(&lot).unwrap();
        writer.commit().unwrap();

        let empty_materials = MaterialRegister::new(vec![]).unwrap();
        let reader = store.begin_local(&scope("user-a", "org-a")).unwrap();
        assert!(matches!(
            reader.load_material_lots(&empty_materials),
            Err(SqliteStorageError::InvalidStoredMaterialLot)
        ));
        reader.commit().unwrap();

        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn stac_search_evidence_flows_into_scoped_sqlite_storage() {
        use cultureops_application_adapters::{
            search_and_persist_satellite_evidence, StacItemSearchClient,
        };
        use cultureops_green_tech::{EnvironmentalProvider, SatelliteSceneQuery};

        let response = r#"{
            "type": "FeatureCollection",
            "features": [{
                "type": "Feature",
                "id": "integrated-scene-1",
                "collection": "sentinel-2-l2a",
                "bbox": [-1.0, 35.0, 2.0, 37.0],
                "properties": {
                    "datetime": "2026-12-01T10:30:00Z",
                    "eo:cloud_cover": 6.0
                },
                "assets": {
                    "visual": {
                        "href": "https://assets.example.com/visual.tif?token=temporary",
                        "type": "image/tiff",
                        "roles": ["visual"]
                    }
                },
                "links": [{
                    "rel": "self",
                    "href": "https://catalogue.example/items/integrated-scene-1"
                }]
            }]
        }"#;
        let client = StacItemSearchClient::new(
            "https://catalogue.example/search",
            EnvironmentalProvider::CopernicusSentinel2,
            vec!["sentinel-2-l2a".to_owned()],
            OnePageStacTransport {
                response: response.to_owned(),
            },
        )
        .unwrap();
        let query = SatelliteSceneQuery::new(None, None, None, None).unwrap();

        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let evidence = search_and_persist_satellite_evidence(&client, &query, 10, |batch| {
            let mut writer = store.begin_local(&scope("user-a", "org-a"))?;
            for scene in batch {
                writer.put_satellite_scene_evidence(scene)?;
            }
            writer.commit()
        })
        .unwrap();

        let reader = store.begin_local(&scope("user-a", "org-a")).unwrap();
        let loaded = reader
            .load_satellite_scene_evidence("integrated-scene-1")
            .unwrap()
            .unwrap();
        assert_eq!(loaded, evidence[0]);
        let raw = reader
            .get_record("satellite_scene_evidence", "integrated-scene-1")
            .unwrap()
            .unwrap();
        assert!(!raw.contains("assets.example"));
        assert!(!raw.contains("temporary"));
        reader.commit().unwrap();

        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn satellite_scene_evidence_batch_rolls_back_every_insert_when_one_scene_is_duplicate() {
        let path = std::env::temp_dir().join(format!(
            "cultureops-satellite-batch-{}.sqlite",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&path);
        let store = SqliteLocalStore::open(&path).unwrap();
        let scope = scope("user-a", "org-a");
        let scene = |id: &str| {
            let scene = cultureops_green_tech::SatelliteScene::new(
                id,
                cultureops_green_tech::EnvironmentalProvider::CopernicusSentinel2,
                "sentinel-2-l2a",
                1_800_000_000,
                Some(5.0),
                [-1.0, 35.0, 2.0, 37.0],
                format!("https://catalogue.example/items/{id}"),
            )
            .unwrap();
            cultureops_green_tech::SatelliteSceneEvidence::new(scene, Vec::new()).unwrap()
        };
        let first = scene("batch-first");
        let duplicate = scene("batch-first");
        let mut transaction = store.begin_local(&scope).unwrap();

        assert!(transaction
            .put_satellite_scene_evidence_batch(&[first, duplicate])
            .is_err());
        assert!(transaction
            .list_records("satellite_scene_evidence")
            .unwrap()
            .is_empty());
        transaction.commit().unwrap();

        let verify = store.begin_local(&scope).unwrap();
        assert!(verify
            .load_satellite_scene_evidence("batch-first")
            .unwrap()
            .is_none());
        verify.commit().unwrap();
        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn satellite_scene_evidence_survives_reopening_without_persisting_asset_hrefs() {
        use cultureops_green_tech::{
            EnvironmentalProvider, SatelliteAssetDescriptor, SatelliteScene, SatelliteSceneEvidence,
        };

        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let scene = SatelliteScene::new(
            "sentinel-scene-1",
            EnvironmentalProvider::CopernicusSentinel2,
            "sentinel-2-l2a",
            1_800_000_000,
            Some(4.5),
            [-1.0, 35.0, 2.0, 37.0],
            "https://catalogue.example/items/sentinel-scene-1",
        )
        .unwrap();
        let evidence = SatelliteSceneEvidence::new(
            scene,
            vec![SatelliteAssetDescriptor::new(
                "visual",
                Some("image/tiff".to_owned()),
                vec!["visual".to_owned()],
            )
            .unwrap()],
        )
        .unwrap();

        let mut transaction = store.begin_local(&scope("user-a", "org-a")).unwrap();
        transaction.put_satellite_scene_evidence(&evidence).unwrap();
        transaction.commit().unwrap();

        let reopened = SqliteLocalStore::open(&path).unwrap();
        let read = reopened.begin_local(&scope("user-a", "org-a")).unwrap();
        let loaded = read
            .load_satellite_scene_evidence("sentinel-scene-1")
            .unwrap()
            .unwrap();
        assert_eq!(loaded, evidence);
        let raw = read
            .get_record("satellite_scene_evidence", "sentinel-scene-1")
            .unwrap()
            .unwrap();
        assert!(!raw.contains("href"));
        assert!(!raw.contains("signature"));
        read.commit().unwrap();

        drop(reopened);
        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn modis_scene_evidence_survives_sqlite_reopening() {
        use cultureops_green_tech::{
            EnvironmentalProvider, SatelliteScene, SatelliteSceneEvidence,
        };

        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let evidence = SatelliteSceneEvidence::new(
            SatelliteScene::new(
                "modis-scene-1",
                EnvironmentalProvider::NasaModis,
                "MCD43A4_061",
                1_800_000_000,
                Some(12.0),
                [-1.0, 35.0, 2.0, 37.0],
                "https://cmr.earthdata.nasa.gov/stac/LPCLOUD/collections/MCD43A4_061/items/modis-scene-1",
            )
            .unwrap(),
            Vec::new(),
        )
        .unwrap();

        let mut writer = store.begin_local(&scope("user-a", "org-a")).unwrap();
        writer.put_satellite_scene_evidence(&evidence).unwrap();
        writer.commit().unwrap();

        let reopened = SqliteLocalStore::open(&path).unwrap();
        let reader = reopened.begin_local(&scope("user-a", "org-a")).unwrap();
        assert_eq!(
            reader
                .load_satellite_scene_evidence("modis-scene-1")
                .unwrap(),
            Some(evidence)
        );
        reader.commit().unwrap();

        drop(reopened);
        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn satellite_scene_evidence_is_isolated_by_user_and_organization() {
        use cultureops_green_tech::{
            EnvironmentalProvider, SatelliteAssetDescriptor, SatelliteScene, SatelliteSceneEvidence,
        };

        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let evidence = SatelliteSceneEvidence::new(
            SatelliteScene::new(
                "shared-scene-id",
                EnvironmentalProvider::EarthSearchAws,
                "sentinel-2-l2a",
                1_800_000_000,
                None,
                [-1.0, 35.0, 2.0, 37.0],
                "https://earth-search.example/items/shared-scene-id",
            )
            .unwrap(),
            vec![SatelliteAssetDescriptor::new("thumbnail", None, vec![]).unwrap()],
        )
        .unwrap();

        let mut writer = store.begin_local(&scope("user-a", "org-a")).unwrap();
        writer.put_satellite_scene_evidence(&evidence).unwrap();
        writer.commit().unwrap();

        let reader = store.begin_local(&scope("user-b", "org-a")).unwrap();
        assert_eq!(
            reader
                .load_satellite_scene_evidence("shared-scene-id")
                .unwrap(),
            None
        );
        reader.commit().unwrap();

        let reader = store.begin_local(&scope("user-a", "org-b")).unwrap();
        assert_eq!(
            reader
                .load_satellite_scene_evidence("shared-scene-id")
                .unwrap(),
            None
        );
        reader.commit().unwrap();

        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn satellite_scene_evidence_insert_does_not_overwrite_existing_provenance() {
        use cultureops_green_tech::{
            EnvironmentalProvider, SatelliteScene, SatelliteSceneEvidence,
        };

        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let make_evidence = |cloud_cover_pct| {
            SatelliteSceneEvidence::new(
                SatelliteScene::new(
                    "immutable-scene",
                    EnvironmentalProvider::CopernicusSentinel2,
                    "sentinel-2-l2a",
                    1_800_000_000,
                    cloud_cover_pct,
                    [-1.0, 35.0, 2.0, 37.0],
                    "https://catalogue.example/items/immutable-scene",
                )
                .unwrap(),
                vec![],
            )
            .unwrap()
        };

        let original = make_evidence(Some(5.0));
        let replacement = make_evidence(Some(75.0));
        let mut transaction = store.begin_local(&scope("user-a", "org-a")).unwrap();
        transaction.put_satellite_scene_evidence(&original).unwrap();
        assert!(transaction
            .put_satellite_scene_evidence(&replacement)
            .is_err());
        assert_eq!(
            transaction
                .load_satellite_scene_evidence("immutable-scene")
                .unwrap(),
            Some(original)
        );
        transaction.commit().unwrap();

        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn uncommitted_satellite_scene_evidence_is_rolled_back() {
        use cultureops_green_tech::{
            EnvironmentalProvider, SatelliteScene, SatelliteSceneEvidence,
        };

        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let evidence = SatelliteSceneEvidence::new(
            SatelliteScene::new(
                "rolled-back-scene",
                EnvironmentalProvider::CopernicusSentinel2,
                "sentinel-2-l2a",
                1_800_000_000,
                None,
                [-1.0, 35.0, 2.0, 37.0],
                "https://catalogue.example/items/rolled-back-scene",
            )
            .unwrap(),
            vec![],
        )
        .unwrap();

        {
            let mut transaction = store.begin_local(&scope("user-a", "org-a")).unwrap();
            transaction.put_satellite_scene_evidence(&evidence).unwrap();
        }

        let reader = store.begin_local(&scope("user-a", "org-a")).unwrap();
        assert_eq!(
            reader
                .load_satellite_scene_evidence("rolled-back-scene")
                .unwrap(),
            None
        );
        reader.commit().unwrap();

        drop(store);
        let _ = std::fs::remove_file(path);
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
    fn opening_a_new_database_applies_current_schema_version_twelve() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        drop(store);

        let connection = rusqlite::Connection::open(&path).unwrap();
        let version: i64 = connection
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        assert_eq!(version, 12);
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
                supported: 12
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
            store
                .append(
                    &mut transaction,
                    &context,
                    history_measurement("measurement-later", target.clone(), 200, 25.0),
                    0,
                )
                .unwrap(),
            1
        );
        assert_eq!(
            store
                .append(
                    &mut transaction,
                    &context,
                    history_measurement("measurement-earlier", target.clone(), 100, 23.5),
                    1,
                )
                .unwrap(),
            2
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
        assert_eq!(
            snapshot.measurements()[0].instrument_id(),
            Some("sensor-01")
        );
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
            store.load_for_target(
                &mut transaction,
                &other,
                &history_target("culture-history-3")
            ),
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

    #[test]
    fn stale_first_append_does_not_create_an_empty_history() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let context = context("history-user", "history-org");
        let target = history_target("culture-history-stale-first");
        let scope = LocalStorageScope::from_context(&context);
        let mut transaction = store.begin_local(&scope).unwrap();

        assert!(matches!(
            store.append(
                &mut transaction,
                &context,
                history_measurement("measurement-stale-first", target.clone(), 100, 24.0),
                9,
            ),
            Err(SqliteStorageError::RevisionConflict {
                expected: 9,
                actual: 0
            })
        ));
        transaction.commit().unwrap();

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
    fn opening_a_version_one_database_migrates_measurement_tables_through_current_schema() {
        let path = database_path();
        let connection = rusqlite::Connection::open(&path).unwrap();
        connection
            .execute_batch(
                "
                CREATE TABLE local_storage_metadata (
                    key TEXT PRIMARY KEY NOT NULL,
                    value TEXT NOT NULL
                ) WITHOUT ROWID;
                CREATE TABLE local_records (
                    user_id TEXT NOT NULL,
                    organization_id TEXT NOT NULL,
                    record_type TEXT NOT NULL,
                    record_id TEXT NOT NULL,
                    payload TEXT NOT NULL,
                    PRIMARY KEY (user_id, organization_id, record_type, record_id)
                ) WITHOUT ROWID;
                INSERT INTO local_storage_metadata (key, value)
                VALUES ('schema_version', '1');
                PRAGMA user_version = 1;
                ",
            )
            .unwrap();
        drop(connection);

        let store = SqliteLocalStore::open(&path).unwrap();
        let connection = rusqlite::Connection::open(&path).unwrap();
        let version: i64 = connection
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        let history_table_count: i64 = connection
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master
                 WHERE type = 'table' AND name = 'measurement_histories'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        let sync_outbox_table_count: i64 = connection
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master
                 WHERE type = 'table' AND name = 'sync_outbox'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        let conflict_resolution_table_count: i64 = connection
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master
                 WHERE type = 'table' AND name = 'sync_conflict_resolutions'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(version, 12);
        assert_eq!(history_table_count, 1);
        assert_eq!(sync_outbox_table_count, 1);
        assert_eq!(conflict_resolution_table_count, 1);

        drop(connection);
        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn measurement_histories_are_isolated_by_organization() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let first_context = context("history-user", "history-org-one");
        let second_context = context("history-user", "history-org-two");
        let target = history_target("culture-history-org-isolation");

        let first_scope = LocalStorageScope::from_context(&first_context);
        let mut first_write = store.begin_local(&first_scope).unwrap();
        store
            .append(
                &mut first_write,
                &first_context,
                history_measurement("measurement-org-one", target.clone(), 100, 22.0),
                0,
            )
            .unwrap();
        first_write.commit().unwrap();

        let second_scope = LocalStorageScope::from_context(&second_context);
        let mut second_read = store.begin_local(&second_scope).unwrap();
        assert!(store
            .load_for_target(&mut second_read, &second_context, &target)
            .unwrap()
            .is_none());
        second_read.commit().unwrap();

        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn measurement_ids_are_unique_across_targets_in_one_scope() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let context = context("history-user", "history-org");
        let first_target = history_target("culture-history-global-id");
        let second_target =
            ObservationTarget::Sample(SampleId::parse("sample-history-global-id").unwrap());
        let scope = LocalStorageScope::from_context(&context);
        let mut transaction = store.begin_local(&scope).unwrap();

        store
            .append(
                &mut transaction,
                &context,
                history_measurement("measurement-global-id", first_target.clone(), 100, 24.0),
                0,
            )
            .unwrap();
        assert!(matches!(
            store.append(
                &mut transaction,
                &context,
                history_measurement("measurement-global-id", second_target.clone(), 200, 25.0),
                0,
            ),
            Err(SqliteStorageError::DuplicateMeasurementId)
        ));
        transaction.commit().unwrap();

        let mut read = store.begin_local(&scope).unwrap();
        assert!(store
            .load_for_target(&mut read, &context, &second_target)
            .unwrap()
            .is_none());
        let first = store
            .load_for_target(&mut read, &context, &first_target)
            .unwrap()
            .unwrap();
        assert_eq!(first.revision(), 1);
        assert_eq!(first.measurements().len(), 1);
        read.commit().unwrap();

        drop(store);
        let _ = std::fs::remove_file(path);
    }
    #[test]
    fn sync_outbox_is_durable_idempotent_and_preserves_enqueue_order() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let partition = scope("sync-user", "sync-org");
        let mut transaction = store.begin_local(&partition).unwrap();

        assert_eq!(
            store
                .enqueue(
                    &mut transaction,
                    &partition,
                    sync_operation("op-1", partition.clone(), "payload-1"),
                )
                .unwrap(),
            SyncEnqueueOutcome::Queued
        );
        assert_eq!(
            store
                .enqueue(
                    &mut transaction,
                    &partition,
                    sync_operation("op-1", partition.clone(), "payload-1"),
                )
                .unwrap(),
            SyncEnqueueOutcome::AlreadyQueued
        );
        assert!(matches!(
            store.enqueue(
                &mut transaction,
                &partition,
                sync_operation("op-1", partition.clone(), "changed-payload")
            ),
            Err(SqliteStorageError::SyncOperationPayloadMismatch)
        ));
        store
            .enqueue(
                &mut transaction,
                &partition,
                sync_operation("op-2", partition.clone(), "payload-2"),
            )
            .unwrap();
        transaction.commit().unwrap();
        drop(store);

        let reopened = SqliteLocalStore::open(&path).unwrap();
        let mut read = reopened.begin_local(&partition).unwrap();
        let pending = reopened.pending(&mut read, &partition, 10).unwrap();
        assert_eq!(pending.len(), 2);
        assert_eq!(pending[0].id().as_str(), "op-1");
        assert_eq!(pending[1].id().as_str(), "op-2");
        assert_eq!(pending[0].payload(), "payload-1");
        read.commit().unwrap();
        drop(reopened);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn sync_outbox_round_trips_pinned_payload_metadata_and_rejects_identity_rewrites() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let partition = scope("versioned-user", "versioned-org");
        let original = versioned_sync_operation(
            "versioned-op",
            partition.clone(),
            r#"{ "temperature": 22.5 }"#,
            0x5a,
        );
        let mut transaction = store.begin_local(&partition).unwrap();
        assert_eq!(
            store
                .enqueue(&mut transaction, &partition, original.clone())
                .unwrap(),
            SyncEnqueueOutcome::Queued
        );
        assert_eq!(
            store
                .enqueue(&mut transaction, &partition, original.clone())
                .unwrap(),
            SyncEnqueueOutcome::AlreadyQueued
        );
        assert!(matches!(
            store.enqueue(
                &mut transaction,
                &partition,
                versioned_sync_operation(
                    "versioned-op",
                    partition.clone(),
                    r#"{ "temperature": 22.5 }"#,
                    0x6b,
                )
            ),
            Err(SqliteStorageError::SyncOperationPayloadMismatch)
        ));
        transaction.commit().unwrap();
        drop(store);

        let reopened = SqliteLocalStore::open(&path).unwrap();
        let mut read = reopened.begin_local(&partition).unwrap();
        let pending = reopened.pending(&mut read, &partition, 10).unwrap();
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].id().as_str(), "versioned-op");
        assert_eq!(pending[0].payload(), original.payload());
        let metadata = pending[0].payload_metadata().unwrap();
        assert_eq!(metadata.payload_kind(), "measurement");
        assert_eq!(metadata.schema_version(), 2);
        assert_eq!(metadata.digest_algorithm(), "sha256");
        assert_eq!(metadata.canonicalization(), "json-c14n-v1");
        assert_eq!(
            metadata.canonical_payload_bytes(),
            Some([original.payload().as_bytes(), &[0x5a]].concat().as_slice())
        );
        assert!(metadata.canonical_bytes_verified());

        let entries = reopened.pending_entries(&mut read, &partition, 10).unwrap();
        assert_eq!(entries[0].operation().payload_metadata(), Some(metadata));
        read.commit().unwrap();
        drop(reopened);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn sqlite_reopens_measurement_v1_canonical_bytes_without_reencoding_them() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let partition = scope("measurement-v1-user", "measurement-v1-org");
        let measurement = MeasurementRecord::new(
            MeasurementId::parse("measurement-v1-1").unwrap(),
            ObservationTarget::Culture(CultureId::parse("culture-v1-1").unwrap()),
            "temperature",
            24.5,
            "Cel",
            1_735_689_600,
            Some("probe".to_owned()),
            Some("sensor-1".to_owned()),
        )
        .unwrap();
        let canonical_bytes = cultureops_core::canonical_measurement_v1(&measurement).unwrap();
        let metadata = SyncPayloadMetadata::from_canonical_bytes(
            cultureops_core::MEASUREMENT_PAYLOAD_KIND_V1,
            cultureops_core::MEASUREMENT_PAYLOAD_SCHEMA_VERSION_V1 as u16,
            "sha256",
            cultureops_core::MEASUREMENT_CANONICALIZATION_V1,
            &canonical_bytes,
        )
        .unwrap();
        let operation = SyncOperation::new_versioned(
            SyncOperationId::parse("measurement-v1-operation").unwrap(),
            partition.clone(),
            "measurement-v1-1".to_owned(),
            metadata,
        );

        let mut write = store.begin_local(&partition).unwrap();
        assert_eq!(
            store.enqueue(&mut write, &partition, operation).unwrap(),
            SyncEnqueueOutcome::Queued
        );
        write.commit().unwrap();
        drop(store);

        let reopened = SqliteLocalStore::open(&path).unwrap();
        let mut read = reopened.begin_local(&partition).unwrap();
        let pending = reopened.pending(&mut read, &partition, 10).unwrap();
        assert_eq!(pending.len(), 1);
        let restored = pending[0].payload_metadata().unwrap();
        assert_eq!(restored.payload_kind(), "measurement");
        assert_eq!(restored.schema_version(), 1);
        assert_eq!(restored.canonicalization(), "bal-measurement-bin-v1");
        assert_eq!(
            restored.canonical_payload_bytes(),
            Some(canonical_bytes.as_slice())
        );
        assert_eq!(
            restored.digest(),
            &SyncPayloadDigest::sha256(&canonical_bytes)
        );
        assert!(restored.canonical_bytes_verified());
        read.commit().unwrap();

        drop(reopened);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn sqlite_rejects_canonical_bytes_that_no_longer_match_the_pinned_digest() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let partition = scope("tamper-user", "tamper-org");
        let operation = versioned_sync_operation(
            "tampered-canonical-op",
            partition.clone(),
            r#"{"temperature":22.5}"#,
            0x41,
        );
        let mut write = store.begin_local(&partition).unwrap();
        store.enqueue(&mut write, &partition, operation).unwrap();
        write.commit().unwrap();
        drop(store);

        let connection = rusqlite::Connection::open(&path).unwrap();
        connection
            .execute(
                "UPDATE sync_outbox SET canonical_payload = ?1 WHERE operation_id = ?2",
                params![
                    b"tampered-canonical-bytes".as_slice(),
                    "tampered-canonical-op"
                ],
            )
            .unwrap();
        drop(connection);

        let reopened = SqliteLocalStore::open(&path).unwrap();
        let mut read = reopened.begin_local(&partition).unwrap();
        assert!(matches!(
            reopened.pending(&mut read, &partition, 10),
            Err(SqliteStorageError::InvalidStoredSyncOperation)
        ));
        drop(read);
        drop(reopened);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn sqlite_rejects_mismatched_schema_version_markers() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        drop(store);

        let connection = rusqlite::Connection::open(&path).unwrap();
        connection
            .execute(
                "UPDATE local_storage_metadata SET value = '6' WHERE key = 'schema_version'",
                [],
            )
            .unwrap();
        drop(connection);

        assert!(matches!(
            SqliteLocalStore::open(&path),
            Err(SqliteStorageError::SchemaVersionMetadataMismatch {
                user_version: 12,
                metadata_version: Some(6),
            })
        ));

        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn sqlite_v1_to_v11_migration_applies_every_intermediate_step_and_preserves_records() {
        let path = database_path();
        {
            let connection = rusqlite::Connection::open(&path).unwrap();
            connection
                .execute_batch(
                    "
                CREATE TABLE local_storage_metadata (
                    key TEXT PRIMARY KEY NOT NULL,
                    value TEXT NOT NULL
                ) WITHOUT ROWID;
                CREATE TABLE local_records (
                    user_id TEXT NOT NULL,
                    organization_id TEXT NOT NULL,
                    record_type TEXT NOT NULL,
                    record_id TEXT NOT NULL,
                    payload TEXT NOT NULL,
                    PRIMARY KEY (user_id, organization_id, record_type, record_id)
                ) WITHOUT ROWID;
                INSERT INTO local_storage_metadata (key, value)
                VALUES ('schema_version', '1');
                INSERT INTO local_records
                    (user_id, organization_id, record_type, record_id, payload)
                VALUES ('v1-user', 'v1-org', 'note', 'v1-record', 'preserve-this-payload');
                PRAGMA user_version = 1;
                ",
                )
                .unwrap();
        }

        let store = SqliteLocalStore::open(&path).unwrap();
        let partition = scope("v1-user", "v1-org");
        let read = store.begin_local(&partition).unwrap();
        let payload: String = read
            .connection
            .query_row(
                "SELECT payload FROM local_records
             WHERE user_id = ?1 AND organization_id = ?2
               AND record_type = 'note' AND record_id = 'v1-record'",
                params![read.user_id, read.organization_id],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(payload, "preserve-this-payload");

        let tables: i64 = read
            .connection
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master
             WHERE type = 'table' AND name IN (
                'measurement_histories', 'measurement_records', 'sync_outbox',
                'sync_conflict_resolutions'
             )",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(tables, 4);
        read.commit().unwrap();
        drop(store);

        let connection = rusqlite::Connection::open(&path).unwrap();
        let user_version: i64 = connection
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        let metadata_version: String = connection
            .query_row(
                "SELECT value FROM local_storage_metadata WHERE key = 'schema_version'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(user_version, 12);
        assert_eq!(metadata_version, "12");
        drop(connection);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn sqlite_v6_to_v11_migration_updates_both_schema_version_markers_and_preserves_rows() {
        let path = database_path();
        {
            let connection = rusqlite::Connection::open(&path).unwrap();
            connection.execute_batch(
                "
                CREATE TABLE local_storage_metadata (
                    key TEXT PRIMARY KEY NOT NULL,
                    value TEXT NOT NULL
                ) WITHOUT ROWID;
                CREATE TABLE sync_outbox (
                    sequence INTEGER PRIMARY KEY AUTOINCREMENT,
                    user_id TEXT NOT NULL,
                    organization_id TEXT NOT NULL,
                    operation_id TEXT NOT NULL,
                    payload TEXT NOT NULL,
                    state TEXT NOT NULL,
                    conflict_kind TEXT,
                    attempt_count INTEGER NOT NULL DEFAULT 0,
                    last_attempt_at INTEGER,
                    payload_kind TEXT,
                    payload_schema_version INTEGER,
                    digest_algorithm TEXT,
                    canonicalization TEXT,
                    payload_digest TEXT,
                    UNIQUE (user_id, organization_id, operation_id)
                );
                INSERT INTO local_storage_metadata (key, value)
                VALUES ('schema_version', '6');
                INSERT INTO sync_outbox
                    (user_id, organization_id, operation_id, payload, state, conflict_kind,
                     payload_kind, payload_schema_version, digest_algorithm, canonicalization, payload_digest)
                VALUES ('v6-user', 'v6-org', 'v6-op', 'legacy-v6-payload', 'pending', NULL,
                        'measurement', 2, 'sha256', 'json-c14n-v1',
                        'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa');
                PRAGMA user_version = 6;
                ",
            ).unwrap();
        }

        let store = SqliteLocalStore::open(&path).unwrap();
        let partition = scope("v6-user", "v6-org");
        let mut read = store.begin_local(&partition).unwrap();
        let pending = store.pending(&mut read, &partition, 10).unwrap();
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].payload(), "legacy-v6-payload");
        let metadata = pending[0].payload_metadata().unwrap();
        assert!(!metadata.canonical_bytes_verified());
        assert_eq!(metadata.canonical_payload_bytes(), None);
        read.commit().unwrap();
        drop(store);

        let connection = rusqlite::Connection::open(&path).unwrap();
        let user_version: i64 = connection
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        let metadata_version: String = connection
            .query_row(
                "SELECT value FROM local_storage_metadata WHERE key = 'schema_version'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        let preserved: StoredSyncOutboxRow = connection
            .query_row(
                "SELECT payload, payload_kind, payload_schema_version, digest_algorithm,
                        canonicalization, payload_digest, canonical_payload
                 FROM sync_outbox WHERE operation_id = 'v6-op'",
                [],
                |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get(3)?,
                        row.get(4)?,
                        row.get(5)?,
                        row.get(6)?,
                    ))
                },
            )
            .unwrap();

        assert_eq!(user_version, 12);
        assert_eq!(metadata_version, "12");
        assert_eq!(
            preserved,
            (
                "legacy-v6-payload".to_owned(),
                Some("measurement".to_owned()),
                Some(2),
                Some("sha256".to_owned()),
                Some("json-c14n-v1".to_owned()),
                Some("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".to_owned()),
                None,
            )
        );

        drop(connection);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn sqlite_v5_migration_preserves_legacy_outbox_rows_as_unversioned() {
        let path = database_path();
        {
            let connection = rusqlite::Connection::open(&path).unwrap();
            connection.execute_batch(
                "
                CREATE TABLE local_storage_metadata (
                    key TEXT PRIMARY KEY NOT NULL,
                    value TEXT NOT NULL
                ) WITHOUT ROWID;
                CREATE TABLE sync_outbox (
                    sequence INTEGER PRIMARY KEY AUTOINCREMENT,
                    user_id TEXT NOT NULL,
                    organization_id TEXT NOT NULL,
                    operation_id TEXT NOT NULL,
                    payload TEXT NOT NULL,
                    state TEXT NOT NULL,
                    conflict_kind TEXT,
                    attempt_count INTEGER NOT NULL DEFAULT 0,
                    last_attempt_at INTEGER,
                    UNIQUE (user_id, organization_id, operation_id)
                );
                INSERT INTO local_storage_metadata (key, value) VALUES ('schema_version', '5');
                INSERT INTO sync_outbox
                    (user_id, organization_id, operation_id, payload, state, conflict_kind)
                VALUES ('legacy-user', 'legacy-org', 'legacy-op', 'original-payload', 'pending', NULL);
                PRAGMA user_version = 5;
                ",
            ).unwrap();
        }

        let store = SqliteLocalStore::open(&path).unwrap();
        let partition = scope("legacy-user", "legacy-org");
        let mut transaction = store.begin_local(&partition).unwrap();
        let pending = store.pending(&mut transaction, &partition, 10).unwrap();
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].id().as_str(), "legacy-op");
        assert_eq!(pending[0].payload(), "original-payload");
        assert_eq!(pending[0].payload_metadata(), None);
        transaction.commit().unwrap();
        drop(store);

        let reopened = SqliteLocalStore::open(&path).unwrap();
        let verify = reopened.begin_local(&partition).unwrap();
        let rows: LegacySyncPayloadMetadataRow =
            verify.connection.query_row(
                "SELECT payload_kind, payload_schema_version, digest_algorithm, canonicalization, payload_digest
                 FROM sync_outbox WHERE operation_id = 'legacy-op'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?)),
            ).unwrap();
        assert_eq!(rows, (None, None, None, None, None));
        verify.commit().unwrap();
        drop(reopened);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn sync_outbox_acknowledgements_and_conflicts_are_terminal() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let partition = scope("sync-user", "sync-org");
        let mut transaction = store.begin_local(&partition).unwrap();
        for id in ["ack", "conflict", "pending"] {
            store
                .enqueue(
                    &mut transaction,
                    &partition,
                    sync_operation(id, partition.clone(), id),
                )
                .unwrap();
        }
        store
            .acknowledge(
                &mut transaction,
                &partition,
                SyncAcknowledgement::new(SyncOperationId::parse("ack").unwrap()),
            )
            .unwrap();
        store
            .mark_conflict(
                &mut transaction,
                &partition,
                SyncConflict::new(
                    SyncOperationId::parse("conflict").unwrap(),
                    SyncConflictKind::PermissionRevoked,
                ),
            )
            .unwrap();
        store
            .acknowledge(
                &mut transaction,
                &partition,
                SyncAcknowledgement::new(SyncOperationId::parse("ack").unwrap()),
            )
            .unwrap();
        let pending = store.pending(&mut transaction, &partition, 10).unwrap();
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].id().as_str(), "pending");
        transaction.commit().unwrap();
        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn sync_inbox_is_payload_free_ordered_and_tenant_scoped() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let partition = scope("inbox-user", "inbox-org");
        let foreign = scope("inbox-user", "foreign-org");
        let mut transaction = store.begin_local(&partition).unwrap();
        for id in ["inbox-first", "inbox-second", "inbox-third"] {
            store
                .enqueue(
                    &mut transaction,
                    &partition,
                    sync_operation(id, partition.clone(), "private-payload-must-not-leak"),
                )
                .unwrap();
        }
        store
            .acknowledge(
                &mut transaction,
                &partition,
                SyncAcknowledgement::new(SyncOperationId::parse("inbox-second").unwrap()),
            )
            .unwrap();
        store
            .mark_conflict(
                &mut transaction,
                &partition,
                SyncConflict::new(
                    SyncOperationId::parse("inbox-third").unwrap(),
                    SyncConflictKind::ConcurrentModification,
                ),
            )
            .unwrap();

        let entries = store
            .sync_inbox_entries(&mut transaction, &partition, 10)
            .unwrap();
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[0].operation_id, "inbox-first");
        assert_eq!(entries[0].phase, SyncOperationPhaseKind::Pending);
        assert_eq!(entries[1].phase, SyncOperationPhaseKind::Acknowledged);
        assert_eq!(
            entries[2].phase,
            SyncOperationPhaseKind::Conflicted {
                kind: SyncConflictKind::ConcurrentModification
            }
        );
        assert!(entries.iter().all(|entry| entry.attempt_count == 0));
        assert!(
            store
                .sync_inbox_entries(&mut transaction, &partition, 1)
                .unwrap()
                .len()
                == 1
        );
        assert!(matches!(
            store.sync_inbox_entries(&mut transaction, &foreign, 10),
            Err(SqliteStorageError::ContextScopeMismatch)
        ));
        transaction.commit().unwrap();
        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn sync_operation_phase_reports_durable_states_and_enforces_scope() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let partition = scope("phase-user", "phase-org");
        let foreign = scope("phase-other-user", "phase-org");
        let mut transaction = store.begin_local(&partition).unwrap();

        for id in ["phase-pending", "phase-acknowledged", "phase-conflicted"] {
            store
                .enqueue(
                    &mut transaction,
                    &partition,
                    sync_operation(id, partition.clone(), id),
                )
                .unwrap();
        }
        store
            .acknowledge(
                &mut transaction,
                &partition,
                SyncAcknowledgement::new(SyncOperationId::parse("phase-acknowledged").unwrap()),
            )
            .unwrap();
        store
            .mark_conflict(
                &mut transaction,
                &partition,
                SyncConflict::new(
                    SyncOperationId::parse("phase-conflicted").unwrap(),
                    SyncConflictKind::PermissionRevoked,
                ),
            )
            .unwrap();

        assert_eq!(
            store
                .sync_operation_phase(
                    &mut transaction,
                    &partition,
                    &SyncOperationId::parse("phase-pending").unwrap(),
                )
                .unwrap(),
            Some(SyncOperationPhaseKind::Pending),
        );
        assert_eq!(
            store
                .sync_operation_phase(
                    &mut transaction,
                    &partition,
                    &SyncOperationId::parse("phase-acknowledged").unwrap(),
                )
                .unwrap(),
            Some(SyncOperationPhaseKind::Acknowledged),
        );
        assert_eq!(
            store
                .sync_operation_phase(
                    &mut transaction,
                    &partition,
                    &SyncOperationId::parse("phase-conflicted").unwrap(),
                )
                .unwrap(),
            Some(SyncOperationPhaseKind::Conflicted {
                kind: SyncConflictKind::PermissionRevoked,
            }),
        );
        assert_eq!(
            store
                .sync_operation_phase(
                    &mut transaction,
                    &partition,
                    &SyncOperationId::parse("phase-missing").unwrap(),
                )
                .unwrap(),
            None,
        );
        assert!(matches!(
            store.sync_operation_phase(
                &mut transaction,
                &foreign,
                &SyncOperationId::parse("phase-pending").unwrap(),
            ),
            Err(SqliteStorageError::ContextScopeMismatch)
        ));

        transaction.commit().unwrap();
        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn rejected_sync_operation_phase_survives_reopening_and_is_scope_bound() {
        let path = database_path();
        let partition = scope("rejection-phase-user", "rejection-phase-org");
        let foreign = scope("rejection-phase-user", "other-org");
        {
            let store = SqliteLocalStore::open(&path).unwrap();
            let operation_id = SyncOperationId::parse("rejection-phase-op").unwrap();
            let mut enqueue = store.begin_local(&partition).unwrap();
            store
                .enqueue(
                    &mut enqueue,
                    &partition,
                    sync_operation("rejection-phase-op", partition.clone(), "payload"),
                )
                .unwrap();
            enqueue.commit().unwrap();

            let mut claim = store.begin_local(&partition).unwrap();
            assert!(store
                .claim_delivery(
                    &mut claim,
                    &partition,
                    &operation_id,
                    "rejection-phase-worker",
                    100,
                    60,
                )
                .unwrap());
            store
                .mark_rejected_claimed(
                    &mut claim,
                    &partition,
                    &operation_id,
                    "rejection-phase-worker",
                    SyncServerRejectionCode::PayloadDigestMismatch,
                    110,
                )
                .unwrap();
            claim.commit().unwrap();
        }

        let reopened = SqliteLocalStore::open(&path).unwrap();
        let mut read = reopened.begin_local(&partition).unwrap();
        assert_eq!(
            reopened
                .sync_operation_phase(
                    &mut read,
                    &partition,
                    &SyncOperationId::parse("rejection-phase-op").unwrap(),
                )
                .unwrap(),
            Some(SyncOperationPhaseKind::Rejected {
                code: SyncServerRejectionCode::PayloadDigestMismatch,
            }),
        );
        assert!(matches!(
            reopened.sync_operation_phase(
                &mut read,
                &foreign,
                &SyncOperationId::parse("rejection-phase-op").unwrap(),
            ),
            Err(SqliteStorageError::ContextScopeMismatch)
        ));
        assert!(reopened
            .pending_entries(&mut read, &partition, 10)
            .unwrap()
            .is_empty());
        read.commit().unwrap();

        drop(reopened);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn repeated_acknowledgement_is_idempotent_after_reopening_the_store() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let partition = scope("sync-ack-user", "sync-ack-org");
        let operation_id = SyncOperationId::parse("ack-replay-op").unwrap();
        let mut write = store.begin_local(&partition).unwrap();
        store
            .enqueue(
                &mut write,
                &partition,
                sync_operation("ack-replay-op", partition.clone(), "payload"),
            )
            .unwrap();
        write.commit().unwrap();
        drop(store);

        let reopened = SqliteLocalStore::open(&path).unwrap();
        let mut first_ack = reopened.begin_local(&partition).unwrap();
        reopened
            .acknowledge(
                &mut first_ack,
                &partition,
                SyncAcknowledgement::new(operation_id.clone()),
            )
            .unwrap();
        first_ack.commit().unwrap();

        let mut replay = reopened.begin_local(&partition).unwrap();
        reopened
            .acknowledge(
                &mut replay,
                &partition,
                SyncAcknowledgement::new(operation_id),
            )
            .unwrap();
        assert!(reopened
            .pending(&mut replay, &partition, 10)
            .unwrap()
            .is_empty());
        replay.commit().unwrap();

        drop(reopened);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn sync_outbox_isolated_by_user_and_organization() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let first = scope("user-a", "org-a");
        let mut writer = store.begin_local(&first).unwrap();
        store
            .enqueue(
                &mut writer,
                &first,
                sync_operation("same-id", first.clone(), "payload"),
            )
            .unwrap();
        writer.commit().unwrap();

        for other in [scope("user-b", "org-a"), scope("user-a", "org-b")] {
            let mut reader = store.begin_local(&other).unwrap();
            assert!(store.pending(&mut reader, &other, 10).unwrap().is_empty());
            reader.commit().unwrap();
        }
        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn sync_outbox_rejects_transaction_scope_mismatch_and_rolls_back() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let partition = scope("user-a", "org-a");
        let foreign = scope("user-b", "org-a");
        let mut transaction = store.begin_local(&partition).unwrap();
        assert!(matches!(
            store.enqueue(
                &mut transaction,
                &foreign,
                sync_operation("foreign-op", foreign.clone(), "payload")
            ),
            Err(SqliteStorageError::ContextScopeMismatch)
        ));
        store
            .enqueue(
                &mut transaction,
                &partition,
                sync_operation("rollback-op", partition.clone(), "payload"),
            )
            .unwrap();
        drop(transaction);

        let mut read = store.begin_local(&partition).unwrap();
        assert!(store.pending(&mut read, &partition, 10).unwrap().is_empty());
        read.commit().unwrap();
        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn sync_attempts_are_durable_monotonic_and_only_recorded_while_pending() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let partition = scope("sync-user", "sync-org");
        let operation_id = SyncOperationId::parse("attempted-op").unwrap();
        let mut transaction = store.begin_local(&partition).unwrap();
        store
            .enqueue(
                &mut transaction,
                &partition,
                sync_operation("attempted-op", partition.clone(), "payload"),
            )
            .unwrap();

        assert_eq!(
            store
                .record_attempt(&mut transaction, &partition, &operation_id, 100)
                .unwrap(),
            1
        );
        assert_eq!(
            store
                .record_attempt(&mut transaction, &partition, &operation_id, 110)
                .unwrap(),
            2
        );
        transaction.commit().unwrap();
        drop(store);

        let reopened = SqliteLocalStore::open(&path).unwrap();
        let mut retry = reopened.begin_local(&partition).unwrap();
        assert_eq!(
            reopened
                .record_attempt(&mut retry, &partition, &operation_id, 120)
                .unwrap(),
            3
        );
        assert!(matches!(
            reopened.record_attempt(&mut retry, &partition, &operation_id, 119),
            Err(SqliteStorageError::SyncAttemptTimestampRegression)
        ));
        reopened
            .acknowledge(
                &mut retry,
                &partition,
                SyncAcknowledgement::new(operation_id.clone()),
            )
            .unwrap();
        assert!(matches!(
            reopened.record_attempt(&mut retry, &partition, &operation_id, 130),
            Err(SqliteStorageError::SyncOperationNotFound)
        ));
        retry.commit().unwrap();

        drop(reopened);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn pending_entries_restore_retry_metadata_after_reopening_the_store() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let partition = scope("sync-recovery-user", "sync-recovery-org");
        let operation_id = SyncOperationId::parse("recoverable-op").unwrap();
        let mut write = store.begin_local(&partition).unwrap();
        store
            .enqueue(
                &mut write,
                &partition,
                versioned_sync_operation("recoverable-op", partition.clone(), "payload", 0x2a),
            )
            .unwrap();
        store
            .record_attempt(&mut write, &partition, &operation_id, 1_000)
            .unwrap();
        store
            .record_attempt(&mut write, &partition, &operation_id, 1_030)
            .unwrap();
        write.commit().unwrap();
        drop(store);

        let reopened = SqliteLocalStore::open(&path).unwrap();
        let mut read = reopened.begin_local(&partition).unwrap();
        let entries = reopened.pending_entries(&mut read, &partition, 10).unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].operation().id().as_str(), "recoverable-op");
        assert_eq!(entries[0].operation().payload(), "payload");
        let metadata = entries[0].operation().payload_metadata().unwrap();
        assert_eq!(metadata.payload_kind(), "measurement");
        assert_eq!(metadata.schema_version(), 2);
        assert_eq!(
            metadata.canonical_payload_bytes(),
            Some(&b"payload\x2a"[..])
        );
        assert_eq!(
            metadata.digest(),
            &SyncPayloadDigest::sha256(b"payload\x2a")
        );
        assert_eq!(entries[0].attempt_count(), 2);
        assert_eq!(entries[0].last_attempt_at(), Some(1_030));
        let policy = SyncRetryPolicy::new(5, 60).unwrap();
        assert_eq!(entries[0].next_retry_at(&policy), Ok(Some(1_040)));
        read.commit().unwrap();

        drop(reopened);
        let _ = std::fs::remove_file(path);
    }
    #[test]
    fn sync_attempt_rejects_negative_unix_timestamp_as_invalid_input() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let partition = scope("sync-user", "sync-org");
        let operation_id = SyncOperationId::parse("negative-time-op").unwrap();
        let mut transaction = store.begin_local(&partition).unwrap();
        store
            .enqueue(
                &mut transaction,
                &partition,
                sync_operation("negative-time-op", partition.clone(), "payload"),
            )
            .unwrap();

        assert!(matches!(
            store.record_attempt(&mut transaction, &partition, &operation_id, -1),
            Err(SqliteStorageError::InvalidSyncAttemptTimestamp)
        ));
        transaction.commit().unwrap();
        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn sync_outbox_pending_limit_is_respected() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let partition = scope("sync-user", "sync-org");
        let mut transaction = store.begin_local(&partition).unwrap();
        for id in ["first", "second", "third"] {
            store
                .enqueue(
                    &mut transaction,
                    &partition,
                    sync_operation(id, partition.clone(), id),
                )
                .unwrap();
        }
        let pending = store.pending(&mut transaction, &partition, 2).unwrap();
        assert_eq!(pending.len(), 2);
        assert_eq!(pending[0].id().as_str(), "first");
        assert_eq!(pending[1].id().as_str(), "second");
        transaction.commit().unwrap();
        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn resolving_conflict_with_replacement_persists_a_new_pending_operation() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let partition = scope("resolve-user", "resolve-org");
        let original = sync_operation("conflicted-original", partition.clone(), "old");
        let replacement =
            versioned_sync_operation("replacement-new-id", partition.clone(), "merged", 0x33);
        let mut write = store.begin_local(&partition).unwrap();
        store
            .enqueue(&mut write, &partition, original.clone())
            .unwrap();
        store
            .mark_conflict(
                &mut write,
                &partition,
                SyncConflict::new(
                    original.id().clone(),
                    SyncConflictKind::ConcurrentModification,
                ),
            )
            .unwrap();
        let resolution =
            SyncConflictResolution::retry_with_replacement(&original, replacement).unwrap();

        assert_eq!(
            store
                .resolve_conflict(&mut write, &partition, resolution, 123)
                .unwrap(),
            SyncConflictResolutionOutcome::Resolved
        );
        write.commit().unwrap();
        drop(store);

        let reopened = SqliteLocalStore::open(&path).unwrap();
        let mut read = reopened.begin_local(&partition).unwrap();
        let pending = reopened.pending(&mut read, &partition, 10).unwrap();
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].id().as_str(), "replacement-new-id");
        assert_eq!(pending[0].payload(), "merged");
        let expected_digest =
            versioned_sync_operation("replacement-new-id", partition.clone(), "merged", 0x33)
                .payload_metadata()
                .unwrap()
                .digest()
                .to_owned();
        assert_eq!(
            pending[0].payload_metadata().unwrap().digest(),
            &expected_digest
        );
        assert_eq!(
            pending[0]
                .payload_metadata()
                .unwrap()
                .canonical_payload_bytes(),
            Some(&[b'm', b'e', b'r', b'g', b'e', b'd', 0x33][..])
        );
        let resolution_count: i64 = read
            .connection
            .query_row(
                "SELECT COUNT(*) FROM sync_conflict_resolutions
             WHERE user_id = ?1 AND organization_id = ?2
               AND conflicted_operation_id = 'conflicted-original'
               AND resolution_kind = 'retry_with_replacement'
               AND replacement_operation_id = 'replacement-new-id'
               AND resolved_at = 123",
                params![read.user_id, read.organization_id],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(resolution_count, 1);
        read.commit().unwrap();

        drop(reopened);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn discarding_conflict_is_persisted_without_requeueing_the_original() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let partition = scope("discard-user", "discard-org");
        let original = sync_operation("discard-original", partition.clone(), "local-change");
        let mut write = store.begin_local(&partition).unwrap();
        store
            .enqueue(&mut write, &partition, original.clone())
            .unwrap();
        store
            .mark_conflict(
                &mut write,
                &partition,
                SyncConflict::new(original.id().clone(), SyncConflictKind::DeletedRemotely),
            )
            .unwrap();

        let resolution = SyncConflictResolution::<String>::discard_local(&original);
        assert_eq!(
            store
                .resolve_conflict(&mut write, &partition, resolution, 456)
                .unwrap(),
            SyncConflictResolutionOutcome::Resolved
        );
        write.commit().unwrap();

        let mut read = store.begin_local(&partition).unwrap();
        assert!(store.pending(&mut read, &partition, 10).unwrap().is_empty());
        let decision: (String, Option<String>, i64) = read
            .connection
            .query_row(
                "SELECT resolution_kind, replacement_operation_id, resolved_at
             FROM sync_conflict_resolutions
             WHERE user_id = ?1 AND organization_id = ?2
               AND conflicted_operation_id = 'discard-original'",
                params![read.user_id, read.organization_id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .unwrap();
        assert_eq!(decision, ("discard_local".to_owned(), None, 456));
        read.commit().unwrap();

        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn replaying_the_same_conflict_resolution_is_idempotent() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let partition = scope("replay-user", "replay-org");
        let original = sync_operation("replay-original", partition.clone(), "old");
        let replacement =
            versioned_sync_operation("replay-replacement", partition.clone(), "new", 0x44);
        let mut transaction = store.begin_local(&partition).unwrap();
        store
            .enqueue(&mut transaction, &partition, original.clone())
            .unwrap();
        store
            .mark_conflict(
                &mut transaction,
                &partition,
                SyncConflict::new(
                    original.id().clone(),
                    SyncConflictKind::ConcurrentModification,
                ),
            )
            .unwrap();
        let first =
            SyncConflictResolution::retry_with_replacement(&original, replacement.clone()).unwrap();
        assert_eq!(
            store
                .resolve_conflict(&mut transaction, &partition, first, 321)
                .unwrap(),
            SyncConflictResolutionOutcome::Resolved
        );
        let replay =
            SyncConflictResolution::retry_with_replacement(&original, replacement).unwrap();
        assert_eq!(
            store
                .resolve_conflict(&mut transaction, &partition, replay, 321)
                .unwrap(),
            SyncConflictResolutionOutcome::AlreadyResolved
        );
        let changed_metadata =
            versioned_sync_operation("replay-replacement", partition.clone(), "new", 0x55);
        let changed_replay =
            SyncConflictResolution::retry_with_replacement(&original, changed_metadata).unwrap();
        assert!(matches!(
            store.resolve_conflict(&mut transaction, &partition, changed_replay, 321),
            Err(SqliteStorageError::SyncConflictAlreadyResolved)
        ));
        assert_eq!(
            store
                .pending(&mut transaction, &partition, 10)
                .unwrap()
                .len(),
            1
        );
        transaction.commit().unwrap();

        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn failed_replacement_insert_does_not_leave_a_resolution_record() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let partition = scope("atomic-user", "atomic-org");
        let original = sync_operation("atomic-original", partition.clone(), "old");
        let existing = sync_operation("taken-id", partition.clone(), "already-used");
        let replacement = sync_operation("taken-id", partition.clone(), "new-payload");
        let mut transaction = store.begin_local(&partition).unwrap();
        store
            .enqueue(&mut transaction, &partition, original.clone())
            .unwrap();
        store
            .enqueue(&mut transaction, &partition, existing)
            .unwrap();
        store
            .mark_conflict(
                &mut transaction,
                &partition,
                SyncConflict::new(
                    original.id().clone(),
                    SyncConflictKind::ConcurrentModification,
                ),
            )
            .unwrap();

        let resolution =
            SyncConflictResolution::retry_with_replacement(&original, replacement).unwrap();
        assert!(store
            .resolve_conflict(&mut transaction, &partition, resolution, 654)
            .is_err());
        let count: i64 = transaction
            .connection
            .query_row(
                "SELECT COUNT(*) FROM sync_conflict_resolutions
             WHERE user_id = ?1 AND organization_id = ?2
               AND conflicted_operation_id = 'atomic-original'",
                params![transaction.user_id, transaction.organization_id],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(count, 0);
        assert_eq!(
            store
                .pending(&mut transaction, &partition, 10)
                .unwrap()
                .len(),
            1
        );
        transaction.commit().unwrap();

        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn replaying_a_resolution_with_changed_replacement_payload_is_rejected() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let partition = scope("tampered-replay-user", "tampered-replay-org");
        let original = sync_operation("tampered-original", partition.clone(), "old");
        let replacement = sync_operation("tampered-replacement", partition.clone(), "new");
        let changed_replacement =
            sync_operation("tampered-replacement", partition.clone(), "tampered");
        let mut transaction = store.begin_local(&partition).unwrap();
        store
            .enqueue(&mut transaction, &partition, original.clone())
            .unwrap();
        store
            .mark_conflict(
                &mut transaction,
                &partition,
                SyncConflict::new(
                    original.id().clone(),
                    SyncConflictKind::ConcurrentModification,
                ),
            )
            .unwrap();

        let first = SyncConflictResolution::retry_with_replacement(&original, replacement).unwrap();
        assert_eq!(
            store
                .resolve_conflict(&mut transaction, &partition, first, 321)
                .unwrap(),
            SyncConflictResolutionOutcome::Resolved
        );

        let replay =
            SyncConflictResolution::retry_with_replacement(&original, changed_replacement).unwrap();
        assert!(matches!(
            store.resolve_conflict(&mut transaction, &partition, replay, 321),
            Err(SqliteStorageError::SyncConflictAlreadyResolved)
        ));
        let pending = store.pending(&mut transaction, &partition, 10).unwrap();
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].payload(), "new");
        transaction.commit().unwrap();

        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn dropping_transaction_rolls_back_resolution_and_replacement_together() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let partition = scope("outer-rollback-user", "outer-rollback-org");
        let original = sync_operation("outer-original", partition.clone(), "old");
        let replacement = sync_operation("outer-replacement", partition.clone(), "new");
        let mut seed = store.begin_local(&partition).unwrap();
        store
            .enqueue(&mut seed, &partition, original.clone())
            .unwrap();
        store
            .mark_conflict(
                &mut seed,
                &partition,
                SyncConflict::new(
                    original.id().clone(),
                    SyncConflictKind::ConcurrentModification,
                ),
            )
            .unwrap();
        seed.commit().unwrap();

        let mut decision = store.begin_local(&partition).unwrap();
        let resolution =
            SyncConflictResolution::retry_with_replacement(&original, replacement).unwrap();
        store
            .resolve_conflict(&mut decision, &partition, resolution, 987)
            .unwrap();
        drop(decision);

        let mut read = store.begin_local(&partition).unwrap();
        assert!(store.pending(&mut read, &partition, 10).unwrap().is_empty());
        let resolution_count: i64 = read
            .connection
            .query_row(
                "SELECT COUNT(*) FROM sync_conflict_resolutions
             WHERE user_id = ?1 AND organization_id = ?2
               AND conflicted_operation_id = 'outer-original'",
                params![read.user_id, read.organization_id],
                |row| row.get(0),
            )
            .unwrap();
        let replacement_count: i64 = read
            .connection
            .query_row(
                "SELECT COUNT(*) FROM sync_outbox
             WHERE user_id = ?1 AND organization_id = ?2
               AND operation_id = 'outer-replacement'",
                params![read.user_id, read.organization_id],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(resolution_count, 0);
        assert_eq!(replacement_count, 0);
        read.commit().unwrap();

        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn conflict_resolution_rejects_negative_timestamp_without_mutation() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let partition = scope("negative-time-user", "negative-time-org");
        let original = sync_operation("negative-time-original", partition.clone(), "old");
        let replacement = sync_operation("negative-time-replacement", partition.clone(), "new");
        let mut transaction = store.begin_local(&partition).unwrap();
        store
            .enqueue(&mut transaction, &partition, original.clone())
            .unwrap();
        store
            .mark_conflict(
                &mut transaction,
                &partition,
                SyncConflict::new(
                    original.id().clone(),
                    SyncConflictKind::ConcurrentModification,
                ),
            )
            .unwrap();

        let resolution =
            SyncConflictResolution::retry_with_replacement(&original, replacement).unwrap();
        assert!(matches!(
            store.resolve_conflict(&mut transaction, &partition, resolution, -1),
            Err(SqliteStorageError::InvalidSyncAttemptTimestamp)
        ));
        let resolution_count: i64 = transaction
            .connection
            .query_row(
                "SELECT COUNT(*) FROM sync_conflict_resolutions
             WHERE user_id = ?1 AND organization_id = ?2",
                params![transaction.user_id, transaction.organization_id],
                |row| row.get(0),
            )
            .unwrap();
        let replacement_count: i64 = transaction
            .connection
            .query_row(
                "SELECT COUNT(*) FROM sync_outbox
             WHERE user_id = ?1 AND organization_id = ?2
               AND operation_id = 'negative-time-replacement'",
                params![transaction.user_id, transaction.organization_id],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(resolution_count, 0);
        assert_eq!(replacement_count, 0);
        transaction.commit().unwrap();

        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn conflict_resolution_rejects_pending_operations_without_mutation() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let partition = scope("reject-user", "reject-org");
        let original = sync_operation("still-pending", partition.clone(), "payload");
        let mut transaction = store.begin_local(&partition).unwrap();
        store
            .enqueue(&mut transaction, &partition, original.clone())
            .unwrap();
        let resolution = SyncConflictResolution::<String>::discard_local(&original);

        assert!(matches!(
            store.resolve_conflict(&mut transaction, &partition, resolution, 789),
            Err(SqliteStorageError::SyncOperationNotFound)
        ));
        assert_eq!(
            store
                .pending(&mut transaction, &partition, 10)
                .unwrap()
                .len(),
            1
        );
        transaction.commit().unwrap();

        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn failed_v6_to_v7_migration_rolls_back_schema_and_version_markers() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        drop(store);

        let connection = rusqlite::Connection::open(&path).unwrap();
        connection
            .execute_batch(
                "
                DROP TRIGGER IF EXISTS sync_outbox_claim_pair_insert;
                DROP TRIGGER IF EXISTS sync_outbox_claim_pair_update;
                DROP TABLE IF EXISTS sync_outbox_rejections;
                DROP TABLE IF EXISTS stock_consumption_links;
                DROP TABLE IF EXISTS stock_allocation_events;
                DROP TABLE IF EXISTS stock_reservation_events;
                DROP TABLE IF EXISTS stock_movements;
                DROP TABLE IF EXISTS stock_fulfillment_revisions;
                DROP TABLE IF EXISTS material_lots;
                ALTER TABLE sync_outbox DROP COLUMN claim_token;
                ALTER TABLE sync_outbox DROP COLUMN claim_expires_at;
                ALTER TABLE sync_outbox DROP COLUMN retry_not_before;
                ALTER TABLE sync_outbox DROP COLUMN canonical_payload;
                UPDATE local_storage_metadata SET value = '6'
                    WHERE key = 'schema_version';
                CREATE TRIGGER reject_schema_version_seven
                BEFORE UPDATE OF value ON local_storage_metadata
                WHEN OLD.key = 'schema_version' AND NEW.value = '7'
                BEGIN
                    SELECT RAISE(ABORT, 'forced migration metadata failure');
                END;
                ",
            )
            .unwrap();
        connection.pragma_update(None, "user_version", 6).unwrap();
        drop(connection);

        assert!(SqliteLocalStore::open(&path).is_err());

        let verification = rusqlite::Connection::open(&path).unwrap();
        let user_version: i64 = verification
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        let metadata_version: String = verification
            .query_row(
                "SELECT value FROM local_storage_metadata WHERE key = 'schema_version'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        let canonical_payload_column_count: i64 = verification
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info('sync_outbox')
                 WHERE name = 'canonical_payload'",
                [],
                |row| row.get(0),
            )
            .unwrap();

        assert_eq!(user_version, 6);
        assert_eq!(metadata_version, "6");
        assert_eq!(canonical_payload_column_count, 0);

        drop(verification);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn concurrent_openers_serialize_schema_migrations_and_all_succeed() {
        let path = database_path();
        let initial = SqliteLocalStore::open(&path).unwrap();
        drop(initial);

        // Rewind only the test fixture to v6 so all workers race through v12.
        let fixture = rusqlite::Connection::open(&path).unwrap();
        fixture
            .execute_batch(
                "
                DROP TRIGGER IF EXISTS sync_outbox_claim_pair_insert;
                DROP TRIGGER IF EXISTS sync_outbox_claim_pair_update;
                DROP TABLE IF EXISTS sync_outbox_rejections;
                DROP TABLE IF EXISTS stock_consumption_links;
                DROP TABLE IF EXISTS stock_allocation_events;
                DROP TABLE IF EXISTS stock_reservation_events;
                DROP TABLE IF EXISTS stock_movements;
                DROP TABLE IF EXISTS stock_fulfillment_revisions;
                DROP TABLE IF EXISTS material_lots;
                ALTER TABLE sync_outbox DROP COLUMN claim_token;
                ALTER TABLE sync_outbox DROP COLUMN claim_expires_at;
                ALTER TABLE sync_outbox DROP COLUMN retry_not_before;
                ALTER TABLE sync_outbox DROP COLUMN canonical_payload;
                UPDATE local_storage_metadata SET value = '6'
                    WHERE key = 'schema_version';
                ",
            )
            .unwrap();
        fixture.pragma_update(None, "user_version", 6).unwrap();
        drop(fixture);

        let workers = 8;
        let barrier = std::sync::Arc::new(std::sync::Barrier::new(workers));
        let mut handles = Vec::with_capacity(workers);
        for _ in 0..workers {
            let path = path.clone();
            let barrier = barrier.clone();
            handles.push(std::thread::spawn(move || {
                barrier.wait();
                SqliteLocalStore::open(path)
            }));
        }

        for handle in handles {
            let result = handle.join().unwrap();
            let error = result
                .as_ref()
                .err()
                .map(ToString::to_string)
                .unwrap_or_else(|| "no error".to_owned());
            assert!(
                result.is_ok(),
                "every concurrent opener must observe the completed schema: {error}"
            );
        }

        let verification = rusqlite::Connection::open(&path).unwrap();
        let version: i64 = verification
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        assert_eq!(version, 12);
        drop(verification);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn dropping_local_transaction_releases_its_write_lock() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let partition = scope("lock-drop-user", "lock-drop-org");
        let transaction = store.begin_local(&partition).unwrap();

        let contender = rusqlite::Connection::open(&path).unwrap();
        contender.busy_timeout(std::time::Duration::ZERO).unwrap();
        assert!(contender.execute_batch("BEGIN IMMEDIATE").is_err());

        drop(transaction);
        contender.execute_batch("BEGIN IMMEDIATE").unwrap();
        contender.execute_batch("ROLLBACK").unwrap();

        drop(contender);
        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn committing_local_transaction_releases_its_write_lock() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let partition = scope("lock-commit-user", "lock-commit-org");
        let transaction = store.begin_local(&partition).unwrap();

        let contender = rusqlite::Connection::open(&path).unwrap();
        contender.busy_timeout(std::time::Duration::ZERO).unwrap();
        assert!(contender.execute_batch("BEGIN IMMEDIATE").is_err());

        transaction.commit().unwrap();
        contender.execute_batch("BEGIN IMMEDIATE").unwrap();
        contender.execute_batch("ROLLBACK").unwrap();

        drop(contender);
        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn opening_current_schema_does_not_wait_for_an_unrelated_writer_lock() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        drop(store);

        let writer = rusqlite::Connection::open(&path).unwrap();
        writer.execute_batch("BEGIN IMMEDIATE").unwrap();

        let reopened = SqliteLocalStore::open(&path);
        writer.execute_batch("ROLLBACK").unwrap();

        assert!(
            reopened.is_ok(),
            "opening a current schema should not need a write lock"
        );
        drop(reopened);
        drop(writer);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn failed_commit_rolls_back_and_releases_the_write_lock() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let partition = scope("commit-failure-user", "commit-failure-org");
        let transaction = store.begin_local(&partition).unwrap();

        transaction
            .connection
            .execute_batch(
                "
            CREATE TABLE deferred_parent (id INTEGER PRIMARY KEY);
            CREATE TABLE deferred_child (
                parent_id INTEGER REFERENCES deferred_parent(id)
                    DEFERRABLE INITIALLY DEFERRED
            );
            INSERT INTO deferred_child (parent_id) VALUES (404);
            ",
            )
            .unwrap();

        // The deferred foreign-key violation is checked at COMMIT, not INSERT.
        assert!(transaction.commit().is_err());

        let contender = rusqlite::Connection::open(&path).unwrap();
        contender.busy_timeout(std::time::Duration::ZERO).unwrap();
        contender.execute_batch("BEGIN IMMEDIATE").unwrap();

        let child_table_count: i64 = contender
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master
             WHERE type = 'table' AND name = 'deferred_child'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(
            child_table_count, 0,
            "failed commit must roll back transactional DDL"
        );

        contender.execute_batch("ROLLBACK").unwrap();
        drop(contender);
        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn sync_delivery_claim_is_exclusive_and_records_attempt_metadata_atomically() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let partition = scope("lease-user", "lease-org");
        let operation_id = SyncOperationId::parse("lease-op").unwrap();
        let mut setup = store.begin_local(&partition).unwrap();
        store
            .enqueue(
                &mut setup,
                &partition,
                sync_operation("lease-op", partition.clone(), "payload"),
            )
            .unwrap();
        setup.commit().unwrap();

        let mut first = store.begin_local(&partition).unwrap();
        assert!(store
            .claim_delivery(&mut first, &partition, &operation_id, "worker-a", 100, 30,)
            .unwrap());
        first.commit().unwrap();

        let mut competing = store.begin_local(&partition).unwrap();
        assert!(!store
            .claim_delivery(
                &mut competing,
                &partition,
                &operation_id,
                "worker-b",
                110,
                30,
            )
            .unwrap());
        competing.commit().unwrap();

        let mut inspect = store.begin_local(&partition).unwrap();
        let entries = store.pending_entries(&mut inspect, &partition, 10).unwrap();
        assert_eq!(entries[0].attempt_count(), 1);
        assert_eq!(entries[0].last_attempt_at(), Some(100));
        inspect.commit().unwrap();

        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn waiting_worker_claims_fifo_head_after_uncommitted_owner_rolls_back() {
        let path = database_path();
        let partition = scope("lease-abort-race-user", "lease-abort-race-org");
        let operation_id = SyncOperationId::parse("lease-abort-race-op").unwrap();

        let setup_store = SqliteLocalStore::open(&path).unwrap();
        let mut setup = setup_store.begin_local(&partition).unwrap();
        setup_store
            .enqueue(
                &mut setup,
                &partition,
                sync_operation("lease-abort-race-op", partition.clone(), "payload"),
            )
            .unwrap();
        setup.commit().unwrap();
        drop(setup_store);

        let (owner_holds_tx_sender, owner_holds_tx_receiver) = std::sync::mpsc::channel::<()>();
        let (contender_started_sender, contender_started_receiver) =
            std::sync::mpsc::channel::<()>();
        let (contender_acquired_sender, contender_acquired_receiver) =
            std::sync::mpsc::channel::<()>();

        let owner_path = path.clone();
        let owner_partition = partition.clone();
        let owner_operation_id = operation_id.clone();
        let owner = std::thread::spawn(move || {
            let store = SqliteLocalStore::open(owner_path).unwrap();
            let transaction = store.begin_local(&owner_partition).unwrap();
            let mut transaction = transaction;
            assert!(store
                .claim_delivery(
                    &mut transaction,
                    &owner_partition,
                    &owner_operation_id,
                    "owner-that-aborts",
                    100,
                    60,
                )
                .unwrap());
            owner_holds_tx_sender.send(()).unwrap();

            // The contender announces immediately before attempting BEGIN
            // IMMEDIATE. It must not acquire the writer lock while this
            // uncommitted claim is held.
            contender_started_receiver.recv().unwrap();
            assert!(matches!(
                contender_acquired_receiver.recv_timeout(Duration::from_millis(50)),
                Err(std::sync::mpsc::RecvTimeoutError::Timeout)
            ));

            // Dropping this transaction rolls back the claim and its attempt
            // metadata, allowing the waiting worker to acquire the same head.
            drop(transaction);
            contender_acquired_receiver
                .recv_timeout(Duration::from_secs(5))
                .expect("waiting worker should acquire the lock after rollback");
            drop(store);
        });

        let contender_path = path.clone();
        let contender_partition = partition.clone();
        let contender_operation_id = operation_id.clone();
        let contender = std::thread::spawn(move || {
            let store = SqliteLocalStore::open(contender_path).unwrap();
            owner_holds_tx_receiver.recv().unwrap();
            contender_started_sender.send(()).unwrap();

            let mut transaction = store.begin_local(&contender_partition).unwrap();
            contender_acquired_sender.send(()).unwrap();
            let claimed = store
                .claim_delivery(
                    &mut transaction,
                    &contender_partition,
                    &contender_operation_id,
                    "worker-after-rollback",
                    101,
                    60,
                )
                .unwrap();
            transaction.commit().unwrap();
            claimed
        });

        owner.join().unwrap();
        assert!(contender.join().unwrap());

        let verification = SqliteLocalStore::open(&path).unwrap();
        let mut inspect = verification.begin_local(&partition).unwrap();
        let pending = verification
            .pending_entries(&mut inspect, &partition, 10)
            .unwrap();
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].attempt_count(), 1);
        assert_eq!(pending[0].last_attempt_at(), Some(101));
        assert_eq!(pending[0].delivery_lease_expires_at(), Some(161));
        inspect.commit().unwrap();

        drop(verification);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn writer_lock_timeout_is_retryable_and_does_not_consume_a_sync_attempt() {
        let path = database_path();
        let partition = scope("lease-timeout-user", "lease-timeout-org");
        let operation_id = SyncOperationId::parse("lease-timeout-op").unwrap();

        let setup_store = SqliteLocalStore::open(&path).unwrap();
        let mut setup = setup_store.begin_local(&partition).unwrap();
        setup_store
            .enqueue(
                &mut setup,
                &partition,
                sync_operation("lease-timeout-op", partition.clone(), "payload"),
            )
            .unwrap();
        setup.commit().unwrap();
        drop(setup_store);

        let owner_store = SqliteLocalStore::open(&path).unwrap();
        let owner_transaction = owner_store.begin_local(&partition).unwrap();

        let contender_store = SqliteLocalStore::open(&path).unwrap();
        let timeout_error = match contender_store.begin_local(&partition) {
            Ok(_) => panic!("contending writer unexpectedly acquired the lock"),
            Err(error) => error,
        };
        assert!(
            timeout_error.is_retryable_contention(),
            "SQLite writer-lock timeout must be classified as retryable contention"
        );

        // A failed attempt to acquire the write transaction must not mutate
        // the outbox or consume a delivery attempt.
        drop(owner_transaction);
        drop(owner_store);

        let mut recovery = contender_store.begin_local(&partition).unwrap();
        assert!(contender_store
            .claim_delivery(
                &mut recovery,
                &partition,
                &operation_id,
                "worker-after-timeout",
                101,
                60,
            )
            .unwrap());
        recovery.commit().unwrap();

        let mut inspect = contender_store.begin_local(&partition).unwrap();
        let pending = contender_store
            .pending_entries(&mut inspect, &partition, 10)
            .unwrap();
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].attempt_count(), 1);
        assert_eq!(pending[0].last_attempt_at(), Some(101));
        assert_eq!(pending[0].delivery_lease_expires_at(), Some(161));
        inspect.commit().unwrap();

        drop(contender_store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn simultaneous_workers_on_independent_connections_cannot_both_claim_the_fifo_head() {
        let path = database_path();
        let partition = scope("lease-race-user", "lease-race-org");
        let operation_id = SyncOperationId::parse("lease-race-op").unwrap();

        let setup_store = SqliteLocalStore::open(&path).unwrap();
        let mut setup = setup_store.begin_local(&partition).unwrap();
        setup_store
            .enqueue(
                &mut setup,
                &partition,
                sync_operation("lease-race-op", partition.clone(), "payload"),
            )
            .unwrap();
        setup.commit().unwrap();
        drop(setup_store);

        let start = std::sync::Arc::new(std::sync::Barrier::new(2));
        let mut workers = Vec::new();
        for owner in ["racing-worker-a", "racing-worker-b"] {
            let path = path.clone();
            let partition = partition.clone();
            let operation_id = operation_id.clone();
            let start = start.clone();
            workers.push(std::thread::spawn(move || {
                let store = SqliteLocalStore::open(path).unwrap();
                start.wait();
                let mut transaction = store.begin_local(&partition).unwrap();
                let claimed = store
                    .claim_delivery(&mut transaction, &partition, &operation_id, owner, 100, 60)
                    .unwrap();
                transaction.commit().unwrap();
                claimed
            }));
        }

        let results: Vec<bool> = workers
            .into_iter()
            .map(|worker| worker.join().unwrap())
            .collect();
        assert_eq!(results.iter().filter(|claimed| **claimed).count(), 1);
        assert_eq!(results.iter().filter(|claimed| !**claimed).count(), 1);

        let verification = SqliteLocalStore::open(&path).unwrap();
        let mut inspect = verification.begin_local(&partition).unwrap();
        let pending = verification
            .pending_entries(&mut inspect, &partition, 10)
            .unwrap();
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].attempt_count(), 1);
        assert_eq!(pending[0].delivery_lease_expires_at(), Some(160));
        inspect.commit().unwrap();

        drop(verification);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn expired_sync_delivery_claim_can_be_recovered_and_rejects_stale_owner_outcomes() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let partition = scope("lease-recovery-user", "lease-recovery-org");
        let operation_id = SyncOperationId::parse("lease-recovery-op").unwrap();
        let mut setup = store.begin_local(&partition).unwrap();
        store
            .enqueue(
                &mut setup,
                &partition,
                sync_operation("lease-recovery-op", partition.clone(), "payload"),
            )
            .unwrap();
        setup.commit().unwrap();

        let mut first = store.begin_local(&partition).unwrap();
        assert!(store
            .claim_delivery(&mut first, &partition, &operation_id, "old-owner", 100, 20,)
            .unwrap());
        first.commit().unwrap();
        drop(store);

        // Simulate process termination: the next process reopens the same
        // durable outbox and reclaims only after the lease deadline.
        let reopened = SqliteLocalStore::open(&path).unwrap();
        let mut recovered = reopened.begin_local(&partition).unwrap();
        assert!(reopened
            .claim_delivery(
                &mut recovered,
                &partition,
                &operation_id,
                "new-owner",
                120,
                20,
            )
            .unwrap());
        assert!(matches!(
            reopened.acknowledge_claimed(
                &mut recovered,
                &partition,
                &operation_id,
                "old-owner",
                120,
            ),
            Err(SqliteStorageError::SyncDeliveryClaimNotOwned)
        ));
        reopened
            .acknowledge_claimed(&mut recovered, &partition, &operation_id, "new-owner", 120)
            .unwrap();
        recovered.commit().unwrap();

        let mut inspect = reopened.begin_local(&partition).unwrap();
        assert!(reopened
            .pending(&mut inspect, &partition, 10)
            .unwrap()
            .is_empty());
        inspect.commit().unwrap();
        drop(reopened);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn sync_delivery_claim_is_bound_to_the_transaction_scope() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let partition = scope("lease-scope-user", "lease-scope-org");
        let foreign = scope("lease-other-user", "lease-scope-org");
        let operation_id = SyncOperationId::parse("lease-scope-op").unwrap();
        let mut setup = store.begin_local(&partition).unwrap();
        store
            .enqueue(
                &mut setup,
                &partition,
                sync_operation("lease-scope-op", partition.clone(), "payload"),
            )
            .unwrap();
        setup.commit().unwrap();

        let mut transaction = store.begin_local(&partition).unwrap();
        assert!(matches!(
            store.claim_delivery(&mut transaction, &foreign, &operation_id, "worker", 100, 30,),
            Err(SqliteStorageError::ContextScopeMismatch)
        ));
        transaction.commit().unwrap();
        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn sync_delivery_claim_rejects_blank_owner_and_invalid_lease_duration() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let partition = scope("lease-validation-user", "lease-validation-org");
        let operation_id = SyncOperationId::parse("lease-validation-op").unwrap();
        let mut setup = store.begin_local(&partition).unwrap();
        store
            .enqueue(
                &mut setup,
                &partition,
                sync_operation("lease-validation-op", partition.clone(), "payload"),
            )
            .unwrap();
        assert!(matches!(
            store.claim_delivery(&mut setup, &partition, &operation_id, "  ", 100, 30),
            Err(SqliteStorageError::InvalidSyncDeliveryClaim)
        ));
        assert!(matches!(
            store.claim_delivery(&mut setup, &partition, &operation_id, "worker", 100, 0),
            Err(SqliteStorageError::InvalidSyncDeliveryClaim)
        ));
        setup.commit().unwrap();
        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn legacy_outcome_methods_cannot_mutate_an_operation_held_by_a_lease() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let partition = scope("lease-legacy-user", "lease-legacy-org");
        let operation_id = SyncOperationId::parse("lease-legacy-op").unwrap();
        let mut transaction = store.begin_local(&partition).unwrap();
        store
            .enqueue(
                &mut transaction,
                &partition,
                sync_operation("lease-legacy-op", partition.clone(), "payload"),
            )
            .unwrap();
        assert!(store
            .claim_delivery(
                &mut transaction,
                &partition,
                &operation_id,
                "lease-owner",
                100,
                30,
            )
            .unwrap());

        assert!(matches!(
            store.acknowledge(
                &mut transaction,
                &partition,
                SyncAcknowledgement::new(operation_id.clone()),
            ),
            Err(SqliteStorageError::SyncOperationNotFound)
        ));
        assert!(matches!(
            store.mark_conflict(
                &mut transaction,
                &partition,
                SyncConflict::new(operation_id.clone(), SyncConflictKind::PermissionRevoked),
            ),
            Err(SqliteStorageError::SyncOperationNotFound)
        ));
        store
            .acknowledge_claimed(
                &mut transaction,
                &partition,
                &operation_id,
                "lease-owner",
                110,
            )
            .unwrap();
        transaction.commit().unwrap();
        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn current_lease_owner_can_mark_a_conflict_and_release_its_claim() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let partition = scope("lease-conflict-user", "lease-conflict-org");
        let operation_id = SyncOperationId::parse("lease-conflict-op").unwrap();
        let mut transaction = store.begin_local(&partition).unwrap();
        store
            .enqueue(
                &mut transaction,
                &partition,
                sync_operation("lease-conflict-op", partition.clone(), "payload"),
            )
            .unwrap();
        assert!(store
            .claim_delivery(
                &mut transaction,
                &partition,
                &operation_id,
                "conflict-owner",
                100,
                30,
            )
            .unwrap());
        store
            .mark_conflict_claimed(
                &mut transaction,
                &partition,
                SyncConflict::new(operation_id, SyncConflictKind::ConcurrentModification),
                "conflict-owner",
                110,
            )
            .unwrap();
        transaction.commit().unwrap();

        let mut inspect = store.begin_local(&partition).unwrap();
        assert!(store
            .pending(&mut inspect, &partition, 10)
            .unwrap()
            .is_empty());
        inspect.commit().unwrap();
        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn concurrent_sqlite_workers_cannot_claim_the_same_pending_operation() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let partition = scope("lease-race-user", "lease-race-org");
        let operation_id = SyncOperationId::parse("lease-race-op").unwrap();
        let mut setup = store.begin_local(&partition).unwrap();
        store
            .enqueue(
                &mut setup,
                &partition,
                sync_operation("lease-race-op", partition.clone(), "payload"),
            )
            .unwrap();
        setup.commit().unwrap();
        drop(store);

        let workers = 2;
        let barrier = std::sync::Arc::new(std::sync::Barrier::new(workers + 1));
        let mut handles = Vec::new();
        for worker in ["race-owner-a", "race-owner-b"] {
            let path = path.clone();
            let barrier = barrier.clone();
            let partition = partition.clone();
            let operation_id = operation_id.clone();
            handles.push(std::thread::spawn(move || {
                let store = SqliteLocalStore::open(path).unwrap();
                barrier.wait();
                let mut transaction = store.begin_local(&partition).unwrap();
                let claimed = store
                    .claim_delivery(&mut transaction, &partition, &operation_id, worker, 500, 60)
                    .unwrap();
                transaction.commit().unwrap();
                claimed
            }));
        }
        barrier.wait();
        let claims = handles
            .into_iter()
            .map(|handle| handle.join().unwrap())
            .filter(|claimed| *claimed)
            .count();
        assert_eq!(claims, 1);

        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn sqlite_v7_to_v12_migration_adds_claim_columns_and_preserves_outbox_rows() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let partition = scope("v7-lease-user", "v7-lease-org");
        let mut transaction = store.begin_local(&partition).unwrap();
        store
            .enqueue(
                &mut transaction,
                &partition,
                sync_operation("v7-lease-op", partition.clone(), "preserved-v7-payload"),
            )
            .unwrap();
        transaction.commit().unwrap();
        drop(store);

        // Rewind this fixture to the exact v7 shape, preserving its row.
        let fixture = rusqlite::Connection::open(&path).unwrap();
        fixture
            .execute_batch(
                "
            DROP TRIGGER IF EXISTS sync_outbox_claim_pair_insert;
            DROP TRIGGER IF EXISTS sync_outbox_claim_pair_update;
            DROP TABLE IF EXISTS sync_outbox_rejections;
            DROP TABLE IF EXISTS stock_consumption_links;
            DROP TABLE IF EXISTS stock_allocation_events;
            DROP TABLE IF EXISTS stock_reservation_events;
            DROP TABLE IF EXISTS stock_movements;
            DROP TABLE IF EXISTS stock_fulfillment_revisions;
            DROP TABLE IF EXISTS material_lots;
            ALTER TABLE sync_outbox DROP COLUMN claim_token;
            ALTER TABLE sync_outbox DROP COLUMN claim_expires_at;
            ALTER TABLE sync_outbox DROP COLUMN retry_not_before;
            UPDATE local_storage_metadata SET value = '7'
                WHERE key = 'schema_version';
            PRAGMA user_version = 7;
            ",
            )
            .unwrap();
        drop(fixture);

        let migrated = SqliteLocalStore::open(&path).unwrap();
        let mut read = migrated.begin_local(&partition).unwrap();
        let pending = migrated.pending(&mut read, &partition, 10).unwrap();
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].id().as_str(), "v7-lease-op");
        assert_eq!(pending[0].payload(), "preserved-v7-payload");
        read.commit().unwrap();
        drop(migrated);

        let verification = rusqlite::Connection::open(&path).unwrap();
        let version: i64 = verification
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        let columns: i64 = verification
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info('sync_outbox')
             WHERE name IN ('claim_token', 'claim_expires_at')",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(version, 12);
        assert_eq!(columns, 2);
        drop(verification);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn sqlite_delivery_claim_cannot_skip_an_older_pending_operation() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let partition = scope("lease-fifo-user", "lease-fifo-org");
        let first_id = SyncOperationId::parse("fifo-first").unwrap();
        let second_id = SyncOperationId::parse("fifo-second").unwrap();
        let mut transaction = store.begin_local(&partition).unwrap();
        store
            .enqueue(
                &mut transaction,
                &partition,
                sync_operation("fifo-first", partition.clone(), "first"),
            )
            .unwrap();
        store
            .enqueue(
                &mut transaction,
                &partition,
                sync_operation("fifo-second", partition.clone(), "second"),
            )
            .unwrap();

        assert!(!store
            .claim_delivery(
                &mut transaction,
                &partition,
                &second_id,
                "second-worker",
                100,
                30,
            )
            .unwrap());
        assert!(store
            .claim_delivery(
                &mut transaction,
                &partition,
                &first_id,
                "first-worker",
                100,
                30,
            )
            .unwrap());
        assert!(!store
            .claim_delivery(
                &mut transaction,
                &partition,
                &second_id,
                "second-worker",
                100,
                30,
            )
            .unwrap());
        store
            .acknowledge_claimed(&mut transaction, &partition, &first_id, "first-worker", 110)
            .unwrap();
        assert!(store
            .claim_delivery(
                &mut transaction,
                &partition,
                &second_id,
                "second-worker",
                110,
                30,
            )
            .unwrap());
        transaction.commit().unwrap();

        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn shared_sync_queue_port_claims_and_acknowledges_with_the_core_lease_contract() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let partition = scope("shared-lease-user", "shared-lease-org");
        let operation_id = SyncOperationId::parse("shared-lease-op").unwrap();
        let lease = SyncDeliveryLease::new(
            operation_id.clone(),
            SyncDeliveryOwnerToken::parse("runtime-generated-opaque-token").unwrap(),
            130,
        )
        .unwrap();

        let mut transaction = store.begin_local(&partition).unwrap();
        store
            .enqueue(
                &mut transaction,
                &partition,
                sync_operation("shared-lease-op", partition.clone(), "payload"),
            )
            .unwrap();
        assert!(
            OfflineSyncQueuePort::<SqliteTransaction, String>::claim_delivery(
                &store,
                &mut transaction,
                &partition,
                &lease,
                100,
            )
            .unwrap()
        );

        let mut other_lease = SyncDeliveryLease::new(
            operation_id,
            SyncDeliveryOwnerToken::parse("other-runtime-token").unwrap(),
            140,
        )
        .unwrap();
        assert!(
            !OfflineSyncQueuePort::<SqliteTransaction, String>::claim_delivery(
                &store,
                &mut transaction,
                &partition,
                &other_lease,
                110,
            )
            .unwrap()
        );
        other_lease = SyncDeliveryLease::new(
            SyncOperationId::parse("unrelated-op").unwrap(),
            SyncDeliveryOwnerToken::parse("other-runtime-token").unwrap(),
            140,
        )
        .unwrap();
        assert!(matches!(
            OfflineSyncQueuePort::<SqliteTransaction, String>::acknowledge_claimed(
                &store,
                &mut transaction,
                &partition,
                &other_lease,
                120,
            ),
            Err(SqliteStorageError::SyncDeliveryClaimNotOwned)
        ));

        OfflineSyncQueuePort::<SqliteTransaction, String>::acknowledge_claimed(
            &store,
            &mut transaction,
            &partition,
            &lease,
            120,
        )
        .unwrap();
        transaction.commit().unwrap();
        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn shared_sync_queue_port_rejects_a_lease_used_at_or_after_expiration() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let partition = scope("expired-core-lease-user", "expired-core-lease-org");
        let operation_id = SyncOperationId::parse("expired-core-lease-op").unwrap();
        let lease = SyncDeliveryLease::new(
            operation_id.clone(),
            SyncDeliveryOwnerToken::parse("expired-runtime-token").unwrap(),
            150,
        )
        .unwrap();
        let mut transaction = store.begin_local(&partition).unwrap();
        store
            .enqueue(
                &mut transaction,
                &partition,
                sync_operation("expired-core-lease-op", partition.clone(), "payload"),
            )
            .unwrap();
        assert!(matches!(
            OfflineSyncQueuePort::<SqliteTransaction, String>::claim_delivery(
                &store,
                &mut transaction,
                &partition,
                &lease,
                150,
            ),
            Err(SqliteStorageError::InvalidSyncDeliveryClaim)
        ));
        transaction.commit().unwrap();
        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn shared_sync_queue_port_marks_conflict_only_for_the_matching_live_lease() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let partition = scope("shared-conflict-user", "shared-conflict-org");
        let operation_id = SyncOperationId::parse("shared-conflict-op").unwrap();
        let lease = SyncDeliveryLease::new(
            operation_id.clone(),
            SyncDeliveryOwnerToken::parse("conflict-runtime-token").unwrap(),
            130,
        )
        .unwrap();
        let mut transaction = store.begin_local(&partition).unwrap();
        store
            .enqueue(
                &mut transaction,
                &partition,
                sync_operation("shared-conflict-op", partition.clone(), "payload"),
            )
            .unwrap();
        assert!(
            OfflineSyncQueuePort::<SqliteTransaction, String>::claim_delivery(
                &store,
                &mut transaction,
                &partition,
                &lease,
                100,
            )
            .unwrap()
        );

        let wrong_conflict = SyncConflict::new(
            SyncOperationId::parse("different-operation").unwrap(),
            SyncConflictKind::PermissionRevoked,
        );
        assert!(matches!(
            OfflineSyncQueuePort::<SqliteTransaction, String>::mark_conflict_claimed(
                &store,
                &mut transaction,
                &partition,
                wrong_conflict,
                &lease,
                110,
            ),
            Err(SqliteStorageError::SyncDeliveryClaimNotOwned)
        ));

        OfflineSyncQueuePort::<SqliteTransaction, String>::mark_conflict_claimed(
            &store,
            &mut transaction,
            &partition,
            SyncConflict::new(operation_id, SyncConflictKind::PermissionRevoked),
            &lease,
            110,
        )
        .unwrap();
        transaction.commit().unwrap();
        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn legacy_record_attempt_cannot_change_retry_metadata_while_a_lease_is_held() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let partition = scope("lease-record-attempt-user", "lease-record-attempt-org");
        let operation_id = SyncOperationId::parse("lease-record-attempt-op").unwrap();
        let lease = SyncDeliveryLease::new(
            operation_id.clone(),
            SyncDeliveryOwnerToken::parse("record-attempt-owner").unwrap(),
            130,
        )
        .unwrap();
        let mut transaction = store.begin_local(&partition).unwrap();
        store
            .enqueue(
                &mut transaction,
                &partition,
                sync_operation("lease-record-attempt-op", partition.clone(), "payload"),
            )
            .unwrap();
        assert!(
            OfflineSyncQueuePort::<SqliteTransaction, String>::claim_delivery(
                &store,
                &mut transaction,
                &partition,
                &lease,
                100,
            )
            .unwrap()
        );
        assert!(matches!(
            OfflineSyncQueuePort::<SqliteTransaction, String>::record_attempt(
                &store,
                &mut transaction,
                &partition,
                &operation_id,
                105,
            ),
            Err(SqliteStorageError::SyncDeliveryClaimNotOwned)
        ));
        transaction.commit().unwrap();

        let mut inspect = store.begin_local(&partition).unwrap();
        let entries = store.pending_entries(&mut inspect, &partition, 10).unwrap();
        assert_eq!(entries[0].attempt_count(), 1);
        assert_eq!(entries[0].last_attempt_at(), Some(100));
        inspect.commit().unwrap();
        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn dropping_an_uncommitted_delivery_claim_leaves_the_operation_claimable() {
        let path = database_path();
        let partition = scope("claim-rollback-user", "claim-rollback-org");
        let operation_id = SyncOperationId::parse("claim-rollback-op").unwrap();
        let store = SqliteLocalStore::open(&path).unwrap();
        let mut setup = store.begin_local(&partition).unwrap();
        store
            .enqueue(
                &mut setup,
                &partition,
                sync_operation("claim-rollback-op", partition.clone(), "payload"),
            )
            .unwrap();
        setup.commit().unwrap();

        {
            let mut uncommitted = store.begin_local(&partition).unwrap();
            assert!(store
                .claim_delivery(
                    &mut uncommitted,
                    &partition,
                    &operation_id,
                    "worker-that-crashes",
                    100,
                    60,
                )
                .unwrap());
            // Dropping the transaction simulates a process failure before the
            // claim commit. No network dispatch is permitted in this state.
        }

        let reopened = SqliteLocalStore::open(&path).unwrap();
        let mut recovery = reopened.begin_local(&partition).unwrap();
        let entries = reopened
            .pending_entries(&mut recovery, &partition, 10)
            .unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].attempt_count(), 0);
        assert_eq!(entries[0].last_attempt_at(), None);
        assert_eq!(entries[0].delivery_lease_expires_at(), None);

        assert!(reopened
            .claim_delivery(
                &mut recovery,
                &partition,
                &operation_id,
                "recovery-worker",
                101,
                60,
            )
            .unwrap());
        recovery.commit().unwrap();

        let mut verify = reopened.begin_local(&partition).unwrap();
        let claimed = reopened
            .pending_entries(&mut verify, &partition, 10)
            .unwrap();
        assert_eq!(claimed.len(), 1);
        assert_eq!(claimed[0].attempt_count(), 1);
        assert_eq!(claimed[0].last_attempt_at(), Some(101));
        assert_eq!(claimed[0].delivery_lease_expires_at(), Some(161));
        verify.commit().unwrap();

        drop(reopened);
        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn committed_delivery_claim_survives_restart_until_its_exact_expiration() {
        let path = database_path();
        let partition = scope("claim-committed-user", "claim-committed-org");
        let operation_id = SyncOperationId::parse("claim-committed-op").unwrap();
        let store = SqliteLocalStore::open(&path).unwrap();
        let mut setup = store.begin_local(&partition).unwrap();
        store
            .enqueue(
                &mut setup,
                &partition,
                sync_operation("claim-committed-op", partition.clone(), "payload"),
            )
            .unwrap();
        setup.commit().unwrap();

        let mut first_claim = store.begin_local(&partition).unwrap();
        assert!(store
            .claim_delivery(
                &mut first_claim,
                &partition,
                &operation_id,
                "worker-that-crashes-after-claim-commit",
                100,
                60,
            )
            .unwrap());
        first_claim.commit().unwrap();

        // Simulate process termination after the durable claim commit but
        // before any network request is started.
        drop(store);
        let reopened = SqliteLocalStore::open(&path).unwrap();

        let mut before_expiry = reopened.begin_local(&partition).unwrap();
        let persisted = reopened
            .pending_entries(&mut before_expiry, &partition, 10)
            .unwrap();
        assert_eq!(persisted.len(), 1);
        assert_eq!(persisted[0].attempt_count(), 1);
        assert_eq!(persisted[0].last_attempt_at(), Some(100));
        assert_eq!(persisted[0].delivery_lease_expires_at(), Some(160));
        assert!(!reopened
            .claim_delivery(
                &mut before_expiry,
                &partition,
                &operation_id,
                "recovery-worker-too-early",
                159,
                60,
            )
            .unwrap());
        before_expiry.commit().unwrap();

        let mut at_expiry = reopened.begin_local(&partition).unwrap();
        assert!(reopened
            .claim_delivery(
                &mut at_expiry,
                &partition,
                &operation_id,
                "recovery-worker-at-expiry",
                160,
                60,
            )
            .unwrap());
        at_expiry.commit().unwrap();

        let mut verify = reopened.begin_local(&partition).unwrap();
        let reclaimed = reopened
            .pending_entries(&mut verify, &partition, 10)
            .unwrap();
        assert_eq!(reclaimed.len(), 1);
        assert_eq!(reclaimed[0].attempt_count(), 2);
        assert_eq!(reclaimed[0].last_attempt_at(), Some(160));
        assert_eq!(reclaimed[0].delivery_lease_expires_at(), Some(220));
        verify.commit().unwrap();

        drop(reopened);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn schema_migration_adds_durable_server_retry_deadline_to_sync_outbox() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let connection = rusqlite::Connection::open(&path).unwrap();
        let version: i64 = connection
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        assert_eq!(version, 12);
        let has_retry_deadline: bool = connection
            .query_row(
                "SELECT EXISTS(
                    SELECT 1 FROM pragma_table_info('sync_outbox')
                    WHERE name = 'retry_not_before'
                )",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert!(has_retry_deadline);
        drop(connection);
        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn retryable_response_persists_absolute_deadline_and_releases_exact_claim_across_restart() {
        let path = database_path();
        let partition = scope("retry-deadline-user", "retry-deadline-org");
        let operation_id = SyncOperationId::parse("retry-deadline-op").unwrap();
        {
            let store = SqliteLocalStore::open(&path).unwrap();
            let mut enqueue = store.begin_local(&partition).unwrap();
            store
                .enqueue(
                    &mut enqueue,
                    &partition,
                    sync_operation("retry-deadline-op", partition.clone(), "payload"),
                )
                .unwrap();
            enqueue.commit().unwrap();

            let mut claim = store.begin_local(&partition).unwrap();
            assert!(store
                .claim_delivery(
                    &mut claim,
                    &partition,
                    &operation_id,
                    "retry-worker-one",
                    100,
                    90
                )
                .unwrap());
            claim.commit().unwrap();

            let mut retry = store.begin_local(&partition).unwrap();
            assert_eq!(
                store
                    .schedule_retry_claimed(
                        &mut retry,
                        SqliteRetryClaimSchedule {
                            scope: &partition,
                            operation_id: &operation_id,
                            owner_token: "retry-worker-one",
                            expected_lease_expires_at: 190,
                            response_received_at: 125,
                            retry_after_seconds: Some(60),
                        }
                    )
                    .unwrap(),
                185
            );
            retry.commit().unwrap();
        }

        let reopened = SqliteLocalStore::open(&path).unwrap();
        let mut read = reopened.begin_local(&partition).unwrap();
        let entries = reopened.pending_entries(&mut read, &partition, 10).unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].server_retry_not_before(), Some(185));
        assert_eq!(entries[0].last_attempt_at(), Some(125));
        assert_eq!(entries[0].delivery_lease_expires_at(), None);
        assert!(!reopened
            .claim_delivery(
                &mut read,
                &partition,
                &operation_id,
                "retry-worker-too-early",
                184,
                60
            )
            .unwrap());
        assert!(reopened
            .claim_delivery(
                &mut read,
                &partition,
                &operation_id,
                "retry-worker-at-deadline",
                185,
                60
            )
            .unwrap());
        assert!(matches!(
            reopened.schedule_retry_claimed(
                &mut read,
                SqliteRetryClaimSchedule {
                    scope: &partition,
                    operation_id: &operation_id,
                    owner_token: "retry-worker-one",
                    expected_lease_expires_at: 245,
                    response_received_at: 186,
                    retry_after_seconds: Some(10),
                }
            ),
            Err(SqliteStorageError::SyncDeliveryClaimNotOwned)
        ));
        assert!(matches!(
            reopened.schedule_retry_claimed(
                &mut read,
                SqliteRetryClaimSchedule {
                    scope: &partition,
                    operation_id: &operation_id,
                    owner_token: "retry-worker-at-deadline",
                    expected_lease_expires_at: 246,
                    response_received_at: 186,
                    retry_after_seconds: Some(10),
                }
            ),
            Err(SqliteStorageError::SyncDeliveryClaimNotOwned)
        ));
        let claimed = reopened.pending_entries(&mut read, &partition, 10).unwrap();
        assert_eq!(claimed[0].delivery_lease_expires_at(), Some(245));
        assert_eq!(claimed[0].server_retry_not_before(), None);
        read.commit().unwrap();

        drop(reopened);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn dropping_retry_schedule_transaction_preserves_the_original_live_claim() {
        let path = database_path();
        let partition = scope("retry-rollback-user", "retry-rollback-org");
        let operation_id = SyncOperationId::parse("retry-rollback-op").unwrap();
        let store = SqliteLocalStore::open(&path).unwrap();
        let mut enqueue = store.begin_local(&partition).unwrap();
        store
            .enqueue(
                &mut enqueue,
                &partition,
                sync_operation("retry-rollback-op", partition.clone(), "payload"),
            )
            .unwrap();
        enqueue.commit().unwrap();

        let mut claim = store.begin_local(&partition).unwrap();
        assert!(store
            .claim_delivery(
                &mut claim,
                &partition,
                &operation_id,
                "retry-rollback-worker",
                100,
                90
            )
            .unwrap());
        claim.commit().unwrap();

        {
            let mut retry = store.begin_local(&partition).unwrap();
            store
                .schedule_retry_claimed(
                    &mut retry,
                    SqliteRetryClaimSchedule {
                        scope: &partition,
                        operation_id: &operation_id,
                        owner_token: "retry-rollback-worker",
                        expected_lease_expires_at: 190,
                        response_received_at: 125,
                        retry_after_seconds: Some(60),
                    },
                )
                .unwrap();
        }

        let mut read = store.begin_local(&partition).unwrap();
        let entries = store.pending_entries(&mut read, &partition, 1).unwrap();
        assert_eq!(entries[0].server_retry_not_before(), None);
        assert_eq!(entries[0].last_attempt_at(), Some(100));
        assert_eq!(entries[0].delivery_lease_expires_at(), Some(190));
        read.commit().unwrap();

        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn pending_entries_restore_the_persisted_delivery_lease_expiration() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let partition = scope("lease-snapshot-user", "lease-snapshot-org");
        let operation_id = SyncOperationId::parse("lease-snapshot-op").unwrap();
        let lease = SyncDeliveryLease::new(
            operation_id,
            SyncDeliveryOwnerToken::parse("snapshot-owner-token").unwrap(),
            160,
        )
        .unwrap();

        let mut write = store.begin_local(&partition).unwrap();
        store
            .enqueue(
                &mut write,
                &partition,
                sync_operation("lease-snapshot-op", partition.clone(), "payload"),
            )
            .unwrap();
        assert!(
            OfflineSyncQueuePort::<SqliteTransaction, String>::claim_delivery(
                &store, &mut write, &partition, &lease, 100,
            )
            .unwrap()
        );
        write.commit().unwrap();
        drop(store);

        let reopened_store = SqliteLocalStore::open(&path).unwrap();
        let mut read = reopened_store.begin_local(&partition).unwrap();
        let entries = reopened_store
            .pending_entries(&mut read, &partition, 10)
            .unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].delivery_lease_expires_at(), Some(160));
        assert_eq!(
            decide_next_sync_delivery(
                &partition,
                &entries,
                120,
                &SyncRetryPolicy::new(10, 60).unwrap(),
                None,
            )
            .unwrap(),
            SyncDeliveryDecision::WaitUntil(160)
        );
        read.commit().unwrap();

        drop(reopened_store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn durable_phase_read_distinguishes_pending_and_acknowledged_after_restart() {
        let path = database_path();
        let partition = scope("phase-read-user", "phase-read-org");
        let operation_id = SyncOperationId::parse("phase-read-ack").unwrap();
        {
            let store = SqliteLocalStore::open(&path).unwrap();
            let mut write = store.begin_local(&partition).unwrap();
            store
                .enqueue(
                    &mut write,
                    &partition,
                    sync_operation("phase-read-ack", partition.clone(), "payload"),
                )
                .unwrap();
            assert_eq!(
                store
                    .sync_operation_phase(&mut write, &partition, &operation_id)
                    .unwrap(),
                Some(SyncOperationPhaseKind::Pending)
            );
            write.commit().unwrap();
        }
        {
            let store = SqliteLocalStore::open(&path).unwrap();
            let mut claim = store.begin_local(&partition).unwrap();
            assert!(store
                .claim_delivery(
                    &mut claim,
                    &partition,
                    &operation_id,
                    "phase-read-owner",
                    100,
                    30,
                )
                .unwrap());
            claim.commit().unwrap();

            let mut acknowledgement = store.begin_local(&partition).unwrap();
            store
                .acknowledge_claimed(
                    &mut acknowledgement,
                    &partition,
                    &operation_id,
                    "phase-read-owner",
                    110,
                )
                .unwrap();
            acknowledgement.commit().unwrap();
        }
        {
            let reopened = SqliteLocalStore::open(&path).unwrap();
            let mut read = reopened.begin_local(&partition).unwrap();
            assert_eq!(
                reopened
                    .sync_operation_phase(&mut read, &partition, &operation_id)
                    .unwrap(),
                Some(SyncOperationPhaseKind::Acknowledged)
            );
            read.commit().unwrap();
        }
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn durable_phase_read_distinguishes_conflicted_from_missing_operation() {
        let path = database_path();
        let partition = scope("phase-conflict-user", "phase-conflict-org");
        let operation_id = SyncOperationId::parse("phase-read-conflict").unwrap();
        let missing_id = SyncOperationId::parse("phase-read-missing").unwrap();
        let store = SqliteLocalStore::open(&path).unwrap();
        let mut write = store.begin_local(&partition).unwrap();
        store
            .enqueue(
                &mut write,
                &partition,
                sync_operation("phase-read-conflict", partition.clone(), "payload"),
            )
            .unwrap();
        assert!(store
            .claim_delivery(
                &mut write,
                &partition,
                &operation_id,
                "phase-conflict-owner",
                100,
                30,
            )
            .unwrap());
        store
            .mark_conflict_claimed(
                &mut write,
                &partition,
                SyncConflict::new(operation_id.clone(), SyncConflictKind::PermissionRevoked),
                "phase-conflict-owner",
                110,
            )
            .unwrap();
        write.commit().unwrap();

        let mut read = store.begin_local(&partition).unwrap();
        assert_eq!(
            store
                .sync_operation_phase(&mut read, &partition, &operation_id)
                .unwrap(),
            Some(SyncOperationPhaseKind::Conflicted {
                kind: SyncConflictKind::PermissionRevoked
            })
        );
        assert_eq!(
            store
                .sync_operation_phase(&mut read, &partition, &missing_id)
                .unwrap(),
            None
        );
        read.commit().unwrap();
        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn durable_phase_read_rejects_a_foreign_scope() {
        let path = database_path();
        let partition = scope("phase-scope-user", "phase-scope-org");
        let foreign = scope("phase-other-user", "phase-scope-org");
        let operation_id = SyncOperationId::parse("phase-scope-op").unwrap();
        let store = SqliteLocalStore::open(&path).unwrap();
        let mut transaction = store.begin_local(&partition).unwrap();
        assert!(matches!(
            store.sync_operation_phase(&mut transaction, &foreign, &operation_id),
            Err(SqliteStorageError::ContextScopeMismatch)
        ));
        transaction.commit().unwrap();
        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn rolled_back_acknowledgement_remains_pending_after_reopening_the_store() {
        let path = database_path();
        let partition = scope("phase-rollback-user", "phase-rollback-org");
        let operation_id = SyncOperationId::parse("phase-rollback-op").unwrap();
        {
            let store = SqliteLocalStore::open(&path).unwrap();
            let mut write = store.begin_local(&partition).unwrap();
            store
                .enqueue(
                    &mut write,
                    &partition,
                    sync_operation("phase-rollback-op", partition.clone(), "payload"),
                )
                .unwrap();
            write.commit().unwrap();

            let mut claim = store.begin_local(&partition).unwrap();
            assert!(store
                .claim_delivery(
                    &mut claim,
                    &partition,
                    &operation_id,
                    "phase-rollback-owner",
                    100,
                    30,
                )
                .unwrap());
            claim.commit().unwrap();

            let mut ambiguous_ack = store.begin_local(&partition).unwrap();
            store
                .acknowledge_claimed(
                    &mut ambiguous_ack,
                    &partition,
                    &operation_id,
                    "phase-rollback-owner",
                    110,
                )
                .unwrap();
            drop(ambiguous_ack);
        }
        let reopened = SqliteLocalStore::open(&path).unwrap();
        let mut read = reopened.begin_local(&partition).unwrap();
        assert_eq!(
            reopened
                .sync_operation_phase(&mut read, &partition, &operation_id)
                .unwrap(),
            Some(SyncOperationPhaseKind::Pending)
        );
        read.commit().unwrap();
        drop(reopened);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn ambiguous_acknowledgement_rollback_preserves_exact_pending_identity_and_digest_after_restart(
    ) {
        let path = database_path();
        let partition = scope("ambiguous-ack-payload-user", "ambiguous-ack-payload-org");
        let operation_id = SyncOperationId::parse("ambiguous-ack-payload-op").unwrap();
        let expected_bytes = b"payload\x2a";
        let expected_digest = SyncPayloadDigest::sha256(expected_bytes);
        {
            let store = SqliteLocalStore::open(&path).unwrap();
            let mut enqueue = store.begin_local(&partition).unwrap();
            store
                .enqueue(
                    &mut enqueue,
                    &partition,
                    versioned_sync_operation(
                        "ambiguous-ack-payload-op",
                        partition.clone(),
                        "payload",
                        0x2a,
                    ),
                )
                .unwrap();
            enqueue.commit().unwrap();

            let mut claim = store.begin_local(&partition).unwrap();
            assert!(store
                .claim_delivery(
                    &mut claim,
                    &partition,
                    &operation_id,
                    "ambiguous-ack-payload-owner",
                    100,
                    30,
                )
                .unwrap());
            claim.commit().unwrap();

            // Simulate an acknowledgement transaction whose commit outcome is
            // unknown to the caller: the transaction is dropped and rolled back.
            let mut ambiguous_ack = store.begin_local(&partition).unwrap();
            store
                .acknowledge_claimed(
                    &mut ambiguous_ack,
                    &partition,
                    &operation_id,
                    "ambiguous-ack-payload-owner",
                    110,
                )
                .unwrap();
            drop(ambiguous_ack);
        }

        let reopened = SqliteLocalStore::open(&path).unwrap();
        let mut read = reopened.begin_local(&partition).unwrap();
        let entries = reopened.pending_entries(&mut read, &partition, 10).unwrap();
        assert_eq!(entries.len(), 1);
        let operation = entries[0].operation();
        assert_eq!(operation.id(), &operation_id);
        assert_eq!(operation.payload(), "payload");
        let metadata = operation.payload_metadata().unwrap();
        assert_eq!(
            metadata.canonical_payload_bytes(),
            Some(&expected_bytes[..])
        );
        assert_eq!(metadata.digest(), &expected_digest);
        assert_eq!(entries[0].delivery_lease_expires_at(), Some(130));
        assert_eq!(
            reopened
                .sync_operation_phase(&mut read, &partition, &operation_id)
                .unwrap(),
            Some(SyncOperationPhaseKind::Pending),
        );
        read.commit().unwrap();

        drop(reopened);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn committed_acknowledgement_with_lost_confirmation_is_not_redelivered_after_restart() {
        let path = database_path();
        let partition = scope("lost-ack-confirm-user", "lost-ack-confirm-org");
        let operation_id = SyncOperationId::parse("lost-ack-confirm-op").unwrap();
        {
            let store = SqliteLocalStore::open(&path).unwrap();
            let mut enqueue = store.begin_local(&partition).unwrap();
            store
                .enqueue(
                    &mut enqueue,
                    &partition,
                    sync_operation("lost-ack-confirm-op", partition.clone(), "payload"),
                )
                .unwrap();
            enqueue.commit().unwrap();

            let mut claim = store.begin_local(&partition).unwrap();
            assert!(store
                .claim_delivery(
                    &mut claim,
                    &partition,
                    &operation_id,
                    "lost-ack-confirm-owner",
                    100,
                    30,
                )
                .unwrap());
            claim.commit().unwrap();

            // The durable commit succeeds, but the worker loses confirmation
            // and must recover from persisted state after restarting.
            let mut acknowledgement = store.begin_local(&partition).unwrap();
            store
                .acknowledge_claimed(
                    &mut acknowledgement,
                    &partition,
                    &operation_id,
                    "lost-ack-confirm-owner",
                    110,
                )
                .unwrap();
            acknowledgement.commit().unwrap();
        }

        let reopened = SqliteLocalStore::open(&path).unwrap();
        let mut recovery = reopened.begin_local(&partition).unwrap();
        assert_eq!(
            reopened
                .sync_operation_phase(&mut recovery, &partition, &operation_id)
                .unwrap(),
            Some(SyncOperationPhaseKind::Acknowledged),
        );
        assert!(
            reopened
                .pending_entries(&mut recovery, &partition, 10)
                .unwrap()
                .is_empty(),
            "an acknowledged operation must not return to the pending delivery queue",
        );
        assert!(
            !reopened
                .claim_delivery(
                    &mut recovery,
                    &partition,
                    &operation_id,
                    "lost-ack-confirm-recovery-owner",
                    120,
                    30,
                )
                .unwrap(),
            "an acknowledged operation must not be claimable again",
        );
        recovery.commit().unwrap();

        drop(reopened);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn sqlite_outbox_round_trips_laboratory_measurement_v2_after_reopening() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let partition = scope("measurement-v2-user", "measurement-v2-org");
        let measurement = cultureops_laboratory::MeasurementRecord::new(
            "measurement-v2-typed-1",
            MeasurementSubject::from_versioned(MeasurementSubjectKind::Sample, "sample:β", 3)
                .unwrap(),
            "temperature",
            24.5,
            "Cel",
            1_800_000_000,
            Some("probe".to_owned()),
            Some("sensor-v2-1".to_owned()),
        )
        .unwrap();
        let canonical_bytes = cultureops_core::canonical_measurement_v2(&measurement).unwrap();
        let operation = cultureops_core::measurement_sync_operation_v2(
            SyncOperationId::parse("operation-v2-typed-measurement-1").unwrap(),
            partition.clone(),
            measurement.clone(),
        )
        .unwrap();

        let queue = super::SqliteLaboratoryMeasurementSyncQueue::new(&store);
        let mut write = store.begin_local(&partition).unwrap();
        assert_eq!(
            queue.enqueue(&mut write, &partition, operation).unwrap(),
            SyncEnqueueOutcome::Queued
        );
        write.commit().unwrap();
        drop(store);

        let reopened = SqliteLocalStore::open(&path).unwrap();
        let reopened_queue = super::SqliteLaboratoryMeasurementSyncQueue::new(&reopened);
        let mut read = reopened.begin_local(&partition).unwrap();
        let pending = reopened_queue.pending(&mut read, &partition, 10).unwrap();

        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].payload(), &measurement);
        assert_eq!(
            pending[0].payload().subject().kind(),
            MeasurementSubjectKind::Sample
        );
        assert_eq!(
            pending[0].payload().subject().reference().as_str(),
            "sample:β"
        );
        assert_eq!(
            pending[0]
                .payload()
                .subject()
                .reference()
                .contract_version(),
            3
        );
        let metadata = pending[0].payload_metadata().unwrap();
        assert_eq!(metadata.schema_version(), 2);
        assert_eq!(
            metadata.canonicalization(),
            cultureops_core::MEASUREMENT_CANONICALIZATION_V2
        );
        assert_eq!(
            metadata.canonical_payload_bytes(),
            Some(canonical_bytes.as_slice())
        );
        assert!(metadata.canonical_bytes_verified());
        read.commit().unwrap();

        drop(reopened);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn sqlite_outbox_accepts_and_reconstructs_typed_measurement_operations() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let partition = scope("measurement-user", "measurement-org");
        let measurement = MeasurementRecord::new(
            MeasurementId::parse("measurement-typed-1").unwrap(),
            ObservationTarget::Culture(CultureId::parse("culture-typed-1").unwrap()),
            "temperature",
            24.5,
            "celsius",
            1_800_000_000,
            Some("probe".to_owned()),
            Some("sensor-typed-1".to_owned()),
        )
        .unwrap();
        let operation = cultureops_core::measurement_sync_operation_v1(
            SyncOperationId::parse("operation-typed-measurement-1").unwrap(),
            partition.clone(),
            measurement.clone(),
        )
        .unwrap();

        let queue = SqliteMeasurementSyncQueue::new(&store);
        let mut write = store.begin_local(&partition).unwrap();
        queue.enqueue(&mut write, &partition, operation).unwrap();
        write.commit().unwrap();

        let reopened = SqliteLocalStore::open(&path).unwrap();
        let reopened_queue = SqliteMeasurementSyncQueue::new(&reopened);
        let mut read = reopened.begin_local(&partition).unwrap();
        let pending = reopened_queue.pending(&mut read, &partition, 10).unwrap();

        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].payload(), &measurement);
        assert_eq!(
            pending[0].payload_metadata().unwrap().canonicalization(),
            cultureops_core::MEASUREMENT_CANONICALIZATION_V1
        );
        assert!(pending[0]
            .payload_metadata()
            .unwrap()
            .canonical_bytes_verified());
        let _ = std::fs::remove_file(path);
    }
}

// The SQLite infrastructure adapter owns the concrete implementation of the
// Application transaction ports. The Application crate itself remains unaware
// of SQLite and depends only on the neutral kernel.
impl cultureops_application::UseCaseTransaction for SqliteTransaction {
    type Error = SqliteStorageError;

    fn commit(self) -> Result<(), Self::Error> {
        ApplicationTransaction::commit(self)
    }
}

impl cultureops_application::UseCaseUnitOfWork for SqliteLocalStore {
    type Error = SqliteStorageError;
    type Transaction = SqliteTransaction;

    fn begin(&self, context: &ApplicationContext) -> Result<Self::Transaction, Self::Error> {
        let scope = LocalStorageScope::from_context(context);
        self.begin_local(&scope)
    }
}

#[cfg(test)]
mod application_unit_of_work_tests {
    use super::*;
    use cultureops_application::{UseCaseTransaction, UseCaseUnitOfWork};
    use cultureops_core::{OrganizationId, RequestId, UserId};
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_DATABASE: AtomicU64 = AtomicU64::new(0);

    fn database_path() -> PathBuf {
        std::env::temp_dir().join(format!(
            "cultureops-sqlite-application-uow-{}-{}.sqlite",
            std::process::id(),
            NEXT_DATABASE.fetch_add(1, Ordering::Relaxed)
        ))
    }

    fn context() -> ApplicationContext {
        ApplicationContext::new(
            UserId::parse("application-uow-user").unwrap(),
            OrganizationId::parse("application-uow-org").unwrap(),
            RequestId::parse("application-uow-request").unwrap(),
        )
    }

    #[test]
    fn application_unit_of_work_commits_sqlite_writes_durably() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();

        let mut transaction = UseCaseUnitOfWork::begin(&store, &context()).unwrap();
        transaction
            .put_record("application-use-case", "committed", "durable")
            .unwrap();
        UseCaseTransaction::commit(transaction).unwrap();

        let scope = LocalStorageScope::from_context(&context());
        let read = store.begin_local(&scope).unwrap();
        assert_eq!(
            read.get_record("application-use-case", "committed")
                .unwrap(),
            Some("durable".to_owned())
        );
        ApplicationTransaction::commit(read).unwrap();

        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn dropping_application_transaction_rolls_back_sqlite_writes() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();

        let mut transaction = UseCaseUnitOfWork::begin(&store, &context()).unwrap();
        transaction
            .put_record("application-use-case", "rolled-back", "not-durable")
            .unwrap();
        drop(transaction);

        let scope = LocalStorageScope::from_context(&context());
        let read = store.begin_local(&scope).unwrap();
        assert_eq!(
            read.get_record("application-use-case", "rolled-back")
                .unwrap(),
            None
        );
        ApplicationTransaction::commit(read).unwrap();

        drop(store);
        let _ = std::fs::remove_file(path);
    }
}

#[cfg(test)]
mod mycology_measurement_use_case_tests {
    use super::*;
    use cultureops_application::{
        execute_authorized_biological_use_case, BiologicalReference, UseCaseAuthorizationPort,
        UseCaseAuthorizationRequest, UseCasePermission,
    };
    use cultureops_application_adapters::MycologyBiologicalReferenceResolver;
    use cultureops_core::{
        ApplicationContext, CultureId, MeasurementId, MeasurementRecord, ObservationTarget,
        OrganizationId, RequestId, UserId,
    };
    use cultureops_mycology::{
        BiologicalCatalog as MycologyBiologicalCatalog, CultureId as MycologyCultureId,
        CultureRecord as MycologyCultureRecord, MaterialReference, MycologyCultureRegister,
        MycologySampleRegister, SampleId, SampleRecord, Species, SpeciesId, Strain, StrainId,
    };
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_DATABASE: AtomicU64 = AtomicU64::new(0);

    fn database_path() -> PathBuf {
        std::env::temp_dir().join(format!(
            "cultureops-mycology-measurement-{}-{}.sqlite",
            std::process::id(),
            NEXT_DATABASE.fetch_add(1, Ordering::Relaxed)
        ))
    }

    fn context() -> ApplicationContext {
        ApplicationContext::new(
            UserId::parse("mycology-use-case-user").unwrap(),
            OrganizationId::parse("mycology-use-case-org").unwrap(),
            RequestId::parse("mycology-use-case-request").unwrap(),
        )
    }

    fn registers() -> (MycologyCultureRegister, MycologySampleRegister) {
        let species_id = SpeciesId::parse("SP-SQLITE-USECASE").unwrap();
        let strain_id = StrainId::parse("ST-SQLITE-USECASE").unwrap();
        let catalog = MycologyBiologicalCatalog::new(
            vec![Species {
                id: species_id.clone(),
                scientific_name: "Pleurotus ostreatus".to_owned(),
            }],
            vec![Strain {
                id: strain_id.clone(),
                species_id,
                designation: "BA-SQLITE-USECASE".to_owned(),
            }],
        )
        .unwrap();
        let cultures = MycologyCultureRegister::new(
            catalog,
            vec![MycologyCultureRecord {
                id: MycologyCultureId::parse("CUL-SQLITE-USECASE").unwrap(),
                strain_id,
                material_id: MaterialReference::new("MAT-OPAQUE-SQLITE").unwrap(),
                parent_id: None,
                generation: 0,
            }],
        )
        .unwrap();
        let samples = MycologySampleRegister::new(
            vec![SampleRecord::new(
                SampleId::parse("SMP-SQLITE-USECASE").unwrap(),
                MycologyCultureId::parse("CUL-SQLITE-USECASE").unwrap(),
                None,
                1_800_000_000,
            )],
            &cultures,
        )
        .unwrap();
        (cultures, samples)
    }

    struct Allow;

    impl UseCaseAuthorizationPort<SqliteTransaction> for Allow {
        type Error = &'static str;

        fn authorize(
            &self,
            _: &mut SqliteTransaction,
            _: &UseCaseAuthorizationRequest,
        ) -> Result<bool, Self::Error> {
            Ok(true)
        }
    }

    struct Deny;

    impl UseCaseAuthorizationPort<SqliteTransaction> for Deny {
        type Error = &'static str;

        fn authorize(
            &self,
            _: &mut SqliteTransaction,
            _: &UseCaseAuthorizationRequest,
        ) -> Result<bool, Self::Error> {
            Ok(false)
        }
    }

    fn authorization_request(context: ApplicationContext) -> UseCaseAuthorizationRequest {
        UseCaseAuthorizationRequest::new(
            context,
            UseCasePermission::Create,
            "measurement",
            "MEAS-SQLITE-USECASE",
        )
        .unwrap()
    }

    fn measurement() -> MeasurementRecord {
        MeasurementRecord::new(
            MeasurementId::parse("MEAS-SQLITE-USECASE").unwrap(),
            ObservationTarget::Culture(CultureId::parse("CUL-SQLITE-USECASE").unwrap()),
            "temperature",
            24.5,
            "Cel",
            1_800_000_000,
            Some("thermometer".to_owned()),
            Some("INC-01".to_owned()),
        )
        .unwrap()
    }

    #[test]
    fn authorized_mycology_culture_measurement_is_committed_to_real_sqlite_history() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let (cultures, samples) = registers();
        let resolver = MycologyBiologicalReferenceResolver::new(&cultures, &samples);
        let context = context();
        let request = authorization_request(context.clone());
        let biological_reference = BiologicalReference::culture("CUL-SQLITE-USECASE").unwrap();
        let expected_measurement = measurement();

        let recorded = execute_authorized_biological_use_case(
            &store,
            &Allow,
            &resolver,
            &request,
            &biological_reference,
            |transaction, resolved| {
                assert_eq!(resolved.reference().as_str(), "CUL-SQLITE-USECASE");
                let record = expected_measurement.clone();
                store
                    .append(transaction, &context, record.clone(), 0)
                    .map_err(|_| "measurement persistence failed")?;
                Ok::<_, &'static str>(record)
            },
        )
        .unwrap();

        assert_eq!(recorded, expected_measurement);

        let target = ObservationTarget::Culture(CultureId::parse("CUL-SQLITE-USECASE").unwrap());
        let mut read = store
            .begin_local(&LocalStorageScope::from_context(&context))
            .unwrap();
        let history = store
            .load_for_target(&mut read, &context, &target)
            .unwrap()
            .unwrap();
        assert_eq!(history.revision(), 1);
        assert_eq!(history.measurements(), &[expected_measurement]);
        ApplicationTransaction::commit(read).unwrap();

        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn denied_mycology_measurement_never_resolves_or_persists_the_biological_reference() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let (cultures, samples) = registers();
        let resolver = MycologyBiologicalReferenceResolver::new(&cultures, &samples);
        let context = context();
        let request = authorization_request(context.clone());
        let biological_reference = BiologicalReference::culture("CUL-DOES-NOT-EXIST").unwrap();

        let result = execute_authorized_biological_use_case(
            &store,
            &Deny,
            &resolver,
            &request,
            &biological_reference,
            |_, _| -> Result<(), &'static str> {
                panic!("denied use case must not execute its operation")
            },
        );

        assert!(matches!(
            result,
            Err(cultureops_application::BiologicalUseCaseExecutionError::Denied)
        ));

        let target = ObservationTarget::Culture(CultureId::parse("CUL-DOES-NOT-EXIST").unwrap());
        let mut read = store
            .begin_local(&LocalStorageScope::from_context(&context))
            .unwrap();
        assert!(store
            .load_for_target(&mut read, &context, &target)
            .unwrap()
            .is_none());
        ApplicationTransaction::commit(read).unwrap();

        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn failed_mycology_measurement_use_case_rolls_back_sqlite_history_append() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let (cultures, samples) = registers();
        let resolver = MycologyBiologicalReferenceResolver::new(&cultures, &samples);
        let context = context();
        let request = authorization_request(context.clone());
        let biological_reference = BiologicalReference::culture("CUL-SQLITE-USECASE").unwrap();
        let record = measurement();

        let result = execute_authorized_biological_use_case(
            &store,
            &Allow,
            &resolver,
            &request,
            &biological_reference,
            |transaction, _| {
                store
                    .append(transaction, &context, record.clone(), 0)
                    .map_err(|_| "measurement persistence failed")?;
                Err::<(), _>("operation failed after append")
            },
        );

        assert!(matches!(
            result,
            Err(
                cultureops_application::BiologicalUseCaseExecutionError::Operation(
                    "operation failed after append"
                )
            )
        ));

        let target = ObservationTarget::Culture(CultureId::parse("CUL-SQLITE-USECASE").unwrap());
        let mut read = store
            .begin_local(&LocalStorageScope::from_context(&context))
            .unwrap();
        assert!(store
            .load_for_target(&mut read, &context, &target)
            .unwrap()
            .is_none());
        ApplicationTransaction::commit(read).unwrap();

        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn empty_stock_fulfillment_revision_reloads_as_a_validated_snapshot() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let catalog = MaterialRegister::new(Vec::new()).unwrap();
        let transaction = store
            .begin_local(&LocalStorageScope::from_context(&ApplicationContext::new(
                UserId::parse("stock-user").unwrap(),
                OrganizationId::parse("stock-org").unwrap(),
                RequestId::parse("stock-request").unwrap(),
            )))
            .unwrap();
        transaction
            .connection
            .execute(
                "INSERT INTO stock_fulfillment_revisions (user_id, organization_id, revision)
             VALUES (?1, ?2, 0)",
                params!["stock-user", "stock-org"],
            )
            .unwrap();

        let snapshot = transaction
            .load_stock_fulfillment(&catalog)
            .unwrap()
            .unwrap();

        assert_eq!(snapshot.revision(), 0);
        assert!(snapshot.ledger().stock().movements().is_empty());
        assert!(snapshot.ledger().reservations().events().is_empty());
        assert!(snapshot.ledger().allocations().events().is_empty());
        assert!(snapshot.ledger().fulfillment().links().is_empty());

        transaction.commit().unwrap();
        drop(store);
        let _ = std::fs::remove_file(path);
    }
}

#[cfg(test)]
mod stock_fulfillment_sqlite_port_tests {
    use super::*;
    use cultureops_core::{
        ApplicationContext, MaterialLotId as CoreMaterialLotId, OrganizationId, RequestId,
        StockFulfillmentAppend, StockFulfillmentPort, StockMovement, StockMovementId,
        StockMovementKind, UserId,
    };
    use cultureops_laboratory::{Material, MaterialCategory};

    fn satellite_evidence(
        scene_id: &str,
        asset_keys: &[&str],
    ) -> cultureops_green_tech::SatelliteSceneEvidence {
        let scene = cultureops_green_tech::SatelliteScene::new(
            scene_id,
            cultureops_green_tech::EnvironmentalProvider::CopernicusSentinel2,
            "sentinel-2-l2a",
            1,
            None,
            [-1.0, -1.0, 1.0, 1.0],
            format!("https://example.com/stac/items/{scene_id}"),
        )
        .unwrap();
        let assets = asset_keys
            .iter()
            .map(|key| {
                cultureops_green_tech::SatelliteAssetDescriptor::new(
                    *key,
                    Some("image/tiff".to_owned()),
                    vec!["data".to_owned()],
                )
                .unwrap()
            })
            .collect();
        cultureops_green_tech::SatelliteSceneEvidence::new(scene, assets).unwrap()
    }

    fn context() -> ApplicationContext {
        ApplicationContext::new(
            UserId::parse("stock-port-user").unwrap(),
            OrganizationId::parse("stock-port-org").unwrap(),
            RequestId::parse("stock-port-request").unwrap(),
        )
    }

    #[test]
    fn stock_port_atomically_appends_and_reloads_a_valid_movement() {
        let path = std::env::temp_dir().join(format!(
            "cultureops-stock-port-{}.sqlite",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&path);
        let store = SqliteLocalStore::open(&path).unwrap();
        let catalog = MaterialRegister::new(vec![Material::new(
            "MAT-STOCK-PORT",
            "Agar",
            MaterialCategory::CultureMedium,
        )
        .unwrap()])
        .unwrap();
        let lot = MaterialLot::new(
            "LOT-STOCK-PORT",
            "MAT-STOCK-PORT",
            "BATCH-STOCK-PORT",
            100,
            None,
            10.0,
            "kg",
        )
        .unwrap();
        let context = context();
        let scope = LocalStorageScope::from_context(&context);
        let mut setup = store.begin_local(&scope).unwrap();
        setup.put_material_lot(&lot).unwrap();
        setup.commit().unwrap();

        let port = SqliteStockFulfillmentPort::new(&catalog);
        let movement = StockMovement::new(
            StockMovementId::parse("MOV-STOCK-PORT").unwrap(),
            CoreMaterialLotId::parse("LOT-STOCK-PORT").unwrap(),
            StockMovementKind::Adjustment,
            5.0,
            110,
            Some("opening balance".to_owned()),
        )
        .unwrap();
        let changes =
            StockFulfillmentAppend::new(vec![movement], Vec::new(), Vec::new(), Vec::new())
                .unwrap();

        let mut transaction = store.begin_local(&scope).unwrap();
        assert_eq!(
            port.append(&mut transaction, &context, changes, 0).unwrap(),
            1
        );
        transaction.commit().unwrap();

        let mut read = store.begin_local(&scope).unwrap();
        let snapshot = port.load(&mut read, &context).unwrap().unwrap();
        assert_eq!(snapshot.revision(), 1);
        assert_eq!(snapshot.ledger().stock().movements().len(), 1);
        assert_eq!(
            snapshot.ledger().stock().movements()[0].id().as_str(),
            "MOV-STOCK-PORT"
        );
        read.commit().unwrap();
        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn stock_port_rejects_a_stale_revision_without_advancing_the_ledger() {
        let path = std::env::temp_dir().join(format!(
            "cultureops-stock-stale-{}.sqlite",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&path);
        let store = SqliteLocalStore::open(&path).unwrap();
        let catalog = MaterialRegister::new(vec![Material::new(
            "MAT-STOCK-STALE",
            "Agar",
            MaterialCategory::CultureMedium,
        )
        .unwrap()])
        .unwrap();
        let lot = MaterialLot::new(
            "LOT-STOCK-STALE",
            "MAT-STOCK-STALE",
            "BATCH-STOCK-STALE",
            100,
            None,
            10.0,
            "kg",
        )
        .unwrap();
        let context = context();
        let scope = LocalStorageScope::from_context(&context);
        let mut setup = store.begin_local(&scope).unwrap();
        setup.put_material_lot(&lot).unwrap();
        setup.commit().unwrap();
        let port = SqliteStockFulfillmentPort::new(&catalog);
        let movement = StockMovement::new(
            StockMovementId::parse("MOV-STOCK-STALE").unwrap(),
            CoreMaterialLotId::parse("LOT-STOCK-STALE").unwrap(),
            StockMovementKind::Adjustment,
            5.0,
            110,
            Some("stale revision fixture".to_owned()),
        )
        .unwrap();
        let changes =
            StockFulfillmentAppend::new(vec![movement], Vec::new(), Vec::new(), Vec::new())
                .unwrap();
        let mut append = store.begin_local(&scope).unwrap();
        port.append(&mut append, &context, changes, 0).unwrap();
        append.commit().unwrap();

        let mut stale = store.begin_local(&scope).unwrap();
        let duplicate = StockMovement::new(
            StockMovementId::parse("MOV-STOCK-STALE-2").unwrap(),
            CoreMaterialLotId::parse("LOT-STOCK-STALE").unwrap(),
            StockMovementKind::Adjustment,
            2.0,
            120,
            Some("stale append fixture".to_owned()),
        )
        .unwrap();
        let stale_changes =
            StockFulfillmentAppend::new(vec![duplicate], Vec::new(), Vec::new(), Vec::new())
                .unwrap();
        assert!(matches!(
            port.append(&mut stale, &context, stale_changes, 0),
            Err(SqliteStorageError::RevisionConflict {
                expected: 0,
                actual: 1
            })
        ));
        stale.commit().unwrap();

        let mut read = store.begin_local(&scope).unwrap();
        let snapshot = port.load(&mut read, &context).unwrap().unwrap();
        assert_eq!(snapshot.revision(), 1);
        assert_eq!(snapshot.ledger().stock().movements().len(), 1);
        read.commit().unwrap();
        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn stock_port_invalid_append_leaves_all_streams_and_revision_unchanged() {
        let path = std::env::temp_dir().join(format!(
            "cultureops-stock-invalid-{}.sqlite",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&path);
        let store = SqliteLocalStore::open(&path).unwrap();
        let catalog = MaterialRegister::new(vec![Material::new(
            "MAT-STOCK-INVALID",
            "Agar",
            MaterialCategory::CultureMedium,
        )
        .unwrap()])
        .unwrap();
        let lot = MaterialLot::new(
            "LOT-STOCK-INVALID",
            "MAT-STOCK-INVALID",
            "BATCH-STOCK-INVALID",
            100,
            None,
            10.0,
            "kg",
        )
        .unwrap();
        let context = context();
        let scope = LocalStorageScope::from_context(&context);
        let mut setup = store.begin_local(&scope).unwrap();
        setup.put_material_lot(&lot).unwrap();
        setup.commit().unwrap();

        let port = SqliteStockFulfillmentPort::new(&catalog);
        let opening = StockMovement::new(
            StockMovementId::parse("MOV-STOCK-INVALID-OPEN").unwrap(),
            CoreMaterialLotId::parse("LOT-STOCK-INVALID").unwrap(),
            StockMovementKind::Adjustment,
            5.0,
            110,
            Some("opening adjustment".to_owned()),
        )
        .unwrap();
        let initial =
            StockFulfillmentAppend::new(vec![opening], Vec::new(), Vec::new(), Vec::new()).unwrap();
        let mut append = store.begin_local(&scope).unwrap();
        port.append(&mut append, &context, initial, 0).unwrap();
        append.commit().unwrap();

        let overdraw = StockMovement::new(
            StockMovementId::parse("MOV-STOCK-INVALID-OVERDRAW").unwrap(),
            CoreMaterialLotId::parse("LOT-STOCK-INVALID").unwrap(),
            StockMovementKind::Consumed,
            -16.0,
            120,
            Some("invalid overdraw".to_owned()),
        )
        .unwrap();
        let invalid =
            StockFulfillmentAppend::new(vec![overdraw], Vec::new(), Vec::new(), Vec::new())
                .unwrap();
        let mut rejected = store.begin_local(&scope).unwrap();
        assert!(matches!(
            port.append(&mut rejected, &context, invalid, 1),
            Err(SqliteStorageError::InvalidStockFulfillmentAppend)
        ));
        rejected.commit().unwrap();

        let mut read = store.begin_local(&scope).unwrap();
        let snapshot = port.load(&mut read, &context).unwrap().unwrap();
        assert_eq!(snapshot.revision(), 1);
        assert_eq!(snapshot.ledger().stock().movements().len(), 1);
        assert!(snapshot.ledger().reservations().events().is_empty());
        assert!(snapshot.ledger().allocations().events().is_empty());
        assert!(snapshot.ledger().fulfillment().links().is_empty());
        read.commit().unwrap();

        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn stock_port_rolls_back_inserted_movements_when_revision_write_fails() {
        let path = std::env::temp_dir().join(format!(
            "cultureops-stock-savepoint-{}.sqlite",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&path);
        let store = SqliteLocalStore::open(&path).unwrap();
        let catalog = MaterialRegister::new(vec![Material::new(
            "MAT-STOCK-SAVEPOINT",
            "Agar",
            MaterialCategory::CultureMedium,
        )
        .unwrap()])
        .unwrap();
        let lot = MaterialLot::new(
            "LOT-STOCK-SAVEPOINT",
            "MAT-STOCK-SAVEPOINT",
            "BATCH-STOCK-SAVEPOINT",
            100,
            None,
            10.0,
            "kg",
        )
        .unwrap();
        let context = context();
        let scope = LocalStorageScope::from_context(&context);
        let mut setup = store.begin_local(&scope).unwrap();
        setup.put_material_lot(&lot).unwrap();
        setup.commit().unwrap();

        let port = SqliteStockFulfillmentPort::new(&catalog);
        let opening = StockMovement::new(
            StockMovementId::parse("MOV-STOCK-SAVEPOINT-OPEN").unwrap(),
            CoreMaterialLotId::parse("LOT-STOCK-SAVEPOINT").unwrap(),
            StockMovementKind::Adjustment,
            5.0,
            110,
            Some("opening balance".to_owned()),
        )
        .unwrap();
        let initial =
            StockFulfillmentAppend::new(vec![opening], Vec::new(), Vec::new(), Vec::new()).unwrap();
        let mut append = store.begin_local(&scope).unwrap();
        port.append(&mut append, &context, initial, 0).unwrap();
        append.commit().unwrap();

        let trigger = store.begin_local(&scope).unwrap();
        trigger
            .connection
            .execute_batch(
                "CREATE TRIGGER fail_stock_revision_update
                 BEFORE UPDATE ON stock_fulfillment_revisions
                 BEGIN
                     SELECT RAISE(ABORT, 'forced revision write failure');
                 END;",
            )
            .unwrap();
        trigger.commit().unwrap();

        let movement = StockMovement::new(
            StockMovementId::parse("MOV-STOCK-SAVEPOINT-SECOND").unwrap(),
            CoreMaterialLotId::parse("LOT-STOCK-SAVEPOINT").unwrap(),
            StockMovementKind::Adjustment,
            1.0,
            120,
            Some("second adjustment".to_owned()),
        )
        .unwrap();
        let changes =
            StockFulfillmentAppend::new(vec![movement], Vec::new(), Vec::new(), Vec::new())
                .unwrap();
        let mut rejected = store.begin_local(&scope).unwrap();
        assert!(matches!(
            port.append(&mut rejected, &context, changes, 1),
            Err(SqliteStorageError::Sqlite(_))
        ));
        rejected.commit().unwrap();

        let mut read = store.begin_local(&scope).unwrap();
        let snapshot = port.load(&mut read, &context).unwrap().unwrap();
        assert_eq!(snapshot.revision(), 1);
        assert_eq!(snapshot.ledger().stock().movements().len(), 1);
        assert_eq!(
            snapshot.ledger().stock().movements()[0].id().as_str(),
            "MOV-STOCK-SAVEPOINT-OPEN"
        );
        read.commit().unwrap();

        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn stock_port_keeps_ledgers_isolated_between_user_organization_scopes() {
        let path = std::env::temp_dir().join(format!(
            "cultureops-stock-scope-isolation-{}.sqlite",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&path);
        let store = SqliteLocalStore::open(&path).unwrap();
        let owner = context();
        let foreign = ApplicationContext::new(
            UserId::parse("stock-isolation-user").unwrap(),
            OrganizationId::parse("stock-isolation-org").unwrap(),
            RequestId::parse("stock-isolation-request").unwrap(),
        );
        let owner_scope = LocalStorageScope::from_context(&owner);
        let foreign_scope = LocalStorageScope::from_context(&foreign);
        let catalog = MaterialRegister::new(vec![Material::new(
            "MAT-STOCK-SCOPE",
            "Agar",
            MaterialCategory::CultureMedium,
        )
        .unwrap()])
        .unwrap();
        let lot = MaterialLot::new(
            "LOT-STOCK-SCOPE",
            "MAT-STOCK-SCOPE",
            "BATCH-STOCK-SCOPE",
            100,
            None,
            10.0,
            "kg",
        )
        .unwrap();

        let mut owner_setup = store.begin_local(&owner_scope).unwrap();
        owner_setup.put_material_lot(&lot).unwrap();
        owner_setup.commit().unwrap();
        let mut foreign_setup = store.begin_local(&foreign_scope).unwrap();
        foreign_setup.put_material_lot(&lot).unwrap();
        foreign_setup.commit().unwrap();

        let port = SqliteStockFulfillmentPort::new(&catalog);
        let owner_movement = StockMovement::new(
            StockMovementId::parse("MOV-STOCK-SCOPE-OWNER").unwrap(),
            CoreMaterialLotId::parse("LOT-STOCK-SCOPE").unwrap(),
            StockMovementKind::Adjustment,
            3.0,
            110,
            Some("owner scoped movement".to_owned()),
        )
        .unwrap();
        let owner_changes =
            StockFulfillmentAppend::new(vec![owner_movement], Vec::new(), Vec::new(), Vec::new())
                .unwrap();
        let mut owner_append = store.begin_local(&owner_scope).unwrap();
        assert_eq!(
            port.append(&mut owner_append, &owner, owner_changes, 0)
                .unwrap(),
            1
        );
        owner_append.commit().unwrap();

        let mut foreign_read = store.begin_local(&foreign_scope).unwrap();
        assert!(port.load(&mut foreign_read, &foreign).unwrap().is_none());
        let foreign_movement = StockMovement::new(
            StockMovementId::parse("MOV-STOCK-SCOPE-FOREIGN").unwrap(),
            CoreMaterialLotId::parse("LOT-STOCK-SCOPE").unwrap(),
            StockMovementKind::Adjustment,
            2.0,
            120,
            Some("foreign scoped movement".to_owned()),
        )
        .unwrap();
        let foreign_changes =
            StockFulfillmentAppend::new(vec![foreign_movement], Vec::new(), Vec::new(), Vec::new())
                .unwrap();
        assert_eq!(
            port.append(&mut foreign_read, &foreign, foreign_changes, 0)
                .unwrap(),
            1
        );
        foreign_read.commit().unwrap();

        let mut owner_read = store.begin_local(&owner_scope).unwrap();
        let owner_snapshot = port.load(&mut owner_read, &owner).unwrap().unwrap();
        assert_eq!(owner_snapshot.revision(), 1);
        assert_eq!(owner_snapshot.ledger().stock().movements().len(), 1);
        assert_eq!(
            owner_snapshot.ledger().stock().movements()[0].id().as_str(),
            "MOV-STOCK-SCOPE-OWNER"
        );
        owner_read.commit().unwrap();

        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn stock_port_rejects_a_context_outside_the_transaction_scope() {
        let path = std::env::temp_dir().join(format!(
            "cultureops-stock-context-{}.sqlite",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&path);
        let store = SqliteLocalStore::open(&path).unwrap();
        let catalog = MaterialRegister::new(vec![Material::new(
            "MAT-STOCK-CONTEXT",
            "Agar",
            MaterialCategory::CultureMedium,
        )
        .unwrap()])
        .unwrap();
        let owner = context();
        let foreign = ApplicationContext::new(
            UserId::parse("stock-port-other-user").unwrap(),
            OrganizationId::parse("stock-port-other-org").unwrap(),
            RequestId::parse("stock-port-other-request").unwrap(),
        );
        let scope = LocalStorageScope::from_context(&owner);
        let mut transaction = store.begin_local(&scope).unwrap();
        let port = SqliteStockFulfillmentPort::new(&catalog);
        assert!(matches!(
            port.load(&mut transaction, &foreign),
            Err(SqliteStorageError::ContextScopeMismatch)
        ));
        transaction.commit().unwrap();
        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn stock_port_reloads_lots_and_ledger_after_reopening_the_database() {
        let path = std::env::temp_dir().join(format!(
            "cultureops-stock-reopen-{}.sqlite",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&path);
        let context = context();
        let scope = LocalStorageScope::from_context(&context);
        let catalog = MaterialRegister::new(vec![Material::new(
            "MAT-STOCK-REOPEN",
            "Agar",
            MaterialCategory::CultureMedium,
        )
        .unwrap()])
        .unwrap();
        let lot = MaterialLot::new(
            "LOT-STOCK-REOPEN",
            "MAT-STOCK-REOPEN",
            "BATCH-STOCK-REOPEN",
            100,
            None,
            10.0,
            "kg",
        )
        .unwrap();

        {
            let store = SqliteLocalStore::open(&path).unwrap();
            let mut setup = store.begin_local(&scope).unwrap();
            setup.put_material_lot(&lot).unwrap();
            setup.commit().unwrap();

            let movement = StockMovement::new(
                StockMovementId::parse("MOV-STOCK-REOPEN").unwrap(),
                CoreMaterialLotId::parse("LOT-STOCK-REOPEN").unwrap(),
                StockMovementKind::Adjustment,
                4.0,
                110,
                Some("persisted opening balance".to_owned()),
            )
            .unwrap();
            let changes =
                StockFulfillmentAppend::new(vec![movement], Vec::new(), Vec::new(), Vec::new())
                    .unwrap();
            let mut append = store.begin_local(&scope).unwrap();
            let port = SqliteStockFulfillmentPort::new(&catalog);
            assert_eq!(port.append(&mut append, &context, changes, 0).unwrap(), 1);
            append.commit().unwrap();
        }

        let reopened = SqliteLocalStore::open(&path).unwrap();
        let mut read = reopened.begin_local(&scope).unwrap();
        let port = SqliteStockFulfillmentPort::new(&catalog);
        let snapshot = port.load(&mut read, &context).unwrap().unwrap();
        assert_eq!(snapshot.revision(), 1);
        assert_eq!(snapshot.ledger().stock().movements().len(), 1);
        assert_eq!(
            snapshot.ledger().stock().movements()[0].id().as_str(),
            "MOV-STOCK-REOPEN"
        );
        let lots = read.load_material_lots(&catalog).unwrap();
        assert_eq!(lots.lots().len(), 1);
        assert_eq!(lots.lots()[0].id().as_str(), "LOT-STOCK-REOPEN");
        read.commit().unwrap();

        drop(reopened);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn stock_port_rejects_a_stale_revision_across_independent_store_handles() {
        let path = std::env::temp_dir().join(format!(
            "cultureops-stock-two-handles-{}.sqlite",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&path);
        let context = context();
        let scope = LocalStorageScope::from_context(&context);
        let catalog = MaterialRegister::new(vec![Material::new(
            "MAT-STOCK-TWO-HANDLES",
            "Agar",
            MaterialCategory::CultureMedium,
        )
        .unwrap()])
        .unwrap();
        let lot = MaterialLot::new(
            "LOT-STOCK-TWO-HANDLES",
            "MAT-STOCK-TWO-HANDLES",
            "BATCH-STOCK-TWO-HANDLES",
            100,
            None,
            10.0,
            "kg",
        )
        .unwrap();

        let first_store = SqliteLocalStore::open(&path).unwrap();
        let second_store = SqliteLocalStore::open(&path).unwrap();
        let mut setup = first_store.begin_local(&scope).unwrap();
        setup.put_material_lot(&lot).unwrap();
        setup.commit().unwrap();

        let first_port = SqliteStockFulfillmentPort::new(&catalog);
        let first_movement = StockMovement::new(
            StockMovementId::parse("MOV-STOCK-TWO-HANDLES-FIRST").unwrap(),
            CoreMaterialLotId::parse("LOT-STOCK-TWO-HANDLES").unwrap(),
            StockMovementKind::Adjustment,
            3.0,
            110,
            Some("first store handle append".to_owned()),
        )
        .unwrap();
        let first_changes =
            StockFulfillmentAppend::new(vec![first_movement], Vec::new(), Vec::new(), Vec::new())
                .unwrap();
        let mut first_write = first_store.begin_local(&scope).unwrap();
        assert_eq!(
            first_port
                .append(&mut first_write, &context, first_changes, 0)
                .unwrap(),
            1
        );
        first_write.commit().unwrap();

        let second_port = SqliteStockFulfillmentPort::new(&catalog);
        let stale_movement = StockMovement::new(
            StockMovementId::parse("MOV-STOCK-TWO-HANDLES-STALE").unwrap(),
            CoreMaterialLotId::parse("LOT-STOCK-TWO-HANDLES").unwrap(),
            StockMovementKind::Adjustment,
            2.0,
            120,
            Some("stale second store handle append".to_owned()),
        )
        .unwrap();
        let stale_changes =
            StockFulfillmentAppend::new(vec![stale_movement], Vec::new(), Vec::new(), Vec::new())
                .unwrap();
        let mut second_write = second_store.begin_local(&scope).unwrap();
        assert!(matches!(
            second_port.append(&mut second_write, &context, stale_changes, 0),
            Err(SqliteStorageError::RevisionConflict {
                expected: 0,
                actual: 1
            })
        ));
        second_write.commit().unwrap();

        let mut read = second_store.begin_local(&scope).unwrap();
        let snapshot = second_port.load(&mut read, &context).unwrap().unwrap();
        assert_eq!(snapshot.revision(), 1);
        assert_eq!(snapshot.ledger().stock().movements().len(), 1);
        assert_eq!(
            snapshot.ledger().stock().movements()[0].id().as_str(),
            "MOV-STOCK-TWO-HANDLES-FIRST"
        );
        read.commit().unwrap();

        drop(second_store);
        drop(first_store);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn concurrent_stock_appends_from_two_threads_serialize_on_revision() {
        use std::sync::{Arc, Barrier};
        use std::thread;

        let path = std::env::temp_dir().join(format!(
            "cultureops-stock-concurrent-{}.sqlite",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&path);
        let app_context = context();
        let scope = LocalStorageScope::from_context(&app_context);
        let catalog = MaterialRegister::new(vec![Material::new(
            "MAT-STOCK-CONCURRENT",
            "Agar",
            MaterialCategory::CultureMedium,
        )
        .unwrap()])
        .unwrap();
        let lot = MaterialLot::new(
            "LOT-STOCK-CONCURRENT",
            "MAT-STOCK-CONCURRENT",
            "BATCH-STOCK-CONCURRENT",
            100,
            None,
            10.0,
            "kg",
        )
        .unwrap();
        let setup_store = SqliteLocalStore::open(&path).unwrap();
        let mut setup = setup_store.begin_local(&scope).unwrap();
        setup.put_material_lot(&lot).unwrap();
        setup.commit().unwrap();
        drop(setup_store);

        let start = Arc::new(Barrier::new(2));
        let first_path = path.clone();
        let first_start = Arc::clone(&start);
        let first = thread::spawn(move || {
            let store = SqliteLocalStore::open(&first_path).unwrap();
            let app_context = context();
            let scope = LocalStorageScope::from_context(&app_context);
            let catalog = MaterialRegister::new(vec![Material::new(
                "MAT-STOCK-CONCURRENT",
                "Agar",
                MaterialCategory::CultureMedium,
            )
            .unwrap()])
            .unwrap();
            let port = SqliteStockFulfillmentPort::new(&catalog);
            let movement = StockMovement::new(
                StockMovementId::parse("MOV-STOCK-CONCURRENT-FIRST").unwrap(),
                CoreMaterialLotId::parse("LOT-STOCK-CONCURRENT").unwrap(),
                StockMovementKind::Adjustment,
                1.0,
                110,
                Some("first concurrent append".to_owned()),
            )
            .unwrap();
            let changes =
                StockFulfillmentAppend::new(vec![movement], Vec::new(), Vec::new(), Vec::new())
                    .unwrap();
            first_start.wait();
            let mut transaction = store.begin_local(&scope).unwrap();
            let outcome = port.append(&mut transaction, &app_context, changes, 0);
            match outcome {
                Ok(revision) => {
                    transaction.commit().unwrap();
                    Ok(revision)
                }
                Err(SqliteStorageError::RevisionConflict {
                    expected: 0,
                    actual: 1,
                }) => {
                    transaction.commit().unwrap();
                    Err((0, 1))
                }
                Err(error) => panic!("unexpected concurrent append error: {error:?}"),
            }
        });

        let second_path = path.clone();
        let second_start = Arc::clone(&start);
        let second = thread::spawn(move || {
            let store = SqliteLocalStore::open(&second_path).unwrap();
            let app_context = context();
            let scope = LocalStorageScope::from_context(&app_context);
            let catalog = MaterialRegister::new(vec![Material::new(
                "MAT-STOCK-CONCURRENT",
                "Agar",
                MaterialCategory::CultureMedium,
            )
            .unwrap()])
            .unwrap();
            let port = SqliteStockFulfillmentPort::new(&catalog);
            let movement = StockMovement::new(
                StockMovementId::parse("MOV-STOCK-CONCURRENT-SECOND").unwrap(),
                CoreMaterialLotId::parse("LOT-STOCK-CONCURRENT").unwrap(),
                StockMovementKind::Adjustment,
                2.0,
                120,
                Some("second concurrent append".to_owned()),
            )
            .unwrap();
            let changes =
                StockFulfillmentAppend::new(vec![movement], Vec::new(), Vec::new(), Vec::new())
                    .unwrap();
            second_start.wait();
            let mut transaction = store.begin_local(&scope).unwrap();
            let outcome = port.append(&mut transaction, &app_context, changes, 0);
            match outcome {
                Ok(revision) => {
                    transaction.commit().unwrap();
                    Ok(revision)
                }
                Err(SqliteStorageError::RevisionConflict {
                    expected: 0,
                    actual: 1,
                }) => {
                    transaction.commit().unwrap();
                    Err((0, 1))
                }
                Err(error) => panic!("unexpected concurrent append error: {error:?}"),
            }
        });

        let first_outcome = first.join().unwrap();
        let second_outcome = second.join().unwrap();
        assert_eq!(
            [first_outcome.is_ok(), second_outcome.is_ok()]
                .into_iter()
                .filter(|succeeded| *succeeded)
                .count(),
            1
        );
        assert!(
            matches!(first_outcome, Ok(1)) && matches!(second_outcome, Err((0, 1)))
                || matches!(second_outcome, Ok(1)) && matches!(first_outcome, Err((0, 1)))
        );

        let verify_store = SqliteLocalStore::open(&path).unwrap();
        let mut read = verify_store.begin_local(&scope).unwrap();
        let port = SqliteStockFulfillmentPort::new(&catalog);
        let snapshot = port.load(&mut read, &app_context).unwrap().unwrap();
        assert_eq!(snapshot.revision(), 1);
        assert_eq!(snapshot.ledger().stock().movements().len(), 1);
        assert!(snapshot.ledger().stock().movements()[0]
            .id()
            .as_str()
            .starts_with("MOV-STOCK-CONCURRENT-"));
        read.commit().unwrap();

        drop(verify_store);
        let _ = std::fs::remove_file(path);
    }
    #[test]
    fn satellite_blob_references_survive_reopen_and_remain_scope_partitioned() {
        let path = std::env::temp_dir().join(format!(
            "cultureops-satellite-reference-{}.sqlite",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&path);
        let context = context();
        let scope = LocalStorageScope::from_context(&context);
        let store = SqliteLocalStore::open(&path).unwrap();

        let mut write = store.begin_local(&scope).unwrap();
        write
            .put_satellite_scene_evidence(&satellite_evidence("sentinel-scene-42", &["B04"]))
            .unwrap();
        write
            .put_satellite_asset_reference(
                "sentinel-scene-42",
                "B04",
                "d66c913eea2a6da7ac575b61cb0710f06e2d53a2842d3dcb052d9bf6e5cfbb3b",
                17,
            )
            .unwrap();
        write.commit().unwrap();
        drop(store);

        let reopened = SqliteLocalStore::open(&path).unwrap();
        let read = reopened.begin_local(&scope).unwrap();
        let reference = read
            .load_satellite_asset_reference("sentinel-scene-42", "B04")
            .unwrap()
            .unwrap();
        assert_eq!(reference.scene_id(), "sentinel-scene-42");
        assert_eq!(reference.asset_key(), "B04");
        assert_eq!(
            reference.sha256(),
            "d66c913eea2a6da7ac575b61cb0710f06e2d53a2842d3dcb052d9bf6e5cfbb3b"
        );
        assert_eq!(reference.size_bytes(), 17);
        read.commit().unwrap();

        let other_context = ApplicationContext::new(
            UserId::parse("another-user").unwrap(),
            OrganizationId::parse("another-org").unwrap(),
            RequestId::parse("another-request").unwrap(),
        );
        let other_scope = LocalStorageScope::from_context(&other_context);
        let isolated = reopened.begin_local(&other_scope).unwrap();
        assert!(isolated
            .load_satellite_asset_reference("sentinel-scene-42", "B04")
            .unwrap()
            .is_none());
        isolated.commit().unwrap();

        drop(reopened);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn satellite_blob_and_sqlite_reference_round_trip_together() {
        use std::io::{Cursor, Read};

        let database = std::env::temp_dir().join(format!(
            "cultureops-satellite-roundtrip-db-{}.sqlite",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&database);
        let blob_root = std::env::temp_dir().join(format!(
            "cultureops-satellite-roundtrip-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&blob_root);

        let blob_store =
            cultureops_storage_filesystem::FilesystemBlobStore::open(&blob_root, 1024).unwrap();
        let stored = blob_store
            .put(Cursor::new(b"real satellite bytes"))
            .unwrap();

        let scope = LocalStorageScope::from_context(&context());
        let sqlite = SqliteLocalStore::open(&database).unwrap();
        let mut write = sqlite.begin_local(&scope).unwrap();
        write
            .put_satellite_scene_evidence(&satellite_evidence("sentinel-scene-roundtrip", &["B08"]))
            .unwrap();
        write
            .put_satellite_asset_reference(
                "sentinel-scene-roundtrip",
                "B08",
                stored.id.as_str(),
                stored.size_bytes,
            )
            .unwrap();
        write.commit().unwrap();
        drop(sqlite);
        drop(blob_store);

        let reopened_sqlite = SqliteLocalStore::open(&database).unwrap();
        let read = reopened_sqlite.begin_local(&scope).unwrap();
        let reference = read
            .load_satellite_asset_reference("sentinel-scene-roundtrip", "B08")
            .unwrap()
            .unwrap();
        read.commit().unwrap();

        let reopened_blobs =
            cultureops_storage_filesystem::FilesystemBlobStore::open(&blob_root, 1024).unwrap();
        let blob_id = cultureops_storage_filesystem::BlobId::parse(reference.sha256()).unwrap();
        let (metadata, mut file) = reopened_blobs.open_verified(&blob_id).unwrap();
        assert_eq!(metadata.size_bytes, reference.size_bytes());
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes).unwrap();
        assert_eq!(bytes, b"real satellite bytes");

        drop(reopened_blobs);
        drop(reopened_sqlite);
        let _ = std::fs::remove_file(database);
        let _ = std::fs::remove_dir_all(blob_root);
    }

    #[test]
    fn satellite_blob_reference_rejects_invalid_digest_and_duplicate_identity() {
        let path = std::env::temp_dir().join(format!(
            "cultureops-satellite-invalid-reference-{}.sqlite",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&path);
        let store = SqliteLocalStore::open(&path).unwrap();
        let scope = LocalStorageScope::from_context(&context());
        let mut write = store.begin_local(&scope).unwrap();
        write
            .put_satellite_scene_evidence(&satellite_evidence("scene-1", &["B04"]))
            .unwrap();

        assert!(matches!(
            write.put_satellite_asset_reference("scene-1", "B04", "NOT-A-DIGEST", 10),
            Err(SqliteStorageError::InvalidSatelliteAssetReference)
        ));
        write
            .put_satellite_asset_reference(
                "scene-1",
                "B04",
                "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
                10,
            )
            .unwrap();
        assert!(matches!(
            write.put_satellite_asset_reference(
                "scene-1",
                "B04",
                "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
                11,
            ),
            Err(SqliteStorageError::Sqlite(_))
        ));
        write.commit().unwrap();

        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn satellite_blob_references_list_by_scene_in_asset_key_order_and_scope() {
        let path = std::env::temp_dir().join(format!(
            "cultureops-satellite-list-reference-{}.sqlite",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&path);
        let store = SqliteLocalStore::open(&path).unwrap();
        let context = context();
        let scope = LocalStorageScope::from_context(&context);
        let mut write = store.begin_local(&scope).unwrap();
        write
            .put_satellite_scene_evidence(&satellite_evidence("scene-list", &["B02", "B04", "B08"]))
            .unwrap();
        write
            .put_satellite_scene_evidence(&satellite_evidence("scene-other", &["B11"]))
            .unwrap();

        for (key, digest) in [
            (
                "B08",
                "8888888888888888888888888888888888888888888888888888888888888888",
            ),
            (
                "B02",
                "2222222222222222222222222222222222222222222222222222222222222222",
            ),
            (
                "B04",
                "4444444444444444444444444444444444444444444444444444444444444444",
            ),
            (
                "B11",
                "1111111111111111111111111111111111111111111111111111111111111111",
            ),
        ] {
            write
                .put_satellite_asset_reference(
                    if key == "B11" {
                        "scene-other"
                    } else {
                        "scene-list"
                    },
                    key,
                    digest,
                    10,
                )
                .unwrap();
        }
        write.commit().unwrap();

        let read = store.begin_local(&scope).unwrap();
        let references = read.list_satellite_asset_references("scene-list").unwrap();
        assert_eq!(
            references
                .iter()
                .map(StoredSatelliteAssetReference::asset_key)
                .collect::<Vec<_>>(),
            vec!["B02", "B04", "B08"]
        );
        assert!(references
            .iter()
            .all(|reference| reference.scene_id() == "scene-list"));
        assert!(read
            .list_satellite_asset_references("scene-with-no-assets")
            .unwrap()
            .is_empty());
        read.commit().unwrap();

        let other_context = ApplicationContext::new(
            UserId::parse("another-satellite-user").unwrap(),
            OrganizationId::parse("another-satellite-org").unwrap(),
            RequestId::parse("another-satellite-request").unwrap(),
        );
        let other_scope = LocalStorageScope::from_context(&other_context);
        let isolated = store.begin_local(&other_scope).unwrap();
        assert!(isolated
            .list_satellite_asset_references("scene-list")
            .unwrap()
            .is_empty());
        isolated.commit().unwrap();

        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn satellite_blob_reference_requires_a_known_scene_and_asset_key() {
        let path = std::env::temp_dir().join(format!(
            "cultureops-satellite-unknown-reference-{}.sqlite",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&path);
        let store = SqliteLocalStore::open(&path).unwrap();
        let scope = LocalStorageScope::from_context(&context());
        let mut write = store.begin_local(&scope).unwrap();
        write
            .put_satellite_scene_evidence(&satellite_evidence("known-scene", &["B04"]))
            .unwrap();

        let digest = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
        assert!(matches!(
            write.put_satellite_asset_reference("missing-scene", "B04", digest, 10),
            Err(SqliteStorageError::InvalidSatelliteAssetReference)
        ));
        assert!(matches!(
            write.put_satellite_asset_reference("known-scene", "B08", digest, 10),
            Err(SqliteStorageError::InvalidSatelliteAssetReference)
        ));
        write
            .put_satellite_asset_reference("known-scene", "B04", digest, 10)
            .unwrap();
        write.commit().unwrap();

        drop(store);
        let _ = std::fs::remove_file(path);
    }
}

#[cfg(test)]
mod transaction_scope_api_tests {
    use super::*;
    use cultureops_core::{OrganizationId, RequestId, UserId};

    #[test]
    fn transaction_scope_check_accepts_only_its_bound_user_and_organization() {
        let path = std::env::temp_dir().join(format!(
            "cultureops-transaction-scope-api-{}-{}.sqlite",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let store = SqliteLocalStore::open(&path).unwrap();
        let context = ApplicationContext::new(
            UserId::parse("scope-api-user").unwrap(),
            OrganizationId::parse("scope-api-org").unwrap(),
            RequestId::parse("scope-api-request").unwrap(),
        );
        let foreign_context = ApplicationContext::new(
            UserId::parse("scope-api-other-user").unwrap(),
            OrganizationId::parse("scope-api-org").unwrap(),
            RequestId::parse("scope-api-other-request").unwrap(),
        );
        let scope = LocalStorageScope::from_context(&context);
        let transaction = store.begin_local(&scope).unwrap();

        assert!(transaction.ensure_bound_context_scope(&context).is_ok());
        assert!(matches!(
            transaction.ensure_bound_context_scope(&foreign_context),
            Err(SqliteStorageError::ContextScopeMismatch)
        ));

        drop(transaction);
        drop(store);
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(path.with_extension("sqlite-wal"));
        let _ = std::fs::remove_file(path.with_extension("sqlite-shm"));
    }
}
