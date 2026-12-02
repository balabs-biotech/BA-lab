import type { OrganizationMembershipContext } from "../../domain/auth/organization.ts";
import type {
  CultureListPage,
  CultureRepositoryError,
} from "../../domain/cultures/culture.ts";
import type { CultureRepositoryPort } from "../ports/culture-repository.ts";
import { listCultures } from "./list-cultures.ts";

export type CultureCatalogControllerState =
  | { readonly status: "idle" }
  | {
      readonly status: "loading";
      readonly organizationId: string;
      readonly page: number;
    }
  | {
      readonly status: "ready";
      readonly organizationId: string;
      readonly page: CultureListPage;
    }
  | {
      readonly status: "error";
      readonly organizationId: string;
      readonly error: "invalid_organization_context" | "invalid_pagination" | CultureRepositoryError;
    };

/**
 * Coordinates the first read-only culture catalogue query.
 *
 * A monotonically increasing revision prevents results from an old
 * organization or superseded page request from replacing current state.
 */
export class CultureCatalogController {
  private state: CultureCatalogControllerState = { status: "idle" };
  private readonly listeners = new Set<(state: CultureCatalogControllerState) => void>();
  private revision = 0;
  private readonly repository: CultureRepositoryPort;

  constructor(repository: CultureRepositoryPort) {
    this.repository = repository;
  }

  getState(): CultureCatalogControllerState {
    return this.state;
  }

  subscribe(listener: (state: CultureCatalogControllerState) => void): () => void {
    this.listeners.add(listener);
    listener(this.state);
    return () => {
      this.listeners.delete(listener);
    };
  }

  async load(
    membership: OrganizationMembershipContext,
    page: number,
    pageSize: number,
  ): Promise<void> {
    const revision = ++this.revision;
    const organizationId = membership?.organization?.id ?? "";

    this.publish({
      status: "loading",
      organizationId,
      page,
    });

    const result = await listCultures(
      { membership, page, pageSize },
      this.repository,
    );

    if (revision !== this.revision) return;

    if (result.ok) {
      this.publish({
        status: "ready",
        organizationId,
        page: result.page,
      });
      return;
    }

    this.publish({
      status: "error",
      organizationId,
      error: result.error,
    });
  }

  clear(): void {
    this.revision += 1;
    this.publish({ status: "idle" });
  }

  private publish(next: CultureCatalogControllerState): void {
    this.state = next;
    for (const listener of this.listeners) listener(next);
  }
}
