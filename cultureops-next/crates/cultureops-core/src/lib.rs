//! CultureOps domain core.
//!
//! This crate is deliberately independent from UI, network, persistence and
//! Supabase. Domain rules live here; adapters translate external data into
//! these types.

#[cfg(test)]
mod tests {
    use super::*;

    fn culture(id: &str, parent_id: Option<&str>) -> Culture {
        Culture {
            id: CultureId::parse(id).unwrap(),
            parent_id: parent_id.map(|value| CultureId::parse(value).unwrap()),
            generation: None,
        }
    }

    #[test]
    fn rejects_blank_culture_identifiers() {
        assert_eq!(CultureId::parse("   "), Err(DomainError::InvalidIdentifier));
    }

    #[test]
    fn rejects_duplicate_culture_identifiers() {
        let result = Lineage::try_from([
            culture("C-001", None),
            culture("C-001", None),
        ]);
        assert_eq!(result, Err(DomainError::DuplicateCultureId));
    }

    #[test]
    fn rejects_a_parent_that_is_not_in_the_lineage() {
        let result = Lineage::try_from([culture("C-002", Some("C-001"))]);
        assert_eq!(
            result,
            Err(DomainError::MissingParent {
                child: CultureId::parse("C-002").unwrap(),
                parent: CultureId::parse("C-001").unwrap(),
            })
        );
    }

    #[test]
    fn rejects_a_culture_as_its_own_parent() {
        let result = Lineage::try_from([culture("C-001", Some("C-001"))]);
        assert_eq!(result, Err(DomainError::SelfParent));
    }

    #[test]
    fn rejects_cycles_even_when_every_parent_exists() {
        let result = Lineage::try_from([
            culture("C-001", Some("C-003")),
            culture("C-002", Some("C-001")),
            culture("C-003", Some("C-002")),
        ]);
        assert_eq!(result, Err(DomainError::LineageCycle));
    }

    #[test]
    fn resolves_ancestors_from_parent_to_root() {
        let lineage = Lineage::try_from([
            culture("C-001", None),
            culture("C-002", Some("C-001")),
            culture("C-003", Some("C-002")),
        ]).unwrap();

        assert_eq!(
            lineage.ancestors_of(&CultureId::parse("C-003").unwrap()).unwrap(),
            vec![
                CultureId::parse("C-002").unwrap(),
                CultureId::parse("C-001").unwrap(),
            ]
        );
    }

    #[test]
    fn resolves_descendants_in_stable_input_order() {
        let lineage = Lineage::try_from([
            culture("ROOT", None),
            culture("SIBLING-B", Some("ROOT")),
            culture("CHILD", Some("SIBLING-B")),
            culture("SIBLING-A", Some("ROOT")),
        ]).unwrap();

        assert_eq!(
            lineage.descendants_of(&CultureId::parse("ROOT").unwrap()).unwrap(),
            vec![
                CultureId::parse("SIBLING-B").unwrap(),
                CultureId::parse("CHILD").unwrap(),
                CultureId::parse("SIBLING-A").unwrap(),
            ]
        );
    }

    #[test]
    fn reports_unknown_culture_queries() {
        let lineage = Lineage::try_from([culture("ROOT", None)]).unwrap();
        assert_eq!(
            lineage.ancestors_of(&CultureId::parse("MISSING").unwrap()),
            Err(DomainError::CultureNotFound)
        );
    }
}
