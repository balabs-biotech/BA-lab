//! Laboratory-owned protocol building blocks.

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

#[cfg(test)]
mod tests {
    use super::ProtocolStep;

    #[test]
    fn protocol_step_preserves_its_order_and_instruction() {
        let step = ProtocolStep::new(2, "Inoculate", "Transfer aseptically");
        assert_eq!(step.number(), 2);
        assert_eq!(step.title(), "Inoculate");
        assert_eq!(step.instruction(), "Transfer aseptically");
    }

    #[test]
    fn protocol_step_keeps_supplied_text_without_implicit_normalization() {
        let step = ProtocolStep::new(1, "  Prepare  ", "  Sterilize  ");
        assert_eq!(step.title(), "  Prepare  ");
        assert_eq!(step.instruction(), "  Sterilize  ");
    }
}
