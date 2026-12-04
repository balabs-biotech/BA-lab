import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";

const read = (path) => readFile(new URL(path, import.meta.url), "utf8");

const [
  app,
  bootstrap,
  controller,
  useCase,
  ports,
  domainOrganization,
  domainUser,
  client,
  runtime,
] = await Promise.all([
  read("../cultureops-next/src/app/App.tsx"),
  read("../cultureops-next/src/main.tsx"),
  read("../cultureops-next/src/application/auth/auth-session-controller.ts"),
  read("../cultureops-next/src/application/auth/establish-organization-context.ts"),
  read("../cultureops-next/src/application/ports/authentication.ts"),
  read("../cultureops-next/src/domain/auth/organization.ts"),
  read("../cultureops-next/src/domain/auth/user.ts"),
  read("../cultureops-next/src/infrastructure/supabase/client.ts"),
  read("../cultureops-next/src/app/bootstrap/create-runtime.ts"),
]);

assert.doesNotMatch(
  app,
  /@supabase\/supabase-js|\.from\s*\(|\.rpc\s*\(|functions\.invoke\s*\(/,
  "React presentation must not access Supabase tables, RPCs, or Edge Functions directly.",
);
assert.doesNotMatch(
  controller + useCase + ports + domainOrganization + domainUser,
  /\b(document|window)\s*\.|querySelector(All)?\s*\(/,
  "Application and domain layers must remain independent of the browser DOM.",
);
assert.doesNotMatch(
  controller + useCase + ports + domainOrganization + domainUser,
  /@supabase\/supabase-js|createClient\s*\(/,
  "Application and domain layers must not depend on Supabase infrastructure.",
);
assert.match(client, /createClient<Database>\(/, "There must be a single database-typed Supabase client.");
assert.match(runtime, /new SupabaseAuthenticationAdapter\(client\)/);
assert.match(runtime, /new AuthSessionController\(adapter, adapter\)/);
assert.match(bootstrap, /createCultureOpsRuntime\(import\.meta\.env\)/);

assert.match(
  controller,
  /onAuthStateChange\(\(change\) => \{\s*this\.receiveAuthStateChange\(change\);/,
  "The Supabase auth listener must remain a synchronous callback.",
);
assert.doesNotMatch(
  controller,
  /onAuthStateChange\(\s*async/,
  "The Supabase auth listener must not be async.",
);
assert.match(
  controller,
  /setTimeout\(\(\) => \{\s*void this\.establishContext\(operationRevision\);\s*\},\s*0\)/,
  "Network work must be deferred until after the Supabase auth callback returns.",
);

console.log("CultureOps Next architecture: presentation, application, domain and Supabase boundaries verified.");
