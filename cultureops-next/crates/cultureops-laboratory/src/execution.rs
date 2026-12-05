//! Immutable protocol-step execution records owned by Laboratory.

#[cfg(test)]
mod tests {
    use crate::{
        ExperimentId, ExperimentRecord, ExperimentRegister, ExperimentalUnit, ExperimentalUnitId,
        MeasurementSubject, ProtocolDefinition, ProtocolId, ProtocolRegister, ProtocolStep,
    };
    use super::{ProtocolExecutionError, ProtocolExecutionRegister, ProtocolStepExecutionId, ProtocolStepOutcome, ProtocolStepStatus};

    fn protocols() -> ProtocolRegister {
        ProtocolRegister::new(vec![ProtocolDefinition::new(
            ProtocolId::parse("protocol-1").unwrap(),
            1,
            "Sterile preparation",
            vec![
                ProtocolStep::new(1, "Prepare", "Prepare workspace"),
                ProtocolStep::new(2, "Inoculate", "Inoculate sample"),
            ],
        ).unwrap()]).unwrap()
    }

    fn experiments() -> ExperimentRegister {
        let unit = ExperimentalUnit::new(
            ExperimentalUnitId::parse("unit-1").unwrap(),
            MeasurementSubject::culture("opaque:culture-1").unwrap(),
            1,
        );
        let experiment = ExperimentRecord::new(
            ExperimentId::parse("experiment-1").unwrap(),
            "Growth trial",
            ProtocolId::parse("protocol-1").unwrap(),
            1,
            10,
            None,
            vec![unit],
        ).unwrap();
        ExperimentRegister::new(vec![experiment], &protocols()).unwrap()
    }

    fn outcome(id: &str, step: u32) -> ProtocolStepOutcome {
        ProtocolStepOutcome::new(
            ProtocolStepExecutionId::parse(id).unwrap(),
            ExperimentId::parse("experiment-1").unwrap(),
            ExperimentalUnitId::parse("unit-1").unwrap(),
            step,
            ProtocolStepStatus::Completed,
            100,
            Some("operator-1".into()),
            None,
        ).unwrap()
    }

    #[test]
    fn execution_validates_exact_experiment_unit_and_pinned_protocol_step() {
        let register = ProtocolExecutionRegister::new(
            vec![outcome("run-1", 1)], &experiments(), &protocols()
        ).unwrap();
        assert_eq!(register.outcomes().len(), 1);
        assert_eq!(register.for_unit(
            &ExperimentId::parse("experiment-1").unwrap(),
            &ExperimentalUnitId::parse("unit-1").unwrap()
        )[0].step_number(), 1);
    }

    #[test]
    fn execution_rejects_zero_and_unknown_step_numbers() {
        assert_eq!(
            ProtocolStepOutcome::new(
                ProtocolStepExecutionId::parse("run-1").unwrap(),
                ExperimentId::parse("experiment-1").unwrap(),
                ExperimentalUnitId::parse("unit-1").unwrap(),
                0, ProtocolStepStatus::Completed, 100, None, None
            ),
            Err(ProtocolExecutionError::InvalidStepNumber)
        );
        assert_eq!(
            ProtocolExecutionRegister::new(vec![outcome("run-1", 3)], &experiments(), &protocols()),
            Err(ProtocolExecutionError::StepNotFound)
        );
    }

    #[test]
    fn execution_rejects_duplicate_outcome_ids_and_duplicate_unit_step_pairs() {
        assert_eq!(
            ProtocolExecutionRegister::new(vec![outcome("run-1", 1), outcome("run-1", 2)], &experiments(), &protocols()),
            Err(ProtocolExecutionError::DuplicateOutcomeId)
        );
        assert_eq!(
            ProtocolExecutionRegister::new(vec![outcome("run-1", 1), outcome("run-2", 1)], &experiments(), &protocols()),
            Err(ProtocolExecutionError::DuplicateUnitStepOutcome)
        );
    }

    #[test]
    fn execution_rejects_unknown_experiment_and_unit() {
        let unknown_experiment = ProtocolStepOutcome::new(
            ProtocolStepExecutionId::parse("run-1").unwrap(),
            ExperimentId::parse("missing").unwrap(),
            ExperimentalUnitId::parse("unit-1").unwrap(),
            1, ProtocolStepStatus::Completed, 100, None, None
        ).unwrap();
        assert_eq!(
            ProtocolExecutionRegister::new(vec![unknown_experiment], &experiments(), &protocols()),
            Err(ProtocolExecutionError::ExperimentNotFound)
        );
        let unknown_unit = ProtocolStepOutcome::new(
            ProtocolStepExecutionId::parse("run-2").unwrap(),
            ExperimentId::parse("experiment-1").unwrap(),
            ExperimentalUnitId::parse("missing").unwrap(),
            1, ProtocolStepStatus::Completed, 100, None, None
        ).unwrap();
        assert_eq!(
            ProtocolExecutionRegister::new(vec![unknown_unit], &experiments(), &protocols()),
            Err(ProtocolExecutionError::UnitNotFound)
        );
    }

    #[test]
    fn execution_rejects_blank_actor_and_note() {
        let base = || (
            ProtocolStepExecutionId::parse("run-1").unwrap(),
            ExperimentId::parse("experiment-1").unwrap(),
            ExperimentalUnitId::parse("unit-1").unwrap()
        );
        let (id, experiment, unit) = base();
        assert_eq!(
            ProtocolStepOutcome::new(id, experiment, unit, 1, ProtocolStepStatus::Completed, 100, Some(" ".into()), None),
            Err(ProtocolExecutionError::InvalidActor)
        );
        let (id, experiment, unit) = base();
        assert_eq!(
            ProtocolStepOutcome::new(id, experiment, unit, 1, ProtocolStepStatus::Completed, 100, None, Some(" ".into())),
            Err(ProtocolExecutionError::InvalidNote)
        );
    }
}
