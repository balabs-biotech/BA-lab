//! Authenticated access to provider-sourced environmental observations.

use cultureops_core::{LocalStorageScope, SessionAuthenticationPort, SessionCredential};
use cultureops_green_tech::{EnvironmentalObservationRegister, EnvironmentalSiteRegister};
use cultureops_storage_sqlite::{SqliteLocalStore, SqliteStorageError};

#[derive(Debug)]
pub enum EnvironmentalObservationRuntimeError<E> {
    MissingCredential,
    Authentication(E),
    Storage(SqliteStorageError),
}

/// Atomically upserts a validated provider batch in the authenticated user's scope.
/// Site validation is performed before persistence; source provenance remains intact.
pub fn upsert_authenticated_environmental_observations<S>(
    sessions: &S,
    credential: &SessionCredential,
    store: &SqliteLocalStore,
    sites: &EnvironmentalSiteRegister,
    observations: &EnvironmentalObservationRegister,
) -> Result<(), EnvironmentalObservationRuntimeError<S::Error>>
where
    S: SessionAuthenticationPort,
{
    if credential.is_empty() {
        return Err(EnvironmentalObservationRuntimeError::MissingCredential);
    }
    let context = sessions.authenticate(credential)
        .map_err(EnvironmentalObservationRuntimeError::Authentication)?;
    // Rebuild the register against the caller-supplied canonical site catalogue.
    let validated = EnvironmentalObservationRegister::new(
        observations.observations().to_vec(), sites,
    ).map_err(|_| EnvironmentalObservationRuntimeError::Storage(
        SqliteStorageError::InvalidStoredEnvironmentalObservation
    ))?;
    let scope = LocalStorageScope::from_context(&context);
    let mut transaction = store.begin_local(&scope)
        .map_err(EnvironmentalObservationRuntimeError::Storage)?;
    transaction.upsert_environmental_observations(&validated)
        .map_err(EnvironmentalObservationRuntimeError::Storage)?;
    transaction.commit().map_err(EnvironmentalObservationRuntimeError::Storage)
}

/// Loads the authenticated user's observations and revalidates their site references.
pub fn load_authenticated_environmental_observations<S>(
    sessions: &S,
    credential: &SessionCredential,
    store: &SqliteLocalStore,
    sites: &EnvironmentalSiteRegister,
) -> Result<EnvironmentalObservationRegister, EnvironmentalObservationRuntimeError<S::Error>>
where
    S: SessionAuthenticationPort,
{
    if credential.is_empty() {
        return Err(EnvironmentalObservationRuntimeError::MissingCredential);
    }
    let context = sessions.authenticate(credential)
        .map_err(EnvironmentalObservationRuntimeError::Authentication)?;
    let scope = LocalStorageScope::from_context(&context);
    let transaction = store.begin_local(&scope)
        .map_err(EnvironmentalObservationRuntimeError::Storage)?;
    let register = transaction.load_environmental_observations(sites)
        .map_err(EnvironmentalObservationRuntimeError::Storage)?;
    transaction.commit().map_err(EnvironmentalObservationRuntimeError::Storage)?;
    Ok(register)
}
