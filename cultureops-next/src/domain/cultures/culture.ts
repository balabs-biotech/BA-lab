export interface CultureSummary {
  readonly id: string;
  readonly code: string;
  readonly cultureType: string;
  readonly materialId: string;
  readonly parentCultureId: string | null;
  readonly startedAt: string | null;
  readonly createdAt: string;
}

export interface CultureListPage {
  readonly items: readonly CultureSummary[];
  readonly page: number;
  readonly pageSize: number;
  readonly hasNextPage: boolean;
}

export type CultureRepositoryError = "read_failed" | "invalid_response";

export type CultureRepositoryResult =
  | { readonly ok: true; readonly rows: readonly CultureSummary[] }
  | { readonly ok: false; readonly error: CultureRepositoryError };
