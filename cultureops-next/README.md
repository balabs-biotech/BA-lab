# CultureOps Next

CultureOps Next is being rebuilt around a Rust domain core. This workspace is
intentionally separate from the legacy `batch-tracker/` application.

## Non-negotiable boundaries

- `crates/cultureops-core` owns deterministic business rules and domain invariants.
- The core has no UI, HTTP, database, Supabase or platform dependency.
- Persistence and identity remain external adapters; the existing Supabase
  project remains the shared backend unless an explicit architecture decision
  changes that.
- No production schema or data is changed by this workspace.
- UI work starts only after stable domain contracts exist.

## Build and test

From this directory:

```sh
cargo test --workspace
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
```

## Architecture decisions

See [architecture decisions](docs/architecture-decisions.md) for the Rust-first boundary, execution-runtime decision, Supabase/local storage responsibilities, and planned domain modules.

## Current domain slice

The Rust domain now includes three connected layers:

- Taxonomy: species and strains with typed identifiers and validated references.
- Materials: named culture media, substrates, spawn, tissue, reagents and other material classes.
- Culture register: each culture references a known strain and material; parent links must remain within the same strain, roots start at generation 0, and each child increments its parent's generation by exactly one. Cycles and missing parents are rejected.

The event-history slice adds typed culture event kinds (creation, transfer, storage, status change, sample collection and note), unique event identifiers, validated culture references, optional actor identifiers, and stable chronological timelines. Event fields are private after construction: a correction is represented by a subsequent event rather than rewriting a recorded fact.

The sample-provenance slice adds typed sample identifiers, culture-linked samples, parent/child subsample lineage, same-culture parent constraints, cycle detection, and stable chronological queries. Samples retain their collection timestamp and parent reference; the register validates the entire graph before exposing it.

The observation slice separates qualitative field notes from numeric measurements. Observations can target either a culture or a sample, use controlled categories (morphology, color, odor, suspected contamination, note, other), reject blank values and invalid references, and expose stable chronological timelines.

The measurement slice stores finite numeric readings with explicit variable and unit codes, timestamp, and optional method/instrument provenance. It validates culture/sample targets and duplicate identifiers. Values are retained as recorded; no silent unit conversion or normalization is performed.

The event-to-sample provenance slice adds explicit links between a culture event and the sample it created or affected. Link validation rejects unknown events/samples, duplicate pairs, and cross-culture associations; reverse lookups are available from either event or sample. A further evidence-provenance slice links qualitative observations and numeric measurements to their originating events. Both direct culture targets and sample targets are checked against the event's culture, and duplicate or cross-culture links are rejected.

The protocol slice introduces immutable, explicitly versioned protocol definitions, ordered steps with nonblank instructions, unique (protocol, version) keys, and exact-version lookup. A revision is represented by a new version rather than editing an existing procedure.

Material inventory now has a separate lot layer: each lot references a catalogue material and records its supplier lot code, receipt time, optional expiry, positive finite quantity and explicit unit code. The register rejects unknown materials, duplicate lot identifiers, blank codes/units, invalid quantities and expiry dates preceding receipt. Culture-to-lot links validate that the culture and lot refer to the same material definition, allow multiple lot references where needed, and provide lookups from either culture or lot. Inventory quantities are recorded as received metadata; consumption/depletion is deliberately not inferred or mutated by this layer.

Stock movements are recorded as immutable quantity deltas against a received material lot. Consumption and loss are negative movements; adjustments may increase or decrease stock but require a nonblank reason. The ledger validates unique movement IDs, known lots, timestamps not preceding receipt, finite nonzero deltas and nonnegative balance at every point in chronological order. Balances are derived from the lot's received quantity plus its movements; no mutable stock counter is stored. Reservation and allocation streams remain distinct from physical stock movements. A reservation reduces available quantity without changing on-hand stock; an allocation assigns part of a reservation to a production operation. The new fulfillment register links each production allocation to one unique physical consumption movement, verifies the allocation and parent reservation were active at the movement timestamp and refer to the same lot, and rejects losses or duplicate movement links. Fulfilled quantities are derived from movement deltas, so partial consumption reduces the derived outstanding allocation and reservation commitments without mutating their source events. The raw allocation and reservation ledgers remain unchanged for auditability.

The experiment slice adds experiment records pinned to an exact protocol revision, biological experimental units targeting cultures or samples, positive replicate indexes, unique replicate-per-target combinations, unique experiment/unit identifiers, and start/end date validation. The registry rejects missing protocol revisions and unknown biological targets.

Protocol execution is recorded per experimental unit and protocol step with a final status (completed, skipped or blocked), timestamp, optional actor and note. The execution register validates that the experiment exists, the unit belongs to it, and the step exists in the exact protocol revision pinned by that experiment. Outcomes are immutable domain records; later corrections should be represented by explicit audit records rather than silently overwriting history. Experiment lifecycle is an append-only transition log: planned is implicit, and running, suspended, completed or cancelled transitions are validated against an explicit state machine. Terminal states cannot be reopened, event identifiers must be unique, and timestamps cannot move backwards. Execution progress is derived from the pinned protocol's step count and effective unit outcomes, separating completed, skipped, blocked and pending steps; no manually maintained progress percentage is stored. Corrections to execution outcomes are append-only amendments with their own identifiers, timestamps, optional actor and mandatory reason. Amendment chains are linear, reference the original outcome, reject forks and timestamp regressions, and never mutate the original record. Progress uses the latest valid amendment while the original and every correction remain available for audit.

The experiment-evidence provenance slice links qualitative observations and numeric measurements to a specific experimental unit. Link validation requires the referenced experiment and unit to exist, checks that the evidence record targets the exact same culture or sample as the unit, rejects duplicate links, and provides reverse lookups by unit and experiment. This lets a result be traced from its experimental unit to the underlying evidence without copying or rewriting scientific records. A further execution-evidence layer attaches each observation or measurement to the exact protocol-step outcome that produced it. It resolves the outcome back to its experiment and unit, verifies the same biological target, rejects missing outcomes and duplicate links, and exposes evidence links by outcome and reverse lookup by evidence record. This completes the provenance path from protocol revision and step execution to the scientific record. An experiment-origin register also links each experimental unit to the culture event that establishes its biological origin. Culture-targeted units match the event culture directly; sample-targeted units resolve through the sample register to their source culture. Missing references, mismatched cultures and duplicate links are rejected, with reverse lookups by unit and event.

Reservations are tracked separately from physical stock movements. An immutable reserve/release event stream derives active holds and available quantity without decrementing on-hand stock. Reservations cannot exceed the lot's on-hand quantity at reservation time, cannot be released before activation or against another lot, and remain protected against later stock depletion. Fractional quantities are supported; reservation events do not themselves represent physical consumption. Releases currently close a reservation in full. The fulfillment register derives the unconsumed portion of active reservations from linked allocation consumption. The integrated `StockFulfillmentLedger` builds the stock, reservation and allocation streams together with their fulfillment links, then checks reservation coverage at every stock/reservation/allocation checkpoint using the unconsumed hold. This allows a linked consumption movement to reduce the reserved commitment at the same time it reduces physical on-hand stock, while unlinked losses or consumption cannot encroach on outstanding holds.

Production allocations are a further immutable event stream layered on active reservations. A reservation can be split across production operations; the sum of active allocations cannot exceed the reserved quantity. Allocations can be released without consuming physical stock or releasing the underlying reservation. An allocation must reference an active reservation, releases must identify the original reservation and operation, and an allocation cannot outlive its reservation. The register exposes active allocated quantities by operation and by reservation. The fulfillment register now reconciles actual consumption movements against allocations and derives remaining allocated/reserved quantities and lot availability. The integrated ledger is the preferred construction path when the same transaction consumes stock that was previously reserved; it validates the complete set of ledgers together rather than relying on gross reservation quantities in isolation.

Production operations now have their own typed records and append-only lifecycle history. The lifecycle starts implicitly as planned and allows only planned-to-running/cancelled, running-to-suspended/completed/cancelled, and suspended-to-running/cancelled transitions. The register validates unique operation/event identifiers, known operation references, event timestamps after creation, and non-regressing chronology per operation. Current state is derived from the event stream rather than stored separately. Stock allocation events can be checked against the production operation register so an allocation cannot point to an unknown operation. Production outputs are now recorded as separate batch records linked to their production operation and to material lots already in inventory. A single operation can create multiple partial output batches. Input genealogy links each output to the stock allocations consumed by the operation, with an explicit attributed quantity per output. The sum attributed to all output batches cannot exceed the allocation's actual fulfilled consumption. Physical source lots are resolved through the existing allocation-to-consumption ledger, without duplicating quantities or mutating stock history. Output timestamps must match the produced lot's inventory receipt timestamp, and input consumption must precede output creation. Production losses are recorded against the exact source consumption movement with a mandatory reason; output attribution plus recorded losses cannot exceed the movement's actual consumed quantity. A unit-safe production-yield summary derives actual input consumption from fulfilled allocations, aggregates output lots for the operation, and reports recorded losses separately. It only calculates a ratio when every participating source, output and loss uses the same exact unit code; it never converts or combines incompatible units.

The application boundary now includes an immutable execution context with validated opaque user, organization and request identifiers, plus a generic request envelope that keeps a command or query attached to that context. It carries identity and request correlation without granting authorization; trusted adapters and Supabase RLS remain responsible for membership, permissions and organization isolation. Transaction ports define explicit commit/rollback boundaries, while local storage scopes partition device data by user and active organization. The offline outbox contract defines stable idempotency keys, durable pending operations, acknowledgements and explicit conflict retention; adapters must reject scope mismatches and must not silently overwrite a queued operation when an ID is reused with a different payload.

The unit suite covers taxonomy, materials, culture lineage, event history, sample provenance, qualitative observations, numeric measurements, provenance links, protocol validation, experiment invariants, stock fulfillment, production operations, output genealogy, production losses, unit-safe yield calculation, application execution context, transaction boundaries, local storage scoping, offline synchronization and authorization contracts. Test counts and pass/fail status are taken from the latest workflow run rather than duplicated here; the broader repository CI is tracked separately.

## Sécurité et publication

Les exigences de sécurité, d'autorisation, de protection des sessions et de préparation Android Google Play / Web sont décrites dans [sécurité et préparation des plateformes](docs/security-and-platform-release.md). Ce document définit des portes de validation ; il ne signifie pas que les adaptateurs ou la publication sont déjà réalisés.

## Initial domain slice

The first slice formalizes biological culture lineage: stable identifiers,
unique nodes, existing parents, no self-parenting, no cycles, and deterministic
ancestor/descendant traversal.

## Progress tracking

The weighted, evidence-based progress baseline is maintained in [progress-baseline.md](docs/progress-baseline.md). It defines fixed architecture weights, measurable milestones and the global calculation; do not replace it with informal averages.
