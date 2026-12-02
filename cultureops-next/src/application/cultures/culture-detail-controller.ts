import type {
  CultureDetail,
  CultureDetailRepositoryError,
} from "../../domain/cultures/culture-detail.ts";
import type { CultureDetailRepositoryPort } from "../ports/culture-detail-repository.ts";
import { getCultureDetail } from "./get-culture-detail.ts";

export type CultureDetailControllerState =
  | { readonly status: "idle" }
  | {
      readonly status: "loading";
      readonly organizationId: string;
      readonly cultureId: string;
    }
  | {
      readonly status: "ready";
      readonly organizationId: string;
      readonly cultureId: string;
      readonly detail: CultureDetail;
    }
  | {
      readonly status: "error";
      readonly organizationId: string;
      readonly cultureId: string;
      readonly error: "invalid_identifier" | CultureDetailRepositoryError;
    };

/** Owns one selected culture detail and rejects stale async responses. */
export class CultureDetailController {
  private state: CultureDetailControllerState = { status: "idle" };
  private readonly listeners = new Set<(state: CultureDetailControllerState) => void>();
  private revision = 0;
  private readonly repository: CultureDetailRepositoryPort;

  constructor(repository: CultureDetailRepositoryPort) {
    this.repository = repository;
  }

  getState(): CultureDetailControllerState {
    return this.state;
  }

  subscribe(listener: (state: CultureDetailControllerState) => void): () => void {
    this.listeners.add(listener);
    listener(this.state);
    return () => this.listeners.delete(listener);
  }

  async load(organizationId: string, cultureId: string): Promise<void> {
    const revision = ++this.revision;
    this.publish({ status: "loading", organizationId, cultureId });

    const result = await getCultureDetail(
      { organizationId, cultureId },
      this.repository,
    );
    if (revision !== this.revision) return;

    if (result.ok) {
      this.publish({
        status: "ready",
        organizationId,
        cultureId,
        detail: result.detail,
      });
      return;
    }

    this.publish({
      status: "error",
      organizationId,
      cultureId,
      error: result.error,
    });
  }

  clear(): void {
    this.revision += 1;
    this.publish({ status: "idle" });
  }

  private publish(next: CultureDetailControllerState): void {
    this.state = next;
    for (const listener of this.listeners) listener(next);
  }
}
