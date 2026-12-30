//! TendKit's per-user files: the data directory, the latest-version cache, the
//! window size, and app settings.

pub mod app_data;
mod app_settings;
pub mod cleanup;
pub mod disk;
mod fs_util;
pub mod latest_cache;
pub mod packages;
pub mod paths;
pub mod window_size;

pub use app_settings::AppSettings;
pub use latest_cache::LatestVersionCache;
pub use window_size::WindowSize;
