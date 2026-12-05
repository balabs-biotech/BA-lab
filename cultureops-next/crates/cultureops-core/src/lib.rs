//! CultureOps domain core.
//!
//! This crate is deliberately independent from UI, network, persistence and
//! Supabase. Domain rules live here; adapters translate external data into
//! these types.

use std::collections::{HashMap, HashSet};
use std::fmt;

pub use cultureops_mycology::{Culture, CultureId, MycologyIdError, Species, SpeciesId, Strain, StrainId};

mod application_context;
pub use application_context::*;

mod application_ports;
pub use application_ports::*;

mod application_services;
pub use application_services::*;

mod session_authentication;
pub use session_authentication::*;

mod measurement_payload;
pub use measurement_payload::*;

pub use cultureops_green_tech::*;

mod environmental_ports;
pub use environmental_ports::*;

mod production;
pub use production::*;

mod production_output;
pub use production_output::*;

mod stock_fulfillment;
pub use stock_fulfillment::*;

mod sync;
pub use sync::*;

mod sync_capabilities;
pub use sync_capabilities::*;

mod security;
pub use security::*;

macro_rules! string_id {
    ($name:ident) => {
        #[derive(Clone, Debug, Eq, Hash, PartialEq)]
        pub struct $name(String);

        impl $name {
            pub fn parse(value: impl Into<String>) -> Result<Self, DomainError> {
                let value = value.into();
                if value.trim().is_empty() {
                    return Err(DomainError::InvalidIdentifier);
                }
                Ok(Self(value))
            }

            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str(&self.0)
            }
        }
    };
}

string_id!(MaterialId);
string_id!(MaterialLotId);
string_id!(StockMovementId);
string_id!(StockReservationId);
string_id!(StockReservationEventId);
string_id!(StockAllocationId);
string_id!(StockAllocationEventId);
string_id!(ProductionOperationId);
string_id!(ProductionOperationEventId);
string_id!(ProductionOutputId);
string_id!(ProductionLossId);
string_id!(EventId);
string_id!(ObservationId);
string_id!(MeasurementId);
string_id!(ProtocolId);
string_id!(ExperimentId);
string_id!(ExperimentalUnitId);
string_id!(ProtocolStepExecutionId);
string_id!(ExperimentStatusEventId);
string_id!(ProtocolStepOutcomeAmendmentId);

/// Broad functional class of a material used to create or maintain a culture.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MaterialCategory {
    CultureMedium,
    Substrate,
    Spawn,
    Tissue,
    Reagent,
    Other,
}

/// A named material definition; lot-level stock tracking is a separate domain.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Material {
    pub id: MaterialId,
    pub name: String,
    pub category: MaterialCategory,
}

/// A culture instance carries biological identity and an explicit parent link.
/// A root culture has generation 0; each transfer-derived child increments it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CultureRecord {
    pub id: CultureId,
    pub strain_id: StrainId,
    pub material_id: MaterialId,
    pub parent_id: Option<CultureId>,
    pub generation: u32,
}

/// Validated catalogue plus culture instances, with stable input ordering.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CultureRegister {
    catalog: BiologicalCatalog,
    materials: Vec<Material>,
    cultures: Vec<CultureRecord>,
    material_positions: HashMap<MaterialId, usize>,
    culture_positions: HashMap<CultureId, usize>,
}

impl CultureRegister {
    pub fn new(
        catalog: BiologicalCatalog,
        materials: Vec<Material>,
        cultures: Vec<CultureRecord>,
    ) -> Result<Self, DomainError> {
        let mut material_positions = HashMap::with_capacity(materials.len());
        for (position, material) in materials.iter().enumerate() {
            if material.name.trim().is_empty() {
                return Err(DomainError::InvalidMaterialName);
            }
            if material_positions
                .insert(material.id.clone(), position)
                .is_some()
            {
                return Err(DomainError::DuplicateMaterialId);
            }
        }

        let mut culture_positions = HashMap::with_capacity(cultures.len());
        for (position, culture) in cultures.iter().enumerate() {
            if culture_positions
                .insert(culture.id.clone(), position)
                .is_some()
            {
                return Err(DomainError::DuplicateCultureId);
            }
        }

        for culture in &cultures {
            if catalog.strain(&culture.strain_id).is_err() {
                return Err(DomainError::StrainNotFoundForCulture {
                    culture: culture.id.clone(),
                    strain: culture.strain_id.clone(),
                });
            }
            if !material_positions.contains_key(&culture.material_id) {
                return Err(DomainError::MaterialNotFoundForCulture {
                    culture: culture.id.clone(),
                    material: culture.material_id.clone(),
                });
            }
            match culture.parent_id.as_ref() {
                None if culture.generation != 0 => {
                    return Err(DomainError::InvalidRootGeneration {
                        culture: culture.id.clone(),
                    });
                }
                Some(parent_id) => {
                    let parent_position = culture_positions.get(parent_id).ok_or_else(|| {
                        DomainError::MissingParent {
                            child: culture.id.clone(),
                            parent: parent_id.clone(),
                        }
                    })?;
                    let parent = &cultures[*parent_position];
                    if parent.strain_id != culture.strain_id {
                        return Err(DomainError::ParentStrainMismatch {
                            child: culture.id.clone(),
                            parent: parent.id.clone(),
                        });
                    }
                    let expected = parent.generation.checked_add(1).ok_or(
                        DomainError::GenerationOverflow {
                            parent: parent.id.clone(),
                        },
                    )?;
                    if culture.generation != expected {
                        return Err(DomainError::InvalidChildGeneration {
                            child: culture.id.clone(),
                            expected,
                            actual: culture.generation,
                        });
                    }
                }
                None => {}
            }
        }

        let lineage = cultures
            .iter()
            .map(|culture| Culture {
                id: culture.id.clone(),
                parent_id: culture.parent_id.clone(),
                generation: Some(culture.generation),
            })
            .collect::<Vec<_>>();
        Lineage::try_from(lineage)?;

        Ok(Self {
            catalog,
            materials,
            cultures,
            material_positions,
            culture_positions,
        })
    }

    pub fn catalog(&self) -> &BiologicalCatalog {
        &self.catalog
    }

    pub fn materials(&self) -> &[Material] {
        &self.materials
    }

    pub fn cultures(&self) -> &[CultureRecord] {
        &self.cultures
    }

    pub fn material(&self, id: &MaterialId) -> Result<&Material, DomainError> {
        self.material_positions
            .get(id)
            .map(|position| &self.materials[*position])
            .ok_or(DomainError::MaterialNotFound)
    }

    pub fn culture(&self, id: &CultureId) -> Result<&CultureRecord, DomainError> {
        self.culture_positions
            .get(id)
            .map(|position| &self.cultures[*position])
            .ok_or(DomainError::CultureNotFound)
    }
}

/// Domain event kinds are intentionally broad; protocol-specific payloads belong
/// in typed extensions rather than an unvalidated transport payload.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CultureEventKind {
    Created,
    Transferred,
    Stored,
    StatusChanged,
    SampleCollected,
    NoteRecorded,
}

/// A recorded fact about one culture. Private fields prevent in-place mutation.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CultureEvent {
    id: EventId,
    culture_id: CultureId,
    kind: CultureEventKind,
    occurred_at: i64,
    actor_id: Option<String>,
}

impl CultureEvent {
    pub fn new(
        id: EventId,
        culture_id: CultureId,
        kind: CultureEventKind,
        occurred_at: i64,
        actor_id: Option<String>,
    ) -> Result<Self, DomainError> {
        if actor_id
            .as_ref()
            .is_some_and(|value| value.trim().is_empty())
        {
            return Err(DomainError::InvalidActorIdentifier);
        }
        Ok(Self {
            id,
            culture_id,
            kind,
            occurred_at,
            actor_id,
        })
    }
    pub fn id(&self) -> &EventId {
        &self.id
    }
    pub fn culture_id(&self) -> &CultureId {
        &self.culture_id
    }
    pub fn kind(&self) -> CultureEventKind {
        self.kind
    }
    pub fn occurred_at(&self) -> i64 {
        self.occurred_at
    }
    pub fn actor_id(&self) -> Option<&str> {
        self.actor_id.as_deref()
    }
}

/// Validated event history; timeline queries sort by occurrence time and keep
/// input order for equal timestamps.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EventLog {
    events: Vec<CultureEvent>,
}

impl EventLog {
    pub fn new(events: Vec<CultureEvent>, register: &CultureRegister) -> Result<Self, DomainError> {
        let mut ids = HashSet::with_capacity(events.len());
        for event in &events {
            if !ids.insert(event.id.clone()) {
                return Err(DomainError::DuplicateEventId);
            }
            if event
                .actor_id
                .as_ref()
                .is_some_and(|value| value.trim().is_empty())
            {
                return Err(DomainError::InvalidActorIdentifier);
            }
            if register.culture(&event.culture_id).is_err() {
                return Err(DomainError::EventCultureNotFound {
                    event: event.id.clone(),
                    culture: event.culture_id.clone(),
                });
            }
        }
        Ok(Self { events })
    }
    pub fn events(&self) -> &[CultureEvent] {
        &self.events
    }
    pub fn event(&self, id: &EventId) -> Result<&CultureEvent, DomainError> {
        self.events
            .iter()
            .find(|event| &event.id == id)
            .ok_or_else(|| DomainError::LinkedEventNotFound(id.clone()))
    }
    pub fn for_culture(&self, culture_id: &CultureId) -> Vec<&CultureEvent> {
        let mut timeline = self
            .events
            .iter()
            .filter(|event| &event.culture_id == culture_id)
            .collect::<Vec<_>>();
        timeline.sort_by_key(|event| event.occurred_at);
        timeline
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Hash)]
pub struct EventSampleLink {
    event_id: EventId,
    sample_id: SampleId,
}

impl EventSampleLink {
    pub fn new(event_id: EventId, sample_id: SampleId) -> Self {
        Self {
            event_id,
            sample_id,
        }
    }
    pub fn event_id(&self) -> &EventId {
        &self.event_id
    }
    pub fn sample_id(&self) -> &SampleId {
        &self.sample_id
    }
}

/// Validated links joining a culture event to the sample it created or affected.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EventSampleLinkRegister {
    links: Vec<EventSampleLink>,
}

impl EventSampleLinkRegister {
    pub fn new(
        links: Vec<EventSampleLink>,
        events: &EventLog,
        samples: &SampleRegister,
    ) -> Result<Self, DomainError> {
        let mut unique = HashSet::with_capacity(links.len());
        for link in &links {
            if !unique.insert(link.clone()) {
                return Err(DomainError::DuplicateEventSampleLink);
            }
            let event = events.event(&link.event_id)?;
            let sample = samples
                .sample(&link.sample_id)
                .map_err(|_| DomainError::LinkedSampleNotFound(link.sample_id.clone()))?;
            if event.culture_id != *sample.culture_id() {
                return Err(DomainError::EventSampleCultureMismatch {
                    event: link.event_id.clone(),
                    sample: link.sample_id.clone(),
                });
            }
        }
        Ok(Self { links })
    }

    pub fn links(&self) -> &[EventSampleLink] {
        &self.links
    }

    pub fn for_event(&self, event_id: &EventId) -> Vec<&EventSampleLink> {
        self.links
            .iter()
            .filter(|link| &link.event_id == event_id)
            .collect()
    }

    pub fn for_sample(&self, sample_id: &SampleId) -> Vec<&EventSampleLink> {
        self.links
            .iter()
            .filter(|link| &link.sample_id == sample_id)
            .collect()
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Hash)]
pub struct ObservationEventLink {
    observation_id: ObservationId,
    event_id: EventId,
}
impl ObservationEventLink {
    pub fn new(observation_id: ObservationId, event_id: EventId) -> Self {
        Self {
            observation_id,
            event_id,
        }
    }
    pub fn observation_id(&self) -> &ObservationId {
        &self.observation_id
    }
    pub fn event_id(&self) -> &EventId {
        &self.event_id
    }
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ObservationEventLinkRegister {
    links: Vec<ObservationEventLink>,
}
impl ObservationEventLinkRegister {
    pub fn new(
        links: Vec<ObservationEventLink>,
        observations: &ObservationRegister,
        events: &EventLog,
        samples: &SampleRegister,
    ) -> Result<Self, DomainError> {
        let mut unique = HashSet::with_capacity(links.len());
        for link in &links {
            if !unique.insert(link.clone()) {
                return Err(DomainError::DuplicateEvidenceEventLink);
            }
            let observation = observations
                .observation(&link.observation_id)
                .map_err(|_| DomainError::LinkedObservationNotFound(link.observation_id.clone()))?;
            let event = events.event(&link.event_id)?;
            if !target_matches_culture(observation.target(), event.culture_id(), samples) {
                return Err(DomainError::ObservationEventCultureMismatch {
                    observation: link.observation_id.clone(),
                    event: link.event_id.clone(),
                });
            }
        }
        Ok(Self { links })
    }
    pub fn links(&self) -> &[ObservationEventLink] {
        &self.links
    }
    pub fn for_event(&self, id: &EventId) -> Vec<&ObservationEventLink> {
        self.links
            .iter()
            .filter(|link| &link.event_id == id)
            .collect()
    }
}
#[derive(Clone, Debug, Eq, PartialEq, Hash)]
pub struct MeasurementEventLink {
    measurement_id: MeasurementId,
    event_id: EventId,
}
impl MeasurementEventLink {
    pub fn new(measurement_id: MeasurementId, event_id: EventId) -> Self {
        Self {
            measurement_id,
            event_id,
        }
    }
    pub fn measurement_id(&self) -> &MeasurementId {
        &self.measurement_id
    }
    pub fn event_id(&self) -> &EventId {
        &self.event_id
    }
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MeasurementEventLinkRegister {
    links: Vec<MeasurementEventLink>,
}
impl MeasurementEventLinkRegister {
    pub fn new(
        links: Vec<MeasurementEventLink>,
        measurements: &MeasurementRegister,
        events: &EventLog,
        samples: &SampleRegister,
    ) -> Result<Self, DomainError> {
        let mut unique = HashSet::with_capacity(links.len());
        for link in &links {
            if !unique.insert(link.clone()) {
                return Err(DomainError::DuplicateEvidenceEventLink);
            }
            let measurement = measurements
                .measurements
                .iter()
                .find(|item| item.id() == &link.measurement_id)
                .ok_or_else(|| {
                    DomainError::LinkedMeasurementNotFound(link.measurement_id.clone())
                })?;
            let event = events.event(&link.event_id)?;
            if !target_matches_culture(measurement.target(), event.culture_id(), samples) {
                return Err(DomainError::MeasurementEventCultureMismatch {
                    measurement: link.measurement_id.clone(),
                    event: link.event_id.clone(),
                });
            }
        }
        Ok(Self { links })
    }
    pub fn links(&self) -> &[MeasurementEventLink] {
        &self.links
    }
    pub fn for_event(&self, id: &EventId) -> Vec<&MeasurementEventLink> {
        self.links
            .iter()
            .filter(|link| &link.event_id == id)
            .collect()
    }
}
fn target_matches_culture(
    target: &ObservationTarget,
    culture_id: &CultureId,
    samples: &SampleRegister,
) -> bool {
    match target {
        ObservationTarget::Culture(id) => id == culture_id,
        ObservationTarget::Sample(id) => samples
            .sample(id)
            .is_ok_and(|sample| sample.culture_id() == culture_id),
    }
}

/// One ordered action in an immutable protocol revision.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProtocolStep {
    number: u32,
    title: String,
    instruction: String,
}

impl ProtocolStep {
    pub fn new(number: u32, title: impl Into<String>, instruction: impl Into<String>) -> Self {
        Self {
            number,
            title: title.into(),
            instruction: instruction.into(),
        }
    }
    pub fn number(&self) -> u32 {
        self.number
    }
    pub fn title(&self) -> &str {
        &self.title
    }
    pub fn instruction(&self) -> &str {
        &self.instruction
    }
}

/// Immutable, explicitly versioned procedure. A revision is never edited in place.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProtocolDefinition {
    id: ProtocolId,
    version: u32,
    title: String,
    steps: Vec<ProtocolStep>,
}

impl ProtocolDefinition {
    pub fn new(
        id: ProtocolId,
        version: u32,
        title: impl Into<String>,
        steps: Vec<ProtocolStep>,
    ) -> Result<Self, DomainError> {
        let title = title.into();
        if version == 0 {
            return Err(DomainError::InvalidProtocolVersion);
        }
        if title.trim().is_empty() {
            return Err(DomainError::InvalidProtocolTitle);
        }
        if steps.is_empty() {
            return Err(DomainError::ProtocolRequiresStep);
        }
        for (index, step) in steps.iter().enumerate() {
            let expected =
                u32::try_from(index + 1).map_err(|_| DomainError::InvalidProtocolStepOrder)?;
            if step.number != expected {
                return Err(DomainError::InvalidProtocolStepOrder);
            }
            if step.title.trim().is_empty() {
                return Err(DomainError::InvalidProtocolStepTitle);
            }
            if step.instruction.trim().is_empty() {
                return Err(DomainError::InvalidProtocolStepInstruction);
            }
        }
        Ok(Self {
            id,
            version,
            title,
            steps,
        })
    }
    pub fn id(&self) -> &ProtocolId {
        &self.id
    }
    pub fn version(&self) -> u32 {
        self.version
    }
    pub fn title(&self) -> &str {
        &self.title
    }
    pub fn steps(&self) -> &[ProtocolStep] {
        &self.steps
    }
}

/// Registry of immutable protocol revisions, uniquely keyed by (protocol id, version).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProtocolRegister {
    protocols: Vec<ProtocolDefinition>,
    positions: HashMap<(ProtocolId, u32), usize>,
}

impl ProtocolRegister {
    pub fn new(protocols: Vec<ProtocolDefinition>) -> Result<Self, DomainError> {
        let mut positions = HashMap::with_capacity(protocols.len());
        for (index, protocol) in protocols.iter().enumerate() {
            let key = (protocol.id.clone(), protocol.version);
            if positions.insert(key, index).is_some() {
                return Err(DomainError::DuplicateProtocolVersion);
            }
        }
        Ok(Self {
            protocols,
            positions,
        })
    }
    pub fn protocols(&self) -> &[ProtocolDefinition] {
        &self.protocols
    }
    pub fn version(
        &self,
        id: &ProtocolId,
        version: u32,
    ) -> Result<&ProtocolDefinition, DomainError> {
        self.positions
            .get(&(id.clone(), version))
            .map(|index| &self.protocols[*index])
            .ok_or(DomainError::ProtocolVersionNotFound)
    }
}

/// One biological experimental unit and its replicate number.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ExperimentalUnit {
    id: ExperimentalUnitId,
    target: ObservationTarget,
    replicate: u32,
}

impl ExperimentalUnit {
    pub fn new(id: ExperimentalUnitId, target: ObservationTarget, replicate: u32) -> Self {
        Self {
            id,
            target,
            replicate,
        }
    }
    pub fn id(&self) -> &ExperimentalUnitId {
        &self.id
    }
    pub fn target(&self) -> &ObservationTarget {
        &self.target
    }
    pub fn replicate(&self) -> u32 {
        self.replicate
    }
}

/// An experiment pins the exact protocol revision used, not merely its moving ID.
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
    ) -> Result<Self, DomainError> {
        let title = title.into();
        if title.trim().is_empty() {
            return Err(DomainError::InvalidExperimentTitle);
        }
        if protocol_version == 0 {
            return Err(DomainError::InvalidProtocolVersion);
        }
        if ended_at.is_some_and(|end| end < started_at) {
            return Err(DomainError::InvalidExperimentDateRange);
        }
        if units.is_empty() {
            return Err(DomainError::ExperimentRequiresUnit);
        }
        if units.iter().any(|unit| unit.replicate == 0) {
            return Err(DomainError::InvalidExperimentalReplicate);
        }
        let mut replicate_keys = HashSet::with_capacity(units.len());
        for unit in &units {
            if !replicate_keys.insert((unit.target.clone(), unit.replicate)) {
                return Err(DomainError::DuplicateExperimentalReplicate);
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

/// Validated experiment collection with protocol and biological-target references.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ExperimentRegister {
    experiments: Vec<ExperimentRecord>,
}

impl ExperimentRegister {
    pub fn new(
        experiments: Vec<ExperimentRecord>,
        protocols: &ProtocolRegister,
        cultures: &CultureRegister,
        samples: &SampleRegister,
    ) -> Result<Self, DomainError> {
        let mut experiment_ids = HashSet::with_capacity(experiments.len());
        let mut unit_ids = HashSet::new();
        for experiment in &experiments {
            if !experiment_ids.insert(experiment.id.clone()) {
                return Err(DomainError::DuplicateExperimentId);
            }
            protocols.version(&experiment.protocol_id, experiment.protocol_version)?;
            for unit in &experiment.units {
                if !unit_ids.insert(unit.id.clone()) {
                    return Err(DomainError::DuplicateExperimentalUnitId);
                }
                let exists = match unit.target() {
                    ObservationTarget::Culture(id) => cultures.culture(id).is_ok(),
                    ObservationTarget::Sample(id) => samples.sample(id).is_ok(),
                };
                if !exists {
                    return Err(DomainError::ExperimentalUnitTargetNotFound);
                }
            }
        }
        Ok(Self { experiments })
    }

    pub fn experiments(&self) -> &[ExperimentRecord] {
        &self.experiments
    }
    pub fn experiment(&self, id: &ExperimentId) -> Result<&ExperimentRecord, DomainError> {
        self.experiments
            .iter()
            .find(|item| &item.id == id)
            .ok_or(DomainError::ExperimentNotFound)
    }
}

/// Connects an experimental unit to the culture event that establishes its origin.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct ExperimentOriginLink {
    experiment_id: ExperimentId,
    unit_id: ExperimentalUnitId,
    event_id: EventId,
}

impl ExperimentOriginLink {
    pub fn new(
        experiment_id: ExperimentId,
        unit_id: ExperimentalUnitId,
        event_id: EventId,
    ) -> Self {
        Self {
            experiment_id,
            unit_id,
            event_id,
        }
    }

    pub fn experiment_id(&self) -> &ExperimentId {
        &self.experiment_id
    }
    pub fn unit_id(&self) -> &ExperimentalUnitId {
        &self.unit_id
    }
    pub fn event_id(&self) -> &EventId {
        &self.event_id
    }
}

/// Validated origin links resolve sample-based units back to their source culture.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ExperimentOriginLinkRegister {
    links: Vec<ExperimentOriginLink>,
}

impl ExperimentOriginLinkRegister {
    pub fn new(
        links: Vec<ExperimentOriginLink>,
        experiments: &ExperimentRegister,
        events: &EventLog,
        samples: &SampleRegister,
    ) -> Result<Self, DomainError> {
        let mut unique = HashSet::with_capacity(links.len());
        for link in &links {
            if !unique.insert(link.clone()) {
                return Err(DomainError::DuplicateExperimentOriginLink);
            }
            let experiment = experiments.experiment(&link.experiment_id)?;
            let unit = experiment
                .units()
                .iter()
                .find(|unit| unit.id() == &link.unit_id)
                .ok_or(DomainError::ExperimentalUnitNotFound)?;
            let event = events.event(&link.event_id)?;
            let unit_culture = match unit.target() {
                ObservationTarget::Culture(culture_id) => culture_id,
                ObservationTarget::Sample(sample_id) => samples.sample(sample_id)?.culture_id(),
            };
            if unit_culture != event.culture_id() {
                return Err(DomainError::ExperimentOriginTargetMismatch);
            }
        }
        Ok(Self { links })
    }

    pub fn links(&self) -> &[ExperimentOriginLink] {
        &self.links
    }

    pub fn for_unit(
        &self,
        experiment_id: &ExperimentId,
        unit_id: &ExperimentalUnitId,
    ) -> Vec<&ExperimentOriginLink> {
        self.links
            .iter()
            .filter(|link| &link.experiment_id == experiment_id && &link.unit_id == unit_id)
            .collect()
    }

    pub fn for_event(&self, event_id: &EventId) -> Vec<&ExperimentOriginLink> {
        self.links
            .iter()
            .filter(|link| &link.event_id == event_id)
            .collect()
    }
}

/// A typed reference to an immutable qualitative or quantitative evidence record.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub enum ExperimentEvidence {
    Observation(ObservationId),
    Measurement(MeasurementId),
}

/// Associates evidence with the experimental unit whose biological target it describes.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct ExperimentEvidenceLink {
    experiment_id: ExperimentId,
    unit_id: ExperimentalUnitId,
    evidence: ExperimentEvidence,
}

impl ExperimentEvidenceLink {
    pub fn observation(
        experiment_id: ExperimentId,
        unit_id: ExperimentalUnitId,
        observation_id: ObservationId,
    ) -> Self {
        Self {
            experiment_id,
            unit_id,
            evidence: ExperimentEvidence::Observation(observation_id),
        }
    }

    pub fn measurement(
        experiment_id: ExperimentId,
        unit_id: ExperimentalUnitId,
        measurement_id: MeasurementId,
    ) -> Self {
        Self {
            experiment_id,
            unit_id,
            evidence: ExperimentEvidence::Measurement(measurement_id),
        }
    }

    pub fn experiment_id(&self) -> &ExperimentId {
        &self.experiment_id
    }
    pub fn unit_id(&self) -> &ExperimentalUnitId {
        &self.unit_id
    }
    pub fn evidence(&self) -> &ExperimentEvidence {
        &self.evidence
    }
}

/// Validated provenance links from experiment units to their recorded evidence.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ExperimentEvidenceLinkRegister {
    links: Vec<ExperimentEvidenceLink>,
}

impl ExperimentEvidenceLinkRegister {
    pub fn new(
        links: Vec<ExperimentEvidenceLink>,
        experiments: &ExperimentRegister,
        observations: &ObservationRegister,
        measurements: &MeasurementRegister,
    ) -> Result<Self, DomainError> {
        let mut unique = HashSet::with_capacity(links.len());
        for link in &links {
            if !unique.insert(link.clone()) {
                return Err(DomainError::DuplicateExperimentEvidenceLink);
            }
            let experiment = experiments.experiment(&link.experiment_id)?;
            let unit = experiment
                .units()
                .iter()
                .find(|unit| unit.id() == &link.unit_id)
                .ok_or(DomainError::ExperimentalUnitNotFound)?;
            let evidence_target = match &link.evidence {
                ExperimentEvidence::Observation(id) => observations
                    .observation(id)
                    .map_err(|_| DomainError::LinkedObservationNotFound(id.clone()))?
                    .target(),
                ExperimentEvidence::Measurement(id) => measurements
                    .measurements()
                    .iter()
                    .find(|item| item.id() == id)
                    .ok_or_else(|| DomainError::LinkedMeasurementNotFound(id.clone()))?
                    .target(),
            };
            if unit.target() != evidence_target {
                return Err(DomainError::ExperimentEvidenceTargetMismatch);
            }
        }
        Ok(Self { links })
    }

    pub fn links(&self) -> &[ExperimentEvidenceLink] {
        &self.links
    }

    pub fn for_unit(
        &self,
        experiment_id: &ExperimentId,
        unit_id: &ExperimentalUnitId,
    ) -> Vec<&ExperimentEvidenceLink> {
        self.links
            .iter()
            .filter(|link| &link.experiment_id == experiment_id && &link.unit_id == unit_id)
            .collect()
    }

    pub fn for_experiment(&self, experiment_id: &ExperimentId) -> Vec<&ExperimentEvidenceLink> {
        self.links
            .iter()
            .filter(|link| &link.experiment_id == experiment_id)
            .collect()
    }
}

/// Associates a scientific record with the exact protocol-step execution that produced it.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct ExecutionEvidenceLink {
    outcome_id: ProtocolStepExecutionId,
    evidence: ExperimentEvidence,
}

impl ExecutionEvidenceLink {
    pub fn observation(outcome_id: ProtocolStepExecutionId, observation_id: ObservationId) -> Self {
        Self {
            outcome_id,
            evidence: ExperimentEvidence::Observation(observation_id),
        }
    }

    pub fn measurement(outcome_id: ProtocolStepExecutionId, measurement_id: MeasurementId) -> Self {
        Self {
            outcome_id,
            evidence: ExperimentEvidence::Measurement(measurement_id),
        }
    }

    pub fn outcome_id(&self) -> &ProtocolStepExecutionId {
        &self.outcome_id
    }
    pub fn evidence(&self) -> &ExperimentEvidence {
        &self.evidence
    }
}

/// Validated links from an exact protocol-step outcome to its scientific evidence.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ExecutionEvidenceLinkRegister {
    links: Vec<ExecutionEvidenceLink>,
}

impl ExecutionEvidenceLinkRegister {
    pub fn new(
        links: Vec<ExecutionEvidenceLink>,
        outcomes: &ProtocolExecutionRegister,
        experiments: &ExperimentRegister,
        observations: &ObservationRegister,
        measurements: &MeasurementRegister,
    ) -> Result<Self, DomainError> {
        let mut unique = HashSet::with_capacity(links.len());
        for link in &links {
            if !unique.insert(link.clone()) {
                return Err(DomainError::DuplicateExecutionEvidenceLink);
            }
            let outcome = outcomes
                .outcomes()
                .iter()
                .find(|item| item.id() == &link.outcome_id)
                .ok_or(DomainError::ExecutionOutcomeNotFound)?;
            let experiment = experiments.experiment(outcome.experiment_id())?;
            let unit = experiment
                .units()
                .iter()
                .find(|item| item.id() == outcome.unit_id())
                .ok_or(DomainError::ExecutionUnitNotFound)?;
            let evidence_target = match &link.evidence {
                ExperimentEvidence::Observation(id) => observations
                    .observation(id)
                    .map_err(|_| DomainError::LinkedObservationNotFound(id.clone()))?
                    .target(),
                ExperimentEvidence::Measurement(id) => measurements
                    .measurements()
                    .iter()
                    .find(|item| item.id() == id)
                    .ok_or_else(|| DomainError::LinkedMeasurementNotFound(id.clone()))?
                    .target(),
            };
            if unit.target() != evidence_target {
                return Err(DomainError::ExecutionEvidenceTargetMismatch);
            }
        }
        Ok(Self { links })
    }

    pub fn links(&self) -> &[ExecutionEvidenceLink] {
        &self.links
    }

    pub fn for_outcome(&self, outcome_id: &ProtocolStepExecutionId) -> Vec<&ExecutionEvidenceLink> {
        self.links
            .iter()
            .filter(|link| &link.outcome_id == outcome_id)
            .collect()
    }

    pub fn for_evidence(&self, evidence: &ExperimentEvidence) -> Vec<&ExecutionEvidenceLink> {
        self.links
            .iter()
            .filter(|link| &link.evidence == evidence)
            .collect()
    }
}

/// Final recorded outcome for one step of one experimental unit.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProtocolStepStatus {
    Completed,
    Skipped,
    Blocked,
}

/// Immutable step outcome; a later correction should be represented by an explicit audit record.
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
    // This constructor mirrors the complete immutable domain record.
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
    ) -> Result<Self, DomainError> {
        if step_number == 0 {
            return Err(DomainError::InvalidProtocolStepOrder);
        }
        if actor_id
            .as_ref()
            .is_some_and(|value| value.trim().is_empty())
        {
            return Err(DomainError::InvalidActorIdentifier);
        }
        if note.as_ref().is_some_and(|value| value.trim().is_empty()) {
            return Err(DomainError::InvalidObservationValue);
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

/// Validates outcomes against the experiment's exact, immutable protocol revision.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProtocolExecutionRegister {
    outcomes: Vec<ProtocolStepOutcome>,
}

impl ProtocolExecutionRegister {
    pub fn new(
        outcomes: Vec<ProtocolStepOutcome>,
        experiments: &ExperimentRegister,
        protocols: &ProtocolRegister,
    ) -> Result<Self, DomainError> {
        let mut ids = HashSet::with_capacity(outcomes.len());
        let mut completed_steps = HashSet::with_capacity(outcomes.len());
        for outcome in &outcomes {
            if !ids.insert(outcome.id.clone()) {
                return Err(DomainError::DuplicateProtocolStepOutcomeId);
            }
            let experiment = experiments
                .experiment(&outcome.experiment_id)
                .map_err(|_| DomainError::ExecutionExperimentNotFound)?;
            if !experiment
                .units
                .iter()
                .any(|unit| unit.id == outcome.unit_id)
            {
                return Err(DomainError::ExecutionUnitNotFound);
            }
            let protocol =
                protocols.version(&experiment.protocol_id, experiment.protocol_version)?;
            if !protocol
                .steps
                .iter()
                .any(|step| step.number == outcome.step_number)
            {
                return Err(DomainError::ExecutionStepNotFound);
            }
            if !completed_steps.insert((
                outcome.experiment_id.clone(),
                outcome.unit_id.clone(),
                outcome.step_number,
            )) {
                return Err(DomainError::DuplicateProtocolStepOutcome);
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
        let mut result: Vec<&ProtocolStepOutcome> = self
            .outcomes
            .iter()
            .filter(|item| &item.experiment_id == experiment_id && &item.unit_id == unit_id)
            .collect();
        result.sort_by_key(|item| item.step_number);
        result
    }

    /// Derives progress from recorded outcomes across every unit and pinned protocol step.
    pub fn progress_for_experiment(
        &self,
        experiment_id: &ExperimentId,
        experiments: &ExperimentRegister,
        protocols: &ProtocolRegister,
        amendments: &ProtocolStepOutcomeAmendmentRegister,
    ) -> Result<ExperimentProgress, DomainError> {
        let experiment = experiments.experiment(experiment_id)?;
        let protocol = protocols.version(&experiment.protocol_id, experiment.protocol_version)?;
        let total_steps = experiment.units.len() * protocol.steps.len();
        let mut completed = 0;
        let mut skipped = 0;
        let mut blocked = 0;
        for outcome in self
            .outcomes
            .iter()
            .filter(|item| &item.experiment_id == experiment_id)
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
            pending_steps: total_steps - recorded,
        })
    }
}

/// An append-only correction to an original protocol step outcome.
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
    ) -> Result<Self, DomainError> {
        let reason = reason.into();
        if reason.trim().is_empty() {
            return Err(DomainError::InvalidAmendmentReason);
        }
        if actor_id
            .as_ref()
            .is_some_and(|actor| actor.trim().is_empty())
        {
            return Err(DomainError::InvalidActorIdentifier);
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

/// Validates linear amendment chains; original outcomes remain unchanged.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProtocolStepOutcomeAmendmentRegister {
    amendments: Vec<ProtocolStepOutcomeAmendment>,
}

impl ProtocolStepOutcomeAmendmentRegister {
    pub fn new(
        amendments: Vec<ProtocolStepOutcomeAmendment>,
        outcomes: &ProtocolExecutionRegister,
    ) -> Result<Self, DomainError> {
        let originals: HashMap<ProtocolStepExecutionId, i64> = outcomes
            .outcomes
            .iter()
            .map(|outcome| (outcome.id.clone(), outcome.recorded_at))
            .collect();
        let mut ids = HashSet::with_capacity(amendments.len());
        let mut by_id: HashMap<ProtocolStepOutcomeAmendmentId, (ProtocolStepExecutionId, i64)> =
            HashMap::new();
        let mut roots = HashSet::new();
        let mut superseded = HashSet::new();

        for amendment in &amendments {
            if !ids.insert(amendment.id.clone()) {
                return Err(DomainError::DuplicateAmendmentId);
            }
            let original_at = originals
                .get(&amendment.outcome_id)
                .ok_or(DomainError::AmendedOutcomeNotFound)?;
            if amendment.recorded_at < *original_at {
                return Err(DomainError::AmendmentTimestampRegression);
            }
            match &amendment.supersedes {
                None => {
                    if !roots.insert(amendment.outcome_id.clone()) {
                        return Err(DomainError::AmendmentChainConflict);
                    }
                }
                Some(parent_id) => {
                    let (parent_outcome, parent_at) = by_id
                        .get(parent_id)
                        .ok_or(DomainError::AmendmentParentNotFound)?;
                    if parent_outcome != &amendment.outcome_id {
                        return Err(DomainError::AmendmentChainMismatch);
                    }
                    if amendment.recorded_at < *parent_at {
                        return Err(DomainError::AmendmentTimestampRegression);
                    }
                    if !superseded.insert(parent_id.clone()) {
                        return Err(DomainError::AmendmentChainConflict);
                    }
                }
            }
            by_id.insert(
                amendment.id.clone(),
                (amendment.outcome_id.clone(), amendment.recorded_at),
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
            .filter(|item| &item.outcome_id == outcome_id)
            .collect()
    }

    pub fn effective_status(&self, outcome: &ProtocolStepOutcome) -> ProtocolStepStatus {
        self.amendments
            .iter()
            .rfind(|item| item.outcome_id == outcome.id)
            .map(|item| item.status)
            .unwrap_or(outcome.status)
    }
}

/// A deterministic summary; pending steps are derived, never persisted.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ExperimentProgress {
    pub total_steps: usize,
    pub completed_steps: usize,
    pub skipped_steps: usize,
    pub blocked_steps: usize,
    pub pending_steps: usize,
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

/// Append-only status transition. The initial Planned state is implicit.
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
    ) -> Result<Self, DomainError> {
        if actor_id
            .as_ref()
            .is_some_and(|actor| actor.trim().is_empty())
        {
            return Err(DomainError::InvalidActorIdentifier);
        }
        if status == ExperimentStatus::Planned {
            return Err(DomainError::InvalidExperimentStatusTransition);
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

/// Validates append-only lifecycle transitions and derives the current status.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ExperimentStatusRegister {
    events: Vec<ExperimentStatusEvent>,
}

impl ExperimentStatusRegister {
    pub fn new(
        events: Vec<ExperimentStatusEvent>,
        experiments: &ExperimentRegister,
    ) -> Result<Self, DomainError> {
        let mut ids = HashSet::with_capacity(events.len());
        let mut states: HashMap<ExperimentId, ExperimentStatus> = HashMap::new();
        let mut timestamps: HashMap<ExperimentId, i64> = HashMap::new();
        for event in &events {
            if !ids.insert(event.id.clone()) {
                return Err(DomainError::DuplicateExperimentStatusEventId);
            }
            if experiments.experiment(&event.experiment_id).is_err() {
                return Err(DomainError::ExperimentNotFound);
            }
            if timestamps
                .get(&event.experiment_id)
                .is_some_and(|last| event.occurred_at < *last)
            {
                return Err(DomainError::ExperimentStatusTimestampRegression);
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
                return Err(DomainError::InvalidExperimentStatusTransition);
            }
            states.insert(event.experiment_id.clone(), event.status);
            timestamps.insert(event.experiment_id.clone(), event.occurred_at);
        }
        Ok(Self { events })
    }

    pub fn events(&self) -> &[ExperimentStatusEvent] {
        &self.events
    }

    /// Returns Planned when no transition has yet been recorded for this identifier.
    pub fn status(
        &self,
        experiment_id: &ExperimentId,
        experiments: &ExperimentRegister,
    ) -> Result<ExperimentStatus, DomainError> {
        experiments.experiment(experiment_id)?;
        Ok(self
            .events
            .iter()
            .rfind(|event| &event.experiment_id == experiment_id)
            .map(|event| event.status)
            .unwrap_or(ExperimentStatus::Planned))
    }
}

/// Compatibility façade for the biological catalogue now owned by cultureops-mycology.
/// The legacy DomainError surface is preserved while new consumers use the Mycology crate directly.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BiologicalCatalog {
    inner: cultureops_mycology::BiologicalCatalog,
}

impl BiologicalCatalog {
    pub fn new(species: Vec<Species>, strains: Vec<Strain>) -> Result<Self, DomainError> {
        let inner =
            cultureops_mycology::BiologicalCatalog::new(species, strains).map_err(|error| {
                match error {
                    cultureops_mycology::MycologyCatalogError::InvalidScientificName => {
                        DomainError::InvalidScientificName
                    }
                    cultureops_mycology::MycologyCatalogError::InvalidStrainDesignation => {
                        DomainError::InvalidStrainDesignation
                    }
                    cultureops_mycology::MycologyCatalogError::DuplicateSpeciesId => {
                        DomainError::DuplicateSpeciesId
                    }
                    cultureops_mycology::MycologyCatalogError::DuplicateStrainId => {
                        DomainError::DuplicateStrainId
                    }
                    cultureops_mycology::MycologyCatalogError::SpeciesNotFound { strain, species } => {
                        DomainError::SpeciesNotFound { strain, species }
                    }
                    cultureops_mycology::MycologyCatalogError::SpeciesNotFoundForLookup => {
                        DomainError::SpeciesNotFoundForLookup
                    }
                    cultureops_mycology::MycologyCatalogError::StrainNotFound => {
                        DomainError::StrainNotFound
                    }
                }
            })?;
        Ok(Self { inner })
    }

    pub fn species(&self) -> &[Species] {
        self.inner.species()
    }

    pub fn strains(&self) -> &[Strain] {
        self.inner.strains()
    }

    pub fn species_by_id(&self, id: &SpeciesId) -> Result<&Species, DomainError> {
        self.inner
            .species_by_id(id)
            .map_err(|_| DomainError::SpeciesNotFoundForLookup)
    }

    pub fn strain(&self, id: &StrainId) -> Result<&Strain, DomainError> {
        self.inner
            .strain(id)
            .map_err(|_| DomainError::StrainNotFound)
    }
}

/// A received inventory lot for one catalogue material.
#[derive(Clone, Debug, PartialEq)]
pub struct MaterialLot {
    id: MaterialLotId,
    material_id: MaterialId,
    lot_code: String,
    received_at: i64,
    expires_at: Option<i64>,
    quantity: f64,
    unit_code: String,
}

impl MaterialLot {
    pub fn new(
        id: MaterialLotId,
        material_id: MaterialId,
        lot_code: impl Into<String>,
        received_at: i64,
        expires_at: Option<i64>,
        quantity: f64,
        unit_code: impl Into<String>,
    ) -> Result<Self, DomainError> {
        let lot_code = lot_code.into();
        let unit_code = unit_code.into();
        if lot_code.trim().is_empty() {
            return Err(DomainError::InvalidMaterialLotCode);
        }
        if !quantity.is_finite() || quantity <= 0.0 {
            return Err(DomainError::InvalidMaterialLotQuantity);
        }
        if unit_code.trim().is_empty() {
            return Err(DomainError::InvalidMaterialLotUnit);
        }
        if expires_at.is_some_and(|expiry| expiry < received_at) {
            return Err(DomainError::MaterialLotExpiryBeforeReceipt);
        }
        Ok(Self {
            id,
            material_id,
            lot_code,
            received_at,
            expires_at,
            quantity,
            unit_code,
        })
    }

    pub fn id(&self) -> &MaterialLotId {
        &self.id
    }
    pub fn material_id(&self) -> &MaterialId {
        &self.material_id
    }
    pub fn lot_code(&self) -> &str {
        &self.lot_code
    }
    pub fn received_at(&self) -> i64 {
        self.received_at
    }
    pub fn expires_at(&self) -> Option<i64> {
        self.expires_at
    }
    pub fn quantity(&self) -> f64 {
        self.quantity
    }
    pub fn unit_code(&self) -> &str {
        &self.unit_code
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct MaterialLotRegister {
    lots: Vec<MaterialLot>,
    positions: HashMap<MaterialLotId, usize>,
}

impl MaterialLotRegister {
    pub fn new(lots: Vec<MaterialLot>, materials: &CultureRegister) -> Result<Self, DomainError> {
        let mut positions = HashMap::with_capacity(lots.len());
        for (position, lot) in lots.iter().enumerate() {
            materials.material(&lot.material_id)?;
            if positions.insert(lot.id.clone(), position).is_some() {
                return Err(DomainError::DuplicateMaterialLotId);
            }
        }
        Ok(Self { lots, positions })
    }

    pub fn lots(&self) -> &[MaterialLot] {
        &self.lots
    }
    pub fn lot(&self, id: &MaterialLotId) -> Result<&MaterialLot, DomainError> {
        self.positions
            .get(id)
            .map(|position| &self.lots[*position])
            .ok_or(DomainError::MaterialLotNotFound)
    }
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct CultureMaterialLotLink {
    culture_id: CultureId,
    lot_id: MaterialLotId,
}

impl CultureMaterialLotLink {
    pub fn new(culture_id: CultureId, lot_id: MaterialLotId) -> Self {
        Self { culture_id, lot_id }
    }
    pub fn culture_id(&self) -> &CultureId {
        &self.culture_id
    }
    pub fn lot_id(&self) -> &MaterialLotId {
        &self.lot_id
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CultureMaterialLotLinkRegister {
    links: Vec<CultureMaterialLotLink>,
}

impl CultureMaterialLotLinkRegister {
    pub fn new(
        links: Vec<CultureMaterialLotLink>,
        cultures: &CultureRegister,
        lots: &MaterialLotRegister,
    ) -> Result<Self, DomainError> {
        let mut unique = HashSet::with_capacity(links.len());
        for link in &links {
            if !unique.insert(link.clone()) {
                return Err(DomainError::DuplicateCultureMaterialLotLink);
            }
            let culture = cultures.culture(&link.culture_id)?;
            let lot = lots
                .lot(&link.lot_id)
                .map_err(|_| DomainError::LinkedMaterialLotNotFound(link.lot_id.clone()))?;
            if culture.material_id != lot.material_id {
                return Err(DomainError::CultureMaterialLotMismatch);
            }
        }
        Ok(Self { links })
    }

    pub fn links(&self) -> &[CultureMaterialLotLink] {
        &self.links
    }
    pub fn for_culture(&self, culture_id: &CultureId) -> Vec<&CultureMaterialLotLink> {
        self.links
            .iter()
            .filter(|link| &link.culture_id == culture_id)
            .collect()
    }
    pub fn for_lot(&self, lot_id: &MaterialLotId) -> Vec<&CultureMaterialLotLink> {
        self.links
            .iter()
            .filter(|link| &link.lot_id == lot_id)
            .collect()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StockMovementKind {
    Consumed,
    Lost,
    Adjustment,
}

/// Immutable quantity delta. Consumption and loss are negative; adjustments
/// may be positive or negative and always require an audit reason.
#[derive(Clone, Debug, PartialEq)]
pub struct StockMovement {
    id: StockMovementId,
    lot_id: MaterialLotId,
    kind: StockMovementKind,
    quantity_delta: f64,
    occurred_at: i64,
    reason: Option<String>,
}

impl StockMovement {
    pub fn new(
        id: StockMovementId,
        lot_id: MaterialLotId,
        kind: StockMovementKind,
        quantity_delta: f64,
        occurred_at: i64,
        reason: Option<String>,
    ) -> Result<Self, DomainError> {
        if !quantity_delta.is_finite()
            || quantity_delta == 0.0
            || (kind != StockMovementKind::Adjustment && quantity_delta >= 0.0)
        {
            return Err(DomainError::InvalidStockMovementDelta);
        }
        if kind == StockMovementKind::Adjustment
            && reason
                .as_ref()
                .map_or(true, |value| value.trim().is_empty())
        {
            return Err(DomainError::InvalidStockMovementReason);
        }
        Ok(Self {
            id,
            lot_id,
            kind,
            quantity_delta,
            occurred_at,
            reason,
        })
    }

    pub fn id(&self) -> &StockMovementId {
        &self.id
    }
    pub fn lot_id(&self) -> &MaterialLotId {
        &self.lot_id
    }
    pub fn kind(&self) -> StockMovementKind {
        self.kind
    }
    pub fn quantity_delta(&self) -> f64 {
        self.quantity_delta
    }
    pub fn occurred_at(&self) -> i64 {
        self.occurred_at
    }
    pub fn reason(&self) -> Option<&str> {
        self.reason.as_deref()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct StockLedger {
    movements: Vec<StockMovement>,
}

impl StockLedger {
    pub fn new(
        mut movements: Vec<StockMovement>,
        lots: &MaterialLotRegister,
    ) -> Result<Self, DomainError> {
        let mut unique = HashSet::with_capacity(movements.len());
        for movement in &movements {
            if !unique.insert(movement.id.clone()) {
                return Err(DomainError::DuplicateStockMovementId);
            }
            lots.lot(&movement.lot_id)
                .map_err(|_| DomainError::LinkedMaterialLotNotFound(movement.lot_id.clone()))?;
        }
        movements.sort_by_key(|movement| movement.occurred_at);
        let mut balances: HashMap<MaterialLotId, f64> = HashMap::new();
        for movement in &movements {
            let lot = lots.lot(&movement.lot_id)?;
            if movement.occurred_at < lot.received_at {
                return Err(DomainError::StockMovementBeforeReceipt);
            }
            let balance = balances
                .entry(movement.lot_id.clone())
                .or_insert(lot.quantity);
            *balance += movement.quantity_delta;
            if *balance < -f64::EPSILON {
                return Err(DomainError::StockBalanceWouldBecomeNegative);
            }
        }
        Ok(Self { movements })
    }

    pub fn movements(&self) -> &[StockMovement] {
        &self.movements
    }

    pub fn movements_for_lot(&self, lot_id: &MaterialLotId) -> Vec<&StockMovement> {
        self.movements
            .iter()
            .filter(|movement| &movement.lot_id == lot_id)
            .collect()
    }

    pub fn balance_at(
        &self,
        lot_id: &MaterialLotId,
        lots: &MaterialLotRegister,
        at: i64,
    ) -> Result<f64, DomainError> {
        let lot = lots.lot(lot_id)?;
        Ok(self
            .movements
            .iter()
            .filter(|movement| &movement.lot_id == lot_id && movement.occurred_at <= at)
            .fold(lot.quantity, |balance, movement| {
                balance + movement.quantity_delta
            }))
    }

    pub fn balance(
        &self,
        lot_id: &MaterialLotId,
        lots: &MaterialLotRegister,
    ) -> Result<f64, DomainError> {
        let lot = lots.lot(lot_id)?;
        Ok(self
            .movements
            .iter()
            .filter(|movement| &movement.lot_id == lot_id)
            .fold(lot.quantity, |balance, movement| {
                balance + movement.quantity_delta
            }))
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StockReservationEventKind {
    Reserved,
    Released,
}

#[derive(Clone, Debug, PartialEq)]
pub struct StockReservationEvent {
    id: StockReservationEventId,
    reservation_id: StockReservationId,
    lot_id: MaterialLotId,
    kind: StockReservationEventKind,
    quantity: f64,
    occurred_at: i64,
}

impl StockReservationEvent {
    pub fn new(
        id: StockReservationEventId,
        reservation_id: StockReservationId,
        lot_id: MaterialLotId,
        kind: StockReservationEventKind,
        quantity: f64,
        occurred_at: i64,
    ) -> Result<Self, DomainError> {
        if !quantity.is_finite()
            || (kind == StockReservationEventKind::Reserved && quantity <= 0.0)
            || (kind == StockReservationEventKind::Released && quantity != 0.0)
        {
            return Err(DomainError::InvalidStockReservationQuantity);
        }
        Ok(Self {
            id,
            reservation_id,
            lot_id,
            kind,
            quantity: if kind == StockReservationEventKind::Reserved {
                quantity
            } else {
                0.0
            },
            occurred_at,
        })
    }

    pub fn id(&self) -> &StockReservationEventId {
        &self.id
    }
    pub fn reservation_id(&self) -> &StockReservationId {
        &self.reservation_id
    }
    pub fn lot_id(&self) -> &MaterialLotId {
        &self.lot_id
    }
    pub fn kind(&self) -> StockReservationEventKind {
        self.kind
    }
    pub fn quantity(&self) -> f64 {
        self.quantity
    }
    pub fn occurred_at(&self) -> i64 {
        self.occurred_at
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct StockReservationRegister {
    events: Vec<StockReservationEvent>,
    active: HashMap<StockReservationId, (MaterialLotId, f64)>,
}

impl StockReservationRegister {
    pub fn new(
        mut events: Vec<StockReservationEvent>,
        lots: &MaterialLotRegister,
        stock: &StockLedger,
    ) -> Result<Self, DomainError> {
        let mut event_ids = HashSet::with_capacity(events.len());
        let mut seen_reservations = HashSet::new();
        let mut active: HashMap<StockReservationId, (MaterialLotId, f64)> = HashMap::new();
        events.sort_by_key(|event| event.occurred_at);
        for event in &events {
            if !event_ids.insert(event.id.clone()) {
                return Err(DomainError::DuplicateStockReservationEventId);
            }
            let lot = lots
                .lot(&event.lot_id)
                .map_err(|_| DomainError::LinkedMaterialLotNotFound(event.lot_id.clone()))?;
            if event.occurred_at < lot.received_at {
                return Err(DomainError::StockMovementBeforeReceipt);
            }
            match event.kind {
                StockReservationEventKind::Reserved => {
                    if !seen_reservations.insert(event.reservation_id.clone()) {
                        return Err(DomainError::DuplicateStockReservationId);
                    }
                    let already_reserved: f64 = active
                        .values()
                        .filter(|(lot_id, _)| lot_id == &event.lot_id)
                        .map(|(_, quantity)| *quantity)
                        .sum();
                    let on_hand = stock.balance_at(&event.lot_id, lots, event.occurred_at)?;
                    if event.quantity() > on_hand - already_reserved + f64::EPSILON {
                        return Err(DomainError::StockReservationExceedsAvailable);
                    }
                    active.insert(
                        event.reservation_id.clone(),
                        (event.lot_id.clone(), event.quantity()),
                    );
                }
                StockReservationEventKind::Released => {
                    let Some((reserved_lot, _)) = active.remove(&event.reservation_id) else {
                        return Err(DomainError::StockReservationNotActive);
                    };
                    if reserved_lot != event.lot_id {
                        return Err(DomainError::StockReservationLotMismatch);
                    }
                }
            }
        }
        // A later physical stock movement must not consume quantity already
        // held by an active reservation. Check every point where either ledger changes.
        let mut checkpoints: Vec<i64> = events.iter().map(|event| event.occurred_at).collect();
        checkpoints.extend(
            stock
                .movements()
                .iter()
                .map(|movement| movement.occurred_at),
        );
        checkpoints.sort_unstable();
        checkpoints.dedup();
        for checkpoint in checkpoints {
            let mut held: HashMap<StockReservationId, (MaterialLotId, f64)> = HashMap::new();
            for event in events
                .iter()
                .filter(|event| event.occurred_at <= checkpoint)
            {
                match event.kind {
                    StockReservationEventKind::Reserved => {
                        held.insert(
                            event.reservation_id.clone(),
                            (event.lot_id.clone(), event.quantity()),
                        );
                    }
                    StockReservationEventKind::Released => {
                        held.remove(&event.reservation_id);
                    }
                }
            }
            let mut held_by_lot: HashMap<MaterialLotId, f64> = HashMap::new();
            for (lot_id, quantity) in held.values() {
                *held_by_lot.entry(lot_id.clone()).or_insert(0.0) += quantity;
            }
            for (lot_id, held_quantity) in held_by_lot {
                if held_quantity > stock.balance_at(&lot_id, lots, checkpoint)? + f64::EPSILON {
                    return Err(DomainError::StockReservationExceedsAvailable);
                }
            }
        }
        Ok(Self { events, active })
    }

    pub fn events(&self) -> &[StockReservationEvent] {
        &self.events
    }

    pub fn reserved_quantity(&self, lot_id: &MaterialLotId) -> f64 {
        self.active
            .values()
            .filter(|(active_lot, _)| active_lot == lot_id)
            .map(|(_, quantity)| *quantity)
            .sum()
    }

    pub fn available_quantity(
        &self,
        lot_id: &MaterialLotId,
        lots: &MaterialLotRegister,
        stock: &StockLedger,
    ) -> Result<f64, DomainError> {
        Ok(stock.balance(lot_id, lots)? - self.reserved_quantity(lot_id))
    }

    pub fn is_active(&self, reservation_id: &StockReservationId) -> bool {
        self.active.contains_key(reservation_id)
    }

    pub fn active_reservation_at(
        &self,
        reservation_id: &StockReservationId,
        at: i64,
    ) -> Option<(MaterialLotId, f64)> {
        let mut active = None;
        for event in self
            .events
            .iter()
            .filter(|event| &event.reservation_id == reservation_id && event.occurred_at <= at)
        {
            match event.kind {
                StockReservationEventKind::Reserved => {
                    active = Some((event.lot_id.clone(), event.quantity()));
                }
                StockReservationEventKind::Released => active = None,
            }
        }
        active
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StockAllocationEventKind {
    Allocated,
    Released,
}

#[derive(Clone, Debug, PartialEq)]
pub struct StockAllocationEvent {
    id: StockAllocationEventId,
    allocation_id: StockAllocationId,
    reservation_id: StockReservationId,
    operation_id: ProductionOperationId,
    kind: StockAllocationEventKind,
    quantity: f64,
    occurred_at: i64,
}

impl StockAllocationEvent {
    pub fn new(
        id: StockAllocationEventId,
        allocation_id: StockAllocationId,
        reservation_id: StockReservationId,
        operation_id: ProductionOperationId,
        kind: StockAllocationEventKind,
        quantity: f64,
        occurred_at: i64,
    ) -> Result<Self, DomainError> {
        if !quantity.is_finite()
            || (kind == StockAllocationEventKind::Allocated && quantity <= 0.0)
            || (kind == StockAllocationEventKind::Released && quantity != 0.0)
        {
            return Err(DomainError::InvalidStockAllocationQuantity);
        }
        Ok(Self {
            id,
            allocation_id,
            reservation_id,
            operation_id,
            kind,
            quantity,
            occurred_at,
        })
    }

    pub fn id(&self) -> &StockAllocationEventId {
        &self.id
    }
    pub fn allocation_id(&self) -> &StockAllocationId {
        &self.allocation_id
    }
    pub fn reservation_id(&self) -> &StockReservationId {
        &self.reservation_id
    }
    pub fn operation_id(&self) -> &ProductionOperationId {
        &self.operation_id
    }
    pub fn kind(&self) -> StockAllocationEventKind {
        self.kind
    }
    pub fn quantity(&self) -> f64 {
        self.quantity
    }
    pub fn occurred_at(&self) -> i64 {
        self.occurred_at
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct StockAllocationRegister {
    events: Vec<StockAllocationEvent>,
    active: HashMap<StockAllocationId, (StockReservationId, ProductionOperationId, f64)>,
}

impl StockAllocationRegister {
    pub fn new(
        mut events: Vec<StockAllocationEvent>,
        reservations: &StockReservationRegister,
    ) -> Result<Self, DomainError> {
        let mut event_ids = HashSet::with_capacity(events.len());
        let mut seen_allocations = HashSet::new();
        let mut active: HashMap<
            StockAllocationId,
            (StockReservationId, ProductionOperationId, f64),
        > = HashMap::new();
        events.sort_by_key(|event| event.occurred_at);
        for event in &events {
            if !event_ids.insert(event.id.clone()) {
                return Err(DomainError::DuplicateStockAllocationEventId);
            }
            match event.kind {
                StockAllocationEventKind::Allocated => {
                    let Some((_, reserved_quantity)) = reservations
                        .active_reservation_at(&event.reservation_id, event.occurred_at)
                    else {
                        return Err(DomainError::StockAllocationReservationNotActive);
                    };
                    if !seen_allocations.insert(event.allocation_id.clone()) {
                        return Err(DomainError::DuplicateStockAllocationId);
                    }
                    let already_allocated: f64 = active
                        .values()
                        .filter(|(reservation_id, _, _)| reservation_id == &event.reservation_id)
                        .map(|(_, _, quantity)| *quantity)
                        .sum();
                    if already_allocated + event.quantity > reserved_quantity + f64::EPSILON {
                        return Err(DomainError::StockAllocationExceedsReservation);
                    }
                    active.insert(
                        event.allocation_id.clone(),
                        (
                            event.reservation_id.clone(),
                            event.operation_id.clone(),
                            event.quantity,
                        ),
                    );
                }
                StockAllocationEventKind::Released => {
                    let Some((reservation_id, operation_id, _)) =
                        active.remove(&event.allocation_id)
                    else {
                        return Err(DomainError::StockAllocationReservationNotActive);
                    };
                    if reservation_id != event.reservation_id || operation_id != event.operation_id
                    {
                        return Err(DomainError::StockAllocationOperationMismatch);
                    }
                }
            }
        }

        // Allocations must not outlive the reservation that backs them.
        let mut checkpoints: Vec<i64> = events.iter().map(|event| event.occurred_at).collect();
        checkpoints.extend(reservations.events().iter().map(|event| event.occurred_at));
        checkpoints.sort_unstable();
        checkpoints.dedup();
        for checkpoint in checkpoints {
            let mut active_at_checkpoint: HashMap<
                StockAllocationId,
                (StockReservationId, ProductionOperationId, f64),
            > = HashMap::new();
            for event in events
                .iter()
                .filter(|event| event.occurred_at <= checkpoint)
            {
                match event.kind {
                    StockAllocationEventKind::Allocated => {
                        active_at_checkpoint.insert(
                            event.allocation_id.clone(),
                            (
                                event.reservation_id.clone(),
                                event.operation_id.clone(),
                                event.quantity,
                            ),
                        );
                    }
                    StockAllocationEventKind::Released => {
                        active_at_checkpoint.remove(&event.allocation_id);
                    }
                }
            }
            for (reservation_id, _, _) in active_at_checkpoint.values() {
                if reservations
                    .active_reservation_at(reservation_id, checkpoint)
                    .is_none()
                {
                    return Err(DomainError::StockAllocationReservationNotActive);
                }
            }
        }
        Ok(Self { events, active })
    }

    pub fn events(&self) -> &[StockAllocationEvent] {
        &self.events
    }

    pub fn allocated_quantity(&self, operation_id: &ProductionOperationId) -> f64 {
        self.active
            .values()
            .filter(|(_, active_operation, _)| active_operation == operation_id)
            .map(|(_, _, quantity)| *quantity)
            .sum()
    }

    pub fn allocations_for_operation(
        &self,
        operation_id: &ProductionOperationId,
    ) -> Vec<&StockAllocationEvent> {
        self.events
            .iter()
            .filter(|event| {
                event.kind == StockAllocationEventKind::Allocated
                    && &event.operation_id == operation_id
                    && self.active.contains_key(&event.allocation_id)
            })
            .collect()
    }

    pub fn allocated_from_reservation(&self, reservation_id: &StockReservationId) -> f64 {
        self.active
            .values()
            .filter(|(active_reservation, _, _)| active_reservation == reservation_id)
            .map(|(_, _, quantity)| *quantity)
            .sum()
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum DomainError {
    InvalidIdentifier,
    DuplicateCultureId,
    MissingParent {
        child: CultureId,
        parent: CultureId,
    },
    SelfParent,
    LineageCycle,
    CultureNotFound,
    DuplicateSpeciesId,
    DuplicateStrainId,
    InvalidScientificName,
    InvalidStrainDesignation,
    SpeciesNotFound {
        strain: StrainId,
        species: SpeciesId,
    },
    SpeciesNotFoundForLookup,
    StrainNotFound,
    DuplicateMaterialId,
    InvalidMaterialName,
    DuplicateMaterialLotId,
    InvalidMaterialLotCode,
    InvalidMaterialLotQuantity,
    InvalidMaterialLotUnit,
    MaterialLotExpiryBeforeReceipt,
    MaterialLotNotFound,
    LinkedMaterialLotNotFound(MaterialLotId),
    CultureMaterialLotMismatch,
    DuplicateCultureMaterialLotLink,
    InvalidStockMovementDelta,
    InvalidStockMovementReason,
    StockMovementBeforeReceipt,
    StockBalanceWouldBecomeNegative,
    DuplicateStockMovementId,
    InvalidStockReservationQuantity,
    DuplicateStockReservationEventId,
    DuplicateStockReservationId,
    StockReservationNotActive,
    StockReservationLotMismatch,
    StockReservationExceedsAvailable,
    InvalidStockAllocationQuantity,
    DuplicateStockAllocationEventId,
    DuplicateStockAllocationId,
    StockAllocationReservationNotActive,
    StockAllocationOperationMismatch,
    StockAllocationExceedsReservation,
    MaterialNotFound,
    StrainNotFoundForCulture {
        culture: CultureId,
        strain: StrainId,
    },
    MaterialNotFoundForCulture {
        culture: CultureId,
        material: MaterialId,
    },
    InvalidRootGeneration {
        culture: CultureId,
    },
    InvalidChildGeneration {
        child: CultureId,
        expected: u32,
        actual: u32,
    },
    ParentStrainMismatch {
        child: CultureId,
        parent: CultureId,
    },
    GenerationOverflow {
        parent: CultureId,
    },
    DuplicateEventId,
    InvalidActorIdentifier,
    EventCultureNotFound {
        event: EventId,
        culture: CultureId,
    },
    DuplicateSampleId,
    SampleCultureNotFound {
        sample: SampleId,
        culture: CultureId,
    },
    SampleParentNotFound {
        sample: SampleId,
        parent: SampleId,
    },
    SampleParentCultureMismatch {
        sample: SampleId,
        parent: SampleId,
    },
    SampleLineageCycle,
    SampleNotFound(SampleId),
    DuplicateObservationId,
    InvalidObservationValue,
    ObservationCultureNotFound {
        observation: ObservationId,
        culture: CultureId,
    },
    ObservationSampleNotFound {
        observation: ObservationId,
        sample: SampleId,
    },
    ObservationNotFound,
    DuplicateMeasurementId,
    InvalidMeasurementValue,
    InvalidMeasurementVariable,
    InvalidMeasurementUnit,
    InvalidMeasurementMethod,
    InvalidMeasurementInstrument,
    MeasurementCultureNotFound {
        measurement: MeasurementId,
        culture: CultureId,
    },
    MeasurementSampleNotFound {
        measurement: MeasurementId,
        sample: SampleId,
    },
    LinkedEventNotFound(EventId),
    LinkedSampleNotFound(SampleId),
    EventSampleCultureMismatch {
        event: EventId,
        sample: SampleId,
    },
    DuplicateEventSampleLink,
    LinkedObservationNotFound(ObservationId),
    LinkedMeasurementNotFound(MeasurementId),
    ObservationEventCultureMismatch {
        observation: ObservationId,
        event: EventId,
    },
    MeasurementEventCultureMismatch {
        measurement: MeasurementId,
        event: EventId,
    },
    DuplicateEvidenceEventLink,
    InvalidProtocolVersion,
    InvalidProtocolTitle,
    ProtocolRequiresStep,
    InvalidProtocolStepOrder,
    InvalidProtocolStepTitle,
    InvalidProtocolStepInstruction,
    DuplicateProtocolVersion,
    ProtocolVersionNotFound,
    InvalidExperimentTitle,
    InvalidExperimentDateRange,
    ExperimentRequiresUnit,
    DuplicateExperimentId,
    DuplicateExperimentalUnitId,
    InvalidExperimentalReplicate,
    DuplicateExperimentalReplicate,
    ExperimentalUnitTargetNotFound,
    ExperimentNotFound,
    ExecutionExperimentNotFound,
    ExecutionUnitNotFound,
    ExecutionStepNotFound,
    DuplicateProtocolStepOutcome,
    DuplicateExperimentStatusEventId,
    InvalidExperimentStatusTransition,
    ExperimentStatusTimestampRegression,
    DuplicateProtocolStepOutcomeId,
    InvalidAmendmentReason,
    AmendedOutcomeNotFound,
    AmendmentParentNotFound,
    AmendmentChainConflict,
    AmendmentChainMismatch,
    AmendmentTimestampRegression,
    DuplicateAmendmentId,
    ExperimentalUnitNotFound,
    ExperimentEvidenceTargetMismatch,
    DuplicateExperimentEvidenceLink,
    ExecutionOutcomeNotFound,
    ExecutionEvidenceTargetMismatch,
    DuplicateExecutionEvidenceLink,
    ExperimentOriginTargetMismatch,
    DuplicateExperimentOriginLink,
}

impl fmt::Display for DomainError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidIdentifier => write!(formatter, "identifier must not be blank"),
            Self::DuplicateCultureId => write!(formatter, "culture identifiers must be unique"),
            Self::MissingParent { child, parent } => {
                write!(formatter, "parent {parent} of culture {child} does not exist")
            }
            Self::SelfParent => write!(formatter, "a culture cannot be its own parent"),
            Self::LineageCycle => write!(formatter, "biological lineage cannot contain a cycle"),
            Self::CultureNotFound => write!(formatter, "culture was not found in this lineage"),
            Self::DuplicateSpeciesId => write!(formatter, "species identifiers must be unique"),
            Self::DuplicateStrainId => write!(formatter, "strain identifiers must be unique"),
            Self::InvalidScientificName => write!(formatter, "scientific name must not be blank"),
            Self::InvalidStrainDesignation => write!(formatter, "strain designation must not be blank"),
            Self::SpeciesNotFound { strain, species } => {
                write!(formatter, "species {species} referenced by strain {strain} does not exist")
            }
            Self::SpeciesNotFoundForLookup => write!(formatter, "species was not found in this catalog"),
            Self::StrainNotFound => write!(formatter, "strain was not found in this catalog"),
            Self::DuplicateMaterialId => write!(formatter, "material identifiers must be unique"),
            Self::InvalidMaterialName => write!(formatter, "material name must not be blank"),
            Self::DuplicateMaterialLotId => write!(formatter, "material lot identifiers must be unique"),
            Self::InvalidMaterialLotCode => write!(formatter, "material lot code must not be blank"),
            Self::InvalidMaterialLotQuantity => write!(formatter, "material lot quantity must be finite and greater than zero"),
            Self::InvalidMaterialLotUnit => write!(formatter, "material lot unit code must not be blank"),
            Self::MaterialLotExpiryBeforeReceipt => write!(formatter, "material lot expiry cannot precede receipt"),
            Self::MaterialLotNotFound => write!(formatter, "material lot was not found in this register"),
            Self::LinkedMaterialLotNotFound(id) => write!(formatter, "material lot {id} referenced by culture link does not exist"),
            Self::CultureMaterialLotMismatch => write!(formatter, "culture and material lot must reference the same material definition"),
            Self::DuplicateCultureMaterialLotLink => write!(formatter, "culture-to-material-lot links must be unique"),
            Self::InvalidStockMovementDelta => write!(formatter, "stock movement delta has an invalid sign or is not finite"),
            Self::InvalidStockMovementReason => write!(formatter, "stock adjustments require a nonblank reason"),
            Self::StockMovementBeforeReceipt => write!(formatter, "stock movement cannot precede lot receipt"),
            Self::StockBalanceWouldBecomeNegative => write!(formatter, "stock movement would make the lot balance negative"),
            Self::DuplicateStockMovementId => write!(formatter, "stock movement identifiers must be unique"),
            Self::InvalidStockReservationQuantity => write!(formatter, "reservation quantity must be positive for reserve events and zero for release events"),
            Self::DuplicateStockReservationEventId => write!(formatter, "stock reservation event identifiers must be unique"),
            Self::DuplicateStockReservationId => write!(formatter, "stock reservation identifiers may only be opened once"),
            Self::StockReservationNotActive => write!(formatter, "cannot release a reservation that is not active"),
            Self::StockReservationLotMismatch => write!(formatter, "reservation release must reference the original lot"),
            Self::StockReservationExceedsAvailable => write!(formatter, "reservation would exceed available stock"),
            Self::InvalidStockAllocationQuantity => write!(formatter, "allocation quantity must be positive for allocation events and zero for release events"),
            Self::DuplicateStockAllocationEventId => write!(formatter, "stock allocation event identifiers must be unique"),
            Self::DuplicateStockAllocationId => write!(formatter, "stock allocation identifiers may only be opened once"),
            Self::StockAllocationReservationNotActive => write!(formatter, "stock allocation requires an active reservation"),
            Self::StockAllocationOperationMismatch => write!(formatter, "allocation release must reference the original production operation and reservation"),
            Self::StockAllocationExceedsReservation => write!(formatter, "active allocations cannot exceed the parent reservation quantity"),
            Self::MaterialNotFound => write!(formatter, "material was not found in this register"),
            Self::StrainNotFoundForCulture { culture, strain } => write!(formatter, "strain {strain} referenced by culture {culture} does not exist"),
            Self::MaterialNotFoundForCulture { culture, material } => write!(formatter, "material {material} referenced by culture {culture} does not exist"),
            Self::InvalidRootGeneration { culture } => write!(formatter, "root culture {culture} must have generation 0"),
            Self::InvalidChildGeneration { child, expected, actual } => write!(formatter, "culture {child} must have generation {expected}, not {actual}"),
            Self::ParentStrainMismatch { child, parent } => write!(formatter, "culture {child} must inherit the strain of parent {parent}"),
            Self::GenerationOverflow { parent } => write!(formatter, "generation counter overflow after parent {parent}"),
            Self::DuplicateEventId => write!(formatter, "event identifiers must be unique"),
            Self::InvalidActorIdentifier => write!(formatter, "actor identifier must not be blank"),
            Self::EventCultureNotFound { event, culture } => write!(formatter, "culture {culture} referenced by event {event} does not exist"),
            Self::DuplicateSampleId => write!(formatter, "sample identifiers must be unique"),
            Self::SampleCultureNotFound { sample, culture } => write!(formatter, "culture {culture} referenced by sample {sample} does not exist"),
            Self::SampleParentNotFound { sample, parent } => write!(formatter, "parent sample {parent} of sample {sample} does not exist"),
            Self::SampleParentCultureMismatch { sample, parent } => write!(formatter, "sample {sample} and parent sample {parent} must belong to the same culture"),
            Self::SampleLineageCycle => write!(formatter, "sample lineage cannot contain a cycle"),
            Self::SampleNotFound(sample) => write!(formatter, "sample {sample} was not found in this register"),
            Self::DuplicateObservationId => write!(formatter, "observation identifiers must be unique"),
            Self::InvalidObservationValue => write!(formatter, "observation value must not be blank"),
            Self::ObservationCultureNotFound { observation, culture } => write!(formatter, "culture {culture} referenced by observation {observation} does not exist"),
            Self::ObservationSampleNotFound { observation, sample } => write!(formatter, "sample {sample} referenced by observation {observation} does not exist"),
            Self::ObservationNotFound => write!(formatter, "observation was not found in this register"),
            Self::DuplicateMeasurementId => write!(formatter, "measurement identifiers must be unique"),
            Self::InvalidMeasurementValue => write!(formatter, "measurement value must be finite"),
            Self::InvalidMeasurementVariable => write!(formatter, "measurement variable code must not be blank"),
            Self::InvalidMeasurementUnit => write!(formatter, "measurement unit code must not be blank"),
            Self::InvalidMeasurementMethod => write!(formatter, "measurement method code must not be blank when provided"),
            Self::InvalidMeasurementInstrument => write!(formatter, "measurement instrument identifier must not be blank when provided"),
            Self::MeasurementCultureNotFound { measurement, culture } => write!(formatter, "culture {culture} referenced by measurement {measurement} does not exist"),
            Self::MeasurementSampleNotFound { measurement, sample } => write!(formatter, "sample {sample} referenced by measurement {measurement} does not exist"),
            Self::LinkedEventNotFound(event) => write!(formatter, "event {event} referenced by provenance link does not exist"),
            Self::LinkedSampleNotFound(sample) => write!(formatter, "sample {sample} referenced by provenance link does not exist"),
            Self::EventSampleCultureMismatch { event, sample } => write!(formatter, "event {event} and sample {sample} belong to different cultures"),
            Self::DuplicateEventSampleLink => write!(formatter, "event-to-sample provenance links must be unique"),
            Self::LinkedObservationNotFound(id) => write!(formatter, "observation {id} referenced by provenance link does not exist"),
            Self::LinkedMeasurementNotFound(id) => write!(formatter, "measurement {id} referenced by provenance link does not exist"),
            Self::ObservationEventCultureMismatch { observation, event } => write!(formatter, "observation {observation} and event {event} belong to different cultures"),
            Self::MeasurementEventCultureMismatch { measurement, event } => write!(formatter, "measurement {measurement} and event {event} belong to different cultures"),
            Self::DuplicateEvidenceEventLink => write!(formatter, "evidence-to-event provenance links must be unique"),
            Self::InvalidProtocolVersion => write!(formatter, "protocol version must be greater than zero"),
            Self::InvalidProtocolTitle => write!(formatter, "protocol title must not be blank"),
            Self::ProtocolRequiresStep => write!(formatter, "a protocol must contain at least one step"),
            Self::InvalidProtocolStepOrder => write!(formatter, "protocol steps must be numbered consecutively from one"),
            Self::InvalidProtocolStepTitle => write!(formatter, "protocol step title must not be blank"),
            Self::InvalidProtocolStepInstruction => write!(formatter, "protocol step instruction must not be blank"),
            Self::DuplicateProtocolVersion => write!(formatter, "protocol id and version pairs must be unique"),
            Self::ProtocolVersionNotFound => write!(formatter, "requested protocol version was not found"),
            Self::InvalidExperimentTitle => write!(formatter, "experiment title must not be blank"),
            Self::InvalidExperimentDateRange => write!(formatter, "experiment end timestamp must not precede its start timestamp"),
            Self::ExperimentRequiresUnit => write!(formatter, "an experiment must contain at least one experimental unit"),
            Self::DuplicateExperimentId => write!(formatter, "experiment identifiers must be unique"),
            Self::DuplicateExperimentalUnitId => write!(formatter, "experimental unit identifiers must be unique"),
            Self::InvalidExperimentalReplicate => write!(formatter, "replicate index must be greater than zero"),
            Self::DuplicateExperimentalReplicate => write!(formatter, "replicate indexes must be unique for each target within an experiment"),
            Self::ExperimentalUnitTargetNotFound => write!(formatter, "experimental unit target does not exist"),
            Self::ExperimentNotFound => write!(formatter, "experiment was not found in this register"),
            Self::ExecutionExperimentNotFound => write!(formatter, "experiment referenced by protocol execution does not exist"),
            Self::ExecutionUnitNotFound => write!(formatter, "experimental unit referenced by protocol execution does not belong to the experiment"),
            Self::ExecutionStepNotFound => write!(formatter, "step number does not exist in the experiment pinned protocol revision"),
            Self::DuplicateProtocolStepOutcome => write!(formatter, "an experimental unit can have only one recorded outcome per protocol step"),
            Self::DuplicateExperimentStatusEventId => write!(formatter, "experiment status event identifiers must be unique"),
            Self::InvalidExperimentStatusTransition => write!(formatter, "experiment status transition is not allowed"),
            Self::ExperimentStatusTimestampRegression => write!(formatter, "experiment status timestamps must not move backwards"),
            Self::DuplicateProtocolStepOutcomeId => write!(formatter, "protocol step outcome identifiers must be unique"),
            Self::InvalidAmendmentReason => write!(formatter, "an outcome amendment requires a nonblank reason"),
            Self::AmendedOutcomeNotFound => write!(formatter, "the original protocol step outcome does not exist"),
            Self::AmendmentParentNotFound => write!(formatter, "the amendment being superseded does not exist"),
            Self::AmendmentChainConflict => write!(formatter, "an outcome amendment chain cannot branch"),
            Self::AmendmentChainMismatch => write!(formatter, "an amendment must supersede a revision of the same original outcome"),
            Self::AmendmentTimestampRegression => write!(formatter, "amendment timestamps cannot precede the original or superseded revision"),
            Self::DuplicateAmendmentId => write!(formatter, "amendment identifiers must be unique"),
            Self::ExperimentalUnitNotFound => write!(formatter, "experimental unit does not belong to the referenced experiment"),
            Self::ExperimentEvidenceTargetMismatch => write!(formatter, "evidence and experimental unit must refer to the same biological target"),
            Self::DuplicateExperimentEvidenceLink => write!(formatter, "experiment-to-evidence links must be unique"),
            Self::ExecutionOutcomeNotFound => write!(formatter, "protocol step outcome referenced by evidence link does not exist"),
            Self::ExecutionEvidenceTargetMismatch => write!(formatter, "execution outcome and evidence must refer to the same biological target"),
            Self::DuplicateExecutionEvidenceLink => write!(formatter, "execution-to-evidence links must be unique"),
            Self::ExperimentOriginTargetMismatch => write!(formatter, "origin event and experimental unit must resolve to the same culture"),
            Self::DuplicateExperimentOriginLink => write!(formatter, "experiment-origin links must be unique"),
        }
    }
}

/// The biological object to which a qualitative observation is attached.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub enum ObservationTarget {
    Culture(CultureId),
    Sample(SampleId),
}

/// Controlled categories for qualitative records; free text remains the value.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ObservationKind {
    Morphology,
    Color,
    Odor,
    ContaminationSuspected,
    Note,
    Other,
}

/// Immutable qualitative observation. Numeric readings belong to Measurement.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ObservationRecord {
    id: ObservationId,
    target: ObservationTarget,
    kind: ObservationKind,
    value: String,
    observed_at: i64,
    observer_id: Option<String>,
}

impl ObservationRecord {
    pub fn new(
        id: ObservationId,
        target: ObservationTarget,
        kind: ObservationKind,
        value: impl Into<String>,
        observed_at: i64,
        observer_id: Option<String>,
    ) -> Result<Self, DomainError> {
        let value = value.into();
        if value.trim().is_empty() {
            return Err(DomainError::InvalidObservationValue);
        }
        if observer_id
            .as_ref()
            .is_some_and(|value| value.trim().is_empty())
        {
            return Err(DomainError::InvalidActorIdentifier);
        }
        Ok(Self {
            id,
            target,
            kind,
            value,
            observed_at,
            observer_id,
        })
    }

    pub fn id(&self) -> &ObservationId {
        &self.id
    }
    pub fn target(&self) -> &ObservationTarget {
        &self.target
    }
    pub fn kind(&self) -> ObservationKind {
        self.kind
    }
    pub fn value(&self) -> &str {
        &self.value
    }
    pub fn observed_at(&self) -> i64 {
        self.observed_at
    }
    pub fn observer_id(&self) -> Option<&str> {
        self.observer_id.as_deref()
    }
}

/// Validated qualitative record collection with deterministic target timelines.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ObservationRegister {
    observations: Vec<ObservationRecord>,
}

impl ObservationRegister {
    pub fn new(
        observations: Vec<ObservationRecord>,
        cultures: &CultureRegister,
        samples: &SampleRegister,
    ) -> Result<Self, DomainError> {
        let mut ids = HashSet::with_capacity(observations.len());
        for observation in &observations {
            if !ids.insert(observation.id.clone()) {
                return Err(DomainError::DuplicateObservationId);
            }
            match &observation.target {
                ObservationTarget::Culture(culture_id) => {
                    if cultures.culture(culture_id).is_err() {
                        return Err(DomainError::ObservationCultureNotFound {
                            observation: observation.id.clone(),
                            culture: culture_id.clone(),
                        });
                    }
                }
                ObservationTarget::Sample(sample_id) => {
                    if samples.sample(sample_id).is_err() {
                        return Err(DomainError::ObservationSampleNotFound {
                            observation: observation.id.clone(),
                            sample: sample_id.clone(),
                        });
                    }
                }
            }
        }
        Ok(Self { observations })
    }

    pub fn observations(&self) -> &[ObservationRecord] {
        &self.observations
    }

    /// Returns observations chronologically; equal timestamps retain input order.
    pub fn for_target(&self, target: &ObservationTarget) -> Vec<&ObservationRecord> {
        let mut result = self
            .observations
            .iter()
            .filter(|observation| &observation.target == target)
            .collect::<Vec<_>>();
        result.sort_by_key(|observation| observation.observed_at);
        result
    }

    pub fn observation(&self, id: &ObservationId) -> Result<&ObservationRecord, DomainError> {
        self.observations
            .iter()
            .find(|observation| &observation.id == id)
            .ok_or(DomainError::ObservationNotFound)
    }
}

/// Immutable numeric reading with an explicit unit; no implicit conversion occurs.
#[derive(Clone, Debug, PartialEq)]
pub struct MeasurementRecord {
    id: MeasurementId,
    target: ObservationTarget,
    variable_code: String,
    value: f64,
    unit_code: String,
    measured_at: i64,
    method_code: Option<String>,
    instrument_id: Option<String>,
}

impl MeasurementRecord {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        id: MeasurementId,
        target: ObservationTarget,
        variable_code: impl Into<String>,
        value: f64,
        unit_code: impl Into<String>,
        measured_at: i64,
        method_code: Option<String>,
        instrument_id: Option<String>,
    ) -> Result<Self, DomainError> {
        let variable_code = variable_code.into();
        let unit_code = unit_code.into();
        if variable_code.trim().is_empty() {
            return Err(DomainError::InvalidMeasurementVariable);
        }
        if unit_code.trim().is_empty() {
            return Err(DomainError::InvalidMeasurementUnit);
        }
        if !value.is_finite() {
            return Err(DomainError::InvalidMeasurementValue);
        }
        if method_code
            .as_deref()
            .is_some_and(|code| code.trim().is_empty())
        {
            return Err(DomainError::InvalidMeasurementMethod);
        }
        if instrument_id
            .as_deref()
            .is_some_and(|id| id.trim().is_empty())
        {
            return Err(DomainError::InvalidMeasurementInstrument);
        }
        Ok(Self {
            id,
            target,
            variable_code,
            value,
            unit_code,
            measured_at,
            method_code,
            instrument_id,
        })
    }

    pub fn id(&self) -> &MeasurementId {
        &self.id
    }
    pub fn target(&self) -> &ObservationTarget {
        &self.target
    }
    pub fn variable_code(&self) -> &str {
        &self.variable_code
    }
    pub fn value(&self) -> f64 {
        self.value
    }
    pub fn unit_code(&self) -> &str {
        &self.unit_code
    }
    pub fn measured_at(&self) -> i64 {
        self.measured_at
    }
    pub fn method_code(&self) -> Option<&str> {
        self.method_code.as_deref()
    }
    pub fn instrument_id(&self) -> Option<&str> {
        self.instrument_id.as_deref()
    }
}

/// Validated numeric readings with target-aware chronological queries.
#[derive(Clone, Debug, PartialEq)]
pub struct MeasurementRegister {
    measurements: Vec<MeasurementRecord>,
}

impl MeasurementRegister {
    pub fn new(
        measurements: Vec<MeasurementRecord>,
        cultures: &CultureRegister,
        samples: &SampleRegister,
    ) -> Result<Self, DomainError> {
        let mut ids = HashSet::with_capacity(measurements.len());
        for measurement in &measurements {
            if !ids.insert(measurement.id.clone()) {
                return Err(DomainError::DuplicateMeasurementId);
            }
            match &measurement.target {
                ObservationTarget::Culture(culture_id) => {
                    if cultures.culture(culture_id).is_err() {
                        return Err(DomainError::MeasurementCultureNotFound {
                            measurement: measurement.id.clone(),
                            culture: culture_id.clone(),
                        });
                    }
                }
                ObservationTarget::Sample(sample_id) => {
                    if samples.sample(sample_id).is_err() {
                        return Err(DomainError::MeasurementSampleNotFound {
                            measurement: measurement.id.clone(),
                            sample: sample_id.clone(),
                        });
                    }
                }
            }
        }
        Ok(Self { measurements })
    }

    pub fn measurements(&self) -> &[MeasurementRecord] {
        &self.measurements
    }

    /// Returns measurements chronologically; equal timestamps retain input order.
    pub fn for_target(&self, target: &ObservationTarget) -> Vec<&MeasurementRecord> {
        let mut result = self
            .measurements
            .iter()
            .filter(|measurement| &measurement.target == target)
            .collect::<Vec<_>>();
        result.sort_by_key(|measurement| measurement.measured_at);
        result
    }
}

impl std::error::Error for DomainError {}

/// A validated, deterministic view of a biological parent/child graph.
///
/// Input order is preserved and is used to make descendant traversal stable.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Lineage {
    cultures: Vec<Culture>,
    positions: HashMap<CultureId, usize>,
}

impl Lineage {
    pub fn cultures(&self) -> &[Culture] {
        &self.cultures
    }

    /// Returns ancestors nearest-first, ending at the root.
    pub fn ancestors_of(&self, id: &CultureId) -> Result<Vec<CultureId>, DomainError> {
        let mut current = self
            .positions
            .get(id)
            .map(|position| &self.cultures[*position])
            .ok_or(DomainError::CultureNotFound)?;
        let mut ancestors = Vec::new();

        while let Some(parent_id) = current.parent_id.as_ref() {
            ancestors.push(parent_id.clone());
            let position = self.positions[parent_id];
            current = &self.cultures[position];
        }

        Ok(ancestors)
    }

    /// Returns descendants in stable depth-first, input-relative order.
    pub fn descendants_of(&self, id: &CultureId) -> Result<Vec<CultureId>, DomainError> {
        if !self.positions.contains_key(id) {
            return Err(DomainError::CultureNotFound);
        }

        let mut descendants = Vec::new();
        let mut pending = Vec::new();

        for culture in self.cultures.iter().rev() {
            if culture.parent_id.as_ref() == Some(id) {
                pending.push(culture.id.clone());
            }
        }

        while let Some(parent_id) = pending.pop() {
            descendants.push(parent_id.clone());
            for culture in self.cultures.iter().rev() {
                if culture.parent_id.as_ref() == Some(&parent_id) {
                    pending.push(culture.id.clone());
                }
            }
        }

        Ok(descendants)
    }
}

impl<const N: usize> TryFrom<[Culture; N]> for Lineage {
    type Error = DomainError;

    fn try_from(cultures: [Culture; N]) -> Result<Self, Self::Error> {
        Self::from_iter(cultures)
    }
}

impl TryFrom<Vec<Culture>> for Lineage {
    type Error = DomainError;

    fn try_from(cultures: Vec<Culture>) -> Result<Self, Self::Error> {
        Self::from_iter(cultures)
    }
}

impl Lineage {
    fn from_iter(cultures: impl IntoIterator<Item = Culture>) -> Result<Self, DomainError> {
        let cultures: Vec<Culture> = cultures.into_iter().collect();
        let mut positions = HashMap::with_capacity(cultures.len());

        for (position, culture) in cultures.iter().enumerate() {
            if positions.insert(culture.id.clone(), position).is_some() {
                return Err(DomainError::DuplicateCultureId);
            }
        }

        for culture in &cultures {
            if let Some(parent_id) = culture.parent_id.as_ref() {
                if parent_id == &culture.id {
                    return Err(DomainError::SelfParent);
                }
                if !positions.contains_key(parent_id) {
                    return Err(DomainError::MissingParent {
                        child: culture.id.clone(),
                        parent: parent_id.clone(),
                    });
                }
            }
        }

        for culture in &cultures {
            let mut visited = HashSet::new();
            let mut current = culture;
            while let Some(parent_id) = current.parent_id.as_ref() {
                if !visited.insert(current.id.clone()) || visited.contains(parent_id) {
                    return Err(DomainError::LineageCycle);
                }
                current = &cultures[positions[parent_id]];
            }
        }

        Ok(Self {
            cultures,
            positions,
        })
    }
}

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
        assert_eq!(CultureId::parse("   "), Err(MycologyIdError::InvalidCultureId));
    }

    #[test]
    fn rejects_duplicate_culture_identifiers() {
        let result = Lineage::try_from([culture("C-001", None), culture("C-001", None)]);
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
        ])
        .unwrap();

        assert_eq!(
            lineage
                .ancestors_of(&CultureId::parse("C-003").unwrap())
                .unwrap(),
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
        ])
        .unwrap();

        assert_eq!(
            lineage
                .descendants_of(&CultureId::parse("ROOT").unwrap())
                .unwrap(),
            vec![
                CultureId::parse("SIBLING-B").unwrap(),
                CultureId::parse("CHILD").unwrap(),
                CultureId::parse("SIBLING-A").unwrap(),
            ]
        );
    }

    #[test]
    fn leaf_cultures_have_no_descendants() {
        let lineage =
            Lineage::try_from([culture("ROOT", None), culture("LEAF", Some("ROOT"))]).unwrap();

        assert!(lineage
            .descendants_of(&CultureId::parse("LEAF").unwrap())
            .unwrap()
            .is_empty());
    }

    #[test]
    fn reports_unknown_culture_queries() {
        let lineage = Lineage::try_from([culture("ROOT", None)]).unwrap();
        assert_eq!(
            lineage.ancestors_of(&CultureId::parse("MISSING").unwrap()),
            Err(DomainError::CultureNotFound)
        );
    }

    fn species(id: &str, scientific_name: &str) -> Species {
        Species {
            id: SpeciesId::parse(id).unwrap(),
            scientific_name: scientific_name.to_owned(),
        }
    }

    fn strain(id: &str, species_id: &str, designation: &str) -> Strain {
        Strain {
            id: StrainId::parse(id).unwrap(),
            species_id: SpeciesId::parse(species_id).unwrap(),
            designation: designation.to_owned(),
        }
    }

    #[test]
    fn biological_catalog_accepts_species_and_linked_strains() {
        let catalog = BiologicalCatalog::new(
            vec![species("SP-001", "Trichoderma harzianum")],
            vec![strain("STR-001", "SP-001", "BA-Tri-01")],
        )
        .unwrap();

        assert_eq!(catalog.species().len(), 1);
        assert_eq!(catalog.strains().len(), 1);
        assert_eq!(
            catalog
                .strain(&StrainId::parse("STR-001").unwrap())
                .unwrap()
                .designation,
            "BA-Tri-01"
        );
    }

    #[test]
    fn biological_catalog_rejects_duplicate_species_ids() {
        let result = BiologicalCatalog::new(
            vec![
                species("SP-001", "Trichoderma harzianum"),
                species("SP-001", "Trichoderma reesei"),
            ],
            vec![],
        );

        assert_eq!(result, Err(DomainError::DuplicateSpeciesId));
    }

    #[test]
    fn biological_catalog_rejects_blank_scientific_names() {
        let result = BiologicalCatalog::new(vec![species("SP-001", "  ")], vec![]);
        assert_eq!(result, Err(DomainError::InvalidScientificName));
    }

    #[test]
    fn biological_catalog_rejects_strains_with_unknown_species() {
        let result = BiologicalCatalog::new(
            vec![species("SP-001", "Trichoderma harzianum")],
            vec![strain("STR-001", "SP-999", "BA-Tri-01")],
        );

        assert_eq!(
            result,
            Err(DomainError::SpeciesNotFound {
                strain: StrainId::parse("STR-001").unwrap(),
                species: SpeciesId::parse("SP-999").unwrap(),
            })
        );
    }

    #[test]
    fn biological_catalog_rejects_duplicate_strain_ids() {
        let result = BiologicalCatalog::new(
            vec![species("SP-001", "Trichoderma harzianum")],
            vec![
                strain("STR-001", "SP-001", "BA-Tri-01"),
                strain("STR-001", "SP-001", "BA-Tri-02"),
            ],
        );

        assert_eq!(result, Err(DomainError::DuplicateStrainId));
    }

    #[test]
    fn biological_catalog_rejects_blank_strain_designations() {
        let result = BiologicalCatalog::new(
            vec![species("SP-001", "Trichoderma harzianum")],
            vec![strain("STR-001", "SP-001", " ")],
        );

        assert_eq!(result, Err(DomainError::InvalidStrainDesignation));
    }

    fn material(id: &str, name: &str, category: MaterialCategory) -> Material {
        Material {
            id: MaterialId::parse(id).unwrap(),
            name: name.to_owned(),
            category,
        }
    }

    fn culture_record(
        id: &str,
        strain_id: &str,
        material_id: &str,
        parent_id: Option<&str>,
        generation: u32,
    ) -> CultureRecord {
        CultureRecord {
            id: CultureId::parse(id).unwrap(),
            strain_id: StrainId::parse(strain_id).unwrap(),
            material_id: MaterialId::parse(material_id).unwrap(),
            parent_id: parent_id.map(|value| CultureId::parse(value).unwrap()),
            generation,
        }
    }

    fn valid_catalog() -> BiologicalCatalog {
        BiologicalCatalog::new(
            vec![species("SP-001", "Trichoderma harzianum")],
            vec![strain("STR-001", "SP-001", "BA-Tri-01")],
        )
        .unwrap()
    }

    #[test]
    fn culture_register_accepts_valid_generation_chain() {
        let register = CultureRegister::new(
            valid_catalog(),
            vec![
                material("MAT-001", "PDA", MaterialCategory::CultureMedium),
                material("MAT-002", "Grain spawn", MaterialCategory::Spawn),
            ],
            vec![
                culture_record("CUL-001", "STR-001", "MAT-001", None, 0),
                culture_record("CUL-002", "STR-001", "MAT-002", Some("CUL-001"), 1),
            ],
        )
        .unwrap();
        assert_eq!(register.cultures().len(), 2);
        assert_eq!(
            register
                .culture(&CultureId::parse("CUL-002").unwrap())
                .unwrap()
                .generation,
            1
        );
    }

    #[test]
    fn culture_register_rejects_duplicate_material_ids() {
        let result = CultureRegister::new(
            valid_catalog(),
            vec![
                material("MAT-001", "PDA", MaterialCategory::CultureMedium),
                material("MAT-001", "Agar", MaterialCategory::CultureMedium),
            ],
            vec![],
        );
        assert_eq!(result, Err(DomainError::DuplicateMaterialId));
    }

    #[test]
    fn culture_register_rejects_blank_material_names() {
        let result = CultureRegister::new(
            valid_catalog(),
            vec![material("MAT-001", " ", MaterialCategory::Other)],
            vec![],
        );
        assert_eq!(result, Err(DomainError::InvalidMaterialName));
    }

    #[test]
    fn culture_register_rejects_unknown_strain_references() {
        let result = CultureRegister::new(
            BiologicalCatalog::new(vec![], vec![]).unwrap(),
            vec![material("MAT-001", "PDA", MaterialCategory::CultureMedium)],
            vec![culture_record("CUL-001", "STR-X", "MAT-001", None, 0)],
        );
        assert_eq!(
            result,
            Err(DomainError::StrainNotFoundForCulture {
                culture: CultureId::parse("CUL-001").unwrap(),
                strain: StrainId::parse("STR-X").unwrap(),
            })
        );
    }

    #[test]
    fn culture_register_rejects_unknown_material_references() {
        let result = CultureRegister::new(
            valid_catalog(),
            vec![],
            vec![culture_record("CUL-001", "STR-001", "MAT-X", None, 0)],
        );
        assert_eq!(
            result,
            Err(DomainError::MaterialNotFoundForCulture {
                culture: CultureId::parse("CUL-001").unwrap(),
                material: MaterialId::parse("MAT-X").unwrap(),
            })
        );
    }

    #[test]
    fn culture_register_requires_root_generation_zero() {
        let result = CultureRegister::new(
            valid_catalog(),
            vec![material("MAT-001", "PDA", MaterialCategory::CultureMedium)],
            vec![culture_record("CUL-001", "STR-001", "MAT-001", None, 2)],
        );
        assert_eq!(
            result,
            Err(DomainError::InvalidRootGeneration {
                culture: CultureId::parse("CUL-001").unwrap(),
            })
        );
    }

    #[test]
    fn culture_register_requires_child_generation_to_follow_parent() {
        let result = CultureRegister::new(
            valid_catalog(),
            vec![material("MAT-001", "PDA", MaterialCategory::CultureMedium)],
            vec![
                culture_record("CUL-001", "STR-001", "MAT-001", None, 0),
                culture_record("CUL-002", "STR-001", "MAT-001", Some("CUL-001"), 3),
            ],
        );
        assert_eq!(
            result,
            Err(DomainError::InvalidChildGeneration {
                child: CultureId::parse("CUL-002").unwrap(),
                expected: 1,
                actual: 3,
            })
        );
    }

    #[test]
    fn culture_register_rejects_parent_from_another_strain() {
        let catalog = BiologicalCatalog::new(
            vec![
                species("SP-001", "Trichoderma harzianum"),
                species("SP-002", "Pleurotus ostreatus"),
            ],
            vec![
                strain("STR-001", "SP-001", "BA-Tri-01"),
                strain("STR-002", "SP-002", "BA-Pleu-01"),
            ],
        )
        .unwrap();
        let result = CultureRegister::new(
            catalog,
            vec![material("MAT-001", "PDA", MaterialCategory::CultureMedium)],
            vec![
                culture_record("CUL-001", "STR-001", "MAT-001", None, 0),
                culture_record("CUL-002", "STR-002", "MAT-001", Some("CUL-001"), 1),
            ],
        );
        assert_eq!(
            result,
            Err(DomainError::ParentStrainMismatch {
                child: CultureId::parse("CUL-002").unwrap(),
                parent: CultureId::parse("CUL-001").unwrap(),
            })
        );
    }

    #[test]
    fn event_log_accepts_events_for_known_cultures_and_orders_them_chronologically() {
        let register = culture_register_for_events();
        let log = EventLog::new(
            vec![
                culture_event(
                    "EV-002",
                    "CUL-001",
                    CultureEventKind::Transferred,
                    200,
                    None,
                ),
                culture_event(
                    "EV-001",
                    "CUL-001",
                    CultureEventKind::Created,
                    100,
                    Some("operator-1"),
                ),
            ],
            &register,
        )
        .unwrap();
        let timeline = log.for_culture(&CultureId::parse("CUL-001").unwrap());
        assert_eq!(
            timeline
                .iter()
                .map(|event| event.id().as_str())
                .collect::<Vec<_>>(),
            vec!["EV-001", "EV-002"]
        );
    }

    #[test]
    fn event_log_rejects_duplicate_event_identifiers() {
        let register = culture_register_for_events();
        let result = EventLog::new(
            vec![
                culture_event("EV-001", "CUL-001", CultureEventKind::Created, 100, None),
                culture_event("EV-001", "CUL-001", CultureEventKind::Stored, 200, None),
            ],
            &register,
        );
        assert_eq!(result, Err(DomainError::DuplicateEventId));
    }

    #[test]
    fn event_log_rejects_events_for_unknown_cultures() {
        let register = culture_register_for_events();
        let result = EventLog::new(
            vec![culture_event(
                "EV-001",
                "CUL-X",
                CultureEventKind::Created,
                100,
                None,
            )],
            &register,
        );
        assert_eq!(
            result,
            Err(DomainError::EventCultureNotFound {
                event: EventId::parse("EV-001").unwrap(),
                culture: CultureId::parse("CUL-X").unwrap(),
            })
        );
    }

    #[test]
    fn culture_event_constructor_rejects_blank_actor_identifiers() {
        let result = CultureEvent::new(
            EventId::parse("EV-001").unwrap(),
            CultureId::parse("CUL-001").unwrap(),
            CultureEventKind::Created,
            100,
            Some("  ".to_owned()),
        );
        assert_eq!(result, Err(DomainError::InvalidActorIdentifier));
    }

    #[test]
    fn event_log_rejects_blank_actor_identifiers() {
        let register = culture_register_for_events();
        let result = EventLog::new(
            vec![culture_event(
                "EV-001",
                "CUL-001",
                CultureEventKind::Created,
                100,
                Some("  "),
            )],
            &register,
        );
        assert_eq!(result, Err(DomainError::InvalidActorIdentifier));
    }

    #[test]
    fn event_log_keeps_equal_timestamps_in_stable_input_order() {
        let register = culture_register_for_events();
        let log = EventLog::new(
            vec![
                culture_event(
                    "EV-002",
                    "CUL-001",
                    CultureEventKind::Transferred,
                    100,
                    None,
                ),
                culture_event("EV-001", "CUL-001", CultureEventKind::Created, 100, None),
            ],
            &register,
        )
        .unwrap();
        let timeline = log.for_culture(&CultureId::parse("CUL-001").unwrap());
        assert_eq!(
            timeline
                .iter()
                .map(|event| event.id().as_str())
                .collect::<Vec<_>>(),
            vec!["EV-002", "EV-001"]
        );
    }

    fn culture_register_for_events() -> CultureRegister {
        let catalog = BiologicalCatalog::new(
            vec![species("SP-001", "Trichoderma harzianum")],
            vec![strain("STR-001", "SP-001", "BA-Tri-01")],
        )
        .unwrap();
        CultureRegister::new(
            catalog,
            vec![material("MAT-001", "PDA", MaterialCategory::CultureMedium)],
            vec![culture_record("CUL-001", "STR-001", "MAT-001", None, 0)],
        )
        .unwrap()
    }

    fn culture_event(
        id: &str,
        culture_id: &str,
        kind: CultureEventKind,
        occurred_at: i64,
        actor_id: Option<&str>,
    ) -> CultureEvent {
        CultureEvent {
            id: EventId::parse(id).unwrap(),
            culture_id: CultureId::parse(culture_id).unwrap(),
            kind,
            occurred_at,
            actor_id: actor_id.map(str::to_owned),
        }
    }

    fn sample(
        id: &str,
        culture_id: &str,
        parent_id: Option<&str>,
        collected_at: i64,
    ) -> SampleRecord {
        SampleRecord::new(
            SampleId::parse(id).unwrap(),
            CultureId::parse(culture_id).unwrap(),
            parent_id.map(|value| SampleId::parse(value).unwrap()),
            collected_at,
        )
    }

    #[test]
    fn sample_register_accepts_parent_and_child_samples_for_one_culture() {
        let register = culture_register_for_events();
        let samples = SampleRegister::new(
            vec![
                sample("S-001", "CUL-001", None, 100),
                sample("S-002", "CUL-001", Some("S-001"), 200),
            ],
            &register,
        )
        .unwrap();
        assert_eq!(
            samples
                .samples_for_culture(&CultureId::parse("CUL-001").unwrap())
                .len(),
            2
        );
    }

    #[test]
    fn sample_register_rejects_duplicate_sample_ids() {
        let register = culture_register_for_events();
        let result = SampleRegister::new(
            vec![
                sample("S-001", "CUL-001", None, 100),
                sample("S-001", "CUL-001", None, 200),
            ],
            &register,
        );
        assert_eq!(result, Err(DomainError::DuplicateSampleId));
    }

    #[test]
    fn sample_register_rejects_samples_for_unknown_cultures() {
        let register = culture_register_for_events();
        let result = SampleRegister::new(vec![sample("S-001", "CUL-X", None, 100)], &register);
        assert_eq!(
            result,
            Err(DomainError::SampleCultureNotFound {
                sample: SampleId::parse("S-001").unwrap(),
                culture: CultureId::parse("CUL-X").unwrap(),
            })
        );
    }

    #[test]
    fn sample_register_rejects_missing_parent_samples() {
        let register = culture_register_for_events();
        let result = SampleRegister::new(
            vec![sample("S-002", "CUL-001", Some("S-X"), 200)],
            &register,
        );
        assert_eq!(
            result,
            Err(DomainError::SampleParentNotFound {
                sample: SampleId::parse("S-002").unwrap(),
                parent: SampleId::parse("S-X").unwrap(),
            })
        );
    }

    #[test]
    fn sample_register_rejects_parent_samples_from_another_culture() {
        let register = culture_register_with_two_cultures();
        let result = SampleRegister::new(
            vec![
                sample("S-001", "CUL-001", None, 100),
                sample("S-002", "CUL-002", Some("S-001"), 200),
            ],
            &register,
        );
        assert_eq!(
            result,
            Err(DomainError::SampleParentCultureMismatch {
                sample: SampleId::parse("S-002").unwrap(),
                parent: SampleId::parse("S-001").unwrap(),
            })
        );
    }

    #[test]
    fn sample_register_rejects_sample_lineage_cycles() {
        let register = culture_register_for_events();
        let result = SampleRegister::new(
            vec![
                sample("S-001", "CUL-001", Some("S-002"), 100),
                sample("S-002", "CUL-001", Some("S-001"), 200),
            ],
            &register,
        );
        assert_eq!(result, Err(DomainError::SampleLineageCycle));
    }

    #[test]
    fn samples_for_culture_are_ordered_by_collection_time_stably() {
        let register = culture_register_for_events();
        let samples = SampleRegister::new(
            vec![
                sample("S-002", "CUL-001", None, 200),
                sample("S-001", "CUL-001", None, 100),
                sample("S-003", "CUL-001", None, 100),
            ],
            &register,
        )
        .unwrap();
        let timeline = samples.samples_for_culture(&CultureId::parse("CUL-001").unwrap());
        assert_eq!(
            timeline
                .iter()
                .map(|item| item.id().as_str())
                .collect::<Vec<_>>(),
            vec!["S-001", "S-003", "S-002"]
        );
    }

    #[test]
    fn sample_register_reports_unknown_sample_lookups() {
        let register = culture_register_for_events();
        let samples = SampleRegister::new(vec![], &register).unwrap();
        assert_eq!(
            samples.sample(&SampleId::parse("S-X").unwrap()),
            Err(DomainError::SampleNotFound(SampleId::parse("S-X").unwrap()))
        );
    }
}

/// Stable identifier for a physical sample or subsample.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct SampleId(String);

impl SampleId {
    pub fn parse(value: impl Into<String>) -> Result<Self, DomainError> {
        let value = value.into();
        if value.trim().is_empty() {
            return Err(DomainError::InvalidIdentifier);
        }
        Ok(Self(value))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for SampleId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

/// Immutable provenance record for a sample taken from a culture.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SampleRecord {
    id: SampleId,
    culture_id: CultureId,
    parent_sample_id: Option<SampleId>,
    collected_at: i64,
}

impl SampleRecord {
    pub fn new(
        id: SampleId,
        culture_id: CultureId,
        parent_sample_id: Option<SampleId>,
        collected_at: i64,
    ) -> Self {
        Self {
            id,
            culture_id,
            parent_sample_id,
            collected_at,
        }
    }

    pub fn id(&self) -> &SampleId {
        &self.id
    }
    pub fn culture_id(&self) -> &CultureId {
        &self.culture_id
    }
    pub fn parent_sample_id(&self) -> Option<&SampleId> {
        self.parent_sample_id.as_ref()
    }
    pub fn collected_at(&self) -> i64 {
        self.collected_at
    }
}

/// Validated sample register. Parent links preserve subsampling provenance.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SampleRegister {
    samples: Vec<SampleRecord>,
    positions: HashMap<SampleId, usize>,
}

impl SampleRegister {
    pub fn new(
        samples: Vec<SampleRecord>,
        cultures: &CultureRegister,
    ) -> Result<Self, DomainError> {
        let mut positions = HashMap::with_capacity(samples.len());

        for (position, sample) in samples.iter().enumerate() {
            if positions.insert(sample.id.clone(), position).is_some() {
                return Err(DomainError::DuplicateSampleId);
            }
            if cultures.culture(&sample.culture_id).is_err() {
                return Err(DomainError::SampleCultureNotFound {
                    sample: sample.id.clone(),
                    culture: sample.culture_id.clone(),
                });
            }
        }

        for sample in &samples {
            if let Some(parent_id) = sample.parent_sample_id.as_ref() {
                let parent_position =
                    positions
                        .get(parent_id)
                        .ok_or_else(|| DomainError::SampleParentNotFound {
                            sample: sample.id.clone(),
                            parent: parent_id.clone(),
                        })?;
                let parent = &samples[*parent_position];
                if parent.culture_id != sample.culture_id {
                    return Err(DomainError::SampleParentCultureMismatch {
                        sample: sample.id.clone(),
                        parent: parent_id.clone(),
                    });
                }
            }
        }

        for sample in &samples {
            let mut visited = HashSet::new();
            let mut current = sample;
            while let Some(parent_id) = current.parent_sample_id.as_ref() {
                if !visited.insert(current.id.clone()) || visited.contains(parent_id) {
                    return Err(DomainError::SampleLineageCycle);
                }
                current = &samples[positions[parent_id]];
            }
        }

        Ok(Self { samples, positions })
    }

    pub fn samples(&self) -> &[SampleRecord] {
        &self.samples
    }

    /// Returns a culture's samples chronologically; ties retain insertion order.
    pub fn samples_for_culture(&self, culture_id: &CultureId) -> Vec<&SampleRecord> {
        let mut result: Vec<&SampleRecord> = self
            .samples
            .iter()
            .filter(|sample| &sample.culture_id == culture_id)
            .collect();
        result.sort_by_key(|sample| sample.collected_at);
        result
    }

    pub fn sample(&self, id: &SampleId) -> Result<&SampleRecord, DomainError> {
        self.positions
            .get(id)
            .map(|position| &self.samples[*position])
            .ok_or_else(|| DomainError::SampleNotFound(id.clone()))
    }
}

#[cfg(test)]
fn species(id: &str, scientific_name: &str) -> Species {
    Species {
        id: SpeciesId::parse(id).unwrap(),
        scientific_name: scientific_name.to_owned(),
    }
}

#[cfg(test)]
fn strain(id: &str, species_id: &str, designation: &str) -> Strain {
    Strain {
        id: StrainId::parse(id).unwrap(),
        species_id: SpeciesId::parse(species_id).unwrap(),
        designation: designation.to_owned(),
    }
}

#[cfg(test)]
fn material(id: &str, name: &str, category: MaterialCategory) -> Material {
    Material {
        id: MaterialId::parse(id).unwrap(),
        name: name.to_owned(),
        category,
    }
}

#[cfg(test)]
fn culture_record(
    id: &str,
    strain_id: &str,
    material_id: &str,
    parent_id: Option<&str>,
    generation: u32,
) -> CultureRecord {
    CultureRecord {
        id: CultureId::parse(id).unwrap(),
        strain_id: StrainId::parse(strain_id).unwrap(),
        material_id: MaterialId::parse(material_id).unwrap(),
        parent_id: parent_id.map(|value| CultureId::parse(value).unwrap()),
        generation,
    }
}

#[cfg(test)]
fn culture_register_with_two_cultures() -> CultureRegister {
    let catalog = BiologicalCatalog::new(
        vec![species("SP-001", "Trichoderma harzianum")],
        vec![strain("STR-001", "SP-001", "BA-Tri-01")],
    )
    .unwrap();
    CultureRegister::new(
        catalog,
        vec![material("MAT-001", "PDA", MaterialCategory::CultureMedium)],
        vec![
            culture_record("CUL-001", "STR-001", "MAT-001", None, 0),
            culture_record("CUL-002", "STR-001", "MAT-001", Some("CUL-001"), 1),
        ],
    )
    .unwrap()
}

#[cfg(test)]
mod observation_tests {
    use super::*;

    fn culture_register() -> CultureRegister {
        let catalog = BiologicalCatalog::new(
            vec![Species {
                id: SpeciesId::parse("SP-1").unwrap(),
                scientific_name: "Pleurotus ostreatus".into(),
            }],
            vec![Strain {
                id: StrainId::parse("ST-1").unwrap(),
                species_id: SpeciesId::parse("SP-1").unwrap(),
                designation: "PO-01".into(),
            }],
        )
        .unwrap();
        CultureRegister::new(
            catalog,
            vec![Material {
                id: MaterialId::parse("M-1").unwrap(),
                name: "PDA".into(),
                category: MaterialCategory::CultureMedium,
            }],
            vec![CultureRecord {
                id: CultureId::parse("C-1").unwrap(),
                strain_id: StrainId::parse("ST-1").unwrap(),
                material_id: MaterialId::parse("M-1").unwrap(),
                parent_id: None,
                generation: 0,
            }],
        )
        .unwrap()
    }

    fn observation(id: &str, target: ObservationTarget, value: &str, at: i64) -> ObservationRecord {
        ObservationRecord::new(
            ObservationId::parse(id).unwrap(),
            target,
            ObservationKind::Morphology,
            value,
            at,
            None,
        )
        .unwrap()
    }

    #[test]
    fn observation_register_accepts_culture_and_sample_observations() {
        let cultures = culture_register();
        let samples = SampleRegister::new(
            vec![SampleRecord::new(
                SampleId::parse("S-1").unwrap(),
                CultureId::parse("C-1").unwrap(),
                None,
                10,
            )],
            &cultures,
        )
        .unwrap();
        let register = ObservationRegister::new(
            vec![
                observation(
                    "O-1",
                    ObservationTarget::Culture(CultureId::parse("C-1").unwrap()),
                    "white aerial mycelium",
                    20,
                ),
                observation(
                    "O-2",
                    ObservationTarget::Sample(SampleId::parse("S-1").unwrap()),
                    "dense growth",
                    30,
                ),
            ],
            &cultures,
            &samples,
        )
        .unwrap();
        assert_eq!(register.observations().len(), 2);
    }

    #[test]
    fn observation_register_rejects_duplicate_identifiers() {
        let cultures = culture_register();
        let samples = SampleRegister::new(vec![], &cultures).unwrap();
        let target = ObservationTarget::Culture(CultureId::parse("C-1").unwrap());
        let result = ObservationRegister::new(
            vec![
                observation("O-1", target.clone(), "white", 1),
                observation("O-1", target, "cream", 2),
            ],
            &cultures,
            &samples,
        );
        assert_eq!(result, Err(DomainError::DuplicateObservationId));
    }

    #[test]
    fn observation_constructor_rejects_blank_values() {
        let result = ObservationRecord::new(
            ObservationId::parse("O-1").unwrap(),
            ObservationTarget::Culture(CultureId::parse("C-1").unwrap()),
            ObservationKind::Note,
            "  ",
            1,
            None,
        );
        assert_eq!(result, Err(DomainError::InvalidObservationValue));
    }

    #[test]
    fn observation_register_rejects_unknown_culture_targets() {
        let cultures = culture_register();
        let samples = SampleRegister::new(vec![], &cultures).unwrap();
        let result = ObservationRegister::new(
            vec![observation(
                "O-1",
                ObservationTarget::Culture(CultureId::parse("C-X").unwrap()),
                "white",
                1,
            )],
            &cultures,
            &samples,
        );
        assert_eq!(
            result,
            Err(DomainError::ObservationCultureNotFound {
                observation: ObservationId::parse("O-1").unwrap(),
                culture: CultureId::parse("C-X").unwrap()
            })
        );
    }

    #[test]
    fn observation_register_rejects_unknown_sample_targets() {
        let cultures = culture_register();
        let samples = SampleRegister::new(vec![], &cultures).unwrap();
        let result = ObservationRegister::new(
            vec![observation(
                "O-1",
                ObservationTarget::Sample(SampleId::parse("S-X").unwrap()),
                "white",
                1,
            )],
            &cultures,
            &samples,
        );
        assert_eq!(
            result,
            Err(DomainError::ObservationSampleNotFound {
                observation: ObservationId::parse("O-1").unwrap(),
                sample: SampleId::parse("S-X").unwrap()
            })
        );
    }

    #[test]
    fn observations_for_target_are_chronological_and_stable_for_ties() {
        let cultures = culture_register();
        let samples = SampleRegister::new(vec![], &cultures).unwrap();
        let target = ObservationTarget::Culture(CultureId::parse("C-1").unwrap());
        let register = ObservationRegister::new(
            vec![
                observation("O-2", target.clone(), "second", 20),
                observation("O-3", target.clone(), "third", 20),
                observation("O-1", target, "first", 10),
            ],
            &cultures,
            &samples,
        )
        .unwrap();
        let timeline = register.for_target(&ObservationTarget::Culture(
            CultureId::parse("C-1").unwrap(),
        ));
        assert_eq!(
            timeline
                .iter()
                .map(|item| item.id().as_str())
                .collect::<Vec<_>>(),
            vec!["O-1", "O-2", "O-3"]
        );
    }
}

#[cfg(test)]
mod measurement_tests {
    use super::*;

    fn culture_register() -> CultureRegister {
        let catalog = BiologicalCatalog::new(
            vec![Species {
                id: SpeciesId::parse("SP-1").unwrap(),
                scientific_name: "Pleurotus ostreatus".into(),
            }],
            vec![Strain {
                id: StrainId::parse("ST-1").unwrap(),
                species_id: SpeciesId::parse("SP-1").unwrap(),
                designation: "PO-01".into(),
            }],
        )
        .unwrap();
        CultureRegister::new(
            catalog,
            vec![Material {
                id: MaterialId::parse("M-1").unwrap(),
                name: "PDA".into(),
                category: MaterialCategory::CultureMedium,
            }],
            vec![CultureRecord {
                id: CultureId::parse("C-1").unwrap(),
                strain_id: StrainId::parse("ST-1").unwrap(),
                material_id: MaterialId::parse("M-1").unwrap(),
                parent_id: None,
                generation: 0,
            }],
        )
        .unwrap()
    }

    fn measurement(id: &str, value: f64, unit: &str, at: i64) -> MeasurementRecord {
        MeasurementRecord::new(
            MeasurementId::parse(id).unwrap(),
            ObservationTarget::Culture(CultureId::parse("C-1").unwrap()),
            "temperature",
            value,
            unit,
            at,
            None,
            None,
        )
        .unwrap()
    }

    #[test]
    fn measurement_register_accepts_finite_values_with_explicit_units() {
        let cultures = culture_register();
        let samples = SampleRegister::new(vec![], &cultures).unwrap();
        let register = MeasurementRegister::new(
            vec![measurement("M-01", 24.5, "Cel", 10)],
            &cultures,
            &samples,
        )
        .unwrap();
        assert_eq!(register.measurements()[0].value(), 24.5);
        assert_eq!(register.measurements()[0].unit_code(), "Cel");
    }

    #[test]
    fn measurement_constructor_rejects_nan_and_infinite_values() {
        for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let result = MeasurementRecord::new(
                MeasurementId::parse("M-01").unwrap(),
                ObservationTarget::Culture(CultureId::parse("C-1").unwrap()),
                "temperature",
                value,
                "Cel",
                10,
                None,
                None,
            );
            assert_eq!(result, Err(DomainError::InvalidMeasurementValue));
        }
    }

    #[test]
    fn measurement_constructor_rejects_blank_variable_and_unit_codes() {
        let blank_variable = MeasurementRecord::new(
            MeasurementId::parse("M-01").unwrap(),
            ObservationTarget::Culture(CultureId::parse("C-1").unwrap()),
            " ",
            24.5,
            "Cel",
            10,
            None,
            None,
        );
        let blank_unit = MeasurementRecord::new(
            MeasurementId::parse("M-02").unwrap(),
            ObservationTarget::Culture(CultureId::parse("C-1").unwrap()),
            "temperature",
            24.5,
            " ",
            10,
            None,
            None,
        );
        assert_eq!(blank_variable, Err(DomainError::InvalidMeasurementVariable));
        assert_eq!(blank_unit, Err(DomainError::InvalidMeasurementUnit));
    }

    #[test]
    fn measurement_constructor_rejects_blank_optional_provenance_codes() {
        let blank_method = MeasurementRecord::new(
            MeasurementId::parse("M-01").unwrap(),
            ObservationTarget::Culture(CultureId::parse("C-1").unwrap()),
            "temperature",
            24.5,
            "Cel",
            10,
            Some("  ".into()),
            None,
        );
        let blank_instrument = MeasurementRecord::new(
            MeasurementId::parse("M-02").unwrap(),
            ObservationTarget::Culture(CultureId::parse("C-1").unwrap()),
            "temperature",
            24.5,
            "Cel",
            10,
            None,
            Some("".into()),
        );
        assert_eq!(blank_method, Err(DomainError::InvalidMeasurementMethod));
        assert_eq!(
            blank_instrument,
            Err(DomainError::InvalidMeasurementInstrument)
        );
    }

    #[test]
    fn measurement_register_rejects_duplicate_identifiers() {
        let cultures = culture_register();
        let samples = SampleRegister::new(vec![], &cultures).unwrap();
        let result = MeasurementRegister::new(
            vec![
                measurement("M-01", 20.0, "Cel", 1),
                measurement("M-01", 21.0, "Cel", 2),
            ],
            &cultures,
            &samples,
        );
        assert_eq!(result, Err(DomainError::DuplicateMeasurementId));
    }

    #[test]
    fn measurement_register_rejects_unknown_targets() {
        let cultures = culture_register();
        let samples = SampleRegister::new(vec![], &cultures).unwrap();
        let item = MeasurementRecord::new(
            MeasurementId::parse("M-01").unwrap(),
            ObservationTarget::Culture(CultureId::parse("C-X").unwrap()),
            "temperature",
            24.5,
            "Cel",
            10,
            None,
            None,
        )
        .unwrap();
        let result = MeasurementRegister::new(vec![item], &cultures, &samples);
        assert_eq!(
            result,
            Err(DomainError::MeasurementCultureNotFound {
                measurement: MeasurementId::parse("M-01").unwrap(),
                culture: CultureId::parse("C-X").unwrap()
            })
        );
    }

    #[test]
    fn measurements_for_target_are_chronological_and_stable_for_ties() {
        let cultures = culture_register();
        let samples = SampleRegister::new(vec![], &cultures).unwrap();
        let register = MeasurementRegister::new(
            vec![
                measurement("M-02", 22.0, "Cel", 20),
                measurement("M-03", 23.0, "Cel", 20),
                measurement("M-01", 21.0, "Cel", 10),
            ],
            &cultures,
            &samples,
        )
        .unwrap();
        let timeline = register.for_target(&ObservationTarget::Culture(
            CultureId::parse("C-1").unwrap(),
        ));
        assert_eq!(
            timeline
                .iter()
                .map(|item| item.id().as_str())
                .collect::<Vec<_>>(),
            vec!["M-01", "M-02", "M-03"]
        );
    }
}

#[cfg(test)]
mod event_sample_link_tests {
    use super::*;

    fn setup() -> (CultureRegister, SampleRegister, EventLog) {
        let catalog = BiologicalCatalog::new(
            vec![Species {
                id: SpeciesId::parse("SP-L").unwrap(),
                scientific_name: "Ganoderma lucidum".into(),
            }],
            vec![Strain {
                id: StrainId::parse("ST-L").unwrap(),
                species_id: SpeciesId::parse("SP-L").unwrap(),
                designation: "GL-01".into(),
            }],
        )
        .unwrap();
        let cultures = CultureRegister::new(
            catalog,
            vec![Material {
                id: MaterialId::parse("MAT-L").unwrap(),
                name: "Agar".into(),
                category: MaterialCategory::CultureMedium,
            }],
            vec![CultureRecord {
                id: CultureId::parse("CUL-L").unwrap(),
                strain_id: StrainId::parse("ST-L").unwrap(),
                material_id: MaterialId::parse("MAT-L").unwrap(),
                parent_id: None,
                generation: 0,
            }],
        )
        .unwrap();
        let samples = SampleRegister::new(
            vec![SampleRecord::new(
                SampleId::parse("S-L").unwrap(),
                CultureId::parse("CUL-L").unwrap(),
                None,
                100,
            )],
            &cultures,
        )
        .unwrap();
        let events = EventLog::new(
            vec![CultureEvent::new(
                EventId::parse("E-L").unwrap(),
                CultureId::parse("CUL-L").unwrap(),
                CultureEventKind::SampleCollected,
                100,
                None,
            )
            .unwrap()],
            &cultures,
        )
        .unwrap();
        (cultures, samples, events)
    }

    #[test]
    fn event_sample_links_accept_matching_culture_provenance() {
        let (_, samples, events) = setup();
        let link = EventSampleLink::new(
            EventId::parse("E-L").unwrap(),
            SampleId::parse("S-L").unwrap(),
        );
        let register = EventSampleLinkRegister::new(vec![link], &events, &samples).unwrap();
        assert_eq!(register.links().len(), 1);
    }

    #[test]
    fn event_sample_links_reject_unknown_events() {
        let (_, samples, events) = setup();
        let result = EventSampleLinkRegister::new(
            vec![EventSampleLink::new(
                EventId::parse("E-X").unwrap(),
                SampleId::parse("S-L").unwrap(),
            )],
            &events,
            &samples,
        );
        assert_eq!(
            result,
            Err(DomainError::LinkedEventNotFound(
                EventId::parse("E-X").unwrap()
            ))
        );
    }

    #[test]
    fn event_sample_links_reject_unknown_samples() {
        let (_, samples, events) = setup();
        let result = EventSampleLinkRegister::new(
            vec![EventSampleLink::new(
                EventId::parse("E-L").unwrap(),
                SampleId::parse("S-X").unwrap(),
            )],
            &events,
            &samples,
        );
        assert_eq!(
            result,
            Err(DomainError::LinkedSampleNotFound(
                SampleId::parse("S-X").unwrap()
            ))
        );
    }

    #[test]
    fn event_sample_links_reject_events_from_another_culture() {
        let catalog = BiologicalCatalog::new(
            vec![Species {
                id: SpeciesId::parse("SP-2").unwrap(),
                scientific_name: "Ganoderma lucidum".into(),
            }],
            vec![Strain {
                id: StrainId::parse("ST-2").unwrap(),
                species_id: SpeciesId::parse("SP-2").unwrap(),
                designation: "GL-02".into(),
            }],
        )
        .unwrap();
        let other_cultures = CultureRegister::new(
            catalog,
            vec![Material {
                id: MaterialId::parse("MAT-2").unwrap(),
                name: "Agar".into(),
                category: MaterialCategory::CultureMedium,
            }],
            vec![CultureRecord {
                id: CultureId::parse("CUL-2").unwrap(),
                strain_id: StrainId::parse("ST-2").unwrap(),
                material_id: MaterialId::parse("MAT-2").unwrap(),
                parent_id: None,
                generation: 0,
            }],
        )
        .unwrap();
        let events = EventLog::new(
            vec![CultureEvent::new(
                EventId::parse("E-2").unwrap(),
                CultureId::parse("CUL-2").unwrap(),
                CultureEventKind::SampleCollected,
                100,
                None,
            )
            .unwrap()],
            &other_cultures,
        )
        .unwrap();
        let (_, samples, _) = setup();
        let result = EventSampleLinkRegister::new(
            vec![EventSampleLink::new(
                EventId::parse("E-2").unwrap(),
                SampleId::parse("S-L").unwrap(),
            )],
            &events,
            &samples,
        );
        assert_eq!(
            result,
            Err(DomainError::EventSampleCultureMismatch {
                event: EventId::parse("E-2").unwrap(),
                sample: SampleId::parse("S-L").unwrap()
            })
        );
    }

    #[test]
    fn event_sample_links_reject_duplicate_pairs() {
        let (_, samples, events) = setup();
        let link = EventSampleLink::new(
            EventId::parse("E-L").unwrap(),
            SampleId::parse("S-L").unwrap(),
        );
        let result = EventSampleLinkRegister::new(vec![link.clone(), link], &events, &samples);
        assert_eq!(result, Err(DomainError::DuplicateEventSampleLink));
    }
}

#[cfg(test)]
mod evidence_event_link_tests {
    use super::*;

    fn setup() -> (
        CultureRegister,
        SampleRegister,
        EventLog,
        ObservationRegister,
        MeasurementRegister,
    ) {
        let catalog = BiologicalCatalog::new(
            vec![Species {
                id: SpeciesId::parse("SP-E").unwrap(),
                scientific_name: "Pleurotus ostreatus".into(),
            }],
            vec![Strain {
                id: StrainId::parse("ST-E").unwrap(),
                species_id: SpeciesId::parse("SP-E").unwrap(),
                designation: "PO-E".into(),
            }],
        )
        .unwrap();
        let cultures = CultureRegister::new(
            catalog,
            vec![Material {
                id: MaterialId::parse("MAT-E").unwrap(),
                name: "Agar".into(),
                category: MaterialCategory::CultureMedium,
            }],
            vec![
                CultureRecord {
                    id: CultureId::parse("CUL-E1").unwrap(),
                    strain_id: StrainId::parse("ST-E").unwrap(),
                    material_id: MaterialId::parse("MAT-E").unwrap(),
                    parent_id: None,
                    generation: 0,
                },
                CultureRecord {
                    id: CultureId::parse("CUL-E2").unwrap(),
                    strain_id: StrainId::parse("ST-E").unwrap(),
                    material_id: MaterialId::parse("MAT-E").unwrap(),
                    parent_id: None,
                    generation: 0,
                },
            ],
        )
        .unwrap();
        let samples = SampleRegister::new(
            vec![SampleRecord::new(
                SampleId::parse("S-E1").unwrap(),
                CultureId::parse("CUL-E1").unwrap(),
                None,
                10,
            )],
            &cultures,
        )
        .unwrap();
        let events = EventLog::new(
            vec![
                CultureEvent::new(
                    EventId::parse("EV-E1").unwrap(),
                    CultureId::parse("CUL-E1").unwrap(),
                    CultureEventKind::SampleCollected,
                    10,
                    None,
                )
                .unwrap(),
                CultureEvent::new(
                    EventId::parse("EV-E2").unwrap(),
                    CultureId::parse("CUL-E2").unwrap(),
                    CultureEventKind::NoteRecorded,
                    20,
                    None,
                )
                .unwrap(),
            ],
            &cultures,
        )
        .unwrap();
        let observations = ObservationRegister::new(
            vec![
                ObservationRecord::new(
                    ObservationId::parse("OBS-E1").unwrap(),
                    ObservationTarget::Culture(CultureId::parse("CUL-E1").unwrap()),
                    ObservationKind::Morphology,
                    "white growth",
                    12,
                    None,
                )
                .unwrap(),
                ObservationRecord::new(
                    ObservationId::parse("OBS-E2").unwrap(),
                    ObservationTarget::Sample(SampleId::parse("S-E1").unwrap()),
                    ObservationKind::Color,
                    "cream",
                    13,
                    None,
                )
                .unwrap(),
            ],
            &cultures,
            &samples,
        )
        .unwrap();
        let measurements = MeasurementRegister::new(
            vec![
                MeasurementRecord::new(
                    MeasurementId::parse("ME-E1").unwrap(),
                    ObservationTarget::Culture(CultureId::parse("CUL-E1").unwrap()),
                    "temperature",
                    24.0,
                    "Cel",
                    12,
                    None,
                    None,
                )
                .unwrap(),
                MeasurementRecord::new(
                    MeasurementId::parse("ME-E2").unwrap(),
                    ObservationTarget::Sample(SampleId::parse("S-E1").unwrap()),
                    "mass",
                    2.5,
                    "g",
                    13,
                    None,
                    None,
                )
                .unwrap(),
            ],
            &cultures,
            &samples,
        )
        .unwrap();
        (cultures, samples, events, observations, measurements)
    }

    #[test]
    fn observation_event_link_accepts_matching_culture_target() {
        let (_, samples, events, observations, _) = setup();
        let links = ObservationEventLinkRegister::new(
            vec![ObservationEventLink::new(
                ObservationId::parse("OBS-E1").unwrap(),
                EventId::parse("EV-E1").unwrap(),
            )],
            &observations,
            &events,
            &samples,
        )
        .unwrap();
        assert_eq!(links.links().len(), 1);
    }

    #[test]
    fn observation_event_link_accepts_matching_sample_target() {
        let (_, samples, events, observations, _) = setup();
        let links = ObservationEventLinkRegister::new(
            vec![ObservationEventLink::new(
                ObservationId::parse("OBS-E2").unwrap(),
                EventId::parse("EV-E1").unwrap(),
            )],
            &observations,
            &events,
            &samples,
        )
        .unwrap();
        assert_eq!(links.for_event(&EventId::parse("EV-E1").unwrap()).len(), 1);
    }

    #[test]
    fn observation_event_link_rejects_cross_culture_event() {
        let (_, samples, events, observations, _) = setup();
        let result = ObservationEventLinkRegister::new(
            vec![ObservationEventLink::new(
                ObservationId::parse("OBS-E1").unwrap(),
                EventId::parse("EV-E2").unwrap(),
            )],
            &observations,
            &events,
            &samples,
        );
        assert_eq!(
            result,
            Err(DomainError::ObservationEventCultureMismatch {
                observation: ObservationId::parse("OBS-E1").unwrap(),
                event: EventId::parse("EV-E2").unwrap(),
            })
        );
    }

    #[test]
    fn measurement_event_link_accepts_matching_sample_target() {
        let (_, samples, events, _, measurements) = setup();
        let links = MeasurementEventLinkRegister::new(
            vec![MeasurementEventLink::new(
                MeasurementId::parse("ME-E2").unwrap(),
                EventId::parse("EV-E1").unwrap(),
            )],
            &measurements,
            &events,
            &samples,
        )
        .unwrap();
        assert_eq!(links.links().len(), 1);
    }

    #[test]
    fn measurement_event_link_rejects_cross_culture_event() {
        let (_, samples, events, _, measurements) = setup();
        let result = MeasurementEventLinkRegister::new(
            vec![MeasurementEventLink::new(
                MeasurementId::parse("ME-E1").unwrap(),
                EventId::parse("EV-E2").unwrap(),
            )],
            &measurements,
            &events,
            &samples,
        );
        assert_eq!(
            result,
            Err(DomainError::MeasurementEventCultureMismatch {
                measurement: MeasurementId::parse("ME-E1").unwrap(),
                event: EventId::parse("EV-E2").unwrap(),
            })
        );
    }

    #[test]
    fn evidence_event_links_reject_duplicate_pairs() {
        let (_, samples, events, observations, _) = setup();
        let link = ObservationEventLink::new(
            ObservationId::parse("OBS-E1").unwrap(),
            EventId::parse("EV-E1").unwrap(),
        );
        let result = ObservationEventLinkRegister::new(
            vec![link.clone(), link],
            &observations,
            &events,
            &samples,
        );
        assert_eq!(result, Err(DomainError::DuplicateEvidenceEventLink));
    }
}

#[cfg(test)]
mod protocol_tests {
    use super::*;

    fn valid_protocol() -> ProtocolDefinition {
        ProtocolDefinition::new(
            ProtocolId::parse("PR-01").unwrap(),
            1,
            "Liquid culture preparation",
            vec![
                ProtocolStep::new(1, "Prepare medium", "Dissolve ingredients and sterilize"),
                ProtocolStep::new(2, "Inoculate", "Transfer the selected inoculum aseptically"),
            ],
        )
        .unwrap()
    }

    #[test]
    fn protocol_requires_a_positive_version() {
        let result =
            ProtocolDefinition::new(ProtocolId::parse("PR-01").unwrap(), 0, "Protocol", vec![]);
        assert_eq!(result, Err(DomainError::InvalidProtocolVersion));
    }

    #[test]
    fn protocol_requires_nonblank_title() {
        let result = ProtocolDefinition::new(ProtocolId::parse("PR-01").unwrap(), 1, "  ", vec![]);
        assert_eq!(result, Err(DomainError::InvalidProtocolTitle));
    }

    #[test]
    fn protocol_steps_must_be_numbered_from_one_without_gaps() {
        let result = ProtocolDefinition::new(
            ProtocolId::parse("PR-01").unwrap(),
            1,
            "Protocol",
            vec![
                ProtocolStep::new(1, "First", "Do first"),
                ProtocolStep::new(3, "Third", "Do third"),
            ],
        );
        assert_eq!(result, Err(DomainError::InvalidProtocolStepOrder));
    }

    #[test]
    fn protocol_steps_require_nonblank_title_and_instruction() {
        let result = ProtocolDefinition::new(
            ProtocolId::parse("PR-01").unwrap(),
            1,
            "Protocol",
            vec![ProtocolStep::new(1, "Step", "  ")],
        );
        assert_eq!(result, Err(DomainError::InvalidProtocolStepInstruction));
    }

    #[test]
    fn protocol_requires_at_least_one_step() {
        let result =
            ProtocolDefinition::new(ProtocolId::parse("PR-01").unwrap(), 1, "Protocol", vec![]);
        assert_eq!(result, Err(DomainError::ProtocolRequiresStep));
    }

    #[test]
    fn protocol_register_rejects_duplicate_versions() {
        let first = valid_protocol();
        let duplicate = valid_protocol();
        let result = ProtocolRegister::new(vec![first, duplicate]);
        assert_eq!(result, Err(DomainError::DuplicateProtocolVersion));
    }

    #[test]
    fn protocol_register_preserves_versions_and_supports_exact_lookup() {
        let first = valid_protocol();
        let second = ProtocolDefinition::new(
            ProtocolId::parse("PR-01").unwrap(),
            2,
            "Liquid culture preparation",
            vec![ProtocolStep::new(1, "Prepare", "Prepare the medium")],
        )
        .unwrap();
        let register = ProtocolRegister::new(vec![first, second]).unwrap();
        assert_eq!(register.protocols().len(), 2);
        assert_eq!(
            register
                .version(&ProtocolId::parse("PR-01").unwrap(), 2)
                .unwrap()
                .version(),
            2
        );
    }
}

#[cfg(test)]
mod experiment_tests {
    use super::*;

    fn setup() -> (CultureRegister, SampleRegister, ProtocolRegister) {
        let catalog = BiologicalCatalog::new(
            vec![Species {
                id: SpeciesId::parse("SP-X").unwrap(),
                scientific_name: "Pleurotus ostreatus".into(),
            }],
            vec![Strain {
                id: StrainId::parse("ST-X").unwrap(),
                species_id: SpeciesId::parse("SP-X").unwrap(),
                designation: "PO-X".into(),
            }],
        )
        .unwrap();
        let cultures = CultureRegister::new(
            catalog,
            vec![Material {
                id: MaterialId::parse("MAT-X").unwrap(),
                name: "Agar".into(),
                category: MaterialCategory::CultureMedium,
            }],
            vec![CultureRecord {
                id: CultureId::parse("CUL-X").unwrap(),
                strain_id: StrainId::parse("ST-X").unwrap(),
                material_id: MaterialId::parse("MAT-X").unwrap(),
                parent_id: None,
                generation: 0,
            }],
        )
        .unwrap();
        let samples = SampleRegister::new(
            vec![SampleRecord::new(
                SampleId::parse("S-X").unwrap(),
                CultureId::parse("CUL-X").unwrap(),
                None,
                10,
            )],
            &cultures,
        )
        .unwrap();
        let protocol = ProtocolDefinition::new(
            ProtocolId::parse("PR-X").unwrap(),
            2,
            "Growth trial",
            vec![ProtocolStep::new(1, "Inoculate", "Apply inoculum")],
        )
        .unwrap();
        (
            cultures,
            samples,
            ProtocolRegister::new(vec![protocol]).unwrap(),
        )
    }

    fn unit(id: &str, target: ObservationTarget, replicate: u32) -> ExperimentalUnit {
        ExperimentalUnit::new(ExperimentalUnitId::parse(id).unwrap(), target, replicate)
    }

    fn experiment(units: Vec<ExperimentalUnit>) -> ExperimentRecord {
        ExperimentRecord::new(
            ExperimentId::parse("EX-01").unwrap(),
            "Temperature comparison",
            ProtocolId::parse("PR-X").unwrap(),
            2,
            100,
            Some(200),
            units,
        )
        .unwrap()
    }

    #[test]
    fn experiment_requires_nonblank_title() {
        let result = ExperimentRecord::new(
            ExperimentId::parse("EX-01").unwrap(),
            "  ",
            ProtocolId::parse("PR-X").unwrap(),
            2,
            100,
            None,
            vec![unit(
                "U-1",
                ObservationTarget::Culture(CultureId::parse("CUL-X").unwrap()),
                1,
            )],
        );
        assert_eq!(result, Err(DomainError::InvalidExperimentTitle));
    }

    #[test]
    fn experiment_rejects_end_before_start() {
        let result = ExperimentRecord::new(
            ExperimentId::parse("EX-01").unwrap(),
            "Trial",
            ProtocolId::parse("PR-X").unwrap(),
            2,
            200,
            Some(100),
            vec![unit(
                "U-1",
                ObservationTarget::Culture(CultureId::parse("CUL-X").unwrap()),
                1,
            )],
        );
        assert_eq!(result, Err(DomainError::InvalidExperimentDateRange));
    }

    #[test]
    fn experiment_requires_at_least_one_unit() {
        let result = ExperimentRecord::new(
            ExperimentId::parse("EX-01").unwrap(),
            "Trial",
            ProtocolId::parse("PR-X").unwrap(),
            2,
            100,
            None,
            vec![],
        );
        assert_eq!(result, Err(DomainError::ExperimentRequiresUnit));
    }

    #[test]
    fn experiment_register_requires_exact_protocol_revision() {
        let (cultures, samples, protocols) = setup();
        let item = experiment(vec![unit(
            "U-1",
            ObservationTarget::Culture(CultureId::parse("CUL-X").unwrap()),
            1,
        )]);
        let result = ExperimentRegister::new(vec![item], &protocols, &cultures, &samples);
        assert!(result.is_ok());
        let missing = ExperimentRecord::new(
            ExperimentId::parse("EX-02").unwrap(),
            "Trial",
            ProtocolId::parse("PR-X").unwrap(),
            1,
            100,
            None,
            vec![unit(
                "U-2",
                ObservationTarget::Culture(CultureId::parse("CUL-X").unwrap()),
                1,
            )],
        )
        .unwrap();
        assert_eq!(
            ExperimentRegister::new(vec![missing], &protocols, &cultures, &samples),
            Err(DomainError::ProtocolVersionNotFound)
        );
    }

    #[test]
    fn experiment_register_rejects_unknown_biological_targets() {
        let (cultures, samples, protocols) = setup();
        let item = experiment(vec![unit(
            "U-1",
            ObservationTarget::Sample(SampleId::parse("S-MISSING").unwrap()),
            1,
        )]);
        assert_eq!(
            ExperimentRegister::new(vec![item], &protocols, &cultures, &samples),
            Err(DomainError::ExperimentalUnitTargetNotFound)
        );
    }

    #[test]
    fn experiment_record_rejects_duplicate_replicate_for_same_target() {
        let target = ObservationTarget::Culture(CultureId::parse("CUL-X").unwrap());
        let result = ExperimentRecord::new(
            ExperimentId::parse("EX-01").unwrap(),
            "Temperature comparison",
            ProtocolId::parse("PR-X").unwrap(),
            2,
            100,
            Some(200),
            vec![unit("U-1", target.clone(), 1), unit("U-2", target, 1)],
        );
        assert_eq!(result, Err(DomainError::DuplicateExperimentalReplicate));
    }

    #[test]
    fn experiment_register_accepts_distinct_replicates_and_indexes() {
        let (cultures, samples, protocols) = setup();
        let target = ObservationTarget::Culture(CultureId::parse("CUL-X").unwrap());
        let item = experiment(vec![unit("U-1", target.clone(), 1), unit("U-2", target, 2)]);
        let register =
            ExperimentRegister::new(vec![item], &protocols, &cultures, &samples).unwrap();
        assert_eq!(register.experiments().len(), 1);
        assert_eq!(register.experiments()[0].units().len(), 2);
    }
}

#[cfg(test)]
mod protocol_execution_tests {
    use super::*;

    fn setup() -> (
        CultureRegister,
        SampleRegister,
        ProtocolRegister,
        ExperimentRegister,
    ) {
        let catalog = BiologicalCatalog::new(
            vec![Species {
                id: SpeciesId::parse("SP-EX").unwrap(),
                scientific_name: "Agaricus bisporus".into(),
            }],
            vec![Strain {
                id: StrainId::parse("ST-EX").unwrap(),
                species_id: SpeciesId::parse("SP-EX").unwrap(),
                designation: "AB-1".into(),
            }],
        )
        .unwrap();
        let cultures = CultureRegister::new(
            catalog,
            vec![Material {
                id: MaterialId::parse("MAT-EX").unwrap(),
                name: "Agar".into(),
                category: MaterialCategory::CultureMedium,
            }],
            vec![CultureRecord {
                id: CultureId::parse("CUL-EX").unwrap(),
                strain_id: StrainId::parse("ST-EX").unwrap(),
                material_id: MaterialId::parse("MAT-EX").unwrap(),
                parent_id: None,
                generation: 0,
            }],
        )
        .unwrap();
        let samples = SampleRegister::new(vec![], &cultures).unwrap();
        let protocol = ProtocolDefinition::new(
            ProtocolId::parse("PR-EX").unwrap(),
            3,
            "In vitro propagation",
            vec![
                ProtocolStep::new(1, "Prepare", "Prepare the medium"),
                ProtocolStep::new(2, "Inoculate", "Transfer the inoculum"),
            ],
        )
        .unwrap();
        let protocols = ProtocolRegister::new(vec![protocol]).unwrap();
        let experiment = ExperimentRecord::new(
            ExperimentId::parse("EXP-EX").unwrap(),
            "Propagation trial",
            ProtocolId::parse("PR-EX").unwrap(),
            3,
            100,
            None,
            vec![ExperimentalUnit::new(
                ExperimentalUnitId::parse("UNIT-EX").unwrap(),
                ObservationTarget::Culture(CultureId::parse("CUL-EX").unwrap()),
                1,
            )],
        )
        .unwrap();
        let experiments =
            ExperimentRegister::new(vec![experiment], &protocols, &cultures, &samples).unwrap();
        (cultures, samples, protocols, experiments)
    }

    fn outcome(id: &str, step: u32, status: ProtocolStepStatus) -> ProtocolStepOutcome {
        ProtocolStepOutcome::new(
            ProtocolStepExecutionId::parse(id).unwrap(),
            ExperimentId::parse("EXP-EX").unwrap(),
            ExperimentalUnitId::parse("UNIT-EX").unwrap(),
            step,
            status,
            150,
            Some("operator-1".into()),
            None,
        )
        .unwrap()
    }

    #[test]
    fn protocol_step_outcome_rejects_blank_actor() {
        let result = ProtocolStepOutcome::new(
            ProtocolStepExecutionId::parse("RUN-1").unwrap(),
            ExperimentId::parse("EXP-EX").unwrap(),
            ExperimentalUnitId::parse("UNIT-EX").unwrap(),
            1,
            ProtocolStepStatus::Completed,
            150,
            Some("  ".into()),
            None,
        );
        assert_eq!(result, Err(DomainError::InvalidActorIdentifier));
    }

    #[test]
    fn protocol_step_outcome_requires_positive_step_number() {
        let result = ProtocolStepOutcome::new(
            ProtocolStepExecutionId::parse("RUN-1").unwrap(),
            ExperimentId::parse("EXP-EX").unwrap(),
            ExperimentalUnitId::parse("UNIT-EX").unwrap(),
            0,
            ProtocolStepStatus::Completed,
            150,
            None,
            None,
        );
        assert_eq!(result, Err(DomainError::InvalidProtocolStepOrder));
    }

    #[test]
    fn execution_register_rejects_unknown_experiment() {
        let (cultures, samples, protocols, experiments) = setup();
        let mut item = outcome("RUN-1", 1, ProtocolStepStatus::Completed);
        item.experiment_id = ExperimentId::parse("MISSING").unwrap();
        assert_eq!(
            ProtocolExecutionRegister::new(vec![item], &experiments, &protocols),
            Err(DomainError::ExecutionExperimentNotFound)
        );
        let _ = (cultures, samples);
    }

    #[test]
    fn execution_register_rejects_unit_not_attached_to_experiment() {
        let (_, _, protocols, experiments) = setup();
        let mut item = outcome("RUN-1", 1, ProtocolStepStatus::Completed);
        item.unit_id = ExperimentalUnitId::parse("OTHER").unwrap();
        assert_eq!(
            ProtocolExecutionRegister::new(vec![item], &experiments, &protocols),
            Err(DomainError::ExecutionUnitNotFound)
        );
    }

    #[test]
    fn execution_register_rejects_step_outside_pinned_protocol_revision() {
        let (_, _, protocols, experiments) = setup();
        let result = ProtocolExecutionRegister::new(
            vec![outcome("RUN-1", 3, ProtocolStepStatus::Completed)],
            &experiments,
            &protocols,
        );
        assert_eq!(result, Err(DomainError::ExecutionStepNotFound));
    }

    #[test]
    fn execution_register_rejects_duplicate_outcome_for_same_unit_and_step() {
        let (_, _, protocols, experiments) = setup();
        let result = ProtocolExecutionRegister::new(
            vec![
                outcome("RUN-1", 1, ProtocolStepStatus::Completed),
                outcome("RUN-2", 1, ProtocolStepStatus::Skipped),
            ],
            &experiments,
            &protocols,
        );
        assert_eq!(result, Err(DomainError::DuplicateProtocolStepOutcome));
    }

    #[test]
    fn execution_register_accepts_step_outcomes_and_keeps_status() {
        let (_, _, protocols, experiments) = setup();
        let register = ProtocolExecutionRegister::new(
            vec![
                outcome("RUN-1", 1, ProtocolStepStatus::Completed),
                outcome("RUN-2", 2, ProtocolStepStatus::Blocked),
            ],
            &experiments,
            &protocols,
        )
        .unwrap();
        assert_eq!(register.outcomes().len(), 2);
        assert_eq!(register.outcomes()[1].status(), ProtocolStepStatus::Blocked);
    }
}

#[cfg(test)]
mod experiment_lifecycle_tests {
    use super::*;

    fn setup() -> (ProtocolRegister, ExperimentRegister) {
        let protocol = ProtocolDefinition::new(
            ProtocolId::parse("PR-LIFE").unwrap(),
            1,
            "Lifecycle protocol",
            vec![
                ProtocolStep::new(1, "Prepare", "Prepare"),
                ProtocolStep::new(2, "Run", "Run"),
            ],
        )
        .unwrap();
        let protocols = ProtocolRegister::new(vec![protocol]).unwrap();
        let catalog = BiologicalCatalog::new(
            vec![Species {
                id: SpeciesId::parse("SP-LIFE").unwrap(),
                scientific_name: "Pleurotus ostreatus".into(),
            }],
            vec![Strain {
                id: StrainId::parse("ST-LIFE").unwrap(),
                species_id: SpeciesId::parse("SP-LIFE").unwrap(),
                designation: "PO-L".into(),
            }],
        )
        .unwrap();
        let cultures = CultureRegister::new(
            catalog,
            vec![Material {
                id: MaterialId::parse("MAT-LIFE").unwrap(),
                name: "Agar".into(),
                category: MaterialCategory::CultureMedium,
            }],
            vec![CultureRecord {
                id: CultureId::parse("CUL-LIFE").unwrap(),
                strain_id: StrainId::parse("ST-LIFE").unwrap(),
                material_id: MaterialId::parse("MAT-LIFE").unwrap(),
                parent_id: None,
                generation: 0,
            }],
        )
        .unwrap();
        let samples = SampleRegister::new(vec![], &cultures).unwrap();
        let experiment = ExperimentRecord::new(
            ExperimentId::parse("EXP-LIFE").unwrap(),
            "Lifecycle test",
            ProtocolId::parse("PR-LIFE").unwrap(),
            1,
            100,
            None,
            vec![
                ExperimentalUnit::new(
                    ExperimentalUnitId::parse("U-L1").unwrap(),
                    ObservationTarget::Culture(CultureId::parse("CUL-LIFE").unwrap()),
                    1,
                ),
                ExperimentalUnit::new(
                    ExperimentalUnitId::parse("U-L2").unwrap(),
                    ObservationTarget::Culture(CultureId::parse("CUL-LIFE").unwrap()),
                    2,
                ),
            ],
        )
        .unwrap();
        let experiments =
            ExperimentRegister::new(vec![experiment], &protocols, &cultures, &samples).unwrap();
        (protocols, experiments)
    }

    fn status_event(id: &str, status: ExperimentStatus, at: i64) -> ExperimentStatusEvent {
        ExperimentStatusEvent::new(
            ExperimentStatusEventId::parse(id).unwrap(),
            ExperimentId::parse("EXP-LIFE").unwrap(),
            status,
            at,
            Some("operator".into()),
        )
        .unwrap()
    }

    #[test]
    fn experiment_status_starts_as_planned_without_an_event() {
        let (_, experiments) = setup();
        let register = ExperimentStatusRegister::new(vec![], &experiments).unwrap();
        assert_eq!(
            register.status(&ExperimentId::parse("EXP-LIFE").unwrap(), &experiments),
            Ok(ExperimentStatus::Planned)
        );
    }

    #[test]
    fn experiment_status_allows_run_suspend_resume_and_complete() {
        let (_, experiments) = setup();
        let register = ExperimentStatusRegister::new(
            vec![
                status_event("S1", ExperimentStatus::Running, 110),
                status_event("S2", ExperimentStatus::Suspended, 120),
                status_event("S3", ExperimentStatus::Running, 130),
                status_event("S4", ExperimentStatus::Completed, 140),
            ],
            &experiments,
        )
        .unwrap();
        assert_eq!(
            register.status(&ExperimentId::parse("EXP-LIFE").unwrap(), &experiments),
            Ok(ExperimentStatus::Completed)
        );
    }

    #[test]
    fn experiment_status_rejects_resuming_after_completion() {
        let (_, experiments) = setup();
        let result = ExperimentStatusRegister::new(
            vec![
                status_event("S1", ExperimentStatus::Running, 110),
                status_event("S2", ExperimentStatus::Completed, 120),
                status_event("S3", ExperimentStatus::Running, 130),
            ],
            &experiments,
        );
        assert_eq!(result, Err(DomainError::InvalidExperimentStatusTransition));
    }

    #[test]
    fn experiment_status_rejects_timestamp_regression() {
        let (_, experiments) = setup();
        let result = ExperimentStatusRegister::new(
            vec![
                status_event("S1", ExperimentStatus::Running, 120),
                status_event("S2", ExperimentStatus::Suspended, 110),
            ],
            &experiments,
        );
        assert_eq!(
            result,
            Err(DomainError::ExperimentStatusTimestampRegression)
        );
    }

    #[test]
    fn experiment_status_rejects_duplicate_event_ids() {
        let (_, experiments) = setup();
        let result = ExperimentStatusRegister::new(
            vec![
                status_event("S1", ExperimentStatus::Running, 110),
                status_event("S1", ExperimentStatus::Suspended, 120),
            ],
            &experiments,
        );
        assert_eq!(result, Err(DomainError::DuplicateExperimentStatusEventId));
    }

    #[test]
    fn experiment_progress_is_derived_across_all_units_and_steps() {
        let (protocols, experiments) = setup();
        let outcomes = vec![
            ProtocolStepOutcome::new(
                ProtocolStepExecutionId::parse("O1").unwrap(),
                ExperimentId::parse("EXP-LIFE").unwrap(),
                ExperimentalUnitId::parse("U-L1").unwrap(),
                1,
                ProtocolStepStatus::Completed,
                110,
                None,
                None,
            )
            .unwrap(),
            ProtocolStepOutcome::new(
                ProtocolStepExecutionId::parse("O2").unwrap(),
                ExperimentId::parse("EXP-LIFE").unwrap(),
                ExperimentalUnitId::parse("U-L1").unwrap(),
                2,
                ProtocolStepStatus::Skipped,
                120,
                None,
                None,
            )
            .unwrap(),
            ProtocolStepOutcome::new(
                ProtocolStepExecutionId::parse("O3").unwrap(),
                ExperimentId::parse("EXP-LIFE").unwrap(),
                ExperimentalUnitId::parse("U-L2").unwrap(),
                1,
                ProtocolStepStatus::Blocked,
                130,
                None,
                None,
            )
            .unwrap(),
        ];
        let executions =
            ProtocolExecutionRegister::new(outcomes, &experiments, &protocols).unwrap();
        let amendments = ProtocolStepOutcomeAmendmentRegister::new(vec![], &executions).unwrap();
        assert_eq!(
            executions.progress_for_experiment(
                &ExperimentId::parse("EXP-LIFE").unwrap(),
                &experiments,
                &protocols,
                &amendments
            ),
            Ok(ExperimentProgress {
                total_steps: 4,
                completed_steps: 1,
                skipped_steps: 1,
                blocked_steps: 1,
                pending_steps: 1,
            })
        );
    }

    #[test]
    fn experiment_progress_rejects_unknown_experiment() {
        let (protocols, experiments) = setup();
        let executions = ProtocolExecutionRegister::new(vec![], &experiments, &protocols).unwrap();
        let amendments = ProtocolStepOutcomeAmendmentRegister::new(vec![], &executions).unwrap();
        assert_eq!(
            executions.progress_for_experiment(
                &ExperimentId::parse("UNKNOWN").unwrap(),
                &experiments,
                &protocols,
                &amendments
            ),
            Err(DomainError::ExperimentNotFound)
        );
    }

    #[test]
    fn experiment_status_lookup_rejects_unknown_experiment() {
        let (_, experiments) = setup();
        let register = ExperimentStatusRegister::new(vec![], &experiments).unwrap();
        assert_eq!(
            register.status(&ExperimentId::parse("UNKNOWN").unwrap(), &experiments),
            Err(DomainError::ExperimentNotFound)
        );
    }
}

#[cfg(test)]
mod protocol_outcome_amendment_tests {
    use super::*;

    fn setup() -> (
        ProtocolRegister,
        ExperimentRegister,
        ProtocolExecutionRegister,
    ) {
        let protocol = ProtocolDefinition::new(
            ProtocolId::parse("PR-AMD").unwrap(),
            1,
            "Amendment protocol",
            vec![
                ProtocolStep::new(1, "Observe", "Record observation"),
                ProtocolStep::new(2, "Measure", "Record measurement"),
            ],
        )
        .unwrap();
        let protocols = ProtocolRegister::new(vec![protocol]).unwrap();
        let catalog = BiologicalCatalog::new(
            vec![Species {
                id: SpeciesId::parse("SP-AMD").unwrap(),
                scientific_name: "Pleurotus ostreatus".into(),
            }],
            vec![Strain {
                id: StrainId::parse("ST-AMD").unwrap(),
                species_id: SpeciesId::parse("SP-AMD").unwrap(),
                designation: "PO-A".into(),
            }],
        )
        .unwrap();
        let cultures = CultureRegister::new(
            catalog,
            vec![Material {
                id: MaterialId::parse("MAT-AMD").unwrap(),
                name: "Agar".into(),
                category: MaterialCategory::CultureMedium,
            }],
            vec![CultureRecord {
                id: CultureId::parse("CUL-AMD").unwrap(),
                strain_id: StrainId::parse("ST-AMD").unwrap(),
                material_id: MaterialId::parse("MAT-AMD").unwrap(),
                parent_id: None,
                generation: 0,
            }],
        )
        .unwrap();
        let samples = SampleRegister::new(vec![], &cultures).unwrap();
        let experiment = ExperimentRecord::new(
            ExperimentId::parse("EXP-AMD").unwrap(),
            "Amendment trial",
            ProtocolId::parse("PR-AMD").unwrap(),
            1,
            100,
            None,
            vec![ExperimentalUnit::new(
                ExperimentalUnitId::parse("UNIT-AMD").unwrap(),
                ObservationTarget::Culture(CultureId::parse("CUL-AMD").unwrap()),
                1,
            )],
        )
        .unwrap();
        let experiments =
            ExperimentRegister::new(vec![experiment], &protocols, &cultures, &samples).unwrap();
        let outcomes = ProtocolExecutionRegister::new(
            vec![
                ProtocolStepOutcome::new(
                    ProtocolStepExecutionId::parse("OUT-1").unwrap(),
                    ExperimentId::parse("EXP-AMD").unwrap(),
                    ExperimentalUnitId::parse("UNIT-AMD").unwrap(),
                    1,
                    ProtocolStepStatus::Completed,
                    110,
                    None,
                    None,
                )
                .unwrap(),
                ProtocolStepOutcome::new(
                    ProtocolStepExecutionId::parse("OUT-2").unwrap(),
                    ExperimentId::parse("EXP-AMD").unwrap(),
                    ExperimentalUnitId::parse("UNIT-AMD").unwrap(),
                    2,
                    ProtocolStepStatus::Blocked,
                    120,
                    None,
                    None,
                )
                .unwrap(),
            ],
            &experiments,
            &protocols,
        )
        .unwrap();
        (protocols, experiments, outcomes)
    }

    fn amendment(
        id: &str,
        outcome_id: &str,
        supersedes: Option<&str>,
        status: ProtocolStepStatus,
        at: i64,
        reason: &str,
    ) -> ProtocolStepOutcomeAmendment {
        ProtocolStepOutcomeAmendment::new(
            ProtocolStepOutcomeAmendmentId::parse(id).unwrap(),
            ProtocolStepExecutionId::parse(outcome_id).unwrap(),
            supersedes.map(|value| ProtocolStepOutcomeAmendmentId::parse(value).unwrap()),
            status,
            at,
            Some("reviewer".into()),
            reason,
        )
        .unwrap()
    }

    #[test]
    fn amendment_requires_a_nonblank_reason() {
        let result = ProtocolStepOutcomeAmendment::new(
            ProtocolStepOutcomeAmendmentId::parse("AMD-1").unwrap(),
            ProtocolStepExecutionId::parse("OUT-1").unwrap(),
            None,
            ProtocolStepStatus::Skipped,
            130,
            None,
            "  ",
        );
        assert_eq!(result, Err(DomainError::InvalidAmendmentReason));
    }

    #[test]
    fn amendment_register_rejects_unknown_original_outcome() {
        let (_, _, outcomes) = setup();
        let result = ProtocolStepOutcomeAmendmentRegister::new(
            vec![amendment(
                "AMD-1",
                "MISSING",
                None,
                ProtocolStepStatus::Skipped,
                130,
                "Transcription correction",
            )],
            &outcomes,
        );
        assert_eq!(result, Err(DomainError::AmendedOutcomeNotFound));
    }

    #[test]
    fn amendment_register_rejects_duplicate_amendment_ids() {
        let (_, _, outcomes) = setup();
        let result = ProtocolStepOutcomeAmendmentRegister::new(
            vec![
                amendment(
                    "AMD-1",
                    "OUT-1",
                    None,
                    ProtocolStepStatus::Skipped,
                    130,
                    "Correction A",
                ),
                amendment(
                    "AMD-1",
                    "OUT-1",
                    Some("AMD-1"),
                    ProtocolStepStatus::Blocked,
                    140,
                    "Correction B",
                ),
            ],
            &outcomes,
        );
        assert_eq!(result, Err(DomainError::DuplicateAmendmentId));
    }

    #[test]
    fn amendment_register_rejects_missing_superseded_amendment() {
        let (_, _, outcomes) = setup();
        let result = ProtocolStepOutcomeAmendmentRegister::new(
            vec![amendment(
                "AMD-2",
                "OUT-1",
                Some("MISSING"),
                ProtocolStepStatus::Blocked,
                140,
                "Correction",
            )],
            &outcomes,
        );
        assert_eq!(result, Err(DomainError::AmendmentParentNotFound));
    }

    #[test]
    fn amendment_register_rejects_two_competing_first_amendments() {
        let (_, _, outcomes) = setup();
        let result = ProtocolStepOutcomeAmendmentRegister::new(
            vec![
                amendment(
                    "AMD-1",
                    "OUT-1",
                    None,
                    ProtocolStepStatus::Skipped,
                    130,
                    "Correction A",
                ),
                amendment(
                    "AMD-2",
                    "OUT-1",
                    None,
                    ProtocolStepStatus::Blocked,
                    140,
                    "Correction B",
                ),
            ],
            &outcomes,
        );
        assert_eq!(result, Err(DomainError::AmendmentChainConflict));
    }

    #[test]
    fn amendment_chain_must_reference_the_same_original_outcome() {
        let (_, _, outcomes) = setup();
        let result = ProtocolStepOutcomeAmendmentRegister::new(
            vec![
                amendment(
                    "AMD-1",
                    "OUT-1",
                    None,
                    ProtocolStepStatus::Skipped,
                    130,
                    "First correction",
                ),
                amendment(
                    "AMD-2",
                    "OUT-2",
                    Some("AMD-1"),
                    ProtocolStepStatus::Completed,
                    140,
                    "Wrong chain",
                ),
            ],
            &outcomes,
        );
        assert_eq!(result, Err(DomainError::AmendmentChainMismatch));
    }

    #[test]
    fn amendment_chain_rejects_timestamp_regression() {
        let (_, _, outcomes) = setup();
        let result = ProtocolStepOutcomeAmendmentRegister::new(
            vec![
                amendment(
                    "AMD-1",
                    "OUT-1",
                    None,
                    ProtocolStepStatus::Skipped,
                    140,
                    "First correction",
                ),
                amendment(
                    "AMD-2",
                    "OUT-1",
                    Some("AMD-1"),
                    ProtocolStepStatus::Completed,
                    130,
                    "Second correction",
                ),
            ],
            &outcomes,
        );
        assert_eq!(result, Err(DomainError::AmendmentTimestampRegression));
    }

    #[test]
    fn latest_amendment_is_effective_without_erasing_original_outcome() {
        let (_, _, outcomes) = setup();
        let original = outcomes
            .outcomes()
            .iter()
            .find(|item| item.id().as_str() == "OUT-1")
            .unwrap();
        let amendments = ProtocolStepOutcomeAmendmentRegister::new(
            vec![
                amendment(
                    "AMD-1",
                    "OUT-1",
                    None,
                    ProtocolStepStatus::Skipped,
                    130,
                    "Corrected initial entry",
                ),
                amendment(
                    "AMD-2",
                    "OUT-1",
                    Some("AMD-1"),
                    ProtocolStepStatus::Blocked,
                    140,
                    "Review found the step blocked",
                ),
            ],
            &outcomes,
        )
        .unwrap();
        assert_eq!(original.status(), ProtocolStepStatus::Completed);
        assert_eq!(
            amendments.effective_status(original),
            ProtocolStepStatus::Blocked
        );
        assert_eq!(amendments.for_outcome(original.id()).len(), 2);
    }

    #[test]
    fn experiment_progress_uses_amended_effective_status() {
        let (protocols, experiments, outcomes) = setup();
        let amendments = ProtocolStepOutcomeAmendmentRegister::new(
            vec![amendment(
                "AMD-1",
                "OUT-1",
                None,
                ProtocolStepStatus::Skipped,
                130,
                "Corrected status",
            )],
            &outcomes,
        )
        .unwrap();
        assert_eq!(
            outcomes.progress_for_experiment(
                &ExperimentId::parse("EXP-AMD").unwrap(),
                &experiments,
                &protocols,
                &amendments
            ),
            Ok(ExperimentProgress {
                total_steps: 2,
                completed_steps: 0,
                skipped_steps: 1,
                blocked_steps: 1,
                pending_steps: 0
            })
        );
    }
}

#[cfg(test)]
mod experiment_evidence_link_tests {
    use super::*;

    fn setup() -> (ExperimentRegister, ObservationRegister, MeasurementRegister) {
        let protocol = ProtocolDefinition::new(
            ProtocolId::parse("PR-EV").unwrap(),
            1,
            "Evidence protocol",
            vec![ProtocolStep::new(1, "Observe", "Observe")],
        )
        .unwrap();
        let protocols = ProtocolRegister::new(vec![protocol]).unwrap();
        let catalog = BiologicalCatalog::new(
            vec![Species {
                id: SpeciesId::parse("SP-EV").unwrap(),
                scientific_name: "Pleurotus ostreatus".into(),
            }],
            vec![Strain {
                id: StrainId::parse("ST-EV").unwrap(),
                species_id: SpeciesId::parse("SP-EV").unwrap(),
                designation: "PO-EV".into(),
            }],
        )
        .unwrap();
        let cultures = CultureRegister::new(
            catalog,
            vec![Material {
                id: MaterialId::parse("MAT-EV").unwrap(),
                name: "Agar".into(),
                category: MaterialCategory::CultureMedium,
            }],
            vec![
                CultureRecord {
                    id: CultureId::parse("CUL-EV1").unwrap(),
                    strain_id: StrainId::parse("ST-EV").unwrap(),
                    material_id: MaterialId::parse("MAT-EV").unwrap(),
                    parent_id: None,
                    generation: 0,
                },
                CultureRecord {
                    id: CultureId::parse("CUL-EV2").unwrap(),
                    strain_id: StrainId::parse("ST-EV").unwrap(),
                    material_id: MaterialId::parse("MAT-EV").unwrap(),
                    parent_id: None,
                    generation: 0,
                },
            ],
        )
        .unwrap();
        let samples = SampleRegister::new(vec![], &cultures).unwrap();
        let experiment = ExperimentRecord::new(
            ExperimentId::parse("EXP-EV").unwrap(),
            "Evidence experiment",
            ProtocolId::parse("PR-EV").unwrap(),
            1,
            100,
            None,
            vec![ExperimentalUnit::new(
                ExperimentalUnitId::parse("UNIT-EV").unwrap(),
                ObservationTarget::Culture(CultureId::parse("CUL-EV1").unwrap()),
                1,
            )],
        )
        .unwrap();
        let experiments =
            ExperimentRegister::new(vec![experiment], &protocols, &cultures, &samples).unwrap();
        let observations = ObservationRegister::new(
            vec![
                ObservationRecord::new(
                    ObservationId::parse("OBS-EV").unwrap(),
                    ObservationTarget::Culture(CultureId::parse("CUL-EV1").unwrap()),
                    ObservationKind::Morphology,
                    "Rhizomorphic",
                    110,
                    None,
                )
                .unwrap(),
                ObservationRecord::new(
                    ObservationId::parse("OBS-OTHER").unwrap(),
                    ObservationTarget::Culture(CultureId::parse("CUL-EV2").unwrap()),
                    ObservationKind::Color,
                    "White",
                    110,
                    None,
                )
                .unwrap(),
            ],
            &cultures,
            &samples,
        )
        .unwrap();
        let measurements = MeasurementRegister::new(
            vec![MeasurementRecord::new(
                MeasurementId::parse("MEA-EV").unwrap(),
                ObservationTarget::Culture(CultureId::parse("CUL-EV1").unwrap()),
                "temperature",
                24.0,
                "C",
                115,
                None,
                None,
            )
            .unwrap()],
            &cultures,
            &samples,
        )
        .unwrap();
        (experiments, observations, measurements)
    }

    #[test]
    fn experiment_evidence_links_accept_matching_observations_and_measurements() {
        let (experiments, observations, measurements) = setup();
        let links = ExperimentEvidenceLinkRegister::new(
            vec![
                ExperimentEvidenceLink::observation(
                    ExperimentId::parse("EXP-EV").unwrap(),
                    ExperimentalUnitId::parse("UNIT-EV").unwrap(),
                    ObservationId::parse("OBS-EV").unwrap(),
                ),
                ExperimentEvidenceLink::measurement(
                    ExperimentId::parse("EXP-EV").unwrap(),
                    ExperimentalUnitId::parse("UNIT-EV").unwrap(),
                    MeasurementId::parse("MEA-EV").unwrap(),
                ),
            ],
            &experiments,
            &observations,
            &measurements,
        )
        .unwrap();
        assert_eq!(links.links().len(), 2);
        assert_eq!(
            links
                .for_unit(
                    &ExperimentId::parse("EXP-EV").unwrap(),
                    &ExperimentalUnitId::parse("UNIT-EV").unwrap()
                )
                .len(),
            2
        );
    }

    #[test]
    fn experiment_evidence_links_reject_evidence_from_another_biological_target() {
        let (experiments, observations, measurements) = setup();
        let result = ExperimentEvidenceLinkRegister::new(
            vec![ExperimentEvidenceLink::observation(
                ExperimentId::parse("EXP-EV").unwrap(),
                ExperimentalUnitId::parse("UNIT-EV").unwrap(),
                ObservationId::parse("OBS-OTHER").unwrap(),
            )],
            &experiments,
            &observations,
            &measurements,
        );
        assert_eq!(result, Err(DomainError::ExperimentEvidenceTargetMismatch));
    }

    #[test]
    fn experiment_evidence_links_reject_unknown_experimental_unit() {
        let (experiments, observations, measurements) = setup();
        let result = ExperimentEvidenceLinkRegister::new(
            vec![ExperimentEvidenceLink::observation(
                ExperimentId::parse("EXP-EV").unwrap(),
                ExperimentalUnitId::parse("MISSING").unwrap(),
                ObservationId::parse("OBS-EV").unwrap(),
            )],
            &experiments,
            &observations,
            &measurements,
        );
        assert_eq!(result, Err(DomainError::ExperimentalUnitNotFound));
    }

    #[test]
    fn experiment_evidence_links_reject_duplicate_pairs() {
        let (experiments, observations, measurements) = setup();
        let link = ExperimentEvidenceLink::observation(
            ExperimentId::parse("EXP-EV").unwrap(),
            ExperimentalUnitId::parse("UNIT-EV").unwrap(),
            ObservationId::parse("OBS-EV").unwrap(),
        );
        let result = ExperimentEvidenceLinkRegister::new(
            vec![link.clone(), link],
            &experiments,
            &observations,
            &measurements,
        );
        assert_eq!(result, Err(DomainError::DuplicateExperimentEvidenceLink));
    }
    #[test]
    fn experiment_evidence_links_reject_unknown_observation() {
        let (experiments, observations, measurements) = setup();
        let result = ExperimentEvidenceLinkRegister::new(
            vec![ExperimentEvidenceLink::observation(
                ExperimentId::parse("EXP-EV").unwrap(),
                ExperimentalUnitId::parse("UNIT-EV").unwrap(),
                ObservationId::parse("MISSING").unwrap(),
            )],
            &experiments,
            &observations,
            &measurements,
        );
        assert_eq!(
            result,
            Err(DomainError::LinkedObservationNotFound(
                ObservationId::parse("MISSING").unwrap()
            ))
        );
    }

    #[test]
    fn experiment_evidence_links_reject_unknown_experiment() {
        let (experiments, observations, measurements) = setup();
        let result = ExperimentEvidenceLinkRegister::new(
            vec![ExperimentEvidenceLink::observation(
                ExperimentId::parse("MISSING").unwrap(),
                ExperimentalUnitId::parse("UNIT-EV").unwrap(),
                ObservationId::parse("OBS-EV").unwrap(),
            )],
            &experiments,
            &observations,
            &measurements,
        );
        assert_eq!(result, Err(DomainError::ExperimentNotFound));
    }

    fn execution_setup() -> (
        ProtocolExecutionRegister,
        ProtocolRegister,
        ExperimentRegister,
    ) {
        let protocol = ProtocolDefinition::new(
            ProtocolId::parse("PR-EV").unwrap(),
            1,
            "Evidence protocol",
            vec![ProtocolStep::new(1, "Observe", "Observe")],
        )
        .unwrap();
        let protocols = ProtocolRegister::new(vec![protocol]).unwrap();
        let (experiments, _, _) = setup();
        let outcomes = ProtocolExecutionRegister::new(
            vec![ProtocolStepOutcome::new(
                ProtocolStepExecutionId::parse("OUT-EV").unwrap(),
                ExperimentId::parse("EXP-EV").unwrap(),
                ExperimentalUnitId::parse("UNIT-EV").unwrap(),
                1,
                ProtocolStepStatus::Completed,
                120,
                None,
                None,
            )
            .unwrap()],
            &experiments,
            &protocols,
        )
        .unwrap();
        (outcomes, protocols, experiments)
    }

    #[test]
    fn execution_evidence_links_accept_matching_observation_and_measurement() {
        let (outcomes, _, experiments) = execution_setup();
        let (_, observations, measurements) = setup();
        let links = ExecutionEvidenceLinkRegister::new(
            vec![
                ExecutionEvidenceLink::observation(
                    ProtocolStepExecutionId::parse("OUT-EV").unwrap(),
                    ObservationId::parse("OBS-EV").unwrap(),
                ),
                ExecutionEvidenceLink::measurement(
                    ProtocolStepExecutionId::parse("OUT-EV").unwrap(),
                    MeasurementId::parse("MEA-EV").unwrap(),
                ),
            ],
            &outcomes,
            &experiments,
            &observations,
            &measurements,
        )
        .unwrap();
        assert_eq!(links.links().len(), 2);
        assert_eq!(
            links
                .for_outcome(&ProtocolStepExecutionId::parse("OUT-EV").unwrap())
                .len(),
            2
        );
    }

    #[test]
    fn execution_evidence_links_reject_evidence_for_another_biological_target() {
        let (outcomes, _, experiments) = execution_setup();
        let (_, observations, measurements) = setup();
        let result = ExecutionEvidenceLinkRegister::new(
            vec![ExecutionEvidenceLink::observation(
                ProtocolStepExecutionId::parse("OUT-EV").unwrap(),
                ObservationId::parse("OBS-OTHER").unwrap(),
            )],
            &outcomes,
            &experiments,
            &observations,
            &measurements,
        );
        assert_eq!(result, Err(DomainError::ExecutionEvidenceTargetMismatch));
    }

    #[test]
    fn execution_evidence_links_reject_unknown_outcomes() {
        let (outcomes, _, experiments) = execution_setup();
        let (_, observations, measurements) = setup();
        let result = ExecutionEvidenceLinkRegister::new(
            vec![ExecutionEvidenceLink::observation(
                ProtocolStepExecutionId::parse("MISSING").unwrap(),
                ObservationId::parse("OBS-EV").unwrap(),
            )],
            &outcomes,
            &experiments,
            &observations,
            &measurements,
        );
        assert_eq!(result, Err(DomainError::ExecutionOutcomeNotFound));
    }

    #[test]
    fn execution_evidence_links_reject_unknown_measurements() {
        let (outcomes, _, experiments) = execution_setup();
        let (_, observations, measurements) = setup();
        let missing = MeasurementId::parse("MISSING").unwrap();
        let result = ExecutionEvidenceLinkRegister::new(
            vec![ExecutionEvidenceLink::measurement(
                ProtocolStepExecutionId::parse("OUT-EV").unwrap(),
                missing.clone(),
            )],
            &outcomes,
            &experiments,
            &observations,
            &measurements,
        );
        assert_eq!(result, Err(DomainError::LinkedMeasurementNotFound(missing)));
    }

    #[test]
    fn execution_evidence_links_can_be_queried_back_from_evidence() {
        let (outcomes, _, experiments) = execution_setup();
        let (_, observations, measurements) = setup();
        let links = ExecutionEvidenceLinkRegister::new(
            vec![
                ExecutionEvidenceLink::observation(
                    ProtocolStepExecutionId::parse("OUT-EV").unwrap(),
                    ObservationId::parse("OBS-EV").unwrap(),
                ),
                ExecutionEvidenceLink::measurement(
                    ProtocolStepExecutionId::parse("OUT-EV").unwrap(),
                    MeasurementId::parse("MEA-EV").unwrap(),
                ),
            ],
            &outcomes,
            &experiments,
            &observations,
            &measurements,
        )
        .unwrap();
        assert_eq!(
            links
                .for_evidence(&ExperimentEvidence::Observation(
                    ObservationId::parse("OBS-EV").unwrap()
                ))
                .len(),
            1
        );
        assert_eq!(
            links
                .for_evidence(&ExperimentEvidence::Measurement(
                    MeasurementId::parse("MEA-EV").unwrap()
                ))
                .len(),
            1
        );
        assert!(links
            .for_evidence(&ExperimentEvidence::Observation(
                ObservationId::parse("UNKNOWN").unwrap()
            ))
            .is_empty());
    }

    #[test]
    fn execution_evidence_links_reject_duplicate_pairs() {
        let (outcomes, _, experiments) = execution_setup();
        let (_, observations, measurements) = setup();
        let link = ExecutionEvidenceLink::observation(
            ProtocolStepExecutionId::parse("OUT-EV").unwrap(),
            ObservationId::parse("OBS-EV").unwrap(),
        );
        let result = ExecutionEvidenceLinkRegister::new(
            vec![link.clone(), link],
            &outcomes,
            &experiments,
            &observations,
            &measurements,
        );
        assert_eq!(result, Err(DomainError::DuplicateExecutionEvidenceLink));
    }
}

#[cfg(test)]
mod experiment_origin_link_tests {
    use super::*;

    fn setup() -> (ExperimentRegister, EventLog, SampleRegister) {
        let catalog = BiologicalCatalog::new(
            vec![Species {
                id: SpeciesId::parse("SP-OR").unwrap(),
                scientific_name: "Pleurotus ostreatus".into(),
            }],
            vec![Strain {
                id: StrainId::parse("ST-OR").unwrap(),
                species_id: SpeciesId::parse("SP-OR").unwrap(),
                designation: "PO-OR".into(),
            }],
        )
        .unwrap();
        let cultures = CultureRegister::new(
            catalog,
            vec![Material {
                id: MaterialId::parse("MAT-OR").unwrap(),
                name: "Agar".into(),
                category: MaterialCategory::CultureMedium,
            }],
            vec![
                CultureRecord {
                    id: CultureId::parse("CUL-OR1").unwrap(),
                    strain_id: StrainId::parse("ST-OR").unwrap(),
                    material_id: MaterialId::parse("MAT-OR").unwrap(),
                    parent_id: None,
                    generation: 0,
                },
                CultureRecord {
                    id: CultureId::parse("CUL-OR2").unwrap(),
                    strain_id: StrainId::parse("ST-OR").unwrap(),
                    material_id: MaterialId::parse("MAT-OR").unwrap(),
                    parent_id: None,
                    generation: 0,
                },
            ],
        )
        .unwrap();
        let samples = SampleRegister::new(
            vec![SampleRecord::new(
                SampleId::parse("S-OR").unwrap(),
                CultureId::parse("CUL-OR1").unwrap(),
                None,
                100,
            )],
            &cultures,
        )
        .unwrap();
        let events = EventLog::new(
            vec![
                CultureEvent::new(
                    EventId::parse("E-OR1").unwrap(),
                    CultureId::parse("CUL-OR1").unwrap(),
                    CultureEventKind::SampleCollected,
                    100,
                    None,
                )
                .unwrap(),
                CultureEvent::new(
                    EventId::parse("E-OR2").unwrap(),
                    CultureId::parse("CUL-OR2").unwrap(),
                    CultureEventKind::Created,
                    100,
                    None,
                )
                .unwrap(),
            ],
            &cultures,
        )
        .unwrap();
        let protocols = ProtocolRegister::new(vec![ProtocolDefinition::new(
            ProtocolId::parse("PR-OR").unwrap(),
            1,
            "Origin protocol",
            vec![ProtocolStep::new(1, "Inspect", "Inspect")],
        )
        .unwrap()])
        .unwrap();
        let experiment = ExperimentRecord::new(
            ExperimentId::parse("EXP-OR").unwrap(),
            "Origin experiment",
            ProtocolId::parse("PR-OR").unwrap(),
            1,
            100,
            None,
            vec![
                ExperimentalUnit::new(
                    ExperimentalUnitId::parse("U-OR-C").unwrap(),
                    ObservationTarget::Culture(CultureId::parse("CUL-OR1").unwrap()),
                    1,
                ),
                ExperimentalUnit::new(
                    ExperimentalUnitId::parse("U-OR-S").unwrap(),
                    ObservationTarget::Sample(SampleId::parse("S-OR").unwrap()),
                    1,
                ),
            ],
        )
        .unwrap();
        let experiments =
            ExperimentRegister::new(vec![experiment], &protocols, &cultures, &samples).unwrap();
        (experiments, events, samples)
    }

    #[test]
    fn experiment_origin_links_accept_matching_culture_and_sample_targets() {
        let (experiments, events, samples) = setup();
        let links = ExperimentOriginLinkRegister::new(
            vec![
                ExperimentOriginLink::new(
                    ExperimentId::parse("EXP-OR").unwrap(),
                    ExperimentalUnitId::parse("U-OR-C").unwrap(),
                    EventId::parse("E-OR1").unwrap(),
                ),
                ExperimentOriginLink::new(
                    ExperimentId::parse("EXP-OR").unwrap(),
                    ExperimentalUnitId::parse("U-OR-S").unwrap(),
                    EventId::parse("E-OR1").unwrap(),
                ),
            ],
            &experiments,
            &events,
            &samples,
        )
        .unwrap();
        assert_eq!(links.links().len(), 2);
        assert_eq!(links.for_event(&EventId::parse("E-OR1").unwrap()).len(), 2);
    }

    #[test]
    fn experiment_origin_links_reject_event_from_another_culture() {
        let (experiments, events, samples) = setup();
        let result = ExperimentOriginLinkRegister::new(
            vec![ExperimentOriginLink::new(
                ExperimentId::parse("EXP-OR").unwrap(),
                ExperimentalUnitId::parse("U-OR-C").unwrap(),
                EventId::parse("E-OR2").unwrap(),
            )],
            &experiments,
            &events,
            &samples,
        );
        assert_eq!(result, Err(DomainError::ExperimentOriginTargetMismatch));
    }

    #[test]
    fn experiment_origin_links_reject_unknown_event() {
        let (experiments, events, samples) = setup();
        let result = ExperimentOriginLinkRegister::new(
            vec![ExperimentOriginLink::new(
                ExperimentId::parse("EXP-OR").unwrap(),
                ExperimentalUnitId::parse("U-OR-C").unwrap(),
                EventId::parse("MISSING").unwrap(),
            )],
            &experiments,
            &events,
            &samples,
        );
        assert_eq!(
            result,
            Err(DomainError::LinkedEventNotFound(
                EventId::parse("MISSING").unwrap()
            ))
        );
    }

    #[test]
    fn experiment_origin_links_reject_unknown_experiment_or_unit() {
        let (experiments, events, samples) = setup();
        let missing_experiment = ExperimentOriginLinkRegister::new(
            vec![ExperimentOriginLink::new(
                ExperimentId::parse("MISSING").unwrap(),
                ExperimentalUnitId::parse("U-OR-C").unwrap(),
                EventId::parse("E-OR1").unwrap(),
            )],
            &experiments,
            &events,
            &samples,
        );
        assert_eq!(missing_experiment, Err(DomainError::ExperimentNotFound));
        let missing_unit = ExperimentOriginLinkRegister::new(
            vec![ExperimentOriginLink::new(
                ExperimentId::parse("EXP-OR").unwrap(),
                ExperimentalUnitId::parse("MISSING").unwrap(),
                EventId::parse("E-OR1").unwrap(),
            )],
            &experiments,
            &events,
            &samples,
        );
        assert_eq!(missing_unit, Err(DomainError::ExperimentalUnitNotFound));
    }

    #[test]
    fn experiment_origin_links_reject_duplicate_pairs() {
        let (experiments, events, samples) = setup();
        let link = ExperimentOriginLink::new(
            ExperimentId::parse("EXP-OR").unwrap(),
            ExperimentalUnitId::parse("U-OR-C").unwrap(),
            EventId::parse("E-OR1").unwrap(),
        );
        let result = ExperimentOriginLinkRegister::new(
            vec![link.clone(), link],
            &experiments,
            &events,
            &samples,
        );
        assert_eq!(result, Err(DomainError::DuplicateExperimentOriginLink));
    }
}

#[cfg(test)]
mod material_lot_tests {
    use super::*;

    fn setup() -> CultureRegister {
        let catalog = BiologicalCatalog::new(
            vec![Species {
                id: SpeciesId::parse("SP-LOT").unwrap(),
                scientific_name: "Pleurotus ostreatus".into(),
            }],
            vec![Strain {
                id: StrainId::parse("ST-LOT").unwrap(),
                species_id: SpeciesId::parse("SP-LOT").unwrap(),
                designation: "PO-LOT".into(),
            }],
        )
        .unwrap();
        CultureRegister::new(
            catalog,
            vec![
                Material {
                    id: MaterialId::parse("MAT-LOT-A").unwrap(),
                    name: "Agar medium".into(),
                    category: MaterialCategory::CultureMedium,
                },
                Material {
                    id: MaterialId::parse("MAT-LOT-B").unwrap(),
                    name: "Grain substrate".into(),
                    category: MaterialCategory::Substrate,
                },
            ],
            vec![
                CultureRecord {
                    id: CultureId::parse("CUL-LOT-A").unwrap(),
                    strain_id: StrainId::parse("ST-LOT").unwrap(),
                    material_id: MaterialId::parse("MAT-LOT-A").unwrap(),
                    parent_id: None,
                    generation: 0,
                },
                CultureRecord {
                    id: CultureId::parse("CUL-LOT-B").unwrap(),
                    strain_id: StrainId::parse("ST-LOT").unwrap(),
                    material_id: MaterialId::parse("MAT-LOT-B").unwrap(),
                    parent_id: None,
                    generation: 0,
                },
            ],
        )
        .unwrap()
    }

    fn lot(
        id: &str,
        material: &str,
        code: &str,
        received: i64,
        expiry: Option<i64>,
        quantity: f64,
        unit: &str,
    ) -> MaterialLot {
        MaterialLot::new(
            MaterialLotId::parse(id).unwrap(),
            MaterialId::parse(material).unwrap(),
            code,
            received,
            expiry,
            quantity,
            unit,
        )
        .unwrap()
    }

    #[test]
    fn material_lots_preserve_supplier_batch_and_inventory_metadata() {
        let cultures = setup();
        let lots = MaterialLotRegister::new(
            vec![lot(
                "LOT-1",
                "MAT-LOT-A",
                "SUP-2026-001",
                100,
                Some(500),
                2.5,
                "kg",
            )],
            &cultures,
        )
        .unwrap();
        let found = lots.lot(&MaterialLotId::parse("LOT-1").unwrap()).unwrap();
        assert_eq!(found.lot_code(), "SUP-2026-001");
        assert_eq!(found.quantity(), 2.5);
        assert_eq!(found.unit_code(), "kg");
        assert_eq!(found.expires_at(), Some(500));
    }

    #[test]
    fn material_lots_reject_nonpositive_or_nonfinite_quantities() {
        assert_eq!(
            MaterialLot::new(
                MaterialLotId::parse("L").unwrap(),
                MaterialId::parse("M").unwrap(),
                "B",
                1,
                None,
                0.0,
                "kg"
            ),
            Err(DomainError::InvalidMaterialLotQuantity)
        );
        assert_eq!(
            MaterialLot::new(
                MaterialLotId::parse("L").unwrap(),
                MaterialId::parse("M").unwrap(),
                "B",
                1,
                None,
                f64::INFINITY,
                "kg"
            ),
            Err(DomainError::InvalidMaterialLotQuantity)
        );
    }

    #[test]
    fn material_lots_reject_blank_lot_codes_and_units() {
        assert_eq!(
            MaterialLot::new(
                MaterialLotId::parse("L").unwrap(),
                MaterialId::parse("M").unwrap(),
                "  ",
                1,
                None,
                1.0,
                "kg"
            ),
            Err(DomainError::InvalidMaterialLotCode)
        );
        assert_eq!(
            MaterialLot::new(
                MaterialLotId::parse("L").unwrap(),
                MaterialId::parse("M").unwrap(),
                "B",
                1,
                None,
                1.0,
                " "
            ),
            Err(DomainError::InvalidMaterialLotUnit)
        );
    }

    #[test]
    fn material_lots_reject_expiry_before_receipt() {
        assert_eq!(
            MaterialLot::new(
                MaterialLotId::parse("L").unwrap(),
                MaterialId::parse("M").unwrap(),
                "B",
                10,
                Some(9),
                1.0,
                "kg"
            ),
            Err(DomainError::MaterialLotExpiryBeforeReceipt)
        );
    }

    #[test]
    fn material_lot_register_rejects_unknown_material_and_duplicate_ids() {
        let cultures = setup();
        let unknown = MaterialLotRegister::new(
            vec![lot("LOT-1", "MISSING", "B", 1, None, 1.0, "kg")],
            &cultures,
        );
        assert_eq!(unknown, Err(DomainError::MaterialNotFound));
        let duplicate = MaterialLotRegister::new(
            vec![
                lot("LOT-1", "MAT-LOT-A", "A", 1, None, 1.0, "kg"),
                lot("LOT-1", "MAT-LOT-A", "B", 1, None, 1.0, "kg"),
            ],
            &cultures,
        );
        assert_eq!(duplicate, Err(DomainError::DuplicateMaterialLotId));
    }

    #[test]
    fn culture_material_lot_links_require_the_same_material_definition() {
        let cultures = setup();
        let lots = MaterialLotRegister::new(
            vec![lot("LOT-A", "MAT-LOT-A", "A", 1, None, 1.0, "kg")],
            &cultures,
        )
        .unwrap();
        let result = CultureMaterialLotLinkRegister::new(
            vec![CultureMaterialLotLink::new(
                CultureId::parse("CUL-LOT-B").unwrap(),
                MaterialLotId::parse("LOT-A").unwrap(),
            )],
            &cultures,
            &lots,
        );
        assert_eq!(result, Err(DomainError::CultureMaterialLotMismatch));
    }

    #[test]
    fn culture_material_lot_links_reject_missing_references_and_duplicates() {
        let cultures = setup();
        let lots = MaterialLotRegister::new(
            vec![lot("LOT-A", "MAT-LOT-A", "A", 1, None, 1.0, "kg")],
            &cultures,
        )
        .unwrap();
        let missing = CultureMaterialLotLinkRegister::new(
            vec![CultureMaterialLotLink::new(
                CultureId::parse("MISSING").unwrap(),
                MaterialLotId::parse("LOT-A").unwrap(),
            )],
            &cultures,
            &lots,
        );
        assert_eq!(missing, Err(DomainError::CultureNotFound));
        let link = CultureMaterialLotLink::new(
            CultureId::parse("CUL-LOT-A").unwrap(),
            MaterialLotId::parse("LOT-A").unwrap(),
        );
        let duplicate =
            CultureMaterialLotLinkRegister::new(vec![link.clone(), link], &cultures, &lots);
        assert_eq!(duplicate, Err(DomainError::DuplicateCultureMaterialLotLink));
    }
}

#[cfg(test)]
mod stock_movement_tests {
    use super::*;

    fn setup() -> (MaterialLotRegister, CultureRegister) {
        let catalog = BiologicalCatalog::new(
            vec![Species {
                id: SpeciesId::parse("SP-STK").unwrap(),
                scientific_name: "Pleurotus ostreatus".into(),
            }],
            vec![Strain {
                id: StrainId::parse("ST-STK").unwrap(),
                species_id: SpeciesId::parse("SP-STK").unwrap(),
                designation: "PO-STK".into(),
            }],
        )
        .unwrap();
        let cultures = CultureRegister::new(
            catalog,
            vec![Material {
                id: MaterialId::parse("MAT-STK").unwrap(),
                name: "Agar".into(),
                category: MaterialCategory::CultureMedium,
            }],
            vec![CultureRecord {
                id: CultureId::parse("CUL-STK").unwrap(),
                strain_id: StrainId::parse("ST-STK").unwrap(),
                material_id: MaterialId::parse("MAT-STK").unwrap(),
                parent_id: None,
                generation: 0,
            }],
        )
        .unwrap();
        let lots = MaterialLotRegister::new(
            vec![MaterialLot::new(
                MaterialLotId::parse("LOT-STK").unwrap(),
                MaterialId::parse("MAT-STK").unwrap(),
                "SUP-1",
                100,
                None,
                10.0,
                "kg",
            )
            .unwrap()],
            &cultures,
        )
        .unwrap();
        (lots, cultures)
    }

    fn movement(id: &str, kind: StockMovementKind, delta: f64, at: i64) -> StockMovement {
        StockMovement::new(
            StockMovementId::parse(id).unwrap(),
            MaterialLotId::parse("LOT-STK").unwrap(),
            kind,
            delta,
            at,
            if kind == StockMovementKind::Adjustment {
                Some("Inventory count correction".to_owned())
            } else {
                None
            },
        )
        .unwrap()
    }

    #[test]
    fn stock_ledger_derives_balance_from_receipt_and_movements() {
        let (lots, _) = setup();
        let ledger = StockLedger::new(
            vec![
                movement("M1", StockMovementKind::Consumed, -2.0, 110),
                movement("M2", StockMovementKind::Lost, -1.0, 120),
                movement("M3", StockMovementKind::Adjustment, 0.5, 130),
            ],
            &lots,
        )
        .unwrap();
        let balance = ledger
            .balance(&MaterialLotId::parse("LOT-STK").unwrap(), &lots)
            .unwrap();
        assert!((balance - 7.5).abs() < f64::EPSILON);
    }

    #[test]
    fn stock_ledger_sorts_movements_chronologically_before_validating_balance() {
        let (lots, _) = setup();
        let ledger = StockLedger::new(
            vec![
                movement("LATE", StockMovementKind::Consumed, -3.0, 120),
                movement("EARLY", StockMovementKind::Consumed, -2.0, 110),
            ],
            &lots,
        )
        .unwrap();
        assert_eq!(
            ledger
                .movements_for_lot(&MaterialLotId::parse("LOT-STK").unwrap())
                .iter()
                .map(|m| m.id().as_str())
                .collect::<Vec<_>>(),
            vec!["EARLY", "LATE"]
        );
    }

    #[test]
    fn stock_ledger_rejects_negative_balance_at_any_point_in_time() {
        let (lots, _) = setup();
        let result = StockLedger::new(
            vec![movement("M1", StockMovementKind::Consumed, -11.0, 110)],
            &lots,
        );
        assert_eq!(result, Err(DomainError::StockBalanceWouldBecomeNegative));
    }

    #[test]
    fn stock_ledger_rejects_movement_before_lot_receipt() {
        let (lots, _) = setup();
        let result = StockLedger::new(
            vec![movement("M1", StockMovementKind::Consumed, -1.0, 99)],
            &lots,
        );
        assert_eq!(result, Err(DomainError::StockMovementBeforeReceipt));
    }

    #[test]
    fn stock_movement_validates_sign_reason_and_finite_delta() {
        let lot = MaterialLotId::parse("LOT-STK").unwrap();
        assert_eq!(
            StockMovement::new(
                StockMovementId::parse("A").unwrap(),
                lot.clone(),
                StockMovementKind::Consumed,
                1.0,
                110,
                None
            ),
            Err(DomainError::InvalidStockMovementDelta)
        );
        assert_eq!(
            StockMovement::new(
                StockMovementId::parse("B").unwrap(),
                lot.clone(),
                StockMovementKind::Adjustment,
                0.0,
                110,
                Some("correction".into())
            ),
            Err(DomainError::InvalidStockMovementDelta)
        );
        assert_eq!(
            StockMovement::new(
                StockMovementId::parse("C").unwrap(),
                lot.clone(),
                StockMovementKind::Adjustment,
                f64::NAN,
                110,
                Some("correction".into())
            ),
            Err(DomainError::InvalidStockMovementDelta)
        );
        assert_eq!(
            StockMovement::new(
                StockMovementId::parse("D").unwrap(),
                lot,
                StockMovementKind::Adjustment,
                1.0,
                110,
                Some(" ".into())
            ),
            Err(DomainError::InvalidStockMovementReason)
        );
    }

    #[test]
    fn stock_ledger_rejects_unknown_lots_and_duplicate_movement_ids() {
        let (lots, _) = setup();
        let missing = StockLedger::new(
            vec![StockMovement::new(
                StockMovementId::parse("M").unwrap(),
                MaterialLotId::parse("MISSING").unwrap(),
                StockMovementKind::Consumed,
                -1.0,
                110,
                None,
            )
            .unwrap()],
            &lots,
        );
        assert_eq!(
            missing,
            Err(DomainError::LinkedMaterialLotNotFound(
                MaterialLotId::parse("MISSING").unwrap()
            ))
        );
        let duplicate = StockLedger::new(
            vec![
                movement("DUP", StockMovementKind::Consumed, -1.0, 110),
                movement("DUP", StockMovementKind::Lost, -1.0, 120),
            ],
            &lots,
        );
        assert_eq!(duplicate, Err(DomainError::DuplicateStockMovementId));
    }

    #[test]
    fn stock_ledger_returns_lot_movements_in_stable_time_order() {
        let (lots, _) = setup();
        let ledger = StockLedger::new(
            vec![
                movement("A", StockMovementKind::Consumed, -1.0, 110),
                movement("B", StockMovementKind::Lost, -1.0, 110),
            ],
            &lots,
        )
        .unwrap();
        assert_eq!(
            ledger
                .movements_for_lot(&MaterialLotId::parse("LOT-STK").unwrap())
                .iter()
                .map(|m| m.id().as_str())
                .collect::<Vec<_>>(),
            vec!["A", "B"]
        );
    }
}

#[cfg(test)]
mod stock_reservation_tests {
    use super::*;

    fn setup() -> (MaterialLotRegister, CultureRegister, StockLedger) {
        let catalog = BiologicalCatalog::new(
            vec![Species {
                id: SpeciesId::parse("SP-RES").unwrap(),
                scientific_name: "Pleurotus ostreatus".into(),
            }],
            vec![Strain {
                id: StrainId::parse("ST-RES").unwrap(),
                species_id: SpeciesId::parse("SP-RES").unwrap(),
                designation: "PO-RES".into(),
            }],
        )
        .unwrap();
        let cultures = CultureRegister::new(
            catalog,
            vec![Material {
                id: MaterialId::parse("MAT-RES").unwrap(),
                name: "Grain".into(),
                category: MaterialCategory::Spawn,
            }],
            vec![CultureRecord {
                id: CultureId::parse("CUL-RES").unwrap(),
                strain_id: StrainId::parse("ST-RES").unwrap(),
                material_id: MaterialId::parse("MAT-RES").unwrap(),
                parent_id: None,
                generation: 0,
            }],
        )
        .unwrap();
        let lots = MaterialLotRegister::new(
            vec![
                MaterialLot::new(
                    MaterialLotId::parse("LOT-RES").unwrap(),
                    MaterialId::parse("MAT-RES").unwrap(),
                    "SUP-RES",
                    100,
                    None,
                    10.0,
                    "kg",
                )
                .unwrap(),
                MaterialLot::new(
                    MaterialLotId::parse("LOT-RES-2").unwrap(),
                    MaterialId::parse("MAT-RES").unwrap(),
                    "SUP-RES-2",
                    100,
                    None,
                    5.0,
                    "kg",
                )
                .unwrap(),
            ],
            &cultures,
        )
        .unwrap();
        let stock = StockLedger::new(
            vec![StockMovement::new(
                StockMovementId::parse("OUT-RES").unwrap(),
                MaterialLotId::parse("LOT-RES").unwrap(),
                StockMovementKind::Consumed,
                -2.0,
                150,
                None,
            )
            .unwrap()],
            &lots,
        )
        .unwrap();
        (lots, cultures, stock)
    }

    fn reservation_event(
        id: &str,
        reservation: &str,
        kind: StockReservationEventKind,
        qty: f64,
        at: i64,
    ) -> StockReservationEvent {
        StockReservationEvent::new(
            StockReservationEventId::parse(id).unwrap(),
            StockReservationId::parse(reservation).unwrap(),
            MaterialLotId::parse("LOT-RES").unwrap(),
            kind,
            qty,
            at,
        )
        .unwrap()
    }

    #[test]
    fn reservations_reduce_available_stock_without_changing_on_hand_balance() {
        let (lots, _, stock) = setup();
        let register = StockReservationRegister::new(
            vec![reservation_event(
                "EV1",
                "RES1",
                StockReservationEventKind::Reserved,
                3.0,
                120,
            )],
            &lots,
            &stock,
        )
        .unwrap();
        let lot = MaterialLotId::parse("LOT-RES").unwrap();
        assert!((register.reserved_quantity(&lot) - 3.0).abs() < f64::EPSILON);
        assert!(
            (register.available_quantity(&lot, &lots, &stock).unwrap() - 5.0).abs() < f64::EPSILON
        );
        assert!((stock.balance(&lot, &lots).unwrap() - 8.0).abs() < f64::EPSILON);
    }

    #[test]
    fn reservations_can_be_released_and_then_reserved_again() {
        let (lots, _, stock) = setup();
        let register = StockReservationRegister::new(
            vec![
                reservation_event("EV1", "RES1", StockReservationEventKind::Reserved, 3.0, 110),
                reservation_event("EV2", "RES1", StockReservationEventKind::Released, 0.0, 130),
                reservation_event("EV3", "RES2", StockReservationEventKind::Reserved, 4.0, 140),
            ],
            &lots,
            &stock,
        )
        .unwrap();
        assert!(
            (register.reserved_quantity(&MaterialLotId::parse("LOT-RES").unwrap()) - 4.0).abs()
                < f64::EPSILON
        );
    }

    #[test]
    fn reservation_rejects_overbooking_at_the_event_timestamp() {
        let (lots, _, stock) = setup();
        let result = StockReservationRegister::new(
            vec![reservation_event(
                "EV1",
                "RES1",
                StockReservationEventKind::Reserved,
                11.0,
                120,
            )],
            &lots,
            &stock,
        );
        assert_eq!(result, Err(DomainError::StockReservationExceedsAvailable));
    }

    #[test]
    fn reservation_rejects_release_without_active_reservation() {
        let (lots, _, stock) = setup();
        let result = StockReservationRegister::new(
            vec![reservation_event(
                "EV1",
                "RES1",
                StockReservationEventKind::Released,
                0.0,
                120,
            )],
            &lots,
            &stock,
        );
        assert_eq!(result, Err(DomainError::StockReservationNotActive));
    }

    #[test]
    fn reservation_rejects_duplicate_events_and_invalid_quantities() {
        let (lots, _, stock) = setup();
        let duplicate = StockReservationRegister::new(
            vec![
                reservation_event("EV1", "RES1", StockReservationEventKind::Reserved, 1.0, 110),
                reservation_event("EV1", "RES2", StockReservationEventKind::Reserved, 1.0, 120),
            ],
            &lots,
            &stock,
        );
        assert_eq!(
            duplicate,
            Err(DomainError::DuplicateStockReservationEventId)
        );
        assert_eq!(
            StockReservationEvent::new(
                StockReservationEventId::parse("BAD").unwrap(),
                StockReservationId::parse("R").unwrap(),
                MaterialLotId::parse("LOT-RES").unwrap(),
                StockReservationEventKind::Reserved,
                0.0,
                110
            ),
            Err(DomainError::InvalidStockReservationQuantity)
        );
    }

    #[test]
    fn later_consumption_cannot_spend_stock_already_reserved() {
        let (lots, _, stock) = setup();
        let result = StockReservationRegister::new(
            vec![reservation_event(
                "EV1",
                "RES1",
                StockReservationEventKind::Reserved,
                9.0,
                120,
            )],
            &lots,
            &stock,
        );
        assert_eq!(result, Err(DomainError::StockReservationExceedsAvailable));
    }

    #[test]
    fn reservation_accepts_finite_fractional_quantities() {
        let (lots, _, stock) = setup();
        let register = StockReservationRegister::new(
            vec![reservation_event(
                "EV1",
                "RES1",
                StockReservationEventKind::Reserved,
                0.125,
                120,
            )],
            &lots,
            &stock,
        )
        .unwrap();
        assert!(
            (register.reserved_quantity(&MaterialLotId::parse("LOT-RES").unwrap()) - 0.125).abs()
                < f64::EPSILON
        );
    }

    #[test]
    fn reservation_rejects_unknown_lots_and_release_on_wrong_lot() {
        let (lots, _, stock) = setup();
        let unknown = StockReservationEvent::new(
            StockReservationEventId::parse("UNK").unwrap(),
            StockReservationId::parse("R").unwrap(),
            MaterialLotId::parse("MISSING").unwrap(),
            StockReservationEventKind::Reserved,
            1.0,
            110,
        )
        .unwrap();
        assert_eq!(
            StockReservationRegister::new(vec![unknown], &lots, &stock),
            Err(DomainError::LinkedMaterialLotNotFound(
                MaterialLotId::parse("MISSING").unwrap()
            ))
        );
        let wrong_lot = StockReservationEvent::new(
            StockReservationEventId::parse("WRONG").unwrap(),
            StockReservationId::parse("R").unwrap(),
            MaterialLotId::parse("LOT-RES-2").unwrap(),
            StockReservationEventKind::Released,
            0.0,
            120,
        )
        .unwrap();
        let result = StockReservationRegister::new(
            vec![
                reservation_event("EV1", "R", StockReservationEventKind::Reserved, 1.0, 110),
                wrong_lot,
            ],
            &lots,
            &stock,
        );
        assert_eq!(result, Err(DomainError::StockReservationLotMismatch));
    }
}

#[cfg(test)]
mod stock_allocation_tests {
    use super::*;

    fn setup() -> (
        MaterialLotRegister,
        CultureRegister,
        StockLedger,
        StockReservationRegister,
    ) {
        let catalog = BiologicalCatalog::new(
            vec![Species {
                id: SpeciesId::parse("SP-ALLOC").unwrap(),
                scientific_name: "Pleurotus ostreatus".into(),
            }],
            vec![Strain {
                id: StrainId::parse("ST-ALLOC").unwrap(),
                species_id: SpeciesId::parse("SP-ALLOC").unwrap(),
                designation: "PO-ALLOC".into(),
            }],
        )
        .unwrap();
        let cultures = CultureRegister::new(
            catalog,
            vec![Material {
                id: MaterialId::parse("MAT-ALLOC").unwrap(),
                name: "Grain".into(),
                category: MaterialCategory::Spawn,
            }],
            vec![CultureRecord {
                id: CultureId::parse("CUL-ALLOC").unwrap(),
                strain_id: StrainId::parse("ST-ALLOC").unwrap(),
                material_id: MaterialId::parse("MAT-ALLOC").unwrap(),
                parent_id: None,
                generation: 0,
            }],
        )
        .unwrap();
        let lots = MaterialLotRegister::new(
            vec![MaterialLot::new(
                MaterialLotId::parse("LOT-ALLOC").unwrap(),
                MaterialId::parse("MAT-ALLOC").unwrap(),
                "SUP-ALLOC",
                100,
                None,
                10.0,
                "kg",
            )
            .unwrap()],
            &cultures,
        )
        .unwrap();
        let stock = StockLedger::new(vec![], &lots).unwrap();
        let reservations = StockReservationRegister::new(
            vec![StockReservationEvent::new(
                StockReservationEventId::parse("RE-ALLOC").unwrap(),
                StockReservationId::parse("RES-ALLOC").unwrap(),
                MaterialLotId::parse("LOT-ALLOC").unwrap(),
                StockReservationEventKind::Reserved,
                6.0,
                110,
            )
            .unwrap()],
            &lots,
            &stock,
        )
        .unwrap();
        (lots, cultures, stock, reservations)
    }

    fn allocation_event(
        event_id: &str,
        allocation_id: &str,
        operation_id: &str,
        kind: StockAllocationEventKind,
        quantity: f64,
        at: i64,
    ) -> StockAllocationEvent {
        StockAllocationEvent::new(
            StockAllocationEventId::parse(event_id).unwrap(),
            StockAllocationId::parse(allocation_id).unwrap(),
            StockReservationId::parse("RES-ALLOC").unwrap(),
            ProductionOperationId::parse(operation_id).unwrap(),
            kind,
            quantity,
            at,
        )
        .unwrap()
    }

    #[test]
    fn allocation_assigns_reserved_quantity_to_a_production_operation() {
        let (_, _, _, reservations) = setup();
        let register = StockAllocationRegister::new(
            vec![allocation_event(
                "AE1",
                "AL1",
                "OP-MIX-01",
                StockAllocationEventKind::Allocated,
                4.0,
                120,
            )],
            &reservations,
        )
        .unwrap();
        let operation = ProductionOperationId::parse("OP-MIX-01").unwrap();
        assert!((register.allocated_quantity(&operation) - 4.0).abs() < f64::EPSILON);
        assert_eq!(register.allocations_for_operation(&operation).len(), 1);
    }

    #[test]
    fn allocations_cannot_exceed_their_parent_reservation() {
        let (_, _, _, reservations) = setup();
        let result = StockAllocationRegister::new(
            vec![
                allocation_event(
                    "AE1",
                    "AL1",
                    "OP-1",
                    StockAllocationEventKind::Allocated,
                    4.0,
                    120,
                ),
                allocation_event(
                    "AE2",
                    "AL2",
                    "OP-2",
                    StockAllocationEventKind::Allocated,
                    3.0,
                    121,
                ),
            ],
            &reservations,
        );
        assert_eq!(result, Err(DomainError::StockAllocationExceedsReservation));
    }

    #[test]
    fn allocation_can_be_released_without_consuming_or_releasing_reservation() {
        let (_, _, _, reservations) = setup();
        let register = StockAllocationRegister::new(
            vec![
                allocation_event(
                    "AE1",
                    "AL1",
                    "OP-1",
                    StockAllocationEventKind::Allocated,
                    4.0,
                    120,
                ),
                allocation_event(
                    "AE2",
                    "AL1",
                    "OP-1",
                    StockAllocationEventKind::Released,
                    0.0,
                    130,
                ),
            ],
            &reservations,
        )
        .unwrap();
        assert!(
            (register.allocated_quantity(&ProductionOperationId::parse("OP-1").unwrap())).abs()
                < f64::EPSILON
        );
        assert!(
            (reservations.reserved_quantity(&MaterialLotId::parse("LOT-ALLOC").unwrap()) - 6.0)
                .abs()
                < f64::EPSILON
        );
    }

    #[test]
    fn allocation_requires_an_active_reservation() {
        let (_, _, _, reservations) = setup();
        let result = StockAllocationRegister::new(
            vec![allocation_event(
                "AE1",
                "AL1",
                "OP-1",
                StockAllocationEventKind::Allocated,
                1.0,
                100,
            )],
            &reservations,
        );
        assert_eq!(
            result,
            Err(DomainError::StockAllocationReservationNotActive)
        );
    }

    #[test]
    fn allocation_release_must_match_original_production_operation() {
        let (_, _, _, reservations) = setup();
        let result = StockAllocationRegister::new(
            vec![
                allocation_event(
                    "AE1",
                    "AL1",
                    "OP-1",
                    StockAllocationEventKind::Allocated,
                    2.0,
                    120,
                ),
                StockAllocationEvent::new(
                    StockAllocationEventId::parse("AE2").unwrap(),
                    StockAllocationId::parse("AL1").unwrap(),
                    StockReservationId::parse("RES-ALLOC").unwrap(),
                    ProductionOperationId::parse("OP-2").unwrap(),
                    StockAllocationEventKind::Released,
                    0.0,
                    130,
                )
                .unwrap(),
            ],
            &reservations,
        );
        assert_eq!(result, Err(DomainError::StockAllocationOperationMismatch));
    }

    #[test]
    fn allocation_rejects_duplicate_events_and_invalid_quantities() {
        let (_, _, _, reservations) = setup();
        let duplicate = StockAllocationRegister::new(
            vec![
                allocation_event(
                    "AE1",
                    "AL1",
                    "OP-1",
                    StockAllocationEventKind::Allocated,
                    1.0,
                    120,
                ),
                allocation_event(
                    "AE1",
                    "AL2",
                    "OP-2",
                    StockAllocationEventKind::Allocated,
                    1.0,
                    121,
                ),
            ],
            &reservations,
        );
        assert_eq!(duplicate, Err(DomainError::DuplicateStockAllocationEventId));
        assert_eq!(
            StockAllocationEvent::new(
                StockAllocationEventId::parse("BAD").unwrap(),
                StockAllocationId::parse("AL").unwrap(),
                StockReservationId::parse("RES").unwrap(),
                ProductionOperationId::parse("OP").unwrap(),
                StockAllocationEventKind::Allocated,
                0.0,
                120
            ),
            Err(DomainError::InvalidStockAllocationQuantity)
        );
    }

    #[test]
    fn reservation_cannot_be_released_while_its_allocation_remains_active() {
        let (lots, _, stock, _) = setup();
        let reservations = StockReservationRegister::new(
            vec![
                StockReservationEvent::new(
                    StockReservationEventId::parse("RE1").unwrap(),
                    StockReservationId::parse("RES-ALLOC").unwrap(),
                    MaterialLotId::parse("LOT-ALLOC").unwrap(),
                    StockReservationEventKind::Reserved,
                    6.0,
                    110,
                )
                .unwrap(),
                StockReservationEvent::new(
                    StockReservationEventId::parse("RE2").unwrap(),
                    StockReservationId::parse("RES-ALLOC").unwrap(),
                    MaterialLotId::parse("LOT-ALLOC").unwrap(),
                    StockReservationEventKind::Released,
                    0.0,
                    140,
                )
                .unwrap(),
            ],
            &lots,
            &stock,
        )
        .unwrap();
        let result = StockAllocationRegister::new(
            vec![allocation_event(
                "AE1",
                "AL1",
                "OP-1",
                StockAllocationEventKind::Allocated,
                2.0,
                120,
            )],
            &reservations,
        );
        assert_eq!(
            result,
            Err(DomainError::StockAllocationReservationNotActive)
        );
    }
}/// Compatibility façade preserving the legacy core error surface.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Lineage {
    inner: cultureops_mycology::Lineage,
}

impl Lineage {
    pub fn cultures(&self) -> &[Culture] {
        self.inner.cultures()
    }

    pub fn ancestors_of(&self, id: &CultureId) -> Result<Vec<CultureId>, DomainError> {
        self.inner.ancestors_of(id).map_err(map_lineage_error)
    }

    pub fn descendants_of(&self, id: &CultureId) -> Result<Vec<CultureId>, DomainError> {
        self.inner.descendants_of(id).map_err(map_lineage_error)
    }
}

fn map_lineage_error(error: cultureops_mycology::MycologyLineageError) -> DomainError {
    match error {
        cultureops_mycology::MycologyLineageError::DuplicateCultureId => {
            DomainError::DuplicateCultureId
        }
        cultureops_mycology::MycologyLineageError::MissingParent { child, parent } => {
            DomainError::MissingParent { child, parent }
        }
        cultureops_mycology::MycologyLineageError::SelfParent => DomainError::SelfParent,
        cultureops_mycology::MycologyLineageError::Cycle => DomainError::LineageCycle,
        cultureops_mycology::MycologyLineageError::CultureNotFound => DomainError::CultureNotFound,
    }
}

impl<const N: usize> TryFrom<[Culture; N]> for Lineage {
    type Error = DomainError;

    fn try_from(cultures: [Culture; N]) -> Result<Self, Self::Error> {
        cultureops_mycology::Lineage::try_from(cultures)
            .map(|inner| Self { inner })
            .map_err(map_lineage_error)
    }
}

impl TryFrom<Vec<Culture>> for Lineage {
    type Error = DomainError;

    fn try_from(cultures: Vec<Culture>) -> Result<Self, Self::Error> {
        cultureops_mycology::Lineage::try_from(cultures)
            .map(|inner| Self { inner })
            .map_err(map_lineage_error)
    }
}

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
        let result = Lineage::try_from([culture("C-001", None), culture("C-001", None)]);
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
        ])
        .unwrap();

        assert_eq!(
            lineage
                .ancestors_of(&CultureId::parse("C-003").unwrap())
                .unwrap(),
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
        ])
        .unwrap();

        assert_eq!(
            lineage
                .descendants_of(&CultureId::parse("ROOT").unwrap())
                .unwrap(),
            vec![
                CultureId::parse("SIBLING-B").unwrap(),
                CultureId::parse("CHILD").unwrap(),
                CultureId::parse("SIBLING-A").unwrap(),
            ]
        );
    }

    #[test]
    fn leaf_cultures_have_no_descendants() {
        let lineage =
            Lineage::try_from([culture("ROOT", None), culture("LEAF", Some("ROOT"))]).unwrap();

        assert!(lineage
            .descendants_of(&CultureId::parse("LEAF").unwrap())
            .unwrap()
            .is_empty());
    }

    #[test]
    fn reports_unknown_culture_queries() {
        let lineage = Lineage::try_from([culture("ROOT", None)]).unwrap();
        assert_eq!(
            lineage.ancestors_of(&CultureId::parse("MISSING").unwrap()),
            Err(DomainError::CultureNotFound)
        );
    }

    fn species(id: &str, scientific_name: &str) -> Species {
        Species {
            id: SpeciesId::parse(id).unwrap(),
            scientific_name: scientific_name.to_owned(),
        }
    }

    fn strain(id: &str, species_id: &str, designation: &str) -> Strain {
        Strain {
            id: StrainId::parse(id).unwrap(),
            species_id: SpeciesId::parse(species_id).unwrap(),
            designation: designation.to_owned(),
        }
    }

    #[test]
    fn biological_catalog_accepts_species_and_linked_strains() {
        let catalog = BiologicalCatalog::new(
            vec![species("SP-001", "Trichoderma harzianum")],
            vec![strain("STR-001", "SP-001", "BA-Tri-01")],
        )
        .unwrap();

        assert_eq!(catalog.species().len(), 1);
        assert_eq!(catalog.strains().len(), 1);
        assert_eq!(
            catalog
                .strain(&StrainId::parse("STR-001").unwrap())
                .unwrap()
                .designation,
            "BA-Tri-01"
        );
    }

    #[test]
    fn biological_catalog_rejects_duplicate_species_ids() {
        let result = BiologicalCatalog::new(
            vec![
                species("SP-001", "Trichoderma harzianum"),
                species("SP-001", "Trichoderma reesei"),
            ],
            vec![],
        );

        assert_eq!(result, Err(DomainError::DuplicateSpeciesId));
    }

    #[test]
    fn biological_catalog_rejects_blank_scientific_names() {
        let result = BiologicalCatalog::new(vec![species("SP-001", "  ")], vec![]);
        assert_eq!(result, Err(DomainError::InvalidScientificName));
    }

    #[test]
    fn biological_catalog_rejects_strains_with_unknown_species() {
        let result = BiologicalCatalog::new(
            vec![species("SP-001", "Trichoderma harzianum")],
            vec![strain("STR-001", "SP-999", "BA-Tri-01")],
        );

        assert_eq!(
            result,
            Err(DomainError::SpeciesNotFound {
                strain: StrainId::parse("STR-001").unwrap(),
                species: SpeciesId::parse("SP-999").unwrap(),
            })
        );
    }

    #[test]
    fn biological_catalog_rejects_duplicate_strain_ids() {
        let result = BiologicalCatalog::new(
            vec![species("SP-001", "Trichoderma harzianum")],
            vec![
                strain("STR-001", "SP-001", "BA-Tri-01"),
                strain("STR-001", "SP-001", "BA-Tri-02"),
            ],
        );

        assert_eq!(result, Err(DomainError::DuplicateStrainId));
    }

    #[test]
    fn biological_catalog_rejects_blank_strain_designations() {
        let result = BiologicalCatalog::new(
            vec![species("SP-001", "Trichoderma harzianum")],
            vec![strain("STR-001", "SP-001", " ")],
        );

        assert_eq!(result, Err(DomainError::InvalidStrainDesignation));
    }

    fn material(id: &str, name: &str, category: MaterialCategory) -> Material {
        Material {
            id: MaterialId::parse(id).unwrap(),
            name: name.to_owned(),
            category,
        }
    }

    fn culture_record(
        id: &str,
        strain_id: &str,
        material_id: &str,
        parent_id: Option<&str>,
        generation: u32,
    ) -> CultureRecord {
        CultureRecord {
            id: CultureId::parse(id).unwrap(),
            strain_id: StrainId::parse(strain_id).unwrap(),
            material_id: MaterialId::parse(material_id).unwrap(),
            parent_id: parent_id.map(|value| CultureId::parse(value).unwrap()),
            generation,
        }
    }

    fn valid_catalog() -> BiologicalCatalog {
        BiologicalCatalog::new(
            vec![species("SP-001", "Trichoderma harzianum")],
            vec![strain("STR-001", "SP-001", "BA-Tri-01")],
        )
        .unwrap()
    }

    #[test]
    fn culture_register_accepts_valid_generation_chain() {
        let register = CultureRegister::new(
            valid_catalog(),
            vec![
                material("MAT-001", "PDA", MaterialCategory::CultureMedium),
                material("MAT-002", "Grain spawn", MaterialCategory::Spawn),
            ],
            vec![
                culture_record("CUL-001", "STR-001", "MAT-001", None, 0),
                culture_record("CUL-002", "STR-001", "MAT-002", Some("CUL-001"), 1),
            ],
        )
        .unwrap();
        assert_eq!(register.cultures().len(), 2);
        assert_eq!(
            register
                .culture(&CultureId::parse("CUL-002").unwrap())
                .unwrap()
                .generation,
            1
        );
    }

    #[test]
    fn culture_register_rejects_duplicate_material_ids() {
        let result = CultureRegister::new(
            valid_catalog(),
            vec![
                material("MAT-001", "PDA", MaterialCategory::CultureMedium),
                material("MAT-001", "Agar", MaterialCategory::CultureMedium),
            ],
            vec![],
        );
        assert_eq!(result, Err(DomainError::DuplicateMaterialId));
    }

    #[test]
    fn culture_register_rejects_blank_material_names() {
        let result = CultureRegister::new(
            valid_catalog(),
            vec![material("MAT-001", " ", MaterialCategory::Other)],
            vec![],
        );
        assert_eq!(result, Err(DomainError::InvalidMaterialName));
    }

    #[test]
    fn culture_register_rejects_unknown_strain_references() {
        let result = CultureRegister::new(
            BiologicalCatalog::new(vec![], vec![]).unwrap(),
            vec![material("MAT-001", "PDA", MaterialCategory::CultureMedium)],
            vec![culture_record("CUL-001", "STR-X", "MAT-001", None, 0)],
        );
        assert_eq!(
            result,
            Err(DomainError::StrainNotFoundForCulture {
                culture: CultureId::parse("CUL-001").unwrap(),
                strain: StrainId::parse("STR-X").unwrap(),
            })
        );
    }

    #[test]
    fn culture_register_rejects_unknown_material_references() {
        let result = CultureRegister::new(
            valid_catalog(),
            vec![],
            vec![culture_record("CUL-001", "STR-001", "MAT-X", None, 0)],
        );
        assert_eq!(
            result,
            Err(DomainError::MaterialNotFoundForCulture {
                culture: CultureId::parse("CUL-001").unwrap(),
                material: MaterialId::parse("MAT-X").unwrap(),
            })
        );
    }

    #[test]
    fn culture_register_requires_root_generation_zero() {
        let result = CultureRegister::new(
            valid_catalog(),
            vec![material("MAT-001", "PDA", MaterialCategory::CultureMedium)],
            vec![culture_record("CUL-001", "STR-001", "MAT-001", None, 2)],
        );
        assert_eq!(
            result,
            Err(DomainError::InvalidRootGeneration {
                culture: CultureId::parse("CUL-001").unwrap(),
            })
        );
    }

    #[test]
    fn culture_register_requires_child_generation_to_follow_parent() {
        let result = CultureRegister::new(
            valid_catalog(),
            vec![material("MAT-001", "PDA", MaterialCategory::CultureMedium)],
            vec![
                culture_record("CUL-001", "STR-001", "MAT-001", None, 0),
                culture_record("CUL-002", "STR-001", "MAT-001", Some("CUL-001"), 3),
            ],
        );
        assert_eq!(
            result,
            Err(DomainError::InvalidChildGeneration {
                child: CultureId::parse("CUL-002").unwrap(),
                expected: 1,
                actual: 3,
            })
        );
    }

    #[test]
    fn culture_register_rejects_parent_from_another_strain() {
        let catalog = BiologicalCatalog::new(
            vec![
                species("SP-001", "Trichoderma harzianum"),
                species("SP-002", "Pleurotus ostreatus"),
            ],
            vec![
                strain("STR-001", "SP-001", "BA-Tri-01"),
                strain("STR-002", "SP-002", "BA-Pleu-01"),
            ],
        )
        .unwrap();
        let result = CultureRegister::new(
            catalog,
            vec![material("MAT-001", "PDA", MaterialCategory::CultureMedium)],
            vec![
                culture_record("CUL-001", "STR-001", "MAT-001", None, 0),
                culture_record("CUL-002", "STR-002", "MAT-001", Some("CUL-001"), 1),
            ],
        );
        assert_eq!(
            result,
            Err(DomainError::ParentStrainMismatch {
                child: CultureId::parse("CUL-002").unwrap(),
                parent: CultureId::parse("CUL-001").unwrap(),
            })
        );
    }

    #[test]
    fn event_log_accepts_events_for_known_cultures_and_orders_them_chronologically() {
        let register = culture_register_for_events();
        let log = EventLog::new(
            vec![
                culture_event(
                    "EV-002",
                    "CUL-001",
                    CultureEventKind::Transferred,
                    200,
                    None,
                ),
                culture_event(
                    "EV-001",
                    "CUL-001",
                    CultureEventKind::Created,
                    100,
                    Some("operator-1"),
                ),
            ],
            &register,
        )
        .unwrap();
        let timeline = log.for_culture(&CultureId::parse("CUL-001").unwrap());
        assert_eq!(
            timeline
                .iter()
                .map(|event| event.id().as_str())
                .collect::<Vec<_>>(),
            vec!["EV-001", "EV-002"]
        );
    }

    #[test]
    fn event_log_rejects_duplicate_event_identifiers() {
        let register = culture_register_for_events();
        let result = EventLog::new(
            vec![
                culture_event("EV-001", "CUL-001", CultureEventKind::Created, 100, None),
                culture_event("EV-001", "CUL-001", CultureEventKind::Stored, 200, None),
            ],
            &register,
        );
        assert_eq!(result, Err(DomainError::DuplicateEventId));
    }

    #[test]
    fn event_log_rejects_events_for_unknown_cultures() {
        let register = culture_register_for_events();
        let result = EventLog::new(
            vec![culture_event(
                "EV-001",
                "CUL-X",
                CultureEventKind::Created,
                100,
                None,
            )],
            &register,
        );
        assert_eq!(
            result,
            Err(DomainError::EventCultureNotFound {
                event: EventId::parse("EV-001").unwrap(),
                culture: CultureId::parse("CUL-X").unwrap(),
            })
        );
    }

    #[test]
    fn culture_event_constructor_rejects_blank_actor_identifiers() {
        let result = CultureEvent::new(
            EventId::parse("EV-001").unwrap(),
            CultureId::parse("CUL-001").unwrap(),
            CultureEventKind::Created,
            100,
            Some("  ".to_owned()),
        );
        assert_eq!(result, Err(DomainError::InvalidActorIdentifier));
    }

    #[test]
    fn event_log_rejects_blank_actor_identifiers() {
        let register = culture_register_for_events();
        let result = EventLog::new(
            vec![culture_event(
                "EV-001",
                "CUL-001",
                CultureEventKind::Created,
                100,
                Some("  "),
            )],
            &register,
        );
        assert_eq!(result, Err(DomainError::InvalidActorIdentifier));
    }

    #[test]
    fn event_log_keeps_equal_timestamps_in_stable_input_order() {
        let register = culture_register_for_events();
        let log = EventLog::new(
            vec![
                culture_event(
                    "EV-002",
                    "CUL-001",
                    CultureEventKind::Transferred,
                    100,
                    None,
                ),
                culture_event("EV-001", "CUL-001", CultureEventKind::Created, 100, None),
            ],
            &register,
        )
        .unwrap();
        let timeline = log.for_culture(&CultureId::parse("CUL-001").unwrap());
        assert_eq!(
            timeline
                .iter()
                .map(|event| event.id().as_str())
                .collect::<Vec<_>>(),
            vec!["EV-002", "EV-001"]
        );
    }

    fn culture_register_for_events() -> CultureRegister {
        let catalog = BiologicalCatalog::new(
            vec![species("SP-001", "Trichoderma harzianum")],
            vec![strain("STR-001", "SP-001", "BA-Tri-01")],
        )
        .unwrap();
        CultureRegister::new(
            catalog,
            vec![material("MAT-001", "PDA", MaterialCategory::CultureMedium)],
            vec![culture_record("CUL-001", "STR-001", "MAT-001", None, 0)],
        )
        .unwrap()
    }

    fn culture_event(
        id: &str,
        culture_id: &str,
        kind: CultureEventKind,
        occurred_at: i64,
        actor_id: Option<&str>,
    ) -> CultureEvent {
        CultureEvent {
            id: EventId::parse(id).unwrap(),
            culture_id: CultureId::parse(culture_id).unwrap(),
            kind,
            occurred_at,
            actor_id: actor_id.map(str::to_owned),
        }
    }

    fn sample(
        id: &str,
        culture_id: &str,
        parent_id: Option<&str>,
        collected_at: i64,
    ) -> SampleRecord {
        SampleRecord::new(
            SampleId::parse(id).unwrap(),
            CultureId::parse(culture_id).unwrap(),
            parent_id.map(|value| SampleId::parse(value).unwrap()),
            collected_at,
        )
    }

    #[test]
    fn sample_register_accepts_parent_and_child_samples_for_one_culture() {
        let register = culture_register_for_events();
        let samples = SampleRegister::new(
            vec![
                sample("S-001", "CUL-001", None, 100),
                sample("S-002", "CUL-001", Some("S-001"), 200),
            ],
            &register,
        )
        .unwrap();
        assert_eq!(
            samples
                .samples_for_culture(&CultureId::parse("CUL-001").unwrap())
                .len(),
            2
        );
    }

    #[test]
    fn sample_register_rejects_duplicate_sample_ids() {
        let register = culture_register_for_events();
        let result = SampleRegister::new(
            vec![
                sample("S-001", "CUL-001", None, 100),
                sample("S-001", "CUL-001", None, 200),
            ],
            &register,
        );
        assert_eq!(result, Err(DomainError::DuplicateSampleId));
    }

    #[test]
    fn sample_register_rejects_samples_for_unknown_cultures() {
        let register = culture_register_for_events();
        let result = SampleRegister::new(vec![sample("S-001", "CUL-X", None, 100)], &register);
        assert_eq!(
            result,
            Err(DomainError::SampleCultureNotFound {
                sample: SampleId::parse("S-001").unwrap(),
                culture: CultureId::parse("CUL-X").unwrap(),
            })
        );
    }

    #[test]
    fn sample_register_rejects_missing_parent_samples() {
        let register = culture_register_for_events();
        let result = SampleRegister::new(
            vec![sample("S-002", "CUL-001", Some("S-X"), 200)],
            &register,
        );
        assert_eq!(
            result,
            Err(DomainError::SampleParentNotFound {
                sample: SampleId::parse("S-002").unwrap(),
                parent: SampleId::parse("S-X").unwrap(),
            })
        );
    }

    #[test]
    fn sample_register_rejects_parent_samples_from_another_culture() {
        let register = culture_register_with_two_cultures();
        let result = SampleRegister::new(
            vec![
                sample("S-001", "CUL-001", None, 100),
                sample("S-002", "CUL-002", Some("S-001"), 200),
            ],
            &register,
        );
        assert_eq!(
            result,
            Err(DomainError::SampleParentCultureMismatch {
                sample: SampleId::parse("S-002").unwrap(),
                parent: SampleId::parse("S-001").unwrap(),
            })
        );
    }

    #[test]
    fn sample_register_rejects_sample_lineage_cycles() {
        let register = culture_register_for_events();
        let result = SampleRegister::new(
            vec![
                sample("S-001", "CUL-001", Some("S-002"), 100),
                sample("S-002", "CUL-001", Some("S-001"), 200),
            ],
            &register,
        );
        assert_eq!(result, Err(DomainError::SampleLineageCycle));
    }

    #[test]
    fn samples_for_culture_are_ordered_by_collection_time_stably() {
        let register = culture_register_for_events();
        let samples = SampleRegister::new(
            vec![
                sample("S-002", "CUL-001", None, 200),
                sample("S-001", "CUL-001", None, 100),
                sample("S-003", "CUL-001", None, 100),
            ],
            &register,
        )
        .unwrap();
        let timeline = samples.samples_for_culture(&CultureId::parse("CUL-001").unwrap());
        assert_eq!(
            timeline
                .iter()
                .map(|item| item.id().as_str())
                .collect::<Vec<_>>(),
            vec!["S-001", "S-003", "S-002"]
        );
    }

    #[test]
    fn sample_register_reports_unknown_sample_lookups() {
        let register = culture_register_for_events();
        let samples = SampleRegister::new(vec![], &register).unwrap();
        assert_eq!(
            samples.sample(&SampleId::parse("S-X").unwrap()),
            Err(DomainError::SampleNotFound(SampleId::parse("S-X").unwrap()))
        );
    }
}

/// Stable identifier for a physical sample or subsample.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct SampleId(String);

impl SampleId {
    pub fn parse(value: impl Into<String>) -> Result<Self, DomainError> {
        let value = value.into();
        if value.trim().is_empty() {
            return Err(DomainError::InvalidIdentifier);
        }
        Ok(Self(value))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for SampleId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

/// Immutable provenance record for a sample taken from a culture.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SampleRecord {
    id: SampleId,
    culture_id: CultureId,
    parent_sample_id: Option<SampleId>,
    collected_at: i64,
}

impl SampleRecord {
    pub fn new(
        id: SampleId,
        culture_id: CultureId,
        parent_sample_id: Option<SampleId>,
        collected_at: i64,
    ) -> Self {
        Self {
            id,
            culture_id,
            parent_sample_id,
            collected_at,
        }
    }

    pub fn id(&self) -> &SampleId {
        &self.id
    }
    pub fn culture_id(&self) -> &CultureId {
        &self.culture_id
    }
    pub fn parent_sample_id(&self) -> Option<&SampleId> {
        self.parent_sample_id.as_ref()
    }
    pub fn collected_at(&self) -> i64 {
        self.collected_at
    }
}

/// Validated sample register. Parent links preserve subsampling provenance.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SampleRegister {
    samples: Vec<SampleRecord>,
    positions: HashMap<SampleId, usize>,
}

impl SampleRegister {
    pub fn new(
        samples: Vec<SampleRecord>,
        cultures: &CultureRegister,
    ) -> Result<Self, DomainError> {
        let mut positions = HashMap::with_capacity(samples.len());

        for (position, sample) in samples.iter().enumerate() {
            if positions.insert(sample.id.clone(), position).is_some() {
                return Err(DomainError::DuplicateSampleId);
            }
            if cultures.culture(&sample.culture_id).is_err() {
                return Err(DomainError::SampleCultureNotFound {
                    sample: sample.id.clone(),
                    culture: sample.culture_id.clone(),
                });
            }
        }

        for sample in &samples {
            if let Some(parent_id) = sample.parent_sample_id.as_ref() {
                let parent_position =
                    positions
                        .get(parent_id)
                        .ok_or_else(|| DomainError::SampleParentNotFound {
                            sample: sample.id.clone(),
                            parent: parent_id.clone(),
                        })?;
                let parent = &samples[*parent_position];
                if parent.culture_id != sample.culture_id {
                    return Err(DomainError::SampleParentCultureMismatch {
                        sample: sample.id.clone(),
                        parent: parent_id.clone(),
                    });
                }
            }
        }

        for sample in &samples {
            let mut visited = HashSet::new();
            let mut current = sample;
            while let Some(parent_id) = current.parent_sample_id.as_ref() {
                if !visited.insert(current.id.clone()) || visited.contains(parent_id) {
                    return Err(DomainError::SampleLineageCycle);
                }
                current = &samples[positions[parent_id]];
            }
        }

        Ok(Self { samples, positions })
    }

    pub fn samples(&self) -> &[SampleRecord] {
        &self.samples
    }

    /// Returns a culture's samples chronologically; ties retain insertion order.
    pub fn samples_for_culture(&self, culture_id: &CultureId) -> Vec<&SampleRecord> {
        let mut result: Vec<&SampleRecord> = self
            .samples
            .iter()
            .filter(|sample| &sample.culture_id == culture_id)
            .collect();
        result.sort_by_key(|sample| sample.collected_at);
        result
    }

    pub fn sample(&self, id: &SampleId) -> Result<&SampleRecord, DomainError> {
        self.positions
            .get(id)
            .map(|position| &self.samples[*position])
            .ok_or_else(|| DomainError::SampleNotFound(id.clone()))
    }
}

#[cfg(test)]
fn species(id: &str, scientific_name: &str) -> Species {
    Species {
        id: SpeciesId::parse(id).unwrap(),
        scientific_name: scientific_name.to_owned(),
    }
}

#[cfg(test)]
fn strain(id: &str, species_id: &str, designation: &str) -> Strain {
    Strain {
        id: StrainId::parse(id).unwrap(),
        species_id: SpeciesId::parse(species_id).unwrap(),
        designation: designation.to_owned(),
    }
}

#[cfg(test)]
fn material(id: &str, name: &str, category: MaterialCategory) -> Material {
    Material {
        id: MaterialId::parse(id).unwrap(),
        name: name.to_owned(),
        category,
    }
}

#[cfg(test)]
fn culture_record(
    id: &str,
    strain_id: &str,
    material_id: &str,
    parent_id: Option<&str>,
    generation: u32,
) -> CultureRecord {
    CultureRecord {
        id: CultureId::parse(id).unwrap(),
        strain_id: StrainId::parse(strain_id).unwrap(),
        material_id: MaterialId::parse(material_id).unwrap(),
        parent_id: parent_id.map(|value| CultureId::parse(value).unwrap()),
        generation,
    }
}

#[cfg(test)]
fn culture_register_with_two_cultures() -> CultureRegister {
    let catalog = BiologicalCatalog::new(
        vec![species("SP-001", "Trichoderma harzianum")],
        vec![strain("STR-001", "SP-001", "BA-Tri-01")],
    )
    .unwrap();
    CultureRegister::new(
        catalog,
        vec![material("MAT-001", "PDA", MaterialCategory::CultureMedium)],
        vec![
            culture_record("CUL-001", "STR-001", "MAT-001", None, 0),
            culture_record("CUL-002", "STR-001", "MAT-001", Some("CUL-001"), 1),
        ],
    )
    .unwrap()
}

#[cfg(test)]
mod observation_tests {
    use super::*;

    fn culture_register() -> CultureRegister {
        let catalog = BiologicalCatalog::new(
            vec![Species {
                id: SpeciesId::parse("SP-1").unwrap(),
                scientific_name: "Pleurotus ostreatus".into(),
            }],
            vec![Strain {
                id: StrainId::parse("ST-1").unwrap(),
                species_id: SpeciesId::parse("SP-1").unwrap(),
                designation: "PO-01".into(),
            }],
        )
        .unwrap();
        CultureRegister::new(
            catalog,
            vec![Material {
                id: MaterialId::parse("M-1").unwrap(),
                name: "PDA".into(),
                category: MaterialCategory::CultureMedium,
            }],
            vec![CultureRecord {
                id: CultureId::parse("C-1").unwrap(),
                strain_id: StrainId::parse("ST-1").unwrap(),
                material_id: MaterialId::parse("M-1").unwrap(),
                parent_id: None,
                generation: 0,
            }],
        )
        .unwrap()
    }

    fn observation(id: &str, target: ObservationTarget, value: &str, at: i64) -> ObservationRecord {
        ObservationRecord::new(
            ObservationId::parse(id).unwrap(),
            target,
            ObservationKind::Morphology,
            value,
            at,
            None,
        )
        .unwrap()
    }

    #[test]
    fn observation_register_accepts_culture_and_sample_observations() {
        let cultures = culture_register();
        let samples = SampleRegister::new(
            vec![SampleRecord::new(
                SampleId::parse("S-1").unwrap(),
                CultureId::parse("C-1").unwrap(),
                None,
                10,
            )],
            &cultures,
        )
        .unwrap();
        let register = ObservationRegister::new(
            vec![
                observation(
                    "O-1",
                    ObservationTarget::Culture(CultureId::parse("C-1").unwrap()),
                    "white aerial mycelium",
                    20,
                ),
                observation(
                    "O-2",
                    ObservationTarget::Sample(SampleId::parse("S-1").unwrap()),
                    "dense growth",
                    30,
                ),
            ],
            &cultures,
            &samples,
        )
        .unwrap();
        assert_eq!(register.observations().len(), 2);
    }

    #[test]
    fn observation_register_rejects_duplicate_identifiers() {
        let cultures = culture_register();
        let samples = SampleRegister::new(vec![], &cultures).unwrap();
        let target = ObservationTarget::Culture(CultureId::parse("C-1").unwrap());
        let result = ObservationRegister::new(
            vec![
                observation("O-1", target.clone(), "white", 1),
                observation("O-1", target, "cream", 2),
            ],
            &cultures,
            &samples,
        );
        assert_eq!(result, Err(DomainError::DuplicateObservationId));
    }

    #[test]
    fn observation_constructor_rejects_blank_values() {
        let result = ObservationRecord::new(
            ObservationId::parse("O-1").unwrap(),
            ObservationTarget::Culture(CultureId::parse("C-1").unwrap()),
            ObservationKind::Note,
            "  ",
            1,
            None,
        );
        assert_eq!(result, Err(DomainError::InvalidObservationValue));
    }

    #[test]
    fn observation_register_rejects_unknown_culture_targets() {
        let cultures = culture_register();
        let samples = SampleRegister::new(vec![], &cultures).unwrap();
        let result = ObservationRegister::new(
            vec![observation(
                "O-1",
                ObservationTarget::Culture(CultureId::parse("C-X").unwrap()),
                "white",
                1,
            )],
            &cultures,
            &samples,
        );
        assert_eq!(
            result,
            Err(DomainError::ObservationCultureNotFound {
                observation: ObservationId::parse("O-1").unwrap(),
                culture: CultureId::parse("C-X").unwrap()
            })
        );
    }

    #[test]
    fn observation_register_rejects_unknown_sample_targets() {
        let cultures = culture_register();
        let samples = SampleRegister::new(vec![], &cultures).unwrap();
        let result = ObservationRegister::new(
            vec![observation(
                "O-1",
                ObservationTarget::Sample(SampleId::parse("S-X").unwrap()),
                "white",
                1,
            )],
            &cultures,
            &samples,
        );
        assert_eq!(
            result,
            Err(DomainError::ObservationSampleNotFound {
                observation: ObservationId::parse("O-1").unwrap(),
                sample: SampleId::parse("S-X").unwrap()
            })
        );
    }

    #[test]
    fn observations_for_target_are_chronological_and_stable_for_ties() {
        let cultures = culture_register();
        let samples = SampleRegister::new(vec![], &cultures).unwrap();
        let target = ObservationTarget::Culture(CultureId::parse("C-1").unwrap());
        let register = ObservationRegister::new(
            vec![
                observation("O-2", target.clone(), "second", 20),
                observation("O-3", target.clone(), "third", 20),
                observation("O-1", target, "first", 10),
            ],
            &cultures,
            &samples,
        )
        .unwrap();
        let timeline = register.for_target(&ObservationTarget::Culture(
            CultureId::parse("C-1").unwrap(),
        ));
        assert_eq!(
            timeline
                .iter()
                .map(|item| item.id().as_str())
                .collect::<Vec<_>>(),
            vec!["O-1", "O-2", "O-3"]
        );
    }
}

#[cfg(test)]
mod measurement_tests {
    use super::*;

    fn culture_register() -> CultureRegister {
        let catalog = BiologicalCatalog::new(
            vec![Species {
                id: SpeciesId::parse("SP-1").unwrap(),
                scientific_name: "Pleurotus ostreatus".into(),
            }],
            vec![Strain {
                id: StrainId::parse("ST-1").unwrap(),
                species_id: SpeciesId::parse("SP-1").unwrap(),
                designation: "PO-01".into(),
            }],
        )
        .unwrap();
        CultureRegister::new(
            catalog,
            vec![Material {
                id: MaterialId::parse("M-1").unwrap(),
                name: "PDA".into(),
                category: MaterialCategory::CultureMedium,
            }],
            vec![CultureRecord {
                id: CultureId::parse("C-1").unwrap(),
                strain_id: StrainId::parse("ST-1").unwrap(),
                material_id: MaterialId::parse("M-1").unwrap(),
                parent_id: None,
                generation: 0,
            }],
        )
        .unwrap()
    }

    fn measurement(id: &str, value: f64, unit: &str, at: i64) -> MeasurementRecord {
        MeasurementRecord::new(
            MeasurementId::parse(id).unwrap(),
            ObservationTarget::Culture(CultureId::parse("C-1").unwrap()),
            "temperature",
            value,
            unit,
            at,
            None,
            None,
        )
        .unwrap()
    }

    #[test]
    fn measurement_register_accepts_finite_values_with_explicit_units() {
        let cultures = culture_register();
        let samples = SampleRegister::new(vec![], &cultures).unwrap();
        let register = MeasurementRegister::new(
            vec![measurement("M-01", 24.5, "Cel", 10)],
            &cultures,
            &samples,
        )
        .unwrap();
        assert_eq!(register.measurements()[0].value(), 24.5);
        assert_eq!(register.measurements()[0].unit_code(), "Cel");
    }

    #[test]
    fn measurement_constructor_rejects_nan_and_infinite_values() {
        for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let result = MeasurementRecord::new(
                MeasurementId::parse("M-01").unwrap(),
                ObservationTarget::Culture(CultureId::parse("C-1").unwrap()),
                "temperature",
                value,
                "Cel",
                10,
                None,
                None,
            );
            assert_eq!(result, Err(DomainError::InvalidMeasurementValue));
        }
    }

    #[test]
    fn measurement_constructor_rejects_blank_variable_and_unit_codes() {
        let blank_variable = MeasurementRecord::new(
            MeasurementId::parse("M-01").unwrap(),
            ObservationTarget::Culture(CultureId::parse("C-1").unwrap()),
            " ",
            24.5,
            "Cel",
            10,
            None,
            None,
        );
        let blank_unit = MeasurementRecord::new(
            MeasurementId::parse("M-02").unwrap(),
            ObservationTarget::Culture(CultureId::parse("C-1").unwrap()),
            "temperature",
            24.5,
            " ",
            10,
            None,
            None,
        );
        assert_eq!(blank_variable, Err(DomainError::InvalidMeasurementVariable));
        assert_eq!(blank_unit, Err(DomainError::InvalidMeasurementUnit));
    }

    #[test]
    fn measurement_constructor_rejects_blank_optional_provenance_codes() {
        let blank_method = MeasurementRecord::new(
            MeasurementId::parse("M-01").unwrap(),
            ObservationTarget::Culture(CultureId::parse("C-1").unwrap()),
            "temperature",
            24.5,
            "Cel",
            10,
            Some("  ".into()),
            None,
        );
        let blank_instrument = MeasurementRecord::new(
            MeasurementId::parse("M-02").unwrap(),
            ObservationTarget::Culture(CultureId::parse("C-1").unwrap()),
            "temperature",
            24.5,
            "Cel",
            10,
            None,
            Some("".into()),
        );
        assert_eq!(blank_method, Err(DomainError::InvalidMeasurementMethod));
        assert_eq!(
            blank_instrument,
            Err(DomainError::InvalidMeasurementInstrument)
        );
    }

    #[test]
    fn measurement_register_rejects_duplicate_identifiers() {
        let cultures = culture_register();
        let samples = SampleRegister::new(vec![], &cultures).unwrap();
        let result = MeasurementRegister::new(
            vec![
                measurement("M-01", 20.0, "Cel", 1),
                measurement("M-01", 21.0, "Cel", 2),
            ],
            &cultures,
            &samples,
        );
        assert_eq!(result, Err(DomainError::DuplicateMeasurementId));
    }

    #[test]
    fn measurement_register_rejects_unknown_targets() {
        let cultures = culture_register();
        let samples = SampleRegister::new(vec![], &cultures).unwrap();
        let item = MeasurementRecord::new(
            MeasurementId::parse("M-01").unwrap(),
            ObservationTarget::Culture(CultureId::parse("C-X").unwrap()),
            "temperature",
            24.5,
            "Cel",
            10,
            None,
            None,
        )
        .unwrap();
        let result = MeasurementRegister::new(vec![item], &cultures, &samples);
        assert_eq!(
            result,
            Err(DomainError::MeasurementCultureNotFound {
                measurement: MeasurementId::parse("M-01").unwrap(),
                culture: CultureId::parse("C-X").unwrap()
            })
        );
    }

    #[test]
    fn measurements_for_target_are_chronological_and_stable_for_ties() {
        let cultures = culture_register();
        let samples = SampleRegister::new(vec![], &cultures).unwrap();
        let register = MeasurementRegister::new(
            vec![
                measurement("M-02", 22.0, "Cel", 20),
                measurement("M-03", 23.0, "Cel", 20),
                measurement("M-01", 21.0, "Cel", 10),
            ],
            &cultures,
            &samples,
        )
        .unwrap();
        let timeline = register.for_target(&ObservationTarget::Culture(
            CultureId::parse("C-1").unwrap(),
        ));
        assert_eq!(
            timeline
                .iter()
                .map(|item| item.id().as_str())
                .collect::<Vec<_>>(),
            vec!["M-01", "M-02", "M-03"]
        );
    }
}

#[cfg(test)]
mod event_sample_link_tests {
    use super::*;

    fn setup() -> (CultureRegister, SampleRegister, EventLog) {
        let catalog = BiologicalCatalog::new(
            vec![Species {
                id: SpeciesId::parse("SP-L").unwrap(),
                scientific_name: "Ganoderma lucidum".into(),
            }],
            vec![Strain {
                id: StrainId::parse("ST-L").unwrap(),
                species_id: SpeciesId::parse("SP-L").unwrap(),
                designation: "GL-01".into(),
            }],
        )
        .unwrap();
        let cultures = CultureRegister::new(
            catalog,
            vec![Material {
                id: MaterialId::parse("MAT-L").unwrap(),
                name: "Agar".into(),
                category: MaterialCategory::CultureMedium,
            }],
            vec![CultureRecord {
                id: CultureId::parse("CUL-L").unwrap(),
                strain_id: StrainId::parse("ST-L").unwrap(),
                material_id: MaterialId::parse("MAT-L").unwrap(),
                parent_id: None,
                generation: 0,
            }],
        )
        .unwrap();
        let samples = SampleRegister::new(
            vec![SampleRecord::new(
                SampleId::parse("S-L").unwrap(),
                CultureId::parse("CUL-L").unwrap(),
                None,
                100,
            )],
            &cultures,
        )
        .unwrap();
        let events = EventLog::new(
            vec![CultureEvent::new(
                EventId::parse("E-L").unwrap(),
                CultureId::parse("CUL-L").unwrap(),
                CultureEventKind::SampleCollected,
                100,
                None,
            )
            .unwrap()],
            &cultures,
        )
        .unwrap();
        (cultures, samples, events)
    }

    #[test]
    fn event_sample_links_accept_matching_culture_provenance() {
        let (_, samples, events) = setup();
        let link = EventSampleLink::new(
            EventId::parse("E-L").unwrap(),
            SampleId::parse("S-L").unwrap(),
        );
        let register = EventSampleLinkRegister::new(vec![link], &events, &samples).unwrap();
        assert_eq!(register.links().len(), 1);
    }

    #[test]
    fn event_sample_links_reject_unknown_events() {
        let (_, samples, events) = setup();
        let result = EventSampleLinkRegister::new(
            vec![EventSampleLink::new(
                EventId::parse("E-X").unwrap(),
                SampleId::parse("S-L").unwrap(),
            )],
            &events,
            &samples,
        );
        assert_eq!(
            result,
            Err(DomainError::LinkedEventNotFound(
                EventId::parse("E-X").unwrap()
            ))
        );
    }

    #[test]
    fn event_sample_links_reject_unknown_samples() {
        let (_, samples, events) = setup();
        let result = EventSampleLinkRegister::new(
            vec![EventSampleLink::new(
                EventId::parse("E-L").unwrap(),
                SampleId::parse("S-X").unwrap(),
            )],
            &events,
            &samples,
        );
        assert_eq!(
            result,
            Err(DomainError::LinkedSampleNotFound(
                SampleId::parse("S-X").unwrap()
            ))
        );
    }

    #[test]
    fn event_sample_links_reject_events_from_another_culture() {
        let catalog = BiologicalCatalog::new(
            vec![Species {
                id: SpeciesId::parse("SP-2").unwrap(),
                scientific_name: "Ganoderma lucidum".into(),
            }],
            vec![Strain {
                id: StrainId::parse("ST-2").unwrap(),
                species_id: SpeciesId::parse("SP-2").unwrap(),
                designation: "GL-02".into(),
            }],
        )
        .unwrap();
        let other_cultures = CultureRegister::new(
            catalog,
            vec![Material {
                id: MaterialId::parse("MAT-2").unwrap(),
                name: "Agar".into(),
                category: MaterialCategory::CultureMedium,
            }],
            vec![CultureRecord {
                id: CultureId::parse("CUL-2").unwrap(),
                strain_id: StrainId::parse("ST-2").unwrap(),
                material_id: MaterialId::parse("MAT-2").unwrap(),
                parent_id: None,
                generation: 0,
            }],
        )
        .unwrap();
        let events = EventLog::new(
            vec![CultureEvent::new(
                EventId::parse("E-2").unwrap(),
                CultureId::parse("CUL-2").unwrap(),
                CultureEventKind::SampleCollected,
                100,
                None,
            )
            .unwrap()],
            &other_cultures,
        )
        .unwrap();
        let (_, samples, _) = setup();
        let result = EventSampleLinkRegister::new(
            vec![EventSampleLink::new(
                EventId::parse("E-2").unwrap(),
                SampleId::parse("S-L").unwrap(),
            )],
            &events,
            &samples,
        );
        assert_eq!(
            result,
            Err(DomainError::EventSampleCultureMismatch {
                event: EventId::parse("E-2").unwrap(),
                sample: SampleId::parse("S-L").unwrap()
            })
        );
    }

    #[test]
    fn event_sample_links_reject_duplicate_pairs() {
        let (_, samples, events) = setup();
        let link = EventSampleLink::new(
            EventId::parse("E-L").unwrap(),
            SampleId::parse("S-L").unwrap(),
        );
        let result = EventSampleLinkRegister::new(vec![link.clone(), link], &events, &samples);
        assert_eq!(result, Err(DomainError::DuplicateEventSampleLink));
    }
}

#[cfg(test)]
mod evidence_event_link_tests {
    use super::*;

    fn setup() -> (
        CultureRegister,
        SampleRegister,
        EventLog,
        ObservationRegister,
        MeasurementRegister,
    ) {
        let catalog = BiologicalCatalog::new(
            vec![Species {
                id: SpeciesId::parse("SP-E").unwrap(),
                scientific_name: "Pleurotus ostreatus".into(),
            }],
            vec![Strain {
                id: StrainId::parse("ST-E").unwrap(),
                species_id: SpeciesId::parse("SP-E").unwrap(),
                designation: "PO-E".into(),
            }],
        )
        .unwrap();
        let cultures = CultureRegister::new(
            catalog,
            vec![Material {
                id: MaterialId::parse("MAT-E").unwrap(),
                name: "Agar".into(),
                category: MaterialCategory::CultureMedium,
            }],
            vec![
                CultureRecord {
                    id: CultureId::parse("CUL-E1").unwrap(),
                    strain_id: StrainId::parse("ST-E").unwrap(),
                    material_id: MaterialId::parse("MAT-E").unwrap(),
                    parent_id: None,
                    generation: 0,
                },
                CultureRecord {
                    id: CultureId::parse("CUL-E2").unwrap(),
                    strain_id: StrainId::parse("ST-E").unwrap(),
                    material_id: MaterialId::parse("MAT-E").unwrap(),
                    parent_id: None,
                    generation: 0,
                },
            ],
        )
        .unwrap();
        let samples = SampleRegister::new(
            vec![SampleRecord::new(
                SampleId::parse("S-E1").unwrap(),
                CultureId::parse("CUL-E1").unwrap(),
                None,
                10,
            )],
            &cultures,
        )
        .unwrap();
        let events = EventLog::new(
            vec![
                CultureEvent::new(
                    EventId::parse("EV-E1").unwrap(),
                    CultureId::parse("CUL-E1").unwrap(),
                    CultureEventKind::SampleCollected,
                    10,
                    None,
                )
                .unwrap(),
                CultureEvent::new(
                    EventId::parse("EV-E2").unwrap(),
                    CultureId::parse("CUL-E2").unwrap(),
                    CultureEventKind::NoteRecorded,
                    20,
                    None,
                )
                .unwrap(),
            ],
            &cultures,
        )
        .unwrap();
        let observations = ObservationRegister::new(
            vec![
                ObservationRecord::new(
                    ObservationId::parse("OBS-E1").unwrap(),
                    ObservationTarget::Culture(CultureId::parse("CUL-E1").unwrap()),
                    ObservationKind::Morphology,
                    "white growth",
                    12,
                    None,
                )
                .unwrap(),
                ObservationRecord::new(
                    ObservationId::parse("OBS-E2").unwrap(),
                    ObservationTarget::Sample(SampleId::parse("S-E1").unwrap()),
                    ObservationKind::Color,
                    "cream",
                    13,
                    None,
                )
                .unwrap(),
            ],
            &cultures,
            &samples,
        )
        .unwrap();
        let measurements = MeasurementRegister::new(
            vec![
                MeasurementRecord::new(
                    MeasurementId::parse("ME-E1").unwrap(),
                    ObservationTarget::Culture(CultureId::parse("CUL-E1").unwrap()),
                    "temperature",
                    24.0,
                    "Cel",
                    12,
                    None,
                    None,
                )
                .unwrap(),
                MeasurementRecord::new(
                    MeasurementId::parse("ME-E2").unwrap(),
                    ObservationTarget::Sample(SampleId::parse("S-E1").unwrap()),
                    "mass",
                    2.5,
                    "g",
                    13,
                    None,
                    None,
                )
                .unwrap(),
            ],
            &cultures,
            &samples,
        )
        .unwrap();
        (cultures, samples, events, observations, measurements)
    }

    #[test]
    fn observation_event_link_accepts_matching_culture_target() {
        let (_, samples, events, observations, _) = setup();
        let links = ObservationEventLinkRegister::new(
            vec![ObservationEventLink::new(
                ObservationId::parse("OBS-E1").unwrap(),
                EventId::parse("EV-E1").unwrap(),
            )],
            &observations,
            &events,
            &samples,
        )
        .unwrap();
        assert_eq!(links.links().len(), 1);
    }

    #[test]
    fn observation_event_link_accepts_matching_sample_target() {
        let (_, samples, events, observations, _) = setup();
        let links = ObservationEventLinkRegister::new(
            vec![ObservationEventLink::new(
                ObservationId::parse("OBS-E2").unwrap(),
                EventId::parse("EV-E1").unwrap(),
            )],
            &observations,
            &events,
            &samples,
        )
        .unwrap();
        assert_eq!(links.for_event(&EventId::parse("EV-E1").unwrap()).len(), 1);
    }

    #[test]
    fn observation_event_link_rejects_cross_culture_event() {
        let (_, samples, events, observations, _) = setup();
        let result = ObservationEventLinkRegister::new(
            vec![ObservationEventLink::new(
                ObservationId::parse("OBS-E1").unwrap(),
                EventId::parse("EV-E2").unwrap(),
            )],
            &observations,
            &events,
            &samples,
        );
        assert_eq!(
            result,
            Err(DomainError::ObservationEventCultureMismatch {
                observation: ObservationId::parse("OBS-E1").unwrap(),
                event: EventId::parse("EV-E2").unwrap(),
            })
        );
    }

    #[test]
    fn measurement_event_link_accepts_matching_sample_target() {
        let (_, samples, events, _, measurements) = setup();
        let links = MeasurementEventLinkRegister::new(
            vec![MeasurementEventLink::new(
                MeasurementId::parse("ME-E2").unwrap(),
                EventId::parse("EV-E1").unwrap(),
            )],
            &measurements,
            &events,
            &samples,
        )
        .unwrap();
        assert_eq!(links.links().len(), 1);
    }

    #[test]
    fn measurement_event_link_rejects_cross_culture_event() {
        let (_, samples, events, _, measurements) = setup();
        let result = MeasurementEventLinkRegister::new(
            vec![MeasurementEventLink::new(
                MeasurementId::parse("ME-E1").unwrap(),
                EventId::parse("EV-E2").unwrap(),
            )],
            &measurements,
            &events,
            &samples,
        );
        assert_eq!(
            result,
            Err(DomainError::MeasurementEventCultureMismatch {
                measurement: MeasurementId::parse("ME-E1").unwrap(),
                event: EventId::parse("EV-E2").unwrap(),
            })
        );
    }

    #[test]
    fn evidence_event_links_reject_duplicate_pairs() {
        let (_, samples, events, observations, _) = setup();
        let link = ObservationEventLink::new(
            ObservationId::parse("OBS-E1").unwrap(),
            EventId::parse("EV-E1").unwrap(),
        );
        let result = ObservationEventLinkRegister::new(
            vec![link.clone(), link],
            &observations,
            &events,
            &samples,
        );
        assert_eq!(result, Err(DomainError::DuplicateEvidenceEventLink));
    }
}

#[cfg(test)]
mod protocol_tests {
    use super::*;

    fn valid_protocol() -> ProtocolDefinition {
        ProtocolDefinition::new(
            ProtocolId::parse("PR-01").unwrap(),
            1,
            "Liquid culture preparation",
            vec![
                ProtocolStep::new(1, "Prepare medium", "Dissolve ingredients and sterilize"),
                ProtocolStep::new(2, "Inoculate", "Transfer the selected inoculum aseptically"),
            ],
        )
        .unwrap()
    }

    #[test]
    fn protocol_requires_a_positive_version() {
        let result =
            ProtocolDefinition::new(ProtocolId::parse("PR-01").unwrap(), 0, "Protocol", vec![]);
        assert_eq!(result, Err(DomainError::InvalidProtocolVersion));
    }

    #[test]
    fn protocol_requires_nonblank_title() {
        let result = ProtocolDefinition::new(ProtocolId::parse("PR-01").unwrap(), 1, "  ", vec![]);
        assert_eq!(result, Err(DomainError::InvalidProtocolTitle));
    }

    #[test]
    fn protocol_steps_must_be_numbered_from_one_without_gaps() {
        let result = ProtocolDefinition::new(
            ProtocolId::parse("PR-01").unwrap(),
            1,
            "Protocol",
            vec![
                ProtocolStep::new(1, "First", "Do first"),
                ProtocolStep::new(3, "Third", "Do third"),
            ],
        );
        assert_eq!(result, Err(DomainError::InvalidProtocolStepOrder));
    }

    #[test]
    fn protocol_steps_require_nonblank_title_and_instruction() {
        let result = ProtocolDefinition::new(
            ProtocolId::parse("PR-01").unwrap(),
            1,
            "Protocol",
            vec![ProtocolStep::new(1, "Step", "  ")],
        );
        assert_eq!(result, Err(DomainError::InvalidProtocolStepInstruction));
    }

    #[test]
    fn protocol_requires_at_least_one_step() {
        let result =
            ProtocolDefinition::new(ProtocolId::parse("PR-01").unwrap(), 1, "Protocol", vec![]);
        assert_eq!(result, Err(DomainError::ProtocolRequiresStep));
    }

    #[test]
    fn protocol_register_rejects_duplicate_versions() {
        let first = valid_protocol();
        let duplicate = valid_protocol();
        let result = ProtocolRegister::new(vec![first, duplicate]);
        assert_eq!(result, Err(DomainError::DuplicateProtocolVersion));
    }

    #[test]
    fn protocol_register_preserves_versions_and_supports_exact_lookup() {
        let first = valid_protocol();
        let second = ProtocolDefinition::new(
            ProtocolId::parse("PR-01").unwrap(),
            2,
            "Liquid culture preparation",
            vec![ProtocolStep::new(1, "Prepare", "Prepare the medium")],
        )
        .unwrap();
        let register = ProtocolRegister::new(vec![first, second]).unwrap();
        assert_eq!(register.protocols().len(), 2);
        assert_eq!(
            register
                .version(&ProtocolId::parse("PR-01").unwrap(), 2)
                .unwrap()
                .version(),
            2
        );
    }
}

#[cfg(test)]
mod experiment_tests {
    use super::*;

    fn setup() -> (CultureRegister, SampleRegister, ProtocolRegister) {
        let catalog = BiologicalCatalog::new(
            vec![Species {
                id: SpeciesId::parse("SP-X").unwrap(),
                scientific_name: "Pleurotus ostreatus".into(),
            }],
            vec![Strain {
                id: StrainId::parse("ST-X").unwrap(),
                species_id: SpeciesId::parse("SP-X").unwrap(),
                designation: "PO-X".into(),
            }],
        )
        .unwrap();
        let cultures = CultureRegister::new(
            catalog,
            vec![Material {
                id: MaterialId::parse("MAT-X").unwrap(),
                name: "Agar".into(),
                category: MaterialCategory::CultureMedium,
            }],
            vec![CultureRecord {
                id: CultureId::parse("CUL-X").unwrap(),
                strain_id: StrainId::parse("ST-X").unwrap(),
                material_id: MaterialId::parse("MAT-X").unwrap(),
                parent_id: None,
                generation: 0,
            }],
        )
        .unwrap();
        let samples = SampleRegister::new(
            vec![SampleRecord::new(
                SampleId::parse("S-X").unwrap(),
                CultureId::parse("CUL-X").unwrap(),
                None,
                10,
            )],
            &cultures,
        )
        .unwrap();
        let protocol = ProtocolDefinition::new(
            ProtocolId::parse("PR-X").unwrap(),
            2,
            "Growth trial",
            vec![ProtocolStep::new(1, "Inoculate", "Apply inoculum")],
        )
        .unwrap();
        (
            cultures,
            samples,
            ProtocolRegister::new(vec![protocol]).unwrap(),
        )
    }

    fn unit(id: &str, target: ObservationTarget, replicate: u32) -> ExperimentalUnit {
        ExperimentalUnit::new(ExperimentalUnitId::parse(id).unwrap(), target, replicate)
    }

    fn experiment(units: Vec<ExperimentalUnit>) -> ExperimentRecord {
        ExperimentRecord::new(
            ExperimentId::parse("EX-01").unwrap(),
            "Temperature comparison",
            ProtocolId::parse("PR-X").unwrap(),
            2,
            100,
            Some(200),
            units,
        )
        .unwrap()
    }

    #[test]
    fn experiment_requires_nonblank_title() {
        let result = ExperimentRecord::new(
            ExperimentId::parse("EX-01").unwrap(),
            "  ",
            ProtocolId::parse("PR-X").unwrap(),
            2,
            100,
            None,
            vec![unit(
                "U-1",
                ObservationTarget::Culture(CultureId::parse("CUL-X").unwrap()),
                1,
            )],
        );
        assert_eq!(result, Err(DomainError::InvalidExperimentTitle));
    }

    #[test]
    fn experiment_rejects_end_before_start() {
        let result = ExperimentRecord::new(
            ExperimentId::parse("EX-01").unwrap(),
            "Trial",
            ProtocolId::parse("PR-X").unwrap(),
            2,
            200,
            Some(100),
            vec![unit(
                "U-1",
                ObservationTarget::Culture(CultureId::parse("CUL-X").unwrap()),
                1,
            )],
        );
        assert_eq!(result, Err(DomainError::InvalidExperimentDateRange));
    }

    #[test]
    fn experiment_requires_at_least_one_unit() {
        let result = ExperimentRecord::new(
            ExperimentId::parse("EX-01").unwrap(),
            "Trial",
            ProtocolId::parse("PR-X").unwrap(),
            2,
            100,
            None,
            vec![],
        );
        assert_eq!(result, Err(DomainError::ExperimentRequiresUnit));
    }

    #[test]
    fn experiment_register_requires_exact_protocol_revision() {
        let (cultures, samples, protocols) = setup();
        let item = experiment(vec![unit(
            "U-1",
            ObservationTarget::Culture(CultureId::parse("CUL-X").unwrap()),
            1,
        )]);
        let result = ExperimentRegister::new(vec![item], &protocols, &cultures, &samples);
        assert!(result.is_ok());
        let missing = ExperimentRecord::new(
            ExperimentId::parse("EX-02").unwrap(),
            "Trial",
            ProtocolId::parse("PR-X").unwrap(),
            1,
            100,
            None,
            vec![unit(
                "U-2",
                ObservationTarget::Culture(CultureId::parse("CUL-X").unwrap()),
                1,
            )],
        )
        .unwrap();
        assert_eq!(
            ExperimentRegister::new(vec![missing], &protocols, &cultures, &samples),
            Err(DomainError::ProtocolVersionNotFound)
        );
    }

    #[test]
    fn experiment_register_rejects_unknown_biological_targets() {
        let (cultures, samples, protocols) = setup();
        let item = experiment(vec![unit(
            "U-1",
            ObservationTarget::Sample(SampleId::parse("S-MISSING").unwrap()),
            1,
        )]);
        assert_eq!(
            ExperimentRegister::new(vec![item], &protocols, &cultures, &samples),
            Err(DomainError::ExperimentalUnitTargetNotFound)
        );
    }

    #[test]
    fn experiment_record_rejects_duplicate_replicate_for_same_target() {
        let target = ObservationTarget::Culture(CultureId::parse("CUL-X").unwrap());
        let result = ExperimentRecord::new(
            ExperimentId::parse("EX-01").unwrap(),
            "Temperature comparison",
            ProtocolId::parse("PR-X").unwrap(),
            2,
            100,
            Some(200),
            vec![unit("U-1", target.clone(), 1), unit("U-2", target, 1)],
        );
        assert_eq!(result, Err(DomainError::DuplicateExperimentalReplicate));
    }

    #[test]
    fn experiment_register_accepts_distinct_replicates_and_indexes() {
        let (cultures, samples, protocols) = setup();
        let target = ObservationTarget::Culture(CultureId::parse("CUL-X").unwrap());
        let item = experiment(vec![unit("U-1", target.clone(), 1), unit("U-2", target, 2)]);
        let register =
            ExperimentRegister::new(vec![item], &protocols, &cultures, &samples).unwrap();
        assert_eq!(register.experiments().len(), 1);
        assert_eq!(register.experiments()[0].units().len(), 2);
    }
}

#[cfg(test)]
mod protocol_execution_tests {
    use super::*;

    fn setup() -> (
        CultureRegister,
        SampleRegister,
        ProtocolRegister,
        ExperimentRegister,
    ) {
        let catalog = BiologicalCatalog::new(
            vec![Species {
                id: SpeciesId::parse("SP-EX").unwrap(),
                scientific_name: "Agaricus bisporus".into(),
            }],
            vec![Strain {
                id: StrainId::parse("ST-EX").unwrap(),
                species_id: SpeciesId::parse("SP-EX").unwrap(),
                designation: "AB-1".into(),
            }],
        )
        .unwrap();
        let cultures = CultureRegister::new(
            catalog,
            vec![Material {
                id: MaterialId::parse("MAT-EX").unwrap(),
                name: "Agar".into(),
                category: MaterialCategory::CultureMedium,
            }],
            vec![CultureRecord {
                id: CultureId::parse("CUL-EX").unwrap(),
                strain_id: StrainId::parse("ST-EX").unwrap(),
                material_id: MaterialId::parse("MAT-EX").unwrap(),
                parent_id: None,
                generation: 0,
            }],
        )
        .unwrap();
        let samples = SampleRegister::new(vec![], &cultures).unwrap();
        let protocol = ProtocolDefinition::new(
            ProtocolId::parse("PR-EX").unwrap(),
            3,
            "In vitro propagation",
            vec![
                ProtocolStep::new(1, "Prepare", "Prepare the medium"),
                ProtocolStep::new(2, "Inoculate", "Transfer the inoculum"),
            ],
        )
        .unwrap();
        let protocols = ProtocolRegister::new(vec![protocol]).unwrap();
        let experiment = ExperimentRecord::new(
            ExperimentId::parse("EXP-EX").unwrap(),
            "Propagation trial",
            ProtocolId::parse("PR-EX").unwrap(),
            3,
            100,
            None,
            vec![ExperimentalUnit::new(
                ExperimentalUnitId::parse("UNIT-EX").unwrap(),
                ObservationTarget::Culture(CultureId::parse("CUL-EX").unwrap()),
                1,
            )],
        )
        .unwrap();
        let experiments =
            ExperimentRegister::new(vec![experiment], &protocols, &cultures, &samples).unwrap();
        (cultures, samples, protocols, experiments)
    }

    fn outcome(id: &str, step: u32, status: ProtocolStepStatus) -> ProtocolStepOutcome {
        ProtocolStepOutcome::new(
            ProtocolStepExecutionId::parse(id).unwrap(),
            ExperimentId::parse("EXP-EX").unwrap(),
            ExperimentalUnitId::parse("UNIT-EX").unwrap(),
            step,
            status,
            150,
            Some("operator-1".into()),
            None,
        )
        .unwrap()
    }

    #[test]
    fn protocol_step_outcome_rejects_blank_actor() {
        let result = ProtocolStepOutcome::new(
            ProtocolStepExecutionId::parse("RUN-1").unwrap(),
            ExperimentId::parse("EXP-EX").unwrap(),
            ExperimentalUnitId::parse("UNIT-EX").unwrap(),
            1,
            ProtocolStepStatus::Completed,
            150,
            Some("  ".into()),
            None,
        );
        assert_eq!(result, Err(DomainError::InvalidActorIdentifier));
    }

    #[test]
    fn protocol_step_outcome_requires_positive_step_number() {
        let result = ProtocolStepOutcome::new(
            ProtocolStepExecutionId::parse("RUN-1").unwrap(),
            ExperimentId::parse("EXP-EX").unwrap(),
            ExperimentalUnitId::parse("UNIT-EX").unwrap(),
            0,
            ProtocolStepStatus::Completed,
            150,
            None,
            None,
        );
        assert_eq!(result, Err(DomainError::InvalidProtocolStepOrder));
    }

    #[test]
    fn execution_register_rejects_unknown_experiment() {
        let (cultures, samples, protocols, experiments) = setup();
        let mut item = outcome("RUN-1", 1, ProtocolStepStatus::Completed);
        item.experiment_id = ExperimentId::parse("MISSING").unwrap();
        assert_eq!(
            ProtocolExecutionRegister::new(vec![item], &experiments, &protocols),
            Err(DomainError::ExecutionExperimentNotFound)
        );
        let _ = (cultures, samples);
    }

    #[test]
    fn execution_register_rejects_unit_not_attached_to_experiment() {
        let (_, _, protocols, experiments) = setup();
        let mut item = outcome("RUN-1", 1, ProtocolStepStatus::Completed);
        item.unit_id = ExperimentalUnitId::parse("OTHER").unwrap();
        assert_eq!(
            ProtocolExecutionRegister::new(vec![item], &experiments, &protocols),
            Err(DomainError::ExecutionUnitNotFound)
        );
    }

    #[test]
    fn execution_register_rejects_step_outside_pinned_protocol_revision() {
        let (_, _, protocols, experiments) = setup();
        let result = ProtocolExecutionRegister::new(
            vec![outcome("RUN-1", 3, ProtocolStepStatus::Completed)],
            &experiments,
            &protocols,
        );
        assert_eq!(result, Err(DomainError::ExecutionStepNotFound));
    }

    #[test]
    fn execution_register_rejects_duplicate_outcome_for_same_unit_and_step() {
        let (_, _, protocols, experiments) = setup();
        let result = ProtocolExecutionRegister::new(
            vec![
                outcome("RUN-1", 1, ProtocolStepStatus::Completed),
                outcome("RUN-2", 1, ProtocolStepStatus::Skipped),
            ],
            &experiments,
            &protocols,
        );
        assert_eq!(result, Err(DomainError::DuplicateProtocolStepOutcome));
    }

    #[test]
    fn execution_register_accepts_step_outcomes_and_keeps_status() {
        let (_, _, protocols, experiments) = setup();
        let register = ProtocolExecutionRegister::new(
            vec![
                outcome("RUN-1", 1, ProtocolStepStatus::Completed),
                outcome("RUN-2", 2, ProtocolStepStatus::Blocked),
            ],
            &experiments,
            &protocols,
        )
        .unwrap();
        assert_eq!(register.outcomes().len(), 2);
        assert_eq!(register.outcomes()[1].status(), ProtocolStepStatus::Blocked);
    }
}

#[cfg(test)]
mod experiment_lifecycle_tests {
    use super::*;

    fn setup() -> (ProtocolRegister, ExperimentRegister) {
        let protocol = ProtocolDefinition::new(
            ProtocolId::parse("PR-LIFE").unwrap(),
            1,
            "Lifecycle protocol",
            vec![
                ProtocolStep::new(1, "Prepare", "Prepare"),
                ProtocolStep::new(2, "Run", "Run"),
            ],
        )
        .unwrap();
        let protocols = ProtocolRegister::new(vec![protocol]).unwrap();
        let catalog = BiologicalCatalog::new(
            vec![Species {
                id: SpeciesId::parse("SP-LIFE").unwrap(),
                scientific_name: "Pleurotus ostreatus".into(),
            }],
            vec![Strain {
                id: StrainId::parse("ST-LIFE").unwrap(),
                species_id: SpeciesId::parse("SP-LIFE").unwrap(),
                designation: "PO-L".into(),
            }],
        )
        .unwrap();
        let cultures = CultureRegister::new(
            catalog,
            vec![Material {
                id: MaterialId::parse("MAT-LIFE").unwrap(),
                name: "Agar".into(),
                category: MaterialCategory::CultureMedium,
            }],
            vec![CultureRecord {
                id: CultureId::parse("CUL-LIFE").unwrap(),
                strain_id: StrainId::parse("ST-LIFE").unwrap(),
                material_id: MaterialId::parse("MAT-LIFE").unwrap(),
                parent_id: None,
                generation: 0,
            }],
        )
        .unwrap();
        let samples = SampleRegister::new(vec![], &cultures).unwrap();
        let experiment = ExperimentRecord::new(
            ExperimentId::parse("EXP-LIFE").unwrap(),
            "Lifecycle test",
            ProtocolId::parse("PR-LIFE").unwrap(),
            1,
            100,
            None,
            vec![
                ExperimentalUnit::new(
                    ExperimentalUnitId::parse("U-L1").unwrap(),
                    ObservationTarget::Culture(CultureId::parse("CUL-LIFE").unwrap()),
                    1,
                ),
                ExperimentalUnit::new(
                    ExperimentalUnitId::parse("U-L2").unwrap(),
                    ObservationTarget::Culture(CultureId::parse("CUL-LIFE").unwrap()),
                    2,
                ),
            ],
        )
        .unwrap();
        let experiments =
            ExperimentRegister::new(vec![experiment], &protocols, &cultures, &samples).unwrap();
        (protocols, experiments)
    }

    fn status_event(id: &str, status: ExperimentStatus, at: i64) -> ExperimentStatusEvent {
        ExperimentStatusEvent::new(
            ExperimentStatusEventId::parse(id).unwrap(),
            ExperimentId::parse("EXP-LIFE").unwrap(),
            status,
            at,
            Some("operator".into()),
        )
        .unwrap()
    }

    #[test]
    fn experiment_status_starts_as_planned_without_an_event() {
        let (_, experiments) = setup();
        let register = ExperimentStatusRegister::new(vec![], &experiments).unwrap();
        assert_eq!(
            register.status(&ExperimentId::parse("EXP-LIFE").unwrap(), &experiments),
            Ok(ExperimentStatus::Planned)
        );
    }

    #[test]
    fn experiment_status_allows_run_suspend_resume_and_complete() {
        let (_, experiments) = setup();
        let register = ExperimentStatusRegister::new(
            vec![
                status_event("S1", ExperimentStatus::Running, 110),
                status_event("S2", ExperimentStatus::Suspended, 120),
                status_event("S3", ExperimentStatus::Running, 130),
                status_event("S4", ExperimentStatus::Completed, 140),
            ],
            &experiments,
        )
        .unwrap();
        assert_eq!(
            register.status(&ExperimentId::parse("EXP-LIFE").unwrap(), &experiments),
            Ok(ExperimentStatus::Completed)
        );
    }

    #[test]
    fn experiment_status_rejects_resuming_after_completion() {
        let (_, experiments) = setup();
        let result = ExperimentStatusRegister::new(
            vec![
                status_event("S1", ExperimentStatus::Running, 110),
                status_event("S2", ExperimentStatus::Completed, 120),
                status_event("S3", ExperimentStatus::Running, 130),
            ],
            &experiments,
        );
        assert_eq!(result, Err(DomainError::InvalidExperimentStatusTransition));
    }

    #[test]
    fn experiment_status_rejects_timestamp_regression() {
        let (_, experiments) = setup();
        let result = ExperimentStatusRegister::new(
            vec![
                status_event("S1", ExperimentStatus::Running, 120),
                status_event("S2", ExperimentStatus::Suspended, 110),
            ],
            &experiments,
        );
        assert_eq!(
            result,
            Err(DomainError::ExperimentStatusTimestampRegression)
        );
    }

    #[test]
    fn experiment_status_rejects_duplicate_event_ids() {
        let (_, experiments) = setup();
        let result = ExperimentStatusRegister::new(
            vec![
                status_event("S1", ExperimentStatus::Running, 110),
                status_event("S1", ExperimentStatus::Suspended, 120),
            ],
            &experiments,
        );
        assert_eq!(result, Err(DomainError::DuplicateExperimentStatusEventId));
    }

    #[test]
    fn experiment_progress_is_derived_across_all_units_and_steps() {
        let (protocols, experiments) = setup();
        let outcomes = vec![
            ProtocolStepOutcome::new(
                ProtocolStepExecutionId::parse("O1").unwrap(),
                ExperimentId::parse("EXP-LIFE").unwrap(),
                ExperimentalUnitId::parse("U-L1").unwrap(),
                1,
                ProtocolStepStatus::Completed,
                110,
                None,
                None,
            )
            .unwrap(),
            ProtocolStepOutcome::new(
                ProtocolStepExecutionId::parse("O2").unwrap(),
                ExperimentId::parse("EXP-LIFE").unwrap(),
                ExperimentalUnitId::parse("U-L1").unwrap(),
                2,
                ProtocolStepStatus::Skipped,
                120,
                None,
                None,
            )
            .unwrap(),
            ProtocolStepOutcome::new(
                ProtocolStepExecutionId::parse("O3").unwrap(),
                ExperimentId::parse("EXP-LIFE").unwrap(),
                ExperimentalUnitId::parse("U-L2").unwrap(),
                1,
                ProtocolStepStatus::Blocked,
                130,
                None,
                None,
            )
            .unwrap(),
        ];
        let executions =
            ProtocolExecutionRegister::new(outcomes, &experiments, &protocols).unwrap();
        let amendments = ProtocolStepOutcomeAmendmentRegister::new(vec![], &executions).unwrap();
        assert_eq!(
            executions.progress_for_experiment(
                &ExperimentId::parse("EXP-LIFE").unwrap(),
                &experiments,
                &protocols,
                &amendments
            ),
            Ok(ExperimentProgress {
                total_steps: 4,
                completed_steps: 1,
                skipped_steps: 1,
                blocked_steps: 1,
                pending_steps: 1,
            })
        );
    }

    #[test]
    fn experiment_progress_rejects_unknown_experiment() {
        let (protocols, experiments) = setup();
        let executions = ProtocolExecutionRegister::new(vec![], &experiments, &protocols).unwrap();
        let amendments = ProtocolStepOutcomeAmendmentRegister::new(vec![], &executions).unwrap();
        assert_eq!(
            executions.progress_for_experiment(
                &ExperimentId::parse("UNKNOWN").unwrap(),
                &experiments,
                &protocols,
                &amendments
            ),
            Err(DomainError::ExperimentNotFound)
        );
    }

    #[test]
    fn experiment_status_lookup_rejects_unknown_experiment() {
        let (_, experiments) = setup();
        let register = ExperimentStatusRegister::new(vec![], &experiments).unwrap();
        assert_eq!(
            register.status(&ExperimentId::parse("UNKNOWN").unwrap(), &experiments),
            Err(DomainError::ExperimentNotFound)
        );
    }
}

#[cfg(test)]
mod protocol_outcome_amendment_tests {
    use super::*;

    fn setup() -> (
        ProtocolRegister,
        ExperimentRegister,
        ProtocolExecutionRegister,
    ) {
        let protocol = ProtocolDefinition::new(
            ProtocolId::parse("PR-AMD").unwrap(),
            1,
            "Amendment protocol",
            vec![
                ProtocolStep::new(1, "Observe", "Record observation"),
                ProtocolStep::new(2, "Measure", "Record measurement"),
            ],
        )
        .unwrap();
        let protocols = ProtocolRegister::new(vec![protocol]).unwrap();
        let catalog = BiologicalCatalog::new(
            vec![Species {
                id: SpeciesId::parse("SP-AMD").unwrap(),
                scientific_name: "Pleurotus ostreatus".into(),
            }],
            vec![Strain {
                id: StrainId::parse("ST-AMD").unwrap(),
                species_id: SpeciesId::parse("SP-AMD").unwrap(),
                designation: "PO-A".into(),
            }],
        )
        .unwrap();
        let cultures = CultureRegister::new(
            catalog,
            vec![Material {
                id: MaterialId::parse("MAT-AMD").unwrap(),
                name: "Agar".into(),
                category: MaterialCategory::CultureMedium,
            }],
            vec![CultureRecord {
                id: CultureId::parse("CUL-AMD").unwrap(),
                strain_id: StrainId::parse("ST-AMD").unwrap(),
                material_id: MaterialId::parse("MAT-AMD").unwrap(),
                parent_id: None,
                generation: 0,
            }],
        )
        .unwrap();
        let samples = SampleRegister::new(vec![], &cultures).unwrap();
        let experiment = ExperimentRecord::new(
            ExperimentId::parse("EXP-AMD").unwrap(),
            "Amendment trial",
            ProtocolId::parse("PR-AMD").unwrap(),
            1,
            100,
            None,
            vec![ExperimentalUnit::new(
                ExperimentalUnitId::parse("UNIT-AMD").unwrap(),
                ObservationTarget::Culture(CultureId::parse("CUL-AMD").unwrap()),
                1,
            )],
        )
        .unwrap();
        let experiments =
            ExperimentRegister::new(vec![experiment], &protocols, &cultures, &samples).unwrap();
        let outcomes = ProtocolExecutionRegister::new(
            vec![
                ProtocolStepOutcome::new(
                    ProtocolStepExecutionId::parse("OUT-1").unwrap(),
                    ExperimentId::parse("EXP-AMD").unwrap(),
                    ExperimentalUnitId::parse("UNIT-AMD").unwrap(),
                    1,
                    ProtocolStepStatus::Completed,
                    110,
                    None,
                    None,
                )
                .unwrap(),
                ProtocolStepOutcome::new(
                    ProtocolStepExecutionId::parse("OUT-2").unwrap(),
                    ExperimentId::parse("EXP-AMD").unwrap(),
                    ExperimentalUnitId::parse("UNIT-AMD").unwrap(),
                    2,
                    ProtocolStepStatus::Blocked,
                    120,
                    None,
                    None,
                )
                .unwrap(),
            ],
            &experiments,
            &protocols,
        )
        .unwrap();
        (protocols, experiments, outcomes)
    }

    fn amendment(
        id: &str,
        outcome_id: &str,
        supersedes: Option<&str>,
        status: ProtocolStepStatus,
        at: i64,
        reason: &str,
    ) -> ProtocolStepOutcomeAmendment {
        ProtocolStepOutcomeAmendment::new(
            ProtocolStepOutcomeAmendmentId::parse(id).unwrap(),
            ProtocolStepExecutionId::parse(outcome_id).unwrap(),
            supersedes.map(|value| ProtocolStepOutcomeAmendmentId::parse(value).unwrap()),
            status,
            at,
            Some("reviewer".into()),
            reason,
        )
        .unwrap()
    }

    #[test]
    fn amendment_requires_a_nonblank_reason() {
        let result = ProtocolStepOutcomeAmendment::new(
            ProtocolStepOutcomeAmendmentId::parse("AMD-1").unwrap(),
            ProtocolStepExecutionId::parse("OUT-1").unwrap(),
            None,
            ProtocolStepStatus::Skipped,
            130,
            None,
            "  ",
        );
        assert_eq!(result, Err(DomainError::InvalidAmendmentReason));
    }

    #[test]
    fn amendment_register_rejects_unknown_original_outcome() {
        let (_, _, outcomes) = setup();
        let result = ProtocolStepOutcomeAmendmentRegister::new(
            vec![amendment(
                "AMD-1",
                "MISSING",
                None,
                ProtocolStepStatus::Skipped,
                130,
                "Transcription correction",
            )],
            &outcomes,
        );
        assert_eq!(result, Err(DomainError::AmendedOutcomeNotFound));
    }

    #[test]
    fn amendment_register_rejects_duplicate_amendment_ids() {
        let (_, _, outcomes) = setup();
        let result = ProtocolStepOutcomeAmendmentRegister::new(
            vec![
                amendment(
                    "AMD-1",
                    "OUT-1",
                    None,
                    ProtocolStepStatus::Skipped,
                    130,
                    "Correction A",
                ),
                amendment(
                    "AMD-1",
                    "OUT-1",
                    Some("AMD-1"),
                    ProtocolStepStatus::Blocked,
                    140,
                    "Correction B",
                ),
            ],
            &outcomes,
        );
        assert_eq!(result, Err(DomainError::DuplicateAmendmentId));
    }

    #[test]
    fn amendment_register_rejects_missing_superseded_amendment() {
        let (_, _, outcomes) = setup();
        let result = ProtocolStepOutcomeAmendmentRegister::new(
            vec![amendment(
                "AMD-2",
                "OUT-1",
                Some("MISSING"),
                ProtocolStepStatus::Blocked,
                140,
                "Correction",
            )],
            &outcomes,
        );
        assert_eq!(result, Err(DomainError::AmendmentParentNotFound));
    }

    #[test]
    fn amendment_register_rejects_two_competing_first_amendments() {
        let (_, _, outcomes) = setup();
        let result = ProtocolStepOutcomeAmendmentRegister::new(
            vec![
                amendment(
                    "AMD-1",
                    "OUT-1",
                    None,
                    ProtocolStepStatus::Skipped,
                    130,
                    "Correction A",
                ),
                amendment(
                    "AMD-2",
                    "OUT-1",
                    None,
                    ProtocolStepStatus::Blocked,
                    140,
                    "Correction B",
                ),
            ],
            &outcomes,
        );
        assert_eq!(result, Err(DomainError::AmendmentChainConflict));
    }

    #[test]
    fn amendment_chain_must_reference_the_same_original_outcome() {
        let (_, _, outcomes) = setup();
        let result = ProtocolStepOutcomeAmendmentRegister::new(
            vec![
                amendment(
                    "AMD-1",
                    "OUT-1",
                    None,
                    ProtocolStepStatus::Skipped,
                    130,
                    "First correction",
                ),
                amendment(
                    "AMD-2",
                    "OUT-2",
                    Some("AMD-1"),
                    ProtocolStepStatus::Completed,
                    140,
                    "Wrong chain",
                ),
            ],
            &outcomes,
        );
        assert_eq!(result, Err(DomainError::AmendmentChainMismatch));
    }

    #[test]
    fn amendment_chain_rejects_timestamp_regression() {
        let (_, _, outcomes) = setup();
        let result = ProtocolStepOutcomeAmendmentRegister::new(
            vec![
                amendment(
                    "AMD-1",
                    "OUT-1",
                    None,
                    ProtocolStepStatus::Skipped,
                    140,
                    "First correction",
                ),
                amendment(
                    "AMD-2",
                    "OUT-1",
                    Some("AMD-1"),
                    ProtocolStepStatus::Completed,
                    130,
                    "Second correction",
                ),
            ],
            &outcomes,
        );
        assert_eq!(result, Err(DomainError::AmendmentTimestampRegression));
    }

    #[test]
    fn latest_amendment_is_effective_without_erasing_original_outcome() {
        let (_, _, outcomes) = setup();
        let original = outcomes
            .outcomes()
            .iter()
            .find(|item| item.id().as_str() == "OUT-1")
            .unwrap();
        let amendments = ProtocolStepOutcomeAmendmentRegister::new(
            vec![
                amendment(
                    "AMD-1",
                    "OUT-1",
                    None,
                    ProtocolStepStatus::Skipped,
                    130,
                    "Corrected initial entry",
                ),
                amendment(
                    "AMD-2",
                    "OUT-1",
                    Some("AMD-1"),
                    ProtocolStepStatus::Blocked,
                    140,
                    "Review found the step blocked",
                ),
            ],
            &outcomes,
        )
        .unwrap();
        assert_eq!(original.status(), ProtocolStepStatus::Completed);
        assert_eq!(
            amendments.effective_status(original),
            ProtocolStepStatus::Blocked
        );
        assert_eq!(amendments.for_outcome(original.id()).len(), 2);
    }

    #[test]
    fn experiment_progress_uses_amended_effective_status() {
        let (protocols, experiments, outcomes) = setup();
        let amendments = ProtocolStepOutcomeAmendmentRegister::new(
            vec![amendment(
                "AMD-1",
                "OUT-1",
                None,
                ProtocolStepStatus::Skipped,
                130,
                "Corrected status",
            )],
            &outcomes,
        )
        .unwrap();
        assert_eq!(
            outcomes.progress_for_experiment(
                &ExperimentId::parse("EXP-AMD").unwrap(),
                &experiments,
                &protocols,
                &amendments
            ),
            Ok(ExperimentProgress {
                total_steps: 2,
                completed_steps: 0,
                skipped_steps: 1,
                blocked_steps: 1,
                pending_steps: 0
            })
        );
    }
}

#[cfg(test)]
mod experiment_evidence_link_tests {
    use super::*;

    fn setup() -> (ExperimentRegister, ObservationRegister, MeasurementRegister) {
        let protocol = ProtocolDefinition::new(
            ProtocolId::parse("PR-EV").unwrap(),
            1,
            "Evidence protocol",
            vec![ProtocolStep::new(1, "Observe", "Observe")],
        )
        .unwrap();
        let protocols = ProtocolRegister::new(vec![protocol]).unwrap();
        let catalog = BiologicalCatalog::new(
            vec![Species {
                id: SpeciesId::parse("SP-EV").unwrap(),
                scientific_name: "Pleurotus ostreatus".into(),
            }],
            vec![Strain {
                id: StrainId::parse("ST-EV").unwrap(),
                species_id: SpeciesId::parse("SP-EV").unwrap(),
                designation: "PO-EV".into(),
            }],
        )
        .unwrap();
        let cultures = CultureRegister::new(
            catalog,
            vec![Material {
                id: MaterialId::parse("MAT-EV").unwrap(),
                name: "Agar".into(),
                category: MaterialCategory::CultureMedium,
            }],
            vec![
                CultureRecord {
                    id: CultureId::parse("CUL-EV1").unwrap(),
                    strain_id: StrainId::parse("ST-EV").unwrap(),
                    material_id: MaterialId::parse("MAT-EV").unwrap(),
                    parent_id: None,
                    generation: 0,
                },
                CultureRecord {
                    id: CultureId::parse("CUL-EV2").unwrap(),
                    strain_id: StrainId::parse("ST-EV").unwrap(),
                    material_id: MaterialId::parse("MAT-EV").unwrap(),
                    parent_id: None,
                    generation: 0,
                },
            ],
        )
        .unwrap();
        let samples = SampleRegister::new(vec![], &cultures).unwrap();
        let experiment = ExperimentRecord::new(
            ExperimentId::parse("EXP-EV").unwrap(),
            "Evidence experiment",
            ProtocolId::parse("PR-EV").unwrap(),
            1,
            100,
            None,
            vec![ExperimentalUnit::new(
                ExperimentalUnitId::parse("UNIT-EV").unwrap(),
                ObservationTarget::Culture(CultureId::parse("CUL-EV1").unwrap()),
                1,
            )],
        )
        .unwrap();
        let experiments =
            ExperimentRegister::new(vec![experiment], &protocols, &cultures, &samples).unwrap();
        let observations = ObservationRegister::new(
            vec![
                ObservationRecord::new(
                    ObservationId::parse("OBS-EV").unwrap(),
                    ObservationTarget::Culture(CultureId::parse("CUL-EV1").unwrap()),
                    ObservationKind::Morphology,
                    "Rhizomorphic",
                    110,
                    None,
                )
                .unwrap(),
                ObservationRecord::new(
                    ObservationId::parse("OBS-OTHER").unwrap(),
                    ObservationTarget::Culture(CultureId::parse("CUL-EV2").unwrap()),
                    ObservationKind::Color,
                    "White",
                    110,
                    None,
                )
                .unwrap(),
            ],
            &cultures,
            &samples,
        )
        .unwrap();
        let measurements = MeasurementRegister::new(
            vec![MeasurementRecord::new(
                MeasurementId::parse("MEA-EV").unwrap(),
                ObservationTarget::Culture(CultureId::parse("CUL-EV1").unwrap()),
                "temperature",
                24.0,
                "C",
                115,
                None,
                None,
            )
            .unwrap()],
            &cultures,
            &samples,
        )
        .unwrap();
        (experiments, observations, measurements)
    }

    #[test]
    fn experiment_evidence_links_accept_matching_observations_and_measurements() {
        let (experiments, observations, measurements) = setup();
        let links = ExperimentEvidenceLinkRegister::new(
            vec![
                ExperimentEvidenceLink::observation(
                    ExperimentId::parse("EXP-EV").unwrap(),
                    ExperimentalUnitId::parse("UNIT-EV").unwrap(),
                    ObservationId::parse("OBS-EV").unwrap(),
                ),
                ExperimentEvidenceLink::measurement(
                    ExperimentId::parse("EXP-EV").unwrap(),
                    ExperimentalUnitId::parse("UNIT-EV").unwrap(),
                    MeasurementId::parse("MEA-EV").unwrap(),
                ),
            ],
            &experiments,
            &observations,
            &measurements,
        )
        .unwrap();
        assert_eq!(links.links().len(), 2);
        assert_eq!(
            links
                .for_unit(
                    &ExperimentId::parse("EXP-EV").unwrap(),
                    &ExperimentalUnitId::parse("UNIT-EV").unwrap()
                )
                .len(),
            2
        );
    }

    #[test]
    fn experiment_evidence_links_reject_evidence_from_another_biological_target() {
        let (experiments, observations, measurements) = setup();
        let result = ExperimentEvidenceLinkRegister::new(
            vec![ExperimentEvidenceLink::observation(
                ExperimentId::parse("EXP-EV").unwrap(),
                ExperimentalUnitId::parse("UNIT-EV").unwrap(),
                ObservationId::parse("OBS-OTHER").unwrap(),
            )],
            &experiments,
            &observations,
            &measurements,
        );
        assert_eq!(result, Err(DomainError::ExperimentEvidenceTargetMismatch));
    }

    #[test]
    fn experiment_evidence_links_reject_unknown_experimental_unit() {
        let (experiments, observations, measurements) = setup();
        let result = ExperimentEvidenceLinkRegister::new(
            vec![ExperimentEvidenceLink::observation(
                ExperimentId::parse("EXP-EV").unwrap(),
                ExperimentalUnitId::parse("MISSING").unwrap(),
                ObservationId::parse("OBS-EV").unwrap(),
            )],
            &experiments,
            &observations,
            &measurements,
        );
        assert_eq!(result, Err(DomainError::ExperimentalUnitNotFound));
    }

    #[test]
    fn experiment_evidence_links_reject_duplicate_pairs() {
        let (experiments, observations, measurements) = setup();
        let link = ExperimentEvidenceLink::observation(
            ExperimentId::parse("EXP-EV").unwrap(),
            ExperimentalUnitId::parse("UNIT-EV").unwrap(),
            ObservationId::parse("OBS-EV").unwrap(),
        );
        let result = ExperimentEvidenceLinkRegister::new(
            vec![link.clone(), link],
            &experiments,
            &observations,
            &measurements,
        );
        assert_eq!(result, Err(DomainError::DuplicateExperimentEvidenceLink));
    }
    #[test]
    fn experiment_evidence_links_reject_unknown_observation() {
        let (experiments, observations, measurements) = setup();
        let result = ExperimentEvidenceLinkRegister::new(
            vec![ExperimentEvidenceLink::observation(
                ExperimentId::parse("EXP-EV").unwrap(),
                ExperimentalUnitId::parse("UNIT-EV").unwrap(),
                ObservationId::parse("MISSING").unwrap(),
            )],
            &experiments,
            &observations,
            &measurements,
        );
        assert_eq!(
            result,
            Err(DomainError::LinkedObservationNotFound(
                ObservationId::parse("MISSING").unwrap()
            ))
        );
    }

    #[test]
    fn experiment_evidence_links_reject_unknown_experiment() {
        let (experiments, observations, measurements) = setup();
        let result = ExperimentEvidenceLinkRegister::new(
            vec![ExperimentEvidenceLink::observation(
                ExperimentId::parse("MISSING").unwrap(),
                ExperimentalUnitId::parse("UNIT-EV").unwrap(),
                ObservationId::parse("OBS-EV").unwrap(),
            )],
            &experiments,
            &observations,
            &measurements,
        );
        assert_eq!(result, Err(DomainError::ExperimentNotFound));
    }

    fn execution_setup() -> (
        ProtocolExecutionRegister,
        ProtocolRegister,
        ExperimentRegister,
    ) {
        let protocol = ProtocolDefinition::new(
            ProtocolId::parse("PR-EV").unwrap(),
            1,
            "Evidence protocol",
            vec![ProtocolStep::new(1, "Observe", "Observe")],
        )
        .unwrap();
        let protocols = ProtocolRegister::new(vec![protocol]).unwrap();
        let (experiments, _, _) = setup();
        let outcomes = ProtocolExecutionRegister::new(
            vec![ProtocolStepOutcome::new(
                ProtocolStepExecutionId::parse("OUT-EV").unwrap(),
                ExperimentId::parse("EXP-EV").unwrap(),
                ExperimentalUnitId::parse("UNIT-EV").unwrap(),
                1,
                ProtocolStepStatus::Completed,
                120,
                None,
                None,
            )
            .unwrap()],
            &experiments,
            &protocols,
        )
        .unwrap();
        (outcomes, protocols, experiments)
    }

    #[test]
    fn execution_evidence_links_accept_matching_observation_and_measurement() {
        let (outcomes, _, experiments) = execution_setup();
        let (_, observations, measurements) = setup();
        let links = ExecutionEvidenceLinkRegister::new(
            vec![
                ExecutionEvidenceLink::observation(
                    ProtocolStepExecutionId::parse("OUT-EV").unwrap(),
                    ObservationId::parse("OBS-EV").unwrap(),
                ),
                ExecutionEvidenceLink::measurement(
                    ProtocolStepExecutionId::parse("OUT-EV").unwrap(),
                    MeasurementId::parse("MEA-EV").unwrap(),
                ),
            ],
            &outcomes,
            &experiments,
            &observations,
            &measurements,
        )
        .unwrap();
        assert_eq!(links.links().len(), 2);
        assert_eq!(
            links
                .for_outcome(&ProtocolStepExecutionId::parse("OUT-EV").unwrap())
                .len(),
            2
        );
    }

    #[test]
    fn execution_evidence_links_reject_evidence_for_another_biological_target() {
        let (outcomes, _, experiments) = execution_setup();
        let (_, observations, measurements) = setup();
        let result = ExecutionEvidenceLinkRegister::new(
            vec![ExecutionEvidenceLink::observation(
                ProtocolStepExecutionId::parse("OUT-EV").unwrap(),
                ObservationId::parse("OBS-OTHER").unwrap(),
            )],
            &outcomes,
            &experiments,
            &observations,
            &measurements,
        );
        assert_eq!(result, Err(DomainError::ExecutionEvidenceTargetMismatch));
    }

    #[test]
    fn execution_evidence_links_reject_unknown_outcomes() {
        let (outcomes, _, experiments) = execution_setup();
        let (_, observations, measurements) = setup();
        let result = ExecutionEvidenceLinkRegister::new(
            vec![ExecutionEvidenceLink::observation(
                ProtocolStepExecutionId::parse("MISSING").unwrap(),
                ObservationId::parse("OBS-EV").unwrap(),
            )],
            &outcomes,
            &experiments,
            &observations,
            &measurements,
        );
        assert_eq!(result, Err(DomainError::ExecutionOutcomeNotFound));
    }

    #[test]
    fn execution_evidence_links_reject_unknown_measurements() {
        let (outcomes, _, experiments) = execution_setup();
        let (_, observations, measurements) = setup();
        let missing = MeasurementId::parse("MISSING").unwrap();
        let result = ExecutionEvidenceLinkRegister::new(
            vec![ExecutionEvidenceLink::measurement(
                ProtocolStepExecutionId::parse("OUT-EV").unwrap(),
                missing.clone(),
            )],
            &outcomes,
            &experiments,
            &observations,
            &measurements,
        );
        assert_eq!(result, Err(DomainError::LinkedMeasurementNotFound(missing)));
    }

    #[test]
    fn execution_evidence_links_can_be_queried_back_from_evidence() {
        let (outcomes, _, experiments) = execution_setup();
        let (_, observations, measurements) = setup();
        let links = ExecutionEvidenceLinkRegister::new(
            vec![
                ExecutionEvidenceLink::observation(
                    ProtocolStepExecutionId::parse("OUT-EV").unwrap(),
                    ObservationId::parse("OBS-EV").unwrap(),
                ),
                ExecutionEvidenceLink::measurement(
                    ProtocolStepExecutionId::parse("OUT-EV").unwrap(),
                    MeasurementId::parse("MEA-EV").unwrap(),
                ),
            ],
            &outcomes,
            &experiments,
            &observations,
            &measurements,
        )
        .unwrap();
        assert_eq!(
            links
                .for_evidence(&ExperimentEvidence::Observation(
                    ObservationId::parse("OBS-EV").unwrap()
                ))
                .len(),
            1
        );
        assert_eq!(
            links
                .for_evidence(&ExperimentEvidence::Measurement(
                    MeasurementId::parse("MEA-EV").unwrap()
                ))
                .len(),
            1
        );
        assert!(links
            .for_evidence(&ExperimentEvidence::Observation(
                ObservationId::parse("UNKNOWN").unwrap()
            ))
            .is_empty());
    }

    #[test]
    fn execution_evidence_links_reject_duplicate_pairs() {
        let (outcomes, _, experiments) = execution_setup();
        let (_, observations, measurements) = setup();
        let link = ExecutionEvidenceLink::observation(
            ProtocolStepExecutionId::parse("OUT-EV").unwrap(),
            ObservationId::parse("OBS-EV").unwrap(),
        );
        let result = ExecutionEvidenceLinkRegister::new(
            vec![link.clone(), link],
            &outcomes,
            &experiments,
            &observations,
            &measurements,
        );
        assert_eq!(result, Err(DomainError::DuplicateExecutionEvidenceLink));
    }
}

#[cfg(test)]
mod experiment_origin_link_tests {
    use super::*;

    fn setup() -> (ExperimentRegister, EventLog, SampleRegister) {
        let catalog = BiologicalCatalog::new(
            vec![Species {
                id: SpeciesId::parse("SP-OR").unwrap(),
                scientific_name: "Pleurotus ostreatus".into(),
            }],
            vec![Strain {
                id: StrainId::parse("ST-OR").unwrap(),
                species_id: SpeciesId::parse("SP-OR").unwrap(),
                designation: "PO-OR".into(),
            }],
        )
        .unwrap();
        let cultures = CultureRegister::new(
            catalog,
            vec![Material {
                id: MaterialId::parse("MAT-OR").unwrap(),
                name: "Agar".into(),
                category: MaterialCategory::CultureMedium,
            }],
            vec![
                CultureRecord {
                    id: CultureId::parse("CUL-OR1").unwrap(),
                    strain_id: StrainId::parse("ST-OR").unwrap(),
                    material_id: MaterialId::parse("MAT-OR").unwrap(),
                    parent_id: None,
                    generation: 0,
                },
                CultureRecord {
                    id: CultureId::parse("CUL-OR2").unwrap(),
                    strain_id: StrainId::parse("ST-OR").unwrap(),
                    material_id: MaterialId::parse("MAT-OR").unwrap(),
                    parent_id: None,
                    generation: 0,
                },
            ],
        )
        .unwrap();
        let samples = SampleRegister::new(
            vec![SampleRecord::new(
                SampleId::parse("S-OR").unwrap(),
                CultureId::parse("CUL-OR1").unwrap(),
                None,
                100,
            )],
            &cultures,
        )
        .unwrap();
        let events = EventLog::new(
            vec![
                CultureEvent::new(
                    EventId::parse("E-OR1").unwrap(),
                    CultureId::parse("CUL-OR1").unwrap(),
                    CultureEventKind::SampleCollected,
                    100,
                    None,
                )
                .unwrap(),
                CultureEvent::new(
                    EventId::parse("E-OR2").unwrap(),
                    CultureId::parse("CUL-OR2").unwrap(),
                    CultureEventKind::Created,
                    100,
                    None,
                )
                .unwrap(),
            ],
            &cultures,
        )
        .unwrap();
        let protocols = ProtocolRegister::new(vec![ProtocolDefinition::new(
            ProtocolId::parse("PR-OR").unwrap(),
            1,
            "Origin protocol",
            vec![ProtocolStep::new(1, "Inspect", "Inspect")],
        )
        .unwrap()])
        .unwrap();
        let experiment = ExperimentRecord::new(
            ExperimentId::parse("EXP-OR").unwrap(),
            "Origin experiment",
            ProtocolId::parse("PR-OR").unwrap(),
            1,
            100,
            None,
            vec![
                ExperimentalUnit::new(
                    ExperimentalUnitId::parse("U-OR-C").unwrap(),
                    ObservationTarget::Culture(CultureId::parse("CUL-OR1").unwrap()),
                    1,
                ),
                ExperimentalUnit::new(
                    ExperimentalUnitId::parse("U-OR-S").unwrap(),
                    ObservationTarget::Sample(SampleId::parse("S-OR").unwrap()),
                    1,
                ),
            ],
        )
        .unwrap();
        let experiments =
            ExperimentRegister::new(vec![experiment], &protocols, &cultures, &samples).unwrap();
        (experiments, events, samples)
    }

    #[test]
    fn experiment_origin_links_accept_matching_culture_and_sample_targets() {
        let (experiments, events, samples) = setup();
        let links = ExperimentOriginLinkRegister::new(
            vec![
                ExperimentOriginLink::new(
                    ExperimentId::parse("EXP-OR").unwrap(),
                    ExperimentalUnitId::parse("U-OR-C").unwrap(),
                    EventId::parse("E-OR1").unwrap(),
                ),
                ExperimentOriginLink::new(
                    ExperimentId::parse("EXP-OR").unwrap(),
                    ExperimentalUnitId::parse("U-OR-S").unwrap(),
                    EventId::parse("E-OR1").unwrap(),
                ),
            ],
            &experiments,
            &events,
            &samples,
        )
        .unwrap();
        assert_eq!(links.links().len(), 2);
        assert_eq!(links.for_event(&EventId::parse("E-OR1").unwrap()).len(), 2);
    }

    #[test]
    fn experiment_origin_links_reject_event_from_another_culture() {
        let (experiments, events, samples) = setup();
        let result = ExperimentOriginLinkRegister::new(
            vec![ExperimentOriginLink::new(
                ExperimentId::parse("EXP-OR").unwrap(),
                ExperimentalUnitId::parse("U-OR-C").unwrap(),
                EventId::parse("E-OR2").unwrap(),
            )],
            &experiments,
            &events,
            &samples,
        );
        assert_eq!(result, Err(DomainError::ExperimentOriginTargetMismatch));
    }

    #[test]
    fn experiment_origin_links_reject_unknown_event() {
        let (experiments, events, samples) = setup();
        let result = ExperimentOriginLinkRegister::new(
            vec![ExperimentOriginLink::new(
                ExperimentId::parse("EXP-OR").unwrap(),
                ExperimentalUnitId::parse("U-OR-C").unwrap(),
                EventId::parse("MISSING").unwrap(),
            )],
            &experiments,
            &events,
            &samples,
        );
        assert_eq!(
            result,
            Err(DomainError::LinkedEventNotFound(
                EventId::parse("MISSING").unwrap()
            ))
        );
    }

    #[test]
    fn experiment_origin_links_reject_unknown_experiment_or_unit() {
        let (experiments, events, samples) = setup();
        let missing_experiment = ExperimentOriginLinkRegister::new(
            vec![ExperimentOriginLink::new(
                ExperimentId::parse("MISSING").unwrap(),
                ExperimentalUnitId::parse("U-OR-C").unwrap(),
                EventId::parse("E-OR1").unwrap(),
            )],
            &experiments,
            &events,
            &samples,
        );
        assert_eq!(missing_experiment, Err(DomainError::ExperimentNotFound));
        let missing_unit = ExperimentOriginLinkRegister::new(
            vec![ExperimentOriginLink::new(
                ExperimentId::parse("EXP-OR").unwrap(),
                ExperimentalUnitId::parse("MISSING").unwrap(),
                EventId::parse("E-OR1").unwrap(),
            )],
            &experiments,
            &events,
            &samples,
        );
        assert_eq!(missing_unit, Err(DomainError::ExperimentalUnitNotFound));
    }

    #[test]
    fn experiment_origin_links_reject_duplicate_pairs() {
        let (experiments, events, samples) = setup();
        let link = ExperimentOriginLink::new(
            ExperimentId::parse("EXP-OR").unwrap(),
            ExperimentalUnitId::parse("U-OR-C").unwrap(),
            EventId::parse("E-OR1").unwrap(),
        );
        let result = ExperimentOriginLinkRegister::new(
            vec![link.clone(), link],
            &experiments,
            &events,
            &samples,
        );
        assert_eq!(result, Err(DomainError::DuplicateExperimentOriginLink));
    }
}

#[cfg(test)]
mod material_lot_tests {
    use super::*;

    fn setup() -> CultureRegister {
        let catalog = BiologicalCatalog::new(
            vec![Species {
                id: SpeciesId::parse("SP-LOT").unwrap(),
                scientific_name: "Pleurotus ostreatus".into(),
            }],
            vec![Strain {
                id: StrainId::parse("ST-LOT").unwrap(),
                species_id: SpeciesId::parse("SP-LOT").unwrap(),
                designation: "PO-LOT".into(),
            }],
        )
        .unwrap();
        CultureRegister::new(
            catalog,
            vec![
                Material {
                    id: MaterialId::parse("MAT-LOT-A").unwrap(),
                    name: "Agar medium".into(),
                    category: MaterialCategory::CultureMedium,
                },
                Material {
                    id: MaterialId::parse("MAT-LOT-B").unwrap(),
                    name: "Grain substrate".into(),
                    category: MaterialCategory::Substrate,
                },
            ],
            vec![
                CultureRecord {
                    id: CultureId::parse("CUL-LOT-A").unwrap(),
                    strain_id: StrainId::parse("ST-LOT").unwrap(),
                    material_id: MaterialId::parse("MAT-LOT-A").unwrap(),
                    parent_id: None,
                    generation: 0,
                },
                CultureRecord {
                    id: CultureId::parse("CUL-LOT-B").unwrap(),
                    strain_id: StrainId::parse("ST-LOT").unwrap(),
                    material_id: MaterialId::parse("MAT-LOT-B").unwrap(),
                    parent_id: None,
                    generation: 0,
                },
            ],
        )
        .unwrap()
    }

    fn lot(
        id: &str,
        material: &str,
        code: &str,
        received: i64,
        expiry: Option<i64>,
        quantity: f64,
        unit: &str,
    ) -> MaterialLot {
        MaterialLot::new(
            MaterialLotId::parse(id).unwrap(),
            MaterialId::parse(material).unwrap(),
            code,
            received,
            expiry,
            quantity,
            unit,
        )
        .unwrap()
    }

    #[test]
    fn material_lots_preserve_supplier_batch_and_inventory_metadata() {
        let cultures = setup();
        let lots = MaterialLotRegister::new(
            vec![lot(
                "LOT-1",
                "MAT-LOT-A",
                "SUP-2026-001",
                100,
                Some(500),
                2.5,
                "kg",
            )],
            &cultures,
        )
        .unwrap();
        let found = lots.lot(&MaterialLotId::parse("LOT-1").unwrap()).unwrap();
        assert_eq!(found.lot_code(), "SUP-2026-001");
        assert_eq!(found.quantity(), 2.5);
        assert_eq!(found.unit_code(), "kg");
        assert_eq!(found.expires_at(), Some(500));
    }

    #[test]
    fn material_lots_reject_nonpositive_or_nonfinite_quantities() {
        assert_eq!(
            MaterialLot::new(
                MaterialLotId::parse("L").unwrap(),
                MaterialId::parse("M").unwrap(),
                "B",
                1,
                None,
                0.0,
                "kg"
            ),
            Err(DomainError::InvalidMaterialLotQuantity)
        );
        assert_eq!(
            MaterialLot::new(
                MaterialLotId::parse("L").unwrap(),
                MaterialId::parse("M").unwrap(),
                "B",
                1,
                None,
                f64::INFINITY,
                "kg"
            ),
            Err(DomainError::InvalidMaterialLotQuantity)
        );
    }

    #[test]
    fn material_lots_reject_blank_lot_codes_and_units() {
        assert_eq!(
            MaterialLot::new(
                MaterialLotId::parse("L").unwrap(),
                MaterialId::parse("M").unwrap(),
                "  ",
                1,
                None,
                1.0,
                "kg"
            ),
            Err(DomainError::InvalidMaterialLotCode)
        );
        assert_eq!(
            MaterialLot::new(
                MaterialLotId::parse("L").unwrap(),
                MaterialId::parse("M").unwrap(),
                "B",
                1,
                None,
                1.0,
                " "
            ),
            Err(DomainError::InvalidMaterialLotUnit)
        );
    }

    #[test]
    fn material_lots_reject_expiry_before_receipt() {
        assert_eq!(
            MaterialLot::new(
                MaterialLotId::parse("L").unwrap(),
                MaterialId::parse("M").unwrap(),
                "B",
                10,
                Some(9),
                1.0,
                "kg"
            ),
            Err(DomainError::MaterialLotExpiryBeforeReceipt)
        );
    }

    #[test]
    fn material_lot_register_rejects_unknown_material_and_duplicate_ids() {
        let cultures = setup();
        let unknown = MaterialLotRegister::new(
            vec![lot("LOT-1", "MISSING", "B", 1, None, 1.0, "kg")],
            &cultures,
        );
        assert_eq!(unknown, Err(DomainError::MaterialNotFound));
        let duplicate = MaterialLotRegister::new(
            vec![
                lot("LOT-1", "MAT-LOT-A", "A", 1, None, 1.0, "kg"),
                lot("LOT-1", "MAT-LOT-A", "B", 1, None, 1.0, "kg"),
            ],
            &cultures,
        );
        assert_eq!(duplicate, Err(DomainError::DuplicateMaterialLotId));
    }

    #[test]
    fn culture_material_lot_links_require_the_same_material_definition() {
        let cultures = setup();
        let lots = MaterialLotRegister::new(
            vec![lot("LOT-A", "MAT-LOT-A", "A", 1, None, 1.0, "kg")],
            &cultures,
        )
        .unwrap();
        let result = CultureMaterialLotLinkRegister::new(
            vec![CultureMaterialLotLink::new(
                CultureId::parse("CUL-LOT-B").unwrap(),
                MaterialLotId::parse("LOT-A").unwrap(),
            )],
            &cultures,
            &lots,
        );
        assert_eq!(result, Err(DomainError::CultureMaterialLotMismatch));
    }

    #[test]
    fn culture_material_lot_links_reject_missing_references_and_duplicates() {
        let cultures = setup();
        let lots = MaterialLotRegister::new(
            vec![lot("LOT-A", "MAT-LOT-A", "A", 1, None, 1.0, "kg")],
            &cultures,
        )
        .unwrap();
        let missing = CultureMaterialLotLinkRegister::new(
            vec![CultureMaterialLotLink::new(
                CultureId::parse("MISSING").unwrap(),
                MaterialLotId::parse("LOT-A").unwrap(),
            )],
            &cultures,
            &lots,
        );
        assert_eq!(missing, Err(DomainError::CultureNotFound));
        let link = CultureMaterialLotLink::new(
            CultureId::parse("CUL-LOT-A").unwrap(),
            MaterialLotId::parse("LOT-A").unwrap(),
        );
        let duplicate =
            CultureMaterialLotLinkRegister::new(vec![link.clone(), link], &cultures, &lots);
        assert_eq!(duplicate, Err(DomainError::DuplicateCultureMaterialLotLink));
    }
}

#[cfg(test)]
mod stock_movement_tests {
    use super::*;

    fn setup() -> (MaterialLotRegister, CultureRegister) {
        let catalog = BiologicalCatalog::new(
            vec![Species {
                id: SpeciesId::parse("SP-STK").unwrap(),
                scientific_name: "Pleurotus ostreatus".into(),
            }],
            vec![Strain {
                id: StrainId::parse("ST-STK").unwrap(),
                species_id: SpeciesId::parse("SP-STK").unwrap(),
                designation: "PO-STK".into(),
            }],
        )
        .unwrap();
        let cultures = CultureRegister::new(
            catalog,
            vec![Material {
                id: MaterialId::parse("MAT-STK").unwrap(),
                name: "Agar".into(),
                category: MaterialCategory::CultureMedium,
            }],
            vec![CultureRecord {
                id: CultureId::parse("CUL-STK").unwrap(),
                strain_id: StrainId::parse("ST-STK").unwrap(),
                material_id: MaterialId::parse("MAT-STK").unwrap(),
                parent_id: None,
                generation: 0,
            }],
        )
        .unwrap();
        let lots = MaterialLotRegister::new(
            vec![MaterialLot::new(
                MaterialLotId::parse("LOT-STK").unwrap(),
                MaterialId::parse("MAT-STK").unwrap(),
                "SUP-1",
                100,
                None,
                10.0,
                "kg",
            )
            .unwrap()],
            &cultures,
        )
        .unwrap();
        (lots, cultures)
    }

    fn movement(id: &str, kind: StockMovementKind, delta: f64, at: i64) -> StockMovement {
        StockMovement::new(
            StockMovementId::parse(id).unwrap(),
            MaterialLotId::parse("LOT-STK").unwrap(),
            kind,
            delta,
            at,
            if kind == StockMovementKind::Adjustment {
                Some("Inventory count correction".to_owned())
            } else {
                None
            },
        )
        .unwrap()
    }

    #[test]
    fn stock_ledger_derives_balance_from_receipt_and_movements() {
        let (lots, _) = setup();
        let ledger = StockLedger::new(
            vec![
                movement("M1", StockMovementKind::Consumed, -2.0, 110),
                movement("M2", StockMovementKind::Lost, -1.0, 120),
                movement("M3", StockMovementKind::Adjustment, 0.5, 130),
            ],
            &lots,
        )
        .unwrap();
        let balance = ledger
            .balance(&MaterialLotId::parse("LOT-STK").unwrap(), &lots)
            .unwrap();
        assert!((balance - 7.5).abs() < f64::EPSILON);
    }

    #[test]
    fn stock_ledger_sorts_movements_chronologically_before_validating_balance() {
        let (lots, _) = setup();
        let ledger = StockLedger::new(
            vec![
                movement("LATE", StockMovementKind::Consumed, -3.0, 120),
                movement("EARLY", StockMovementKind::Consumed, -2.0, 110),
            ],
            &lots,
        )
        .unwrap();
        assert_eq!(
            ledger
                .movements_for_lot(&MaterialLotId::parse("LOT-STK").unwrap())
                .iter()
                .map(|m| m.id().as_str())
                .collect::<Vec<_>>(),
            vec!["EARLY", "LATE"]
        );
    }

    #[test]
    fn stock_ledger_rejects_negative_balance_at_any_point_in_time() {
        let (lots, _) = setup();
        let result = StockLedger::new(
            vec![movement("M1", StockMovementKind::Consumed, -11.0, 110)],
            &lots,
        );
        assert_eq!(result, Err(DomainError::StockBalanceWouldBecomeNegative));
    }

    #[test]
    fn stock_ledger_rejects_movement_before_lot_receipt() {
        let (lots, _) = setup();
        let result = StockLedger::new(
            vec![movement("M1", StockMovementKind::Consumed, -1.0, 99)],
            &lots,
        );
        assert_eq!(result, Err(DomainError::StockMovementBeforeReceipt));
    }

    #[test]
    fn stock_movement_validates_sign_reason_and_finite_delta() {
        let lot = MaterialLotId::parse("LOT-STK").unwrap();
        assert_eq!(
            StockMovement::new(
                StockMovementId::parse("A").unwrap(),
                lot.clone(),
                StockMovementKind::Consumed,
                1.0,
                110,
                None
            ),
            Err(DomainError::InvalidStockMovementDelta)
        );
        assert_eq!(
            StockMovement::new(
                StockMovementId::parse("B").unwrap(),
                lot.clone(),
                StockMovementKind::Adjustment,
                0.0,
                110,
                Some("correction".into())
            ),
            Err(DomainError::InvalidStockMovementDelta)
        );
        assert_eq!(
            StockMovement::new(
                StockMovementId::parse("C").unwrap(),
                lot.clone(),
                StockMovementKind::Adjustment,
                f64::NAN,
                110,
                Some("correction".into())
            ),
            Err(DomainError::InvalidStockMovementDelta)
        );
        assert_eq!(
            StockMovement::new(
                StockMovementId::parse("D").unwrap(),
                lot,
                StockMovementKind::Adjustment,
                1.0,
                110,
                Some(" ".into())
            ),
            Err(DomainError::InvalidStockMovementReason)
        );
    }

    #[test]
    fn stock_ledger_rejects_unknown_lots_and_duplicate_movement_ids() {
        let (lots, _) = setup();
        let missing = StockLedger::new(
            vec![StockMovement::new(
                StockMovementId::parse("M").unwrap(),
                MaterialLotId::parse("MISSING").unwrap(),
                StockMovementKind::Consumed,
                -1.0,
                110,
                None,
            )
            .unwrap()],
            &lots,
        );
        assert_eq!(
            missing,
            Err(DomainError::LinkedMaterialLotNotFound(
                MaterialLotId::parse("MISSING").unwrap()
            ))
        );
        let duplicate = StockLedger::new(
            vec![
                movement("DUP", StockMovementKind::Consumed, -1.0, 110),
                movement("DUP", StockMovementKind::Lost, -1.0, 120),
            ],
            &lots,
        );
        assert_eq!(duplicate, Err(DomainError::DuplicateStockMovementId));
    }

    #[test]
    fn stock_ledger_returns_lot_movements_in_stable_time_order() {
        let (lots, _) = setup();
        let ledger = StockLedger::new(
            vec![
                movement("A", StockMovementKind::Consumed, -1.0, 110),
                movement("B", StockMovementKind::Lost, -1.0, 110),
            ],
            &lots,
        )
        .unwrap();
        assert_eq!(
            ledger
                .movements_for_lot(&MaterialLotId::parse("LOT-STK").unwrap())
                .iter()
                .map(|m| m.id().as_str())
                .collect::<Vec<_>>(),
            vec!["A", "B"]
        );
    }
}

#[cfg(test)]
mod stock_reservation_tests {
    use super::*;

    fn setup() -> (MaterialLotRegister, CultureRegister, StockLedger) {
        let catalog = BiologicalCatalog::new(
            vec![Species {
                id: SpeciesId::parse("SP-RES").unwrap(),
                scientific_name: "Pleurotus ostreatus".into(),
            }],
            vec![Strain {
                id: StrainId::parse("ST-RES").unwrap(),
                species_id: SpeciesId::parse("SP-RES").unwrap(),
                designation: "PO-RES".into(),
            }],
        )
        .unwrap();
        let cultures = CultureRegister::new(
            catalog,
            vec![Material {
                id: MaterialId::parse("MAT-RES").unwrap(),
                name: "Grain".into(),
                category: MaterialCategory::Spawn,
            }],
            vec![CultureRecord {
                id: CultureId::parse("CUL-RES").unwrap(),
                strain_id: StrainId::parse("ST-RES").unwrap(),
                material_id: MaterialId::parse("MAT-RES").unwrap(),
                parent_id: None,
                generation: 0,
            }],
        )
        .unwrap();
        let lots = MaterialLotRegister::new(
            vec![
                MaterialLot::new(
                    MaterialLotId::parse("LOT-RES").unwrap(),
                    MaterialId::parse("MAT-RES").unwrap(),
                    "SUP-RES",
                    100,
                    None,
                    10.0,
                    "kg",
                )
                .unwrap(),
                MaterialLot::new(
                    MaterialLotId::parse("LOT-RES-2").unwrap(),
                    MaterialId::parse("MAT-RES").unwrap(),
                    "SUP-RES-2",
                    100,
                    None,
                    5.0,
                    "kg",
                )
                .unwrap(),
            ],
            &cultures,
        )
        .unwrap();
        let stock = StockLedger::new(
            vec![StockMovement::new(
                StockMovementId::parse("OUT-RES").unwrap(),
                MaterialLotId::parse("LOT-RES").unwrap(),
                StockMovementKind::Consumed,
                -2.0,
                150,
                None,
            )
            .unwrap()],
            &lots,
        )
        .unwrap();
        (lots, cultures, stock)
    }

    fn reservation_event(
        id: &str,
        reservation: &str,
        kind: StockReservationEventKind,
        qty: f64,
        at: i64,
    ) -> StockReservationEvent {
        StockReservationEvent::new(
            StockReservationEventId::parse(id).unwrap(),
            StockReservationId::parse(reservation).unwrap(),
            MaterialLotId::parse("LOT-RES").unwrap(),
            kind,
            qty,
            at,
        )
        .unwrap()
    }

    #[test]
    fn reservations_reduce_available_stock_without_changing_on_hand_balance() {
        let (lots, _, stock) = setup();
        let register = StockReservationRegister::new(
            vec![reservation_event(
                "EV1",
                "RES1",
                StockReservationEventKind::Reserved,
                3.0,
                120,
            )],
            &lots,
            &stock,
        )
        .unwrap();
        let lot = MaterialLotId::parse("LOT-RES").unwrap();
        assert!((register.reserved_quantity(&lot) - 3.0).abs() < f64::EPSILON);
        assert!(
            (register.available_quantity(&lot, &lots, &stock).unwrap() - 5.0).abs() < f64::EPSILON
        );
        assert!((stock.balance(&lot, &lots).unwrap() - 8.0).abs() < f64::EPSILON);
    }

    #[test]
    fn reservations_can_be_released_and_then_reserved_again() {
        let (lots, _, stock) = setup();
        let register = StockReservationRegister::new(
            vec![
                reservation_event("EV1", "RES1", StockReservationEventKind::Reserved, 3.0, 110),
                reservation_event("EV2", "RES1", StockReservationEventKind::Released, 0.0, 130),
                reservation_event("EV3", "RES2", StockReservationEventKind::Reserved, 4.0, 140),
            ],
            &lots,
            &stock,
        )
        .unwrap();
        assert!(
            (register.reserved_quantity(&MaterialLotId::parse("LOT-RES").unwrap()) - 4.0).abs()
                < f64::EPSILON
        );
    }

    #[test]
    fn reservation_rejects_overbooking_at_the_event_timestamp() {
        let (lots, _, stock) = setup();
        let result = StockReservationRegister::new(
            vec![reservation_event(
                "EV1",
                "RES1",
                StockReservationEventKind::Reserved,
                11.0,
                120,
            )],
            &lots,
            &stock,
        );
        assert_eq!(result, Err(DomainError::StockReservationExceedsAvailable));
    }

    #[test]
    fn reservation_rejects_release_without_active_reservation() {
        let (lots, _, stock) = setup();
        let result = StockReservationRegister::new(
            vec![reservation_event(
                "EV1",
                "RES1",
                StockReservationEventKind::Released,
                0.0,
                120,
            )],
            &lots,
            &stock,
        );
        assert_eq!(result, Err(DomainError::StockReservationNotActive));
    }

    #[test]
    fn reservation_rejects_duplicate_events_and_invalid_quantities() {
        let (lots, _, stock) = setup();
        let duplicate = StockReservationRegister::new(
            vec![
                reservation_event("EV1", "RES1", StockReservationEventKind::Reserved, 1.0, 110),
                reservation_event("EV1", "RES2", StockReservationEventKind::Reserved, 1.0, 120),
            ],
            &lots,
            &stock,
        );
        assert_eq!(
            duplicate,
            Err(DomainError::DuplicateStockReservationEventId)
        );
        assert_eq!(
            StockReservationEvent::new(
                StockReservationEventId::parse("BAD").unwrap(),
                StockReservationId::parse("R").unwrap(),
                MaterialLotId::parse("LOT-RES").unwrap(),
                StockReservationEventKind::Reserved,
                0.0,
                110
            ),
            Err(DomainError::InvalidStockReservationQuantity)
        );
    }

    #[test]
    fn later_consumption_cannot_spend_stock_already_reserved() {
        let (lots, _, stock) = setup();
        let result = StockReservationRegister::new(
            vec![reservation_event(
                "EV1",
                "RES1",
                StockReservationEventKind::Reserved,
                9.0,
                120,
            )],
            &lots,
            &stock,
        );
        assert_eq!(result, Err(DomainError::StockReservationExceedsAvailable));
    }

    #[test]
    fn reservation_accepts_finite_fractional_quantities() {
        let (lots, _, stock) = setup();
        let register = StockReservationRegister::new(
            vec![reservation_event(
                "EV1",
                "RES1",
                StockReservationEventKind::Reserved,
                0.125,
                120,
            )],
            &lots,
            &stock,
        )
        .unwrap();
        assert!(
            (register.reserved_quantity(&MaterialLotId::parse("LOT-RES").unwrap()) - 0.125).abs()
                < f64::EPSILON
        );
    }

    #[test]
    fn reservation_rejects_unknown_lots_and_release_on_wrong_lot() {
        let (lots, _, stock) = setup();
        let unknown = StockReservationEvent::new(
            StockReservationEventId::parse("UNK").unwrap(),
            StockReservationId::parse("R").unwrap(),
            MaterialLotId::parse("MISSING").unwrap(),
            StockReservationEventKind::Reserved,
            1.0,
            110,
        )
        .unwrap();
        assert_eq!(
            StockReservationRegister::new(vec![unknown], &lots, &stock),
            Err(DomainError::LinkedMaterialLotNotFound(
                MaterialLotId::parse("MISSING").unwrap()
            ))
        );
        let wrong_lot = StockReservationEvent::new(
            StockReservationEventId::parse("WRONG").unwrap(),
            StockReservationId::parse("R").unwrap(),
            MaterialLotId::parse("LOT-RES-2").unwrap(),
            StockReservationEventKind::Released,
            0.0,
            120,
        )
        .unwrap();
        let result = StockReservationRegister::new(
            vec![
                reservation_event("EV1", "R", StockReservationEventKind::Reserved, 1.0, 110),
                wrong_lot,
            ],
            &lots,
            &stock,
        );
        assert_eq!(result, Err(DomainError::StockReservationLotMismatch));
    }
}

#[cfg(test)]
mod stock_allocation_tests {
    use super::*;

    fn setup() -> (
        MaterialLotRegister,
        CultureRegister,
        StockLedger,
        StockReservationRegister,
    ) {
        let catalog = BiologicalCatalog::new(
            vec![Species {
                id: SpeciesId::parse("SP-ALLOC").unwrap(),
                scientific_name: "Pleurotus ostreatus".into(),
            }],
            vec![Strain {
                id: StrainId::parse("ST-ALLOC").unwrap(),
                species_id: SpeciesId::parse("SP-ALLOC").unwrap(),
                designation: "PO-ALLOC".into(),
            }],
        )
        .unwrap();
        let cultures = CultureRegister::new(
            catalog,
            vec![Material {
                id: MaterialId::parse("MAT-ALLOC").unwrap(),
                name: "Grain".into(),
                category: MaterialCategory::Spawn,
            }],
            vec![CultureRecord {
                id: CultureId::parse("CUL-ALLOC").unwrap(),
                strain_id: StrainId::parse("ST-ALLOC").unwrap(),
                material_id: MaterialId::parse("MAT-ALLOC").unwrap(),
                parent_id: None,
                generation: 0,
            }],
        )
        .unwrap();
        let lots = MaterialLotRegister::new(
            vec![MaterialLot::new(
                MaterialLotId::parse("LOT-ALLOC").unwrap(),
                MaterialId::parse("MAT-ALLOC").unwrap(),
                "SUP-ALLOC",
                100,
                None,
                10.0,
                "kg",
            )
            .unwrap()],
            &cultures,
        )
        .unwrap();
        let stock = StockLedger::new(vec![], &lots).unwrap();
        let reservations = StockReservationRegister::new(
            vec![StockReservationEvent::new(
                StockReservationEventId::parse("RE-ALLOC").unwrap(),
                StockReservationId::parse("RES-ALLOC").unwrap(),
                MaterialLotId::parse("LOT-ALLOC").unwrap(),
                StockReservationEventKind::Reserved,
                6.0,
                110,
            )
            .unwrap()],
            &lots,
            &stock,
        )
        .unwrap();
        (lots, cultures, stock, reservations)
    }

    fn allocation_event(
        event_id: &str,
        allocation_id: &str,
        operation_id: &str,
        kind: StockAllocationEventKind,
        quantity: f64,
        at: i64,
    ) -> StockAllocationEvent {
        StockAllocationEvent::new(
            StockAllocationEventId::parse(event_id).unwrap(),
            StockAllocationId::parse(allocation_id).unwrap(),
            StockReservationId::parse("RES-ALLOC").unwrap(),
            ProductionOperationId::parse(operation_id).unwrap(),
            kind,
            quantity,
            at,
        )
        .unwrap()
    }

    #[test]
    fn allocation_assigns_reserved_quantity_to_a_production_operation() {
        let (_, _, _, reservations) = setup();
        let register = StockAllocationRegister::new(
            vec![allocation_event(
                "AE1",
                "AL1",
                "OP-MIX-01",
                StockAllocationEventKind::Allocated,
                4.0,
                120,
            )],
            &reservations,
        )
        .unwrap();
        let operation = ProductionOperationId::parse("OP-MIX-01").unwrap();
        assert!((register.allocated_quantity(&operation) - 4.0).abs() < f64::EPSILON);
        assert_eq!(register.allocations_for_operation(&operation).len(), 1);
    }

    #[test]
    fn allocations_cannot_exceed_their_parent_reservation() {
        let (_, _, _, reservations) = setup();
        let result = StockAllocationRegister::new(
            vec![
                allocation_event(
                    "AE1",
                    "AL1",
                    "OP-1",
                    StockAllocationEventKind::Allocated,
                    4.0,
                    120,
                ),
                allocation_event(
                    "AE2",
                    "AL2",
                    "OP-2",
                    StockAllocationEventKind::Allocated,
                    3.0,
                    121,
                ),
            ],
            &reservations,
        );
        assert_eq!(result, Err(DomainError::StockAllocationExceedsReservation));
    }

    #[test]
    fn allocation_can_be_released_without_consuming_or_releasing_reservation() {
        let (_, _, _, reservations) = setup();
        let register = StockAllocationRegister::new(
            vec![
                allocation_event(
                    "AE1",
                    "AL1",
                    "OP-1",
                    StockAllocationEventKind::Allocated,
                    4.0,
                    120,
                ),
                allocation_event(
                    "AE2",
                    "AL1",
                    "OP-1",
                    StockAllocationEventKind::Released,
                    0.0,
                    130,
                ),
            ],
            &reservations,
        )
        .unwrap();
        assert!(
            (register.allocated_quantity(&ProductionOperationId::parse("OP-1").unwrap())).abs()
                < f64::EPSILON
        );
        assert!(
            (reservations.reserved_quantity(&MaterialLotId::parse("LOT-ALLOC").unwrap()) - 6.0)
                .abs()
                < f64::EPSILON
        );
    }

    #[test]
    fn allocation_requires_an_active_reservation() {
        let (_, _, _, reservations) = setup();
        let result = StockAllocationRegister::new(
            vec![allocation_event(
                "AE1",
                "AL1",
                "OP-1",
                StockAllocationEventKind::Allocated,
                1.0,
                100,
            )],
            &reservations,
        );
        assert_eq!(
            result,
            Err(DomainError::StockAllocationReservationNotActive)
        );
    }

    #[test]
    fn allocation_release_must_match_original_production_operation() {
        let (_, _, _, reservations) = setup();
        let result = StockAllocationRegister::new(
            vec![
                allocation_event(
                    "AE1",
                    "AL1",
                    "OP-1",
                    StockAllocationEventKind::Allocated,
                    2.0,
                    120,
                ),
                StockAllocationEvent::new(
                    StockAllocationEventId::parse("AE2").unwrap(),
                    StockAllocationId::parse("AL1").unwrap(),
                    StockReservationId::parse("RES-ALLOC").unwrap(),
                    ProductionOperationId::parse("OP-2").unwrap(),
                    StockAllocationEventKind::Released,
                    0.0,
                    130,
                )
                .unwrap(),
            ],
            &reservations,
        );
        assert_eq!(result, Err(DomainError::StockAllocationOperationMismatch));
    }

    #[test]
    fn allocation_rejects_duplicate_events_and_invalid_quantities() {
        let (_, _, _, reservations) = setup();
        let duplicate = StockAllocationRegister::new(
            vec![
                allocation_event(
                    "AE1",
                    "AL1",
                    "OP-1",
                    StockAllocationEventKind::Allocated,
                    1.0,
                    120,
                ),
                allocation_event(
                    "AE1",
                    "AL2",
                    "OP-2",
                    StockAllocationEventKind::Allocated,
                    1.0,
                    121,
                ),
            ],
            &reservations,
        );
        assert_eq!(duplicate, Err(DomainError::DuplicateStockAllocationEventId));
        assert_eq!(
            StockAllocationEvent::new(
                StockAllocationEventId::parse("BAD").unwrap(),
                StockAllocationId::parse("AL").unwrap(),
                StockReservationId::parse("RES").unwrap(),
                ProductionOperationId::parse("OP").unwrap(),
                StockAllocationEventKind::Allocated,
                0.0,
                120
            ),
            Err(DomainError::InvalidStockAllocationQuantity)
        );
    }

    #[test]
    fn reservation_cannot_be_released_while_its_allocation_remains_active() {
        let (lots, _, stock, _) = setup();
        let reservations = StockReservationRegister::new(
            vec![
                StockReservationEvent::new(
                    StockReservationEventId::parse("RE1").unwrap(),
                    StockReservationId::parse("RES-ALLOC").unwrap(),
                    MaterialLotId::parse("LOT-ALLOC").unwrap(),
                    StockReservationEventKind::Reserved,
                    6.0,
                    110,
                )
                .unwrap(),
                StockReservationEvent::new(
                    StockReservationEventId::parse("RE2").unwrap(),
                    StockReservationId::parse("RES-ALLOC").unwrap(),
                    MaterialLotId::parse("LOT-ALLOC").unwrap(),
                    StockReservationEventKind::Released,
                    0.0,
                    140,
                )
                .unwrap(),
            ],
            &lots,
            &stock,
        )
        .unwrap();
        let result = StockAllocationRegister::new(
            vec![allocation_event(
                "AE1",
                "AL1",
                "OP-1",
                StockAllocationEventKind::Allocated,
                2.0,
                120,
            )],
            &reservations,
        );
        assert_eq!(
            result,
            Err(DomainError::StockAllocationReservationNotActive)
        );
    }
}
