use nixomusic_catalog::{CatalogRepository, TrackDetail};
use nixomusic_core::DomainError;

pub fn get_track_info(
    catalog: &dyn CatalogRepository,
    id_or_path: &str,
) -> Result<Option<TrackDetail>, DomainError> {
    catalog.get_track(id_or_path)
}
