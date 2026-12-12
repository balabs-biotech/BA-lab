//! CultureOps domain core.
//!
//! This crate is deliberately independent from UI, network, persistence and
//! Supabase. Domain rules live here; adapters translate external data into
//! these types.

use std::collections::{HashMap, HashSet};
use std::fmt;

pub use cultureops_laboratory::ProtocolStep;

pub use cultureops_mycology::{
    Culture, CultureEvent as MycologyCultureEvent, CultureEventKind, CultureId, CultureRecord,
    EventId, MaterialReference, MycologyCultureRegister, MycologyCultureRegisterError,
    MycologyEventError, MycologyEventLog, MycologyEventLogError, MycologyIdError,
    MycologyObservationError, MycologyObservationRegister, MycologyObservationRegisterError,
    MycologySampleRegister, MycologySampleRegisterError, ObservationId, SampleId, SampleRecord,
    Species, SpeciesId, Strain, StrainId,
};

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

string_id!(ProtocolId);
string_id!(MaterialId);
string_id!(MaterialLotId);
string_id!(StockMovementId);
string_id!(StockReservationId);
string_id!(StockReservationEventId);
string_id!(StockAllocationId);
string_id!(StockAllocationEventId);
string_id!(ProductionOutputId);
string_id!(ProductionLossId);
string_id!(MeasurementId);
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

/// Compatibility façade combining the biological register with Laboratory
/// material lookup for callers that have not yet migrated to application ports.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CultureRegister {
    catalog: BiologicalCatalog,
    biological: MycologyCultureRegister,
    materials: Vec<Material>,
    material_positions: HashMap<String, usize>,
}

impl CultureRegister {
    /// Compatibility constructor for callers that still provide Laboratory
    /// material definitions alongside biological cultures.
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
                .insert(material.id.as_str().to_owned(), position)
                .is_some()
            {
                return Err(DomainError::DuplicateMaterialId);
            }
        }

        for culture in &cultures {
            if !material_positions.contains_key(culture.material_id.as_str()) {
                return Err(DomainError::MaterialNotFoundForCulture {
                    culture: culture.id.clone(),
                    material: MaterialId::parse(culture.material_id.as_str())
                        .map_err(|_| DomainError::InvalidIdentifier)?,
                });
            }
        }

        let mut register = Self::from_biological(catalog, cultures)?;
        register.materials = materials;
        register.material_positions = material_positions;
        Ok(register)
    }

    /// Builds the biological register without requiring a Laboratory catalogue.
    ///
    /// Material references remain opaque in Mycology; resolving them against
    /// physical material definitions is an application/Laboratory concern.
    pub fn from_biological(
        catalog: BiologicalCatalog,
        cultures: Vec<CultureRecord>,
    ) -> Result<Self, DomainError> {
        let biological =
            MycologyCultureRegister::new(catalog.inner.clone(), cultures).map_err(|error| {
                match error {
                    MycologyCultureRegisterError::DuplicateCultureId => {
                        DomainError::DuplicateCultureId
                    }
                    MycologyCultureRegisterError::StrainNotFound { culture, strain } => {
                        DomainError::StrainNotFoundForCulture { culture, strain }
                    }
                    MycologyCultureRegisterError::InvalidRootGeneration { culture } => {
                        DomainError::InvalidRootGeneration { culture }
                    }
                    MycologyCultureRegisterError::MissingParent { child, parent } => {
                        DomainError::MissingParent { child, parent }
                    }
                    MycologyCultureRegisterError::ParentStrainMismatch { child, parent } => {
                        DomainError::ParentStrainMismatch { child, parent }
                    }
                    MycologyCultureRegisterError::GenerationOverflow { parent } => {
                        DomainError::GenerationOverflow { parent }
                    }
                    MycologyCultureRegisterError::InvalidChildGeneration {
                        child,
                        expected,
                        actual,
                    } => DomainError::InvalidChildGeneration {
                        child,
                        expected,
                        actual,
                    },
                    MycologyCultureRegisterError::SelfParent => DomainError::SelfParent,
                    MycologyCultureRegisterError::LineageCycle => DomainError::LineageCycle,
                    MycologyCultureRegisterError::CultureNotFound => DomainError::CultureNotFound,
                }
            })?;

        Ok(Self {
            catalog,
            biological,
            materials: Vec::new(),
            material_positions: HashMap::new(),
        })
    }

    pub fn catalog(&self) -> &BiologicalCatalog {
        &self.catalog
    }

    pub fn materials(&self) -> &[Material] {
        &self.materials
    }

    pub fn cultures(&self) -> &[CultureRecord] {
        self.biological.cultures()
    }

    pub fn material(&self, id: &MaterialId) -> Result<&Material, DomainError> {
        self.material_positions
            .get(id.as_str())
            .map(|position| &self.materials[*position])
            .ok_or(DomainError::MaterialNotFound)
    }

    pub fn culture(&self, id: &CultureId) -> Result<&CultureRecord, DomainError> {
        self.biological
            .culture(id)
            .map_err(|_| DomainError::CultureNotFound)
    }
}

/// Compatibility event value; validation and biological ownership live in Mycology.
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
        MycologyCultureEvent::new(
            id.clone(),
            culture_id.clone(),
            kind,
            occurred_at,
            actor_id.clone(),
        )
        .map_err(|error| match error {
            MycologyEventError::InvalidActorIdentifier => DomainError::InvalidActorIdentifier,
        })?;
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

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EventLog {
    events: Vec<CultureEvent>,
    biological: MycologyEventLog,
}

impl EventLog {
    /// Compatibility constructor for callers still holding Core's combined register.
    pub fn new(events: Vec<CultureEvent>, register: &CultureRegister) -> Result<Self, DomainError> {
        Self::from_biological(events, &register.biological)
    }

    /// Builds an event log directly from Mycology's canonical culture register.
    pub fn from_biological(
        events: Vec<CultureEvent>,
        register: &MycologyCultureRegister,
    ) -> Result<Self, DomainError> {
        let biological_events = events
            .iter()
            .map(|event| {
                MycologyCultureEvent::new(
                    event.id.clone(),
                    event.culture_id.clone(),
                    event.kind,
                    event.occurred_at,
                    event.actor_id.clone(),
                )
                .map_err(|error| match error {
                    MycologyEventError::InvalidActorIdentifier => {
                        DomainError::InvalidActorIdentifier
                    }
                })
            })
            .collect::<Result<Vec<_>, _>>()?;
        let biological =
            MycologyEventLog::new(biological_events, register).map_err(|error| match error {
                MycologyEventLogError::DuplicateEventId => DomainError::DuplicateEventId,
                MycologyEventLogError::CultureNotFound { event, culture } => {
                    DomainError::EventCultureNotFound { event, culture }
                }
                MycologyEventLogError::EventNotFound => DomainError::CultureNotFound,
            })?;
        Ok(Self { events, biological })
    }

    pub fn events(&self) -> &[CultureEvent] {
        &self.events
    }

    pub fn event(&self, id: &EventId) -> Result<&CultureEvent, DomainError> {
        self.biological
            .event(id)
            .map_err(|_| DomainError::LinkedEventNotFound(id.clone()))?;
        self.events
            .iter()
            .find(|event| &event.id == id)
            .ok_or_else(|| DomainError::LinkedEventNotFound(id.clone()))
    }

    pub fn for_culture(&self, culture_id: &CultureId) -> Vec<&CultureEvent> {
        self.biological
            .for_culture(culture_id)
            .iter()
            .filter_map(|event| self.events.iter().find(|stored| &stored.id == event.id()))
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
    /// Builds validated links directly against Mycology's canonical event log.
    pub fn from_mycology(
        links: Vec<ObservationEventLink>,
        observations: &ObservationRegister,
        events: &MycologyEventLog,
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
            let event = events
                .event(&link.event_id)
                .map_err(|_| DomainError::LinkedEventNotFound(link.event_id.clone()))?;
            if !target_matches_culture(observation.target(), event.culture_id(), samples) {
                return Err(DomainError::ObservationEventCultureMismatch {
                    observation: link.observation_id.clone(),
                    event: link.event_id.clone(),
                });
            }
        }
        Ok(Self { links })
    }

    pub fn new(
        links: Vec<ObservationEventLink>,
        observations: &ObservationRegister,
        events: &EventLog,
        samples: &SampleRegister,
    ) -> Result<Self, DomainError> {
        Self::from_mycology(links, observations, &events.biological, samples)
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
    /// Builds validated links directly against Mycology's canonical event log.
    pub fn from_mycology(
        links: Vec<MeasurementEventLink>,
        measurements: &MeasurementRegister,
        events: &MycologyEventLog,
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
            let event = events
                .event(&link.event_id)
                .map_err(|_| DomainError::LinkedEventNotFound(link.event_id.clone()))?;
            if !target_matches_culture(measurement.target(), event.culture_id(), samples) {
                return Err(DomainError::MeasurementEventCultureMismatch {
                    measurement: link.measurement_id.clone(),
                    event: link.event_id.clone(),
                });
            }
        }
        Ok(Self { links })
    }

    pub fn new(
        links: Vec<MeasurementEventLink>,
        measurements: &MeasurementRegister,
        events: &EventLog,
        samples: &SampleRegister,
    ) -> Result<Self, DomainError> {
        Self::from_mycology(links, measurements, &events.biological, samples)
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

/// Compatibility façade mapping Laboratory protocol errors to the legacy core error type.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProtocolDefinition {
    inner: cultureops_laboratory::ProtocolDefinition,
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
        let core_id = id.clone();
        let laboratory_id = cultureops_laboratory::ProtocolId::parse(id.as_str())
            .map_err(map_laboratory_protocol_error)?;
        let inner =
            cultureops_laboratory::ProtocolDefinition::new(laboratory_id, version, title, steps)
                .map_err(map_laboratory_protocol_error)?;
        Ok(Self {
            id: core_id,
            version: inner.version(),
            title: inner.title().to_owned(),
            steps: inner.steps().to_vec(),
            inner,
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

/// Compatibility register retaining the original Core API.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProtocolRegister {
    inner: cultureops_laboratory::ProtocolRegister,
    protocols: Vec<ProtocolDefinition>,
    positions: HashMap<(ProtocolId, u32), usize>,
}

impl ProtocolRegister {
    pub fn new(protocols: Vec<ProtocolDefinition>) -> Result<Self, DomainError> {
        let inner_protocols = protocols
            .iter()
            .map(|protocol| protocol.inner.clone())
            .collect();
        let inner = cultureops_laboratory::ProtocolRegister::new(inner_protocols)
            .map_err(map_laboratory_protocol_error)?;
        let mut positions = HashMap::with_capacity(protocols.len());
        for (index, protocol) in protocols.iter().enumerate() {
            positions.insert((protocol.id.clone(), protocol.version), index);
        }
        Ok(Self {
            inner,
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
        let laboratory_id = cultureops_laboratory::ProtocolId::parse(id.as_str())
            .map_err(map_laboratory_protocol_error)?;
        self.inner
            .version(&laboratory_id, version)
            .map_err(map_laboratory_protocol_error)?;
        self.positions
            .get(&(id.clone(), version))
            .map(|index| &self.protocols[*index])
            .ok_or(DomainError::ProtocolVersionNotFound)
    }
}

fn map_laboratory_protocol_error(
    error: cultureops_laboratory::LaboratoryProtocolError,
) -> DomainError {
    use cultureops_laboratory::LaboratoryProtocolError as E;
    match error {
        E::InvalidIdentifier => DomainError::InvalidIdentifier,
        E::InvalidVersion => DomainError::InvalidProtocolVersion,
        E::InvalidTitle => DomainError::InvalidProtocolTitle,
        E::RequiresStep => DomainError::ProtocolRequiresStep,
        E::InvalidStepOrder => DomainError::InvalidProtocolStepOrder,
        E::InvalidStepTitle => DomainError::InvalidProtocolStepTitle,
        E::InvalidStepInstruction => DomainError::InvalidProtocolStepInstruction,
        E::DuplicateVersion => DomainError::DuplicateProtocolVersion,
        E::VersionNotFound => DomainError::ProtocolVersionNotFound,
    }
}

/// Compatibility façade retaining Mycology's typed target for existing callers.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ExperimentalUnit {
    id: ExperimentalUnitId,
    target: ObservationTarget,
    replicate: u32,
    inner: cultureops_laboratory::ExperimentalUnit,
}

impl ExperimentalUnit {
    pub fn new(id: ExperimentalUnitId, target: ObservationTarget, replicate: u32) -> Self {
        let subject = match &target {
            ObservationTarget::Culture(id) => {
                cultureops_laboratory::MeasurementSubject::culture(id.as_str())
            }
            ObservationTarget::Sample(id) => {
                cultureops_laboratory::MeasurementSubject::sample(id.as_str())
            }
        }
        .expect("Core biological identifiers are validated before unit construction");
        let laboratory_id = cultureops_laboratory::ExperimentalUnitId::parse(id.as_str())
            .expect("Core experimental unit identifiers are validated");
        let inner = cultureops_laboratory::ExperimentalUnit::new(laboratory_id, subject, replicate);
        Self {
            id,
            target,
            replicate,
            inner,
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

/// Compatibility façade; Laboratory owns the canonical experiment record.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ExperimentRecord {
    id: ExperimentId,
    title: String,
    protocol_id: ProtocolId,
    protocol_version: u32,
    started_at: i64,
    ended_at: Option<i64>,
    units: Vec<ExperimentalUnit>,
    inner: cultureops_laboratory::ExperimentRecord,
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
        let laboratory_id = cultureops_laboratory::ExperimentId::parse(id.as_str())
            .map_err(map_laboratory_experiment_error)?;
        let laboratory_protocol_id = cultureops_laboratory::ProtocolId::parse(protocol_id.as_str())
            .map_err(map_laboratory_protocol_error)?;
        let laboratory_units = units.iter().map(|unit| unit.inner.clone()).collect();
        let inner = cultureops_laboratory::ExperimentRecord::new(
            laboratory_id,
            title,
            laboratory_protocol_id,
            protocol_version,
            started_at,
            ended_at,
            laboratory_units,
        )
        .map_err(map_laboratory_experiment_error)?;
        Ok(Self {
            id,
            title: inner.title().to_owned(),
            protocol_id,
            protocol_version: inner.protocol_version(),
            started_at: inner.started_at(),
            ended_at: inner.ended_at(),
            units,
            inner,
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

/// Compatibility register validates biological targets through Core, then delegates
/// experiment identity and protocol invariants to Laboratory.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ExperimentRegister {
    experiments: Vec<ExperimentRecord>,
    inner: cultureops_laboratory::ExperimentRegister,
}

impl ExperimentRegister {
    pub fn new(
        experiments: Vec<ExperimentRecord>,
        protocols: &ProtocolRegister,
        cultures: &CultureRegister,
        samples: &SampleRegister,
    ) -> Result<Self, DomainError> {
        Self::from_mycology(
            experiments,
            protocols,
            &cultures.biological,
            &samples.biological,
        )
    }

    pub fn from_mycology(
        experiments: Vec<ExperimentRecord>,
        protocols: &ProtocolRegister,
        cultures: &MycologyCultureRegister,
        samples: &MycologySampleRegister,
    ) -> Result<Self, DomainError> {
        let inner_experiments = experiments
            .iter()
            .map(|experiment| experiment.inner.clone())
            .collect();
        let inner =
            cultureops_laboratory::ExperimentRegister::new(inner_experiments, &protocols.inner)
                .map_err(map_laboratory_experiment_error)?;

        for experiment in &experiments {
            for unit in &experiment.units {
                let exists = match unit.target() {
                    ObservationTarget::Culture(id) => cultures.culture(id).is_ok(),
                    ObservationTarget::Sample(id) => samples.sample(id).is_ok(),
                };
                if !exists {
                    return Err(DomainError::ExperimentalUnitTargetNotFound);
                }
            }
        }
        Ok(Self { experiments, inner })
    }

    pub fn experiments(&self) -> &[ExperimentRecord] {
        &self.experiments
    }

    pub fn experiment(&self, id: &ExperimentId) -> Result<&ExperimentRecord, DomainError> {
        self.inner
            .experiment(
                &cultureops_laboratory::ExperimentId::parse(id.as_str())
                    .map_err(map_laboratory_experiment_error)?,
            )
            .map_err(map_laboratory_experiment_error)?;
        self.experiments
            .iter()
            .find(|item| &item.id == id)
            .ok_or(DomainError::ExperimentNotFound)
    }
}

fn map_laboratory_experiment_error(error: cultureops_laboratory::ExperimentError) -> DomainError {
    use cultureops_laboratory::ExperimentError as E;
    match error {
        E::InvalidIdentifier => DomainError::InvalidIdentifier,
        E::InvalidTitle => DomainError::InvalidExperimentTitle,
        E::InvalidProtocolVersion => DomainError::InvalidProtocolVersion,
        E::InvalidDateRange => DomainError::InvalidExperimentDateRange,
        E::RequiresUnit => DomainError::ExperimentRequiresUnit,
        E::InvalidReplicate => DomainError::InvalidExperimentalReplicate,
        E::DuplicateReplicate => DomainError::DuplicateExperimentalReplicate,
        E::DuplicateExperimentId => DomainError::DuplicateExperimentId,
        E::DuplicateExperimentalUnitId => DomainError::DuplicateExperimentalUnitId,
        E::ProtocolVersionNotFound => DomainError::ProtocolVersionNotFound,
        E::ExperimentNotFound => DomainError::ExperimentNotFound,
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
    /// Builds validated origin links directly against Mycology's canonical event log.
    pub fn from_mycology(
        links: Vec<ExperimentOriginLink>,
        experiments: &ExperimentRegister,
        events: &MycologyEventLog,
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
            let event = events
                .event(&link.event_id)
                .map_err(|_| DomainError::LinkedEventNotFound(link.event_id.clone()))?;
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

    pub fn new(
        links: Vec<ExperimentOriginLink>,
        experiments: &ExperimentRegister,
        events: &EventLog,
        samples: &SampleRegister,
    ) -> Result<Self, DomainError> {
        Self::from_mycology(links, experiments, &events.biological, samples)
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

/// Compatibility re-export; Laboratory owns the canonical execution status.
pub use cultureops_laboratory::ProtocolStepStatus;

/// Compatibility façade retaining Core's historical identifiers and error surface.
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
    inner: cultureops_laboratory::ProtocolStepOutcome,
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
    ) -> Result<Self, DomainError> {
        let inner = cultureops_laboratory::ProtocolStepOutcome::new(
            cultureops_laboratory::ProtocolStepExecutionId::parse(id.as_str())
                .map_err(map_laboratory_execution_error)?,
            cultureops_laboratory::ExperimentId::parse(experiment_id.as_str())
                .map_err(map_laboratory_experiment_error)?,
            cultureops_laboratory::ExperimentalUnitId::parse(unit_id.as_str())
                .map_err(map_laboratory_experiment_error)?,
            step_number,
            status,
            recorded_at,
            actor_id.clone(),
            note.clone(),
        )
        .map_err(map_laboratory_execution_error)?;
        Ok(Self {
            id,
            experiment_id,
            unit_id,
            step_number,
            status,
            recorded_at,
            actor_id,
            note,
            inner,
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

/// Compatibility register delegates canonical execution invariants to Laboratory.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProtocolExecutionRegister {
    outcomes: Vec<ProtocolStepOutcome>,
    _inner: cultureops_laboratory::ProtocolExecutionRegister,
}

impl ProtocolExecutionRegister {
    pub fn new(
        outcomes: Vec<ProtocolStepOutcome>,
        experiments: &ExperimentRegister,
        protocols: &ProtocolRegister,
    ) -> Result<Self, DomainError> {
        // Validate the compatibility façade's identifiers before delegating.
        // Legacy fields may differ from the canonical inner record in Core adapters;
        // the inner record must never mask a mismatch in the public compatibility view.
        for outcome in &outcomes {
            let experiment = experiments
                .experiment(&outcome.experiment_id)
                .map_err(|_| DomainError::ExecutionExperimentNotFound)?;
            if !experiment
                .units()
                .iter()
                .any(|unit| unit.id() == &outcome.unit_id)
            {
                return Err(DomainError::ExecutionUnitNotFound);
            }
            let protocol =
                protocols.version(experiment.protocol_id(), experiment.protocol_version())?;
            if !protocol
                .steps()
                .iter()
                .any(|step| step.number() == outcome.step_number)
            {
                return Err(DomainError::ExecutionStepNotFound);
            }
        }

        let inner_outcomes = outcomes
            .iter()
            .map(|outcome| outcome.inner.clone())
            .collect();
        let inner = cultureops_laboratory::ProtocolExecutionRegister::new(
            inner_outcomes,
            &experiments.inner,
            &protocols.inner,
        )
        .map_err(map_laboratory_execution_error)?;
        Ok(Self {
            outcomes,
            _inner: inner,
        })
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

    /// Derives progress from recorded outcomes and the append-only amendment history.
    pub fn progress_for_experiment(
        &self,
        experiment_id: &ExperimentId,
        experiments: &ExperimentRegister,
        protocols: &ProtocolRegister,
        amendments: &ProtocolStepOutcomeAmendmentRegister,
    ) -> Result<ExperimentProgress, DomainError> {
        self._inner
            .progress_for_experiment(
                &cultureops_laboratory::ExperimentId::parse(experiment_id.as_str())
                    .map_err(map_laboratory_experiment_error)?,
                &experiments.inner,
                &protocols.inner,
                &amendments.inner,
            )
            .map_err(map_laboratory_experiment_error)
    }
}

fn map_laboratory_execution_error(
    error: cultureops_laboratory::ProtocolExecutionError,
) -> DomainError {
    use cultureops_laboratory::ProtocolExecutionError as E;
    match error {
        E::InvalidIdentifier => DomainError::InvalidIdentifier,
        E::InvalidStepNumber => DomainError::InvalidProtocolStepOrder,
        E::InvalidActor => DomainError::InvalidActorIdentifier,
        E::InvalidNote => DomainError::InvalidObservationValue,
        E::DuplicateOutcomeId => DomainError::DuplicateProtocolStepOutcomeId,
        E::ExperimentNotFound => DomainError::ExecutionExperimentNotFound,
        E::UnitNotFound => DomainError::ExecutionUnitNotFound,
        E::StepNotFound => DomainError::ExecutionStepNotFound,
        E::DuplicateUnitStepOutcome => DomainError::DuplicateProtocolStepOutcome,
    }
}

fn map_laboratory_amendment_error(
    error: cultureops_laboratory::ProtocolAmendmentError,
) -> DomainError {
    use cultureops_laboratory::ProtocolAmendmentError as E;
    match error {
        E::InvalidReason => DomainError::InvalidAmendmentReason,
        E::InvalidActor => DomainError::InvalidActorIdentifier,
        E::DuplicateId => DomainError::DuplicateAmendmentId,
        E::OriginalOutcomeNotFound => DomainError::AmendedOutcomeNotFound,
        E::ParentNotFound => DomainError::AmendmentParentNotFound,
        E::ChainConflict => DomainError::AmendmentChainConflict,
        E::ChainMismatch => DomainError::AmendmentChainMismatch,
        E::TimestampRegression => DomainError::AmendmentTimestampRegression,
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
    inner: cultureops_laboratory::ProtocolStepOutcomeAmendment,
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
        let inner = cultureops_laboratory::ProtocolStepOutcomeAmendment::new(
            cultureops_laboratory::ProtocolStepOutcomeAmendmentId::parse(id.as_str())
                .map_err(|_| DomainError::InvalidIdentifier)?,
            cultureops_laboratory::ProtocolStepExecutionId::parse(outcome_id.as_str())
                .map_err(map_laboratory_execution_error)?,
            supersedes
                .as_ref()
                .map(|parent| {
                    cultureops_laboratory::ProtocolStepOutcomeAmendmentId::parse(parent.as_str())
                        .map_err(|_| DomainError::InvalidIdentifier)
                })
                .transpose()?,
            status,
            recorded_at,
            actor_id.clone(),
            reason.clone(),
        )
        .map_err(map_laboratory_amendment_error)?;
        Ok(Self {
            id,
            outcome_id,
            supersedes,
            status,
            recorded_at,
            actor_id,
            reason,
            inner,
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
    inner: cultureops_laboratory::ProtocolStepOutcomeAmendmentRegister,
}

impl ProtocolStepOutcomeAmendmentRegister {
    pub fn new(
        amendments: Vec<ProtocolStepOutcomeAmendment>,
        outcomes: &ProtocolExecutionRegister,
    ) -> Result<Self, DomainError> {
        let inner_amendments = amendments
            .iter()
            .map(|amendment| amendment.inner.clone())
            .collect();
        let inner = cultureops_laboratory::ProtocolStepOutcomeAmendmentRegister::new(
            inner_amendments,
            &outcomes._inner,
        )
        .map_err(map_laboratory_amendment_error)?;
        Ok(Self { amendments, inner })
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
        self.inner.effective_status(&outcome.inner)
    }
}

/// Compatibility re-export; Laboratory owns the canonical progress summary.
pub use cultureops_laboratory::ExperimentProgress;

fn to_laboratory_experiment_status(
    status: ExperimentStatus,
) -> cultureops_laboratory::ExperimentStatus {
    match status {
        ExperimentStatus::Planned => cultureops_laboratory::ExperimentStatus::Planned,
        ExperimentStatus::Running => cultureops_laboratory::ExperimentStatus::Running,
        ExperimentStatus::Suspended => cultureops_laboratory::ExperimentStatus::Suspended,
        ExperimentStatus::Completed => cultureops_laboratory::ExperimentStatus::Completed,
        ExperimentStatus::Cancelled => cultureops_laboratory::ExperimentStatus::Cancelled,
    }
}

fn from_laboratory_experiment_status(
    status: cultureops_laboratory::ExperimentStatus,
) -> ExperimentStatus {
    match status {
        cultureops_laboratory::ExperimentStatus::Planned => ExperimentStatus::Planned,
        cultureops_laboratory::ExperimentStatus::Running => ExperimentStatus::Running,
        cultureops_laboratory::ExperimentStatus::Suspended => ExperimentStatus::Suspended,
        cultureops_laboratory::ExperimentStatus::Completed => ExperimentStatus::Completed,
        cultureops_laboratory::ExperimentStatus::Cancelled => ExperimentStatus::Cancelled,
    }
}

fn map_laboratory_status_error(error: cultureops_laboratory::ExperimentStatusError) -> DomainError {
    use cultureops_laboratory::ExperimentStatusError as E;
    match error {
        E::InvalidIdentifier => DomainError::InvalidIdentifier,
        E::InvalidActor => DomainError::InvalidActorIdentifier,
        E::InitialStatusIsImplicit | E::InvalidTransition => {
            DomainError::InvalidExperimentStatusTransition
        }
        E::DuplicateEventId => DomainError::DuplicateExperimentStatusEventId,
        E::ExperimentNotFound => DomainError::ExperimentNotFound,
        E::TimestampRegression => DomainError::ExperimentStatusTimestampRegression,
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

/// Append-only status transition. The initial Planned state is implicit.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ExperimentStatusEvent {
    id: ExperimentStatusEventId,
    experiment_id: ExperimentId,
    status: ExperimentStatus,
    occurred_at: i64,
    actor_id: Option<String>,
    inner: cultureops_laboratory::ExperimentStatusEvent,
}

impl ExperimentStatusEvent {
    pub fn new(
        id: ExperimentStatusEventId,
        experiment_id: ExperimentId,
        status: ExperimentStatus,
        occurred_at: i64,
        actor_id: Option<String>,
    ) -> Result<Self, DomainError> {
        let inner = cultureops_laboratory::ExperimentStatusEvent::new(
            cultureops_laboratory::ExperimentStatusEventId::parse(id.as_str())
                .map_err(map_laboratory_status_error)?,
            cultureops_laboratory::ExperimentId::parse(experiment_id.as_str())
                .map_err(map_laboratory_experiment_error)?,
            to_laboratory_experiment_status(status),
            occurred_at,
            actor_id.clone(),
        )
        .map_err(map_laboratory_status_error)?;
        Ok(Self {
            id,
            experiment_id,
            status,
            occurred_at,
            actor_id,
            inner,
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
    inner: cultureops_laboratory::ExperimentStatusRegister,
}

impl ExperimentStatusRegister {
    pub fn new(
        events: Vec<ExperimentStatusEvent>,
        experiments: &ExperimentRegister,
    ) -> Result<Self, DomainError> {
        let inner_events = events.iter().map(|event| event.inner.clone()).collect();
        let inner =
            cultureops_laboratory::ExperimentStatusRegister::new(inner_events, &experiments.inner)
                .map_err(map_laboratory_status_error)?;
        Ok(Self { events, inner })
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
        let inner_id = cultureops_laboratory::ExperimentId::parse(experiment_id.as_str())
            .map_err(map_laboratory_experiment_error)?;
        self.inner
            .status(&inner_id, &experiments.inner)
            .map(from_laboratory_experiment_status)
            .map_err(map_laboratory_experiment_error)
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
                    cultureops_mycology::MycologyCatalogError::SpeciesNotFound {
                        strain,
                        species,
                    } => DomainError::SpeciesNotFound { strain, species },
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
    laboratory: cultureops_laboratory::MaterialLotRegister,
}

impl MaterialLotRegister {
    /// Compatibility constructor for callers that still hold a combined
    /// CultureRegister. New code should pass Laboratory's catalogue directly.
    pub fn new(lots: Vec<MaterialLot>, materials: &CultureRegister) -> Result<Self, DomainError> {
        let catalog = cultureops_laboratory::MaterialRegister::new(
            materials
                .materials()
                .iter()
                .map(|material| {
                    cultureops_laboratory::Material::new(
                        material.id.as_str(),
                        material.name.clone(),
                        match material.category {
                            MaterialCategory::CultureMedium => {
                                cultureops_laboratory::MaterialCategory::CultureMedium
                            }
                            MaterialCategory::Substrate => {
                                cultureops_laboratory::MaterialCategory::Substrate
                            }
                            MaterialCategory::Spawn => {
                                cultureops_laboratory::MaterialCategory::Spawn
                            }
                            MaterialCategory::Tissue => {
                                cultureops_laboratory::MaterialCategory::Tissue
                            }
                            MaterialCategory::Reagent => {
                                cultureops_laboratory::MaterialCategory::Reagent
                            }
                            MaterialCategory::Other => {
                                cultureops_laboratory::MaterialCategory::Other
                            }
                        },
                    )
                    .map_err(|error| match error {
                        cultureops_laboratory::MaterialRegisterError::InvalidIdentifier => {
                            DomainError::InvalidIdentifier
                        }
                        cultureops_laboratory::MaterialRegisterError::InvalidName => {
                            DomainError::InvalidMaterialName
                        }
                        cultureops_laboratory::MaterialRegisterError::DuplicateMaterialId => {
                            DomainError::DuplicateMaterialId
                        }
                        cultureops_laboratory::MaterialRegisterError::MaterialNotFound => {
                            DomainError::MaterialNotFound
                        }
                    })
                })
                .collect::<Result<Vec<_>, _>>()?,
        )
        .map_err(|error| match error {
            cultureops_laboratory::MaterialRegisterError::InvalidIdentifier => {
                DomainError::InvalidIdentifier
            }
            cultureops_laboratory::MaterialRegisterError::InvalidName => {
                DomainError::InvalidMaterialName
            }
            cultureops_laboratory::MaterialRegisterError::DuplicateMaterialId => {
                DomainError::DuplicateMaterialId
            }
            cultureops_laboratory::MaterialRegisterError::MaterialNotFound => {
                DomainError::MaterialNotFound
            }
        })?;
        Self::from_catalog(lots, &catalog)
    }

    /// Constructs a lot register from Laboratory's catalogue alone. This is
    /// the decoupled path and does not require biological/Mycology state.
    pub fn from_catalog(
        lots: Vec<MaterialLot>,
        materials: &cultureops_laboratory::MaterialRegister,
    ) -> Result<Self, DomainError> {
        let laboratory_lots = lots
            .iter()
            .map(|lot| {
                cultureops_laboratory::MaterialLot::new(
                    lot.id.as_str(),
                    lot.material_id.as_str(),
                    lot.lot_code.clone(),
                    lot.received_at,
                    lot.expires_at,
                    lot.quantity,
                    lot.unit_code.clone(),
                )
                .map_err(map_material_lot_error)
            })
            .collect::<Result<Vec<_>, _>>()?;

        let laboratory =
            cultureops_laboratory::MaterialLotRegister::new(laboratory_lots, materials)
                .map_err(map_material_lot_error)?;

        let mut positions = HashMap::with_capacity(lots.len());
        for (position, lot) in lots.iter().enumerate() {
            positions.insert(lot.id.clone(), position);
        }

        Ok(Self {
            lots,
            positions,
            laboratory,
        })
    }

    /// Exposes the canonical Laboratory register to transitional Core adapters.
    pub fn laboratory_register(&self) -> &cultureops_laboratory::MaterialLotRegister {
        &self.laboratory
    }

    pub fn lots(&self) -> &[MaterialLot] {
        &self.lots
    }

    pub fn lot(&self, id: &MaterialLotId) -> Result<&MaterialLot, DomainError> {
        let laboratory_id = cultureops_laboratory::MaterialLotId::parse(id.as_str())
            .map_err(map_material_lot_error)?;
        self.laboratory
            .lot(&laboratory_id)
            .map_err(map_material_lot_error)?;
        self.positions
            .get(id)
            .map(|position| &self.lots[*position])
            .ok_or(DomainError::MaterialLotNotFound)
    }
}

fn map_material_lot_error(error: cultureops_laboratory::MaterialLotRegisterError) -> DomainError {
    match error {
        cultureops_laboratory::MaterialLotRegisterError::InvalidIdentifier
        | cultureops_laboratory::MaterialLotRegisterError::InvalidMaterialId => {
            DomainError::InvalidIdentifier
        }
        cultureops_laboratory::MaterialLotRegisterError::InvalidLotCode => {
            DomainError::InvalidMaterialLotCode
        }
        cultureops_laboratory::MaterialLotRegisterError::InvalidQuantity => {
            DomainError::InvalidMaterialLotQuantity
        }
        cultureops_laboratory::MaterialLotRegisterError::InvalidUnit => {
            DomainError::InvalidMaterialLotUnit
        }
        cultureops_laboratory::MaterialLotRegisterError::ExpiryBeforeReceipt => {
            DomainError::MaterialLotExpiryBeforeReceipt
        }
        cultureops_laboratory::MaterialLotRegisterError::DuplicateLotId => {
            DomainError::DuplicateMaterialLotId
        }
        cultureops_laboratory::MaterialLotRegisterError::MaterialNotFound => {
            DomainError::MaterialNotFound
        }
        cultureops_laboratory::MaterialLotRegisterError::LotNotFound => {
            DomainError::MaterialLotNotFound
        }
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
        Self::from_mycology(links, &cultures.biological, lots)
    }

    pub fn from_mycology(
        links: Vec<CultureMaterialLotLink>,
        cultures: &MycologyCultureRegister,
        lots: &MaterialLotRegister,
    ) -> Result<Self, DomainError> {
        let mut unique = HashSet::with_capacity(links.len());
        for link in &links {
            if !unique.insert(link.clone()) {
                return Err(DomainError::DuplicateCultureMaterialLotLink);
            }
            let culture = cultures
                .culture(&link.culture_id)
                .map_err(|_| DomainError::CultureNotFound)?;
            let lot = lots
                .lot(&link.lot_id)
                .map_err(|_| DomainError::LinkedMaterialLotNotFound(link.lot_id.clone()))?;
            if culture.material_id.as_str() != lot.material_id.as_str() {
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
        let laboratory_kind = match kind {
            StockMovementKind::Consumed => cultureops_laboratory::StockMovementKind::Consumed,
            StockMovementKind::Lost => cultureops_laboratory::StockMovementKind::Lost,
            StockMovementKind::Adjustment => cultureops_laboratory::StockMovementKind::Adjustment,
        };
        cultureops_laboratory::StockMovement::new(
            id.as_str(),
            lot_id.as_str(),
            laboratory_kind,
            quantity_delta,
            occurred_at,
            reason.clone(),
        )
        .map_err(|error| match error {
            cultureops_laboratory::StockMovementError::InvalidIdentifier
            | cultureops_laboratory::StockMovementError::InvalidLotId => {
                DomainError::InvalidIdentifier
            }
            cultureops_laboratory::StockMovementError::InvalidDelta => {
                DomainError::InvalidStockMovementDelta
            }
            cultureops_laboratory::StockMovementError::InvalidAdjustmentReason => {
                DomainError::InvalidStockMovementReason
            }
            _ => DomainError::InvalidIdentifier,
        })?;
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
    laboratory: cultureops_laboratory::StockLedger,
}

impl StockLedger {
    pub fn new(
        mut movements: Vec<StockMovement>,
        lots: &MaterialLotRegister,
    ) -> Result<Self, DomainError> {
        let laboratory_movements = movements
            .iter()
            .map(|movement| {
                let kind = match movement.kind {
                    StockMovementKind::Consumed => {
                        cultureops_laboratory::StockMovementKind::Consumed
                    }
                    StockMovementKind::Lost => cultureops_laboratory::StockMovementKind::Lost,
                    StockMovementKind::Adjustment => {
                        cultureops_laboratory::StockMovementKind::Adjustment
                    }
                };
                cultureops_laboratory::StockMovement::new(
                    movement.id.as_str(),
                    movement.lot_id.as_str(),
                    kind,
                    movement.quantity_delta,
                    movement.occurred_at,
                    movement.reason.clone(),
                )
                .map_err(|error| match error {
                    cultureops_laboratory::StockMovementError::InvalidDelta => {
                        DomainError::InvalidStockMovementDelta
                    }
                    cultureops_laboratory::StockMovementError::InvalidAdjustmentReason => {
                        DomainError::InvalidStockMovementReason
                    }
                    _ => DomainError::InvalidIdentifier,
                })
            })
            .collect::<Result<Vec<_>, _>>()?;
        for movement in &movements {
            let laboratory_lot_id =
                cultureops_laboratory::MaterialLotId::parse(movement.lot_id.as_str())
                    .map_err(|_| DomainError::LinkedMaterialLotNotFound(movement.lot_id.clone()))?;
            if lots.laboratory_register().lot(&laboratory_lot_id).is_err() {
                return Err(DomainError::LinkedMaterialLotNotFound(
                    movement.lot_id.clone(),
                ));
            }
        }
        let laboratory = cultureops_laboratory::StockLedger::new(
            laboratory_movements,
            lots.laboratory_register(),
        )
        .map_err(|error| match error {
            cultureops_laboratory::StockMovementError::DuplicateMovementId => {
                DomainError::DuplicateStockMovementId
            }
            cultureops_laboratory::StockMovementError::LotNotFound => {
                DomainError::MaterialLotNotFound
            }
            cultureops_laboratory::StockMovementError::MovementBeforeReceipt => {
                DomainError::StockMovementBeforeReceipt
            }
            cultureops_laboratory::StockMovementError::BalanceWouldBecomeNegative => {
                DomainError::StockBalanceWouldBecomeNegative
            }
            _ => DomainError::InvalidIdentifier,
        })?;
        movements.sort_by_key(|movement| movement.occurred_at);
        Ok(Self {
            movements,
            laboratory,
        })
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
        let laboratory_id = cultureops_laboratory::MaterialLotId::parse(lot_id.as_str())
            .map_err(|_| DomainError::MaterialLotNotFound)?;
        self.laboratory
            .balance_at(&laboratory_id, lots.laboratory_register(), at)
            .map_err(|_| DomainError::MaterialLotNotFound)
    }

    pub fn balance(
        &self,
        lot_id: &MaterialLotId,
        lots: &MaterialLotRegister,
    ) -> Result<f64, DomainError> {
        let laboratory_id = cultureops_laboratory::MaterialLotId::parse(lot_id.as_str())
            .map_err(|_| DomainError::MaterialLotNotFound)?;
        self.laboratory
            .balance(&laboratory_id, lots.laboratory_register())
            .map_err(|_| DomainError::MaterialLotNotFound)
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
        let laboratory_event = cultureops_laboratory::StockReservationEvent::new(
            cultureops_laboratory::StockReservationEventId::parse(id.as_str())
                .map_err(|_| DomainError::InvalidIdentifier)?,
            cultureops_laboratory::StockReservationId::parse(reservation_id.as_str())
                .map_err(|_| DomainError::InvalidIdentifier)?,
            cultureops_laboratory::MaterialLotId::parse(lot_id.as_str())
                .map_err(|_| DomainError::InvalidIdentifier)?,
            match kind {
                StockReservationEventKind::Reserved => {
                    cultureops_laboratory::StockReservationEventKind::Reserved
                }
                StockReservationEventKind::Released => {
                    cultureops_laboratory::StockReservationEventKind::Released
                }
            },
            quantity,
            occurred_at,
        );
        laboratory_event.map_err(|error| match error {
            cultureops_laboratory::StockReservationError::InvalidQuantity => {
                DomainError::InvalidStockReservationQuantity
            }
            _ => DomainError::InvalidIdentifier,
        })?;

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
    laboratory: cultureops_laboratory::StockReservationRegister,
}

impl StockReservationRegister {
    pub fn new(
        mut events: Vec<StockReservationEvent>,
        lots: &MaterialLotRegister,
        stock: &StockLedger,
    ) -> Result<Self, DomainError> {
        let mut laboratory_events = Vec::with_capacity(events.len());
        for event in &events {
            let lot_id = cultureops_laboratory::MaterialLotId::parse(event.lot_id.as_str())
                .map_err(|_| DomainError::LinkedMaterialLotNotFound(event.lot_id.clone()))?;
            if lots.laboratory_register().lot(&lot_id).is_err() {
                return Err(DomainError::LinkedMaterialLotNotFound(event.lot_id.clone()));
            }
            laboratory_events.push(
                cultureops_laboratory::StockReservationEvent::new(
                    cultureops_laboratory::StockReservationEventId::parse(event.id.as_str())
                        .map_err(|_| DomainError::InvalidIdentifier)?,
                    cultureops_laboratory::StockReservationId::parse(event.reservation_id.as_str())
                        .map_err(|_| DomainError::InvalidIdentifier)?,
                    lot_id,
                    match event.kind {
                        StockReservationEventKind::Reserved => {
                            cultureops_laboratory::StockReservationEventKind::Reserved
                        }
                        StockReservationEventKind::Released => {
                            cultureops_laboratory::StockReservationEventKind::Released
                        }
                    },
                    event.quantity,
                    event.occurred_at,
                )
                .map_err(|error| match error {
                    cultureops_laboratory::StockReservationError::InvalidQuantity => {
                        DomainError::InvalidStockReservationQuantity
                    }
                    _ => DomainError::InvalidIdentifier,
                })?,
            );
        }

        let laboratory = cultureops_laboratory::StockReservationRegister::new(
            laboratory_events,
            lots.laboratory_register(),
            &stock.laboratory,
        )
        .map_err(map_laboratory_stock_reservation_error)?;
        events.sort_by_key(|event| event.occurred_at);
        Ok(Self { events, laboratory })
    }

    pub fn events(&self) -> &[StockReservationEvent] {
        &self.events
    }

    pub fn reserved_quantity(&self, lot_id: &MaterialLotId) -> f64 {
        let Ok(laboratory_id) = cultureops_laboratory::MaterialLotId::parse(lot_id.as_str()) else {
            return 0.0;
        };
        self.laboratory.reserved_quantity(&laboratory_id)
    }

    pub fn available_quantity(
        &self,
        lot_id: &MaterialLotId,
        lots: &MaterialLotRegister,
        stock: &StockLedger,
    ) -> Result<f64, DomainError> {
        let laboratory_id = cultureops_laboratory::MaterialLotId::parse(lot_id.as_str())
            .map_err(|_| DomainError::MaterialLotNotFound)?;
        self.laboratory
            .available_quantity(
                &laboratory_id,
                lots.laboratory_register(),
                &stock.laboratory,
            )
            .map_err(map_laboratory_stock_reservation_error)
    }

    pub fn is_active(&self, reservation_id: &StockReservationId) -> bool {
        let Ok(laboratory_id) =
            cultureops_laboratory::StockReservationId::parse(reservation_id.as_str())
        else {
            return false;
        };
        self.laboratory.is_active(&laboratory_id)
    }

    pub fn active_reservation_at(
        &self,
        reservation_id: &StockReservationId,
        at: i64,
    ) -> Option<(MaterialLotId, f64)> {
        let laboratory_id =
            cultureops_laboratory::StockReservationId::parse(reservation_id.as_str()).ok()?;
        let (lot_id, quantity) = self.laboratory.active_reservation_at(&laboratory_id, at)?;
        Some((MaterialLotId::parse(lot_id.as_str()).ok()?, quantity))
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
        cultureops_laboratory::StockAllocationEvent::new(
            cultureops_laboratory::StockAllocationEventId::parse(id.as_str())
                .map_err(|_| DomainError::InvalidIdentifier)?,
            cultureops_laboratory::StockAllocationId::parse(allocation_id.as_str())
                .map_err(|_| DomainError::InvalidIdentifier)?,
            cultureops_laboratory::StockReservationId::parse(reservation_id.as_str())
                .map_err(|_| DomainError::InvalidIdentifier)?,
            cultureops_laboratory::ProductionOperationId::parse(operation_id.as_str())
                .map_err(|_| DomainError::InvalidIdentifier)?,
            match kind {
                StockAllocationEventKind::Allocated => {
                    cultureops_laboratory::StockAllocationEventKind::Allocated
                }
                StockAllocationEventKind::Released => {
                    cultureops_laboratory::StockAllocationEventKind::Released
                }
            },
            quantity,
            occurred_at,
        )
        .map_err(|error| match error {
            cultureops_laboratory::StockAllocationError::InvalidQuantity => {
                DomainError::InvalidStockAllocationQuantity
            }
            _ => DomainError::InvalidIdentifier,
        })?;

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
    laboratory: cultureops_laboratory::StockAllocationRegister,
}

impl StockAllocationRegister {
    pub fn new(
        mut events: Vec<StockAllocationEvent>,
        reservations: &StockReservationRegister,
    ) -> Result<Self, DomainError> {
        let laboratory_events = events
            .iter()
            .map(|event| {
                cultureops_laboratory::StockAllocationEvent::new(
                    cultureops_laboratory::StockAllocationEventId::parse(event.id.as_str())
                        .map_err(|_| DomainError::InvalidIdentifier)?,
                    cultureops_laboratory::StockAllocationId::parse(event.allocation_id.as_str())
                        .map_err(|_| DomainError::InvalidIdentifier)?,
                    cultureops_laboratory::StockReservationId::parse(event.reservation_id.as_str())
                        .map_err(|_| DomainError::InvalidIdentifier)?,
                    cultureops_laboratory::ProductionOperationId::parse(
                        event.operation_id.as_str(),
                    )
                    .map_err(|_| DomainError::InvalidIdentifier)?,
                    match event.kind {
                        StockAllocationEventKind::Allocated => {
                            cultureops_laboratory::StockAllocationEventKind::Allocated
                        }
                        StockAllocationEventKind::Released => {
                            cultureops_laboratory::StockAllocationEventKind::Released
                        }
                    },
                    event.quantity,
                    event.occurred_at,
                )
                .map_err(|error| match error {
                    cultureops_laboratory::StockAllocationError::InvalidQuantity => {
                        DomainError::InvalidStockAllocationQuantity
                    }
                    _ => DomainError::InvalidIdentifier,
                })
            })
            .collect::<Result<Vec<_>, _>>()?;

        let laboratory = cultureops_laboratory::StockAllocationRegister::new(
            laboratory_events,
            &reservations.laboratory,
        )
        .map_err(map_laboratory_stock_allocation_error)?;
        events.sort_by_key(|event| event.occurred_at);
        Ok(Self { events, laboratory })
    }

    pub fn events(&self) -> &[StockAllocationEvent] {
        &self.events
    }

    pub fn allocated_quantity(&self, operation_id: &ProductionOperationId) -> f64 {
        let Ok(laboratory_id) =
            cultureops_laboratory::ProductionOperationId::parse(operation_id.as_str())
        else {
            return 0.0;
        };
        self.laboratory.allocated_quantity(&laboratory_id)
    }

    pub fn allocations_for_operation(
        &self,
        operation_id: &ProductionOperationId,
    ) -> Vec<&StockAllocationEvent> {
        let Ok(laboratory_id) =
            cultureops_laboratory::ProductionOperationId::parse(operation_id.as_str())
        else {
            return Vec::new();
        };
        let active_ids: HashSet<&str> = self
            .laboratory
            .allocations_for_operation(&laboratory_id)
            .iter()
            .map(|event| event.id().as_str())
            .collect();
        self.events
            .iter()
            .filter(|event| {
                event.kind == StockAllocationEventKind::Allocated
                    && &event.operation_id == operation_id
                    && active_ids.contains(event.id.as_str())
            })
            .collect()
    }

    pub fn allocated_from_reservation(&self, reservation_id: &StockReservationId) -> f64 {
        let Ok(laboratory_id) =
            cultureops_laboratory::StockReservationId::parse(reservation_id.as_str())
        else {
            return 0.0;
        };
        self.laboratory.allocated_from_reservation(&laboratory_id)
    }
}

fn map_laboratory_stock_movement_error(
    error: cultureops_laboratory::StockMovementError,
) -> DomainError {
    match error {
        cultureops_laboratory::StockMovementError::InvalidIdentifier
        | cultureops_laboratory::StockMovementError::InvalidLotId => DomainError::InvalidIdentifier,
        cultureops_laboratory::StockMovementError::InvalidDelta => {
            DomainError::InvalidStockMovementDelta
        }
        cultureops_laboratory::StockMovementError::InvalidAdjustmentReason => {
            DomainError::InvalidStockMovementReason
        }
        cultureops_laboratory::StockMovementError::DuplicateMovementId => {
            DomainError::DuplicateStockMovementId
        }
        cultureops_laboratory::StockMovementError::LotNotFound => DomainError::MaterialLotNotFound,
        cultureops_laboratory::StockMovementError::MovementBeforeReceipt => {
            DomainError::StockMovementBeforeReceipt
        }
        cultureops_laboratory::StockMovementError::BalanceWouldBecomeNegative => {
            DomainError::StockBalanceWouldBecomeNegative
        }
    }
}

fn map_laboratory_stock_reservation_error(
    error: cultureops_laboratory::StockReservationError,
) -> DomainError {
    match error {
        cultureops_laboratory::StockReservationError::InvalidIdentifier => {
            DomainError::InvalidIdentifier
        }
        cultureops_laboratory::StockReservationError::InvalidQuantity => {
            DomainError::InvalidStockReservationQuantity
        }
        cultureops_laboratory::StockReservationError::DuplicateEventId => {
            DomainError::DuplicateStockReservationEventId
        }
        cultureops_laboratory::StockReservationError::DuplicateReservationId => {
            DomainError::DuplicateStockReservationId
        }
        cultureops_laboratory::StockReservationError::LotNotFound => {
            DomainError::MaterialLotNotFound
        }
        cultureops_laboratory::StockReservationError::MovementBeforeReceipt => {
            DomainError::StockMovementBeforeReceipt
        }
        cultureops_laboratory::StockReservationError::ReservationNotActive => {
            DomainError::StockReservationNotActive
        }
        cultureops_laboratory::StockReservationError::LotMismatch => {
            DomainError::StockReservationLotMismatch
        }
        cultureops_laboratory::StockReservationError::ExceedsAvailable => {
            DomainError::StockReservationExceedsAvailable
        }
        cultureops_laboratory::StockReservationError::Stock(error) => {
            map_laboratory_stock_movement_error(error)
        }
    }
}

fn map_laboratory_stock_allocation_error(
    error: cultureops_laboratory::StockAllocationError,
) -> DomainError {
    match error {
        cultureops_laboratory::StockAllocationError::InvalidIdentifier => {
            DomainError::InvalidIdentifier
        }
        cultureops_laboratory::StockAllocationError::InvalidQuantity => {
            DomainError::InvalidStockAllocationQuantity
        }
        cultureops_laboratory::StockAllocationError::DuplicateEventId => {
            DomainError::DuplicateStockAllocationEventId
        }
        cultureops_laboratory::StockAllocationError::DuplicateAllocationId => {
            DomainError::DuplicateStockAllocationId
        }
        cultureops_laboratory::StockAllocationError::ReservationNotActive => {
            DomainError::StockAllocationReservationNotActive
        }
        cultureops_laboratory::StockAllocationError::ExceedsReservation => {
            DomainError::StockAllocationExceedsReservation
        }
        cultureops_laboratory::StockAllocationError::OperationMismatch => {
            DomainError::StockAllocationOperationMismatch
        }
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

/// Biological observation types are implemented in Mycology; this façade preserves the
/// existing application-core API while callers migrate to domain-specific ports.
pub use cultureops_mycology::{ObservationKind, ObservationTarget};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ObservationRecord {
    biological: cultureops_mycology::ObservationRecord,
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
        let biological = cultureops_mycology::ObservationRecord::new(
            id,
            target,
            kind,
            value,
            observed_at,
            observer_id,
        )
        .map_err(|error| match error {
            MycologyObservationError::InvalidObservationId => DomainError::InvalidIdentifier,
            MycologyObservationError::InvalidValue => DomainError::InvalidObservationValue,
            MycologyObservationError::InvalidObserverId => DomainError::InvalidActorIdentifier,
        })?;
        Ok(Self { biological })
    }

    pub fn id(&self) -> &ObservationId {
        self.biological.id()
    }
    pub fn target(&self) -> &ObservationTarget {
        self.biological.target()
    }
    pub fn kind(&self) -> ObservationKind {
        self.biological.kind()
    }
    pub fn value(&self) -> &str {
        self.biological.value()
    }
    pub fn observed_at(&self) -> i64 {
        self.biological.observed_at()
    }
    pub fn observer_id(&self) -> Option<&str> {
        self.biological.observer_id()
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ObservationRegister {
    observations: Vec<ObservationRecord>,
    biological: MycologyObservationRegister,
}

impl ObservationRegister {
    pub fn new(
        observations: Vec<ObservationRecord>,
        cultures: &CultureRegister,
        samples: &SampleRegister,
    ) -> Result<Self, DomainError> {
        Self::from_mycology(observations, &cultures.biological, &samples.biological)
    }

    pub fn from_mycology(
        observations: Vec<ObservationRecord>,
        cultures: &MycologyCultureRegister,
        samples: &MycologySampleRegister,
    ) -> Result<Self, DomainError> {
        let biological_records = observations
            .iter()
            .map(|item| item.biological.clone())
            .collect();
        let biological = MycologyObservationRegister::new(biological_records, cultures, samples)
            .map_err(|error| match error {
                MycologyObservationRegisterError::DuplicateObservationId => {
                    DomainError::DuplicateObservationId
                }
                MycologyObservationRegisterError::CultureNotFound {
                    observation,
                    culture,
                } => DomainError::ObservationCultureNotFound {
                    observation,
                    culture,
                },
                MycologyObservationRegisterError::SampleNotFound {
                    observation,
                    sample,
                } => DomainError::ObservationSampleNotFound {
                    observation,
                    sample,
                },
                MycologyObservationRegisterError::ObservationNotFound => {
                    DomainError::ObservationNotFound
                }
            })?;
        Ok(Self {
            observations,
            biological,
        })
    }

    pub fn observations(&self) -> &[ObservationRecord] {
        &self.observations
    }

    pub fn for_target(&self, target: &ObservationTarget) -> Vec<&ObservationRecord> {
        self.biological
            .for_target(target)
            .iter()
            .filter_map(|item| {
                self.observations
                    .iter()
                    .find(|stored| stored.id() == item.id())
            })
            .collect()
    }

    pub fn observation(&self, id: &ObservationId) -> Result<&ObservationRecord, DomainError> {
        self.biological
            .observation(id)
            .map_err(|_| DomainError::ObservationNotFound)?;
        self.observations
            .iter()
            .find(|item| item.id() == id)
            .ok_or(DomainError::ObservationNotFound)
    }
}

/// Compatibility façade over the Laboratory-owned numeric measurement record.
/// Biological target resolution remains in this transitional Core register.
#[derive(Clone, Debug, PartialEq)]
pub struct MeasurementRecord {
    id: MeasurementId,
    target: ObservationTarget,
    measured_at: i64,
    laboratory: cultureops_laboratory::MeasurementRecord,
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
        let subject = match &target {
            ObservationTarget::Culture(id) => {
                cultureops_laboratory::MeasurementSubject::culture(id.as_str())
            }
            ObservationTarget::Sample(id) => {
                cultureops_laboratory::MeasurementSubject::sample(id.as_str())
            }
        }
        .map_err(|error| match error {
            cultureops_laboratory::MeasurementSubjectError::InvalidIdentifier => {
                DomainError::InvalidIdentifier
            }
            cultureops_laboratory::MeasurementSubjectError::InvalidVersion => {
                DomainError::InvalidIdentifier
            }
        })?;
        let laboratory = cultureops_laboratory::MeasurementRecord::new(
            id.as_str(),
            subject,
            variable_code,
            value,
            unit_code,
            measured_at,
            method_code,
            instrument_id,
        )
        .map_err(|error| match error {
            cultureops_laboratory::MeasurementRecordError::InvalidIdentifier => {
                DomainError::InvalidIdentifier
            }
            cultureops_laboratory::MeasurementRecordError::InvalidVariableCode => {
                DomainError::InvalidMeasurementVariable
            }
            cultureops_laboratory::MeasurementRecordError::InvalidUnitCode => {
                DomainError::InvalidMeasurementUnit
            }
            cultureops_laboratory::MeasurementRecordError::NonFiniteValue => {
                DomainError::InvalidMeasurementValue
            }
            cultureops_laboratory::MeasurementRecordError::InvalidMethodCode => {
                DomainError::InvalidMeasurementMethod
            }
            cultureops_laboratory::MeasurementRecordError::InvalidInstrumentId => {
                DomainError::InvalidMeasurementInstrument
            }
        })?;
        Ok(Self {
            id,
            target,
            measured_at,
            laboratory,
        })
    }

    pub fn id(&self) -> &MeasurementId {
        &self.id
    }
    pub fn target(&self) -> &ObservationTarget {
        &self.target
    }
    pub fn variable_code(&self) -> &str {
        self.laboratory.variable_code()
    }
    pub fn value(&self) -> f64 {
        self.laboratory.value()
    }
    pub fn unit_code(&self) -> &str {
        self.laboratory.unit_code()
    }
    pub fn measured_at(&self) -> i64 {
        self.measured_at
    }
    pub fn method_code(&self) -> Option<&str> {
        self.laboratory.method_code()
    }
    pub fn instrument_id(&self) -> Option<&str> {
        self.laboratory.instrument_id()
    }
}

/// Compatibility façade: Core resolves biological references, Laboratory validates
/// uniqueness and owns chronological measurement queries.
#[derive(Clone, Debug, PartialEq)]
pub struct MeasurementRegister {
    measurements: Vec<MeasurementRecord>,
    laboratory: cultureops_laboratory::MeasurementRegister,
}

impl MeasurementRegister {
    pub fn new(
        measurements: Vec<MeasurementRecord>,
        cultures: &CultureRegister,
        samples: &SampleRegister,
    ) -> Result<Self, DomainError> {
        Self::from_mycology(measurements, &cultures.biological, &samples.biological)
    }

    pub fn from_mycology(
        measurements: Vec<MeasurementRecord>,
        cultures: &MycologyCultureRegister,
        samples: &MycologySampleRegister,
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
        let laboratory = cultureops_laboratory::MeasurementRegister::new(
            measurements
                .iter()
                .map(|item| item.laboratory.clone())
                .collect(),
        )
        .map_err(|error| match error {
            cultureops_laboratory::MeasurementRegisterError::DuplicateMeasurementId => {
                DomainError::DuplicateMeasurementId
            }
        })?;
        Ok(Self {
            measurements,
            laboratory,
        })
    }

    pub fn measurements(&self) -> &[MeasurementRecord] {
        &self.measurements
    }

    /// Delegates stable chronological ordering to Laboratory.
    pub fn for_target(&self, target: &ObservationTarget) -> Vec<&MeasurementRecord> {
        let subject = match target {
            ObservationTarget::Culture(id) => {
                cultureops_laboratory::MeasurementSubject::culture(id.as_str())
            }
            ObservationTarget::Sample(id) => {
                cultureops_laboratory::MeasurementSubject::sample(id.as_str())
            }
        };
        let Ok(subject) = subject else {
            return Vec::new();
        };
        self.laboratory
            .for_subject(&subject)
            .iter()
            .filter_map(|item| {
                self.measurements
                    .iter()
                    .find(|stored| stored.id.as_str() == item.id())
            })
            .collect()
    }
}

impl std::error::Error for DomainError {}

/// Compatibility façade preserving the legacy core error surface.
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
        assert_eq!(
            CultureId::parse("   "),
            Err(MycologyIdError::InvalidCultureId)
        );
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
            material_id: MaterialReference::new(material_id).unwrap(),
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
    fn culture_register_can_build_biological_state_without_laboratory_catalog() {
        let register = CultureRegister::from_biological(
            valid_catalog(),
            vec![culture_record(
                "CUL-001",
                "STR-001",
                "MAT-EXTERNAL",
                None,
                0,
            )],
        )
        .unwrap();

        assert_eq!(register.cultures().len(), 1);
        assert_eq!(
            register
                .culture(&CultureId::parse("CUL-001").unwrap())
                .unwrap()
                .material_id
                .as_str(),
            "MAT-EXTERNAL"
        );
        assert!(register.materials().is_empty());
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
    fn event_log_can_be_built_from_mycology_register_without_core_facade() {
        let register = culture_register_for_events();
        let log = EventLog::from_biological(
            vec![culture_event(
                "EV-DIRECT",
                "CUL-001",
                CultureEventKind::Created,
                100,
                None,
            )],
            &register.biological,
        )
        .unwrap();

        assert_eq!(
            log.event(&EventId::parse("EV-DIRECT").unwrap())
                .unwrap()
                .culture_id()
                .as_str(),
            "CUL-001"
        );
    }

    #[test]
    fn event_log_legacy_and_canonical_constructors_are_equivalent() {
        let register = culture_register_for_events();
        let events = vec![
            culture_event(
                "EV-PARITY-2",
                "CUL-001",
                CultureEventKind::Transferred,
                200,
                None,
            ),
            culture_event(
                "EV-PARITY-1",
                "CUL-001",
                CultureEventKind::Created,
                100,
                None,
            ),
        ];

        let legacy = EventLog::new(events.clone(), &register).unwrap();
        let canonical = EventLog::from_biological(events, &register.biological).unwrap();

        assert_eq!(legacy, canonical);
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
    fn sample_register_legacy_and_canonical_constructors_are_equivalent() {
        let combined = culture_register_for_events();
        let records = vec![sample("S-CANON", "CUL-001", None, 100)];

        let legacy = SampleRegister::new(records.clone(), &combined).unwrap();
        let canonical = SampleRegister::from_mycology(records, &combined.biological).unwrap();

        assert_eq!(legacy, canonical);
        assert_eq!(
            canonical
                .sample(&SampleId::parse("S-CANON").unwrap())
                .unwrap()
                .culture_id(),
            &CultureId::parse("CUL-001").unwrap()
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

/// Compatibility façade preserving the original core sample API.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SampleRegister {
    biological: MycologySampleRegister,
}

impl SampleRegister {
    pub fn new(
        samples: Vec<SampleRecord>,
        cultures: &CultureRegister,
    ) -> Result<Self, DomainError> {
        Self::from_mycology(samples, &cultures.biological)
    }

    pub fn from_mycology(
        samples: Vec<SampleRecord>,
        cultures: &MycologyCultureRegister,
    ) -> Result<Self, DomainError> {
        let biological =
            MycologySampleRegister::new(samples, cultures).map_err(|error| match error {
                MycologySampleRegisterError::DuplicateSampleId => DomainError::DuplicateSampleId,
                MycologySampleRegisterError::CultureNotFound { sample, culture } => {
                    DomainError::SampleCultureNotFound { sample, culture }
                }
                MycologySampleRegisterError::ParentNotFound { sample, parent } => {
                    DomainError::SampleParentNotFound { sample, parent }
                }
                MycologySampleRegisterError::ParentCultureMismatch { sample, parent } => {
                    DomainError::SampleParentCultureMismatch { sample, parent }
                }
                MycologySampleRegisterError::LineageCycle => DomainError::SampleLineageCycle,
                MycologySampleRegisterError::SampleNotFound => DomainError::CultureNotFound,
            })?;
        Ok(Self { biological })
    }

    pub fn samples(&self) -> &[SampleRecord] {
        self.biological.samples()
    }

    pub fn samples_for_culture(&self, culture_id: &CultureId) -> Vec<&SampleRecord> {
        self.biological.samples_for_culture(culture_id)
    }

    pub fn sample(&self, id: &SampleId) -> Result<&SampleRecord, DomainError> {
        self.biological
            .sample(id)
            .map_err(|_| DomainError::SampleNotFound(id.clone()))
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
        material_id: MaterialReference::new(material_id).unwrap(),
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
                material_id: MaterialReference::new("M-1").unwrap(),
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
    fn observation_register_legacy_and_canonical_constructors_are_equivalent() {
        let cultures = culture_register();
        let samples = SampleRegister::new(vec![], &cultures).unwrap();
        let records = vec![observation(
            "O-CANON",
            ObservationTarget::Culture(CultureId::parse("C-1").unwrap()),
            "white aerial mycelium",
            20,
        )];

        let legacy = ObservationRegister::new(records.clone(), &cultures, &samples).unwrap();
        let canonical =
            ObservationRegister::from_mycology(records, &cultures.biological, &samples.biological)
                .unwrap();

        assert_eq!(legacy, canonical);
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
                material_id: MaterialReference::new("M-1").unwrap(),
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
    fn measurement_register_legacy_and_canonical_constructors_are_equivalent() {
        let cultures = culture_register();
        let samples = SampleRegister::new(vec![], &cultures).unwrap();
        let records = vec![measurement("M-CANON", 24.5, "Cel", 10)];

        let legacy = MeasurementRegister::new(records.clone(), &cultures, &samples).unwrap();
        let canonical =
            MeasurementRegister::from_mycology(records, &cultures.biological, &samples.biological)
                .unwrap();

        assert_eq!(legacy, canonical);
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
                    material_id: MaterialReference::new("MAT-E").unwrap(),
                    parent_id: None,
                    generation: 0,
                },
                CultureRecord {
                    id: CultureId::parse("CUL-E2").unwrap(),
                    strain_id: StrainId::parse("ST-E").unwrap(),
                    material_id: MaterialReference::new("MAT-E").unwrap(),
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
    fn observation_event_link_can_use_canonical_mycology_event_log() {
        let (_, samples, events, observations, _) = setup();
        let links = ObservationEventLinkRegister::from_mycology(
            vec![ObservationEventLink::new(
                ObservationId::parse("OBS-E1").unwrap(),
                EventId::parse("EV-E1").unwrap(),
            )],
            &observations,
            &events.biological,
            &samples,
        )
        .unwrap();
        assert_eq!(links.links().len(), 1);
    }

    #[test]
    fn observation_event_link_legacy_and_canonical_constructors_are_equivalent() {
        let (_, samples, events, observations, _) = setup();
        let links = vec![ObservationEventLink::new(
            ObservationId::parse("OBS-E1").unwrap(),
            EventId::parse("EV-E1").unwrap(),
        )];

        let legacy = ObservationEventLinkRegister::new(
            links.clone(),
            &observations,
            &events,
            &samples,
        )
        .unwrap();
        let canonical = ObservationEventLinkRegister::from_mycology(
            links,
            &observations,
            &events.biological,
            &samples,
        )
        .unwrap();

        assert_eq!(legacy, canonical);
    }

    #[test]
    fn measurement_event_link_legacy_and_canonical_constructors_are_equivalent() {
        let (_, samples, events, _, measurements) = setup();
        let links = vec![MeasurementEventLink::new(
            MeasurementId::parse("ME-E1").unwrap(),
            EventId::parse("EV-E1").unwrap(),
        )];

        let legacy = MeasurementEventLinkRegister::new(
            links.clone(),
            &measurements,
            &events,
            &samples,
        )
        .unwrap();
        let canonical = MeasurementEventLinkRegister::from_mycology(
            links,
            &measurements,
            &events.biological,
            &samples,
        )
        .unwrap();

        assert_eq!(legacy, canonical);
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
    fn measurement_event_link_can_use_canonical_mycology_event_log() {
        let (_, samples, events, _, measurements) = setup();
        let links = MeasurementEventLinkRegister::from_mycology(
            vec![MeasurementEventLink::new(
                MeasurementId::parse("ME-E2").unwrap(),
                EventId::parse("EV-E1").unwrap(),
            )],
            &measurements,
            &events.biological,
            &samples,
        )
        .unwrap();
        assert_eq!(links.links().len(), 1);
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
    fn compatibility_event_link_constructors_match_canonical_registers() {
        let (_, samples, events, observations, measurements) = setup();
        let observation_links = vec![ObservationEventLink::new(
            ObservationId::parse("OBS-E2").unwrap(),
            EventId::parse("EV-E1").unwrap(),
        )];
        assert_eq!(
            ObservationEventLinkRegister::new(
                observation_links.clone(),
                &observations,
                &events,
                &samples,
            ),
            ObservationEventLinkRegister::from_mycology(
                observation_links,
                &observations,
                &events.biological,
                &samples,
            )
        );

        let measurement_links = vec![MeasurementEventLink::new(
            MeasurementId::parse("ME-E2").unwrap(),
            EventId::parse("EV-E1").unwrap(),
        )];
        assert_eq!(
            MeasurementEventLinkRegister::new(
                measurement_links.clone(),
                &measurements,
                &events,
                &samples,
            ),
            MeasurementEventLinkRegister::from_mycology(
                measurement_links,
                &measurements,
                &events.biological,
                &samples,
            )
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
                material_id: MaterialReference::new("MAT-X").unwrap(),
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
                material_id: MaterialReference::new("MAT-EX").unwrap(),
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
                material_id: MaterialReference::new("MAT-LIFE").unwrap(),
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

    #[test]
    fn experiment_register_legacy_and_canonical_constructors_are_equivalent() {
        let protocols = ProtocolRegister::new(vec![ProtocolDefinition::new(
            ProtocolId::parse("PR-CANON").unwrap(),
            1,
            "Canonical protocol",
            vec![ProtocolStep::new(1, "Observe", "Observe")],
        )
        .unwrap()])
        .unwrap();
        let catalog = BiologicalCatalog::new(
            vec![Species {
                id: SpeciesId::parse("SP-CANON").unwrap(),
                scientific_name: "Pleurotus ostreatus".into(),
            }],
            vec![Strain {
                id: StrainId::parse("ST-CANON").unwrap(),
                species_id: SpeciesId::parse("SP-CANON").unwrap(),
                designation: "PO-C".into(),
            }],
        )
        .unwrap();
        let cultures = CultureRegister::new(
            catalog,
            vec![Material {
                id: MaterialId::parse("MAT-CANON").unwrap(),
                name: "Agar".into(),
                category: MaterialCategory::CultureMedium,
            }],
            vec![CultureRecord {
                id: CultureId::parse("CUL-CANON").unwrap(),
                strain_id: StrainId::parse("ST-CANON").unwrap(),
                material_id: MaterialReference::new("MAT-CANON").unwrap(),
                parent_id: None,
                generation: 0,
            }],
        )
        .unwrap();
        let samples = SampleRegister::new(vec![], &cultures).unwrap();
        let records = vec![ExperimentRecord::new(
            ExperimentId::parse("EXP-CANON").unwrap(),
            "Canonical experiment",
            ProtocolId::parse("PR-CANON").unwrap(),
            1,
            100,
            None,
            vec![ExperimentalUnit::new(
                ExperimentalUnitId::parse("U-CANON").unwrap(),
                ObservationTarget::Culture(CultureId::parse("CUL-CANON").unwrap()),
                1,
            )],
        )
        .unwrap()];

        let legacy =
            ExperimentRegister::new(records.clone(), &protocols, &cultures, &samples).unwrap();
        let canonical = ExperimentRegister::from_mycology(
            records,
            &protocols,
            &cultures.biological,
            &samples.biological,
        )
        .unwrap();

        assert_eq!(legacy, canonical);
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
                material_id: MaterialReference::new("MAT-AMD").unwrap(),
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
                    material_id: MaterialReference::new("MAT-EV").unwrap(),
                    parent_id: None,
                    generation: 0,
                },
                CultureRecord {
                    id: CultureId::parse("CUL-EV2").unwrap(),
                    strain_id: StrainId::parse("ST-EV").unwrap(),
                    material_id: MaterialReference::new("MAT-EV").unwrap(),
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
                    material_id: MaterialReference::new("MAT-OR").unwrap(),
                    parent_id: None,
                    generation: 0,
                },
                CultureRecord {
                    id: CultureId::parse("CUL-OR2").unwrap(),
                    strain_id: StrainId::parse("ST-OR").unwrap(),
                    material_id: MaterialReference::new("MAT-OR").unwrap(),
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
    fn compatibility_experiment_origin_constructor_matches_canonical_register() {
        let (experiments, events, samples) = setup();
        let links = vec![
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
        ];

        assert_eq!(
            ExperimentOriginLinkRegister::new(links.clone(), &experiments, &events, &samples,),
            ExperimentOriginLinkRegister::from_mycology(
                links,
                &experiments,
                &events.biological,
                &samples,
            )
        );
    }

    #[test]
    fn experiment_origin_links_can_use_canonical_mycology_event_log() {
        let (experiments, events, samples) = setup();
        let links = ExperimentOriginLinkRegister::from_mycology(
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
            &events.biological,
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
    fn canonical_experiment_origin_links_reject_event_from_another_culture() {
        let (experiments, events, samples) = setup();
        let result = ExperimentOriginLinkRegister::from_mycology(
            vec![ExperimentOriginLink::new(
                ExperimentId::parse("EXP-OR").unwrap(),
                ExperimentalUnitId::parse("U-OR-C").unwrap(),
                EventId::parse("E-OR2").unwrap(),
            )],
            &experiments,
            &events.biological,
            &samples,
        );
        assert_eq!(result, Err(DomainError::ExperimentOriginTargetMismatch));
    }

    #[test]
    fn canonical_experiment_origin_links_reject_unknown_event() {
        let (experiments, events, samples) = setup();
        let result = ExperimentOriginLinkRegister::from_mycology(
            vec![ExperimentOriginLink::new(
                ExperimentId::parse("EXP-OR").unwrap(),
                ExperimentalUnitId::parse("U-OR-C").unwrap(),
                EventId::parse("MISSING").unwrap(),
            )],
            &experiments,
            &events.biological,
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
                    material_id: MaterialReference::new("MAT-LOT-A").unwrap(),
                    parent_id: None,
                    generation: 0,
                },
                CultureRecord {
                    id: CultureId::parse("CUL-LOT-B").unwrap(),
                    strain_id: StrainId::parse("ST-LOT").unwrap(),
                    material_id: MaterialReference::new("MAT-LOT-B").unwrap(),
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
    fn material_lot_register_can_use_laboratory_catalog_without_biological_register() {
        let materials = cultureops_laboratory::MaterialRegister::new(vec![
            cultureops_laboratory::Material::new(
                "MAT-LOT-A",
                "Agar medium",
                cultureops_laboratory::MaterialCategory::CultureMedium,
            )
            .unwrap(),
        ])
        .unwrap();

        let lots = MaterialLotRegister::from_catalog(
            vec![lot(
                "LOT-1",
                "MAT-LOT-A",
                "SUP-2026-001",
                100,
                Some(500),
                2.5,
                "kg",
            )],
            &materials,
        )
        .unwrap();

        assert_eq!(
            lots.lot(&MaterialLotId::parse("LOT-1").unwrap())
                .unwrap()
                .lot_code(),
            "SUP-2026-001"
        );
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
    fn culture_material_lot_link_register_legacy_and_canonical_constructors_are_equivalent() {
        let cultures = setup();
        let link = CultureMaterialLotLink::new(
            CultureId::parse("CUL-LOT-A").unwrap(),
            MaterialLotId::parse("LOT-A").unwrap(),
        );
        let legacy = CultureMaterialLotLinkRegister::new(
            vec![link.clone()],
            &cultures,
            &MaterialLotRegister::new(
                vec![lot("LOT-A", "MAT-LOT-A", "A", 1, None, 1.0, "kg")],
                &cultures,
            )
            .unwrap(),
        )
        .unwrap();
        let materials = cultureops_laboratory::MaterialRegister::new(vec![
            cultureops_laboratory::Material::new(
                "MAT-LOT-A",
                "Substrate",
                cultureops_laboratory::MaterialCategory::Substrate,
            )
            .unwrap(),
        ])
        .unwrap();
        let canonical_lots = MaterialLotRegister::from_catalog(
            vec![lot("LOT-A", "MAT-LOT-A", "A", 1, None, 1.0, "kg")],
            &materials,
        )
        .unwrap();
        let canonical = CultureMaterialLotLinkRegister::from_mycology(
            vec![link],
            &cultures.biological,
            &canonical_lots,
        )
        .unwrap();

        assert_eq!(legacy, canonical);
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

    fn setup() -> MaterialLotRegister {
        let materials = cultureops_laboratory::MaterialRegister::new(vec![
            cultureops_laboratory::Material::new(
                "MAT-STK",
                "Agar",
                cultureops_laboratory::MaterialCategory::CultureMedium,
            )
            .unwrap(),
        ])
        .unwrap();
        MaterialLotRegister::from_catalog(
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
            &materials,
        )
        .unwrap()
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
        let lots = setup();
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
        let lots = setup();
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
        let lots = setup();
        let result = StockLedger::new(
            vec![movement("M1", StockMovementKind::Consumed, -11.0, 110)],
            &lots,
        );
        assert_eq!(result, Err(DomainError::StockBalanceWouldBecomeNegative));
    }

    #[test]
    fn stock_ledger_rejects_movement_before_lot_receipt() {
        let lots = setup();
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
        let lots = setup();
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
        let lots = setup();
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

    fn setup() -> (MaterialLotRegister, StockLedger) {
        let materials = cultureops_laboratory::MaterialRegister::new(vec![
            cultureops_laboratory::Material::new(
                "MAT-RES",
                "Grain",
                cultureops_laboratory::MaterialCategory::Spawn,
            )
            .unwrap(),
        ])
        .unwrap();
        let lots = MaterialLotRegister::from_catalog(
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
            &materials,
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
        (lots, stock)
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
        let (lots, stock) = setup();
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
        let (lots, stock) = setup();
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
        let (lots, stock) = setup();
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
        let (lots, stock) = setup();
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
        let (lots, stock) = setup();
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
        let (lots, stock) = setup();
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
        let (lots, stock) = setup();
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
        let (lots, stock) = setup();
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
                material_id: MaterialReference::new("MAT-ALLOC").unwrap(),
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

#[cfg(test)]
mod culture_material_reference_tests {
    use super::*;

    #[test]
    fn culture_record_keeps_material_as_an_opaque_versioned_reference() {
        let record = CultureRecord {
            id: CultureId::parse("CUL-REF").unwrap(),
            strain_id: StrainId::parse("STR-REF").unwrap(),
            material_id: MaterialReference::new("MAT-REF").unwrap(),
            parent_id: None,
            generation: 0,
        };

        assert_eq!(record.material_id.as_str(), "MAT-REF");
        assert_eq!(record.material_id.contract_version(), 1);
    }
}
