import type { SupabaseClient } from "@supabase/supabase-js";
import type { CultureSummary, CultureRepositoryResult } from "../../domain/cultures/culture.ts";
import type { CultureRepositoryPort, CultureRepositoryQuery } from "../../application/ports/culture-repository.ts";
import type { Database } from "./database.types.ts";

type CultureRow = Pick<
  Database["public"]["Tables"]["cultures"]["Row"],
  "id" | "code" | "culture_type" | "material_id" |
  "parent_culture_id" | "started_at" | "created_at"
>;

const UUID_PATTERN =
  /^[0-9a-f]{8}-[0-9a-f]{4}-[1-8][0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/i;

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function isNonEmptyString(value: unknown): value is string {
  return typeof value === "string" && value.trim().length > 0;
}

function isNullableTimestamp(value: unknown): value is string | null {
  return value === null ||
    (typeof value === "string" && Number.isFinite(Date.parse(value)));
}

function toCultureSummary(input: unknown): CultureSummary | null {
  if (!isRecord(input)) return null;

  if (
    typeof input.id !== "string" || !UUID_PATTERN.test(input.id) ||
    !isNonEmptyString(input.code) ||
    !isNonEmptyString(input.culture_type) ||
    typeof input.material_id !== "string" || !UUID_PATTERN.test(input.material_id) ||
    !(input.parent_culture_id === null ||
      (typeof input.parent_culture_id === "string" && UUID_PATTERN.test(input.parent_culture_id))) ||
    !isNullableTimestamp(input.started_at) ||
    typeof input.created_at !== "string" ||
    !Number.isFinite(Date.parse(input.created_at))
  ) {
    return null;
  }

  return {
    id: input.id,
    code: input.code.trim(),
    cultureType: input.culture_type,
    materialId: input.material_id,
    parentCultureId: input.parent_culture_id,
    startedAt: input.started_at,
    createdAt: input.created_at,
  };
}

/**
 * Read-only adapter for the public.cultures table.
 *
 * The explicit organization filter is not the authorization boundary:
 * private.is_org_member(organization_id) in Supabase RLS is. No write method
 * is intentionally exposed by this repository.
 */
export class SupabaseCultureRepository implements CultureRepositoryPort {
  private readonly client: SupabaseClient<Database>;

  constructor(client: SupabaseClient<Database>) {
    this.client = client;
  }

  async listForOrganization(
    query: CultureRepositoryQuery,
  ): Promise<CultureRepositoryResult> {
    try {
      const { data, error } = await this.client
        .from("cultures")
        .select("id,code,culture_type,material_id,parent_culture_id,started_at,created_at")
        .eq("organization_id", query.organizationId)
        .order("created_at", { ascending: false })
        .order("id", { ascending: false })
        .range(query.offset, query.offset + query.limit - 1);

      if (error) return { ok: false, error: "read_failed" };
      if (!Array.isArray(data)) return { ok: false, error: "invalid_response" };

      const rows: CultureSummary[] = [];
      for (const row of data as unknown as CultureRow[]) {
        const mapped = toCultureSummary(row);
        if (!mapped) return { ok: false, error: "invalid_response" };
        rows.push(mapped);
      }

      return { ok: true, rows };
    } catch {
      return { ok: false, error: "read_failed" };
    }
  }
}
