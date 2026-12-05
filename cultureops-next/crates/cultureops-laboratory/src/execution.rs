//! Immutable protocol-step execution records owned by Laboratory.

use std::collections::HashSet;
use std::fmt;

use crate::{ExperimentId, ExperimentRegister, ExperimentalUnitId, ProtocolRegister};

/// Validation failures for immutable protocol execution records.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProtocolExecutionError {
    InvalidIdentifier,
    InvalidStepNumber,
    InvalidActor,
    InvalidNote,
    DuplicateOutcomeId,
    ExperimentNotFound,
    UnitNotFound,
    StepNotFound,
    DuplicateUnitStepOutcome,
    InvalidAmendmentReason,
    DuplicateAmendmentId,
    AmendedOutcomeNotFound,
    AmendmentParentNotFound,
    AmendmentChainConflict,
    AmendmentChainMismatch,
    AmendmentTimestampRegression,
}

/// Stable identifier for one recorded execution of a protocol step.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct ProtocolStepExecutionId(String);

/// Stable identity for one append-only correction to an execution outcome.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct ProtocolStepOutcomeAmendmentId(String);

impl ProtocolStepOutcomeAmendmentId {
    pub fn parse(value: impl Into<String>) -> Result<Self, ProtocolExecutionError> {
        let value = value.into();
        if value.trim().is_empty() {
            return Err(ProtocolExecutionError::InvalidIdentifier);
        }
        Ok(Self(value))
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ProtocolStepOutcomeAmendmentId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl ProtocolStepExecutionId {
    pub fn parse(value: impl Into<String>) -> Result<Self, ProtocolExecutionError> {
        let value = value.into();
        if value.trim().is_empty() {
            return Err(ProtocolExecutionError::InvalidIdentifier);
        }
        Ok(Self(value))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ProtocolStepExecutionId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

/// Final recorded outcome for one step of one experimental unit.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProtocolStepStatus {
    Completed,
    Skipped,
    Blocked,
}

/// Immutable step outcome; corrections are separate append-only records.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProtocolStepOutcome {
    id: ProtocolStepExecutionId,
    experiment_id: ExperimentId,
    unit_id: ExperimentalUnitId,
    step_number: u32,
    status: ProtocolStepStatus,
    recorded_at: i64,
    actor_id: Option<String>,
    note: Option<String>,
}

impl ProtocolStepOutcome {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        id: ProtocolStepExecutionId,
        experiment_id: ExperimentId,
        unit_id: ExperimentalUnitId,
        step_number: u32,
        status: ProtocolStepStatus,
        recorded_at: i64,
        actor_id: Option<String>,
        note: Option<String>,
    ) -> Result<Self, ProtocolExecutionError> {
        if step_number == 0 {
            return Err(ProtocolExecutionError::InvalidStepNumber);
        }
        if actor_id
            .as_ref()
            .is_some_and(|value| value.trim().is_empty())
        {
            return Err(ProtocolExecutionError::InvalidActor);
        }
        if note.as_ref().is_some_and(|value| value.trim().is_empty()) {
            return Err(ProtocolExecutionError::InvalidNote);
        }
        Ok(Self {
            id,
            experiment_id,
            unit_id,
            step_number,
            status,
            recorded_at,
            actor_id,
            note,
        })
    }

    pub fn id(&self) -> &ProtocolStepExecutionId {
        &self.id
    }
    pub fn experiment_id(&self) -> &ExperimentId {
        &self.experiment_id
    }
    pub fn unit_id(&self) -> &ExperimentalUnitId {
        &self.unit_id
    }
    pub fn step_number(&self) -> u32 {
        self.step_number
    }
    pub fn status(&self) -> ProtocolStepStatus {
        self.status
    }
    pub fn recorded_at(&self) -> i64 {
        self.recorded_at
    }
    pub fn actor_id(&self) -> Option<&str> {
        self.actor_id.as_deref()
    }
    pub fn note(&self) -> Option<&str> {
        self.note.as_deref()
    }
}

/// Validates outcomes against each experiment's exact immutable protocol revision.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProtocolExecutionRegister {
    outcomes: Vec<ProtocolStepOutcome>,
}

impl ProtocolExecutionRegister {
    pub fn new(
        outcomes: Vec<ProtocolStepOutcome>,
        experiments: &ExperimentRegister,
        protocols: &ProtocolRegister,
    ) -> Result<Self, ProtocolExecutionError> {
        let mut ids = HashSet::with_capacity(outcomes.len());
        let mut unit_steps = HashSet::with_capacity(outcomes.len());
        for outcome in &outcomes {
            if !ids.insert(outcome.id.clone()) {
                return Err(ProtocolExecutionError::DuplicateOutcomeId);
            }
            let experiment = experiments
                .experiment(&outcome.experiment_id)
                .map_err(|_| ProtocolExecutionError::ExperimentNotFound)?;
            if !experiment
                .units()
                .iter()
                .any(|unit| unit.id() == &outcome.unit_id)
            {
                return Err(ProtocolExecutionError::UnitNotFound);
            }
            let protocol = protocols
                .version(experiment.protocol_id(), experiment.protocol_version())
                .map_err(|_| ProtocolExecutionError::StepNotFound)?;
            if !protocol
                .steps()
                .iter()
                .any(|step| step.number() == outcome.step_number)
            {
                return Err(ProtocolExecutionError::StepNotFound);
            }
            if !unit_steps.insert((
                outcome.experiment_id.clone(),
                outcome.unit_id.clone(),
                outcome.step_number,
            )) {
                return Err(ProtocolExecutionError::DuplicateUnitStepOutcome);
            }
        }
        Ok(Self { outcomes })
    }

    pub fn outcomes(&self) -> &[ProtocolStepOutcome] {
        &self.outcomes
    }

    pub fn for_unit(
        &self,
        experiment_id: &ExperimentId,
        unit_id: &ExperimentalUnitId,
    ) -> Vec<&ProtocolStepOutcome> {
        let mut result: Vec<_> = self
            .outcomes
            .iter()
            .filter(|item| &item.experiment_id == experiment_id && &item.unit_id == unit_id)
            .collect();
        result.sort_by_key(|item| item.step_number);
        result
    }
}

#[cfg(test)]
mod tests {
    use super::{
        ProtocolExecutionError, ProtocolExecutionRegister, ProtocolStepExecutionId,
        ProtocolStepOutcome, ProtocolStepStatus,
    };
    use crate::{
        ExperimentId, ExperimentRecord, ExperimentRegister, ExperimentalUnit, ExperimentalUnitId,
        MeasurementSubject, ProtocolDefinition, ProtocolId, ProtocolRegister, ProtocolStep,
    };

    fn protocols() -> ProtocolRegister {
        ProtocolRegister::new(vec![ProtocolDefinition::new(
            ProtocolId::parse("protocol-1").unwrap(),
            1,
            "Sterile preparation",
            vec![
                ProtocolStep::new(1, "Prepare", "Prepare workspace"),
                ProtocolStep::new(2, "Inoculate", "Inoculate sample"),
            ],
        )
        .unwrap()])
        .unwrap()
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
        )
        .unwrap();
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
        )
        .unwrap()
    }

    #[test]
    fn execution_validates_exact_experiment_unit_and_pinned_protocol_step() {
        let register =
            ProtocolExecutionRegister::new(vec![outcome("run-1", 1)], &experiments(), &protocols())
                .unwrap();
        assert_eq!(register.outcomes().len(), 1);
        assert_eq!(
            register.for_unit(
                &ExperimentId::parse("experiment-1").unwrap(),
                &ExperimentalUnitId::parse("unit-1").unwrap()
            )[0]
            .step_number(),
            1
        );
    }

    #[test]
    fn execution_rejects_zero_and_unknown_step_numbers() {
        assert_eq!(
            ProtocolStepOutcome::new(
                ProtocolStepExecutionId::parse("run-1").unwrap(),
                ExperimentId::parse("experiment-1").unwrap(),
                ExperimentalUnitId::parse("unit-1").unwrap(),
                0,
                ProtocolStepStatus::Completed,
                100,
                None,
                None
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
            ProtocolExecutionRegister::new(
                vec![outcome("run-1", 1), outcome("run-1", 2)],
                &experiments(),
                &protocols()
            ),
            Err(ProtocolExecutionError::DuplicateOutcomeId)
        );
        assert_eq!(
            ProtocolExecutionRegister::new(
                vec![outcome("run-1", 1), outcome("run-2", 1)],
                &experiments(),
                &protocols()
            ),
            Err(ProtocolExecutionError::DuplicateUnitStepOutcome)
        );
    }

    #[test]
    fn execution_rejects_unknown_experiment_and_unit() {
        let unknown_experiment = ProtocolStepOutcome::new(
            ProtocolStepExecutionId::parse("run-1").unwrap(),
            ExperimentId::parse("missing").unwrap(),
            ExperimentalUnitId::parse("unit-1").unwrap(),
            1,
            ProtocolStepStatus::Completed,
            100,
            None,
            None,
        )
        .unwrap();
        assert_eq!(
            ProtocolExecutionRegister::new(vec![unknown_experiment], &experiments(), &protocols()),
            Err(ProtocolExecutionError::ExperimentNotFound)
        );
        let unknown_unit = ProtocolStepOutcome::new(
            ProtocolStepExecutionId::parse("run-2").unwrap(),
            ExperimentId::parse("experiment-1").unwrap(),
            ExperimentalUnitId::parse("missing").unwrap(),
            1,
            ProtocolStepStatus::Completed,
            100,
            None,
            None,
        )
        .unwrap();
        assert_eq!(
            ProtocolExecutionRegister::new(vec![unknown_unit], &experiments(), &protocols()),
            Err(ProtocolExecutionError::UnitNotFound)
        );
    }

    #[test]
    fn execution_rejects_blank_actor_and_note() {
        let base = || {
            (
                ProtocolStepExecutionId::parse("run-1").unwrap(),
                ExperimentId::parse("experiment-1").unwrap(),
                ExperimentalUnitId::parse("unit-1").unwrap(),
            )
        };
        let (id, experiment, unit) = base();
        assert_eq!(
            ProtocolStepOutcome::new(
                id,
                experiment,
                unit,
                1,
                ProtocolStepStatus::Completed,
                100,
                Some(" ".into()),
                None
            ),
            Err(ProtocolExecutionError::InvalidActor)
        );
        let (id, experiment, unit) = base();
        assert_eq!(
            ProtocolStepOutcome::new(
                id,
                experiment,
                unit,
                1,
                ProtocolStepStatus::Completed,
                100,
                None,
                Some(" ".into())
            ),
            Err(ProtocolExecutionError::InvalidNote)
        );
    }
}
