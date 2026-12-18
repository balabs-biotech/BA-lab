# CultureOps synchronization payload evolution contract

Status: normative design contract; implementation is not yet complete.

This contract separates local database migrations from synchronization payload evolution. It applies to the Android SQLite store, the Web IndexedDB store, the Rust core and the server's payload validators.

## 1. Three different version domains

These version domains must never be conflated:

1. **Local storage schema version** — version of SQLite/IndexedDB tables and indexes. It may change during an application upgrade through a transactional storage migration.
2. **Synchronization payload schema version** — version of the immutable logical payload attached to one outbox operation. It is pinned when that operation is created and remains unchanged for its entire lifecycle.
3. **Synchronization protocol version** — version of the transport envelope and request/response semantics. It is negotiated independently for each online run.

Changing one version does not automatically change either of the others. A local database migration must not silently upgrade queued payload schemas or recompute their digests.

## 2. Immutable outbox identity

Each queued operation must durably retain, at minimum:

- authenticated user and organization scope;
- operation ID;
- stable payload kind;
- payload schema version;
- exact canonical payload representation (or an equivalently lossless representation from which the same canonical bytes are guaranteed);
- digest algorithm and canonicalization identifier;
- payload digest;
- enqueue order and existing retry/lifecycle metadata.

The operation ID, scope, payload kind, payload schema version, canonical payload and digest form one immutable identity tuple. Normal application upgrades, storage migrations, capability negotiation and retries must not rewrite any member of this tuple.

A server retry must submit the same operation ID, schema version, canonical payload and digest. The server's idempotency key remains scoped to the authenticated user, organization and operation ID; a different digest for that key is a payload mismatch, not an update.

## 3. Current implementation status

The Rust core now supports an explicitly versioned operation constructor. A versioned operation carries payload kind, schema version, digest algorithm, canonicalization identifier and digest. The transport-envelope constructor rejects a schema version or digest that differs from the operation's pinned metadata.

SQLite schema version 6 introduced nullable columns for payload kind, schema version, digest algorithm, canonicalization identifier and digest. Schema version 7 added the nullable `canonical_payload BLOB`. New versioned operations persist and reload metadata and canonical bytes through both pending-operation read paths. Enqueue idempotency compares the complete metadata tuple, canonical bytes and original payload; reusing an operation ID with changed content is rejected. Conflict replacements also persist the replacement's metadata and canonical bytes.

Rows created before schema version 6 are migrated with the metadata columns NULL. Rows migrated from v6 to v7 receive a NULL canonical-byte BLOB. The migration updates both SQLite's `user_version` and the `local_storage_metadata.schema_version` marker to `7` in the same transaction. Existing v6 payload metadata and digest are preserved, but the reloaded operation remains explicitly unverified because the canonical bytes are absent; no historical canonical representation is invented. A row with metadata but no canonical-byte BLOB is not transport-eligible.

This is a partial implementation, not permission to enable multi-version delivery globally. Existing callers using the legacy constructor still create unversioned operations. The Rust core now exposes SHA-256 calculation over caller-produced canonical bytes and a versioned-operation constructor that calculates and pins that digest in the same call. The core intentionally does not serialize arbitrary payload types: the caller must produce the canonical bytes from the exact payload and schema version named by the metadata. The lower-level metadata constructor that accepts a precomputed digest remains available for persistence rehydration and compatibility paths, but metadata created through it is explicitly marked unverified. The transport-envelope constructor now fails closed for such metadata. Only metadata built by hashing caller-produced canonical bytes in the current process is transport-eligible. SQLite schema v7 persists the exact canonical byte sequence in a BLOB alongside the digest. On reload, the adapter recomputes SHA-256 and rejects rows whose bytes do not match the pinned digest. Rows migrated from v5/v6 have no canonical-byte BLOB and remain explicitly unverified; they cannot be delivered without a separately approved, schema-specific re-canonicalization. The original payload text remains unchanged and is stored separately from the canonical bytes. IndexedDB has not yet implemented the equivalent persistence contract. Capability negotiation and delivery must remain blocked for operations that have not passed through a verified canonicalization path.



### Canonical digest construction

New versioned-operation callers should use the Rust core constructor that accepts canonical payload bytes. It currently supports SHA-256 only and rejects other algorithm identifiers rather than silently substituting an algorithm. The transport boundary rejects metadata reconstructed from a stored digest unless its canonical bytes have been re-hashed. Canonicalization remains payload-schema-specific and is performed by the caller; the canonicalization identifier records which deterministic procedure produced the bytes. A caller must not pass bytes from a different payload, schema version or canonicalization procedure. The constructor proves the digest matches the bytes it receives, not that an arbitrary caller serialized the logical payload correctly. Existing constructors accepting a precomputed digest remain a compatibility surface and must not be treated as proof of canonicalization.

### Canonicalization identifier registry and release gate

A canonicalization identifier is a protocol-level promise, not a descriptive label. Before a payload schema can use an identifier for production delivery, its specification must define all of the following:

- the exact input domain and schema version to which it applies;
- the byte encoding, including UTF-8 and any byte-order or framing rules;
- field ordering and treatment of omitted, null and default-valued fields;
- string escaping and Unicode normalization policy (including an explicit statement when no normalization is performed);
- numeric representation, precision, negative zero, exponent notation and rejection rules for non-finite values;
- array ordering and duplicate-field handling;
- deterministic test vectors, including expected canonical bytes and SHA-256 digests;
- compatibility rules for future changes. A behavior change requires a new identifier, not an in-place reinterpretation.

The current Rust constructor only proves that SHA-256 matches the caller-supplied bytes. It does not implement or validate any canonicalization algorithm. In particular, the identifier string `json-c14n-v1` must not be assumed to mean RFC 8785/JCS or any other published standard unless the implementation and test vectors explicitly establish that equivalence.

**Release gate:** no measurement payload schema may be marked transport-ready merely because it has a non-empty canonicalization identifier or verified digest. It must have a schema-specific canonicalizer, deterministic vectors, and tests proving that logically equivalent supported inputs produce identical bytes and that invalid inputs are rejected. Until then, keep measurement payload delivery disabled; retain queued operations unchanged.

## 4. Read compatibility versus rewrite

A version-specific decoder may read an old payload into a current in-memory domain representation for display, validation or business logic. That read projection is not the queued operation and must not replace its stored canonical payload.

For delivery:
- if the server advertises support for the operation's original payload schema and digest/canonicalization pair, send the original operation unchanged;
- if it does not, retain and block the operation with a typed compatibility diagnostic;
- never decode an old payload, serialize the current in-memory model and send those new bytes under the old operation ID or digest;
- never change the schema version merely because the current application understands a newer model.

This allows old data to remain readable without corrupting the historical command that produced it.

## 5. Explicit replacement when translation is unavoidable

If the product decides that an old queued operation must be translated because the server no longer accepts its schema, translation is a new logical operation, not an in-place migration.

The replacement must:
- receive a new operation ID;
- use the target payload schema and its own canonical bytes and digest;
- remain in the original user/organization scope;
- record a durable relation to the original operation and the migration policy/version used;
- preserve the original operation and payload as immutable evidence until an explicit retention policy permits deletion;
- be created atomically with the resolution record, so a crash cannot lose both the old operation and its replacement or create an untraceable replacement;
- be delivered only after the original has been explicitly marked as superseded/resolved under a defined lifecycle transition.

This is distinct from conflict replacement. Reuse the existing conflict-resolution relationship only if the original operation is actually in the conflict lifecycle; do not disguise schema incompatibility as a data conflict.

No automatic replacement policy is authorized by this contract. User-visible review, automatic deterministic migration, or administrative remediation requires a separate product decision and acceptance tests.

## 6. Local storage schema migrations

SQLite and IndexedDB schema migrations must be transactional and preserve every pending operation's immutable identity tuple.

A migration that adds payload metadata to an existing outbox must not invent historical facts. Existing rows that lack a known schema version, payload kind, canonicalization identifier or digest must be marked as legacy/unknown and blocked from delivery until one of these safe paths is selected:

- a verified, version-specific legacy decoder and canonicalizer can prove the exact original schema and digest from the stored representation; or
- an explicit migration/replacement operation is created under section 5.

Do not assign the current schema version to old rows by default. Do not compute a new digest from a reserialized in-memory object and treat it as the original digest. Do not delete or rewrite legacy rows to make a migration appear complete.

Storage migration acceptance requires:
- migration from every supported prior SQLite schema version;
- preservation of row count, scope, operation IDs, original payload text/bytes, queue sequence, retry state, conflict state and conflict-resolution links;
- deterministic handling of rows whose historical payload schema cannot be proven;
- rollback on any failed migration step;
- idempotent reopen after successful migration;
- equivalent IndexedDB upgrade/abort tests before Web delivery is enabled.

## 7. Capability negotiation interaction

The client checks the payload kind, pinned schema version and digest/canonicalization pair stored on each operation against the server capability document.

A capability document cannot upgrade an operation. If the metadata is missing or unknown, negotiation cannot infer it from the current application version. Such an operation remains blocked until a verified legacy interpretation or explicit replacement is available.

The server validates the exact schema and digest on every request. Capability discovery is advisory compatibility metadata, never authorization.

## 8. Acceptance tests

Before enabling payload evolution in production, tests must prove:

1. A queued operation retains the same schema version, canonical bytes and digest after application upgrade.
2. A read projection of an old payload does not rewrite the stored payload.
3. Delivery uses the operation's pinned schema, never a schema selected from the current app version.
4. Unsupported or unknown legacy metadata blocks delivery without deleting or mutating the operation.
5. A local storage migration preserves all immutable identity fields and queue ordering.
6. A migration failure rolls back completely and a subsequent open sees the original schema and rows.
7. Reopening an already migrated store does not re-run destructive work.
8. An explicit replacement has a new operation ID and a durable relation to the original.
9. Replacement creation and superseding the original are atomic.
10. A crash at every replacement boundary leaves either the original intact or a traceable replacement, never neither.
11. A replacement remains in the original user/organization scope.
12. SQLite and IndexedDB implementations satisfy the same behavioral contract.

The Rust core, SQLite adapter and IndexedDB adapter need separate tests. Passing pure Rust tests does not prove transactional correctness of either storage engine.


## 6. First implemented measurement canonicalization

The Rust core now defines the first schema-specific encoder for measurement records:

- payload kind: `measurement`;
- payload schema version: `1`;
- canonicalization identifier: `bal-measurement-bin-v1`;
- encoding: deterministic binary, independent of JSON and serde.

The byte layout is normative and is implemented by `canonical_measurement_v1`:

1. six-byte magic/version prefix: ASCII `BALM`, then bytes `00 01`;
2. measurement identifier as a four-byte unsigned big-endian UTF-8 byte length followed by the exact UTF-8 bytes;
3. target tag (`00` for culture, `01` for sample), then the target identifier in the same length-prefixed format;
4. variable code in the same length-prefixed format;
5. the exact IEEE-754 binary64 bit pattern of the value, big-endian;
6. unit code in the same length-prefixed format;
7. signed 64-bit measurement timestamp, big-endian two's-complement;
8. method code and instrument identifier, each represented by a one-byte presence tag (`00` absent, `01` present) and, when present, a length-prefixed UTF-8 value.

No Unicode normalization, trimming, case folding, locale conversion or line-ending rewriting occurs during encoding. Optional absence differs from a present value. Negative zero retains its IEEE-754 sign bit. Non-finite values are already rejected by the domain constructor. A field that cannot be represented by the u32 length prefix is rejected rather than truncated.

The payload does not embed authenticated user or organization identifiers. Those remain outside the domain payload and are bound by the synchronization scope and server-side authenticated identity.

The Rust tests pin a byte-for-byte test vector and cover culture/sample target tags, optional-field presence, negative zero and Unicode determinism. These tests prove the Rust encoder's output; they do not yet prove a server decoder or cross-language implementation. Before enabling production delivery, the PostgreSQL adapter must implement the exact same decoder and verify the same published byte vector and digest. Any change to field order, representation, or normalization requires a new schema or canonicalization identifier; this v1 identifier must never be reinterpreted.

### 6.1 Version-preserving measurement schema v2

The core also now defines an additive measurement schema v2:

- payload kind: `measurement`;
- payload schema version: `2`;
- canonicalization identifier: `bal-measurement-bin-v2`;
- six-byte magic/version prefix: ASCII `BALM`, then bytes `00 02`;
- measurement identifier: u32 big-endian UTF-8 byte length, then exact UTF-8 bytes;
- subject kind: `00` culture or `01` sample;
- subject reference: u32 big-endian UTF-8 byte length, then exact UTF-8 bytes;
- subject contract version: u16 unsigned big-endian, nonzero;
- variable code: length-prefixed UTF-8;
- value: exact IEEE-754 binary64 bit pattern, big-endian;
- unit code: length-prefixed UTF-8;
- timestamp: signed i64 two's-complement, big-endian;
- method code and instrument identifier: each uses a one-byte presence tag (`00` absent, `01` present) and, when present, a length-prefixed UTF-8 value.

The v2 subject contract version is part of the canonical bytes. It must be preserved by the server decoder and domain write; silently dropping it would make the server's stored meaning differ from the submitted operation. V1 and v2 are separate immutable contracts. The v1 encoder/decoder remains unchanged for historical queued operations.

A pinned v2 test vector is:

- logical record: ID `measure-1`, culture subject `culture-α` at contract version `2`, variable `temperature`, value `24.5`, unit `Cel`, timestamp `42`, method `probe`, no instrument;
- canonical byte length: `85`;
- canonical bytes (hex):

```text
42414c4d0002000000096d6561737572652d31000000000a63756c747572652dceb100020000000b74656d706572617475726540388000000000000000000343656c000000000000002a010000000570726f626500
```

- SHA-256: `0b03c8be04332b37aa6f59421bbcfc71c58cbca1ac40426b4add2ea34286c261`.

The Rust suite pins the v2 bytes, round-trips culture and sample subjects, verifies subject-version preservation, and rejects truncated payloads, trailing bytes, unknown subject tags and zero contract versions. These are client-core tests only. The server adapter must independently reproduce the same bytes/digest and prove both v1 and v2 decoders against shared fixtures before advertising support for either schema.

**Capability rule:** the server must advertise each supported pair explicitly: (`measurement`, 1, `bal-measurement-bin-v1`) and/or (`measurement`, 2, `bal-measurement-bin-v2`). A client may send only a pair explicitly advertised by the server. Support for v2 does not imply support for v1, or vice versa. Until the server decoder and PostgreSQL conformance suite pass for a pair, that pair must remain absent from production capabilities.

