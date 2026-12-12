//! Tests-first contract for extracting Laboratory reference resolution from Core.

use cultureops_application::CrossDomainReferenceResolver;

#[test]
fn laboratory_reference_resolver_is_owned_by_the_adapter_crate() {
    fn assert_resolver<T: CrossDomainReferenceResolver>() {}
    assert_resolver::<super::LaboratoryCrossDomainReferenceResolver<'static>>();
}
