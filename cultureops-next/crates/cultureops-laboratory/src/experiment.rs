//! Laboratory-owned experiment records with opaque biological subject references.

use std::collections::HashSet;
use std::fmt;

use crate::{MeasurementSubject, ProtocolId, ProtocolRegister};

/// Errors for laboratory experiment identities, records, and registers.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ExperimentError {
    InvalidIdentifier,
    InvalidTitle,
    InvalidProtocolVersion,
    InvalidDateRange,
    RequiresUnit,
    InvalidReplicate,
    DuplicateReplicate,
    DuplicateExperimentId,
    DuplicateExperimentalUnitId,
    ProtocolVersionNotFound,
    ExperimentNotFound,
}

/// Stable identity for one experiment.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct ExperimentId(String);

impl ExperimentId {
    pub fn parse(value: impl Into<String>) -> Result<Self, ExperimentError> {
        let value = value.into();
        if value.trim().is_empty() {
            return Err(ExperimentError::InvalidIdentifier);
        }
        Ok(Self(value))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ExperimentId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

/// Stable identity for one unit within an experiment.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct ExperimentalUnitId(String);

impl ExperimentalUnitId {
    pub fn parse(value: impl Into<String>) -> Result<Self, ExperimentError> {
        let value = value.into();
        if value.trim().is_empty() {
            return Err(ExperimentError::InvalidIdentifier);
        }
        Ok(Self(value))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ExperimentalUnitId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

/// One replicate and its opaque biological subject reference.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ExperimentalUnit {
    id: ExperimentalUnitId,
    subject: MeasurementSubject,
    replicate: u32,
}

impl ExperimentalUnit {
    pub fn new(id: ExperimentalUnitId, subject: MeasurementSubject, replicate: u32) -> Self {
        Self {
            id,
            subject,
            replicate,
        }
    }

    pub fn id(&self) -> &ExperimentalUnitId {
        &self.id
    }

    pub fn subject(&self) -> &MeasurementSubject {
        &self.subject
    }

    pub fn replicate(&self) -> u32 {
        self.replicate
    }
}

/// An experiment pins the exact immutable protocol revision it executes.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ExperimentRecord {
    id: ExperimentId,
    title: String,
    protocol_id: ProtocolId,
    protocol_version: u32,
    started_at: i64,
    ended_at: Option<i64>,
    units: Vec<ExperimentalUnit>,
}

impl ExperimentRecord {
    pub fn new(
        id: ExperimentId,
        title: impl Into<String>,
        protocol_id: ProtocolId,
        protocol_version: u32,
        started_at: i64,
        ended_at: Option<i64>,
        units: Vec<ExperimentalUnit>,
    ) -> Result<Self, ExperimentError> {
        let title = title.into();
        if title.trim().is_empty() {
            return Err(ExperimentError::InvalidTitle);
        }
        if protocol_version == 0 {
            return Err(ExperimentError::InvalidProtocolVersion);
        }
        if ended_at.is_some_and(|end| end < started_at) {
            return Err(ExperimentError::InvalidDateRange);
        }
        if units.is_empty() {
            return Err(ExperimentError::RequiresUnit);
        }
        let mut replicate_keys = HashSet::with_capacity(units.len());
        for unit in &units {
            if unit.replicate == 0 {
                return Err(ExperimentError::InvalidReplicate);
            }
            if !replicate_keys.insert((unit.subject.clone(), unit.replicate)) {
                return Err(ExperimentError::DuplicateReplicate);
            }
        }
        Ok(Self {
            id,
            title,
            protocol_id,
            protocol_version,
            started_at,
            ended_at,
            units,
        })
    }

    pub fn id(&self) -> &ExperimentId {
        &self.id
    }

    pub fn title(&self) -> &str {
        &self.title
    }

    pub fn protocol_id(&self) -> &ProtocolId {
        &self.protocol_id
    }

    pub fn protocol_version(&self) -> u32 {
        self.protocol_version
    }

    pub fn started_at(&self) -> i64 {
        self.started_at
    }

    pub fn ended_at(&self) -> Option<i64> {
        self.ended_at
    }

    pub fn units(&self) -> &[ExperimentalUnit] {
        &self.units
    }
}

/// Registry enforces local identity and protocol revision integrity only.
/// It deliberately does not resolve biological subject references.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ExperimentRegister {
    experiments: Vec<ExperimentRecord>,
}

impl ExperimentRegister {
    pub fn new(
        experiments: Vec<ExperimentRecord>,
        protocols: &ProtocolRegister,
    ) -> Result<Self, ExperimentError> {
        let mut experiment_ids = HashSet::with_capacity(experiments.len());
        let mut unit_ids = HashSet::new();
        for experiment in &experiments {
            if !experiment_ids.insert(experiment.id.clone()) {
                return Err(ExperimentError::DuplicateExperimentId);
            }
            protocols
                .version(&experiment.protocol_id, experiment.protocol_version)
                .map_err(|_| ExperimentError::ProtocolVersionNotFound)?;
            for unit in &experiment.units {
                if !unit_ids.insert(unit.id.clone()) {
                    return Err(ExperimentError::DuplicateExperimentalUnitId);
                }
            }
        }
        Ok(Self { experiments })
    }

    pub fn experiments(&self) -> &[ExperimentRecord] {
        &self.experiments
    }

    pub fn experiment(&self, id: &ExperimentId) -> Result<&ExperimentRecord, ExperimentError> {
        self.experiments
            .iter()
            .find(|item| &item.id == id)
            .ok_or(ExperimentError::ExperimentNotFound)
    }
}

// Tests-first contract for laboratory experiments and experimental units.

#[cfg(test)]
mod experiment_contract_tests {
    use super::{
        ExperimentError, ExperimentId, ExperimentRecord, ExperimentRegister, ExperimentalUnit,
        ExperimentalUnitId,
    };
    use crate::{
        MeasurementSubject, ProtocolDefinition, ProtocolId, ProtocolRegister, ProtocolStep,
    };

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
            ExperimentRecord::new(
                id.clone(),
                "  ",
                protocol.clone(),
                1,
                1,
                None,
                vec![unit("u1", MeasurementSubject::culture("c1").unwrap(), 1)]
            ),
            Err(ExperimentError::InvalidTitle)
        );
        assert_eq!(
            ExperimentRecord::new(
                id.clone(),
                "Title",
                protocol.clone(),
                0,
                1,
                None,
                vec![unit("u1", MeasurementSubject::culture("c1").unwrap(), 1)]
            ),
            Err(ExperimentError::InvalidProtocolVersion)
        );
        assert_eq!(
            ExperimentRecord::new(
                id.clone(),
                "Title",
                protocol.clone(),
                1,
                10,
                Some(9),
                vec![unit("u1", MeasurementSubject::culture("c1").unwrap(), 1)]
            ),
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
            vec![unit(
                "unit-1",
                MeasurementSubject::culture("not-resolved-here").unwrap(),
                1,
            )],
        )
        .unwrap();
        assert_eq!(
            ExperimentRegister::new(vec![item], &protocols()),
            Err(ExperimentError::ProtocolVersionNotFound)
        );
    }

    #[test]
    fn register_lookup_reports_a_missing_experiment() {
        let register = ExperimentRegister::new(
            vec![experiment(vec![unit(
                "unit-1",
                MeasurementSubject::culture("opaque:culture").unwrap(),
                1,
            )])],
            &protocols(),
        )
        .unwrap();
        assert_eq!(
            register.experiment(&ExperimentId::parse("missing").unwrap()),
            Err(ExperimentError::ExperimentNotFound)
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
        assert_eq!(
            ExperimentId::parse(" "),
            Err(ExperimentError::InvalidIdentifier)
        );
        assert_eq!(
            ExperimentalUnitId::parse(""),
            Err(ExperimentError::InvalidIdentifier)
        );
    }
}
