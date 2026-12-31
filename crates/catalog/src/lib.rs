#![forbid(unsafe_code)]

pub mod db;
pub mod migrations;
pub mod repo;
pub mod repo_impl;

pub use db::CatalogDb;
pub use repo::{
    CatalogRepository, FormatInfo, ScanError, ScanStats, ScannedTrack, TrackDetail, TrackFilter,
    TrackSummary,
};
