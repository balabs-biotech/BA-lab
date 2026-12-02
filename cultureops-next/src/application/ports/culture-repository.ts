import type {
  CultureRepositoryResult,
} from "../../domain/cultures/culture";

export interface CultureRepositoryQuery {
  readonly organizationId: string;
  readonly offset: number;
  readonly limit: number;
}

export interface CultureRepositoryPort {
  listForOrganization(query: CultureRepositoryQuery): Promise<CultureRepositoryResult>;
}
