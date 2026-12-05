#!/usr/bin/env bash
set -euo pipefail

check_domain_crate() {
  local crate="$1"
  local manifest="$crate/Cargo.toml"
  local source_dir="$crate/src"

  if [[ ! -f "$manifest" || ! -d "$source_dir" ]]; then
    echo "Domain crate is missing its manifest or source directory: $crate" >&2
    return 1
  fi

  # Domain crates must not depend on application, persistence, transport or
  # another bounded context. Provider calls belong in external adapters.
  local forbidden_manifest='cultureops-core|cultureops-application|cultureops-mycology|cultureops-laboratory|cultureops-storage|cultureops-backend|cultureops-green-tech|reqwest|sqlx|tokio|supabase'
  if [[ "$crate" == "crates/cultureops-green-tech" ]]; then
    forbidden_manifest='cultureops-core|cultureops-application|cultureops-mycology|cultureops-laboratory|cultureops-storage|cultureops-backend|reqwest|sqlx|tokio|supabase'
  fi
  if grep -nE "$forbidden_manifest" "$manifest"; then
    echo "Forbidden dependency found in $manifest." >&2
    return 1
  fi

  local forbidden_source='cultureops_core|cultureops_application|cultureops_mycology|cultureops_laboratory|cultureops_storage|cultureops_backend|cultureops_green_tech|reqwest|sqlx|tokio|supabase|wasm_bindgen|web_sys'
  if [[ "$crate" == "crates/cultureops-green-tech" ]]; then
    forbidden_source='cultureops_core|cultureops_application|cultureops_mycology|cultureops_laboratory|cultureops_storage|cultureops_backend|reqwest|sqlx|tokio|supabase|wasm_bindgen|web_sys'
  fi
  if grep -R -nE "$forbidden_source" "$source_dir" --include='*.rs'; then
    echo "Forbidden dependency found in $source_dir." >&2
    return 1
  fi
}

check_domain_crate "crates/cultureops-kernel"
check_domain_crate "crates/cultureops-green-tech"

echo "Kernel and Green Tech dependency boundaries are intact."
