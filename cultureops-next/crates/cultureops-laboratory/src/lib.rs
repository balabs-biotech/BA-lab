use super::{MeasurementSubject, MeasurementSubjectKind};

#[test]
fn culture_subject_keeps_opaque_versioned_reference() {
    let subject = MeasurementSubject::culture("mycology:culture/abc").unwrap();
    assert_eq!(subject.kind(), MeasurementSubjectKind::Culture);
    assert_eq!(subject.reference().as_str(), "mycology:culture/abc");
    assert_eq!(subject.reference().contract_version(), 1);
}

#[test]
fn sample_subject_is_distinct_from_culture_subject() {
    let culture = MeasurementSubject::culture("same-id").unwrap();
    let sample = MeasurementSubject::sample("same-id").unwrap();
    assert_ne!(culture.kind(), sample.kind());
    assert_ne!(culture, sample);
}

#[test]
fn subject_rejects_blank_reference() {
    assert!(MeasurementSubject::culture("  ").is_err());
    assert!(MeasurementSubject::sample("").is_err());
}

#[test]
fn subject_can_read_an_explicit_contract_version() {
    let subject = MeasurementSubject::from_versioned(
        MeasurementSubjectKind::Sample,
        "sample:v2",
        2,
    )
    .unwrap();
    assert_eq!(subject.reference().contract_version(), 2);
}
