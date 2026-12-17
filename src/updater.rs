//! Background GitHub Releases version checking and Windows binary self-replacement.

/// Current application version from `Cargo.toml`.
#[allow(dead_code)]
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Status of the background update check.
#[allow(dead_code)]
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum UpdateStatus {
    #[default]
    Idle,
    Checking,
    UpToDate,
    Available {
        version: String,
        release_url: String,
    },
    Failed(String),
}
