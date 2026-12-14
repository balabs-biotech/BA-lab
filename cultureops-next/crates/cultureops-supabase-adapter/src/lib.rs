//! Infrastructure adapters for existing Supabase Edge Functions.

mod environmental_observation_reader;
mod nasa_power_edge_function;

pub use nasa_power_edge_function::{
    NasaPowerEdgeFunctionClient, NasaPowerEdgeFunctionError, NasaPowerRefreshReceipt,
    SupabaseEdgeFunctionTransport,
};

#[cfg(not(target_arch = "wasm32"))]
pub use nasa_power_edge_function::UreqSupabaseEdgeFunctionTransport;

pub use environmental_observation_reader::{
    SupabaseEnvironmentalObservationReader, SupabaseEnvironmentalObservationRow,
    SupabaseEnvironmentalReadError,
};

/// Injectable authenticated PostgREST GET boundary.
pub trait SupabaseRestTransport {
    type Error: std::fmt::Display;

    fn get_json(
        &self,
        url: &str,
        publishable_key: &str,
        access_token: &str,
    ) -> Result<(u16, String), Self::Error>;
}
