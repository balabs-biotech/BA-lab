//! Laboratory-owned protocol building blocks.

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
