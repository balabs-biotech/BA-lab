//! Tests-first contract for laboratory experiments and experimental units.

#[cfg(test)]
mod experiment_contract_tests {
    use super::{
        ExperimentError, ExperimentId, ExperimentRecord, ExperimentRegister, ExperimentalUnit,
        ExperimentalUnitId,
    };
    use crate::{MeasurementSubject, ProtocolDefinition, ProtocolId, ProtocolRegister, ProtocolStep};

    fn protocols() -> ProtocolRegister {
        let protocol = ProtocolDefinition::new(
            ProtocolId::parse("protocol-1").unwrap(),
            1,
            "Sterile preparation",
            vec![ProtocolStep::new(1, "Prepare", "Prepare the workspace")],
        )
        .unwrap();
        ProtocolRegister::new(vec![protocol]).unwrap()
    }

    fn unit(id: &str, subject: MeasurementSubject, replicate: u32) -> ExperimentalUnit {
        ExperimentalUnit::new(ExperimentalUnitId::parse(id).unwrap(), subject, replicate)
    }

    fn experiment(units: Vec<ExperimentalUnit>) -> ExperimentRecord {
        ExperimentRecord::new(
            ExperimentId::parse("experiment-1").unwrap(),
            "Growth comparison",
            ProtocolId::parse("protocol-1").unwrap(),
            1,
            100,
            Some(200),
            units,
        )
        .unwrap()
    }

    #[test]
    fn experiment_pins_an_exact_protocol_revision_and_opaque_subjects() {
        let subject = MeasurementSubject::culture("opaque:mycology/culture-7").unwrap();
        let item = experiment(vec![unit("unit-1", subject.clone(), 1)]);
        assert_eq!(item.protocol_id().as_str(), "protocol-1");
        assert_eq!(item.protocol_version(), 1);
        assert_eq!(item.units()[0].subject(), &subject);
        assert_eq!(item.units()[0].replicate(), 1);
    }

    #[test]
    fn experiment_rejects_invalid_title_version_date_range_and_empty_units() {
        let id = ExperimentId::parse("experiment-1").unwrap();
        let protocol = ProtocolId::parse("protocol-1").unwrap();
        assert_eq!(
            ExperimentRecord::new(id.clone(), "  ", protocol.clone(), 1, 1, None, vec![unit("u1", MeasurementSubject::culture("c1").unwrap(), 1)]),
            Err(ExperimentError::InvalidTitle)
        );
        assert_eq!(
            ExperimentRecord::new(id.clone(), "Title", protocol.clone(), 0, 1, None, vec![unit("u1", MeasurementSubject::culture("c1").unwrap(), 1)]),
            Err(ExperimentError::InvalidProtocolVersion)
        );
        assert_eq!(
            ExperimentRecord::new(id.clone(), "Title", protocol.clone(), 1, 10, Some(9), vec![unit("u1", MeasurementSubject::culture("c1").unwrap(), 1)]),
            Err(ExperimentError::InvalidDateRange)
        );
        assert_eq!(
            ExperimentRecord::new(id, "Title", protocol, 1, 1, None, vec![]),
            Err(ExperimentError::RequiresUnit)
        );
    }

    #[test]
    fn experiment_rejects_zero_and_duplicate_replicates_for_same_subject() {
        let subject = MeasurementSubject::sample("sample-1").unwrap();
        assert_eq!(
            ExperimentRecord::new(
                ExperimentId::parse("experiment-1").unwrap(),
                "Title",
                ProtocolId::parse("protocol-1").unwrap(),
                1,
                1,
                None,
                vec![unit("u1", subject.clone(), 0)],
            ),
            Err(ExperimentError::InvalidReplicate)
        );
        assert_eq!(
            ExperimentRecord::new(
                ExperimentId::parse("experiment-1").unwrap(),
                "Title",
                ProtocolId::parse("protocol-1").unwrap(),
                1,
                1,
                None,
                vec![unit("u1", subject.clone(), 1), unit("u2", subject, 1)],
            ),
            Err(ExperimentError::DuplicateReplicate)
        );
    }

    #[test]
    fn register_rejects_duplicate_experiment_and_unit_ids() {
        let subject = MeasurementSubject::culture("opaque:culture-1").unwrap();
        let first = experiment(vec![unit("unit-1", subject.clone(), 1)]);
        let duplicate_experiment = first.clone();
        assert_eq!(
            ExperimentRegister::new(vec![first.clone(), duplicate_experiment], &protocols()),
            Err(ExperimentError::DuplicateExperimentId)
        );
        let second = ExperimentRecord::new(
            ExperimentId::parse("experiment-2").unwrap(),
            "Second",
            ProtocolId::parse("protocol-1").unwrap(),
            1,
            100,
            None,
            vec![unit("unit-1", subject, 2)],
        )
        .unwrap();
        assert_eq!(
            ExperimentRegister::new(vec![first, second], &protocols()),
            Err(ExperimentError::DuplicateExperimentalUnitId)
        );
    }

    #[test]
    fn register_requires_the_exact_protocol_revision() {
        let item = ExperimentRecord::new(
            ExperimentId::parse("experiment-1").unwrap(),
            "Title",
            ProtocolId::parse("protocol-1").unwrap(),
            2,
            1,
            None,
            vec![unit("unit-1", MeasurementSubject::culture("not-resolved-here").unwrap(), 1)],
        )
        .unwrap();
        assert_eq!(
            ExperimentRegister::new(vec![item], &protocols()),
            Err(ExperimentError::ProtocolVersionNotFound)
        );
    }

    #[test]
    fn register_keeps_biological_subjects_opaque_without_resolving_them() {
        let subject = MeasurementSubject::sample("external:sample/unknown-to-lab").unwrap();
        let register = ExperimentRegister::new(
            vec![experiment(vec![unit("unit-1", subject.clone(), 1)])],
            &protocols(),
        )
        .unwrap();
        assert_eq!(register.experiments()[0].units()[0].subject(), &subject);
    }

    #[test]
    fn identifiers_reject_blank_values() {
        assert_eq!(ExperimentId::parse(" "), Err(ExperimentError::InvalidIdentifier));
        assert_eq!(ExperimentalUnitId::parse(""), Err(ExperimentError::InvalidIdentifier));
    }
}
