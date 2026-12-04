export type JsonPrimitive = string | number | boolean | null;
export type JsonValue = JsonPrimitive | readonly JsonValue[] | { readonly [key: string]: JsonValue };

export interface OperationEnvelope {
  readonly operationId: string;
  readonly organizationId: string;
  readonly actorUserId: string;
  readonly aggregateType: string;
  readonly aggregateId: string;
  readonly operationType: string;
  readonly schemaVersion: 1;
  readonly occurredAt: string;
  readonly payload: { readonly [key: string]: JsonValue };
}

export type OperationEnvelopeError =
  | "invalid_identifier"
  | "invalid_operation_type"
  | "unsupported_schema_version"
  | "invalid_timestamp"
  | "invalid_payload";

export type OperationEnvelopeResult =
  | {
      readonly ok: true;
      readonly value: OperationEnvelope;
      readonly idempotencyKey: string;
    }
  | { readonly ok: false; readonly error: OperationEnvelopeError };

const UUID_PATTERN =
  /^[0-9a-f]{8}-[0-9a-f]{4}-[1-8][0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/i;
const NAME_PATTERN = /^[a-z][a-z0-9]*(?:\.[a-z][a-z0-9_]*){1,4}$/;

function isRecord(value: unknown): value is Record<string, unknown> {
  if (typeof value !== "object" || value === null || Array.isArray(value)) return false;
  const prototype = Object.getPrototypeOf(value);
  return prototype === Object.prototype || prototype === null;
}

function isJsonValue(
  value: unknown,
  seen: WeakSet<object>,
  depth: number,
): value is JsonValue {
  if (
    value === null ||
    typeof value === "string" ||
    typeof value === "boolean"
  ) return true;

  if (typeof value === "number") return Number.isFinite(value);
  if (typeof value !== "object" || depth > 12) return false;
  if (seen.has(value)) return false;

  seen.add(value);
  let valid: boolean;

  if (Array.isArray(value)) {
    valid = value.every((item) => isJsonValue(item, seen, depth + 1));
  } else if (isRecord(value)) {
    valid = Object.values(value).every((item) => isJsonValue(item, seen, depth + 1));
  } else {
    valid = false;
  }

  seen.delete(value);
  return valid;
}

function isPayload(value: unknown): value is { readonly [key: string]: JsonValue } {
  if (!isRecord(value)) return false;
  if (!isJsonValue(value, new WeakSet<object>(), 0)) return false;

  try {
    const serialized = JSON.stringify(value);
    return typeof serialized === "string" && serialized.length <= 65_536;
  } catch {
    return false;
  }
}

/**
 * Validates an operation before it enters a device-local journal or sync
 * outbox. operationId is also the idempotency key used by the server boundary.
 */
export function createOperationEnvelope(input: unknown): OperationEnvelopeResult {
  if (!isRecord(input)) return { ok: false, error: "invalid_payload" };

  const identifiers = [
    input.operationId,
    input.organizationId,
    input.actorUserId,
    input.aggregateId,
  ];
  if (!identifiers.every((value) => typeof value === "string" && UUID_PATTERN.test(value))) {
    return { ok: false, error: "invalid_identifier" };
  }

  if (
    typeof input.aggregateType !== "string" ||
    !/^[a-z][a-z0-9_]{1,63}$/.test(input.aggregateType) ||
    typeof input.operationType !== "string" ||
    !NAME_PATTERN.test(input.operationType)
  ) {
    return { ok: false, error: "invalid_operation_type" };
  }

  if (input.schemaVersion !== 1) {
    return { ok: false, error: "unsupported_schema_version" };
  }

  if (
    typeof input.occurredAt !== "string" ||
    !/^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(?:\.\d{3})?Z$/.test(input.occurredAt) ||
    !Number.isFinite(Date.parse(input.occurredAt))
  ) {
    return { ok: false, error: "invalid_timestamp" };
  }

  if (!isPayload(input.payload)) {
    return { ok: false, error: "invalid_payload" };
  }

  const value: OperationEnvelope = {
    operationId: input.operationId as string,
    organizationId: input.organizationId as string,
    actorUserId: input.actorUserId as string,
    aggregateType: input.aggregateType,
    aggregateId: input.aggregateId as string,
    operationType: input.operationType,
    schemaVersion: 1,
    occurredAt: input.occurredAt,
    payload: input.payload as { readonly [key: string]: JsonValue },
  };

  return {
    ok: true,
    value,
    idempotencyKey: value.operationId,
  };
}
