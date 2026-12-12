use std::collections::{HashMap, HashSet};

/// Stable identity for a physical laboratory asset.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct EquipmentId(String);

impl EquipmentId {
    pub fn parse(value: impl Into<String>) -> Result<Self, EquipmentRegisterError> {
        let value = value.into();
        if value.trim().is_empty() {
            return Err(EquipmentRegisterError::InvalidIdentifier);
        }
        Ok(Self(value))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Broad equipment class; detailed specifications remain descriptive metadata.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EquipmentKind {
    Incubator,
    LaminarFlowHood,
    Autoclave,
    Microscope,
    Refrigerator,
    Balance,
    Other,
}

/// Registered laboratory equipment and its commissioning date.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Equipment {
    id: EquipmentId,
    name: String,
    kind: EquipmentKind,
    commissioned_at: i64,
}

impl Equipment {
    pub fn new(
        id: EquipmentId,
        name: impl Into<String>,
        kind: EquipmentKind,
        commissioned_at: i64,
    ) -> Result<Self, EquipmentRegisterError> {
        let name = name.into();
        if name.trim().is_empty() {
            return Err(EquipmentRegisterError::InvalidName);
        }
        Ok(Self {
            id,
            name,
            kind,
            commissioned_at,
        })
    }

    pub fn id(&self) -> &EquipmentId {
        &self.id
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn kind(&self) -> EquipmentKind {
        self.kind
    }

    pub fn commissioned_at(&self) -> i64 {
        self.commissioned_at
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum EquipmentRegisterError {
    InvalidIdentifier,
    InvalidName,
    DuplicateEquipmentId,
}

/// Validated equipment catalogue.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EquipmentRegister {
    equipment: Vec<Equipment>,
    positions: HashMap<EquipmentId, usize>,
}

impl EquipmentRegister {
    pub fn new(equipment: Vec<Equipment>) -> Result<Self, EquipmentRegisterError> {
        let mut positions = HashMap::with_capacity(equipment.len());
        for (position, item) in equipment.iter().enumerate() {
            if positions.insert(item.id.clone(), position).is_some() {
                return Err(EquipmentRegisterError::DuplicateEquipmentId);
            }
        }
        Ok(Self {
            equipment,
            positions,
        })
    }

    pub fn equipment(&self) -> &[Equipment] {
        &self.equipment
    }

    pub fn get(&self, id: &EquipmentId) -> Option<&Equipment> {
        self.positions
            .get(id)
            .map(|position| &self.equipment[*position])
    }

    /// Adds a newly registered equipment item without replacing existing entries.
    pub fn append(&mut self, item: Equipment) -> Result<(), EquipmentRegisterError> {
        if self.positions.contains_key(&item.id) {
            return Err(EquipmentRegisterError::DuplicateEquipmentId);
        }

        let position = self.equipment.len();
        self.positions.insert(item.id.clone(), position);
        self.equipment.push(item);
        Ok(())
    }
}

/// A recorded action performed on a piece of laboratory equipment.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EquipmentOperationKind {
    Use,
    Cleaning,
    Calibration,
    Maintenance,
    Repair,
    Inspection,
}

/// Stable identity for one equipment operation record.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct EquipmentOperationId(String);

impl EquipmentOperationId {
    pub fn parse(value: impl Into<String>) -> Result<Self, EquipmentOperationRegisterError> {
        let value = value.into();
        if value.trim().is_empty() {
            return Err(EquipmentOperationRegisterError::InvalidIdentifier);
        }
        Ok(Self(value))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Immutable, append-only record of equipment use or care.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EquipmentOperation {
    id: EquipmentOperationId,
    equipment_id: EquipmentId,
    kind: EquipmentOperationKind,
    occurred_at: i64,
    actor_id: Option<String>,
    note: Option<String>,
}

impl EquipmentOperation {
    pub fn new(
        id: EquipmentOperationId,
        equipment_id: EquipmentId,
        kind: EquipmentOperationKind,
        occurred_at: i64,
        actor_id: Option<String>,
        note: Option<String>,
    ) -> Result<Self, EquipmentOperationRegisterError> {
        if actor_id
            .as_ref()
            .is_some_and(|value| value.trim().is_empty())
        {
            return Err(EquipmentOperationRegisterError::InvalidActorIdentifier);
        }
        if note.as_ref().is_some_and(|value| value.trim().is_empty()) {
            return Err(EquipmentOperationRegisterError::InvalidNote);
        }
        Ok(Self {
            id,
            equipment_id,
            kind,
            occurred_at,
            actor_id,
            note,
        })
    }

    pub fn id(&self) -> &EquipmentOperationId {
        &self.id
    }

    pub fn equipment_id(&self) -> &EquipmentId {
        &self.equipment_id
    }

    pub fn kind(&self) -> EquipmentOperationKind {
        self.kind
    }

    pub fn occurred_at(&self) -> i64 {
        self.occurred_at
    }

    pub fn actor_id(&self) -> Option<&str> {
        self.actor_id.as_deref()
    }

    pub fn note(&self) -> Option<&str> {
        self.note.as_deref()
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum EquipmentOperationRegisterError {
    InvalidIdentifier,
    InvalidActorIdentifier,
    InvalidNote,
    DuplicateOperationId,
    EquipmentNotFound(EquipmentId),
    OperationBeforeCommissioning,
    TimestampRegression,
}

/// Validated equipment history. Equal timestamps retain insertion order.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EquipmentOperationRegister {
    operations: Vec<EquipmentOperation>,
}

impl EquipmentOperationRegister {
    pub fn new(
        equipment: &EquipmentRegister,
        operations: Vec<EquipmentOperation>,
    ) -> Result<Self, EquipmentOperationRegisterError> {
        let mut ids = HashSet::with_capacity(operations.len());
        let mut last_timestamps: HashMap<EquipmentId, i64> = HashMap::new();

        for operation in &operations {
            if !ids.insert(operation.id.clone()) {
                return Err(EquipmentOperationRegisterError::DuplicateOperationId);
            }
            let item = equipment.get(&operation.equipment_id).ok_or_else(|| {
                EquipmentOperationRegisterError::EquipmentNotFound(operation.equipment_id.clone())
            })?;
            if operation.occurred_at < item.commissioned_at {
                return Err(EquipmentOperationRegisterError::OperationBeforeCommissioning);
            }
            if last_timestamps
                .get(&operation.equipment_id)
                .is_some_and(|previous| operation.occurred_at < *previous)
            {
                return Err(EquipmentOperationRegisterError::TimestampRegression);
            }
            last_timestamps.insert(operation.equipment_id.clone(), operation.occurred_at);
        }

        Ok(Self { operations })
    }

    pub fn operations(&self) -> &[EquipmentOperation] {
        &self.operations
    }

    pub fn append(
        &mut self,
        equipment: &EquipmentRegister,
        operation: EquipmentOperation,
    ) -> Result<(), EquipmentOperationRegisterError> {
        if self
            .operations
            .iter()
            .any(|existing| existing.id == operation.id)
        {
            return Err(EquipmentOperationRegisterError::DuplicateOperationId);
        }

        let item = equipment.get(&operation.equipment_id).ok_or_else(|| {
            EquipmentOperationRegisterError::EquipmentNotFound(operation.equipment_id.clone())
        })?;
        if operation.occurred_at < item.commissioned_at {
            return Err(EquipmentOperationRegisterError::OperationBeforeCommissioning);
        }

        if self
            .operations
            .iter()
            .rev()
            .find(|existing| existing.equipment_id == operation.equipment_id)
            .is_some_and(|previous| operation.occurred_at < previous.occurred_at)
        {
            return Err(EquipmentOperationRegisterError::TimestampRegression);
        }

        self.operations.push(operation);
        Ok(())
    }

    pub fn for_equipment(&self, equipment_id: &EquipmentId) -> Vec<&EquipmentOperation> {
        let mut history = self
            .operations
            .iter()
            .filter(|operation| &operation.equipment_id == equipment_id)
            .collect::<Vec<_>>();
        history.sort_by_key(|operation| operation.occurred_at);
        history
    }

    /// Returns the most recently appended event for one equipment item.
    /// Equal timestamps retain the register's insertion order.
    pub fn latest_for_equipment(&self, equipment_id: &EquipmentId) -> Option<&EquipmentOperation> {
        self.operations
            .iter()
            .rev()
            .find(|operation| &operation.equipment_id == equipment_id)
    }

    /// Returns the latest calibration or maintenance event for one equipment item.
    pub fn latest_service_for_equipment(
        &self,
        equipment_id: &EquipmentId,
    ) -> Option<&EquipmentOperation> {
        self.operations.iter().rev().find(|operation| {
            &operation.equipment_id == equipment_id
                && matches!(
                    operation.kind,
                    EquipmentOperationKind::Calibration | EquipmentOperationKind::Maintenance
                )
        })
    }
}

/// Stable identity for one configured equipment service deadline.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct EquipmentServiceScheduleId(String);

impl EquipmentServiceScheduleId {
    pub fn parse(value: impl Into<String>) -> Result<Self, EquipmentServiceScheduleRegisterError> {
        let value = value.into();
        if value.trim().is_empty() {
            return Err(EquipmentServiceScheduleRegisterError::InvalidIdentifier);
        }
        Ok(Self(value))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// A manually configured calibration or maintenance deadline.
///
/// The domain does not impose a universal service interval: each laboratory
/// supplies the deadline appropriate to its equipment and procedures.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EquipmentServiceSchedule {
    id: EquipmentServiceScheduleId,
    equipment_id: EquipmentId,
    kind: EquipmentOperationKind,
    due_at: i64,
}

impl EquipmentServiceSchedule {
    pub fn new(
        id: EquipmentServiceScheduleId,
        equipment_id: EquipmentId,
        kind: EquipmentOperationKind,
        due_at: i64,
    ) -> Result<Self, EquipmentServiceScheduleRegisterError> {
        if !matches!(
            kind,
            EquipmentOperationKind::Calibration | EquipmentOperationKind::Maintenance
        ) {
            return Err(EquipmentServiceScheduleRegisterError::InvalidServiceKind);
        }
        Ok(Self {
            id,
            equipment_id,
            kind,
            due_at,
        })
    }

    pub fn id(&self) -> &EquipmentServiceScheduleId {
        &self.id
    }

    pub fn equipment_id(&self) -> &EquipmentId {
        &self.equipment_id
    }

    pub fn kind(&self) -> EquipmentOperationKind {
        self.kind
    }

    pub fn due_at(&self) -> i64 {
        self.due_at
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum EquipmentServiceScheduleRegisterError {
    InvalidIdentifier,
    InvalidServiceKind,
    DuplicateScheduleId,
    EquipmentNotFound(EquipmentId),
    DueBeforeCommissioning,
}

/// Validated, configurable service deadlines for registered equipment.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EquipmentServiceScheduleRegister {
    schedules: Vec<EquipmentServiceSchedule>,
}

impl EquipmentServiceScheduleRegister {
    pub fn new(
        equipment: &EquipmentRegister,
        schedules: Vec<EquipmentServiceSchedule>,
    ) -> Result<Self, EquipmentServiceScheduleRegisterError> {
        let mut ids = HashSet::with_capacity(schedules.len());
        for schedule in &schedules {
            if !ids.insert(schedule.id.clone()) {
                return Err(EquipmentServiceScheduleRegisterError::DuplicateScheduleId);
            }
            let item = equipment.get(&schedule.equipment_id).ok_or_else(|| {
                EquipmentServiceScheduleRegisterError::EquipmentNotFound(
                    schedule.equipment_id.clone(),
                )
            })?;
            if schedule.due_at < item.commissioned_at {
                return Err(EquipmentServiceScheduleRegisterError::DueBeforeCommissioning);
            }
        }
        Ok(Self { schedules })
    }

    pub fn schedules(&self) -> &[EquipmentServiceSchedule] {
        &self.schedules
    }

    /// Adds a deadline after validating its identity and equipment reference.
    pub fn append(
        &mut self,
        equipment: &EquipmentRegister,
        schedule: EquipmentServiceSchedule,
    ) -> Result<(), EquipmentServiceScheduleRegisterError> {
        if self
            .schedules
            .iter()
            .any(|existing| existing.id == schedule.id)
        {
            return Err(EquipmentServiceScheduleRegisterError::DuplicateScheduleId);
        }

        let item = equipment.get(&schedule.equipment_id).ok_or_else(|| {
            EquipmentServiceScheduleRegisterError::EquipmentNotFound(schedule.equipment_id.clone())
        })?;
        if schedule.due_at < item.commissioned_at {
            return Err(EquipmentServiceScheduleRegisterError::DueBeforeCommissioning);
        }

        self.schedules.push(schedule);
        Ok(())
    }

    /// Returns deadlines reached at or before the supplied timestamp, earliest first.
    pub fn due_at(&self, timestamp: i64) -> Vec<&EquipmentServiceSchedule> {
        let mut due = self
            .schedules
            .iter()
            .filter(|schedule| schedule.due_at <= timestamp)
            .collect::<Vec<_>>();
        due.sort_by_key(|schedule| schedule.due_at);
        due
    }

    /// Returns due schedules without a matching service operation recorded by the timestamp.
    pub fn outstanding_at<'a>(
        &'a self,
        timestamp: i64,
        operations: &[EquipmentOperation],
    ) -> Vec<&'a EquipmentServiceSchedule> {
        self.due_at(timestamp)
            .into_iter()
            .filter(|schedule| {
                !operations.iter().any(|operation| {
                    operation.equipment_id == schedule.equipment_id
                        && operation.kind == schedule.kind
                        && operation.occurred_at >= schedule.due_at
                        && operation.occurred_at <= timestamp
                })
            })
            .collect()
    }
}

/// Read-only operational snapshot for one registered equipment item.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EquipmentOperationalReport<'a> {
    equipment: &'a Equipment,
    latest_operation: Option<&'a EquipmentOperation>,
    latest_service: Option<&'a EquipmentOperation>,
    outstanding_schedules: Vec<&'a EquipmentServiceSchedule>,
}

impl<'a> EquipmentOperationalReport<'a> {
    pub fn equipment(&self) -> &'a Equipment {
        self.equipment
    }

    pub fn latest_operation(&self) -> Option<&'a EquipmentOperation> {
        self.latest_operation
    }

    pub fn latest_service(&self) -> Option<&'a EquipmentOperation> {
        self.latest_service
    }

    pub fn outstanding_schedules(&self) -> &[&'a EquipmentServiceSchedule] {
        &self.outstanding_schedules
    }
}

impl EquipmentRegister {
    /// Builds one consistent read model per registered item at the requested instant.
    ///
    /// Activity and service history are taken from the validated operation register;
    /// outstanding deadlines are evaluated against that same timestamp.
    pub fn operational_reports<'a>(
        &'a self,
        operations: &'a EquipmentOperationRegister,
        schedules: &'a EquipmentServiceScheduleRegister,
        timestamp: i64,
    ) -> Vec<EquipmentOperationalReport<'a>> {
        self.equipment
            .iter()
            .map(|item| EquipmentOperationalReport {
                equipment: item,
                latest_operation: operations
                    .operations()
                    .iter()
                    .rev()
                    .find(|operation| {
                        operation.equipment_id == item.id && operation.occurred_at <= timestamp
                    }),
                latest_service: operations.operations().iter().rev().find(|operation| {
                    operation.equipment_id == item.id
                        && operation.occurred_at <= timestamp
                        && matches!(
                            operation.kind,
                            EquipmentOperationKind::Calibration
                                | EquipmentOperationKind::Maintenance
                        )
                }),
                outstanding_schedules: schedules
                    .outstanding_at(timestamp, operations.operations())
                    .into_iter()
                    .filter(|schedule| schedule.equipment_id == item.id)
                    .collect(),
            })
            .collect()
    }
}
