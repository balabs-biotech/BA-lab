export interface CultureEventSummary {
  readonly id: string;
  readonly type: string;
  readonly occurredAt: string;
  readonly summary: string | null;
}

export interface CultureEventPage {
  readonly items: readonly CultureEventSummary[];
  readonly page: number;
  readonly pageSize: number;
  readonly hasNextPage: boolean;
}

export type CultureEventRepositoryError = "read_failed" | "invalid_response";

export type CultureEventRepositoryResult =
  | { readonly ok: true; readonly rows: readonly CultureEventSummary[] }
  | { readonly ok: false; readonly error: CultureEventRepositoryError };
