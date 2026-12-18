# Sync worker implementation plan

Status: implementation plan for the first platform-independent worker.
Target branch: `cultureops-next/rust-first`.
This document does not claim that a production worker or concrete network transport exists.

## Goal

Implement one deterministic, single-operation delivery loop per authenticated
user/organization scope. The worker must reuse the existing core scheduler,
SQLite lease contract, capability validation and receipt validation. It must
not duplicate business rules or put network dependencies in the core crate.

## Architecture boundary

Create a new workspace crate, `cultureops-sync-runtime`, only after the
contract tests below are agreed and the public APIs are sufficient.

The crate is the orchestration boundary. It may depend on
`cultureops-core`; it must not depend on Android SDKs, browser APIs, Supabase
SDKs, or UI crates. Platform adapters provide:

- a verified immutable `ApplicationContext`;
- a clock returning a non-negative Unix timestamp;
- a cryptographically secure owner-token provider;
- a bounded lease policy and a request deadline strictly shorter than it;
- a local unit-of-work and `OfflineSyncQueuePort` adapter;
- a transport implementation;
- a capability document captured once for the run.

The core remains free of clocks, randomness, network I/O and platform
schedulers.

## First implementation slice

### 1. Read and schedule

- Derive `LocalStorageScope` from the captured context.
- Read `pending_entries` in stable FIFO order in a local transaction.
- Commit/close the read transaction before attempting a claim.
- Call `decide_next_sync_delivery` with the same scope, timestamp, retry policy
  and server minimum delay.
- Return `Idle` or `WaitUntil` without generating a token or opening transport.
- For `Dispatch(id)`, select only that exact FIFO head from the snapshot.

### 2. Claim before network

- Ask the runtime token provider for a fresh unpredictable token.
- Construct `SyncDeliveryLease::from_duration`; reject invalid timestamps,
  non-positive duration, overflow and durations above the runtime maximum.
- Open a new local transaction and call `claim_delivery` with the exact scope,
  lease and captured timestamp.
- Commit the claim transaction before any transport method can be invoked.
- If claim returns false, send nothing and reload/reschedule; do not spin.
- If claim commit is ambiguous, send nothing. Re-read durable state and use
  `decide_ambiguous_sync_claim_recovery`; never infer rollback from a generic
  commit error.

### 3. Prepare and dispatch

- Construct the envelope only from the claimed operation's pinned canonical
  bytes, schema identity and digest. Never reserialize the logical payload.
- Validate the envelope against the capability snapshot and recompute its
  digest immediately before dispatch.
- The request deadline must be shorter than the lease duration with a safety
  margin for response validation and the local outcome commit.
- Dispatch only the claimed operation ID and the exact user/organization scope.
- The server must independently authenticate, authorize, validate capability
  and digest, enforce idempotency and commit domain writes plus immutable
  receipt in one real database transaction.

### 4. Validate and persist outcome

- Correlate every response to the exact operation ID and captured scope.
- Accept success only after the core receipt validator confirms scope, ID,
  digest, positive server revision and non-negative acknowledgement timestamp.
- Persist success with `acknowledge_claimed` in a new transaction and commit
  before reporting completion.
- Persist a typed conflict with `mark_conflict_claimed`; stop this scope for
  explicit resolution.
- Persist permanent rejection with `mark_rejected_claimed`; the code and
  timestamp are stored separately from conflict/acknowledgement state, and the
  rejected operation leaves automatic retry.
- Unauthorized, retryable, timeout, disconnect, malformed, truncated and
  unknown outcomes must not be acknowledged. Preserve the operation identity
  and let the lease expire under the current contract.
- If the outcome commit is ambiguous, inspect the durable phase using a fresh
  transaction and `decide_ambiguous_sync_acknowledgement_recovery`. Reload the
  complete FIFO before any retry.

## Required test-first sequence

1. **Runtime policy unit tests:** invalid clock, token-provider failure,
   maximum lease bound, request-deadline/lease relation and overflow.
2. **Worker ordering tests:** no transport call before a confirmed claim commit;
   no call after declined claim; only one FIFO head per run.
3. **Scope tests:** context/account/organization changes stop the run; no
   pending operation can be retargeted to a new identity.
4. **Response tests:** wrong ID, scope, digest, revision, timestamp, unknown
   status and malformed envelope never acknowledge.
5. **Crash tests:** claim commit ambiguous, crash after claim/before send,
   timeout after server commit, late response after lease expiry, ambiguous
   local acknowledgement commit.
6. **SQLite integration tests:** use the real adapter and independent
   connections for claims, ownership and durable phase recovery.
7. **Server adapter conformance tests:** use the actual transactional database
   and driver for concurrent duplicate keys, payload mismatch, rollback,
   lost commit confirmation and tenant isolation.

## Deliberately deferred

- Android background scheduling and lifecycle integration.
- Browser/IndexedDB worker integration.
- Batch transport.
- Lease renewal or early release.
- Android background scheduling and browser/IndexedDB worker integration.
- Supabase schema, policies or data changes.
- Automatic conflict resolution.

These are separate decisions and must not be simulated inside the first worker.

## Completion gate

The first runtime slice is complete only when its focused tests and the full
workspace checks pass in CI, and when the test suite proves that no network
request occurs before the durable lease claim. A green core-only build is not
evidence of a production worker.

## Current implementation status — 9 December 2026

| Slice | State | Evidence |
|---|---|---|
| FIFO inspection and scheduling | Implemented | `inspect_next_delivery`, `claim_next_delivery` |
| Lazy secure owner-token acquisition | Implemented and CI-tested | `claim_next_delivery_with_provider` does not call the provider for idle/deferred queues; provider failure leaves the selected operation unclaimed |
| Exclusive durable claim before network | Implemented | SQLite owner token, expiry and transaction commit |
| Envelope capability/digest validation | Implemented | `send_validated_envelope` |
| Typed dispatch outcomes | Implemented | Applied, AlreadyApplied, Conflict, Unauthorized, RetryableFailure, Rejected |
| Durable success/conflict/permanent rejection | Implemented | owner-checked SQLite transitions; schema v9 rejection table |
| Permanent rejection after restart | Implemented and CI-tested | `dispatch_sqlite.rs` closes/reopens SQLite and verifies terminal phase plus exclusion from pending views |
| Full one-shot worker orchestration | Partial implementation present; Rust CI passed on `14a2b8fa6ac9242405e988382aaa9f71c8983ef1` | `run_one_sync_worker_invocation` composes lazy FIFO claim, claimed-operation envelope preparation, clocked dispatch and outcome persistence; platform transport/scheduler integration and remaining acceptance coverage are open |
| Concrete HTTP/Supabase transport | Not yet implemented | platform adapter boundary only |
| Android/Web scheduler integration | Deferred | no platform worker is activated |

The Rust Core workflow on commit `bf06eddfa69d7b77f25ce10abacf5a4251729785`
passed formatting, dependency-boundary checks, all workspace tests and Clippy.
The run includes the clock-boundary, late-response SQLite, exact-claimed-operation
factory, and terminal-outcome commit-failure regression tests.

## Next implementation slice: one-shot worker orchestration

The next code slice should compose exactly one claim and at most one dispatch
per invocation. It must not introduce a loop that drains the entire queue.
Before implementing it, add failing tests for:

1. A declined claim returns without invoking the transport.
2. A claimed operation is the only operation passed to the envelope factory.
3. The secure owner-token provider is called only after FIFO selection; provider failure leaves the operation unclaimed.
4. The transport is never called until the claim commit is confirmed.
5. The dispatch timestamp is sampled immediately before transport; the
   persistence timestamp is sampled only after transport returns.
6. A successful/rejected/conflict response is reported only after its local
   outcome transaction commits.
7. A late response after lease expiry cannot persist any terminal outcome.

The runtime should receive platform ports for clock, secure owner-token
generation and envelope construction. The core must remain unaware of these
providers. The invocation returns `Idle`, `WaitUntil`, `ClaimUnavailable`,
or one typed delivery result; a platform scheduler decides when to invoke it
again. A later FIFO operation must never be dispatched in the same invocation.

## One-shot orchestration — implementation in progress

The runtime contains `run_one_sync_worker_invocation`, composing lazy FIFO selection, a durable claim, envelope preparation from the claimed operation, validated transport dispatch and outcome persistence. Each invocation processes at most one operation. Idle, deferred and declined claims stop before envelope preparation or transport.

The worker receives a platform clock closure. The dispatch path validates the envelope first, samples the clock immediately before transport, then samples it again after the transport returns and before local outcome persistence. The compatibility dispatch API remains available for existing callers.

CI-tested evidence on commit `14a2b8fa6ac9242405e988382aaa9f71c8983ef1` includes: no clock read when claim is declined; dispatch clock sampled after validation and before transport; real SQLite late-response test where a response after lease expiry cannot persist an acknowledgement and the operation remains pending. Rust formatting, dependency boundaries, workspace tests and Clippy passed.

This is still not a production worker milestone. The exact-operation factory test is now CI-validated on commit `aeaa0b20e627223697de486170099f849cf8cb51`: with two FIFO entries present, the envelope factory receives only `fifo-head`, and preparation occurs only after the read snapshot and exclusive claim transactions commit. CI now also validates `terminal_outcome_persistence_never_reports_success_when_commit_fails` on commit `bf06eddfa69d7b77f25ce10abacf5a4251729785`: Accepted, Conflict and Rejected persistence each return a commit-stage error rather than reporting a successful terminal outcome when the local transaction commit fails. Remaining work includes an end-to-end dispatch-level ambiguous-commit recovery test, a concrete HTTP/Supabase transport, and Android/Web scheduler integration. The official synchronization and global percentages therefore remain unchanged.


## Validation générale actualisée — commit c2acc95

GitHub Actions a terminé avec succès les deux workflows associés au commit `c2acc95b270045f0ddf31555abe7b8e849c8c18d` : **CultureOps Rust Core** (run `48201740042`) et **CI** générale (run `48201740194`). La CI générale inclut notamment le job Rust workspace, les tests navigateur de l'écosystème, de l'explorateur et du storefront, les tests E2E authentifiés CultureOps, les migrations Supabase et le build firmware.

Le test SQLite de récupération après acquittement ambigu prouve la relecture d'un acquittement durable après réouverture et l'absence de redelivery. Il reste distinct d'un scénario de bout en bout traversant le worker one-shot et simulant une confirmation de commit perdue après son dispatch. Ne pas confondre ces deux niveaux de preuve.


## Validation de la récupération d'acquittement — 11 décembre 2026

Le commit `d928e0cf113c77580fa1aaf227eeac4af4d67caa` valide désormais par CI les deux niveaux de récupération après résultat de commit ambigu :

- **Runtime isolé :** `worker_recovers_only_durable_acknowledgement_after_commit_error_without_resending` couvre les phases durables `Acknowledged`, `Pending`, `Conflicted` et absente. Seul `Acknowledged` autorise le résultat `RecoveredAcknowledgement`; les autres états arrêtent l'invocation sans nouvel envoi.
- **Intégration SQLite réelle :** `one_shot_dispatch_recovers_acknowledgement_after_sqlite_commit_confirmation_is_lost` fait passer le worker one-shot par SQLite. La transaction d'acquittement est durable mais sa confirmation est perdue ; le worker relit la phase dans une nouvelle transaction, retourne `RecoveredAcknowledgement`, et le transport n'est appelé qu'une fois.
- **CI :** les workflows `CultureOps Rust Core` (run `48700901774`) et `CI` (run `48700901775`) ont terminé avec succès sur ce commit.

La récupération d'acquittement ambigu au niveau du worker one-shot est donc couverte. Cela ne valide toujours ni un transport HTTP/Supabase concret, ni son contrat serveur transactionnel, ni les ordonnanceurs Android/Web. Le worker reste une orchestration Rust à ports, pas un service de synchronisation activé en production.

## Prochaine tranche

Avant de brancher un transport distant, établir et faire approuver le contrat serveur réel : authentification/autorisation par tenant, clé d'idempotence, empreinte canonique, transaction atomique entre mutation métier et reçu, erreurs typées et comportement sur perte de confirmation. Les tests de conformité devront utiliser le vrai moteur transactionnel et des connexions indépendantes. Aucun endpoint ni schéma Supabase ne doit être inventé pour combler cette absence de contrat.


## Référence interne examinée — ingestion BAL-JSON v1

Inspection du code versionné de `supabase/functions/bal-json-ingest/index.ts`, de la migration `20261111160000_add_bal_json_atomic_ingestion.sql` et de son test de contrat `scripts/test-bal-json-import-ui.mjs`.

Cette intégration fournit un **précédent d'architecture utile**, mais pas le contrat du worker de synchronisation :

- **Authentification :** l'Edge Function exige un Bearer token, résout l'utilisateur avec `auth.getUser()` et utilise le client Supabase portant le JWT de l'appelant.
- **Périmètre tenant :** la RPC vérifie l'appartenance à l'organisation avec `private.is_org_member`; l'Edge Function vérifie également les références biologiques et environnementales dans le même `organization_id`.
- **Idempotence transactionnelle :** `private.bal_json_ingestion_receipts` possède une clé primaire `(organization_id, record_id)`. La création du reçu, l'écriture métier et le remplissage de `event_id` s'exécutent dans la même transaction PostgreSQL de la RPC.
- **Rejeu :** même identifiant, même empreinte et même type renvoient un résultat `duplicate`; une empreinte ou un type différent est rejeté.
- **Frontière de confiance :** l'Edge Function valide le schéma et les références avant la RPC ; la RPC revérifie l'appartenance tenant avant d'écrire.

### Ce qui ne peut pas être repris tel quel

1. `record_id` BAL-JSON n'est pas l'identifiant d'opération du worker.
2. L'empreinte calculée par l'Edge Function est le SHA-256 du JSON brut reçu ; ce n'est pas la preuve que le worker exige sur ses octets canoniques épinglés.
3. Le reçu BAL-JSON (`record_id`, `event_id`, statut) ne couvre pas le reçu de synchronisation attendu (scope, operation_id, payload_digest, révision serveur et horodatage).
4. La RPC écrit des mesures/observations BAL-JSON ; elle ne constitue pas un adaptateur générique des mutations métier CultureOps.

### Décision d'architecture

Réutiliser ce précédent uniquement comme **référence de conception** pour l'authentification tenant, la clé unique composite, le contrôle de rejeu et l'atomicité reçu + mutation. Ne pas appeler `ingest_bal_json_record` depuis le worker, ne pas détourner son schéma, et ne pas en déduire un endpoint de synchronisation déjà approuvé.

Le contrat serveur CultureOps reste à définir explicitement : identité exacte de la clé d'idempotence, octets/digest attendus, structure du reçu, opérations métier prises en charge, classification des erreurs et politique de rétention des reçus. Les tests de conformité du worker devront ensuite couvrir les doublons concurrents, le même identifiant avec digest différent, le rollback et la perte de confirmation du commit sur le vrai moteur PostgreSQL. Le test BAL-JSON existant est un garde-fou de son propre flux ; il ne remplace pas ces tests.



## Préparation de la validation serveur dans CI — 11 décembre 2026

L'inspection de `.github/workflows/ci.yml`, `supabase/config.toml` et du test `scripts/test-bal-json-authenticated-e2e.mjs` confirme qu'un environnement de preuve existe déjà : le job `cultureops-authenticated-e2e` démarre une stack Supabase locale jetable, rejoue toutes les migrations, exporte les identifiants locaux, sert la vraie Edge Function et exécute des tests avec un JWT Auth réel et un pool PostgreSQL.

Le worker pourra s'appuyer sur ce modèle d'environnement, mais devra avoir son propre chemin de test et ses propres objets serveur. Il ne faut pas brancher le worker sur la fonction BAL-JSON ni sur `private.bal_json_ingestion_receipts`.

### Séquence d'intégration recommandée

1. Ajouter un test serveur isolé du worker au job local Supabase uniquement après approbation du wire contract et du catalogue initial d'opérations.
2. Préparer deux utilisateurs Auth distincts, une organisation commune et des adhésions contrôlées ; obtenir deux JWT séparés depuis Auth, sans injecter un `user_id` dans les requêtes.
3. Utiliser deux connexions PostgreSQL indépendantes et une barrière de synchronisation explicite pour démarrer les livraisons concurrentes de la même clé composite.
4. Vérifier l'unicité de la mutation et du reçu, puis tester le même `operation_id` entre deux utilisateurs, le digest divergent, et l'absence de reçu après refus d'autorisation.
5. Ajouter des tests transactionnels déterministes pour le rollback du concurrent gagnant et la reprise après commit dont la réponse applicative est perdue ; ne pas simuler ces cas par un simple doublon séquentiel.
6. Garder les tests Core/Rust et SQLite dans le job Rust existant ; le job Supabase prouve le comportement réel du serveur et du driver PostgreSQL. Les deux niveaux sont complémentaires.

### Critère de preuve CI

Un test de concurrence ne sera considéré comme probant que s'il utilise deux connexions indépendantes à la base réelle de test, démontre qu'elles se chevauchent effectivement et vérifie l'état durable après la fin des deux transactions. Un test séquentiel, un mock de transaction ou une assertion sur le seul code SQL ne satisfait pas ce critère.

Cette préparation ne crée ni migration, ni table, ni RPC, ni format réseau. Elle fixe uniquement l'emplacement CI et les propriétés du futur harness, en attendant les décisions de contrat encore ouvertes.
