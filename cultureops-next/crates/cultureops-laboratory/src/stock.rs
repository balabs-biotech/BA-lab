use std::collections::{HashMap, HashSet};

use crate::{MaterialLotId, MaterialLotRegister, MaterialLotRegisterError};

/// Stable identity for one immutable stock movement.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct StockMovementId(String);

impl StockMovementId {
    pub fn parse(value: impl Into<String>) -> Result<Self, StockMovementError> {
        let value = value.into();
        if value.trim().is_empty() {
            return Err(StockMovementError::InvalidIdentifier);
        }
        Ok(Self(value))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Physical reason for a change in a lot's on-hand quantity.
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
        id: impl Into<String>,
        lot_id: impl Into<String>,
        kind: StockMovementKind,
        quantity_delta: f64,
        occurred_at: i64,
        reason: Option<String>,
    ) -> Result<Self, StockMovementError> {
        let id = StockMovementId::parse(id)?;
        let lot_id = MaterialLotId::parse(lot_id).map_err(|_| StockMovementError::InvalidLotId)?;
        if !quantity_delta.is_finite()
            || quantity_delta == 0.0
            || (kind != StockMovementKind::Adjustment && quantity_delta >= 0.0)
        {
            return Err(StockMovementError::InvalidDelta);
        }
        if kind == StockMovementKind::Adjustment
            && reason
                .as_ref()
                .map_or(true, |value| value.trim().is_empty())
        {
            return Err(StockMovementError::InvalidAdjustmentReason);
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

/// Validated stock ledger. Current and historical balances are derived from
/// the received lot quantity plus its ordered immutable movements.
#[derive(Clone, Debug, PartialEq)]
pub struct StockLedger {
    movements: Vec<StockMovement>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StockMovementError {
    InvalidIdentifier,
    InvalidLotId,
    InvalidDelta,
    InvalidAdjustmentReason,
    DuplicateMovementId,
    LotNotFound,
    MovementBeforeReceipt,
    BalanceWouldBecomeNegative,
}

impl StockLedger {
    pub fn new(
        mut movements: Vec<StockMovement>,
        lots: &MaterialLotRegister,
    ) -> Result<Self, StockMovementError> {
        let mut unique = HashSet::with_capacity(movements.len());
        for movement in &movements {
            if !unique.insert(movement.id.clone()) {
                return Err(StockMovementError::DuplicateMovementId);
            }
            lots.lot(&movement.lot_id).map_err(|error| match error {
                MaterialLotRegisterError::LotNotFound
                | MaterialLotRegisterError::MaterialNotFound => StockMovementError::LotNotFound,
                _ => StockMovementError::LotNotFound,
            })?;
        }

        movements.sort_by_key(|movement| movement.occurred_at);
        let mut balances: HashMap<MaterialLotId, f64> = HashMap::new();
        for movement in &movements {
            let lot = lots
                .lot(&movement.lot_id)
                .map_err(|_| StockMovementError::LotNotFound)?;
            if movement.occurred_at < lot.received_at() {
                return Err(StockMovementError::MovementBeforeReceipt);
            }
            let balance = balances
                .entry(movement.lot_id.clone())
                .or_insert(lot.quantity());
            *balance += movement.quantity_delta;
            if *balance < -f64::EPSILON {
                return Err(StockMovementError::BalanceWouldBecomeNegative);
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
    ) -> Result<f64, StockMovementError> {
        let lot = lots
            .lot(lot_id)
            .map_err(|_| StockMovementError::LotNotFound)?;
        if at < lot.received_at() {
            return Ok(0.0);
        }
        Ok(self
            .movements
            .iter()
            .filter(|movement| &movement.lot_id == lot_id && movement.occurred_at <= at)
            .fold(lot.quantity(), |balance, movement| {
                balance + movement.quantity_delta
            }))
    }

    pub fn balance(
        &self,
        lot_id: &MaterialLotId,
        lots: &MaterialLotRegister,
    ) -> Result<f64, StockMovementError> {
        let lot = lots
            .lot(lot_id)
            .map_err(|_| StockMovementError::LotNotFound)?;
        Ok(self
            .movements
            .iter()
            .filter(|movement| &movement.lot_id == lot_id)
            .fold(lot.quantity(), |balance, movement| {
                balance + movement.quantity_delta
            }))
    }
}

/// Stable identity for one stock reservation.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct StockReservationId(String);

/// Stable identity for one reservation lifecycle event.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct StockReservationEventId(String);

macro_rules! impl_stock_id {
    ($type:ty, $error:ty) => {
        impl $type {
            pub fn parse(value: impl Into<String>) -> Result<Self, $error> {
                let value = value.into();
                if value.trim().is_empty() {
                    return Err(<$error>::InvalidIdentifier);
                }
                Ok(Self(value))
            }

            pub fn as_str(&self) -> &str {
                &self.0
            }
        }
    };
}

impl_stock_id!(StockReservationId, StockReservationError);
impl_stock_id!(StockReservationEventId, StockReservationError);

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
    ) -> Result<Self, StockReservationError> {
        if !quantity.is_finite()
            || (kind == StockReservationEventKind::Reserved && quantity <= 0.0)
            || (kind == StockReservationEventKind::Released && quantity != 0.0)
        {
            return Err(StockReservationError::InvalidQuantity);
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

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StockReservationError {
    InvalidIdentifier,
    InvalidQuantity,
    DuplicateEventId,
    DuplicateReservationId,
    LotNotFound,
    MovementBeforeReceipt,
    ReservationNotActive,
    LotMismatch,
    ExceedsAvailable,
    Stock(StockMovementError),
}

#[derive(Clone, Debug, PartialEq)]
pub struct StockReservationRegister {
    events: Vec<StockReservationEvent>,
    active: HashMap<StockReservationId, (MaterialLotId, f64)>,
}

impl StockReservationRegister {
    pub fn new(
        events: Vec<StockReservationEvent>,
        lots: &MaterialLotRegister,
        stock: &StockLedger,
    ) -> Result<Self, StockReservationError> {
        Self::build(events, lots, stock, true)
    }

    /// Builds reservation state for a production fulfillment calculation.
    /// Stock coverage is deferred until linked consumption has been reconciled.
    pub fn new_for_fulfillment(
        events: Vec<StockReservationEvent>,
        lots: &MaterialLotRegister,
        stock: &StockLedger,
    ) -> Result<Self, StockReservationError> {
        Self::build(events, lots, stock, false)
    }

    fn build(
        mut events: Vec<StockReservationEvent>,
        lots: &MaterialLotRegister,
        stock: &StockLedger,
        validate_future_stock_coverage: bool,
    ) -> Result<Self, StockReservationError> {
        let mut event_ids = HashSet::with_capacity(events.len());
        let mut seen_reservations = HashSet::new();
        let mut active: HashMap<StockReservationId, (MaterialLotId, f64)> = HashMap::new();
        events.sort_by_key(|event| event.occurred_at);

        for event in &events {
            if !event_ids.insert(event.id.clone()) {
                return Err(StockReservationError::DuplicateEventId);
            }
            let lot = lots
                .lot(&event.lot_id)
                .map_err(|_| StockReservationError::LotNotFound)?;
            if event.occurred_at < lot.received_at() {
                return Err(StockReservationError::MovementBeforeReceipt);
            }

            match event.kind {
                StockReservationEventKind::Reserved => {
                    if !seen_reservations.insert(event.reservation_id.clone()) {
                        return Err(StockReservationError::DuplicateReservationId);
                    }
                    let already_reserved: f64 = active
                        .values()
                        .filter(|(lot_id, _)| lot_id == &event.lot_id)
                        .map(|(_, quantity)| *quantity)
                        .sum();
                    let on_hand = stock
                        .balance_at(&event.lot_id, lots, event.occurred_at)
                        .map_err(StockReservationError::Stock)?;
                    if event.quantity() > on_hand - already_reserved + f64::EPSILON {
                        return Err(StockReservationError::ExceedsAvailable);
                    }
                    active.insert(
                        event.reservation_id.clone(),
                        (event.lot_id.clone(), event.quantity()),
                    );
                }
                StockReservationEventKind::Released => {
                    let Some((reserved_lot, _)) = active.remove(&event.reservation_id) else {
                        return Err(StockReservationError::ReservationNotActive);
                    };
                    if reserved_lot != event.lot_id {
                        return Err(StockReservationError::LotMismatch);
                    }
                }
            }
        }

        // A later physical movement must not consume quantity already held by
        // an active reservation. Check every point where either ledger changes.
        if validate_future_stock_coverage {
            let mut checkpoints: Vec<i64> = events.iter().map(|event| event.occurred_at).collect();
            checkpoints.extend(stock.movements().iter().map(StockMovement::occurred_at));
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
                    let on_hand = stock
                        .balance_at(&lot_id, lots, checkpoint)
                        .map_err(StockReservationError::Stock)?;
                    if held_quantity > on_hand + f64::EPSILON {
                        return Err(StockReservationError::ExceedsAvailable);
                    }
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
    ) -> Result<f64, StockReservationError> {
        let on_hand = stock
            .balance(lot_id, lots)
            .map_err(StockReservationError::Stock)?;
        Ok(on_hand - self.reserved_quantity(lot_id))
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

/// Stable identity for one production allocation.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct StockAllocationId(String);

/// Stable identity for one allocation lifecycle event.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct StockAllocationEventId(String);

impl_stock_id!(StockAllocationId, StockAllocationError);
impl_stock_id!(StockAllocationEventId, StockAllocationError);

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
    operation_id: crate::ProductionOperationId,
    kind: StockAllocationEventKind,
    quantity: f64,
    occurred_at: i64,
}

impl StockAllocationEvent {
    pub fn new(
        id: StockAllocationEventId,
        allocation_id: StockAllocationId,
        reservation_id: StockReservationId,
        operation_id: crate::ProductionOperationId,
        kind: StockAllocationEventKind,
        quantity: f64,
        occurred_at: i64,
    ) -> Result<Self, StockAllocationError> {
        if !quantity.is_finite()
            || (kind == StockAllocationEventKind::Allocated && quantity <= 0.0)
            || (kind == StockAllocationEventKind::Released && quantity != 0.0)
        {
            return Err(StockAllocationError::InvalidQuantity);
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

    pub fn operation_id(&self) -> &crate::ProductionOperationId {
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

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StockAllocationError {
    InvalidIdentifier,
    InvalidQuantity,
    DuplicateEventId,
    DuplicateAllocationId,
    ReservationNotActive,
    ExceedsReservation,
    OperationMismatch,
}

#[derive(Clone, Debug, PartialEq)]
pub struct StockAllocationRegister {
    events: Vec<StockAllocationEvent>,
    active: HashMap<StockAllocationId, (StockReservationId, crate::ProductionOperationId, f64)>,
}

impl StockAllocationRegister {
    pub fn new(
        mut events: Vec<StockAllocationEvent>,
        reservations: &StockReservationRegister,
    ) -> Result<Self, StockAllocationError> {
        let mut event_ids = HashSet::with_capacity(events.len());
        let mut seen_allocations = HashSet::new();
        let mut active: HashMap<
            StockAllocationId,
            (StockReservationId, crate::ProductionOperationId, f64),
        > = HashMap::new();
        events.sort_by_key(|event| event.occurred_at);

        for event in &events {
            if !event_ids.insert(event.id.clone()) {
                return Err(StockAllocationError::DuplicateEventId);
            }
            match event.kind {
                StockAllocationEventKind::Allocated => {
                    let Some((_, reserved_quantity)) = reservations
                        .active_reservation_at(&event.reservation_id, event.occurred_at)
                    else {
                        return Err(StockAllocationError::ReservationNotActive);
                    };
                    if !seen_allocations.insert(event.allocation_id.clone()) {
                        return Err(StockAllocationError::DuplicateAllocationId);
                    }
                    let already_allocated: f64 = active
                        .values()
                        .filter(|(reservation_id, _, _)| reservation_id == &event.reservation_id)
                        .map(|(_, _, quantity)| *quantity)
                        .sum();
                    if already_allocated + event.quantity > reserved_quantity + f64::EPSILON {
                        return Err(StockAllocationError::ExceedsReservation);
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
                        return Err(StockAllocationError::ReservationNotActive);
                    };
                    if reservation_id != event.reservation_id || operation_id != event.operation_id
                    {
                        return Err(StockAllocationError::OperationMismatch);
                    }
                }
            }
        }

        // Allocations must not outlive the reservation that backs them.
        let mut checkpoints: Vec<i64> = events.iter().map(|event| event.occurred_at).collect();
        checkpoints.extend(
            reservations
                .events()
                .iter()
                .map(StockReservationEvent::occurred_at),
        );
        checkpoints.sort_unstable();
        checkpoints.dedup();

        for checkpoint in checkpoints {
            let mut active_at_checkpoint: HashMap<
                StockAllocationId,
                (StockReservationId, crate::ProductionOperationId, f64),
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
                    return Err(StockAllocationError::ReservationNotActive);
                }
            }
        }

        Ok(Self { events, active })
    }

    pub fn events(&self) -> &[StockAllocationEvent] {
        &self.events
    }

    pub fn allocated_quantity(&self, operation_id: &crate::ProductionOperationId) -> f64 {
        self.active
            .values()
            .filter(|(_, active_operation, _)| active_operation == operation_id)
            .map(|(_, _, quantity)| *quantity)
            .sum()
    }

    pub fn allocations_for_operation(
        &self,
        operation_id: &crate::ProductionOperationId,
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Material, MaterialCategory, MaterialLot, MaterialRegister};

    fn setup() -> (MaterialLotRegister, MaterialLotId) {
        let materials = MaterialRegister::new(vec![Material::new(
            "MAT-STOCK",
            "Grain",
            MaterialCategory::Substrate,
        )
        .unwrap()])
        .unwrap();
        let lot_id = MaterialLotId::parse("LOT-STOCK").unwrap();
        let lots = MaterialLotRegister::new(
            vec![MaterialLot::new(
                "LOT-STOCK",
                "MAT-STOCK",
                "SUPPLIER-BATCH-01",
                100,
                None,
                10.0,
                "kg",
            )
            .unwrap()],
            &materials,
        )
        .unwrap();
        (lots, lot_id)
    }

    fn movement(id: &str, kind: StockMovementKind, delta: f64, at: i64) -> StockMovement {
        StockMovement::new(
            id,
            "LOT-STOCK",
            kind,
            delta,
            at,
            (kind == StockMovementKind::Adjustment).then(|| "inventory count".to_owned()),
        )
        .unwrap()
    }

    #[test]
    fn ledger_derives_current_and_historical_balances_from_received_quantity() {
        let (lots, lot_id) = setup();
        let ledger = StockLedger::new(
            vec![
                movement("M-CONSUME", StockMovementKind::Consumed, -2.0, 110),
                movement("M-LOSS", StockMovementKind::Lost, -1.0, 120),
                movement("M-ADJUST", StockMovementKind::Adjustment, 0.5, 130),
            ],
            &lots,
        )
        .unwrap();

        assert!((ledger.balance_at(&lot_id, &lots, 115).unwrap() - 8.0).abs() < f64::EPSILON);
        assert!((ledger.balance(&lot_id, &lots).unwrap() - 7.5).abs() < f64::EPSILON);
    }

    #[test]
    fn historical_balance_is_zero_before_the_lot_was_received() {
        let (lots, lot_id) = setup();
        let ledger = StockLedger::new(vec![], &lots).unwrap();

        assert_eq!(ledger.balance_at(&lot_id, &lots, 99).unwrap(), 0.0);
        assert_eq!(ledger.balance_at(&lot_id, &lots, 100).unwrap(), 10.0);
    }

    #[test]
    fn ledger_sorts_movements_chronologically_and_keeps_equal_time_order() {
        let (lots, lot_id) = setup();
        let ledger = StockLedger::new(
            vec![
                movement("LATE", StockMovementKind::Consumed, -3.0, 120),
                movement("EARLY", StockMovementKind::Consumed, -2.0, 110),
                movement("SAME-TIME", StockMovementKind::Lost, -1.0, 110),
            ],
            &lots,
        )
        .unwrap();

        assert_eq!(
            ledger
                .movements_for_lot(&lot_id)
                .iter()
                .map(|item| item.id().as_str())
                .collect::<Vec<_>>(),
            vec!["EARLY", "SAME-TIME", "LATE"]
        );
    }

    #[test]
    fn ledger_rejects_negative_balance_and_movements_before_receipt() {
        let (lots, _) = setup();
        assert_eq!(
            StockLedger::new(
                vec![movement(
                    "OVERDRAW",
                    StockMovementKind::Consumed,
                    -11.0,
                    110
                )],
                &lots
            ),
            Err(StockMovementError::BalanceWouldBecomeNegative)
        );
        assert_eq!(
            StockLedger::new(
                vec![movement("TOO-EARLY", StockMovementKind::Consumed, -1.0, 99)],
                &lots
            ),
            Err(StockMovementError::MovementBeforeReceipt)
        );
    }

    #[test]
    fn movement_validates_delta_and_requires_reason_for_adjustments() {
        assert_eq!(
            StockMovement::new(
                "M-ZERO",
                "LOT-STOCK",
                StockMovementKind::Consumed,
                0.0,
                110,
                None,
            ),
            Err(StockMovementError::InvalidDelta)
        );
        assert_eq!(
            StockMovement::new(
                "M-POSITIVE-CONSUMPTION",
                "LOT-STOCK",
                StockMovementKind::Consumed,
                1.0,
                110,
                None,
            ),
            Err(StockMovementError::InvalidDelta)
        );
        assert_eq!(
            StockMovement::new(
                "M-NAN",
                "LOT-STOCK",
                StockMovementKind::Lost,
                f64::NAN,
                110,
                None,
            ),
            Err(StockMovementError::InvalidDelta)
        );
        assert_eq!(
            StockMovement::new(
                "M-ADJUST",
                "LOT-STOCK",
                StockMovementKind::Adjustment,
                1.0,
                110,
                Some(" ".to_owned()),
            ),
            Err(StockMovementError::InvalidAdjustmentReason)
        );
    }

    #[test]
    fn ledger_rejects_unknown_lots_and_duplicate_movement_ids() {
        let (lots, _) = setup();
        let missing = StockMovement::new(
            "M-MISSING",
            "LOT-MISSING",
            StockMovementKind::Consumed,
            -1.0,
            110,
            None,
        )
        .unwrap();
        assert_eq!(
            StockLedger::new(vec![missing], &lots),
            Err(StockMovementError::LotNotFound)
        );
        assert_eq!(
            StockLedger::new(
                vec![
                    movement("DUPLICATE", StockMovementKind::Consumed, -1.0, 110),
                    movement("DUPLICATE", StockMovementKind::Lost, -1.0, 120),
                ],
                &lots,
            ),
            Err(StockMovementError::DuplicateMovementId)
        );
    }
}

#[cfg(test)]
mod stock_commitment_tests {
    use super::*;
    use crate::{Material, MaterialCategory, MaterialLot, MaterialRegister, ProductionOperationId};

    fn setup() -> (MaterialLotRegister, MaterialLotId, StockLedger) {
        let materials = MaterialRegister::new(vec![Material::new(
            "MAT-COMMIT",
            "Grain",
            MaterialCategory::Substrate,
        )
        .unwrap()])
        .unwrap();
        let lot_id = MaterialLotId::parse("LOT-COMMIT").unwrap();
        let lots = MaterialLotRegister::new(
            vec![MaterialLot::new(
                "LOT-COMMIT",
                "MAT-COMMIT",
                "SUPPLIER-BATCH-01",
                100,
                None,
                10.0,
                "kg",
            )
            .unwrap()],
            &materials,
        )
        .unwrap();
        let stock = StockLedger::new(vec![], &lots).unwrap();
        (lots, lot_id, stock)
    }

    fn reservation_event(
        event_id: &str,
        reservation_id: &str,
        kind: StockReservationEventKind,
        quantity: f64,
        at: i64,
    ) -> StockReservationEvent {
        StockReservationEvent::new(
            StockReservationEventId::parse(event_id).unwrap(),
            StockReservationId::parse(reservation_id).unwrap(),
            MaterialLotId::parse("LOT-COMMIT").unwrap(),
            kind,
            quantity,
            at,
        )
        .unwrap()
    }

    fn allocation_event(
        event_id: &str,
        allocation_id: &str,
        reservation_id: &str,
        operation_id: &str,
        kind: StockAllocationEventKind,
        quantity: f64,
        at: i64,
    ) -> StockAllocationEvent {
        StockAllocationEvent::new(
            StockAllocationEventId::parse(event_id).unwrap(),
            StockAllocationId::parse(allocation_id).unwrap(),
            StockReservationId::parse(reservation_id).unwrap(),
            ProductionOperationId::parse(operation_id).unwrap(),
            kind,
            quantity,
            at,
        )
        .unwrap()
    }

    #[test]
    fn reservations_reduce_available_quantity_and_release_in_event_order() {
        let (lots, lot_id, stock) = setup();
        let register = StockReservationRegister::new(
            vec![
                reservation_event(
                    "RE-1",
                    "RES-1",
                    StockReservationEventKind::Reserved,
                    3.0,
                    110,
                ),
                reservation_event(
                    "RE-2",
                    "RES-1",
                    StockReservationEventKind::Released,
                    0.0,
                    130,
                ),
                reservation_event(
                    "RE-3",
                    "RES-2",
                    StockReservationEventKind::Reserved,
                    4.0,
                    140,
                ),
            ],
            &lots,
            &stock,
        )
        .unwrap();

        assert!((register.reserved_quantity(&lot_id) - 4.0).abs() < f64::EPSILON);
        assert!(
            (register.available_quantity(&lot_id, &lots, &stock).unwrap() - 6.0).abs()
                < f64::EPSILON
        );
        assert!((stock.balance(&lot_id, &lots).unwrap() - 10.0).abs() < f64::EPSILON);
        assert!(!register.is_active(&StockReservationId::parse("RES-1").unwrap()));
        assert!(register.is_active(&StockReservationId::parse("RES-2").unwrap()));
        assert!(register
            .active_reservation_at(&StockReservationId::parse("RES-1").unwrap(), 120)
            .is_some());
        assert!(register
            .active_reservation_at(&StockReservationId::parse("RES-1").unwrap(), 130)
            .is_none());
    }

    #[test]
    fn reservations_reject_overcommit_duplicate_ids_and_invalid_release() {
        let (lots, _, stock) = setup();
        assert_eq!(
            StockReservationRegister::new(
                vec![reservation_event(
                    "RE-OVER",
                    "RES-OVER",
                    StockReservationEventKind::Reserved,
                    11.0,
                    110,
                )],
                &lots,
                &stock,
            ),
            Err(StockReservationError::ExceedsAvailable)
        );
        assert_eq!(
            StockReservationRegister::new(
                vec![
                    reservation_event(
                        "RE-DUP",
                        "RES-A",
                        StockReservationEventKind::Reserved,
                        1.0,
                        110,
                    ),
                    reservation_event(
                        "RE-DUP",
                        "RES-B",
                        StockReservationEventKind::Reserved,
                        1.0,
                        120,
                    ),
                ],
                &lots,
                &stock,
            ),
            Err(StockReservationError::DuplicateEventId)
        );
        assert_eq!(
            StockReservationRegister::new(
                vec![
                    reservation_event(
                        "RE-A",
                        "RES-A",
                        StockReservationEventKind::Reserved,
                        1.0,
                        110,
                    ),
                    reservation_event(
                        "RE-B",
                        "RES-A",
                        StockReservationEventKind::Reserved,
                        1.0,
                        120,
                    ),
                ],
                &lots,
                &stock,
            ),
            Err(StockReservationError::DuplicateReservationId)
        );
        assert_eq!(
            StockReservationRegister::new(
                vec![reservation_event(
                    "RE-RELEASE",
                    "RES-MISSING",
                    StockReservationEventKind::Released,
                    0.0,
                    120,
                )],
                &lots,
                &stock,
            ),
            Err(StockReservationError::ReservationNotActive)
        );
    }

    #[test]
    fn reservation_cannot_be_preserved_if_later_stock_movements_spend_its_quantity() {
        let (lots, _, _) = setup();
        let stock = StockLedger::new(
            vec![StockMovement::new(
                "M-CONSUME",
                "LOT-COMMIT",
                StockMovementKind::Consumed,
                -8.0,
                120,
                None,
            )
            .unwrap()],
            &lots,
        )
        .unwrap();

        assert_eq!(
            StockReservationRegister::new(
                vec![reservation_event(
                    "RE-HOLD",
                    "RES-HOLD",
                    StockReservationEventKind::Reserved,
                    3.0,
                    110,
                )],
                &lots,
                &stock,
            ),
            Err(StockReservationError::ExceedsAvailable)
        );
    }

    #[test]
    fn allocations_consume_reserved_quantity_and_release_by_original_operation() {
        let (lots, _, stock) = setup();
        let reservations = StockReservationRegister::new(
            vec![reservation_event(
                "RE-RESERVE",
                "RES-ALLOC",
                StockReservationEventKind::Reserved,
                6.0,
                110,
            )],
            &lots,
            &stock,
        )
        .unwrap();
        let allocations = StockAllocationRegister::new(
            vec![
                allocation_event(
                    "AE-ALLOC",
                    "ALLOC-1",
                    "RES-ALLOC",
                    "OP-1",
                    StockAllocationEventKind::Allocated,
                    4.0,
                    120,
                ),
                allocation_event(
                    "AE-RELEASE",
                    "ALLOC-1",
                    "RES-ALLOC",
                    "OP-1",
                    StockAllocationEventKind::Released,
                    0.0,
                    130,
                ),
            ],
            &reservations,
        )
        .unwrap();

        let operation_id = ProductionOperationId::parse("OP-1").unwrap();
        assert_eq!(allocations.allocated_quantity(&operation_id), 0.0);
        assert!(allocations
            .allocations_for_operation(&operation_id)
            .is_empty());
        assert_eq!(
            allocations
                .allocated_from_reservation(&StockReservationId::parse("RES-ALLOC").unwrap()),
            0.0
        );
    }

    #[test]
    fn allocations_reject_excess_quantity_and_operation_mismatch_on_release() {
        let (lots, _, stock) = setup();
        let reservations = StockReservationRegister::new(
            vec![reservation_event(
                "RE-RESERVE",
                "RES-ALLOC",
                StockReservationEventKind::Reserved,
                6.0,
                110,
            )],
            &lots,
            &stock,
        )
        .unwrap();
        assert_eq!(
            StockAllocationRegister::new(
                vec![
                    allocation_event(
                        "AE-1",
                        "ALLOC-1",
                        "RES-ALLOC",
                        "OP-1",
                        StockAllocationEventKind::Allocated,
                        4.0,
                        120,
                    ),
                    allocation_event(
                        "AE-2",
                        "ALLOC-2",
                        "RES-ALLOC",
                        "OP-2",
                        StockAllocationEventKind::Allocated,
                        3.0,
                        130,
                    ),
                ],
                &reservations,
            ),
            Err(StockAllocationError::ExceedsReservation)
        );
        assert_eq!(
            StockAllocationRegister::new(
                vec![
                    allocation_event(
                        "AE-1",
                        "ALLOC-1",
                        "RES-ALLOC",
                        "OP-1",
                        StockAllocationEventKind::Allocated,
                        2.0,
                        120,
                    ),
                    allocation_event(
                        "AE-2",
                        "ALLOC-1",
                        "RES-ALLOC",
                        "OP-2",
                        StockAllocationEventKind::Released,
                        0.0,
                        130,
                    ),
                ],
                &reservations,
            ),
            Err(StockAllocationError::OperationMismatch)
        );
    }

    #[test]
    fn allocation_cannot_outlive_its_backing_reservation() {
        let (lots, _, stock) = setup();
        let reservations = StockReservationRegister::new(
            vec![
                reservation_event(
                    "RE-1",
                    "RES-ALLOC",
                    StockReservationEventKind::Reserved,
                    6.0,
                    110,
                ),
                reservation_event(
                    "RE-2",
                    "RES-ALLOC",
                    StockReservationEventKind::Released,
                    0.0,
                    130,
                ),
            ],
            &lots,
            &stock,
        )
        .unwrap();

        assert_eq!(
            StockAllocationRegister::new(
                vec![allocation_event(
                    "AE-1",
                    "ALLOC-1",
                    "RES-ALLOC",
                    "OP-1",
                    StockAllocationEventKind::Allocated,
                    2.0,
                    120,
                )],
                &reservations,
            ),
            Err(StockAllocationError::ReservationNotActive)
        );
    }

    #[test]
    fn fulfillment_reconciles_consumption_against_allocation_and_reservation() {
        let (lots, lot_id, stock) = setup();
        let stock = StockLedger::new(
            vec![movement("M-CONSUMED", StockMovementKind::Consumed, -3.0, 130)],
            &lots,
        )
        .unwrap();
        let reservations = StockReservationRegister::new_for_fulfillment(
            vec![reservation_event(
                "RE-1",
                "RES-1",
                StockReservationEventKind::Reserved,
                5.0,
                110,
            )],
            &lots,
            &stock,
        )
        .unwrap();
        let allocations = StockAllocationRegister::new(
            vec![allocation_event(
                "AE-1",
                "ALLOC-1",
                "RES-1",
                "OP-1",
                StockAllocationEventKind::Allocated,
                5.0,
                120,
            )],
            &reservations,
        )
        .unwrap();
        let fulfillment = StockFulfillmentRegister::new(
            vec![StockConsumptionLink::new(
                StockAllocationId::parse("ALLOC-1").unwrap(),
                StockMovementId::parse("M-CONSUMED").unwrap(),
            )],
            &lots,
            &stock,
            &reservations,
            &allocations,
        )
        .unwrap();

        assert_eq!(
            fulfillment.consumed_quantity_for_allocation(
                &StockAllocationId::parse("ALLOC-1").unwrap()
            ),
            3.0
        );
        assert_eq!(
            fulfillment.remaining_reserved_quantity(
                &StockReservationId::parse("RES-1").unwrap(),
                &reservations
            ),
            2.0
        );
        assert_eq!(
            fulfillment.available_quantity(&lot_id, &lots, &stock, &reservations)
                .unwrap(),
            7.0
        );
    }

}
