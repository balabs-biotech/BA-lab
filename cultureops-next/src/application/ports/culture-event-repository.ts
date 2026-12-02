import type { CultureEventRepositoryResult } from "../../domain/cultures/culture-event.ts";

export interface CultureEventRepositoryQuery {
  readonly organizationId: string;
  readonly cultureId: string;
  readonly offset: number;
  readonly limit: number;
}

export interface CultureEventRepositoryPort {
  listForCulture(query: CultureEventRepositoryQuery): Promise<CultureEventRepositoryResult>;
}
