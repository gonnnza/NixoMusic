use nixomusic_catalog::{CatalogRepository, TrackFilter, TrackSummary};
use nixomusic_core::DomainError;

pub fn list_tracks(
    catalog: &dyn CatalogRepository,
    filter: &TrackFilter,
) -> Result<Vec<TrackSummary>, DomainError> {
    catalog.list_tracks(filter)
}
