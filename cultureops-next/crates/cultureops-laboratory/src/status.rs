//! Append-only lifecycle status for laboratory experiments.

use std::collections::{HashMap, HashSet};
use std::fmt;

use crate::{ExperimentError, ExperimentId, ExperimentRegister};

/// Errors for experiment lifecycle events and transitions.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ExperimentStatusError {
    InvalidIdentifier,
    InvalidActor,
    InitialStatusIsImplicit,
    DuplicateEventId,
    ExperimentNotFound,
    TimestampRegression,
    InvalidTransition,
}

/// Stable identity for one experiment lifecycle event.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct ExperimentStatusEventId(String);

impl ExperimentStatusEventId {
    pub fn parse(value: impl Into<String>) -> Result<Self, ExperimentStatusError> {
        let value = value.into();
        if value.trim().is_empty() {
            return Err(ExperimentStatusError::InvalidIdentifier);
        }
        Ok(Self(value))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ExperimentStatusEventId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

/// Current lifecycle state of an experiment.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ExperimentStatus {
    Planned,
    Running,
    Suspended,
    Completed,
    Cancelled,
}

/// Append-only status transition. Planned is the implicit initial state.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ExperimentStatusEvent {
    id: ExperimentStatusEventId,
    experiment_id: ExperimentId,
    status: ExperimentStatus,
    occurred_at: i64,
    actor_id: Option<String>,
}

impl ExperimentStatusEvent {
    pub fn new(
        id: ExperimentStatusEventId,
        experiment_id: ExperimentId,
        status: ExperimentStatus,
        occurred_at: i64,
        actor_id: Option<String>,
    ) -> Result<Self, ExperimentStatusError> {
        if actor_id
            .as_ref()
            .is_some_and(|actor| actor.trim().is_empty())
        {
            return Err(ExperimentStatusError::InvalidActor);
        }
        if status == ExperimentStatus::Planned {
            return Err(ExperimentStatusError::InitialStatusIsImplicit);
        }
        Ok(Self {
            id,
            experiment_id,
            status,
            occurred_at,
            actor_id,
        })
    }

    pub fn id(&self) -> &ExperimentStatusEventId {
        &self.id
    }
    pub fn experiment_id(&self) -> &ExperimentId {
        &self.experiment_id
    }
    pub fn status(&self) -> ExperimentStatus {
        self.status
    }
    pub fn occurred_at(&self) -> i64 {
        self.occurred_at
    }
    pub fn actor_id(&self) -> Option<&str> {
        self.actor_id.as_deref()
    }
}

/// Validates append-only lifecycle transitions and derives current status.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ExperimentStatusRegister {
    events: Vec<ExperimentStatusEvent>,
}

impl ExperimentStatusRegister {
    pub fn new(
        events: Vec<ExperimentStatusEvent>,
        experiments: &ExperimentRegister,
    ) -> Result<Self, ExperimentStatusError> {
        let mut ids = HashSet::with_capacity(events.len());
        let mut states: HashMap<ExperimentId, ExperimentStatus> = HashMap::new();
        let mut timestamps: HashMap<ExperimentId, i64> = HashMap::new();

        for event in &events {
            if !ids.insert(event.id.clone()) {
                return Err(ExperimentStatusError::DuplicateEventId);
            }
            experiments
                .experiment(&event.experiment_id)
                .map_err(|_| ExperimentStatusError::ExperimentNotFound)?;
            if timestamps
                .get(&event.experiment_id)
                .is_some_and(|last| event.occurred_at < *last)
            {
                return Err(ExperimentStatusError::TimestampRegression);
            }
            let previous = states
                .get(&event.experiment_id)
                .copied()
                .unwrap_or(ExperimentStatus::Planned);
            let allowed = matches!(
                (previous, event.status),
                (
                    ExperimentStatus::Planned,
                    ExperimentStatus::Running | ExperimentStatus::Cancelled
                ) | (
                    ExperimentStatus::Running,
                    ExperimentStatus::Suspended
                        | ExperimentStatus::Completed
                        | ExperimentStatus::Cancelled
                ) | (
                    ExperimentStatus::Suspended,
                    ExperimentStatus::Running | ExperimentStatus::Cancelled
                )
            );
            if !allowed {
                return Err(ExperimentStatusError::InvalidTransition);
            }
            states.insert(event.experiment_id.clone(), event.status);
            timestamps.insert(event.experiment_id.clone(), event.occurred_at);
        }
        Ok(Self { events })
    }

    pub fn events(&self) -> &[ExperimentStatusEvent] {
        &self.events
    }

    pub fn status(
        &self,
        experiment_id: &ExperimentId,
        experiments: &ExperimentRegister,
    ) -> Result<ExperimentStatus, ExperimentError> {
        experiments.experiment(experiment_id)?;
        Ok(self
            .events
            .iter()
            .rfind(|event| &event.experiment_id == experiment_id)
            .map(|event| event.status)
            .unwrap_or(ExperimentStatus::Planned))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        ExperimentalUnit, ExperimentalUnitId, MeasurementSubject, ProtocolDefinition, ProtocolId,
        ProtocolRegister, ProtocolStep,
    };

    fn experiments() -> ExperimentRegister {
        let protocol = ProtocolDefinition::new(
            ProtocolId::parse("protocol-status").unwrap(),
            1,
            "Lifecycle",
            vec![ProtocolStep::new(1, "Observe", "Record observation")],
        )
        .unwrap();
        let protocols = ProtocolRegister::new(vec![protocol]).unwrap();
        let experiment = crate::ExperimentRecord::new(
            ExperimentId::parse("experiment-status").unwrap(),
            "Lifecycle",
            ProtocolId::parse("protocol-status").unwrap(),
            1,
            100,
            None,
            vec![ExperimentalUnit::new(
                ExperimentalUnitId::parse("unit-status").unwrap(),
                MeasurementSubject::culture("opaque:culture").unwrap(),
                1,
            )],
        )
        .unwrap();
        ExperimentRegister::new(vec![experiment], &protocols).unwrap()
    }

    fn event(id: &str, status: ExperimentStatus, at: i64) -> ExperimentStatusEvent {
        ExperimentStatusEvent::new(
            ExperimentStatusEventId::parse(id).unwrap(),
            ExperimentId::parse("experiment-status").unwrap(),
            status,
            at,
            Some("operator".into()),
        )
        .unwrap()
    }

    #[test]
    fn lifecycle_starts_planned_and_allows_suspend_resume_then_complete() {
        let experiments = experiments();
        let register = ExperimentStatusRegister::new(
            vec![
                event("s1", ExperimentStatus::Running, 110),
                event("s2", ExperimentStatus::Suspended, 120),
                event("s3", ExperimentStatus::Running, 130),
                event("s4", ExperimentStatus::Completed, 140),
            ],
            &experiments,
        )
        .unwrap();
        assert_eq!(
            register.status(
                &ExperimentId::parse("experiment-status").unwrap(),
                &experiments
            ),
            Ok(ExperimentStatus::Completed)
        );
        let empty = ExperimentStatusRegister::new(vec![], &experiments).unwrap();
        assert_eq!(
            empty.status(
                &ExperimentId::parse("experiment-status").unwrap(),
                &experiments
            ),
            Ok(ExperimentStatus::Planned)
        );
    }

    #[test]
    fn lifecycle_rejects_terminal_resume_duplicate_ids_and_timestamp_regression() {
        let experiments = experiments();
        assert_eq!(
            ExperimentStatusRegister::new(
                vec![
                    event("s1", ExperimentStatus::Running, 110),
                    event("s2", ExperimentStatus::Completed, 120),
                    event("s3", ExperimentStatus::Running, 130),
                ],
                &experiments
            ),
            Err(ExperimentStatusError::InvalidTransition)
        );
        assert_eq!(
            ExperimentStatusRegister::new(
                vec![
                    event("s1", ExperimentStatus::Running, 110),
                    event("s1", ExperimentStatus::Suspended, 120),
                ],
                &experiments
            ),
            Err(ExperimentStatusError::DuplicateEventId)
        );
        assert_eq!(
            ExperimentStatusRegister::new(
                vec![
                    event("s1", ExperimentStatus::Running, 120),
                    event("s2", ExperimentStatus::Suspended, 110),
                ],
                &experiments
            ),
            Err(ExperimentStatusError::TimestampRegression)
        );
    }

    #[test]
    fn lifecycle_event_rejects_explicit_planned_and_blank_actor() {
        assert_eq!(
            ExperimentStatusEvent::new(
                ExperimentStatusEventId::parse("s1").unwrap(),
                ExperimentId::parse("experiment-status").unwrap(),
                ExperimentStatus::Planned,
                100,
                None,
            ),
            Err(ExperimentStatusError::InitialStatusIsImplicit)
        );
        assert_eq!(
            ExperimentStatusEvent::new(
                ExperimentStatusEventId::parse("s1").unwrap(),
                ExperimentId::parse("experiment-status").unwrap(),
                ExperimentStatus::Running,
                100,
                Some(" ".into()),
            ),
            Err(ExperimentStatusError::InvalidActor)
        );
    }
}
