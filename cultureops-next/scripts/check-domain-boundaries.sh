#!/usr/bin/env bash
set -euo pipefail

check_domain_crate() {
  local crate="$1"
  local forbidden_manifest="$2"
  local forbidden_source="$3"
  local manifest="$crate/Cargo.toml"
  local source_dir="$crate/src"

  if [[ ! -f "$manifest" || ! -d "$source_dir" ]]; then
    echo "Domain crate is missing its manifest or source directory: $crate" >&2
    return 1
  fi

  if grep -nE "$forbidden_manifest" "$manifest"; then
    echo "Forbidden dependency found in $manifest." >&2
    return 1
  fi

  if grep -R -nE "$forbidden_source" "$source_dir" --include='*.rs'; then
    echo "Forbidden dependency found in $source_dir." >&2
    return 1
  fi
}

# The kernel is neutral: it may not depend on any domain or infrastructure.
check_domain_crate "crates/cultureops-kernel" \
  'cultureops-core|cultureops-application|cultureops-application-adapters|cultureops-mycology|cultureops-laboratory|cultureops-green-tech|cultureops-storage|cultureops-backend|reqwest|sqlx|tokio|supabase' \
  'cultureops_core|cultureops_application|cultureops_application_adapters|cultureops_mycology|cultureops_laboratory|cultureops_green_tech|cultureops_storage|cultureops_backend|reqwest|sqlx|tokio|supabase|wasm_bindgen|web_sys'

# The application layer may depend on neutral kernel contracts, but never on domain
# crates or infrastructure. Concrete resolution adapters are composed outside domains.
check_domain_crate "crates/cultureops-application" \
  'cultureops-core|cultureops-application-adapters|cultureops-mycology|cultureops-laboratory|cultureops-green-tech|cultureops-storage|cultureops-backend|reqwest|sqlx|tokio|supabase' \
  'cultureops_core|cultureops_application_adapters|cultureops_mycology|cultureops_laboratory|cultureops_green_tech|cultureops_storage|cultureops_backend|reqwest|sqlx|tokio|supabase|wasm_bindgen|web_sys'

# Bounded contexts cannot depend on the application, adapters, or each other.
check_domain_crate "crates/cultureops-mycology" \
  'cultureops-core|cultureops-application|cultureops-application-adapters|cultureops-laboratory|cultureops-green-tech|cultureops-storage|cultureops-backend|reqwest|sqlx|tokio|supabase' \
  'cultureops_core|cultureops_application|cultureops_application_adapters|cultureops_laboratory|cultureops_green_tech|cultureops_storage|cultureops_backend|reqwest|sqlx|tokio|supabase|wasm_bindgen|web_sys'

check_domain_crate "crates/cultureops-green-tech" \
  'cultureops-core|cultureops-application|cultureops-application-adapters|cultureops-mycology|cultureops-laboratory|cultureops-storage|cultureops-backend|reqwest|sqlx|tokio|supabase' \
  'cultureops_core|cultureops_application|cultureops_application_adapters|cultureops_mycology|cultureops_laboratory|cultureops_storage|cultureops_backend|reqwest|sqlx|tokio|supabase|wasm_bindgen|web_sys'

# Laboratory owns physical operations and numerical evidence. It may use only
# neutral kernel contracts, never biological or environmental domain models.
check_domain_crate "crates/cultureops-laboratory" \
  'cultureops-core|cultureops-application|cultureops-application-adapters|cultureops-mycology|cultureops-green-tech|cultureops-storage|cultureops-backend|reqwest|sqlx|tokio|supabase' \
  'cultureops_core|cultureops_application|cultureops_application_adapters|cultureops_mycology|cultureops_green_tech|cultureops_storage|cultureops_backend|reqwest|sqlx|tokio|supabase|wasm_bindgen|web_sys'

# Application adapters may depend on Application contracts and domain owners, but
# must not pull infrastructure, transports, runtimes or provider SDKs inward.
if grep -nE 'cultureops-storage|cultureops-backend|reqwest|sqlx|tokio|supabase|wasm-bindgen|web-sys' crates/cultureops-application-adapters/Cargo.toml; then
  echo "Infrastructure dependency found in application adapters." >&2
  exit 1
fi
if grep -R -nE 'cultureops_storage|cultureops_backend|reqwest|sqlx|tokio|supabase|wasm_bindgen|web_sys' crates/cultureops-application-adapters/src --include='*.rs'; then
  echo "Infrastructure import found in application adapters." >&2
  exit 1
fi

echo "Kernel, Application, bounded-context and Application-adapter dependency boundaries are intact."
