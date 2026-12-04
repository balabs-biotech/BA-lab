import assert from "node:assert/strict";
import { randomUUID } from "node:crypto";
import { Pool } from "pg";
import { createClient } from "@supabase/supabase-js";

const apiUrl = process.env.SUPABASE_API_URL;
const anonKey = process.env.SUPABASE_ANON_KEY;
const serviceRoleKey = process.env.SUPABASE_SERVICE_ROLE_KEY;
const databaseUrl = process.env.SUPABASE_DB_URL;

for (const [name, value] of Object.entries({
  SUPABASE_API_URL: apiUrl,
  SUPABASE_ANON_KEY: anonKey,
  SUPABASE_SERVICE_ROLE_KEY: serviceRoleKey,
  SUPABASE_DB_URL: databaseUrl,
})) {
  assert.ok(value, `Missing ${name}; this test must use the disposable local Supabase stack.`);
}
assert.match(apiUrl, /^http:\/\/(127\.0\.0\.1|localhost):54321$/,
  "Refusing to run against a hosted Supabase project.");

const admin = createClient(apiUrl, serviceRoleKey, {
  auth: { autoRefreshToken: false, persistSession: false },
});
const pool = new Pool({ connectionString: databaseUrl });
const organizationId = randomUUID();
const materialId = randomUUID();
const cultureId = randomUUID();
const recordId = randomUUID();
const email = `cultureops-e2e-${randomUUID()}@example.invalid`;
const password = `E2E-${randomUUID()}-Aa9!`;
let userId = null;

async function postRecord(record, accessToken) {
  const headers = {
    apikey: anonKey,
    "content-type": "application/json",
  };
  if (accessToken) headers.authorization = `Bearer ${accessToken}`;
  const response = await fetch(`${apiUrl}/functions/v1/bal-json-ingest`, {
    method: "POST",
    headers,
    body: JSON.stringify(record),
  });
  const text = await response.text();
  let body;
  try { body = JSON.parse(text); } catch { body = { raw: text }; }
  return { response, body };
}

try {
  const { data: created, error: createError } = await admin.auth.admin.createUser({
    email,
    password,
    email_confirm: true,
  });
  if (createError) throw createError;
  assert.ok(created.user?.id, "Local Auth did not create the disposable test user.");
  userId = created.user.id;

  await pool.query(
    "insert into public.organizations(id, code, name) values ($1, $2, $3)",
    [organizationId, `BALJSON-E2E-${organizationId.slice(0, 8)}`, "CultureOps authenticated E2E"],
  );
  await pool.query(
    "insert into public.organization_members(organization_id, user_id, role) values ($1, $2, 'owner')",
    [organizationId, userId],
  );
  await pool.query(
    "insert into public.materials(organization_id, id, material_code, material_type, state, metadata) values ($1, $2, $3, 'strain', 'active', '{}'::jsonb)",
    [organizationId, materialId, `BALJSON-E2E-ROOT-${materialId.slice(0, 8)}`],
  );

  const userClient = createClient(apiUrl, anonKey, {
    auth: { autoRefreshToken: false, persistSession: false },
  });
  const { data: signedIn, error: signInError } = await userClient.auth.signInWithPassword({ email, password });
  if (signInError) throw signInError;
  assert.ok(signedIn.session?.access_token, "Local Auth did not issue a user access token.");

  const { data: classification, error: classificationError } = await userClient.rpc(
    "classify_legacy_biological_domain",
    {
      p_organization_id: organizationId,
      p_target_type: "material",
      p_target_id: materialId,
      p_domain: "mycology",
      p_reason: "Verified isolated E2E fungal material fixture",
    },
  );
  if (classificationError) throw classificationError;
  assert.equal(classification?.status, "classified", "Owner classification did not persist.");

  const { rows: cultureTypes } = await pool.query(
    "select code from public.culture_types order by code limit 1",
  );
  assert.ok(cultureTypes[0]?.code, "Local migration replay did not seed culture_types.");
  await pool.query(
    "insert into public.cultures(organization_id, id, code, culture_type, material_id, metadata) values ($1, $2, $3, $4, $5, $6::jsonb)",
    [
      organizationId,
      cultureId,
      `BALJSON-E2E-CULTURE-${cultureId.slice(0, 8)}`,
      cultureTypes[0].code,
      materialId,
      JSON.stringify({ domain: "mycology" }),
    ],
  );

  const record = {
    contract: "BA-LABS/JSON",
    contract_version: "1.0.0",
    record_type: "observation",
    record_id: recordId,
    organization_id: organizationId,
    created_at: new Date().toISOString(),
    data: {
      variable_code: "cfu",
      value_text: "Authenticated BAL-JSON E2E observation",
      observed_at: new Date().toISOString(),
      context: { culture_id: cultureId },
    },
    provenance: {
      source: "ai_assisted",
      model: "CultureOps CI E2E",
      review_status: "unreviewed",
    },
  };

  const unauthenticated = await postRecord(record, null);
  assert.equal(unauthenticated.response.status, 401,
    `Unauthenticated request should be rejected (received ${unauthenticated.response.status}).`);

  const first = await postRecord(record, signedIn.session.access_token);
  assert.equal(first.response.status, 200, `Authenticated ingestion failed: ${JSON.stringify(first.body)}`);
  assert.equal(first.body.status, "inserted", "First import did not create a new receipt.");

  const duplicate = await postRecord(record, signedIn.session.access_token);
  assert.equal(duplicate.response.status, 200, `Idempotent retry failed: ${JSON.stringify(duplicate.body)}`);
  assert.equal(duplicate.body.status, "duplicate", "Retry was not recognized as an idempotent duplicate.");
  assert.equal(duplicate.body.event_id, first.body.event_id, "Duplicate retry returned a different event.");

  const tampered = structuredClone(record);
  tampered.data.value_text = "Changed payload with the same record ID";
  const mismatch = await postRecord(tampered, signedIn.session.access_token);
  assert.equal(mismatch.response.status, 409,
    `Reused record ID with a different payload should return 409 (received ${mismatch.response.status}).`);
  assert.equal(mismatch.body.error, "record_id_reused_with_different_payload");

  const { rows: events } = await pool.query(
    "select id, event_type from public.events where organization_id = $1 and payload->>'bal_json_record_id' = $2",
    [organizationId, recordId],
  );
  assert.equal(events.length, 1, "Import and retry must create exactly one traceability event.");
  assert.equal(events[0].id, first.body.event_id);
  assert.equal(events[0].event_type, "observation_recorded");

  const { rows: observations } = await pool.query(
    "select id, value_text from public.observations where organization_id = $1 and event_id = $2",
    [organizationId, first.body.event_id],
  );
  assert.equal(observations.length, 1, "Import must create exactly one observation row.");
  assert.equal(observations[0].value_text, record.data.value_text);

  const { rows: receipts } = await pool.query(
    "select event_id from private.bal_json_ingestion_receipts where organization_id = $1 and record_id = $2",
    [organizationId, recordId],
  );
  assert.equal(receipts.length, 1, "Exactly one private idempotency receipt must exist.");
  assert.equal(receipts[0].event_id, first.body.event_id);

  const manualMeasurementOperationId = randomUUID();
  const manualMeasuredAt = new Date().toISOString();
  const manualMeasurementEvent = {
    organization_id: organizationId,
    event_type: "measurement_recorded",
    occurred_at: manualMeasuredAt,
    actor_user_id: userId,
    culture_id: cultureId,
    plant_culture_id: null,
    environment_id: null,
    location_id: null,
    batch_id: null,
    payload: { source: "cultureops-manual-e2e" },
  };
  const manualMeasurement = {
    organization_id: organizationId,
    variable_code: "temperature",
    raw_value: 24.5,
    raw_unit_code: "degC",
    normalized_value: 24.5,
    normalized_unit_code: "degC",
    measured_at: manualMeasuredAt,
    method: "CI E2E",
    instrument: null,
    culture_id: cultureId,
    plant_culture_id: null,
    environment_id: null,
    metadata: { source: "cultureops-manual-e2e" },
  };
  const manualMeasurementArgs = {
    p_operation_id: manualMeasurementOperationId,
    p_event: manualMeasurementEvent,
    p_measurement: manualMeasurement,
  };
  const measurementFirst = await userClient.rpc("record_manual_measurement_idempotent", manualMeasurementArgs);
  assert.ifError(measurementFirst.error);
  assert.equal(measurementFirst.data?.status, "inserted");
  const measurementDuplicate = await userClient.rpc("record_manual_measurement_idempotent", manualMeasurementArgs);
  assert.ifError(measurementDuplicate.error);
  assert.equal(measurementDuplicate.data?.status, "duplicate");
  assert.equal(measurementDuplicate.data.event_id, measurementFirst.data.event_id);
  const changedMeasurementArgs = structuredClone(manualMeasurementArgs);
  changedMeasurementArgs.p_measurement.raw_value = 99;
  const measurementMismatch = await userClient.rpc("record_manual_measurement_idempotent", changedMeasurementArgs);
  assert.ok(measurementMismatch.error, "Changed measurement payload must be rejected.");
  assert.match(measurementMismatch.error.message, /manual_write_operation_id_payload_mismatch/);

  const { rows: manualMeasurementRows } = await pool.query(
    "select id, raw_value from public.measurements where organization_id = $1 and event_id = $2",
    [organizationId, measurementFirst.data.event_id],
  );
  assert.equal(manualMeasurementRows.length, 1, "Manual measurement retry must not duplicate the measurement row.");
  assert.equal(Number(manualMeasurementRows[0].raw_value), 24.5);

  const manualOperationId = randomUUID();
  const manualObservedAt = new Date().toISOString();
  const manualEvent = {
    organization_id: organizationId,
    event_type: "observation_recorded",
    occurred_at: manualObservedAt,
    actor_user_id: userId,
    culture_id: cultureId,
    plant_culture_id: null,
    environment_id: null,
    location_id: null,
    batch_id: null,
    payload: { source: "cultureops-manual-e2e" },
  };
  const manualObservation = {
    organization_id: organizationId,
    variable_code: "cfu",
    value_text: "Manual offline-safe observation E2E",
    observed_at: manualObservedAt,
    culture_id: cultureId,
    plant_culture_id: null,
    metadata: { source: "cultureops-manual-e2e" },
  };
  const manualArgs = {
    p_operation_id: manualOperationId,
    p_event: manualEvent,
    p_observation: manualObservation,
  };

  const manualFirst = await userClient.rpc("record_manual_observation_idempotent", manualArgs);
  assert.ifError(manualFirst.error);
  assert.equal(manualFirst.data?.status, "inserted",
    "First manual write must create a receipt and observation.");
  const manualDuplicate = await userClient.rpc("record_manual_observation_idempotent", manualArgs);
  assert.ifError(manualDuplicate.error);
  assert.equal(manualDuplicate.data?.status, "duplicate",
    "Retrying a manual write with the same operation ID and payload must be idempotent.");
  assert.equal(manualDuplicate.data.event_id, manualFirst.data.event_id,
    "Manual duplicate must return the original event ID.");

  const changedManualArgs = structuredClone(manualArgs);
  changedManualArgs.p_observation.value_text = "Changed manual payload with the same operation ID";
  const manualMismatch = await userClient.rpc("record_manual_observation_idempotent", changedManualArgs);
  assert.ok(manualMismatch.error, "Reusing a manual operation ID with changed data must fail.");
  assert.match(manualMismatch.error.message, /manual_write_operation_id_payload_mismatch/,
    "Changed manual payload must fail with the explicit idempotency mismatch.");

  const { rows: manualReceipts } = await pool.query(
    "select event_id from private.manual_write_receipts where organization_id = $1 and actor_user_id = $2 and operation_id = $3",
    [organizationId, userId, manualOperationId],
  );
  assert.equal(manualReceipts.length, 1, "Exactly one private manual-write receipt must exist.");
  assert.equal(manualReceipts[0].event_id, manualFirst.data.event_id);
  const { rows: manualEvents } = await pool.query(
    "select id from public.events where organization_id = $1 and id = $2 and event_type = 'observation_recorded'",
    [organizationId, manualFirst.data.event_id],
  );
  assert.equal(manualEvents.length, 1, "Manual retry must not duplicate the traceability event.");
  const { rows: manualObservations } = await pool.query(
    "select id, value_text from public.observations where organization_id = $1 and event_id = $2",
    [organizationId, manualFirst.data.event_id],
  );
  assert.equal(manualObservations.length, 1, "Manual retry must not duplicate the observation row.");
  assert.equal(manualObservations[0].value_text, manualObservation.value_text);

  console.log("PASS: real local Supabase Auth session -> BAL-JSON Edge Function -> atomic database write.");
  console.log("PASS: first-party manual observation -> idempotent RPC -> duplicate retry -> changed-payload rejection.");
  console.log("PASS: unauthenticated rejection, first insert, idempotent retry, payload-mismatch rejection, and traceability persistence.");
} finally {
  try { await pool.query("delete from public.organizations where id = $1", [organizationId]); } catch {}
  if (userId) {
    try { await admin.auth.admin.deleteUser(userId); } catch {}
  }
  await pool.end();
}
