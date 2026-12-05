//! Tests-first contract for immutable laboratory protocol revisions.

#[cfg(test)]
mod protocol_contract_tests {
    use super::{LaboratoryProtocolError, ProtocolDefinition, ProtocolId, ProtocolRegister, ProtocolStep};

    fn valid_protocol() -> ProtocolDefinition {
        ProtocolDefinition::new(
            ProtocolId::parse("PR-01").unwrap(),
            1,
            "Preparation",
            vec![ProtocolStep::new(1, "Prepare", "Prepare the medium")],
        ).unwrap()
    }

    #[test]
    fn protocol_id_rejects_blank_values() {
        assert_eq!(ProtocolId::parse("  "), Err(LaboratoryProtocolError::InvalidIdentifier));
    }

    #[test]
    fn protocol_requires_positive_version_and_nonblank_title() {
        assert_eq!(
            ProtocolDefinition::new(ProtocolId::parse("PR-01").unwrap(), 0, "Protocol", vec![ProtocolStep::new(1, "Step", "Do")]),
            Err(LaboratoryProtocolError::InvalidVersion)
        );
        assert_eq!(
            ProtocolDefinition::new(ProtocolId::parse("PR-01").unwrap(), 1, "  ", vec![ProtocolStep::new(1, "Step", "Do")]),
            Err(LaboratoryProtocolError::InvalidTitle)
        );
    }

    #[test]
    fn protocol_requires_ordered_nonempty_valid_steps() {
        assert_eq!(ProtocolDefinition::new(ProtocolId::parse("PR-01").unwrap(), 1, "Protocol", vec![]), Err(LaboratoryProtocolError::RequiresStep));
        assert_eq!(ProtocolDefinition::new(ProtocolId::parse("PR-01").unwrap(), 1, "Protocol", vec![ProtocolStep::new(2, "Step", "Do")]), Err(LaboratoryProtocolError::InvalidStepOrder));
        assert_eq!(ProtocolDefinition::new(ProtocolId::parse("PR-01").unwrap(), 1, "Protocol", vec![ProtocolStep::new(1, " ", "Do")]), Err(LaboratoryProtocolError::InvalidStepTitle));
        assert_eq!(ProtocolDefinition::new(ProtocolId::parse("PR-01").unwrap(), 1, "Protocol", vec![ProtocolStep::new(1, "Step", " ")]), Err(LaboratoryProtocolError::InvalidStepInstruction));
    }

    #[test]
    fn register_rejects_duplicate_id_and_version_and_supports_exact_lookup() {
        let first = valid_protocol();
        let second = ProtocolDefinition::new(ProtocolId::parse("PR-01").unwrap(), 2, "Preparation v2", vec![ProtocolStep::new(1, "Prepare", "Prepare")]).unwrap();
        let register = ProtocolRegister::new(vec![first.clone(), second]).unwrap();
        assert_eq!(register.protocols().len(), 2);
        assert_eq!(register.version(&ProtocolId::parse("PR-01").unwrap(), 2).unwrap().version(), 2);
        assert_eq!(ProtocolRegister::new(vec![first.clone(), first]), Err(LaboratoryProtocolError::DuplicateVersion));
        assert_eq!(register.version(&ProtocolId::parse("PR-01").unwrap(), 3), Err(LaboratoryProtocolError::VersionNotFound));
    }
}
