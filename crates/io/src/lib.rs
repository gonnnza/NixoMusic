#![forbid(unsafe_code)]

pub mod config;
pub mod local_metadata;
#[cfg(feature = "playback")]
pub mod playback;
pub mod scanner;

pub use config::Config;
pub use local_metadata::LocalFileMetadataProvider;
pub use scanner::{discover_audio, is_supported_audio};
