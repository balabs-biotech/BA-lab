//! Product-scoped runtime policy for independent CultureOps application clients.
//!
//! Each installed client receives a policy derived from its immutable product profile.
//! Shared services remain available to all clients; domain capabilities remain isolated.

use cultureops_product_config::{Capability, ProductId, ProductProfile};
use std::fmt;

/// A request for a capability that is not part of the current product.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ProductAccessError {
    pub product: ProductId,
    pub requested: Capability,
}

impl fmt::Display for ProductAccessError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "product {:?} does not enable capability {:?}",
            self.product, self.requested
        )
    }
}

impl std::error::Error for ProductAccessError {}

/// Immutable capability boundary attached to one independently installed product.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ProductRuntimePolicy {
    product: ProductId,
    capabilities: &'static [Capability],
}

impl ProductRuntimePolicy {
    /// Builds a policy from the canonical, platform-neutral product profile.
    pub const fn for_product(product: ProductId) -> Self {
        let profile: ProductProfile = ProductProfile::for_product(product);
        Self {
            product,
            capabilities: profile.capabilities,
        }
    }

    /// Returns the identity of this application.
    pub const fn product(&self) -> ProductId {
        self.product
    }

    /// Returns the immutable capabilities enabled for this product.
    pub const fn capabilities(&self) -> &'static [Capability] {
        self.capabilities
    }

    /// Allows shared capabilities and this product's own domain only.
    pub fn require(&self, requested: Capability) -> Result<(), ProductAccessError> {
        if self.capabilities.contains(&requested) {
            Ok(())
        } else {
            Err(ProductAccessError {
                product: self.product,
                requested,
            })
        }
    }
}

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
