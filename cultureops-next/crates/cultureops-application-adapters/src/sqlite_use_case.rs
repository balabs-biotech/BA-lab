//! SQLite transaction bridge for application use cases.
use cultureops_application::{UseCaseTransaction, UseCaseUnitOfWork};
use cultureops_core::{ApplicationContext, ApplicationTransaction, LocalStorageScope};
use cultureops_storage_sqlite::{SqliteLocalStore, SqliteStorageError, SqliteTransaction};

/// Application transaction wrapper exposing the underlying SQLite transaction
/// to storage ports while keeping commit/rollback ownership in Application.
pub struct SqliteUseCaseTransaction {
    inner: Option<SqliteTransaction>,
}

impl SqliteUseCaseTransaction {
    /// Borrows the active SQLite transaction for storage adapter operations.
    pub fn storage_transaction_mut(&mut self) -> &mut SqliteTransaction {
        self.inner
            .as_mut()
            .expect("SQLite use-case transaction is active until it is consumed")
    }
}

impl UseCaseTransaction for SqliteUseCaseTransaction {
    type Error = SqliteStorageError;

    fn commit(mut self) -> Result<(), Self::Error> {
        let transaction = self
            .inner
            .take()
            .expect("SQLite use-case transaction is committed at most once");
        ApplicationTransaction::commit(transaction)
    }
}

/// Begins a tenant-scoped SQLite transaction for an Application use case.
pub struct SqliteUseCaseUnitOfWork<'a> {
    store: &'a SqliteLocalStore,
}

impl<'a> SqliteUseCaseUnitOfWork<'a> {
    pub fn new(store: &'a SqliteLocalStore) -> Self {
        Self { store }
    }
}

impl UseCaseUnitOfWork for SqliteUseCaseUnitOfWork<'_> {
    type Error = SqliteStorageError;
    type Transaction = SqliteUseCaseTransaction;

    fn begin(&self, context: &ApplicationContext) -> Result<Self::Transaction, Self::Error> {
        let scope = LocalStorageScope::from_context(context);
        let transaction = self.store.begin_local(&scope)?;
        Ok(SqliteUseCaseTransaction {
            inner: Some(transaction),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cultureops_kernel::{OrganizationId, RequestId, UserId};
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_DATABASE: AtomicU64 = AtomicU64::new(0);

    fn database_path() -> std::path::PathBuf {
        std::env::temp_dir().join(format!(
            "cultureops-application-adapter-{}-{}.sqlite",
            std::process::id(),
            NEXT_DATABASE.fetch_add(1, Ordering::Relaxed)
        ))
    }

    fn context() -> ApplicationContext {
        ApplicationContext::new(
            UserId::parse("sqlite-uow-user").unwrap(),
            OrganizationId::parse("sqlite-uow-org").unwrap(),
            RequestId::parse("sqlite-uow-request").unwrap(),
        )
    }

    #[test]
    fn sqlite_use_case_transaction_commits_records_durably() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let uow = SqliteUseCaseUnitOfWork::new(&store);

        let mut transaction = uow.begin(&context()).unwrap();
        transaction
            .storage_transaction_mut()
            .put_record("application-test", "committed", "persisted")
            .unwrap();
        transaction.commit().unwrap();

        let mut read = store
            .begin_local(&LocalStorageScope::from_context(&context()))
            .unwrap();
        assert_eq!(
            read.get_record("application-test", "committed").unwrap(),
            Some("persisted".to_owned())
        );
        ApplicationTransaction::commit(read).unwrap();

        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn dropping_sqlite_use_case_transaction_rolls_back_records() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let uow = SqliteUseCaseUnitOfWork::new(&store);

        let mut transaction = uow.begin(&context()).unwrap();
        transaction
            .storage_transaction_mut()
            .put_record("application-test", "rolled-back", "must-not-persist")
            .unwrap();
        drop(transaction);

        let mut read = store
            .begin_local(&LocalStorageScope::from_context(&context()))
            .unwrap();
        assert_eq!(
            read.get_record("application-test", "rolled-back").unwrap(),
            None
        );
        ApplicationTransaction::commit(read).unwrap();

        drop(store);
        let _ = std::fs::remove_file(path);
    }
}
