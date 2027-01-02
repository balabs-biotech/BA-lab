//! Cultivation-cycle lifecycle and harvest traceability owned by Mycology.
//!
//! A biological Culture is reusable inoculum identity; a CultivationCycle is
//! one substrate run. Laboratory material is retained as an opaque reference.
//! This module does not own stock, lots, equipment, or laboratory operations.

use crate::{CultureId, MaterialReference, StrainId};
use std::collections::HashSet;
use std::fmt;

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct CultivationCycleId(String);

impl CultivationCycleId {
    pub fn parse(value: impl Into<String>) -> Result<Self, CultivationCycleError> {
        let value = value.into();
        if value.trim().is_empty() || value.chars().any(char::is_control) {
            return Err(CultivationCycleError::InvalidCycleId);
        }
        Ok(Self(value))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for CultivationCycleId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct CultivationEventId(String);

impl CultivationEventId {
    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn parse(value: impl Into<String>) -> Result<Self, CultivationCycleError> {
        let value = value.into();
        if value.trim().is_empty() || value.chars().any(char::is_control) {
            return Err(CultivationCycleError::InvalidEventId);
        }
        Ok(Self(value))
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CultivationCycleStatus {
    Incubating,
    Fruiting,
    Quarantined,
    Closed,
    Aborted,
}

#[derive(Clone, Debug, PartialEq)]
pub enum CultivationEventKind {
    Inoculated,
    FruitingInitiated,
    HarvestRecorded {
        flush_number: u32,
        fresh_weight_g: f64,
    },
    ContaminationReported {
        observation: String,
    },
    Closed,
    Aborted {
        reason: Option<String>,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct CultivationEvent {
    id: CultivationEventId,
    occurred_at: i64,
    kind: CultivationEventKind,
}

impl CultivationEvent {
    pub fn id(&self) -> &CultivationEventId {
        &self.id
    }
    pub fn occurred_at(&self) -> i64 {
        self.occurred_at
    }
    pub fn kind(&self) -> &CultivationEventKind {
        &self.kind
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum CultivationCycleError {
    InvalidCycleId,
    InvalidEventId,
    InvalidTimestampOrder,
    DuplicateEventId,
    InvalidFlushNumber,
    InvalidHarvestWeight,
    InvalidObservation,
    InvalidReason,
    InvalidCatalogVersion,
    InvalidTransition,
}

impl fmt::Display for CultivationCycleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match self {
            Self::InvalidCycleId => "cultivation cycle identifier must not be blank",
            Self::InvalidEventId => "cultivation event identifier must not be blank",
            Self::InvalidTimestampOrder => "cultivation events must be chronological",
            Self::DuplicateEventId => "cultivation event identifiers must be unique",
            Self::InvalidFlushNumber => "flush numbers must be positive and sequential",
            Self::InvalidHarvestWeight => "fresh harvest weight must be finite and positive",
            Self::InvalidObservation => "contamination observation must not be blank",
            Self::InvalidReason => "abort reason must not be blank",
            Self::InvalidCatalogVersion => "catalogue version identifier must not be blank",
            Self::InvalidTransition => "operation is not valid in the current cycle state",
        };
        f.write_str(message)
    }
}

impl std::error::Error for CultivationCycleError {}

/// Immutable biological provenance selected from a versioned Mycology catalogue.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BiologicalStrainReference {
    catalog_version_id: String,
    strain_id: StrainId,
}

impl BiologicalStrainReference {
    pub fn new(
        catalog_version_id: impl Into<String>,
        strain_id: StrainId,
    ) -> Result<Self, CultivationCycleError> {
        let catalog_version_id = catalog_version_id.into();
        if catalog_version_id.trim().is_empty()
            || catalog_version_id.chars().any(char::is_control)
        {
            return Err(CultivationCycleError::InvalidCatalogVersion);
        }
        Ok(Self {
            catalog_version_id,
            strain_id,
        })
    }

    pub fn catalog_version_id(&self) -> &str {
        &self.catalog_version_id
    }

    pub fn strain_id(&self) -> &StrainId {
        &self.strain_id
    }
}

/// One physical substrate run seeded by a reusable biological culture.
#[derive(Clone, Debug, PartialEq)]
pub struct CultivationCycle {
    id: CultivationCycleId,
    inoculum_culture_id: CultureId,
    substrate_material: MaterialReference,
    biological_strain: Option<BiologicalStrainReference>,
    status: CultivationCycleStatus,
    events: Vec<CultivationEvent>,
    event_ids: HashSet<CultivationEventId>,
    last_flush_number: u32,
}

impl CultivationCycle {
    pub fn start(
        id: CultivationCycleId,
        inoculum_culture_id: CultureId,
        substrate_material: MaterialReference,
        inoculation_event_id: CultivationEventId,
        inoculated_at: i64,
    ) -> Result<Self, CultivationCycleError> {
        let event = CultivationEvent {
            id: inoculation_event_id.clone(),
            occurred_at: inoculated_at,
            kind: CultivationEventKind::Inoculated,
        };
        let mut event_ids = HashSet::new();
        event_ids.insert(inoculation_event_id);
        Ok(Self {
            id,
            inoculum_culture_id,
            substrate_material,
            biological_strain: None,
            status: CultivationCycleStatus::Incubating,
            events: vec![event],
            event_ids,
            last_flush_number: 0,
        })
    }

    pub fn id(&self) -> &CultivationCycleId {
        &self.id
    }
    /// Starts a cycle while pinning the exact immutable catalogue version and strain.
    pub fn start_with_biological_strain(
        id: CultivationCycleId,
        inoculum_culture_id: CultureId,
        substrate_material: MaterialReference,
        biological_strain: BiologicalStrainReference,
        inoculation_event_id: CultivationEventId,
        inoculated_at: i64,
    ) -> Result<Self, CultivationCycleError> {
        let mut cycle = Self::start(
            id,
            inoculum_culture_id,
            substrate_material,
            inoculation_event_id,
            inoculated_at,
        )?;
        cycle.biological_strain = Some(biological_strain);
        Ok(cycle)
    }

    pub fn inoculum_culture_id(&self) -> &CultureId {
        &self.inoculum_culture_id
    }
    pub fn substrate_material(&self) -> &MaterialReference {
        &self.substrate_material
    }
    pub fn biological_strain(&self) -> Option<&BiologicalStrainReference> {
        self.biological_strain.as_ref()
    }
    pub fn status(&self) -> CultivationCycleStatus {
        self.status
    }
    pub fn events(&self) -> &[CultivationEvent] {
        &self.events
    }
    pub fn last_flush_number(&self) -> u32 {
        self.last_flush_number
    }

    pub fn begin_fruiting(
        &mut self,
        event_id: CultivationEventId,
        at: i64,
    ) -> Result<(), CultivationCycleError> {
        if self.status != CultivationCycleStatus::Incubating {
            return Err(CultivationCycleError::InvalidTransition);
        }
        self.append(event_id, at, CultivationEventKind::FruitingInitiated)?;
        self.status = CultivationCycleStatus::Fruiting;
        Ok(())
    }

    pub fn record_harvest(
        &mut self,
        event_id: CultivationEventId,
        flush_number: u32,
        fresh_weight_g: f64,
        at: i64,
    ) -> Result<(), CultivationCycleError> {
        if self.status != CultivationCycleStatus::Fruiting {
            return Err(CultivationCycleError::InvalidTransition);
        }
        if flush_number == 0 || flush_number != self.last_flush_number + 1 {
            return Err(CultivationCycleError::InvalidFlushNumber);
        }
        if !fresh_weight_g.is_finite() || fresh_weight_g <= 0.0 {
            return Err(CultivationCycleError::InvalidHarvestWeight);
        }
        self.append(
            event_id,
            at,
            CultivationEventKind::HarvestRecorded {
                flush_number,
                fresh_weight_g,
            },
        )?;
        self.last_flush_number = flush_number;
        Ok(())
    }

    pub fn report_contamination(
        &mut self,
        event_id: CultivationEventId,
        observation: impl Into<String>,
        at: i64,
    ) -> Result<(), CultivationCycleError> {
        if !matches!(
            self.status,
            CultivationCycleStatus::Incubating | CultivationCycleStatus::Fruiting
        ) {
            return Err(CultivationCycleError::InvalidTransition);
        }
        let observation = observation.into();
        if observation.trim().is_empty() || observation.chars().any(char::is_control) {
            return Err(CultivationCycleError::InvalidObservation);
        }
        self.append(
            event_id,
            at,
            CultivationEventKind::ContaminationReported { observation },
        )?;
        self.status = CultivationCycleStatus::Quarantined;
        Ok(())
    }

    pub fn close(
        &mut self,
        event_id: CultivationEventId,
        at: i64,
    ) -> Result<(), CultivationCycleError> {
        if !matches!(
            self.status,
            CultivationCycleStatus::Incubating
                | CultivationCycleStatus::Fruiting
                | CultivationCycleStatus::Quarantined
        ) {
            return Err(CultivationCycleError::InvalidTransition);
        }
        self.append(event_id, at, CultivationEventKind::Closed)?;
        self.status = CultivationCycleStatus::Closed;
        Ok(())
    }

    pub fn abort(
        &mut self,
        event_id: CultivationEventId,
        reason: Option<String>,
        at: i64,
    ) -> Result<(), CultivationCycleError> {
        if !matches!(
            self.status,
            CultivationCycleStatus::Incubating
                | CultivationCycleStatus::Fruiting
                | CultivationCycleStatus::Quarantined
        ) {
            return Err(CultivationCycleError::InvalidTransition);
        }
        if reason
            .as_deref()
            .is_some_and(|value| value.trim().is_empty() || value.chars().any(char::is_control))
        {
            return Err(CultivationCycleError::InvalidReason);
        }
        self.append(event_id, at, CultivationEventKind::Aborted { reason })?;
        self.status = CultivationCycleStatus::Aborted;
        Ok(())
    }

    fn append(
        &mut self,
        id: CultivationEventId,
        occurred_at: i64,
        kind: CultivationEventKind,
    ) -> Result<(), CultivationCycleError> {
        if self
            .events
            .last()
            .is_some_and(|last| occurred_at < last.occurred_at)
        {
            return Err(CultivationCycleError::InvalidTimestampOrder);
        }
        if self.event_ids.contains(&id) {
            return Err(CultivationCycleError::DuplicateEventId);
        }
        self.event_ids.insert(id.clone());
        self.events.push(CultivationEvent {
            id,
            occurred_at,
            kind,
        });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(id: &str) -> CultivationEventId {
        CultivationEventId::parse(id).unwrap()
    }
    fn cycle() -> CultivationCycle {
        CultivationCycle::start(
            CultivationCycleId::parse("CYC-001").unwrap(),
            CultureId::parse("CUL-001").unwrap(),
            MaterialReference::new("MAT-SUBSTRATE-01").unwrap(),
            event("EVT-001"),
            100,
        )
        .unwrap()
    }

    #[test]
    fn cycle_is_distinct_from_reusable_inoculum_and_keeps_opaque_material_reference() {
        let cycle = cycle();
        assert_eq!(cycle.inoculum_culture_id().as_str(), "CUL-001");
        assert_eq!(cycle.substrate_material().as_str(), "MAT-SUBSTRATE-01");
        assert_eq!(cycle.status(), CultivationCycleStatus::Incubating);
    }

    #[test]
    fn cycle_records_multiple_sequential_flushes_and_closes() {
        let mut cycle = cycle();
        cycle.begin_fruiting(event("EVT-002"), 200).unwrap();
        cycle
            .record_harvest(event("EVT-003"), 1, 1250.0, 300)
            .unwrap();
        cycle
            .record_harvest(event("EVT-004"), 2, 840.5, 400)
            .unwrap();
        cycle.close(event("EVT-005"), 500).unwrap();

        assert_eq!(cycle.last_flush_number(), 2);
        assert_eq!(cycle.events().len(), 5);
        assert_eq!(cycle.status(), CultivationCycleStatus::Closed);
    }

    #[test]
    fn cycle_rejects_non_sequential_flushes_and_non_positive_or_non_finite_weights() {
        let mut cycle = cycle();
        cycle.begin_fruiting(event("EVT-002"), 200).unwrap();
        assert_eq!(
            cycle.record_harvest(event("EVT-003"), 2, 100.0, 300),
            Err(CultivationCycleError::InvalidFlushNumber)
        );
        assert_eq!(
            cycle.record_harvest(event("EVT-004"), 1, 0.0, 300),
            Err(CultivationCycleError::InvalidHarvestWeight)
        );
        assert_eq!(
            cycle.record_harvest(event("EVT-005"), 1, f64::NAN, 300),
            Err(CultivationCycleError::InvalidHarvestWeight)
        );
    }

    #[test]
    fn contamination_quarantines_cycle_and_prevents_further_harvests() {
        let mut cycle = cycle();
        cycle.begin_fruiting(event("EVT-002"), 200).unwrap();
        cycle
            .report_contamination(event("EVT-003"), "green growth observed", 300)
            .unwrap();
        assert_eq!(cycle.status(), CultivationCycleStatus::Quarantined);
        assert_eq!(
            cycle.record_harvest(event("EVT-004"), 1, 10.0, 400),
            Err(CultivationCycleError::InvalidTransition)
        );
        cycle.close(event("EVT-005"), 500).unwrap();
    }

    #[test]
    fn cycle_rejects_duplicate_event_ids_and_out_of_order_timestamps() {
        let mut cycle = cycle();
        assert_eq!(
            cycle.begin_fruiting(event("EVT-001"), 200),
            Err(CultivationCycleError::DuplicateEventId)
        );
        assert_eq!(
            cycle.begin_fruiting(event("EVT-002"), 99),
            Err(CultivationCycleError::InvalidTimestampOrder)
        );
        assert_eq!(cycle.status(), CultivationCycleStatus::Incubating);
        assert_eq!(cycle.events().len(), 1);
    }

    #[test]
    fn closed_and_aborted_cycles_are_terminal() {
        let mut closed = cycle();
        closed.close(event("EVT-002"), 200).unwrap();
        assert_eq!(
            closed.begin_fruiting(event("EVT-003"), 300),
            Err(CultivationCycleError::InvalidTransition)
        );

        let mut aborted = cycle();
        aborted
            .abort(event("EVT-002"), Some("contamination".into()), 200)
            .unwrap();
        assert_eq!(aborted.status(), CultivationCycleStatus::Aborted);
        assert_eq!(
            aborted.close(event("EVT-003"), 300),
            Err(CultivationCycleError::InvalidTransition)
        );
    }
}

/// In-memory validated register of independent substrate cultivation cycles.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CultivationRegister {
    cycles: Vec<CultivationCycle>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum CultivationRegisterError {
    DuplicateCycleId,
    CycleNotFound,
}

impl fmt::Display for CultivationRegisterError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DuplicateCycleId => f.write_str("cultivation cycle identifiers must be unique"),
            Self::CycleNotFound => f.write_str("cultivation cycle was not found"),
        }
    }
}

impl std::error::Error for CultivationRegisterError {}

impl CultivationRegister {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn cycles(&self) -> &[CultivationCycle] {
        &self.cycles
    }

    pub fn cycle(
        &self,
        id: &CultivationCycleId,
    ) -> Result<&CultivationCycle, CultivationRegisterError> {
        self.cycles
            .iter()
            .find(|cycle| cycle.id() == id)
            .ok_or(CultivationRegisterError::CycleNotFound)
    }

    pub fn cycle_mut(
        &mut self,
        id: &CultivationCycleId,
    ) -> Result<&mut CultivationCycle, CultivationRegisterError> {
        self.cycles
            .iter_mut()
            .find(|cycle| cycle.id() == id)
            .ok_or(CultivationRegisterError::CycleNotFound)
    }

    pub fn register(&mut self, cycle: CultivationCycle) -> Result<(), CultivationRegisterError> {
        if self
            .cycles
            .iter()
            .any(|existing| existing.id() == cycle.id())
        {
            return Err(CultivationRegisterError::DuplicateCycleId);
        }
        self.cycles.push(cycle);
        Ok(())
    }
}

#[cfg(test)]
mod register_tests {
    use super::*;

    fn cycle(id: &str, inoculum: &str) -> CultivationCycle {
        CultivationCycle::start(
            CultivationCycleId::parse(id).unwrap(),
            CultureId::parse(inoculum).unwrap(),
            MaterialReference::new("MAT-01").unwrap(),
            CultivationEventId::parse(format!("EVT-{id}")).unwrap(),
            1,
        )
        .unwrap()
    }

    #[test]
    fn register_keeps_cycles_independent_and_rejects_duplicate_ids() {
        let mut register = CultivationRegister::new();
        register.register(cycle("CYC-1", "CUL-A")).unwrap();
        register.register(cycle("CYC-2", "CUL-A")).unwrap();
        assert_eq!(register.cycles().len(), 2);
        assert_eq!(
            register
                .cycle(&CultivationCycleId::parse("CYC-2").unwrap())
                .unwrap()
                .inoculum_culture_id()
                .as_str(),
            "CUL-A"
        );
        assert_eq!(
            register.register(cycle("CYC-1", "CUL-B")),
            Err(CultivationRegisterError::DuplicateCycleId)
        );
    }

    #[test]
    fn register_reports_unknown_cycle_without_mutating_state() {
        let mut register = CultivationRegister::new();
        let missing = CultivationCycleId::parse("MISSING").unwrap();
        assert_eq!(
            register.cycle_mut(&missing),
            Err(CultivationRegisterError::CycleNotFound)
        );
        assert!(register.cycles().is_empty());
    }
}


#[cfg(test)]
mod biological_provenance_tests {
    use super::*;
    use crate::StrainId;

    #[test]
    fn cycle_can_pin_an_immutable_catalogue_version_and_strain_reference() {
        let cycle = CultivationCycle::start_with_biological_strain(
            CultivationCycleId::parse("CYC-PROVENANCE").unwrap(),
            CultureId::parse("CUL-TEST").unwrap(),
            MaterialReference::new("MAT-TEST").unwrap(),
            BiologicalStrainReference::new(
                "catalog-v3",
                StrainId::parse("STRAIN-TEST").unwrap(),
            )
            .unwrap(),
            CultivationEventId::parse("EVT-PROVENANCE").unwrap(),
            1,
        )
        .unwrap();

        let reference = cycle.biological_strain().unwrap();
        assert_eq!(reference.catalog_version_id(), "catalog-v3");
        assert_eq!(reference.strain_id().as_str(), "STRAIN-TEST");
    }

    #[test]
    fn legacy_cycle_creation_keeps_biological_provenance_absent() {
        let cycle = CultivationCycle::start(
            CultivationCycleId::parse("CYC-LEGACY").unwrap(),
            CultureId::parse("CUL-LEGACY").unwrap(),
            MaterialReference::new("MAT-LEGACY").unwrap(),
            CultivationEventId::parse("EVT-LEGACY").unwrap(),
            1,
        )
        .unwrap();

        assert!(cycle.biological_strain().is_none());
    }

    #[test]
    fn biological_provenance_rejects_blank_catalogue_version() {
        assert!(
            BiologicalStrainReference::new("  ", StrainId::parse("STRAIN-TEST").unwrap()).is_err()
        );
    }
}
