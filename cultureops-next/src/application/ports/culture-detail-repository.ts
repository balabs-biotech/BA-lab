import type {
  CultureDetailRepositoryResult,
} from "../../domain/cultures/culture-detail.ts";

export interface CultureDetailRepositoryQuery {
  readonly organizationId: string;
  readonly cultureId: string;
}

export interface CultureDetailRepositoryPort {
  getById(query: CultureDetailRepositoryQuery): Promise<CultureDetailRepositoryResult>;
}
