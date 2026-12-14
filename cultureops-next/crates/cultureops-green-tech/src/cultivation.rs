//! Plant cultivation and crop-cycle operations owned by Green Tech.
//!
//! Environmental observations describe conditions around a site; this module
//! models the agricultural work performed on a registered plot. It deliberately
//! has no storage, transport, sensor, or provider dependency.

use std::collections::HashMap;
use std::fmt;

macro_rules! cultivation_id {
    ($name:ident) => {
        #[derive(Clone, Debug, Eq, Hash, PartialEq)]
        pub struct $name(String);

        impl $name {
            pub fn parse(value: impl Into<String>) -> Result<Self, CultivationError> {
                let value = value.into();
                if value.trim().is_empty() || value.chars().any(char::is_control) {
                    return Err(CultivationError::InvalidIdentifier);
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

cultivation_id!(CultivationPlotId);
cultivation_id!(CropCycleId);
cultivation_id!(CultivationOperationId);
cultivation_id!(AgronomicObservationId);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CultivationError {
    InvalidIdentifier,
    InvalidPlotName,
    InvalidArea,
    InvalidCropCode,
    InvalidObservationParameter,
    InvalidTimestamp,
    InvalidQuantity,
    InvalidUnit,
    DuplicatePlot,
    DuplicateCycle,
    DuplicateOperation,
    DuplicateObservation,
    PlotNotFound,
    CycleNotFound,
    ActiveCycleAlreadyExists,
    CycleAlreadyClosed,
    OperationBeforePlanting,
    OperationOutOfOrder,
    HarvestBeforeLastOperation,
    HarvestBeforePlanting,
    HarvestMustCompleteCycle,
    ExpectedHarvestBeforeLastOperation,
    ObservationOutsideCycle,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CultivationPlot {
    id: CultivationPlotId,
    name: String,
    area_m2: f64,
}

impl CultivationPlot {
    pub fn new(
        id: CultivationPlotId,
        name: impl Into<String>,
        area_m2: f64,
    ) -> Result<Self, CultivationError> {
        let name = name.into();
        if name.trim().is_empty() || name.chars().any(char::is_control) {
            return Err(CultivationError::InvalidPlotName);
        }
        if !area_m2.is_finite() || area_m2 <= 0.0 {
            return Err(CultivationError::InvalidArea);
        }
        Ok(Self { id, name, area_m2 })
    }

    pub fn id(&self) -> &CultivationPlotId {
        &self.id
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn area_m2(&self) -> f64 {
        self.area_m2
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CropCycleStatus {
    Active,
    Completed,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CultivationOperationKind {
    Sowing,
    Transplanting,
    Irrigation,
    Fertilization,
    SubstratePreparation,
    Pruning,
    PlantHealthTreatment,
    Inspection,
    Harvest,
    Other,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CultivationOperation {
    id: CultivationOperationId,
    occurred_at: i64,
    kind: CultivationOperationKind,
    quantity: Option<f64>,
    unit: Option<String>,
    note: Option<String>,
}

impl CultivationOperation {
    pub fn new(
        id: CultivationOperationId,
        occurred_at: i64,
        kind: CultivationOperationKind,
        quantity: Option<f64>,
        unit: Option<String>,
        note: Option<String>,
    ) -> Result<Self, CultivationError> {
        if occurred_at < 0 {
            return Err(CultivationError::InvalidTimestamp);
        }
        match quantity {
            Some(value) if !value.is_finite() || value < 0.0 => {
                return Err(CultivationError::InvalidQuantity);
            }
            Some(_)
                if unit
                    .as_deref()
                    .map_or(true, |value| value.trim().is_empty()) =>
            {
                return Err(CultivationError::InvalidUnit);
            }
            None if unit.is_some() => return Err(CultivationError::InvalidUnit),
            _ => {}
        }
        let note = note
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty());
        Ok(Self {
            id,
            occurred_at,
            kind,
            quantity,
            unit,
            note,
        })
    }

    pub fn id(&self) -> &CultivationOperationId {
        &self.id
    }

    pub fn occurred_at(&self) -> i64 {
        self.occurred_at
    }

    pub fn kind(&self) -> CultivationOperationKind {
        self.kind
    }

    pub fn quantity(&self) -> Option<f64> {
        self.quantity
    }

    pub fn unit(&self) -> Option<&str> {
        self.unit.as_deref()
    }

    pub fn note(&self) -> Option<&str> {
        self.note.as_deref()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AgronomicObservationKind {
    Growth,
    Soil,
    PlantHealth,
    PestPressure,
    DiseasePressure,
    Phenology,
    WeatherImpact,
    Other,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AgronomicObservation {
    id: AgronomicObservationId,
    observed_at: i64,
    kind: AgronomicObservationKind,
    parameter: String,
    value: f64,
    unit: String,
    note: Option<String>,
}

impl AgronomicObservation {
    pub fn new(
        id: AgronomicObservationId,
        observed_at: i64,
        kind: AgronomicObservationKind,
        parameter: impl Into<String>,
        value: f64,
        unit: impl Into<String>,
        note: Option<String>,
    ) -> Result<Self, CultivationError> {
        let parameter = parameter.into();
        let unit = unit.into();
        if observed_at < 0 {
            return Err(CultivationError::InvalidTimestamp);
        }
        if parameter.trim().is_empty()
            || parameter.chars().any(char::is_control)
            || unit.trim().is_empty()
            || unit.chars().any(char::is_control)
        {
            return Err(CultivationError::InvalidObservationParameter);
        }
        if !value.is_finite() {
            return Err(CultivationError::InvalidQuantity);
        }
        let note = note
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty());
        Ok(Self {
            id,
            observed_at,
            kind,
            parameter: parameter.trim().to_owned(),
            value,
            unit: unit.trim().to_owned(),
            note,
        })
    }

    pub fn id(&self) -> &AgronomicObservationId {
        &self.id
    }

    pub fn observed_at(&self) -> i64 {
        self.observed_at
    }

    pub fn kind(&self) -> AgronomicObservationKind {
        self.kind
    }

    pub fn parameter(&self) -> &str {
        &self.parameter
    }

    pub fn value(&self) -> f64 {
        self.value
    }

    pub fn unit(&self) -> &str {
        &self.unit
    }

    pub fn note(&self) -> Option<&str> {
        self.note.as_deref()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct CropCycle {
    id: CropCycleId,
    plot_id: CultivationPlotId,
    crop_code: String,
    planted_at: i64,
    expected_harvest_at: Option<i64>,
    status: CropCycleStatus,
    harvested_at: Option<i64>,
    yield_kg: Option<f64>,
    operations: Vec<CultivationOperation>,
    observations: Vec<AgronomicObservation>,
}

impl CropCycle {
    pub fn new(
        id: CropCycleId,
        plot_id: CultivationPlotId,
        crop_code: impl Into<String>,
        planted_at: i64,
        expected_harvest_at: Option<i64>,
    ) -> Result<Self, CultivationError> {
        let crop_code = crop_code.into();
        if crop_code.trim().is_empty() || crop_code.chars().any(char::is_control) {
            return Err(CultivationError::InvalidCropCode);
        }
        if planted_at < 0 || expected_harvest_at.is_some_and(|date| date <= planted_at) {
            return Err(CultivationError::InvalidTimestamp);
        }
        Ok(Self {
            id,
            plot_id,
            crop_code: crop_code.trim().to_owned(),
            planted_at,
            expected_harvest_at,
            status: CropCycleStatus::Active,
            harvested_at: None,
            yield_kg: None,
            operations: Vec::new(),
            observations: Vec::new(),
        })
    }

    pub fn id(&self) -> &CropCycleId {
        &self.id
    }

    pub fn plot_id(&self) -> &CultivationPlotId {
        &self.plot_id
    }

    pub fn crop_code(&self) -> &str {
        &self.crop_code
    }

    pub fn planted_at(&self) -> i64 {
        self.planted_at
    }

    pub fn expected_harvest_at(&self) -> Option<i64> {
        self.expected_harvest_at
    }

    pub fn status(&self) -> CropCycleStatus {
        self.status
    }

    pub fn harvested_at(&self) -> Option<i64> {
        self.harvested_at
    }

    pub fn yield_kg(&self) -> Option<f64> {
        self.yield_kg
    }

    pub fn operations(&self) -> &[CultivationOperation] {
        &self.operations
    }

    pub fn observations(&self) -> &[AgronomicObservation] {
        &self.observations
    }
}

/// Aggregated crop-cycle indicators for one plot, suitable for dashboards
/// and operational reports without coupling the domain to a presentation layer.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CultivationProductionSummary {
    active_cycles: usize,
    completed_cycles: usize,
    total_harvest_kg: f64,
    average_yield_kg_per_m2: Option<f64>,
}

impl CultivationProductionSummary {
    pub fn active_cycles(&self) -> usize {
        self.active_cycles
    }

    pub fn completed_cycles(&self) -> usize {
        self.completed_cycles
    }

    pub fn total_harvest_kg(&self) -> f64 {
        self.total_harvest_kg
    }

    pub fn average_yield_kg_per_m2(&self) -> Option<f64> {
        self.average_yield_kg_per_m2
    }
}

/// Deterministic operational indicators for a crop cycle at a supplied timestamp.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CropCycleProgress {
    status: CropCycleStatus,
    days_since_planting: i64,
    operation_count: usize,
    observation_count: usize,
    overdue_days: Option<i64>,
    yield_kg: Option<f64>,
}

impl CropCycleProgress {
    pub fn status(&self) -> CropCycleStatus {
        self.status
    }

    pub fn days_since_planting(&self) -> i64 {
        self.days_since_planting
    }

    pub fn operation_count(&self) -> usize {
        self.operation_count
    }

    pub fn observation_count(&self) -> usize {
        self.observation_count
    }

    /// Whole overdue days, rounded up; None means no active overdue target.
    pub fn overdue_days(&self) -> Option<i64> {
        self.overdue_days
    }

    pub fn yield_kg(&self) -> Option<f64> {
        self.yield_kg
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct CultivationRegister {
    plots: HashMap<CultivationPlotId, CultivationPlot>,
    cycles: HashMap<CropCycleId, CropCycle>,
}

impl CultivationRegister {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register_plot(&mut self, plot: CultivationPlot) -> Result<(), CultivationError> {
        if self.plots.contains_key(plot.id()) {
            return Err(CultivationError::DuplicatePlot);
        }
        self.plots.insert(plot.id.clone(), plot);
        Ok(())
    }

    /// Replaces the descriptive and area data for an existing plot while preserving
    /// its stable identifier and all crop-cycle references.
    pub fn update_plot(&mut self, plot: CultivationPlot) -> Result<(), CultivationError> {
        if !self.plots.contains_key(plot.id()) {
            return Err(CultivationError::PlotNotFound);
        }
        self.plots.insert(plot.id.clone(), plot);
        Ok(())
    }

    pub fn start_cycle(&mut self, cycle: CropCycle) -> Result<(), CultivationError> {
        if !self.plots.contains_key(cycle.plot_id()) {
            return Err(CultivationError::PlotNotFound);
        }
        if self.cycles.contains_key(cycle.id()) {
            return Err(CultivationError::DuplicateCycle);
        }
        if self.cycles.values().any(|existing| {
            existing.plot_id() == cycle.plot_id() && existing.status() == CropCycleStatus::Active
        }) {
            return Err(CultivationError::ActiveCycleAlreadyExists);
        }
        self.cycles.insert(cycle.id.clone(), cycle);
        Ok(())
    }

    /// Changes the planned harvest date without altering the recorded crop history.
    /// Passing None removes the estimate; completed cycles cannot be rescheduled.
    pub fn reschedule_cycle(
        &mut self,
        cycle_id: &CropCycleId,
        expected_harvest_at: Option<i64>,
    ) -> Result<(), CultivationError> {
        let cycle = self
            .cycles
            .get_mut(cycle_id)
            .ok_or(CultivationError::CycleNotFound)?;
        if cycle.status() != CropCycleStatus::Active {
            return Err(CultivationError::CycleAlreadyClosed);
        }
        if expected_harvest_at.is_some_and(|date| date <= cycle.planted_at()) {
            return Err(CultivationError::InvalidTimestamp);
        }
        if expected_harvest_at.is_some_and(|date| {
            cycle
                .operations()
                .last()
                .is_some_and(|last| date < last.occurred_at())
        }) {
            return Err(CultivationError::ExpectedHarvestBeforeLastOperation);
        }
        cycle.expected_harvest_at = expected_harvest_at;
        Ok(())
    }

    pub fn record_observation(
        &mut self,
        cycle_id: &CropCycleId,
        observation: AgronomicObservation,
    ) -> Result<(), CultivationError> {
        if self.cycles.values().any(|cycle| {
            cycle
                .observations()
                .iter()
                .any(|existing| existing.id() == observation.id())
        }) {
            return Err(CultivationError::DuplicateObservation);
        }
        let cycle = self
            .cycles
            .get_mut(cycle_id)
            .ok_or(CultivationError::CycleNotFound)?;
        if observation.observed_at() < cycle.planted_at()
            || cycle
                .harvested_at()
                .is_some_and(|harvested_at| observation.observed_at() > harvested_at)
        {
            return Err(CultivationError::ObservationOutsideCycle);
        }
        cycle.observations.push(observation);
        cycle
            .observations
            .sort_by_key(AgronomicObservation::observed_at);
        Ok(())
    }

    pub fn record_operation(
        &mut self,
        cycle_id: &CropCycleId,
        operation: CultivationOperation,
    ) -> Result<(), CultivationError> {
        if self.cycles.values().any(|cycle| {
            cycle
                .operations()
                .iter()
                .any(|existing| existing.id() == operation.id())
        }) {
            return Err(CultivationError::DuplicateOperation);
        }
        let cycle = self
            .cycles
            .get_mut(cycle_id)
            .ok_or(CultivationError::CycleNotFound)?;
        if cycle.status() != CropCycleStatus::Active {
            return Err(CultivationError::CycleAlreadyClosed);
        }
        if operation.kind() == CultivationOperationKind::Harvest {
            return Err(CultivationError::HarvestMustCompleteCycle);
        }
        if operation.occurred_at() < cycle.planted_at() {
            return Err(CultivationError::OperationBeforePlanting);
        }
        if cycle
            .operations()
            .last()
            .is_some_and(|last| operation.occurred_at() < last.occurred_at())
        {
            return Err(CultivationError::OperationOutOfOrder);
        }
        cycle.operations.push(operation);
        Ok(())
    }

    pub fn complete_cycle(
        &mut self,
        cycle_id: &CropCycleId,
        harvest_operation_id: CultivationOperationId,
        harvested_at: i64,
        yield_kg: f64,
    ) -> Result<(), CultivationError> {
        if harvested_at < 0 {
            return Err(CultivationError::InvalidTimestamp);
        }
        if !yield_kg.is_finite() || yield_kg < 0.0 {
            return Err(CultivationError::InvalidQuantity);
        }
        if self.cycles.values().any(|cycle| {
            cycle
                .operations()
                .iter()
                .any(|operation| operation.id() == &harvest_operation_id)
        }) {
            return Err(CultivationError::DuplicateOperation);
        }
        let cycle = self
            .cycles
            .get_mut(cycle_id)
            .ok_or(CultivationError::CycleNotFound)?;
        if cycle.status() != CropCycleStatus::Active {
            return Err(CultivationError::CycleAlreadyClosed);
        }
        if harvested_at < cycle.planted_at() {
            return Err(CultivationError::HarvestBeforePlanting);
        }
        if cycle
            .operations()
            .last()
            .is_some_and(|last| harvested_at < last.occurred_at())
        {
            return Err(CultivationError::HarvestBeforeLastOperation);
        }
        let harvest = CultivationOperation::new(
            harvest_operation_id,
            harvested_at,
            CultivationOperationKind::Harvest,
            Some(yield_kg),
            Some("kg".to_owned()),
            None,
        )?;
        cycle.operations.push(harvest);
        cycle.status = CropCycleStatus::Completed;
        cycle.harvested_at = Some(harvested_at);
        cycle.yield_kg = Some(yield_kg);
        Ok(())
    }

    pub fn plot(&self, id: &CultivationPlotId) -> Result<&CultivationPlot, CultivationError> {
        self.plots.get(id).ok_or(CultivationError::PlotNotFound)
    }

    pub fn cycle(&self, id: &CropCycleId) -> Result<&CropCycle, CultivationError> {
        self.cycles.get(id).ok_or(CultivationError::CycleNotFound)
    }

    /// Builds cycle indicators at an explicit timestamp; no system clock is read.
    pub fn cycle_progress(
        &self,
        cycle_id: &CropCycleId,
        as_of: i64,
    ) -> Result<CropCycleProgress, CultivationError> {
        let cycle = self.cycle(cycle_id)?;
        if as_of < cycle.planted_at() || as_of < 0 {
            return Err(CultivationError::InvalidTimestamp);
        }

        let effective_end = cycle.harvested_at().unwrap_or(as_of).min(as_of);
        let elapsed_seconds = effective_end - cycle.planted_at();
        let overdue_days = if cycle.status() == CropCycleStatus::Active {
            cycle.expected_harvest_at().and_then(|expected| {
                (as_of > expected).then(|| {
                    let overdue_seconds = as_of - expected;
                    overdue_seconds / 86_400 + i64::from(overdue_seconds % 86_400 != 0)
                })
            })
        } else {
            None
        };

        Ok(CropCycleProgress {
            status: cycle.status(),
            days_since_planting: elapsed_seconds / 86_400,
            operation_count: cycle.operations().len(),
            observation_count: cycle.observations().len(),
            overdue_days,
            yield_kg: cycle.yield_kg(),
        })
    }

    pub fn cycles_for_plot(&self, plot_id: &CultivationPlotId) -> Vec<&CropCycle> {
        let mut cycles: Vec<_> = self
            .cycles
            .values()
            .filter(|cycle| cycle.plot_id() == plot_id)
            .collect();
        cycles.sort_by_key(|cycle| cycle.planted_at());
        cycles
    }

    pub fn production_summary_for_plot(
        &self,
        plot_id: &CultivationPlotId,
    ) -> Result<CultivationProductionSummary, CultivationError> {
        let plot = self.plot(plot_id)?;
        let cycles = self.cycles_for_plot(plot_id);
        let mut summary = CultivationProductionSummary::default();
        let mut completed_yields_per_m2 = Vec::new();

        for cycle in cycles {
            match cycle.status() {
                CropCycleStatus::Active => summary.active_cycles += 1,
                CropCycleStatus::Completed => {
                    summary.completed_cycles += 1;
                    if let Some(yield_kg) = cycle.yield_kg() {
                        summary.total_harvest_kg += yield_kg;
                        completed_yields_per_m2.push(yield_kg / plot.area_m2());
                    }
                }
            }
        }

        if !completed_yields_per_m2.is_empty() {
            summary.average_yield_kg_per_m2 = Some(
                completed_yields_per_m2.iter().sum::<f64>() / completed_yields_per_m2.len() as f64,
            );
        }
        Ok(summary)
    }

    pub fn plots(&self) -> impl Iterator<Item = &CultivationPlot> {
        self.plots.values()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plot() -> CultivationPlot {
        CultivationPlot::new(
            CultivationPlotId::parse("plot-north").unwrap(),
            "North greenhouse",
            120.0,
        )
        .unwrap()
    }

    fn cycle(id: &str) -> CropCycle {
        CropCycle::new(
            CropCycleId::parse(id).unwrap(),
            CultivationPlotId::parse("plot-north").unwrap(),
            "tomato",
            1_700_000_000,
            Some(1_700_100_000),
        )
        .unwrap()
    }

    fn operation(id: &str, at: i64, kind: CultivationOperationKind) -> CultivationOperation {
        CultivationOperation::new(
            CultivationOperationId::parse(id).unwrap(),
            at,
            kind,
            None,
            None,
            None,
        )
        .unwrap()
    }

    #[test]
    fn agronomic_observations_are_tied_to_the_crop_cycle_and_sorted() {
        let mut register = CultivationRegister::new();
        register.register_plot(plot()).unwrap();
        register.start_cycle(cycle("cycle-1")).unwrap();
        let cycle_id = CropCycleId::parse("cycle-1").unwrap();

        let later = AgronomicObservation::new(
            AgronomicObservationId::parse("obs-later").unwrap(),
            1_700_050_000,
            AgronomicObservationKind::PlantHealth,
            "leaf_condition",
            2.0,
            "score",
            Some("Minor chlorosis".to_owned()),
        )
        .unwrap();
        let earlier = AgronomicObservation::new(
            AgronomicObservationId::parse("obs-earlier").unwrap(),
            1_700_020_000,
            AgronomicObservationKind::Soil,
            "soil_moisture",
            31.5,
            "%",
            None,
        )
        .unwrap();
        register.record_observation(&cycle_id, later).unwrap();
        register.record_observation(&cycle_id, earlier).unwrap();

        let observations = register.cycle(&cycle_id).unwrap().observations();
        assert_eq!(observations.len(), 2);
        assert_eq!(observations[0].parameter(), "soil_moisture");
        assert_eq!(observations[1].note(), Some("Minor chlorosis"));
    }

    #[test]
    fn observation_after_harvest_is_rejected() {
        let mut register = CultivationRegister::new();
        register.register_plot(plot()).unwrap();
        register.start_cycle(cycle("cycle-1")).unwrap();
        let cycle_id = CropCycleId::parse("cycle-1").unwrap();
        register
            .complete_cycle(
                &cycle_id,
                CultivationOperationId::parse("harvest-1").unwrap(),
                1_700_090_000,
                10.0,
            )
            .unwrap();

        let observation = AgronomicObservation::new(
            AgronomicObservationId::parse("obs-after-harvest").unwrap(),
            1_700_090_001,
            AgronomicObservationKind::Growth,
            "height",
            40.0,
            "cm",
            None,
        )
        .unwrap();

        assert!(matches!(
            register.record_observation(&cycle_id, observation),
            Err(CultivationError::ObservationOutsideCycle)
        ));
    }

    #[test]
    fn harvest_cannot_precede_planting_even_without_field_operations() {
        let mut register = CultivationRegister::new();
        register.register_plot(plot()).unwrap();
        register.start_cycle(cycle("cycle-1")).unwrap();

        assert!(matches!(
            register.complete_cycle(
                &CropCycleId::parse("cycle-1").unwrap(),
                CultivationOperationId::parse("harvest-early").unwrap(),
                1_699_999_999,
                5.0,
            ),
            Err(CultivationError::HarvestBeforePlanting)
        ));
        assert_eq!(
            register
                .cycle(&CropCycleId::parse("cycle-1").unwrap())
                .unwrap()
                .status(),
            CropCycleStatus::Active
        );
    }

    #[test]
    fn harvest_operations_must_close_the_cycle_through_completion() {
        let mut register = CultivationRegister::new();
        register.register_plot(plot()).unwrap();
        register.start_cycle(cycle("cycle-1")).unwrap();
        let operation = operation(
            "manual-harvest",
            1_700_050_000,
            CultivationOperationKind::Harvest,
        );

        assert!(matches!(
            register.record_operation(&CropCycleId::parse("cycle-1").unwrap(), operation),
            Err(CultivationError::HarvestMustCompleteCycle)
        ));
    }

    #[test]
    fn plot_requires_a_real_positive_area() {
        assert!(matches!(
            CultivationPlot::new(CultivationPlotId::parse("p").unwrap(), "Plot", 0.0),
            Err(CultivationError::InvalidArea)
        ));
    }

    #[test]
    fn one_plot_cannot_have_two_active_crop_cycles() {
        let mut register = CultivationRegister::new();
        register.register_plot(plot()).unwrap();
        register.start_cycle(cycle("cycle-1")).unwrap();

        assert!(matches!(
            register.start_cycle(cycle("cycle-2")),
            Err(CultivationError::ActiveCycleAlreadyExists)
        ));
    }

    #[test]
    fn completed_cycle_retains_operations_and_harvest_yield() {
        let mut register = CultivationRegister::new();
        register.register_plot(plot()).unwrap();
        register.start_cycle(cycle("cycle-1")).unwrap();
        register
            .record_operation(
                &CropCycleId::parse("cycle-1").unwrap(),
                operation(
                    "irrigation-1",
                    1_700_010_000,
                    CultivationOperationKind::Irrigation,
                ),
            )
            .unwrap();
        register
            .complete_cycle(
                &CropCycleId::parse("cycle-1").unwrap(),
                CultivationOperationId::parse("harvest-1").unwrap(),
                1_700_090_000,
                42.5,
            )
            .unwrap();

        let completed = register
            .cycle(&CropCycleId::parse("cycle-1").unwrap())
            .unwrap();
        assert_eq!(completed.status(), CropCycleStatus::Completed);
        assert_eq!(completed.yield_kg(), Some(42.5));
        assert_eq!(completed.operations().len(), 2);
        assert_eq!(
            completed.operations()[1].kind(),
            CultivationOperationKind::Harvest
        );
    }

    #[test]
    fn operation_after_harvest_is_rejected_without_changing_cycle() {
        let mut register = CultivationRegister::new();
        register.register_plot(plot()).unwrap();
        register.start_cycle(cycle("cycle-1")).unwrap();
        let id = CropCycleId::parse("cycle-1").unwrap();
        register
            .complete_cycle(
                &id,
                CultivationOperationId::parse("harvest-1").unwrap(),
                1_700_090_000,
                10.0,
            )
            .unwrap();

        assert!(matches!(
            register.record_operation(
                &id,
                operation(
                    "late-irrigation",
                    1_700_095_000,
                    CultivationOperationKind::Irrigation
                )
            ),
            Err(CultivationError::CycleAlreadyClosed)
        ));
        assert_eq!(register.cycle(&id).unwrap().operations().len(), 1);
    }

    #[test]
    fn plot_production_summary_aggregates_completed_yield_and_active_cycles() {
        let mut register = CultivationRegister::new();
        register.register_plot(plot()).unwrap();
        register.start_cycle(cycle("cycle-1")).unwrap();
        register
            .complete_cycle(
                &CropCycleId::parse("cycle-1").unwrap(),
                CultivationOperationId::parse("harvest-1").unwrap(),
                1_700_090_000,
                60.0,
            )
            .unwrap();
        register.start_cycle(cycle("cycle-2")).unwrap();

        let summary = register
            .production_summary_for_plot(&CultivationPlotId::parse("plot-north").unwrap())
            .unwrap();
        assert_eq!(summary.active_cycles(), 1);
        assert_eq!(summary.completed_cycles(), 1);
        assert_eq!(summary.total_harvest_kg(), 60.0);
        assert_eq!(summary.average_yield_kg_per_m2(), Some(0.5));
    }

    #[test]
    fn harvest_cannot_precede_the_last_recorded_field_operation() {
        let mut register = CultivationRegister::new();
        register.register_plot(plot()).unwrap();
        register.start_cycle(cycle("cycle-1")).unwrap();
        let id = CropCycleId::parse("cycle-1").unwrap();
        register
            .record_operation(
                &id,
                operation(
                    "inspection-1",
                    1_700_080_000,
                    CultivationOperationKind::Inspection,
                ),
            )
            .unwrap();

        assert!(matches!(
            register.complete_cycle(
                &id,
                CultivationOperationId::parse("harvest-1").unwrap(),
                1_700_070_000,
                5.0
            ),
            Err(CultivationError::HarvestBeforeLastOperation)
        ));
        assert_eq!(
            register.cycle(&id).unwrap().status(),
            CropCycleStatus::Active
        );
    }
    #[test]
    fn cycle_progress_reports_elapsed_time_activity_and_harvest_delay() {
        let mut register = CultivationRegister::new();
        register.register_plot(plot()).unwrap();
        register.start_cycle(cycle("cycle-progress")).unwrap();
        let id = CropCycleId::parse("cycle-progress").unwrap();
        register
            .record_operation(
                &id,
                operation(
                    "progress-irrigation",
                    1_700_010_000,
                    CultivationOperationKind::Irrigation,
                ),
            )
            .unwrap();
        register
            .record_observation(
                &id,
                AgronomicObservation::new(
                    AgronomicObservationId::parse("progress-observation").unwrap(),
                    1_700_020_000,
                    AgronomicObservationKind::Growth,
                    "height",
                    18.0,
                    "cm",
                    None,
                )
                .unwrap(),
            )
            .unwrap();

        let progress = register.cycle_progress(&id, 1_700_200_000).unwrap();
        assert_eq!(progress.days_since_planting(), 2);
        assert_eq!(progress.operation_count(), 1);
        assert_eq!(progress.observation_count(), 1);
        assert_eq!(progress.overdue_days(), Some(1));
        assert_eq!(progress.yield_kg(), None);
    }

    #[test]
    fn cycle_progress_stops_at_harvest_and_rejects_dates_before_planting() {
        let mut register = CultivationRegister::new();
        register.register_plot(plot()).unwrap();
        register.start_cycle(cycle("cycle-progress")).unwrap();
        let id = CropCycleId::parse("cycle-progress").unwrap();
        register
            .complete_cycle(
                &id,
                CultivationOperationId::parse("progress-harvest").unwrap(),
                1_700_050_000,
                24.0,
            )
            .unwrap();

        let progress = register.cycle_progress(&id, 1_700_300_000).unwrap();
        assert_eq!(progress.days_since_planting(), 0);
        assert_eq!(progress.overdue_days(), None);
        assert_eq!(progress.yield_kg(), Some(24.0));
        assert_eq!(
            register.cycle_progress(&id, 1_699_999_999),
            Err(CultivationError::InvalidTimestamp)
        );
    }

    #[test]
    fn rescheduling_active_cycle_updates_only_the_expected_harvest_date() {
        let mut register = CultivationRegister::new();
        register.register_plot(plot()).unwrap();
        register.start_cycle(cycle("cycle-reschedule")).unwrap();
        let id = CropCycleId::parse("cycle-reschedule").unwrap();
        register
            .record_operation(
                &id,
                operation(
                    "reschedule-inspection",
                    1_700_050_000,
                    CultivationOperationKind::Inspection,
                ),
            )
            .unwrap();

        register.reschedule_cycle(&id, Some(1_700_120_000)).unwrap();
        let updated = register.cycle(&id).unwrap();
        assert_eq!(updated.expected_harvest_at(), Some(1_700_120_000));
        assert_eq!(updated.operations().len(), 1);
        assert_eq!(updated.operations()[0].occurred_at(), 1_700_050_000);
    }

    #[test]
    fn rescheduling_rejects_dates_before_planting_or_recorded_operations_atomically() {
        let mut register = CultivationRegister::new();
        register.register_plot(plot()).unwrap();
        register.start_cycle(cycle("cycle-reschedule")).unwrap();
        let id = CropCycleId::parse("cycle-reschedule").unwrap();
        register
            .record_operation(
                &id,
                operation(
                    "reschedule-irrigation",
                    1_700_060_000,
                    CultivationOperationKind::Irrigation,
                ),
            )
            .unwrap();

        assert_eq!(
            register.reschedule_cycle(&id, Some(1_699_999_999)),
            Err(CultivationError::InvalidTimestamp)
        );
        assert_eq!(
            register.reschedule_cycle(&id, Some(1_700_059_999)),
            Err(CultivationError::ExpectedHarvestBeforeLastOperation)
        );
        assert_eq!(
            register.cycle(&id).unwrap().expected_harvest_at(),
            Some(1_700_100_000)
        );
    }

    #[test]
    fn completed_cycle_cannot_be_rescheduled() {
        let mut register = CultivationRegister::new();
        register.register_plot(plot()).unwrap();
        register.start_cycle(cycle("cycle-reschedule")).unwrap();
        let id = CropCycleId::parse("cycle-reschedule").unwrap();
        register
            .complete_cycle(
                &id,
                CultivationOperationId::parse("reschedule-harvest").unwrap(),
                1_700_090_000,
                12.0,
            )
            .unwrap();

        assert_eq!(
            register.reschedule_cycle(&id, Some(1_700_150_000)),
            Err(CultivationError::CycleAlreadyClosed)
        );
    }

    #[test]
    fn updating_plot_preserves_its_identity_and_existing_crop_cycle_links() {
        let mut register = CultivationRegister::new();
        let plot_id = CultivationPlotId::parse("plot-north").unwrap();
        register.register_plot(plot()).unwrap();
        register.start_cycle(cycle("cycle-1")).unwrap();

        register
            .update_plot(
                CultivationPlot::new(plot_id.clone(), "North greenhouse expanded", 180.0).unwrap(),
            )
            .unwrap();

        assert_eq!(
            register.plot(&plot_id).unwrap().name(),
            "North greenhouse expanded"
        );
        assert_eq!(register.plot(&plot_id).unwrap().area_m2(), 180.0);
        assert_eq!(
            register
                .cycle(&CropCycleId::parse("cycle-1").unwrap())
                .unwrap()
                .plot_id(),
            &plot_id
        );
    }

    #[test]
    fn updating_a_missing_plot_is_rejected_without_registering_it() {
        let mut register = CultivationRegister::new();
        let missing = CultivationPlot::new(
            CultivationPlotId::parse("missing-plot").unwrap(),
            "Missing",
            25.0,
        )
        .unwrap();

        assert!(matches!(
            register.update_plot(missing),
            Err(CultivationError::PlotNotFound)
        ));
        assert!(register.plots().next().is_none());
    }
}
