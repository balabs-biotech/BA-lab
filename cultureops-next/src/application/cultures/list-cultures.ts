import type { OrganizationMembershipContext } from "../../domain/auth/organization.ts";
import type {
  CultureListPage,
  CultureRepositoryError,
} from "../../domain/cultures/culture.ts";
import type { CultureRepositoryPort } from "../ports/culture-repository.ts";

export interface ListCulturesInput {
  readonly membership: OrganizationMembershipContext;
  readonly page: number;
  readonly pageSize: number;
}

export type ListCulturesError =
  | "invalid_organization_context"
  | "invalid_pagination"
  | CultureRepositoryError;

export type ListCulturesResult =
  | { readonly ok: true; readonly page: CultureListPage }
  | { readonly ok: false; readonly error: ListCulturesError };

const UUID_PATTERN =
  /^[0-9a-f]{8}-[0-9a-f]{4}-[1-8][0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/i;

/**
 * Read one bounded page of cultures for the already-validated active
 * organization. RLS remains the actual authorization boundary; the explicit
 * organization filter is defense in depth and keeps query intent auditable.
 */
export async function listCultures(
  input: ListCulturesInput,
  repository: CultureRepositoryPort,
): Promise<ListCulturesResult> {
  const organizationId = input.membership?.organization?.id;

  if (typeof organizationId !== "string" || !UUID_PATTERN.test(organizationId)) {
    return { ok: false, error: "invalid_organization_context" };
  }

  if (
    !Number.isSafeInteger(input.page) ||
    input.page < 1 ||
    !Number.isSafeInteger(input.pageSize) ||
    input.pageSize < 1 ||
    input.pageSize > 100
  ) {
    return { ok: false, error: "invalid_pagination" };
  }

  const offset = (input.page - 1) * input.pageSize;
  if (!Number.isSafeInteger(offset)) {
    return { ok: false, error: "invalid_pagination" };
  }

  let result;
  try {
    result = await repository.listForOrganization({
      organizationId,
      offset,
      limit: input.pageSize + 1,
    });
  } catch {
    return { ok: false, error: "read_failed" };
  }

  if (!result.ok) return result;

  const hasNextPage = result.rows.length > input.pageSize;
  const items = result.rows.slice(0, input.pageSize);

  return {
    ok: true,
    page: {
      items,
      page: input.page,
      pageSize: input.pageSize,
      hasNextPage,
    },
  };
}
