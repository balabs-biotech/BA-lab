//! Infrastructure adapters for existing Supabase Edge Functions.

mod nasa_power_edge_function;

pub use nasa_power_edge_function::{
    NasaPowerEdgeFunctionClient, NasaPowerEdgeFunctionError, NasaPowerRefreshReceipt,
    SupabaseEdgeFunctionTransport,
};

#[cfg(not(target_arch = "wasm32"))]
pub use nasa_power_edge_function::UreqSupabaseEdgeFunctionTransport;
