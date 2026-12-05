//! Application contracts for reading and refreshing provider-sourced context.

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn environmental_query_keeps_location_and_requested_period() {
        let location = EnvironmentalLocationId::parse("field-north").unwrap();
        let query = EnvironmentalContextQuery::new(
            location,
            1_800_000_000,
            1_800_086_400,
        ).unwrap();

        assert_eq!(query.location_id().as_str(), "field-north");
        assert_eq!(query.observed_from(), 1_800_000_000);
        assert_eq!(query.observed_until(), 1_800_086_400);
    }

    #[test]
    fn environmental_query_rejects_reversed_periods() {
        let location = EnvironmentalLocationId::parse("field-south").unwrap();
        let result = EnvironmentalContextQuery::new(
            location,
            1_800_086_400,
            1_800_000_000,
        );

        assert!(matches!(
            result,
            Err(EnvironmentalQueryError::InvalidPeriod)
        ));
    }

    #[test]
    fn environmental_query_rejects_empty_periods() {
        let location = EnvironmentalLocationId::parse("field-east").unwrap();
        let result = EnvironmentalContextQuery::new(
            location,
            1_800_000_000,
            1_800_000_000,
        );

        assert!(matches!(result, Err(EnvironmentalQueryError::EmptyPeriod)));
    }
}
