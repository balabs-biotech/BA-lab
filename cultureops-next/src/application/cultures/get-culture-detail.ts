import type {
  CultureDetail,
  CultureDetailRepositoryError,
} from "../../domain/cultures/culture-detail.ts";
import type { CultureDetailRepositoryPort } from "../ports/culture-detail-repository.ts";

export interface GetCultureDetailInput {
  readonly organizationId: string;
  readonly cultureId: string;
}

export type GetCultureDetailResult =
  | { readonly ok: true; readonly detail: CultureDetail }
  | { readonly ok: false; readonly error: "invalid_identifier" | CultureDetailRepositoryError };

const UUID_PATTERN =
  /^[0-9a-f]{8}-[0-9a-f]{4}-[1-8][0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/i;

/** Retrieve one culture record inside the already-authenticated organization. */
export async function getCultureDetail(
  input: GetCultureDetailInput,
  repository: CultureDetailRepositoryPort,
): Promise<GetCultureDetailResult> {
  if (
    !UUID_PATTERN.test(input.organizationId) ||
    !UUID_PATTERN.test(input.cultureId)
  ) {
    return { ok: false, error: "invalid_identifier" };
  }

  try {
    return await repository.getById(input);
  } catch {
    return { ok: false, error: "read_failed" };
  }
}
