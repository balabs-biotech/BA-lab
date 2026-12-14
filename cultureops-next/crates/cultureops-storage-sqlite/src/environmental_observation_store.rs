//! Typed persistence for Green Tech provider observations on generic local records.
//!
//! This adapter intentionally reuses the existing `local_records` table. It
//! does not add a table, change SQLite schema version, or alter sync payloads.

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SqliteLocalStore;
    use cultureops_core::{
        ApplicationContext, ApplicationTransaction, LocalStorageScope, LocalStorageUnitOfWork,
        OrganizationId, RequestId, UserId,
    };
    use cultureops_green_tech::{
        EnvironmentalLocationId, EnvironmentalObservationId, EnvironmentalObservationKind,
        EnvironmentalObservationRegister, EnvironmentalProvider, EnvironmentalQuality,
        EnvironmentalSite, EnvironmentalSiteRegister, ExternalEnvironmentalObservation,
    };
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_DATABASE: AtomicU64 = AtomicU64::new(0);

    fn database_path() -> std::path::PathBuf {
        std::env::temp_dir().join(format!(
            "cultureops-environmental-store-{}-{}.sqlite",
            std::process::id(),
            NEXT_DATABASE.fetch_add(1, Ordering::Relaxed)
        ))
    }

    fn scope(user: &str, organization: &str) -> LocalStorageScope {
        LocalStorageScope::from_context(&ApplicationContext::new(
            UserId::parse(user).unwrap(),
            OrganizationId::parse(organization).unwrap(),
            RequestId::parse("environmental-store-test").unwrap(),
        ))
    }

    fn sites() -> EnvironmentalSiteRegister {
        EnvironmentalSiteRegister::new(vec![EnvironmentalSite::new(
            EnvironmentalLocationId::parse("field-a").unwrap(),
            "Field A",
            36.75,
            3.05,
            Some(120.0),
        )
        .unwrap()])
        .unwrap()
    }

    fn observation(id: &str, value: f64) -> ExternalEnvironmentalObservation {
        ExternalEnvironmentalObservation::new(
            EnvironmentalObservationId::parse(id).unwrap(),
            EnvironmentalLocationId::parse("field-a").unwrap(),
            EnvironmentalProvider::NasaPower,
            "POWER",
            "T2M",
            value,
            "C",
            1_700_000_000,
            1_700_086_400,
            1_700_100_000,
            Some(55_000.0),
            EnvironmentalObservationKind::GriddedEstimate,
            EnvironmentalQuality::Accepted,
            "https://power.larc.nasa.gov/api/temporal/daily",
        )
        .unwrap()
    }

    #[test]
    fn environmental_observations_survive_sqlite_reopen_with_provenance_and_quality() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let scope = scope("user-a", "org-a");
        let register =
            EnvironmentalObservationRegister::new(vec![observation("power-1", 21.5)], &sites())
                .unwrap();

        let mut write = store.begin_local(&scope).unwrap();
        write.save_environmental_observations(&register).unwrap();
        write.commit().unwrap();
        drop(store);

        let reopened = SqliteLocalStore::open(&path).unwrap();
        let read = reopened.begin_local(&scope).unwrap();
        let restored = read.load_environmental_observations(&sites()).unwrap();

        assert_eq!(restored, register);
        let stored = &restored.observations()[0];
        assert_eq!(stored.provider(), EnvironmentalProvider::NasaPower);
        assert_eq!(stored.quality(), EnvironmentalQuality::Accepted);
        assert_eq!(stored.source_url(), "https://power.larc.nasa.gov/api/temporal/daily");

        drop(read);
        drop(reopened);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn environmental_observations_are_isolated_by_user_and_organization() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let owner = scope("user-a", "org-a");
        let other_user = scope("user-b", "org-a");
        let register =
            EnvironmentalObservationRegister::new(vec![observation("power-private", 19.0)], &sites())
                .unwrap();

        let mut write = store.begin_local(&owner).unwrap();
        write.save_environmental_observations(&register).unwrap();
        write.commit().unwrap();

        let read = store.begin_local(&other_user).unwrap();
        assert!(read
            .load_environmental_observations(&sites())
            .unwrap()
            .observations()
            .is_empty());

        drop(read);
        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn failed_environmental_batch_does_not_leave_partial_records_if_transaction_commits() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let scope = scope("user-a", "org-a");

        let initial = EnvironmentalObservationRegister::new(
            vec![observation("power-existing", 20.0)],
            &sites(),
        )
        .unwrap();
        let mut write = store.begin_local(&scope).unwrap();
        write.save_environmental_observations(&initial).unwrap();
        write.commit().unwrap();

        let incoming = EnvironmentalObservationRegister::new(
            vec![
                observation("power-new", 22.0),
                observation("power-existing", 20.0),
            ],
            &sites(),
        )
        .unwrap();
        let mut append = store.begin_local(&scope).unwrap();
        assert!(append.save_environmental_observations(&incoming).is_err());
        // Commit deliberately: batch atomicity must not depend on the caller
        // remembering to drop the entire surrounding transaction.
        append.commit().unwrap();

        let read = store.begin_local(&scope).unwrap();
        let restored = read.load_environmental_observations(&sites()).unwrap();
        assert_eq!(restored.observations().len(), 1);
        assert!(restored
            .observation(&EnvironmentalObservationId::parse("power-new").unwrap())
            .is_none());

        drop(read);
        drop(store);
        let _ = std::fs::remove_file(path);
    }
}
