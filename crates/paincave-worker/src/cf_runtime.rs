//! Cloudflare Workers (`wasm32-unknown-unknown`) `Runtime` implementation and entrypoint.

use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use futures_util::StreamExt;
use serde_json::Value;
use worker::wasm_bindgen::JsValue;
use worker::{
    Context, D1Database, Data, Env, Fetch, Headers, HttpMetadata, Method, Request, RequestInit,
    Response, ScheduleContext, ScheduledEvent, console_error, console_log, console_warn, event,
    js_sys,
};

use crate::runtime::{
    AppRequest, AppResponse, DbMeta, HttpMethod, HttpRequestOut, HttpResponseOut, R2PutMeta,
    Runtime, SqlRow, SqlVal, now_iso_utc, now_unix_s,
};
use crate::services::garmin_sync::sync_all_connected_garmin_users;
use crate::services::strava_client::retry_pending_strava_uploads;
use crate::{handle_request, is_dynamic_worker_path, max_body_bytes_for_path};

enum CfContextHandle {
    Fetch(Context),
    Scheduled(ScheduleContext),
}

/// Cloudflare Workers binding wrapper implementing `Runtime`.
pub struct CfRuntime {
    env: Env,
    ctx: CfContextHandle,
}

impl CfRuntime {
    fn db(&self) -> Result<D1Database, String> {
        self.env
            .d1("DB")
            .map_err(|e| format!("D1 binding error: {e}"))
    }

    fn bucket(&self) -> Result<worker::Bucket, String> {
        self.env
            .bucket("RIDES_BUCKET")
            .map_err(|e| format!("R2 binding error: {e}"))
    }
}

async fn read_bounded_request_body(req: &mut Request, max_body: usize) -> Result<Vec<u8>, String> {
    let mut stream = req
        .stream()
        .map_err(|e| format!("Failed to read request body stream: {e}"))?;
    let mut body = Vec::with_capacity(max_body.min(64 * 1024));
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|e| format!("Failed to read request body chunk: {e}"))?;
        if body.len().saturating_add(chunk.len()) > max_body {
            return Err("Payload too large".to_owned());
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

async fn garbage_collect_expired_auth_rows(rt: &dyn Runtime) -> Result<(), String> {
    let now_s = now_unix_s(rt);
    let old_s = now_s.saturating_sub(7 * 24 * 3600);
    let now_iso = now_iso_utc(rt);
    rt.db_batch(vec![
        (
            "DELETE FROM session WHERE expiresAt < ?".to_owned(),
            vec![SqlVal::from(now_iso.as_str())],
        ),
        (
            "DELETE FROM verification WHERE expiresAt < ?".to_owned(),
            vec![SqlVal::from(now_iso.as_str())],
        ),
        (
            "DELETE FROM oauth_states WHERE expires_at < ?".to_owned(),
            vec![SqlVal::from(old_s)],
        ),
        (
            "DELETE FROM mcp_oauth_codes WHERE expires_at < ?".to_owned(),
            vec![SqlVal::from(now_s)],
        ),
        (
            "DELETE FROM mcp_oauth_tokens
             WHERE refresh_expires_at < ? OR (revoked != 0 AND expires_at < ?)"
                .to_owned(),
            vec![SqlVal::from(old_s), SqlVal::from(old_s)],
        ),
    ])
    .await
}

fn sql_vals_to_js(params: &[SqlVal]) -> Vec<JsValue> {
    params
        .iter()
        .map(|p| match p {
            SqlVal::Null => JsValue::NULL,
            // Bind integers as f64 because D1 rejects JS BigInt (`i64` -> `BigInt`).
            SqlVal::Int(n) => JsValue::from_f64(*n as f64),
            SqlVal::Real(v) => JsValue::from_f64(*v),
            SqlVal::Text(s) => JsValue::from_str(s),
            SqlVal::Blob(b) => js_sys::Uint8Array::from(b.as_slice()).into(),
        })
        .collect()
}

fn to_worker_method(m: HttpMethod) -> Method {
    match m {
        HttpMethod::Get | HttpMethod::Other => Method::Get,
        HttpMethod::Post => Method::Post,
        HttpMethod::Put => Method::Put,
        HttpMethod::Patch => Method::Patch,
        HttpMethod::Delete => Method::Delete,
        HttpMethod::Options => Method::Options,
        HttpMethod::Head => Method::Head,
    }
}

fn from_worker_method(m: Method) -> HttpMethod {
    match m {
        Method::Get => HttpMethod::Get,
        Method::Post => HttpMethod::Post,
        Method::Put => HttpMethod::Put,
        Method::Patch => HttpMethod::Patch,
        Method::Delete => HttpMethod::Delete,
        Method::Options => HttpMethod::Options,
        Method::Head => HttpMethod::Head,
        _ => HttpMethod::Other,
    }
}

#[async_trait(?Send)]
impl Runtime for CfRuntime {
    async fn db_all(&self, sql: &str, params: &[SqlVal]) -> Result<Vec<SqlRow>, String> {
        let db = self.db()?;
        let bound = sql_vals_to_js(params);
        let stmt = db
            .prepare(sql)
            .bind(&bound)
            .map_err(|e| format!("D1 bind error: {e}"))?;
        let res = stmt
            .all()
            .await
            .map_err(|e| format!("D1 query error: {e}"))?;
        res.results::<SqlRow>()
            .map_err(|e| format!("D1 decode error: {e}"))
    }

    async fn db_first(&self, sql: &str, params: &[SqlVal]) -> Result<Option<SqlRow>, String> {
        let db = self.db()?;
        let bound = sql_vals_to_js(params);
        let stmt = db
            .prepare(sql)
            .bind(&bound)
            .map_err(|e| format!("D1 bind error: {e}"))?;
        stmt.first::<SqlRow>(None)
            .await
            .map_err(|e| format!("D1 query error: {e}"))
    }

    async fn db_run(&self, sql: &str, params: &[SqlVal]) -> Result<DbMeta, String> {
        let db = self.db()?;
        let bound = sql_vals_to_js(params);
        let stmt = db
            .prepare(sql)
            .bind(&bound)
            .map_err(|e| format!("D1 bind error: {e}"))?;
        let res = stmt.run().await.map_err(|e| format!("D1 run error: {e}"))?;
        let changes = res
            .meta()
            .ok()
            .flatten()
            .and_then(|m| m.changes)
            .unwrap_or(0);
        Ok(DbMeta { changes })
    }

    async fn db_batch(&self, stmts: Vec<(String, Vec<SqlVal>)>) -> Result<(), String> {
        if stmts.is_empty() {
            return Ok(());
        }
        let db = self.db()?;
        let mut prepared = Vec::with_capacity(stmts.len());
        for (sql, params) in stmts {
            let bound = sql_vals_to_js(&params);
            let stmt = db
                .prepare(&sql)
                .bind(&bound)
                .map_err(|e| format!("D1 batch bind error: {e}"))?;
            prepared.push(stmt);
        }
        db.batch(prepared)
            .await
            .map_err(|e| format!("D1 batch error: {e}"))?;
        Ok(())
    }

    async fn r2_get(&self, key: &str) -> Result<Option<Vec<u8>>, String> {
        let bucket = self.bucket()?;
        let obj_opt = bucket
            .get(key)
            .execute()
            .await
            .map_err(|e| format!("R2 get error: {e}"))?;
        let Some(obj) = obj_opt else {
            return Ok(None);
        };
        let Some(body) = obj.body() else {
            return Ok(Some(Vec::new()));
        };
        let bytes = body
            .bytes()
            .await
            .map_err(|e| format!("R2 body read error: {e}"))?;
        Ok(Some(bytes))
    }

    async fn r2_put(&self, key: &str, bytes: Vec<u8>, meta: R2PutMeta) -> Result<(), String> {
        let bucket = self.bucket()?;
        let http_meta = HttpMetadata {
            content_type: meta.content_type,
            ..Default::default()
        };
        let custom: HashMap<String, String> = meta.custom.into_iter().collect();
        bucket
            .put(key, Data::Bytes(bytes))
            .http_metadata(http_meta)
            .custom_metadata(custom)
            .execute()
            .await
            .map_err(|e| format!("R2 put error: {e}"))?;
        Ok(())
    }

    async fn r2_delete(&self, key: &str) -> Result<(), String> {
        let bucket = self.bucket()?;
        bucket
            .delete(key)
            .await
            .map_err(|e| format!("R2 delete error: {e}"))
    }

    async fn http_fetch(&self, req: HttpRequestOut) -> Result<HttpResponseOut, String> {
        let headers = Headers::new();
        for (k, v) in &req.headers {
            headers
                .append(k, v)
                .map_err(|e| format!("Header error: {e}"))?;
        }
        let mut init = RequestInit::new();
        init.with_method(to_worker_method(req.method));
        init.with_headers(headers);
        if let Some(body) = req.body {
            let arr = js_sys::Uint8Array::from(body.as_slice());
            init.with_body(Some(arr.into()));
        }

        let cf_req = Request::new_with_init(&req.url, &init)
            .map_err(|e| format!("Request build error: {e}"))?;
        let mut resp = Fetch::Request(cf_req)
            .send()
            .await
            .map_err(|e| format!("Fetch error: {e}"))?;
        let status = resp.status_code();
        let resp_headers: Vec<(String, String)> = resp.headers().entries().collect();
        let bytes = resp
            .bytes()
            .await
            .map_err(|e| format!("Fetch body read error: {e}"))?;
        Ok(HttpResponseOut {
            status,
            headers: resp_headers,
            body: bytes,
        })
    }

    async fn fetch_asset(&self, _req: &AppRequest) -> Result<AppResponse, String> {
        Ok(AppResponse::error(404, "Not found"))
    }

    fn env_var(&self, name: &str) -> Option<String> {
        self.env
            .var(name)
            .ok()
            .map(|v| v.to_string())
            .or_else(|| self.env.secret(name).ok().map(|s| s.to_string()))
    }

    fn now_utc(&self) -> DateTime<Utc> {
        Utc::now()
    }

    fn spawn_background(&self, fut: Pin<Box<dyn Future<Output = ()> + 'static>>) {
        match &self.ctx {
            CfContextHandle::Fetch(ctx) => ctx.wait_until(fut),
            CfContextHandle::Scheduled(ctx) => ctx.wait_until(fut),
        }
    }

    fn log_json(&self, level: &str, message: &str, fields: Value) {
        let payload = serde_json::json!({
            "ts": self.now_utc().to_rfc3339(),
            "level": level,
            "message": message,
            "fields": fields,
        })
        .to_string();
        match level {
            "error" => console_error!("{payload}"),
            "warn" => console_warn!("{payload}"),
            _ => console_log!("{payload}"),
        }
    }
}

fn app_response_to_worker(resp: AppResponse) -> worker::Result<Response> {
    let headers = Headers::new();
    for (k, v) in &resp.headers {
        let _ = headers.append(k, v);
    }
    let out = if resp.body.is_empty() {
        Response::empty()?
    } else {
        Response::from_bytes(resp.body)?
    };
    Ok(out.with_status(resp.status).with_headers(headers))
}

#[event(fetch)]
pub async fn fetch(mut req: Request, env: Env, ctx: Context) -> worker::Result<Response> {
    let path = req.path();
    if !is_dynamic_worker_path(&path) {
        if let Ok(assets) = env.assets("ASSETS") {
            let is_https = req
                .url()
                .map(|url| url.to_string().starts_with("https://"))
                .unwrap_or(false);
            let mut asset_resp = assets.fetch_request(req).await?;
            let hdrs = asset_resp.headers_mut();
            let _ = hdrs.set("X-Content-Type-Options", "nosniff");
            let _ = hdrs.set("X-Frame-Options", "DENY");
            let _ = hdrs.set("Referrer-Policy", "no-referrer");
            let _ = hdrs.set(
                "Content-Security-Policy",
                "default-src 'self'; base-uri 'none'; object-src 'none'; frame-ancestors 'none'; script-src 'self' 'wasm-unsafe-eval' 'unsafe-inline' https://cdn.jsdelivr.net; style-src 'self' 'unsafe-inline' https://cdn.jsdelivr.net; img-src 'self' data: blob: https://tile.openstreetmap.org https://*.tile.openstreetmap.org https://*.openstreetmap.org; font-src 'self'; connect-src 'self' https://tile.openstreetmap.org https://*.tile.openstreetmap.org https://*.openstreetmap.org ws://127.0.0.1:* ws://localhost:* wss://127.0.0.1:* wss://localhost:*; worker-src 'self' blob:; child-src 'self' blob:",
            );
            if is_https {
                let _ = hdrs.set(
                    "Strict-Transport-Security",
                    "max-age=31536000; includeSubDomains",
                );
            }
            return Ok(asset_resp);
        }
        return Response::error("Not Found", 404);
    }

    let method = from_worker_method(req.method());
    let url = req.url()?.to_string();
    let headers: Vec<(String, String)> = req.headers().entries().collect();
    if method == HttpMethod::Other {
        return app_response_to_worker(crate::apply_security_headers(
            AppResponse::error(405, "Method not allowed"),
            &path,
            method,
        ));
    }

    let max_body = max_body_bytes_for_path(&path);
    if !matches!(method, HttpMethod::Get | HttpMethod::Head)
        && let Some(cl_val) = headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case("content-length"))
            .and_then(|(_, v)| v.trim().parse::<usize>().ok())
        && cl_val > max_body
    {
        return app_response_to_worker(crate::apply_security_headers(
            AppResponse::error(413, "Payload too large"),
            &path,
            method,
        ));
    }

    let body = if matches!(method, HttpMethod::Get | HttpMethod::Head) {
        Vec::new()
    } else {
        match read_bounded_request_body(&mut req, max_body).await {
            Ok(body) => body,
            Err(err) if err == "Payload too large" => {
                return app_response_to_worker(crate::apply_security_headers(
                    AppResponse::error(413, "Payload too large"),
                    &path,
                    method,
                ));
            }
            Err(err) => {
                return app_response_to_worker(crate::apply_security_headers(
                    AppResponse::error(400, err),
                    &path,
                    method,
                ));
            }
        }
    };
    if body.len() > max_body {
        return app_response_to_worker(crate::apply_security_headers(
            AppResponse::error(413, "Payload too large"),
            &path,
            method,
        ));
    }

    let rt: Rc<dyn Runtime> = Rc::new(CfRuntime {
        env,
        ctx: CfContextHandle::Fetch(ctx),
    });
    let app_req = AppRequest {
        method,
        url,
        headers,
        body,
    };
    let app_resp = handle_request(rt, app_req).await;
    app_response_to_worker(app_resp)
}

#[event(scheduled)]
pub async fn scheduled(_event: ScheduledEvent, env: Env, ctx: ScheduleContext) {
    let rt: Rc<dyn Runtime> = Rc::new(CfRuntime {
        env,
        ctx: CfContextHandle::Scheduled(ctx.clone()),
    });
    let rt_run = Rc::clone(&rt);
    ctx.wait_until(async move {
        if let Err(err) = garbage_collect_expired_auth_rows(rt_run.as_ref()).await {
            rt_run.log_json("warn", "auth row gc error", Value::String(err));
        }
        if let Err(err) = sync_all_connected_garmin_users(rt_run.as_ref()).await {
            rt_run.log_json("error", "garmin cron sweep error", Value::String(err));
        }
        if let Err(err) = retry_pending_strava_uploads(rt_run.as_ref()).await {
            rt_run.log_json("warn", "strava cron retry error", Value::String(err));
        }
    });
}
