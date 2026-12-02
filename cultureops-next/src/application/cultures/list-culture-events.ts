import type {
  CultureEventPage,
  CultureEventRepositoryError,
} from "../../domain/cultures/culture-event.ts";
import type { CultureEventRepositoryPort } from "../ports/culture-event-repository.ts";

export interface ListCultureEventsInput {
  readonly organizationId: string;
  readonly cultureId: string;
  readonly page: number;
  readonly pageSize: number;
}

export type ListCultureEventsResult =
  | { readonly ok: true; readonly page: CultureEventPage }
  | { readonly ok: false; readonly error: "invalid_identifier" | "invalid_pagination" | CultureEventRepositoryError };

const UUID_PATTERN =
  /^[0-9a-f]{8}-[0-9a-f]{4}-[1-8][0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/i;

/** Bounded read-only history for a culture inside the active organization. */
export async function listCultureEvents(
  input: ListCultureEventsInput,
  repository: CultureEventRepositoryPort,
): Promise<ListCultureEventsResult> {
  if (!UUID_PATTERN.test(input.organizationId) || !UUID_PATTERN.test(input.cultureId)) {
    return { ok: false, error: "invalid_identifier" };
  }
  if (
    !Number.isSafeInteger(input.page) || input.page < 1 ||
    !Number.isSafeInteger(input.pageSize) || input.pageSize < 1 ||
    input.pageSize > 100
  ) {
    return { ok: false, error: "invalid_pagination" };
  }

  const offset = (input.page - 1) * input.pageSize;
  if (!Number.isSafeInteger(offset)) return { ok: false, error: "invalid_pagination" };

  let result;
  try {
    result = await repository.listForCulture({
      organizationId: input.organizationId,
      cultureId: input.cultureId,
      offset,
      limit: input.pageSize + 1,
    });
  } catch {
    return { ok: false, error: "read_failed" };
  }
  if (!result.ok) return result;

  return {
    ok: true,
    page: {
      items: result.rows.slice(0, input.pageSize),
      page: input.page,
      pageSize: input.pageSize,
      hasNextPage: result.rows.length > input.pageSize,
    },
  };
}
