import type { CultureSummary } from "./culture.ts";

export interface CultureMaterialContext {
  readonly id: string;
  readonly code: string;
  readonly type: string;
  readonly state: string;
  readonly generation: number | null;
  readonly parentMaterialId: string | null;
  readonly strainId: string | null;
}

export interface CultureDetail extends CultureSummary {
  readonly experimentId: string | null;
  readonly experimentalUnitId: string | null;
  readonly protocolVersionId: string | null;
  readonly environmentId: string | null;
  readonly mediumBatchId: string | null;
  readonly material: CultureMaterialContext;
}

export type CultureDetailRepositoryError =
  | "not_found"
  | "read_failed"
  | "invalid_response";

export type CultureDetailRepositoryResult =
  | { readonly ok: true; readonly detail: CultureDetail }
  | { readonly ok: false; readonly error: CultureDetailRepositoryError };
