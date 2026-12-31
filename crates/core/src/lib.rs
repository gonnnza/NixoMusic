#![forbid(unsafe_code)]

pub mod identity;
pub mod model;
pub mod normalize;
pub mod ports;
pub mod queue;

pub use model::{AudioProperties, DomainError, MissingTag, TrackMetadata};
pub use normalize::{clean_tag, normalize_text};
pub use ports::{AudioProvider, MetadataProvider, TrackSource};
