# Mycology — authorization integration boundary

Status: design constraint for the cultivation-cycle application service. This document does not claim that a production authorization adapter is implemented.

## Verified existing behavior

- Supabase session authentication validates the bearer token with Auth.
- The session adapter derives one organization from RLS-protected `organization_members` rows. It currently selects only `organization_id`; it does not load or preserve the membership role.
- The existing role-aware tenant-write migration classifies `viewer` as read-only and `member`, `admin`, and `owner` as writers through `private.is_org_writer(uuid)`.
- Supabase RLS and mutation RPCs remain authoritative server-side enforcement. A valid session or organization context is not, by itself, a grant to mutate data.
- Mycology cultivation commands currently pass through the core `AuthorizationPort` contract and the SQLite transaction boundary.

## Required permission matrix

| Organization role | Read cultivation cycles | Create / update cycles |
|---|---:|---:|
| viewer | Allow | Deny |
| member | Allow | Allow |
| admin | Allow | Allow |
| owner | Allow | Allow |
| no membership / unknown role / disabled account | Deny | Deny |

This is the baseline role matrix. More granular per-resource permissions can narrow access later, but must not widen the organization role ceiling.

## Transaction and offline constraints

The core `AuthorizationPort<T>` receives the same transaction type as the application's unit of work. Its contract requires authorization to remain valid through commit, including a defined concurrency ordering against membership revocation.

The current cultivation persistence adapter uses SQLite. A separate Supabase REST role lookup followed by a SQLite write is **not** one atomic transaction. It cannot be represented as an authoritative implementation of that contract: a role may be revoked between the remote check and the local commit.

Therefore:
- Do not implement a REST preflight and label it transactionally secure.
- Do not infer permissions from client-supplied role flags or from successful authentication.
- Do not silently grant local write access when Supabase is unavailable.
- Do not treat RLS as a substitute for local application authorization; RLS only protects operations that actually reach Supabase.
- Keep the service fail-closed until a concrete authorization strategy is selected and tested.

## Recommended product decision: provisional offline work, authoritative server sync

For the current offline-first product, use a two-state write model rather than pretending a cached role is continuously authoritative:

- **Local / pending:** a cultivation operation may be recorded in the device-local SQLite store as an explicitly pending, device-local change. It is not yet an organization-authoritative record and must be visibly distinguishable in the application.
- **Server accepted:** the pending operation becomes shared/authoritative only after a Supabase-side mutation endpoint validates the current session, current organization membership and role, tenant ownership, domain transition, and idempotency key in one database transaction protected by RLS.
- **Rejected:** if the user is now a viewer, no longer a member, the target belongs to another organization, the transition is invalid, or the server cannot validate the request, the operation remains rejected/pending-conflict locally. It must not be silently marked synchronized or discarded.
- **Offline visibility:** the device may show its own pending work, but must not present it as server-confirmed organization data. Shared records already synchronized may remain readable according to the local data-retention policy; sensitive revocation and account-disable behavior must be defined separately.

This is the recommended path for Mycology because it preserves offline data capture without weakening server-side authorization. The core authorization port protects operations that are treated as committed within a given backend. The local SQLite adapter must not claim that a local role snapshot authorizes a shared write. The sync boundary must re-authorize each mutation on the server.

### Implementation sequence

1. Add an explicit pending/sync state to cultivation-cycle commands and their local persistence representation; keep event history append-only.
2. Define a versioned sync payload with operation ID, cycle ID, expected revision, event payload, and idempotency key. Never trust user ID, organization ID, or role copied from the payload; derive them from the authenticated server session.
3. Implement one Supabase RPC for accepting a cultivation event. In one database transaction it must check membership role, organization scope, current cycle revision/state, and append the event exactly once.
4. Return a typed accepted/rejected receipt. Apply the receipt locally in a transaction; handle retries idempotently.
5. Test viewer revocation between offline capture and sync, duplicate delivery, stale revision, cross-organization identifiers, invalid transitions, and transport failure.

Until this sequence exists, local SQLite cultivation records are device-local work-in-progress and the feature is not ready to claim server-authorized multi-user operation.

## Acceptable implementation paths

1. **Supabase-native transaction path:** authorization and the protected read/write execute within one server-side database transaction/RPC. Lock or serialize the membership/permission state so a concurrent revocation has a deterministic order. Keep RLS enabled as defense in depth.
2. **Verified offline capability path:** introduce a server-issued, cryptographically verifiable capability with explicit organization, user, permissions, resource scope, issue/expiry times, and revocation/freshness semantics. Define what happens when offline and how stale capabilities are bounded. The local adapter must verify it; an untrusted client role field is not a capability.

A local cached role string without a signature, expiry, and revocation policy is not an acceptable authorization source.

## Acceptance tests before production wiring

- `viewer` can read a cycle and cannot register, change fruiting state, record a harvest, report contamination, close, or abort.
- `member`, `admin`, and `owner` can perform the supported cycle commands within their organization.
- No membership, unknown role, disabled account, malformed role response, or authorization transport failure denies access.
- A user from organization A cannot read or mutate organization B data, even with a known cycle identifier.
- A role revocation racing a command follows the documented transaction/serialization ordering.
- An offline authorization capability, if adopted, is rejected when expired, malformed, out of scope, or unverifiable.
- Denied and failed authorization paths do not persist changes or commit a transaction.
- Tests exercise the real adapter boundary and disposable database/RLS policies, not only an in-memory fake.

## Current implementation gap

The generic application service, fail-closed authorization port, canonical `OrganizationRole` policy, and `MycologyCultivationRoleAuthorization` adapter are present. The role adapter accepts only a transaction-bound `OrganizationRoleLookup`; it denies missing membership, unknown roles, and resource kinds without an explicit policy, and propagates lookup errors. Unit tests cover the role matrix and these denial paths. The current Supabase session adapter still does not expose membership roles, and no production lookup yet joins verified role resolution to the cultivation-cycle transaction. The SQLite adapter's context scoping is useful tenant isolation, but it does not independently prove that the current user is still a writer.

This gap must be closed before presenting cultivation-cycle writes as production-authorized.