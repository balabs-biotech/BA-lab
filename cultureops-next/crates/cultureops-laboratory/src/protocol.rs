//! Immutable laboratory protocol revisions and their validation rules.

use std::collections::HashMap;
use std::fmt;


/// One ordered action in a laboratory procedure.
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

/// Stable identifier for a laboratory protocol family.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct ProtocolId(String);

impl ProtocolId {
    pub fn parse(value: impl Into<String>) -> Result<Self, LaboratoryProtocolError> {
        let value = value.into();
        if value.trim().is_empty() {
            return Err(LaboratoryProtocolError::InvalidIdentifier);
        }
        Ok(Self(value))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ProtocolId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

/// Validation failures for immutable protocol revisions.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LaboratoryProtocolError {
    InvalidIdentifier,
    InvalidVersion,
    InvalidTitle,
    RequiresStep,
    InvalidStepOrder,
    InvalidStepTitle,
    InvalidStepInstruction,
    DuplicateVersion,
    VersionNotFound,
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
    ) -> Result<Self, LaboratoryProtocolError> {
        let title = title.into();
        if version == 0 {
            return Err(LaboratoryProtocolError::InvalidVersion);
        }
        if title.trim().is_empty() {
            return Err(LaboratoryProtocolError::InvalidTitle);
        }
        if steps.is_empty() {
            return Err(LaboratoryProtocolError::RequiresStep);
        }
        for (index, step) in steps.iter().enumerate() {
            let expected =
                u32::try_from(index + 1).map_err(|_| LaboratoryProtocolError::InvalidStepOrder)?;
            if step.number() != expected {
                return Err(LaboratoryProtocolError::InvalidStepOrder);
            }
            if step.title().trim().is_empty() {
                return Err(LaboratoryProtocolError::InvalidStepTitle);
            }
            if step.instruction().trim().is_empty() {
                return Err(LaboratoryProtocolError::InvalidStepInstruction);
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

/// Registry uniquely keyed by (protocol family, immutable revision).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProtocolRegister {
    protocols: Vec<ProtocolDefinition>,
    positions: HashMap<(ProtocolId, u32), usize>,
}

impl ProtocolRegister {
    pub fn new(protocols: Vec<ProtocolDefinition>) -> Result<Self, LaboratoryProtocolError> {
        let mut positions = HashMap::with_capacity(protocols.len());
        for (index, protocol) in protocols.iter().enumerate() {
            if positions
                .insert((protocol.id.clone(), protocol.version), index)
                .is_some()
            {
                return Err(LaboratoryProtocolError::DuplicateVersion);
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
    ) -> Result<&ProtocolDefinition, LaboratoryProtocolError> {
        self.positions
            .get(&(id.clone(), version))
            .map(|index| &self.protocols[*index])
            .ok_or(LaboratoryProtocolError::VersionNotFound)
    }
}

#[cfg(test)]
mod protocol_contract_tests {
    use super::{
        LaboratoryProtocolError, ProtocolDefinition, ProtocolId, ProtocolRegister, ProtocolStep,
    };

    fn valid_protocol() -> ProtocolDefinition {
        ProtocolDefinition::new(
            ProtocolId::parse("PR-01").unwrap(),
            1,
            "Preparation",
            vec![ProtocolStep::new(1, "Prepare", "Prepare the medium")],
        )
        .unwrap()
    }

    #[test]
    fn protocol_id_rejects_blank_values() {
        assert_eq!(
            ProtocolId::parse("  "),
            Err(LaboratoryProtocolError::InvalidIdentifier)
        );
    }

    #[test]
    fn protocol_requires_positive_version_and_nonblank_title() {
        assert_eq!(
            ProtocolDefinition::new(
                ProtocolId::parse("PR-01").unwrap(),
                0,
                "Protocol",
                vec![ProtocolStep::new(1, "Step", "Do")],
            ),
            Err(LaboratoryProtocolError::InvalidVersion)
        );
        assert_eq!(
            ProtocolDefinition::new(
                ProtocolId::parse("PR-01").unwrap(),
                1,
                "  ",
                vec![ProtocolStep::new(1, "Step", "Do")],
            ),
            Err(LaboratoryProtocolError::InvalidTitle)
        );
    }

    #[test]
    fn protocol_requires_ordered_nonempty_valid_steps() {
        assert_eq!(
            ProtocolDefinition::new(ProtocolId::parse("PR-01").unwrap(), 1, "Protocol", vec![]),
            Err(LaboratoryProtocolError::RequiresStep)
        );
        assert_eq!(
            ProtocolDefinition::new(
                ProtocolId::parse("PR-01").unwrap(),
                1,
                "Protocol",
                vec![ProtocolStep::new(2, "Step", "Do")],
            ),
            Err(LaboratoryProtocolError::InvalidStepOrder)
        );
        assert_eq!(
            ProtocolDefinition::new(
                ProtocolId::parse("PR-01").unwrap(),
                1,
                "Protocol",
                vec![ProtocolStep::new(1, " ", "Do")],
            ),
            Err(LaboratoryProtocolError::InvalidStepTitle)
        );
        assert_eq!(
            ProtocolDefinition::new(
                ProtocolId::parse("PR-01").unwrap(),
                1,
                "Protocol",
                vec![ProtocolStep::new(1, "Step", " ")],
            ),
            Err(LaboratoryProtocolError::InvalidStepInstruction)
        );
    }

    #[test]
    fn register_rejects_duplicate_id_and_version_and_supports_exact_lookup() {
        let first = valid_protocol();
        let second = ProtocolDefinition::new(
            ProtocolId::parse("PR-01").unwrap(),
            2,
            "Preparation v2",
            vec![ProtocolStep::new(1, "Prepare", "Prepare")],
        )
        .unwrap();
        let register = ProtocolRegister::new(vec![first.clone(), second]).unwrap();
        assert_eq!(register.protocols().len(), 2);
        assert_eq!(
            register
                .version(&ProtocolId::parse("PR-01").unwrap(), 2)
                .unwrap()
                .version(),
            2
        );
        assert_eq!(
            ProtocolRegister::new(vec![first.clone(), first]),
            Err(LaboratoryProtocolError::DuplicateVersion)
        );
        assert_eq!(
            register.version(&ProtocolId::parse("PR-01").unwrap(), 3),
            Err(LaboratoryProtocolError::VersionNotFound)
        );
    }
}

#[cfg(test)]
mod protocol_step_tests {
    use super::ProtocolStep;

    #[test]
    fn step_preserves_order_and_instruction() {
        let step = ProtocolStep::new(2, "Inoculate", "Transfer aseptically");
        assert_eq!(step.number(), 2);
        assert_eq!(step.title(), "Inoculate");
        assert_eq!(step.instruction(), "Transfer aseptically");
    }

    #[test]
    fn step_preserves_supplied_text_without_normalization() {
        let step = ProtocolStep::new(1, "  Prepare  ", "  Sterilize  ");
        assert_eq!(step.title(), "  Prepare  ");
        assert_eq!(step.instruction(), "  Sterilize  ");
    }
}
