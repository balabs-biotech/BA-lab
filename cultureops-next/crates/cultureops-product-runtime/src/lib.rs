//! Product-scoped runtime policy for independent CultureOps application clients.

#[cfg(test)]
mod tests {
    use super::{ProductAccessError, ProductRuntimePolicy};
    use cultureops_product_config::{Capability, ProductId};

    #[test]
    fn mycology_client_can_use_shared_services_and_its_own_domain() {
        let policy = ProductRuntimePolicy::for_product(ProductId::Mycology);

        assert!(policy.require(Capability::Authentication).is_ok());
        assert!(policy.require(Capability::OfflineStorage).is_ok());
        assert!(policy.require(Capability::Synchronization).is_ok());
        assert!(policy.require(Capability::Mycology).is_ok());
    }

    #[test]
    fn mycology_client_cannot_invoke_laboratory_or_greentech_capabilities() {
        let policy = ProductRuntimePolicy::for_product(ProductId::Mycology);

        assert_eq!(
            policy.require(Capability::Laboratory),
            Err(ProductAccessError {
                product: ProductId::Mycology,
                requested: Capability::Laboratory,
            })
        );
        assert_eq!(
            policy.require(Capability::GreenTech),
            Err(ProductAccessError {
                product: ProductId::Mycology,
                requested: Capability::GreenTech,
            })
        );
    }

    #[test]
    fn laboratory_and_greentech_clients_are_domain_isolated() {
        let laboratory = ProductRuntimePolicy::for_product(ProductId::Laboratory);
        let greentech = ProductRuntimePolicy::for_product(ProductId::GreenTech);

        assert!(laboratory.require(Capability::Laboratory).is_ok());
        assert!(laboratory.require(Capability::Mycology).is_err());
        assert!(laboratory.require(Capability::GreenTech).is_err());

        assert!(greentech.require(Capability::GreenTech).is_ok());
        assert!(greentech.require(Capability::Mycology).is_err());
        assert!(greentech.require(Capability::Laboratory).is_err());
    }

    #[test]
    fn policy_exposes_product_identity_without_mutable_capability_access() {
        let policy = ProductRuntimePolicy::for_product(ProductId::GreenTech);

        assert_eq!(policy.product(), ProductId::GreenTech);
        assert_eq!(policy.capabilities().len(), 4);
    }
}
