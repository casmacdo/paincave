//! Environment-agnostic Worker runtime abstraction (`wasm32` D1/R2/Fetch vs native `rusqlite` tests).

use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;

use async_trait::async_trait;
use chrono::{DateTime, Duration, NaiveDate, Utc};
use chrono_tz::Tz;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};
use url::Url;

/// HTTP request method supported by the router and outbound `Fetch`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HttpMethod {
    Get,
    Post,
    Put,
    Patch,
    Delete,
    Options,
    Head,
    Other,
}

impl HttpMethod {
    /// Parse an HTTP method string case-insensitively.
    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_uppercase().as_str() {
            "GET" => Some(Self::Get),
            "POST" => Some(Self::Post),
            "PUT" => Some(Self::Put),
            "PATCH" => Some(Self::Patch),
            "DELETE" => Some(Self::Delete),
            "OPTIONS" => Some(Self::Options),
            "HEAD" => Some(Self::Head),
            _ => None,
        }
    }

    /// Canonical uppercase HTTP method name.
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Get => "GET",
            Self::Post => "POST",
            Self::Put => "PUT",
            Self::Patch => "PATCH",
            Self::Delete => "DELETE",
            Self::Options => "OPTIONS",
            Self::Head => "HEAD",
            Self::Other => "OTHER",
        }
    }
}

/// Environment-agnostic incoming HTTP request.
#[derive(Debug, Clone)]
pub struct AppRequest {
    pub method: HttpMethod,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl AppRequest {
    /// Construct a simple request (useful in tests and internal subrequests).
    pub fn new(method: HttpMethod, url: impl Into<String>) -> Self {
        Self {
            method,
            url: url.into(),
            headers: Vec::new(),
            body: Vec::new(),
        }
    }

    /// Return the parsed URL if valid.
    pub fn parsed_url(&self) -> Option<Url> {
        Url::parse(&self.url).ok()
    }

    /// Request path without query string (e.g. `"/api/health"`).
    pub fn path(&self) -> String {
        self.parsed_url()
            .map(|u| u.path().to_owned())
            .unwrap_or_else(|| "/".to_owned())
    }

    /// Request scheme+host origin (e.g. `"https://paincave.test"`).
    pub fn origin(&self) -> String {
        self.parsed_url()
            .map(|u| {
                let scheme = u.scheme();
                let host = u.host_str().unwrap_or("localhost");
                match u.port() {
                    Some(port) => format!("{scheme}://{host}:{port}"),
                    None => format!("{scheme}://{host}"),
                }
            })
            .unwrap_or_else(|| "https://paincave.test".to_owned())
    }

    /// Case-insensitive lookup of the first matching header value.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    /// Lookup a query string parameter by key.
    pub fn query_param(&self, key: &str) -> Option<String> {
        let u = self.parsed_url()?;
        u.query_pairs()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.into_owned())
    }

    /// Lookup a cookie value by exact cookie name from `Cookie` headers.
    pub fn cookie(&self, cookie_name: &str) -> Option<String> {
        for (k, v) in &self.headers {
            if !k.eq_ignore_ascii_case("cookie") {
                continue;
            }
            for part in v.split(';') {
                let trimmed = part.trim();
                if let Some((name, val)) = trimmed.split_once('=')
                    && name.trim() == cookie_name
                {
                    return Some(val.trim().to_owned());
                }
            }
        }
        None
    }

    /// Decode the body as UTF-8 text.
    pub fn text(&self) -> Result<String, String> {
        String::from_utf8(self.body.clone()).map_err(|e| format!("Invalid UTF-8 request body: {e}"))
    }

    /// Decode the body as JSON into `T`.
    pub fn json<T: DeserializeOwned>(&self) -> Result<T, String> {
        serde_json::from_slice(&self.body).map_err(|e| format!("Invalid JSON: {e}"))
    }

    /// Parse an `application/x-www-form-urlencoded` body into key-value pairs.
    pub fn form_urlencoded(&self) -> HashMap<String, String> {
        let mut map = HashMap::new();
        for (k, v) in url::form_urlencoded::parse(&self.body) {
            map.insert(k.into_owned(), v.into_owned());
        }
        map
    }
}

/// Environment-agnostic HTTP response supporting multi-value headers (e.g. `Set-Cookie`).
#[derive(Debug, Clone)]
pub struct AppResponse {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl AppResponse {
    /// Build a JSON response from any `Serialize` payload.
    pub fn json<T: Serialize>(status: u16, value: &T) -> Self {
        match serde_json::to_vec(value) {
            Ok(bytes) => Self {
                status,
                headers: vec![(
                    "Content-Type".to_owned(),
                    "application/json; charset=utf-8".to_owned(),
                )],
                body: bytes,
            },
            Err(_) => Self::error(500, "Failed to serialize response JSON"),
        }
    }

    /// Build a JSON `{ "error": message }` error response.
    pub fn error(status: u16, message: impl Into<String>) -> Self {
        let msg = message.into();
        let bytes = serde_json::to_vec(&serde_json::json!({ "error": msg }))
            .unwrap_or_else(|_| b"{\"error\":\"Internal server error\"}".to_vec());
        Self {
            status,
            headers: vec![(
                "Content-Type".to_owned(),
                "application/json; charset=utf-8".to_owned(),
            )],
            body: bytes,
        }
    }

    /// Build a UTF-8 plain text response.
    pub fn text(status: u16, text: impl Into<String>) -> Self {
        Self {
            status,
            headers: vec![(
                "Content-Type".to_owned(),
                "text/plain; charset=utf-8".to_owned(),
            )],
            body: text.into().into_bytes(),
        }
    }

    /// Build an HTML response.
    pub fn html(status: u16, html: impl Into<String>) -> Self {
        Self {
            status,
            headers: vec![(
                "Content-Type".to_owned(),
                "text/html; charset=utf-8".to_owned(),
            )],
            body: html.into().into_bytes(),
        }
    }

    /// Build an arbitrary binary response with explicit `Content-Type`.
    pub fn bytes(status: u16, content_type: impl Into<String>, body: Vec<u8>) -> Self {
        Self {
            status,
            headers: vec![("Content-Type".to_owned(), content_type.into())],
            body,
        }
    }

    /// Build an empty response (e.g. HTTP 202 or 204).
    pub fn empty(status: u16) -> Self {
        Self {
            status,
            headers: Vec::new(),
            body: Vec::new(),
        }
    }

    /// Build a 302 Found redirect response.
    pub fn redirect(location: impl Into<String>) -> Self {
        Self {
            status: 302,
            headers: vec![("Location".to_owned(), location.into())],
            body: Vec::new(),
        }
    }

    /// Replace any header matching `name` (case-insensitively) and set the new value.
    pub fn set_header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        let name_str = name.into();
        self.headers
            .retain(|(k, _)| !k.eq_ignore_ascii_case(&name_str));
        self.headers.push((name_str, value.into()));
        self
    }

    /// Append a header without removing existing headers with the same name (required for `Set-Cookie`).
    pub fn append_header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.headers.push((name.into(), value.into()));
        self
    }

    /// Case-insensitive lookup of the first matching header value.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    /// Return all headers matching `name` (case-insensitively).
    pub fn header_all(&self, name: &str) -> Vec<&str> {
        self.headers
            .iter()
            .filter(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
            .collect()
    }
}

/// Bind parameter passed to SQL statements (`D1` on wasm32, `rusqlite` in native tests).
#[derive(Debug, Clone, PartialEq)]
pub enum SqlVal {
    Null,
    Int(i64),
    Real(f64),
    Text(String),
    Blob(Vec<u8>),
}

impl From<&str> for SqlVal {
    fn from(value: &str) -> Self {
        Self::Text(value.to_owned())
    }
}

impl From<String> for SqlVal {
    fn from(value: String) -> Self {
        Self::Text(value)
    }
}

impl From<i64> for SqlVal {
    fn from(value: i64) -> Self {
        Self::Int(value)
    }
}

impl From<i32> for SqlVal {
    fn from(value: i32) -> Self {
        Self::Int(i64::from(value))
    }
}

impl From<u32> for SqlVal {
    fn from(value: u32) -> Self {
        Self::Int(i64::from(value))
    }
}

impl From<usize> for SqlVal {
    fn from(value: usize) -> Self {
        Self::Int(i64::try_from(value).unwrap_or(i64::MAX))
    }
}

impl From<f64> for SqlVal {
    fn from(value: f64) -> Self {
        if value.is_finite() {
            Self::Real(value)
        } else {
            Self::Null
        }
    }
}

impl From<bool> for SqlVal {
    fn from(value: bool) -> Self {
        Self::Int(i64::from(value))
    }
}

impl<T: Into<SqlVal>> From<Option<T>> for SqlVal {
    fn from(value: Option<T>) -> Self {
        match value {
            Some(v) => v.into(),
            None => Self::Null,
        }
    }
}

/// Generic JSON-keyed SQL result row (identical across D1 and `rusqlite`).
pub type SqlRow = Map<String, Value>;

/// Write metadata returned by `db_run`.
#[derive(Debug, Clone, Copy, Default)]
pub struct DbMeta {
    pub changes: usize,
}

/// R2 object metadata attached to `r2_put`.
#[derive(Debug, Clone, Default)]
pub struct R2PutMeta {
    pub content_type: Option<String>,
    pub custom: Vec<(String, String)>,
}

/// Outbound HTTP request descriptor for Strava, Google OAuth, and Garmin APIs.
#[derive(Debug, Clone)]
pub struct HttpRequestOut {
    pub method: HttpMethod,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Option<Vec<u8>>,
}

/// Outbound HTTP response captured from `http_fetch`.
#[derive(Debug, Clone)]
pub struct HttpResponseOut {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl HttpResponseOut {
    /// Whether status is 2xx.
    pub fn is_ok(&self) -> bool {
        (200..300).contains(&self.status)
    }

    /// Lookup first matching header case-insensitively.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    /// Decode response body as UTF-8 string.
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }

    /// Decode response body as JSON.
    pub fn json<T: DeserializeOwned>(&self) -> Result<T, String> {
        serde_json::from_slice(&self.body).map_err(|e| format!("Invalid JSON response: {e}"))
    }
}

/// Unified async Worker runtime trait implemented by `CfRuntime` (`wasm32`) and `TestRuntime`.
#[async_trait(?Send)]
pub trait Runtime {
    /// Execute a SQL query returning all matched rows.
    async fn db_all(&self, sql: &str, params: &[SqlVal]) -> Result<Vec<SqlRow>, String>;

    /// Execute a SQL query returning the first row if any.
    async fn db_first(&self, sql: &str, params: &[SqlVal]) -> Result<Option<SqlRow>, String>;

    /// Execute a mutating SQL statement (`INSERT`/`UPDATE`/`DELETE`) returning changed row count.
    async fn db_run(&self, sql: &str, params: &[SqlVal]) -> Result<DbMeta, String>;

    /// Execute a sequence of SQL statements in a batch.
    async fn db_batch(&self, stmts: Vec<(String, Vec<SqlVal>)>) -> Result<(), String>;

    /// Fetch raw object bytes from R2 (`None` when missing).
    async fn r2_get(&self, key: &str) -> Result<Option<Vec<u8>>, String>;

    /// Store raw object bytes into R2 with content-type and custom metadata.
    async fn r2_put(&self, key: &str, bytes: Vec<u8>, meta: R2PutMeta) -> Result<(), String>;

    /// Delete an object from R2.
    async fn r2_delete(&self, key: &str) -> Result<(), String>;

    /// Issue an outbound HTTP request (Strava, Google OAuth, Garmin Personal API).
    async fn http_fetch(&self, req: HttpRequestOut) -> Result<HttpResponseOut, String>;

    /// Forward a non-API/MCP/OAuth request to Cloudflare Static Assets SPA fallback.
    async fn fetch_asset(&self, req: &AppRequest) -> Result<AppResponse, String>;

    /// Read a Worker plaintext `var` or `secret` (`None` when unset or blank-missing).
    fn env_var(&self, name: &str) -> Option<String>;

    /// Current UTC timestamp (real clock on Workers, controllable clock in tests).
    fn now_utc(&self) -> DateTime<Utc>;

    /// Schedule background async work (`ctx.wait_until` in Workers, `spawn_local` in tests).
    fn spawn_background(&self, fut: Pin<Box<dyn Future<Output = ()> + 'static>>);

    /// Emit structured JSON log line.
    fn log_json(&self, level: &str, message: &str, fields: Value);
}

// ---------------------------------------------------------------------------
// Tolerant JSON/SQLite row extractors (D1 returns float numbers / ints uniformly)
// ---------------------------------------------------------------------------

/// Extract an optional UTF-8 string column (`None` if null or non-string).
pub fn row_opt_str(row: &SqlRow, key: &str) -> Option<String> {
    match row.get(key) {
        Some(Value::String(s)) => Some(s.clone()),
        Some(Value::Number(n)) => Some(n.to_string()),
        _ => None,
    }
}

/// Extract a string column with `""` default.
pub fn row_str(row: &SqlRow, key: &str) -> String {
    row_opt_str(row, key).unwrap_or_default()
}

/// Extract an optional integer column (`i64`), accepting integer or integral float values.
pub fn row_opt_i64(row: &SqlRow, key: &str) -> Option<i64> {
    match row.get(key) {
        Some(Value::Number(n)) => {
            if let Some(i) = n.as_i64() {
                Some(i)
            } else {
                n.as_f64().map(|f| f.round() as i64)
            }
        }
        Some(Value::String(s)) => s.trim().parse::<i64>().ok(),
        Some(Value::Bool(b)) => Some(i64::from(*b)),
        _ => None,
    }
}

/// Extract an `i64` column with `0` default.
pub fn row_i64(row: &SqlRow, key: &str) -> i64 {
    row_opt_i64(row, key).unwrap_or(0)
}

/// Extract an optional float column (`f64`).
pub fn row_opt_f64(row: &SqlRow, key: &str) -> Option<f64> {
    match row.get(key) {
        Some(Value::Number(n)) => n.as_f64().filter(|f| f.is_finite()),
        Some(Value::String(s)) => s.trim().parse::<f64>().ok().filter(|f| f.is_finite()),
        Some(Value::Bool(b)) => Some(if *b { 1.0 } else { 0.0 }),
        _ => None,
    }
}

/// Extract an `f64` column with `0.0` default.
pub fn row_f64(row: &SqlRow, key: &str) -> f64 {
    row_opt_f64(row, key).unwrap_or(0.0)
}

/// Extract a SQLite boolean (`1` / `true`).
pub fn row_bool(row: &SqlRow, key: &str) -> bool {
    match row.get(key) {
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_i64().unwrap_or(0) != 0,
        _ => false,
    }
}

// ---------------------------------------------------------------------------
// Date, UTC, URL, and environment helpers
// ---------------------------------------------------------------------------

/// Format a `DateTime<Utc>` as RFC-3339 seconds precision (`YYYY-MM-DDTHH:MM:SSZ`).
pub fn format_iso_utc(dt: DateTime<Utc>) -> String {
    dt.format("%Y-%m-%dT%H:%M:%SZ").to_string()
}

/// Format `now_utc` as `YYYY-MM-DD`.
pub fn today_utc_day(rt: &dyn Runtime) -> String {
    rt.now_utc().format("%Y-%m-%d").to_string()
}

/// Normalize fixed abbreviations and validate IANA timezone names.
pub fn normalize_timezone_name(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return None;
    }
    let mapped = match trimmed.to_ascii_uppercase().as_str() {
        "EST" | "EDT" => "America/Toronto",
        "CST" | "CDT" => "America/Chicago",
        "MST" | "MDT" => "America/Denver",
        "PST" | "PDT" => "America/Los_Angeles",
        "AKST" | "AKDT" => "America/Anchorage",
        "HST" => "Pacific/Honolulu",
        "NST" | "NDT" => "America/St_Johns",
        "GMT" | "UTC" => "UTC",
        _ => trimmed,
    };
    mapped.parse::<Tz>().ok().map(|tz| tz.to_string())
}

/// Resolve the athlete-local date for a validated IANA timezone.
pub fn local_day(rt: &dyn Runtime, timezone: &str) -> String {
    let timezone = normalize_timezone_name(timezone).unwrap_or_else(|| "UTC".to_owned());
    match timezone.parse::<Tz>() {
        Ok(tz) => rt
            .now_utc()
            .with_timezone(&tz)
            .format("%Y-%m-%d")
            .to_string(),
        Err(_) => today_utc_day(rt),
    }
}

/// Format `now_utc` as RFC-3339 UTC timestamp string.
pub fn now_iso_utc(rt: &dyn Runtime) -> String {
    format_iso_utc(rt.now_utc())
}

/// Current UNIX timestamp in whole seconds.
pub fn now_unix_s(rt: &dyn Runtime) -> i64 {
    rt.now_utc().timestamp()
}

/// Shift an ISO date (`YYYY-MM-DD`) by `delta_days` days.
pub fn shift_day(day: &str, delta_days: i64) -> Option<String> {
    let parsed = NaiveDate::parse_from_str(day, "%Y-%m-%d").ok()?;
    let shifted = parsed.checked_add_signed(Duration::days(delta_days))?;
    Some(shifted.format("%Y-%m-%d").to_string())
}

/// Validate strict `YYYY-MM-DD` calendar date.
pub fn is_valid_day(day: &str) -> bool {
    paincave_core::protocol::is_valid_iso_day(day)
        && NaiveDate::parse_from_str(day, "%Y-%m-%d").is_ok()
}

/// Weekday short key (`"mon"`..`"sun"`) for an ISO `YYYY-MM-DD` date.
pub fn weekday_short_key(day: &str) -> Option<&'static str> {
    use chrono::Datelike;
    let parsed = NaiveDate::parse_from_str(day, "%Y-%m-%d").ok()?;
    Some(match parsed.weekday() {
        chrono::Weekday::Mon => "mon",
        chrono::Weekday::Tue => "tue",
        chrono::Weekday::Wed => "wed",
        chrono::Weekday::Thu => "thu",
        chrono::Weekday::Fri => "fri",
        chrono::Weekday::Sat => "sat",
        chrono::Weekday::Sun => "sun",
    })
}

/// Inclusive UTC Monday..Sunday week range `(monday, sunday)` for any `YYYY-MM-DD` date.
pub fn iso_week_bounds(day: &str) -> Option<(String, String)> {
    use chrono::Datelike;
    let parsed = NaiveDate::parse_from_str(day, "%Y-%m-%d").ok()?;
    let offset_from_mon = i64::from(parsed.weekday().num_days_from_monday());
    let monday = parsed.checked_sub_signed(Duration::days(offset_from_mon))?;
    let sunday = monday.checked_add_signed(Duration::days(6))?;
    Some((
        monday.format("%Y-%m-%d").to_string(),
        sunday.format("%Y-%m-%d").to_string(),
    ))
}

/// Percent-encode a query parameter component.
pub fn pct_encode(s: &str) -> String {
    url::form_urlencoded::byte_serialize(s.as_bytes()).collect()
}

/// Percent-decode a URL path segment or cookie value without altering literal `+`.
pub fn pct_decode(s: &str) -> String {
    percent_decode_raw(s)
}

fn percent_decode_raw(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Ok(hex_str) = std::str::from_utf8(&bytes[i + 1..i + 3])
            && let Ok(val) = u8::from_str_radix(hex_str, 16)
        {
            out.push(val);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Helper to return a non-empty trimmed environment variable.
pub fn env_non_empty(rt: &dyn Runtime, key: &str) -> Option<String> {
    rt.env_var(key)
        .map(|v| v.trim().to_owned())
        .filter(|v| !v.is_empty())
}

/// Decode a JSON string column gracefully into `T` or fallback.
pub fn parse_json_or<T: DeserializeOwned>(raw: Option<&str>, fallback: T) -> T {
    raw.and_then(|s| serde_json::from_str::<T>(s).ok())
        .unwrap_or(fallback)
}

/// Resolve `PUBLIC_APP_URL` if configured (failing with `Err` if malformed), else request origin.
pub fn resolve_public_origin(rt: &dyn Runtime, req: &AppRequest) -> Result<String, String> {
    if let Some(configured) = env_non_empty(rt, "PUBLIC_APP_URL") {
        let parsed = Url::parse(&configured)
            .map_err(|_| "PUBLIC_APP_URL is malformed; expected a valid http(s) URL".to_owned())?;
        if parsed.scheme() != "http" && parsed.scheme() != "https" {
            return Err("PUBLIC_APP_URL must use http or https".to_owned());
        }
        let host = parsed
            .host_str()
            .ok_or_else(|| "PUBLIC_APP_URL is missing a host".to_owned())?;
        return Ok(match parsed.port() {
            Some(port) => format!("{}://{host}:{port}", parsed.scheme()),
            None => format!("{}://{host}", parsed.scheme()),
        });
    }
    Ok(req.origin())
}
