//! Typed MCP tool errors: caller mistakes stay informative, internal failures are sanitized.

use std::fmt;

use serde_json::json;

use crate::runtime::Runtime;

/// Failure returned by an MCP tool handler.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ToolError {
    /// Bad or missing arguments; the message is safe and useful for the caller.
    InvalidInput(String),
    /// Referenced entity does not exist for this user; the message is safe to expose.
    NotFound(String),
    /// D1/R2/serialization failure; details are logged server-side and never sent to clients.
    Internal(String),
}

/// Prefixes of failures raised by the storage/network runtime layer.
const RUNTIME_ERROR_PREFIXES: [&str; 10] = [
    "D1 ",
    "R2 ",
    "SQL ",
    "Fetch",
    "Request build",
    "Header error",
    "Workout missing after insert",
    "Workout missing after update",
    "Athlete profile missing after initialization",
    "Serialize",
];

impl ToolError {
    pub fn invalid(msg: impl Into<String>) -> Self {
        Self::InvalidInput(msg.into())
    }

    pub fn not_found(msg: impl Into<String>) -> Self {
        Self::NotFound(msg.into())
    }

    /// Classify a service-layer `String` error that mixes validation failures with storage failures.
    pub fn from_service(msg: String) -> Self {
        if RUNTIME_ERROR_PREFIXES.iter().any(|p| msg.starts_with(p)) {
            Self::Internal(msg)
        } else {
            Self::InvalidInput(msg)
        }
    }

    /// Message returned to the MCP client.
    pub fn client_message(&self) -> String {
        match self {
            Self::InvalidInput(m) | Self::NotFound(m) => m.clone(),
            Self::Internal(_) => "Internal error while processing the request".to_owned(),
        }
    }

    /// Raw server-side detail, present only for internal failures.
    pub fn internal_detail(&self) -> Option<&str> {
        match self {
            Self::Internal(m) => Some(m),
            _ => None,
        }
    }

    /// Log internal failure details server-side; no-op for caller errors.
    pub fn log(&self, rt: &dyn Runtime, tool: &str) {
        if let Some(detail) = self.internal_detail() {
            rt.log_json(
                "error",
                "mcp tool internal error",
                json!({ "tool": tool, "error": detail }),
            );
        }
    }
}

impl fmt::Display for ToolError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidInput(m) | Self::NotFound(m) | Self::Internal(m) => f.write_str(m),
        }
    }
}

/// Bare `String` errors come from the storage layer (`?` on runtime/service calls), so they are internal.
impl From<String> for ToolError {
    fn from(msg: String) -> Self {
        Self::Internal(msg)
    }
}

impl From<crate::services::ServiceError> for ToolError {
    fn from(err: crate::services::ServiceError) -> Self {
        match err {
            crate::services::ServiceError::Validation(m)
            | crate::services::ServiceError::Conflict(m) => Self::InvalidInput(m),
            crate::services::ServiceError::NotFound(m) => Self::NotFound(m),
            crate::services::ServiceError::RateLimited(m)
            | crate::services::ServiceError::Upstream(m)
            | crate::services::ServiceError::Internal(m) => Self::Internal(m),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn internal_errors_are_sanitized() {
        let err = ToolError::from("D1 query error: no such table: secrets".to_owned());
        assert_eq!(
            err.internal_detail(),
            Some("D1 query error: no such table: secrets")
        );
        assert!(!err.client_message().contains("D1"));
    }

    #[test]
    fn caller_errors_stay_informative() {
        assert_eq!(
            ToolError::not_found("Workout not found: w1").client_message(),
            "Workout not found: w1"
        );
        assert!(ToolError::invalid("bad").internal_detail().is_none());
    }

    #[test]
    fn service_errors_are_classified_by_origin() {
        assert!(matches!(
            ToolError::from_service("D1 run error: boom".to_owned()),
            ToolError::Internal(_)
        ));
        assert!(matches!(
            ToolError::from_service("Workout violates physiological guardrails: x".to_owned()),
            ToolError::InvalidInput(_)
        ));
    }
}
