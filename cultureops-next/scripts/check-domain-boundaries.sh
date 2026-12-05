#!/usr/bin/env bash
set -euo pipefail

crate="crates/cultureops-green-tech"
manifest="$crate/Cargo.toml"
source_dir="$crate/src"

if [[ ! -f "$manifest" || ! -d "$source_dir" ]]; then
  echo "Green Tech crate is missing its manifest or source directory." >&2
  exit 1
fi

# Domain crates must not depend on application, persistence, transport or
# another bounded context. Provider calls belong in external adapters.
forbidden_manifest='cultureops-core|cultureops-application|cultureops-mycology|cultureops-laboratory|cultureops-storage|cultureops-backend|reqwest|sqlx|tokio|supabase'
if grep -nE "$forbidden_manifest" "$manifest"; then
  echo "Forbidden dependency found in cultureops-green-tech/Cargo.toml." >&2
  exit 1
fi

forbidden_source='cultureops_core|cultureops_application|cultureops_mycology|cultureops_laboratory|cultureops_storage|cultureops_backend|reqwest|sqlx|tokio|supabase|wasm_bindgen|web_sys'
if grep -R -nE "$forbidden_source" "$source_dir" --include='*.rs'; then
  echo "Green Tech domain source imports an application, infrastructure, or foreign-domain dependency." >&2
  exit 1
fi

echo "Green Tech dependency boundaries are intact."
