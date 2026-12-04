import type { SupabaseClient } from "@supabase/supabase-js";
import type {
  CultureDetail,
  CultureDetailRepositoryResult,
} from "../../domain/cultures/culture-detail.ts";
import type { CultureDetailRepositoryPort, CultureDetailRepositoryQuery } from "../../application/ports/culture-detail-repository.ts";
import type { Database } from "./database.types.ts";

const UUID_PATTERN =
  /^[0-9a-f]{8}-[0-9a-f]{4}-[1-8][0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/i;

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function isNonEmptyString(value: unknown): value is string {
  return typeof value === "string" && value.trim().length > 0;
}

function isNullableUuid(value: unknown): value is string | null {
  return value === null || (typeof value === "string" && UUID_PATTERN.test(value));
}

function isNullableTimestamp(value: unknown): value is string | null {
  return value === null ||
    (typeof value === "string" && Number.isFinite(Date.parse(value)));
}

function toCultureDetail(
  culture: unknown,
  material: unknown,
): CultureDetail | null {
  if (!isRecord(culture) || !isRecord(material)) return null;

  if (
    typeof culture.id !== "string" || !UUID_PATTERN.test(culture.id) ||
    !isNonEmptyString(culture.code) ||
    !isNonEmptyString(culture.culture_type) ||
    typeof culture.material_id !== "string" || !UUID_PATTERN.test(culture.material_id) ||
    culture.material_id !== material.id ||
    !isNullableUuid(culture.parent_culture_id) ||
    !isNullableTimestamp(culture.started_at) ||
    typeof culture.created_at !== "string" ||
    !Number.isFinite(Date.parse(culture.created_at)) ||
    !isNullableUuid(culture.experiment_id) ||
    !isNullableUuid(culture.experimental_unit_id) ||
    !isNullableUuid(culture.protocol_version_id) ||
    !isNullableUuid(culture.environment_id) ||
    !isNullableUuid(culture.medium_batch_id) ||
    typeof material.id !== "string" || !UUID_PATTERN.test(material.id) ||
    !isNonEmptyString(material.material_code) ||
    !isNonEmptyString(material.material_type) ||
    !isNonEmptyString(material.state) ||
    !(material.generation === null ||
      (typeof material.generation === "number" && Number.isSafeInteger(material.generation))) ||
    !isNullableUuid(material.parent_material_id) ||
    !isNullableUuid(material.strain_id)
  ) {
    return null;
  }

  return {
    id: culture.id,
    code: culture.code.trim(),
    cultureType: culture.culture_type,
    materialId: culture.material_id,
    parentCultureId: culture.parent_culture_id,
    startedAt: culture.started_at,
    createdAt: culture.created_at,
    experimentId: culture.experiment_id,
    experimentalUnitId: culture.experimental_unit_id,
    protocolVersionId: culture.protocol_version_id,
    environmentId: culture.environment_id,
    mediumBatchId: culture.medium_batch_id,
    material: {
      id: material.id,
      code: material.material_code.trim(),
      type: material.material_type,
      state: material.state,
      generation: material.generation,
      parentMaterialId: material.parent_material_id,
      strainId: material.strain_id,
    },
  };
}

/**
 * Read-only adapter for a culture and its source material.
 * Both queries carry the same organization filter; Supabase RLS remains the
 * authorization boundary for both tables.
 */
export class SupabaseCultureDetailRepository implements CultureDetailRepositoryPort {
  private readonly client: SupabaseClient<Database>;

  constructor(client: SupabaseClient<Database>) {
    this.client = client;
  }

  async getById(
    query: CultureDetailRepositoryQuery,
  ): Promise<CultureDetailRepositoryResult> {
    try {
      const cultureResult = await this.client
        .from("cultures")
        .select("id,code,culture_type,material_id,parent_culture_id,started_at,created_at,experiment_id,experimental_unit_id,protocol_version_id,environment_id,medium_batch_id")
        .eq("organization_id", query.organizationId)
        .eq("id", query.cultureId)
        .maybeSingle();

      if (cultureResult.error) return { ok: false, error: "read_failed" };
      if (!cultureResult.data) return { ok: false, error: "not_found" };

      const materialId = (cultureResult.data as unknown as { material_id?: unknown }).material_id;
      if (typeof materialId !== "string" || !UUID_PATTERN.test(materialId)) {
        return { ok: false, error: "invalid_response" };
      }

      const materialResult = await this.client
        .from("materials")
        .select("id,material_code,material_type,state,generation,parent_material_id,strain_id")
        .eq("organization_id", query.organizationId)
        .eq("id", materialId)
        .maybeSingle();

      if (materialResult.error) return { ok: false, error: "read_failed" };
      if (!materialResult.data) return { ok: false, error: "invalid_response" };

      const detail = toCultureDetail(cultureResult.data, materialResult.data);
      if (!detail) return { ok: false, error: "invalid_response" };

      return { ok: true, detail };
    } catch {
      return { ok: false, error: "read_failed" };
    }
  }
}
