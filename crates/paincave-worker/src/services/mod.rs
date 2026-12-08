//! Domain services for PainCave Worker (D1 queries, R2 object lifecycle, and external APIs).

use std::fmt;

use crate::runtime::AppResponse;

pub mod fitness_service;
pub mod garmin_client;
pub mod garmin_sync;
pub mod pmc_store;
pub mod rides_service;
pub mod strava_client;
pub mod workouts_service;

/// Typed service-layer error separating caller/upstream errors from internal D1/R2/crypto failures.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ServiceError {
    Validation(String),
    Conflict(String),
    NotFound(String),
    RateLimited(String),
    Upstream(String),
    Internal(String),
}

impl ServiceError {
    /// Corresponding HTTP status code.
    pub fn status_code(&self) -> u16 {
        match self {
            Self::Validation(_) => 400,
            Self::NotFound(_) => 404,
            Self::Conflict(_) => 409,
            Self::RateLimited(_) => 429,
            Self::Upstream(_) => 502,
            Self::Internal(_) => 500,
        }
    }

    /// Safe message suitable for returning to clients (never leaks internal details).
    pub fn public_message(&self) -> &str {
        match self {
            Self::Validation(m)
            | Self::Conflict(m)
            | Self::NotFound(m)
            | Self::RateLimited(m)
            | Self::Upstream(m) => m,
            Self::Internal(_) => "Internal server error",
        }
    }

    /// Raw detail string for server-side logging.
    pub fn detail(&self) -> &str {
        match self {
            Self::Validation(m)
            | Self::Conflict(m)
            | Self::NotFound(m)
            | Self::RateLimited(m)
            | Self::Upstream(m)
            | Self::Internal(m) => m,
        }
    }

    /// Convert into an `AppResponse` (`500` details are logged & sanitized by `lib.rs`).
    pub fn into_response(self) -> AppResponse {
        AppResponse::error(self.status_code(), self.detail())
    }
}

impl fmt::Display for ServiceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.detail())
    }
}
