# Cross-domain association migration

## Purpose and status

This document records the legacy behavior that must be preserved when the Core association registries are migrated to the Application layer. It is an implementation contract and migration plan, not a claim that the registries have already moved.

The current transitional implementation is in `cultureops-core/src/lib.rs`. The target contracts are in `cultureops-application`:

- `link_associations.rs`: opaque references, relationship kinds, context requirements and duplicate-link validation;
- `relationship_validation.rs`: relationship invariants over normalized resolver results.

The five legacy registries remain authoritative until a concrete resolver/adapter is implemented and verified against the compatibility tests.

## Ownership and dependency direction

The intended direction is:

```text
cultureops-application
  owns cross-domain relationship contracts and orchestration
          ^
          | implements/uses application contracts
          |
transitional compatibility adapter in cultureops-core
          |
          +--> cultureops-mycology (biological records)
          +--> cultureops-laboratory (experiments, units, outcomes, measurements)
```

Application must continue to depend only on Kernel. Mycology and Laboratory must not depend on Application, on each other, or on Core. Green Tech remains a separate bounded context. The transitional Core bridge may temporarily depend on Application while it adapts the existing registries; it must not become the permanent owner of cross-domain policy.

The adapter is an anti-corruption/compatibility layer: it translates opaque Application references into owner-context lookups, returns normalized facts, and maps failures to the established public Core error surface. It must not duplicate domain records or move biological or laboratory invariants into the wrong domain.

## Legacy behavior to preserve

| Legacy Core registry | Application relation | Source → target | Context | Required invariant |
|---|---|---|---|---|
| `ObservationEventLinkRegister` | `ObservationOfBiologicalEvent` | Mycology observation → Mycology biological event | None | Observation and event belong to the same owning culture |
| `MeasurementEventLinkRegister` | `MeasurementOfBiologicalEvent` | Laboratory measurement → Mycology biological event | None | Measurement subject and event belong to the same owning culture |
| `ExperimentEvidenceLinkRegister` | `ExperimentUnitEvidence` | Laboratory experimental unit → Mycology observation or Laboratory measurement | Owning experiment | Exact biological target equality; culture and sample targets are distinct |
| `ExecutionEvidenceLinkRegister` | `ProtocolOutcomeEvidence` | Laboratory protocol-step outcome → Mycology observation or Laboratory measurement | Encoded by the outcome | Outcome's experimental unit and evidence must refer to the exact same biological target |
| `ExperimentOriginLinkRegister` | `ExperimentUnitOrigin` | Laboratory experimental unit → Mycology biological event | Owning experiment | Unit target's owning culture must equal the event's culture |

### Important distinction: exact target versus owning culture

The legacy implementation deliberately uses two different comparison rules:

1. Observation/event, measurement/event and experiment-origin links compare the owning culture. A sample can therefore be associated with an event on its parent culture.
2. Experiment-unit/evidence and protocol-outcome/evidence links compare the exact target. A sample is not interchangeable with its parent culture, even when both resolve to the same owning culture.

The Application resolver result must preserve both values where relevant:

- `target`: exact subject, represented as `Culture(reference)` or `Sample(reference)`;
- `culture`: owning culture reference.

Never replace exact-target comparison with culture-only comparison for experimental evidence. The existing regression test `experiment_unit_evidence_rejects_same_culture_but_different_biological_target` protects this distinction.

## Resolution contract

The concrete adapter must resolve each `ApplicationReferenceKind` through its owner:

| Application reference kind | Owner | Required resolved information |
|---|---|---|
| `MycologyCulture` | Mycology | Exact culture reference and owning culture |
| `MycologySample` | Mycology | Exact sample reference and owning culture |
| `MycologyBiologicalEvent` | Mycology | Event identity and owning culture |
| `MycologyObservation` | Mycology | Observation identity, exact target and owning culture |
| `LaboratoryExperiment` | Laboratory | Experiment existence and identity |
| `LaboratoryExperimentalUnit` | Laboratory | Owning experiment, exact biological target and owning culture |
| `LaboratoryProtocolStepOutcome` | Laboratory | Owning experiment, unit target and owning culture |
| `LaboratoryMeasurement` | Laboratory | Exact biological target and owning culture |

Reference values remain opaque. The adapter must not parse identifiers by convention, infer identity from labels, or silently normalize values. Until the legacy records expose a separate entity revision, the version in `VersionedReference` identifies the reference contract version, not an invented record revision.

Authorization remains separate from resolution. A resolvable reference does not grant permission to read or link the referenced record. Unavailable owner contexts must not be reported as a successful lookup.

## Compatibility and error behavior

Migration must preserve, and explicitly test:

- duplicate-link rejection, including the current definition of an exact duplicate;
- not-found behavior for each source and target record;
- mismatch errors for each relationship family;
- experiment and unit ownership checks;
- stable query methods (`for_event`, `for_unit`, `for_experiment`, `for_outcome`, `for_evidence`);
- validation order where it affects which legacy error is returned;
- existing public Core constructors and error variants until downstream callers have migrated.

Do not collapse all resolution failures into a generic relationship mismatch. The adapter should distinguish not-found, unavailable, unauthorized and contract-version mismatch internally, then map to the legacy error variants at the compatibility boundary.

## Migration sequence

1. **Contract audit (recorded here):** map every legacy registry, reference owner, relationship rule, context requirement and public query.
2. **Resolver fixture tests:** build deterministic resolver fixtures for all eight reference kinds, including missing and unavailable records.
3. **Compatibility adapter:** implement the resolver over the existing Core/domain registers without changing the legacy public constructors.
4. **Parity tests:** run the same valid, duplicate, not-found and mismatch scenarios against the legacy registry and Application validation path. Include sample-versus-parent-culture regressions for both exact-target relations.
5. **Call-site migration:** route new application use cases through Application contracts; keep Core façade behavior stable.
6. **Retirement:** remove legacy registries only after all consumers use the Application path and the full test suite proves parity.

No step in this migration authorizes a Supabase schema, data, RLS, or production deployment change. Storage adapters must remain outside the domain crates.

## Completion criteria

This migration is complete only when:

- every legacy relationship family has a concrete owner-backed resolver;
- all eight reference kinds are resolved without importing domain models into Application;
- legacy parity tests pass, including error semantics and exact-target regressions;
- domain-boundary CI passes;
- the Core compatibility façade contains no duplicate cross-domain relationship policy, or is retired after consumers migrate.

Until then, the Application contracts are foundations, not a completed migration.

## Verified legacy API surface (2026-12-05)

A source-level inspection of the current branch confirmed the following lookup surfaces. This is an API inventory, not yet an executable resolver:

| Reference kind | Confirmed compatibility access |
|---|---|
| Mycology culture | `CultureRegister::culture(&CultureId)`; `CultureRecord::id` |
| Mycology sample | `SampleRegister::sample(&SampleId)`; `SampleRecord::id()` and `culture_id()` |
| Mycology biological event | `EventLog::event(&EventId)`; `CultureEvent::id()` and `culture_id()` |
| Mycology observation | `ObservationRegister::observation(&ObservationId)`; `ObservationRecord::id()` and `target()` |
| Laboratory measurement | `MeasurementRegister::measurements()`; `MeasurementRecord::id()` and `target()` |
| Laboratory experiment | `ExperimentRegister::experiment(&ExperimentId)`; `ExperimentRecord::id()` and `units()` |
| Laboratory experimental unit | `ExperimentRecord::units()`; `ExperimentalUnit::id()` and `target()` |
| Laboratory protocol-step outcome | `ProtocolExecutionRegister::outcomes()`; `ProtocolStepOutcome::id()`, `experiment_id()` and `unit_id()` |

The biological target type is re-exported by Core as `ObservationTarget`, with explicit `Culture` and `Sample` variants. Sample ownership is available from `SampleRecord::culture_id()`; no identifier-string parsing is needed to infer parentage.

The current public reference contract carries a `VersionedReference` contract version. Legacy Core records do not expose a separate entity revision. The compatibility adapter must therefore validate the supported reference-contract version and must not claim that it is checking a database-record revision.

### Remaining implementation checks

Before the resolver can be considered complete, implementation and tests must still establish:

- exact not-found mapping for all eight kinds, including source versus target error semantics at the calling boundary;
- consistent conversion of each owner ID into the normalized opaque reference without changing its value;
- experiment ownership for units and outcomes;
- exact target preservation for sample versus parent-culture cases;
- behavior for unsupported reference-contract versions;
- parity with each of the five legacy link registers.

No adapter implementation or migration completion is implied by this API inventory.
