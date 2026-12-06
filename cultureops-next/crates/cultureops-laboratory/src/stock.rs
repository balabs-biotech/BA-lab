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
