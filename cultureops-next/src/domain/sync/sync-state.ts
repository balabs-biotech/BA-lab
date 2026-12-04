export type SyncState =
  | "pending"
  | "syncing"
  | "synced"
  | "retryable_error"
  | "permanent_error";

export type SyncAction = "begin" | "succeed" | "retry" | "reject";

export type SyncTransitionResult =
  | { readonly ok: true; readonly state: SyncState }
  | { readonly ok: false; readonly error: "invalid_transition" };

/**
 * Pure synchronization state machine.
 *
 * A terminal server acknowledgement is never downgraded by a retry, and
 * permanent failures require an explicit, separately reviewed recovery path.
 */
export function transitionSyncState(
  current: SyncState,
  action: SyncAction,
): SyncTransitionResult {
  if (action === "begin") {
    return current === "pending" || current === "retryable_error"
      ? { ok: true, state: "syncing" }
      : { ok: false, error: "invalid_transition" };
  }

  if (action === "succeed") {
    if (current === "synced") return { ok: true, state: "synced" };
    return current === "syncing"
      ? { ok: true, state: "synced" }
      : { ok: false, error: "invalid_transition" };
  }

  if (action === "retry") {
    return current === "syncing"
      ? { ok: true, state: "retryable_error" }
      : { ok: false, error: "invalid_transition" };
  }

  return current === "syncing"
    ? { ok: true, state: "permanent_error" }
    : { ok: false, error: "invalid_transition" };
}
