import test from "node:test";
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";

const read = (path) => readFile(new URL(path, import.meta.url), "utf8");
const admin = await read("../functions/passport-admin/index.ts");
const publicFn = await read("../functions/public-passport/index.ts");
const frontend = await read("../../product-passport/admin/src/App.tsx");
const publicPage = await read("../../product-passport/passport.js");
const config = await read("../config.toml");
const workflow = await read("../migrations/20261123120000_product_passport_workflow_rpcs.sql");
const qrRecoveryMigration = await read("../migrations/20261202100000_recover_draft_passport_qr.sql");
const alertApprovalMigration = await read("../migrations/20261203090000_enforce_alert_independent_approval.sql");
const qualityReleaseMigration = await read("../migrations/20261203110000_enforce_quality_release_and_passport_revocation.sql");
const schemaReconstruction = await read("./product_passport_schema_reconstruction.test.sql");
const snapshotSourceGuardMigration = await read("../migrations/20261203130000_guard_published_passport_source_mutation.sql");
const alertSnapshotRefreshMigration = await read("../migrations/20261203140000_refresh_passports_on_alert_publication.sql");
const releasedQualityOwnershipMigration = await read("../migrations/20261203150000_protect_released_quality_check_ownership.sql");
const cultureOpsLinkMigration = await read("../migrations/20261202090000_link_product_lots_to_cultureops.sql");

test("admin Edge Function verifies the Supabase user and resolves roles server-side", () => {
  assert.match(admin, /\/auth\/v1\/user/);
  assert.match(admin, /SUPABASE_SERVICE_ROLE_KEY/);
  assert.match(admin, /user_roles/);
  assert.match(admin, /revoked_at/);
  assert.match(admin, /hasRole\(/);
  assert.match(admin, /organization_members/);
  assert.match(admin, /status: "eq\.released"/);
  assert.match(admin, /organization:organizations\(code,name\)/);
  assert.match(admin, /const canReadQualityData = hasRole\("principal_admin", "administrator", "quality", "approver"\)/);
  assert.match(admin, /incidents\.map\(\(incident: Record<string, unknown>\)/);
  assert.match(admin, /root_cause: null,[\s\S]*?corrective_actions: null/);
  assert.match(admin, /const canReadQualityData = hasRole\("principal_admin", "administrator", "quality", "approver"\)/);
  assert.match(admin, /quality_checks\.map\(\(check: Record<string, unknown>\) => \(\{ \.\.\.check, internal_notes: null \}\)\)/);
  assert.match(admin, /documents\.filter\(\(document: Record<string, unknown>\) => document\.classification !== "quality"\)/);
  assert.match(admin, /internal_description: null,[\s\S]*?root_cause: null,[\s\S]*?corrective_actions: null/);
  assert.match(admin, /classification === "quality" && !hasRole\("principal_admin", "administrator", "quality", "approver"\)/);
  assert.match(admin, /select: "storage_path,original_filename,archived_at,classification"/);

  assert.match(frontend, /batch\.organization\?\.code/);
  assert.match(admin, /p_source_batch_id: sourceBatchId/);
  assert.match(admin, /p_publish_source_traceability: body\.publish_source_traceability === true/);
  assert.match(frontend, /batch => `\$\{batch\.organization_id\}:\$\{batch\.id\}` === lot\.source_batch_key/);
  assert.match(frontend, /value=\{batch\.organization_id \+ ':' \+ batch\.id\}/);
  assert.match(frontend, /const lotFields = \{[\s\S]*internal_notes: lot\.internal_notes/);
  assert.doesNotMatch(frontend.slice(frontend.indexOf("const createLot"), frontend.indexOf("const createQr")), /\.\.\.lot\b/);
  assert.match(frontend, /sourceBatchForLot/);
  assert.match(frontend, /Traçabilité QR activée/);
  assert.match(frontend, /Lien interne uniquement/);
  assert.match(config, /\[functions\.passport-admin\]\s*\nverify_jwt\s*=\s*true/);
});

test("public Edge Function accepts only opaque tokens and published passports", () => {
  assert.match(publicFn, /token\.length < 32/);
  assert.match(publicFn, /sha256Hex\(token\)/);
  assert.match(publicFn, /status: "eq\.published"/);
  assert.match(publicFn, /passport_versions/);
  assert.match(publicFn, /select: "snapshot"/);
  assert.match(publicFn, /return json\(\{ passport: snapshot \}\)/);
  assert.match(frontend, /source_batch_id/);
  assert.match(frontend, /publish_source_traceability/);
  assert.match(publicPage, /traceability-facts/);
  assert.doesNotMatch(publicFn, /select: "[^"]*(internal_notes|storage_path|uploaded_by|actor_id)/);
  assert.match(config, /\[functions\.public-passport\]\s*\nverify_jwt\s*=\s*false/);
});

test("empty workspace exploration reuses the real admin shell and blocks writes", () => {
  assert.match(frontend, /workspace\\) === 'empty'/);
  assert.match(frontend, /const EMPTY_WORKSPACE_DATA: Data = \\{/);
  assert.match(frontend, /if \\(structureMode\\) \\{\\s*setData\\(EMPTY_WORKSPACE_DATA\\);\\s*setBoot\\(false\\);\\s*return;/);
  assert.match(frontend, /if \\(structureMode\\) \\{\\s*setNotice\\([\\s\\S]*?return;/);
  assert.doesNotMatch(frontend, /import Demo|route === 'demo'|#\\/demo/);
});

test("service-role credentials are not shipped to either browser surface", () => {
  assert.doesNotMatch(frontend, /SUPABASE_SERVICE_ROLE_KEY|service_role/i);
  assert.doesNotMatch(publicPage, /SUPABASE_SERVICE_ROLE_KEY|service_role/i);
});

test("admin function requires bearer authentication and role authorization for writes", () => {
  assert.match(admin, /authorization\.startsWith\("Bearer "\)/);
  assert.match(admin, /authResponse\.ok/);
  assert.match(admin, /if \(action === "publish"\)[\s\S]*?activeRoles\.some[\s\S]*?\["approver", "administrator", "principal_admin"\]/);
  assert.match(admin, /if \(action === "create_draft"\)[\s\S]*?activeRoles\.some/);
});

test("new lots can only be created for active product references", () => {
  const migration = "20261202090000_link_product_lots_to_cultureops.sql";
  return read("../migrations/" + migration).then(sql => {
    assert.match(sql, /p\.lifecycle_status\s*=\s*'active'/);
    assert.match(sql, /product_not_active_or_not_found/);
    assert.match(frontend, /products\.filter\(p => p\.lifecycle_status === 'active'\)/);
  });
});


test("both lot RPC signatures reject inactive products", () => {
  assert.match(workflow, /create_lot_with_audit\(p_product_id uuid,[\s\S]*?product_not_active_or_not_found/);
});

test("quality checks must be reviewed by a different operator at database level", () => {
  assert.match(workflow, /checked_by\s*<>\s*p_actor_id/);
});


test("public alerts require approval by someone other than the preparer", () => {
  assert.match(alertApprovalMigration, /prepared_by IS DISTINCT FROM p_actor_id/);
  assert.match(alertApprovalMigration, /independent_alert_approval_required/);
  assert.match(alertApprovalMigration, /REVOKE ALL ON FUNCTION public\.approve_alert_with_audit\(uuid,uuid\) FROM PUBLIC, anon, authenticated/);
  assert.match(alertApprovalMigration, /GRANT EXECUTE ON FUNCTION public\.approve_alert_with_audit\(uuid,uuid\) TO service_role/);
  assert.match(admin, /action === "approve_alert" \|\| action === "publish_alert"/);
});

test("draft and revoked passports can rotate QR tokens, but published passports cannot", () => {
  assert.match(qrRecoveryMigration, /v_previous_status NOT IN \('draft','revoked'\)/);
  assert.match(qrRecoveryMigration, /SET qr_token_hash=p_qr_token_hash,[\s\S]*?status='draft'/);
  assert.match(qrRecoveryMigration, /FROM PUBLIC, anon, authenticated/);
  assert.match(qrRecoveryMigration, /TO service_role/);
  assert.match(frontend, /p\.status === 'draft' \|\| p\.status === 'revoked'/);
  assert.match(frontend, /Régénérer le QR/);
});


test("lot release and passport publication require current independently reviewed passing checks", () => {
  assert.match(qualityReleaseMigration, /FOR UPDATE/);
  assert.match(qualityReleaseMigration, /quality_checks_not_fully_passed_and_reviewed/);
  assert.match(qualityReleaseMigration, /CREATE OR REPLACE FUNCTION public\.enforce_lot_quality_release\(\)[\s\S]*?DISTINCT ON \(check_type\)/);
  assert.match(qualityReleaseMigration, /DISTINCT ON \(check_type\)/);
  assert.match(qualityReleaseMigration, /latest\.result\s*<>\s*'pass'/);
  assert.match(qualityReleaseMigration, /latest\.reviewed_by IS NULL/);
  assert.match(qualityReleaseMigration, /latest\.reviewed_at IS NULL/);
  assert.match(qualityReleaseMigration, /SELECT count\(\*\) INTO v_checks[\s\S]*?DISTINCT ON \(check_type\)/);
  assert.match(qualityReleaseMigration, /FOR SHARE/);
  assert.match(qualityReleaseMigration, /record_quality_check_with_audit/);
  assert.match(qualityReleaseMigration, /clock_timestamp\(\)/);
  assert.match(qualityReleaseMigration, /max\(checked_at\) \+ interval '1 microsecond'/);
  assert.match(qualityReleaseMigration, /checked_at,checked_by,internal_notes/);
  assert.match(qualityReleaseMigration, /REVOKE ALL ON FUNCTION public\.release_lot_with_audit\(uuid,uuid\) FROM PUBLIC,anon,authenticated/);
  assert.match(qualityReleaseMigration, /GRANT EXECUTE ON FUNCTION public\.release_lot_with_audit\(uuid,uuid\) TO service_role/);
});

test("leaving released status automatically revokes the published QR passport", () => {
  assert.match(qualityReleaseMigration, /v_lot\.status='released' AND p_new_status='under_surveillance'/);
  assert.match(qualityReleaseMigration, /SET status='revoked',revoked_by=p_actor_id,revoked_at=pg_catalog\.now\(\)/);
  assert.match(qualityReleaseMigration, /'passport_revoked',v_revoked_passport_id IS NOT NULL/);
  assert.match(qualityReleaseMigration, /'passport\.revoked'/);
  assert.match(qualityReleaseMigration, /Lock the lot before the passport/);
});


test("published QR source fields cannot drift before explicit revocation", () => {
  assert.match(snapshotSourceGuardMigration, /published_passport_source_immutable/);
  assert.ok(snapshotSourceGuardMigration.includes("old.name_fr is not distinct from new.name_fr"));
  assert.ok(snapshotSourceGuardMigration.includes("old.public_description_fr is not distinct from new.public_description_fr"));
  assert.ok(snapshotSourceGuardMigration.includes("old.lot_code is not distinct from new.lot_code"));
  assert.ok(snapshotSourceGuardMigration.includes("old.expires_on is not distinct from new.expires_on"));
  assert.ok(snapshotSourceGuardMigration.includes("old.source_batch_id is not distinct from new.source_batch_id"));
  assert.match(snapshotSourceGuardMigration, /lots_published_passport_source_guard/);
  assert.match(snapshotSourceGuardMigration, /products_published_passport_source_guard/);
  assert.match(snapshotSourceGuardMigration, /product_categories_published_passport_source_guard/);
});


test("released quality checks cannot be moved to another lot", () => {
  assert.match(releasedQualityOwnershipMigration, /WHERE id = OLD\.lot_id/);
  assert.match(releasedQualityOwnershipMigration, /WHERE id = NEW\.lot_id/);
  assert.match(releasedQualityOwnershipMigration, /quality_check_change_after_release/);
  assert.match(schemaReconstruction, /Quality check was moved away from its released source lot/);
  assert.match(schemaReconstruction, /Quality check was moved into a released target lot/);
});


test("publishing a scoped alert creates a fresh immutable version for existing QR passports", () => {
  assert.match(alertSnapshotRefreshMigration, /status = 'approved'/);
  assert.match(alertSnapshotRefreshMigration, /status = 'published'/);
  assert.match(alertSnapshotRefreshMigration, /public\.publish_passport_with_audit\(v_passport\.id, p_actor_id\)/);
  assert.match(alertSnapshotRefreshMigration, /refreshed_passports/);
  assert.match(alertSnapshotRefreshMigration, /scope_type = 'lot'/);
  assert.match(alertSnapshotRefreshMigration, /scope_type = 'product'/);
  assert.match(alertSnapshotRefreshMigration, /scope_type = 'family'/);
  assert.ok(alertSnapshotRefreshMigration.toLowerCase().includes("grant execute on function public.publish_alert_with_audit(uuid,uuid) to service_role"));
});


test("SQL reconstruction loads every hardening migration and covers published QR consistency", () => {
  for (const migration of [
    "20261203090000_enforce_alert_independent_approval.sql",
    "20261203110000_enforce_quality_release_and_passport_revocation.sql",
    "20261203120000_align_quality_release_trigger_with_current_checks.sql",
    "20261203130000_guard_published_passport_source_mutation.sql",
    "20261203140000_refresh_passports_on_alert_publication.sql",
    "20261203150000_protect_released_quality_check_ownership.sql",
  ]) {
    assert.ok(schemaReconstruction.includes(migration), `SQL reconstruction is missing ${migration}`);
  }
  assert.match(schemaReconstruction, /Publishing a related alert must refresh the immutable QR version/);
  assert.match(cultureOpsLinkMigration, /passport_snapshot_is_safe/);
  assert.match(schemaReconstruction, /Product- and family-scoped alerts must refresh every matching published passport too/);
  assert.match(schemaReconstruction, /Alerte produit fixture/);
  assert.match(schemaReconstruction, /Alerte famille fixture/);
  assert.match(schemaReconstruction, /current version is %/);
  assert.match(schemaReconstruction, /Published lot source data unexpectedly changed/);
  assert.match(schemaReconstruction, /Expected corrected passport version %/);
  assert.match(schemaReconstruction, /Published alert missing from refreshed QR snapshot/);
});
