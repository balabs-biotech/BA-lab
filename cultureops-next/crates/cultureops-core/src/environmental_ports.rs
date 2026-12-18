//! Application-facing read port for Green Tech environmental evidence.

use crate::{ApplicationContext, ApplicationTransaction};
use cultureops_green_tech::{EnvironmentalContextQuery, ExternalEnvironmentalObservation};

/// Reads cached provider observations for one authorized location and period.
///
/// Implementations must scope access to the supplied verified context and
/// organization. Returned records retain provider provenance and quality;
/// callers must not reinterpret them as manual measurements or IoT readings.
pub trait EnvironmentalContextReadPort<T: ApplicationTransaction> {
    type Error;

    fn list_observations(
        &self,
        transaction: &mut T,
        context: &ApplicationContext,
        query: &EnvironmentalContextQuery,
    ) -> Result<Vec<ExternalEnvironmentalObservation>, Self::Error>;
}
