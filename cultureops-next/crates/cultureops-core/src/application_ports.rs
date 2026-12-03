//! Transaction boundary contracts for application-layer orchestration.
//!
//! These ports are implemented by infrastructure adapters. The core defines
//! when a transaction begins and commits, but does not know how data is stored.

use crate::ApplicationContext;

/// A transaction that makes its writes visible only when explicitly committed.
///
/// Adapter implementations must abort/roll back an uncommitted transaction
/// when it is dropped. A successful commit must publish all writes atomically.
pub trait ApplicationTransaction {
    type Error;

    fn commit(self) -> Result<(), Self::Error>;
}

/// Starts a transaction using the verified identity and organization scope.
///
/// Passing context does not grant access. The adapter must independently
/// enforce membership, authorization and tenant isolation before exposing data.
pub trait ApplicationUnitOfWork {
    type Error;
    type Transaction: ApplicationTransaction<Error = Self::Error>;

    fn begin(&self, context: &ApplicationContext) -> Result<Self::Transaction, Self::Error>;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{OrganizationId, RequestId, UserId};
    use std::sync::{Arc, Mutex};

    #[derive(Clone, Default)]
    struct FakeUnitOfWork {
        begun: Arc<Mutex<Vec<ApplicationContext>>>,
        committed: Arc<Mutex<usize>>,
    }

    struct FakeTransaction {
        committed: Arc<Mutex<usize>>,
    }

    impl ApplicationTransaction for FakeTransaction {
        type Error = &'static str;

        fn commit(self) -> Result<(), Self::Error> {
            *self.committed.lock().unwrap() += 1;
            Ok(())
        }
    }

    impl ApplicationUnitOfWork for FakeUnitOfWork {
        type Error = &'static str;
        type Transaction = FakeTransaction;

        fn begin(&self, context: &ApplicationContext) -> Result<Self::Transaction, Self::Error> {
            self.begun.lock().unwrap().push(context.clone());
            Ok(FakeTransaction {
                committed: Arc::clone(&self.committed),
            })
        }
    }

    fn context() -> ApplicationContext {
        ApplicationContext::new(
            UserId::parse("user-uow").unwrap(),
            OrganizationId::parse("org-uow").unwrap(),
            RequestId::parse("request-uow").unwrap(),
        )
    }

    #[test]
    fn unit_of_work_receives_the_exact_application_scope() {
        let unit_of_work = FakeUnitOfWork::default();
        let expected = context();

        let _transaction = unit_of_work.begin(&expected).unwrap();

        assert_eq!(*unit_of_work.begun.lock().unwrap(), vec![expected]);
    }

    #[test]
    fn transaction_is_committed_only_when_commit_is_called() {
        let unit_of_work = FakeUnitOfWork::default();
        let transaction = unit_of_work.begin(&context()).unwrap();

        assert_eq!(*unit_of_work.committed.lock().unwrap(), 0);

        transaction.commit().unwrap();

        assert_eq!(*unit_of_work.committed.lock().unwrap(), 1);
    }
}
