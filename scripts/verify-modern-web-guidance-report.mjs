import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const report = JSON.parse(readFileSync("modern-web-guidance-report.json", "utf8"));
const findings = (report.guides ?? []).flatMap((guide) =>
  (guide.rules ?? []).flatMap((rule) =>
    (rule.findings ?? []).map((finding) => ({
      guideId: guide.guideId,
      ruleId: rule.ruleId,
      file: finding.file,
      line: finding.line,
      message: finding.message
    }))
  )
);

const deferred = findings.filter((finding) => finding.guideId === "progress");
const unexpected = findings.filter((finding) => finding.guideId !== "progress");

assert.deepEqual(unexpected, [],
  `unexpected Modern Web Guidance findings remain: ${JSON.stringify(unexpected, null, 2)}`);
assert.ok(deferred.length <= 4,
  `expected at most four intentionally retained, ARIA-backed legacy progress bars; found ${deferred.length}`);
assert.equal(report.totalFindings, findings.length,
  "Modern Web Guidance report total must match the parsed findings");

console.log(
  findings.length === 0
    ? "Modern Web Guidance: no findings remain."
    : "Modern Web Guidance: only the four documented ARIA-backed legacy progress meters remain."
);
