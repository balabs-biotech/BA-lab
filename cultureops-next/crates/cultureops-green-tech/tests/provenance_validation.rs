use cultureops_green_tech::{
    EnvironmentalContextError, EnvironmentalLocationId, EnvironmentalObservationId,
    EnvironmentalObservationKind, EnvironmentalProvider, EnvironmentalQuality,
    ExternalEnvironmentalObservation,
};

fn observation(
    dataset: &str,
    parameter_code: &str,
    unit_code: &str,
    source_url: &str,
) -> Result<ExternalEnvironmentalObservation, EnvironmentalContextError> {
    ExternalEnvironmentalObservation::new(
        EnvironmentalObservationId::parse("observation-provenance").unwrap(),
        EnvironmentalLocationId::parse("field-north").unwrap(),
        EnvironmentalProvider::NasaPower,
        dataset,
        parameter_code,
        12.0,
        unit_code,
        1_800_000_000,
        1_800_010_000,
        1_800_020_000,
        None,
        EnvironmentalObservationKind::GriddedEstimate,
        EnvironmentalQuality::Accepted,
        source_url,
    )
}

#[test]
fn environmental_observation_rejects_control_characters_in_dataset() {
    assert!(matches!(
        observation(
            "POWER\nforged",
            "humidity",
            "%",
            "https://example.org/source",
        ),
        Err(EnvironmentalContextError::InvalidProvenance)
    ));
}

#[test]
fn environmental_observation_rejects_control_characters_in_parameter_code() {
    assert!(matches!(
        observation(
            "POWER",
            "humidity\tforged",
            "%",
            "https://example.org/source",
        ),
        Err(EnvironmentalContextError::InvalidProvenance)
    ));
}

#[test]
fn environmental_observation_rejects_control_characters_in_unit_code() {
    assert!(matches!(
        observation(
            "POWER",
            "humidity",
            "%\rforged",
            "https://example.org/source",
        ),
        Err(EnvironmentalContextError::InvalidProvenance)
    ));
}

#[test]
fn environmental_observation_rejects_control_characters_in_source_url() {
    assert!(matches!(
        observation(
            "POWER",
            "humidity",
            "%",
            "https://example.org/source\nforged",
        ),
        Err(EnvironmentalContextError::InvalidProvenance)
    ));
}
