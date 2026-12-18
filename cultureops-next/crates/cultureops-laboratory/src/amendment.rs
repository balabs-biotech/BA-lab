//! Append-only protocol execution corrections and derived experiment progress.

use std::collections::{HashMap, HashSet};

use crate::{
    ExperimentId, ExperimentRegister, ProtocolExecutionRegister, ProtocolRegister,
    ProtocolStepExecutionId, ProtocolStepOutcome, ProtocolStepOutcomeAmendmentId,
    ProtocolStepStatus,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProtocolAmendmentError {
    InvalidReason,
    InvalidActor,
    DuplicateId,
    OriginalOutcomeNotFound,
    ParentNotFound,
    ChainConflict,
    ChainMismatch,
    TimestampRegression,
}

/// Immutable correction. It never mutates or deletes the original execution outcome.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProtocolStepOutcomeAmendment {
    id: ProtocolStepOutcomeAmendmentId,
    outcome_id: ProtocolStepExecutionId,
    supersedes: Option<ProtocolStepOutcomeAmendmentId>,
    status: ProtocolStepStatus,
    recorded_at: i64,
    actor_id: Option<String>,
    reason: String,
}

impl ProtocolStepOutcomeAmendment {
    pub fn new(
        id: ProtocolStepOutcomeAmendmentId,
        outcome_id: ProtocolStepExecutionId,
        supersedes: Option<ProtocolStepOutcomeAmendmentId>,
        status: ProtocolStepStatus,
        recorded_at: i64,
        actor_id: Option<String>,
        reason: impl Into<String>,
    ) -> Result<Self, ProtocolAmendmentError> {
        let reason = reason.into();
        if reason.trim().is_empty() {
            return Err(ProtocolAmendmentError::InvalidReason);
        }
        if actor_id
            .as_ref()
            .is_some_and(|value| value.trim().is_empty())
        {
            return Err(ProtocolAmendmentError::InvalidActor);
        }
        Ok(Self {
            id,
            outcome_id,
            supersedes,
            status,
            recorded_at,
            actor_id,
            reason,
        })
    }
    pub fn id(&self) -> &ProtocolStepOutcomeAmendmentId {
        &self.id
    }
    pub fn outcome_id(&self) -> &ProtocolStepExecutionId {
        &self.outcome_id
    }
    pub fn supersedes(&self) -> Option<&ProtocolStepOutcomeAmendmentId> {
        self.supersedes.as_ref()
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
    pub fn reason(&self) -> &str {
        &self.reason
    }
}

/// Validates one linear, append-only amendment chain per original outcome.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProtocolStepOutcomeAmendmentRegister {
    amendments: Vec<ProtocolStepOutcomeAmendment>,
}

impl ProtocolStepOutcomeAmendmentRegister {
    pub fn new(
        amendments: Vec<ProtocolStepOutcomeAmendment>,
        outcomes: &ProtocolExecutionRegister,
    ) -> Result<Self, ProtocolAmendmentError> {
        let originals: HashMap<&str, i64> = outcomes
            .outcomes()
            .iter()
            .map(|outcome| (outcome.id().as_str(), outcome.recorded_at()))
            .collect();
        let mut ids = HashSet::with_capacity(amendments.len());
        let mut by_id: HashMap<&str, (&str, i64)> = HashMap::new();
        let mut roots = HashSet::new();
        let mut superseded = HashSet::new();
        for amendment in &amendments {
            if !ids.insert(amendment.id.as_str()) {
                return Err(ProtocolAmendmentError::DuplicateId);
            }
            let original_at = *originals
                .get(amendment.outcome_id.as_str())
                .ok_or(ProtocolAmendmentError::OriginalOutcomeNotFound)?;
            if amendment.recorded_at < original_at {
                return Err(ProtocolAmendmentError::TimestampRegression);
            }
            match amendment.supersedes.as_ref() {
                None => {
                    if !roots.insert(amendment.outcome_id.as_str()) {
                        return Err(ProtocolAmendmentError::ChainConflict);
                    }
                }
                Some(parent) => {
                    let (parent_outcome, parent_at) = by_id
                        .get(parent.as_str())
                        .copied()
                        .ok_or(ProtocolAmendmentError::ParentNotFound)?;
                    if parent_outcome != amendment.outcome_id.as_str() {
                        return Err(ProtocolAmendmentError::ChainMismatch);
                    }
                    if amendment.recorded_at < parent_at {
                        return Err(ProtocolAmendmentError::TimestampRegression);
                    }
                    if !superseded.insert(parent.as_str()) {
                        return Err(ProtocolAmendmentError::ChainConflict);
                    }
                }
            }
            by_id.insert(
                amendment.id.as_str(),
                (amendment.outcome_id.as_str(), amendment.recorded_at),
            );
        }
        Ok(Self { amendments })
    }
    pub fn amendments(&self) -> &[ProtocolStepOutcomeAmendment] {
        &self.amendments
    }
    pub fn for_outcome(
        &self,
        outcome_id: &ProtocolStepExecutionId,
    ) -> Vec<&ProtocolStepOutcomeAmendment> {
        self.amendments
            .iter()
            .filter(|item| item.outcome_id == *outcome_id)
            .collect()
    }
    pub fn effective_status(&self, outcome: &ProtocolStepOutcome) -> ProtocolStepStatus {
        self.amendments
            .iter()
            .rfind(|item| item.outcome_id == *outcome.id())
            .map(|item| item.status)
            .unwrap_or(outcome.status())
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ExperimentProgress {
    pub total_steps: usize,
    pub completed_steps: usize,
    pub skipped_steps: usize,
    pub blocked_steps: usize,
    pub pending_steps: usize,
}

impl ProtocolExecutionRegister {
    /// Derives progress against the experiment's pinned protocol revision.
    pub fn progress_for_experiment(
        &self,
        experiment_id: &ExperimentId,
        experiments: &ExperimentRegister,
        protocols: &ProtocolRegister,
        amendments: &ProtocolStepOutcomeAmendmentRegister,
    ) -> Result<ExperimentProgress, crate::ExperimentError> {
        let experiment = experiments.experiment(experiment_id)?;
        let protocol = protocols
            .version(experiment.protocol_id(), experiment.protocol_version())
            .map_err(|_| crate::ExperimentError::ProtocolVersionNotFound)?;
        let total_steps = experiment
            .units()
            .len()
            .saturating_mul(protocol.steps().len());
        let mut completed = 0;
        let mut skipped = 0;
        let mut blocked = 0;
        for outcome in self
            .outcomes()
            .iter()
            .filter(|item| item.experiment_id() == experiment_id)
        {
            match amendments.effective_status(outcome) {
                ProtocolStepStatus::Completed => completed += 1,
                ProtocolStepStatus::Skipped => skipped += 1,
                ProtocolStepStatus::Blocked => blocked += 1,
            }
        }
        let recorded = completed + skipped + blocked;
        Ok(ExperimentProgress {
            total_steps,
            completed_steps: completed,
            skipped_steps: skipped,
            blocked_steps: blocked,
            pending_steps: total_steps.saturating_sub(recorded),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        ExperimentalUnit, ExperimentalUnitId, MeasurementSubject, ProtocolDefinition, ProtocolId,
        ProtocolStep,
    };

    fn setup() -> (
        ProtocolRegister,
        ExperimentRegister,
        ProtocolExecutionRegister,
    ) {
        let protocols = ProtocolRegister::new(vec![ProtocolDefinition::new(
            ProtocolId::parse("p1").unwrap(),
            1,
            "Trial",
            vec![
                ProtocolStep::new(1, "one", "one"),
                ProtocolStep::new(2, "two", "two"),
            ],
        )
        .unwrap()])
        .unwrap();
        let experiment = crate::ExperimentRecord::new(
            ExperimentId::parse("e1").unwrap(),
            "trial",
            ProtocolId::parse("p1").unwrap(),
            1,
            0,
            None,
            vec![ExperimentalUnit::new(
                ExperimentalUnitId::parse("u1").unwrap(),
                MeasurementSubject::culture("opaque:c1").unwrap(),
                1,
            )],
        )
        .unwrap();
        let experiments = ExperimentRegister::new(vec![experiment], &protocols).unwrap();
        let outcome = ProtocolStepOutcome::new(
            ProtocolStepExecutionId::parse("o1").unwrap(),
            ExperimentId::parse("e1").unwrap(),
            ExperimentalUnitId::parse("u1").unwrap(),
            1,
            ProtocolStepStatus::Blocked,
            10,
            None,
            None,
        )
        .unwrap();
        let executions =
            ProtocolExecutionRegister::new(vec![outcome], &experiments, &protocols).unwrap();
        (protocols, experiments, executions)
    }
    fn amendment(
        id: &str,
        parent: Option<&str>,
        status: ProtocolStepStatus,
        at: i64,
    ) -> ProtocolStepOutcomeAmendment {
        ProtocolStepOutcomeAmendment::new(
            ProtocolStepOutcomeAmendmentId::parse(id).unwrap(),
            ProtocolStepExecutionId::parse("o1").unwrap(),
            parent.map(|v| ProtocolStepOutcomeAmendmentId::parse(v).unwrap()),
            status,
            at,
            Some("reviewer".into()),
            "correction",
        )
        .unwrap()
    }
    #[test]
    fn amendment_chains_are_append_only_linear_and_preserve_original_outcome() {
        let (_, _, outcomes) = setup();
        let register = ProtocolStepOutcomeAmendmentRegister::new(
            vec![
                amendment("a1", None, ProtocolStepStatus::Skipped, 11),
                amendment("a2", Some("a1"), ProtocolStepStatus::Completed, 12),
            ],
            &outcomes,
        )
        .unwrap();
        assert_eq!(
            register.effective_status(&outcomes.outcomes()[0]),
            ProtocolStepStatus::Completed
        );
        assert_eq!(outcomes.outcomes()[0].status(), ProtocolStepStatus::Blocked);
        assert_eq!(register.for_outcome(outcomes.outcomes()[0].id()).len(), 2);
    }
    #[test]
    fn amendment_register_rejects_competing_roots_and_non_monotonic_timestamps() {
        let (_, _, outcomes) = setup();
        assert_eq!(
            ProtocolStepOutcomeAmendmentRegister::new(
                vec![
                    amendment("a1", None, ProtocolStepStatus::Skipped, 11),
                    amendment("a2", None, ProtocolStepStatus::Completed, 12),
                ],
                &outcomes
            ),
            Err(ProtocolAmendmentError::ChainConflict)
        );
        assert_eq!(
            ProtocolStepOutcomeAmendmentRegister::new(
                vec![
                    amendment("a1", None, ProtocolStepStatus::Skipped, 11),
                    amendment("a2", Some("a1"), ProtocolStepStatus::Completed, 10),
                ],
                &outcomes
            ),
            Err(ProtocolAmendmentError::TimestampRegression)
        );
    }
    #[test]
    fn progress_uses_effective_amendment_status_and_pinned_step_total() {
        let (protocols, experiments, outcomes) = setup();
        let amendments = ProtocolStepOutcomeAmendmentRegister::new(
            vec![amendment("a1", None, ProtocolStepStatus::Completed, 11)],
            &outcomes,
        )
        .unwrap();
        assert_eq!(
            outcomes.progress_for_experiment(
                &ExperimentId::parse("e1").unwrap(),
                &experiments,
                &protocols,
                &amendments
            ),
            Ok(ExperimentProgress {
                total_steps: 2,
                completed_steps: 1,
                skipped_steps: 0,
                blocked_steps: 0,
                pending_steps: 1,
            })
        );
    }
}
