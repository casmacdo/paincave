//! Shared in-memory D1 (`rusqlite`), R2, mock HTTP, and Better-Auth test harness for `paincave-worker`.

#![allow(dead_code)]

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;

use async_trait::async_trait;
use chrono::{DateTime, Duration, Utc};
use rusqlite::{Connection, types::Value as SqliteValue, types::ValueRef};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use paincave_worker::auth::{
    adopt_default_owner_rows, ensure_athlete_profile, resolve_auth_secret,
    sign_session_cookie_value,
};
use paincave_worker::handle_request;
use paincave_worker::runtime::{
    AppRequest, AppResponse, DbMeta, HttpMethod, HttpRequestOut, HttpResponseOut, R2PutMeta,
    Runtime, SqlRow, SqlVal, format_iso_utc, now_iso_utc, pct_encode,
};

type HttpMockFn = Box<dyn FnMut(&HttpRequestOut) -> HttpResponseOut>;

pub const TEST_SESSION_SECRET: &str = "test-session-signing-secret-0123456789abcdef";
pub const TEST_BRIDGE_TOKEN: &str = "test-bridge-device-token-0123456789abcdef";
pub const TEST_MCP_TOKEN: &str = "test-mcp-bearer-token-0123456789abcdef";

/// In-memory single-threaded Cloudflare Workers test runtime backed by SQLite `:memory:`.
pub struct TestRuntime {
    db: RefCell<Connection>,
    r2: RefCell<HashMap<String, Vec<u8>>>,
    env: RefCell<HashMap<String, String>>,
    now: RefCell<DateTime<Utc>>,
    http_mock: RefCell<Option<HttpMockFn>>,
    pending_bg: Rc<Cell<usize>>,
}

impl TestRuntime {
    /// Construct a fresh test database with migrations `0001..0006` applied and test env defaults.
    pub fn new() -> Result<Rc<Self>, String> {
        let conn = Connection::open_in_memory().map_err(|e| format!("open_in_memory: {e}"))?;
        conn.execute_batch("PRAGMA foreign_keys = ON;")
            .map_err(|e| format!("pragma: {e}"))?;
        for (idx, sql) in [
            ("0001", include_str!("../../migrations/0001_initial.sql")),
            ("0002", include_str!("../../migrations/0002_mcp_oauth.sql")),
            ("0003", include_str!("../../migrations/0003_routes.sql")),
            (
                "0004",
                include_str!("../../migrations/0004_better_auth.sql"),
            ),
            (
                "0005",
                include_str!("../../migrations/0005_multi_user_health.sql"),
            ),
            (
                "0006",
                include_str!("../../migrations/0006_query_performance_indexes.sql"),
            ),
            (
                "0007",
                include_str!("../../migrations/0007_routes_default_and_loop.sql"),
            ),
            (
                "0008",
                include_str!("../../migrations/0008_audit_hardening.sql"),
            ),
            (
                "0009",
                include_str!("../../migrations/0009_drop_redundant_indexes.sql"),
            ),
        ] {
            conn.execute_batch(sql)
                .map_err(|e| format!("migration {idx} failed: {e}"))?;
        }

        let mut env = HashMap::new();
        env.insert("APP_ENV".to_owned(), "development".to_owned());
        env.insert("BUILD_SHA".to_owned(), "dev".to_owned());
        env.insert(
            "SESSION_SIGNING_SECRET".to_owned(),
            TEST_SESSION_SECRET.to_owned(),
        );
        env.insert(
            "BETTER_AUTH_SECRET".to_owned(),
            TEST_SESSION_SECRET.to_owned(),
        );
        env.insert(
            "BRIDGE_DEVICE_TOKEN".to_owned(),
            TEST_BRIDGE_TOKEN.to_owned(),
        );
        env.insert("MCP_BEARER_TOKEN".to_owned(), TEST_MCP_TOKEN.to_owned());
        env.insert(
            "GOOGLE_CLIENT_ID".to_owned(),
            "google-test-client-id".to_owned(),
        );
        env.insert(
            "GOOGLE_CLIENT_SECRET".to_owned(),
            "google-test-client-secret".to_owned(),
        );
        env.insert("STRAVA_CLIENT_ID".to_owned(), "strava-test-id".to_owned());
        env.insert(
            "STRAVA_CLIENT_SECRET".to_owned(),
            "strava-test-secret".to_owned(),
        );

        Ok(Rc::new(Self {
            db: RefCell::new(conn),
            r2: RefCell::new(HashMap::new()),
            env: RefCell::new(env),
            now: RefCell::new(Utc::now()),
            http_mock: RefCell::new(None),
            pending_bg: Rc::new(Cell::new(0)),
        }))
    }

    pub fn set_env(&self, key: &str, val: Option<&str>) {
        let mut map = self.env.borrow_mut();
        match val {
            Some(v) => {
                map.insert(key.to_owned(), v.to_owned());
            }
            None => {
                map.remove(key);
            }
        }
    }

    pub fn set_now(&self, dt: DateTime<Utc>) {
        *self.now.borrow_mut() = dt;
    }

    pub fn set_http_mock<F>(&self, handler: F)
    where
        F: FnMut(&HttpRequestOut) -> HttpResponseOut + 'static,
    {
        *self.http_mock.borrow_mut() = Some(Box::new(handler));
    }

    pub fn clear_http_mock(&self) {
        *self.http_mock.borrow_mut() = None;
    }

    pub fn r2_has(&self, key: &str) -> bool {
        self.r2.borrow().contains_key(key)
    }

    pub fn r2_get_raw(&self, key: &str) -> Option<Vec<u8>> {
        self.r2.borrow().get(key).cloned()
    }

    pub async fn flush_background(&self) {
        for _ in 0..100 {
            if self.pending_bg.get() == 0 {
                break;
            }
            tokio::task::yield_now().await;
        }
        tokio::task::yield_now().await;
    }

    pub async fn fetch(self: &Rc<Self>, req: AppRequest) -> AppResponse {
        let rt_dyn: Rc<dyn Runtime> = Rc::clone(self) as Rc<dyn Runtime>;
        handle_request(rt_dyn, req).await
    }

    pub async fn req(
        self: &Rc<Self>,
        method: HttpMethod,
        url: &str,
        headers: Vec<(&str, &str)>,
        body: Vec<u8>,
    ) -> AppResponse {
        let app_req = AppRequest {
            method,
            url: url.to_owned(),
            headers: headers
                .into_iter()
                .map(|(k, v)| (k.to_owned(), v.to_owned()))
                .collect(),
            body,
        };
        self.fetch(app_req).await
    }

    pub async fn json_req<B: Serialize>(
        self: &Rc<Self>,
        method: HttpMethod,
        url: &str,
        headers: Vec<(&str, &str)>,
        payload: &B,
    ) -> AppResponse {
        let body = serde_json::to_vec(payload).unwrap_or_default();
        let mut all_hdrs: Vec<(String, String)> = headers
            .into_iter()
            .map(|(k, v)| (k.to_owned(), v.to_owned()))
            .collect();
        if !all_hdrs
            .iter()
            .any(|(k, _)| k.eq_ignore_ascii_case("content-type"))
        {
            all_hdrs.push(("Content-Type".to_owned(), "application/json".to_owned()));
        }
        self.fetch(AppRequest {
            method,
            url: url.to_owned(),
            headers: all_hdrs,
            body,
        })
        .await
    }
}

fn to_sqlite_val(v: &SqlVal) -> SqliteValue {
    match v {
        SqlVal::Null => SqliteValue::Null,
        SqlVal::Int(i) => SqliteValue::Integer(*i),
        SqlVal::Real(r) => SqliteValue::Real(*r),
        SqlVal::Text(s) => SqliteValue::Text(s.clone()),
        SqlVal::Blob(b) => SqliteValue::Blob(b.clone()),
    }
}

fn value_ref_to_json(v: ValueRef<'_>) -> Value {
    match v {
        ValueRef::Null => Value::Null,
        ValueRef::Integer(i) => serde_json::json!(i),
        ValueRef::Real(f) => serde_json::json!(f),
        ValueRef::Text(b) => Value::String(String::from_utf8_lossy(b).into_owned()),
        ValueRef::Blob(b) => serde_json::json!(b),
    }
}

fn query_rows(conn: &Connection, sql: &str, params: &[SqlVal]) -> Result<Vec<SqlRow>, String> {
    let mut stmt = conn
        .prepare(sql)
        .map_err(|e| format!("SQL prepare error ({sql}): {e}"))?;
    let col_names: Vec<String> = stmt
        .column_names()
        .into_iter()
        .map(ToOwned::to_owned)
        .collect();
    let sqlite_params: Vec<SqliteValue> = params.iter().map(to_sqlite_val).collect();
    let mut rows = stmt
        .query(rusqlite::params_from_iter(sqlite_params.iter()))
        .map_err(|e| format!("SQL query error ({sql}): {e}"))?;

    let mut out = Vec::new();
    while let Some(row) = rows.next().map_err(|e| format!("SQL row error: {e}"))? {
        let mut map = SqlRow::new();
        for (idx, col) in col_names.iter().enumerate() {
            let val_ref = row
                .get_ref(idx)
                .map_err(|e| format!("SQL col {col} read error: {e}"))?;
            map.insert(col.clone(), value_ref_to_json(val_ref));
        }
        out.push(map);
    }
    Ok(out)
}

#[async_trait(?Send)]
impl Runtime for TestRuntime {
    async fn db_all(&self, sql: &str, params: &[SqlVal]) -> Result<Vec<SqlRow>, String> {
        let conn = self.db.borrow();
        query_rows(&conn, sql, params)
    }

    async fn db_first(&self, sql: &str, params: &[SqlVal]) -> Result<Option<SqlRow>, String> {
        let mut rows = self.db_all(sql, params).await?;
        Ok(if rows.is_empty() {
            None
        } else {
            Some(rows.swap_remove(0))
        })
    }

    async fn db_run(&self, sql: &str, params: &[SqlVal]) -> Result<DbMeta, String> {
        let conn = self.db.borrow();
        let sqlite_params: Vec<SqliteValue> = params.iter().map(to_sqlite_val).collect();
        let changes = conn
            .execute(sql, rusqlite::params_from_iter(sqlite_params.iter()))
            .map_err(|e| format!("SQL exec error ({sql}): {e}"))?;
        Ok(DbMeta { changes })
    }

    async fn db_batch(&self, stmts: Vec<(String, Vec<SqlVal>)>) -> Result<(), String> {
        let mut conn = self.db.borrow_mut();
        let tx = conn
            .transaction()
            .map_err(|e| format!("SQL tx start error: {e}"))?;
        for (sql, params) in stmts {
            let sqlite_params: Vec<SqliteValue> = params.iter().map(to_sqlite_val).collect();
            tx.execute(&sql, rusqlite::params_from_iter(sqlite_params.iter()))
                .map_err(|e| format!("SQL batch exec error ({sql}): {e}"))?;
        }
        tx.commit().map_err(|e| format!("SQL tx commit error: {e}"))
    }

    async fn r2_get(&self, key: &str) -> Result<Option<Vec<u8>>, String> {
        Ok(self.r2.borrow().get(key).cloned())
    }

    async fn r2_put(&self, key: &str, bytes: Vec<u8>, _meta: R2PutMeta) -> Result<(), String> {
        self.r2.borrow_mut().insert(key.to_owned(), bytes);
        Ok(())
    }

    async fn r2_delete(&self, key: &str) -> Result<(), String> {
        self.r2.borrow_mut().remove(key);
        Ok(())
    }

    async fn http_fetch(&self, req: HttpRequestOut) -> Result<HttpResponseOut, String> {
        let mut guard = self.http_mock.borrow_mut();
        match guard.as_mut() {
            Some(handler) => Ok(handler(&req)),
            None => Err(format!("Unexpected outbound HTTP fetch to {}", req.url)),
        }
    }

    async fn fetch_asset(&self, _req: &AppRequest) -> Result<AppResponse, String> {
        Ok(AppResponse::html(
            200,
            "<!doctype html><div id='app'></div>",
        ))
    }

    fn env_var(&self, name: &str) -> Option<String> {
        self.env.borrow().get(name).cloned()
    }

    fn now_utc(&self) -> DateTime<Utc> {
        *self.now.borrow()
    }

    fn spawn_background(&self, fut: Pin<Box<dyn Future<Output = ()> + 'static>>) {
        let ctr = Rc::clone(&self.pending_bg);
        ctr.set(ctr.get() + 1);
        tokio::task::spawn_local(async move {
            fut.await;
            ctr.set(ctr.get().saturating_sub(1));
        });
    }

    fn log_json(&self, _level: &str, _message: &str, _fields: Value) {}
}

/// Run an async worker test inside a single-threaded Tokio `LocalSet`.
pub fn run_local<F, Fut, T>(f: F) -> T
where
    F: FnOnce(Rc<TestRuntime>) -> Fut,
    Fut: Future<Output = T>,
{
    let rt = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(r) => r,
        Err(e) => panic!("failed to build tokio test runtime: {e}"),
    };
    let local = tokio::task::LocalSet::new();
    let test_rt = match TestRuntime::new() {
        Ok(t) => t,
        Err(e) => panic!("failed to init TestRuntime: {e}"),
    };
    local.block_on(&rt, f(test_rt))
}

/// Seed a Better Auth user + signed `__Secure-better-auth.session_token` Cookie string.
pub async fn create_test_session(
    rt: &TestRuntime,
    name: &str,
    email: &str,
    is_owner: bool,
    adopt_default: bool,
) -> String {
    let norm_email = email.trim().to_ascii_lowercase();
    let now = now_iso_utc(rt);

    let existing = rt
        .db_first(
            "SELECT id FROM user WHERE lower(email) = ?",
            &[SqlVal::from(norm_email.as_str())],
        )
        .await
        .ok()
        .flatten();

    let user_id = match existing {
        Some(r) => r
            .get("id")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_owned(),
        None => {
            let id = paincave_core::crypto::generate_uuid_v4();
            let _ = rt
                .db_run(
                    "INSERT INTO user (id, name, email, emailVerified, createdAt, updatedAt)
                     VALUES (?, ?, ?, 1, ?, ?)",
                    &[
                        SqlVal::from(id.as_str()),
                        SqlVal::from(name),
                        SqlVal::from(norm_email.as_str()),
                        SqlVal::from(now.as_str()),
                        SqlVal::from(now.as_str()),
                    ],
                )
                .await;
            id
        }
    };

    if adopt_default {
        let _ = adopt_default_owner_rows(rt, &user_id).await;
    }
    let _ = ensure_athlete_profile(rt, &user_id, name, is_owner).await;

    let session_id = paincave_core::crypto::generate_uuid_v4();
    let raw_token = paincave_core::crypto::generate_secure_token_hex(24);
    let expires_at = format_iso_utc(rt.now_utc() + Duration::days(7));

    let _ = rt
        .db_run(
            "INSERT INTO session (id, expiresAt, token, createdAt, updatedAt, userId)
             VALUES (?, ?, ?, ?, ?, ?)",
            &[
                SqlVal::from(session_id),
                SqlVal::from(expires_at),
                SqlVal::from(raw_token.as_str()),
                SqlVal::from(now.as_str()),
                SqlVal::from(now),
                SqlVal::from(user_id),
            ],
        )
        .await;

    let secret = resolve_auth_secret(rt).unwrap_or_else(|| TEST_SESSION_SECRET.to_owned());
    let signed = sign_session_cookie_value(&raw_token, &secret);
    format!("__Secure-better-auth.session_token={}", pct_encode(&signed))
}

/// Seed a raw per-user device token in `user_device_tokens`.
pub async fn mint_device_token(rt: &TestRuntime, user_id: &str, scope: &str, raw_token: &str) {
    let hash = paincave_core::crypto::sha256_hex(raw_token.as_bytes());
    let now = now_iso_utc(rt);
    let _ = rt
        .db_run(
            "INSERT OR REPLACE INTO user_device_tokens (token_hash, user_id, label, scope, created_at)
             VALUES (?, ?, ?, ?, ?)",
            &[
                SqlVal::from(hash),
                SqlVal::from(user_id),
                SqlVal::from(format!("test-{scope}")),
                SqlVal::from(scope),
                SqlVal::from(now),
            ],
        )
        .await;
}

/// Decode `AppResponse` JSON body cleanly without `.unwrap()`.
pub fn resp_json<T: DeserializeOwned>(resp: &AppResponse) -> T {
    match serde_json::from_slice(&resp.body) {
        Ok(v) => v,
        Err(e) => panic!(
            "failed to decode response JSON (status {}): {e}; body={}",
            resp.status,
            String::from_utf8_lossy(&resp.body)
        ),
    }
}

/// Decode `AppResponse` body as `serde_json::Value`.
pub fn resp_val(resp: &AppResponse) -> Value {
    resp_json(resp)
}

/// Decode `AppResponse` body as UTF-8 string.
pub fn resp_text(resp: &AppResponse) -> String {
    String::from_utf8_lossy(&resp.body).into_owned()
}

/// Helper to execute a `/mcp` JSON-RPC call in tests.
pub async fn mcp_call(rt: &Rc<TestRuntime>, token: &str, tool_name: &str, args: Value) -> Value {
    let resp = rt
        .json_req(
            HttpMethod::Post,
            "https://paincave.test/mcp",
            vec![("Authorization", &format!("Bearer {token}"))],
            &serde_json::json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "tools/call",
                "params": {
                    "name": tool_name,
                    "arguments": args,
                }
            }),
        )
        .await;
    assert_eq!(resp.status, 200, "mcp status failed: {}", resp_text(&resp));
    let val = resp_val(&resp);
    assert!(val.get("error").is_none(), "unexpected RPC error: {val}");
    val["result"].clone()
}
