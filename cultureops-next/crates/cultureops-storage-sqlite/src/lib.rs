#[cfg(test)]
mod tests {
    use cultureops_core::{
        LocalStorageScope, LocalStorageUnitOfWork, OrganizationId, UserId,
    };
    use super::SqliteLocalStore;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_DB: AtomicU64 = AtomicU64::new(0);

    fn database_path() -> std::path::PathBuf {
        let id = NEXT_DB.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!(
            "cultureops-sqlite-{}-{id}.db",
            std::process::id()
        ))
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
        let mut read = reopened.begin_local(&scope("user-a", "org-a")).unwrap();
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

        let mut read = store.begin_local(&scope("user-a", "org-a")).unwrap();
        assert_eq!(
            read.get_record("measurement", "measurement-rollback").unwrap(),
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

        let mut other_user = store.begin_local(&scope("user-b", "org-a")).unwrap();
        assert_eq!(other_user.get_record("measurement", "same-id").unwrap(), None);
        other_user.commit().unwrap();

        let mut other_org = store.begin_local(&scope("user-a", "org-b")).unwrap();
        assert_eq!(other_org.get_record("measurement", "same-id").unwrap(), None);
        other_org.commit().unwrap();

        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn duplicate_record_keys_do_not_silently_overwrite_existing_payloads() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let mut transaction = store.begin_local(&scope("user-a", "org-a")).unwrap();
        transaction.put_record("measurement", "duplicate", "first").unwrap();
        assert!(transaction.put_record("measurement", "duplicate", "second").is_err());
        transaction.commit().unwrap();

        let mut read = store.begin_local(&scope("user-a", "org-a")).unwrap();
        assert_eq!(
            read.get_record("measurement", "duplicate").unwrap(),
            Some("first".to_owned())
        );
        read.commit().unwrap();

        drop(store);
        let _ = std::fs::remove_file(path);
    }
}
