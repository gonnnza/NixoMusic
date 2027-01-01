#![forbid(unsafe_code)]

pub mod config;
#[cfg(feature = "downloads")]
pub mod downloads;
#[cfg(feature = "innertube")]
pub mod innertube;
pub mod local_metadata;
#[cfg(feature = "online-metadata")]
pub mod online_metadata;
#[cfg(feature = "playback")]
pub mod playback;
#[cfg(feature = "plugins")]
pub mod plugins;
pub mod scanner;
#[cfg(any(feature = "playback", feature = "downloads"))]
mod youtube_audio;
#[cfg(feature = "ytdlp")]
pub mod ytdlp;

pub use config::Config;
pub use local_metadata::LocalFileMetadataProvider;
pub use scanner::{discover_audio, is_supported_audio};
