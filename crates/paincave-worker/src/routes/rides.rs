//! `/api/rides/*` routes: multipart/JSON ingestion, listing, detail, R2 FIT download, and FIT timeseries.

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde::{Deserialize, Deserializer};
use serde_json::{Value, json};

use crate::auth::{require_bridge_or_ui_auth, require_ui_auth};
use crate::multipart::parse_multipart;
use crate::runtime::{
    AppRequest, AppResponse, HttpMethod, Runtime, SqlVal, escape_like, now_iso_utc, pct_decode,
    row_i64, row_opt_f64, row_opt_i64, row_str,
};
use crate::services::rides_service::{
    IngestRideOptions, delete_ride, format_interval_row, format_ride_row, ingest_ride,
};
use crate::services::strava_client::upload_fit_to_strava;
use paincave_core::fit::{downsample_records, parse_fit_records, unwrap_fit_zip_bytes_checked};
use paincave_core::protocol::RideUploadSummary;

fn deserialize_double_option<'de, T, D>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    T: Deserialize<'de>,
    D: Deserializer<'de>,
{
    Deserialize::deserialize(deserializer).map(Some)
}

#[derive(Debug, Deserialize)]
struct PatchRideBody {
    name: Option<String>,
    #[serde(default, deserialize_with = "deserialize_double_option")]
    rpe: Option<Option<i64>>,
    #[serde(default, deserialize_with = "deserialize_double_option")]
    feel: Option<Option<i64>>,
    notes: Option<String>,
    #[serde(default)]
    upload_strava: bool,
}

#[derive(Debug, Deserialize)]
struct JsonUploadWrapper {
    summary: RideUploadSummary,
    fit_base64: Option<String>,
}

/// Dispatch all `/api/rides/*` routes.
pub async fn handle_ride_routes(rt: &dyn Runtime, req: &AppRequest) -> AppResponse {
    let path = req.path();
    match (req.method, path.as_str()) {
        (HttpMethod::Post, "/api/rides") => upload_ride(rt, req).await,
        (HttpMethod::Get, "/api/rides") => list_rides(rt, req).await,
        (HttpMethod::Get, p) if p.ends_with("/timeseries") => {
            let uuid = p
                .strip_prefix("/api/rides/")
                .and_then(|s| s.strip_suffix("/timeseries"))
                .unwrap_or("");
            ride_timeseries(rt, req, &pct_decode(uuid)).await
        }
        (HttpMethod::Get, p) if p.ends_with("/fit") => {
            let uuid = p
                .strip_prefix("/api/rides/")
                .and_then(|s| s.strip_suffix("/fit"))
                .unwrap_or("");
            download_fit(rt, req, &pct_decode(uuid)).await
        }
        (HttpMethod::Get, p)
            if p.starts_with("/api/rides/") && !p["/api/rides/".len()..].contains('/') =>
        {
            let uuid = &p["/api/rides/".len()..];
            get_ride_detail(rt, req, &pct_decode(uuid)).await
        }
        (HttpMethod::Patch, p)
            if p.starts_with("/api/rides/") && !p["/api/rides/".len()..].contains('/') =>
        {
            let uuid = &p["/api/rides/".len()..];
            patch_ride(rt, req, &pct_decode(uuid)).await
        }
        (HttpMethod::Delete, p)
            if p.starts_with("/api/rides/") && !p["/api/rides/".len()..].contains('/') =>
        {
            let uuid = &p["/api/rides/".len()..];
            remove_ride(rt, req, &pct_decode(uuid)).await
        }
        _ => AppResponse::error(404, "Not found"),
    }
}

async fn upload_ride(rt: &dyn Runtime, req: &AppRequest) -> AppResponse {
    let auth = match require_bridge_or_ui_auth(rt, req).await {
        Ok(a) => a,
        Err(resp) => return resp,
    };

    let ct = req.header("Content-Type").unwrap_or("");
    let (summary, fit_bytes): (RideUploadSummary, Option<Vec<u8>>) = if ct
        .to_ascii_lowercase()
        .contains("multipart/form-data")
    {
        let parts = match parse_multipart(ct, &req.body) {
            Ok(p) => p,
            Err(e) => return AppResponse::error(400, e),
        };
        let Some(sum_part) = parts.iter().find(|p| p.name == "summary") else {
            return AppResponse::error(400, "Missing multipart summary field");
        };
        let sum: RideUploadSummary = match serde_json::from_slice(&sum_part.data) {
            Ok(s) => s,
            Err(e) => return AppResponse::error(400, format!("Invalid ride summary JSON: {e}")),
        };
        let fit = parts
            .into_iter()
            .find(|p| p.name == "fit")
            .map(|p| p.data)
            .filter(|b| !b.is_empty());
        (sum, fit)
    } else if let Ok(wrapper) = serde_json::from_slice::<JsonUploadWrapper>(&req.body) {
        let fit = match wrapper.fit_base64 {
            Some(b64) if !b64.is_empty() => match STANDARD.decode(b64.trim()) {
                Ok(b) => Some(b),
                Err(e) => return AppResponse::error(400, format!("Invalid fit_base64: {e}")),
            },
            _ => None,
        };
        (wrapper.summary, fit)
    } else {
        match serde_json::from_slice::<RideUploadSummary>(&req.body) {
            Ok(s) => (s, None),
            Err(e) => return AppResponse::error(400, format!("Invalid ride payload: {e}")),
        }
    };

    let mut res = match ingest_ride(
        rt,
        &summary,
        IngestRideOptions {
            user_id: auth.user_id.clone(),
            fit_bytes,
            distance_m: summary.distance_m,
            elevation_gain_m: summary.elevation_gain_m,
            elevation_loss_m: summary.elevation_loss_m,
            ..Default::default()
        },
    )
    .await
    {
        Ok(r) => r,
        Err(e) => return e.into_response(),
    };

    if res.strava_upload_status == "pending" {
        match summary.upload_strava {
            Some(true) if res.fit_bytes > 0 => {
                match upload_fit_to_strava(rt, &auth.user_id, &res.ride_uuid).await {
                    Ok(Some(outcome)) => {
                        res.strava_upload_status = outcome.status;
                    }
                    Ok(None) => {}
                    Err(err) => {
                        let log_msg: String = err.detail().chars().take(500).collect();
                        let pub_msg: String = err.public_message().chars().take(500).collect();
                        rt.log_json(
                            "warn",
                            "Immediate Strava upload after ride ingest failed",
                            json!({ "ride_uuid": res.ride_uuid, "error": log_msg }),
                        );
                        let now = now_iso_utc(rt);
                        let _ = rt
                            .db_run(
                                "UPDATE rides
                                 SET strava_upload_status = 'failed', strava_error = ?, updated_at = ?
                                 WHERE ride_uuid = ? AND user_id = ? AND strava_upload_status != 'uploaded'",
                                &[
                                    SqlVal::from(pub_msg),
                                    SqlVal::from(now),
                                    SqlVal::from(res.ride_uuid.as_str()),
                                    SqlVal::from(auth.user_id.as_str()),
                                ],
                            )
                            .await;
                        res.strava_upload_status = "failed".to_owned();
                    }
                }
            }
            Some(false) => {
                let now = now_iso_utc(rt);
                if rt
                    .db_run(
                        "UPDATE rides SET strava_upload_status = 'skipped', updated_at = ?
                         WHERE ride_uuid = ? AND user_id = ?",
                        &[
                            SqlVal::from(now),
                            SqlVal::from(res.ride_uuid.as_str()),
                            SqlVal::from(auth.user_id.as_str()),
                        ],
                    )
                    .await
                    .is_ok()
                {
                    res.strava_upload_status = "skipped".to_owned();
                }
            }
            _ => {}
        }
    }

    let status = if res.idempotent { 200 } else { 201 };
    AppResponse::json(status, &res)
}

async fn list_rides(rt: &dyn Runtime, req: &AppRequest) -> AppResponse {
    let auth = match require_ui_auth(rt, req).await {
        Ok(a) => a,
        Err(resp) => return resp,
    };
    let limit = req
        .query_param("limit")
        .and_then(|s| s.parse::<i64>().ok())
        .unwrap_or(25)
        .clamp(1, 100);
    let offset = req
        .query_param("offset")
        .and_then(|s| s.parse::<i64>().ok())
        .unwrap_or(0)
        .clamp(0, 100_000);
    let source = req.query_param("source").filter(|s| !s.trim().is_empty());
    let sport = req.query_param("sport").filter(|s| !s.trim().is_empty());
    let q = req.query_param("q").filter(|s| !s.trim().is_empty());

    let mut sql = "SELECT * FROM rides WHERE user_id = ?".to_owned();
    let mut count_sql = "SELECT COUNT(*) AS count FROM rides WHERE user_id = ?".to_owned();
    let mut params = vec![SqlVal::from(auth.user_id.as_str())];
    let mut count_params = vec![SqlVal::from(auth.user_id.as_str())];
    if let Some(ref src) = source {
        sql.push_str(" AND source = ?");
        params.push(SqlVal::from(src.as_str()));
        count_sql.push_str(" AND source = ?");
        count_params.push(SqlVal::from(src.as_str()));
    }
    if let Some(ref sp) = sport {
        sql.push_str(" AND sport = ?");
        params.push(SqlVal::from(sp.as_str()));
        count_sql.push_str(" AND sport = ?");
        count_params.push(SqlVal::from(sp.as_str()));
    }
    if let Some(ref query) = q {
        let pat = format!("%{}%", escape_like(&query.trim().to_ascii_lowercase()));
        sql.push_str(" AND (lower(name) LIKE ? ESCAPE '\\' OR lower(ride_day) LIKE ? ESCAPE '\\')");
        params.push(SqlVal::from(pat.clone()));
        params.push(SqlVal::from(pat.clone()));
        count_sql.push_str(
            " AND (lower(name) LIKE ? ESCAPE '\\' OR lower(ride_day) LIKE ? ESCAPE '\\')",
        );
        count_params.push(SqlVal::from(pat.clone()));
        count_params.push(SqlVal::from(pat));
    }
    sql.push_str(" ORDER BY started_at DESC LIMIT ?");
    params.push(SqlVal::from(limit));
    sql.push_str(" OFFSET ?");
    params.push(SqlVal::from(offset));

    let total = match rt.db_first(&count_sql, &count_params).await {
        Ok(Some(row)) => row_i64(&row, "count").max(0) as usize,
        Ok(None) => 0,
        Err(e) => return AppResponse::error(500, e),
    };

    match rt.db_all(&sql, &params).await {
        Ok(rows) => {
            let rides: Vec<Value> = rows.iter().map(format_ride_row).collect();
            AppResponse::json(
                200,
                &json!({
                    "rides": rides,
                    "total": total,
                    "limit": limit,
                    "offset": offset,
                }),
            )
        }
        Err(e) => AppResponse::error(500, e),
    }
}

async fn get_ride_detail(rt: &dyn Runtime, req: &AppRequest, ride_uuid: &str) -> AppResponse {
    let auth = match require_ui_auth(rt, req).await {
        Ok(a) => a,
        Err(resp) => return resp,
    };
    let ride = match rt
        .db_first(
            "SELECT * FROM rides WHERE ride_uuid = ? AND user_id = ?",
            &[SqlVal::from(ride_uuid), SqlVal::from(auth.user_id.as_str())],
        )
        .await
    {
        Ok(Some(r)) => r,
        Ok(None) => return AppResponse::error(404, "Ride not found"),
        Err(e) => return AppResponse::error(500, e),
    };

    let intervals = match rt
        .db_all(
            "SELECT * FROM ride_intervals WHERE ride_uuid = ? ORDER BY step_index ASC",
            &[SqlVal::from(ride_uuid)],
        )
        .await
    {
        Ok(rows) => rows.iter().map(format_interval_row).collect::<Vec<Value>>(),
        Err(e) => return AppResponse::error(500, e),
    };

    let peaks = match rt
        .db_all(
            "SELECT duration_s, watts, w_per_kg FROM ride_peaks WHERE ride_uuid = ? ORDER BY duration_s ASC",
            &[SqlVal::from(ride_uuid)],
        )
        .await
    {
        Ok(rows) => rows
            .iter()
            .map(|r| {
                json!({
                    "duration_s": row_i64(r, "duration_s"),
                    "watts": row_i64(r, "watts"),
                    "w_per_kg": row_opt_f64(r, "w_per_kg"),
                })
            })
            .collect::<Vec<Value>>(),
        Err(e) => return AppResponse::error(500, e),
    };

    let laps = match rt
        .db_all(
            "SELECT lap_index, duration_s, distance_m, avg_pace_s_per_km, gap_s_per_km,
                    avg_power, avg_hr, max_hr, avg_cadence, elevation_gain_m, elevation_loss_m
             FROM activity_laps WHERE ride_uuid = ? AND user_id = ? ORDER BY lap_index ASC",
            &[SqlVal::from(ride_uuid), SqlVal::from(auth.user_id.as_str())],
        )
        .await
    {
        Ok(rows) => rows
            .iter()
            .map(|r| {
                json!({
                    "lap_index": row_i64(r, "lap_index"),
                    "duration_s": row_i64(r, "duration_s"),
                    "distance_m": row_opt_f64(r, "distance_m"),
                    "avg_pace_s_per_km": row_opt_f64(r, "avg_pace_s_per_km"),
                    "gap_s_per_km": row_opt_f64(r, "gap_s_per_km"),
                    "avg_power": row_opt_i64(r, "avg_power"),
                    "avg_hr": row_opt_i64(r, "avg_hr"),
                    "max_hr": row_opt_i64(r, "max_hr"),
                    "avg_cadence": row_opt_i64(r, "avg_cadence"),
                    "elevation_gain_m": row_opt_f64(r, "elevation_gain_m"),
                    "elevation_loss_m": row_opt_f64(r, "elevation_loss_m"),
                })
            })
            .collect::<Vec<Value>>(),
        Err(e) => return AppResponse::error(500, e),
    };

    AppResponse::json(
        200,
        &json!({
            "ride": format_ride_row(&ride),
            "intervals": intervals,
            "peaks": peaks,
            "laps": laps,
        }),
    )
}

async fn patch_ride(rt: &dyn Runtime, req: &AppRequest, ride_uuid: &str) -> AppResponse {
    let auth = match require_ui_auth(rt, req).await {
        Ok(a) => a,
        Err(resp) => return resp,
    };
    let body: PatchRideBody = match req.json() {
        Ok(b) => b,
        Err(e) => return AppResponse::error(400, e),
    };
    let existing = match rt
        .db_first(
            "SELECT * FROM rides WHERE ride_uuid = ? AND user_id = ?",
            &[SqlVal::from(ride_uuid), SqlVal::from(auth.user_id.as_str())],
        )
        .await
    {
        Ok(Some(r)) => r,
        Ok(None) => return AppResponse::error(404, "Ride not found"),
        Err(e) => return AppResponse::error(500, e),
    };

    let name = match body.name {
        Some(ref s) => {
            let trimmed = s.trim();
            if trimmed.is_empty() || trimmed.chars().count() > 200 {
                return AppResponse::error(400, "name must be 1..=200 characters");
            }
            trimmed.to_owned()
        }
        None => row_str(&existing, "name"),
    };
    let rpe = match body.rpe {
        Some(Some(val)) => {
            if !(1..=10).contains(&val) {
                return AppResponse::error(400, "rpe must be between 1 and 10");
            }
            Some(val)
        }
        Some(None) => None,
        None => row_opt_i64(&existing, "rpe"),
    };
    let feel = match body.feel {
        Some(Some(val)) => {
            if !(1..=5).contains(&val) {
                return AppResponse::error(400, "feel must be between 1 and 5");
            }
            Some(val)
        }
        Some(None) => None,
        None => row_opt_i64(&existing, "feel"),
    };
    let notes = match body.notes {
        Some(ref notes) => {
            if notes.chars().count() > 2000 {
                return AppResponse::error(400, "notes must be at most 2000 characters");
            }
            notes.clone()
        }
        None => row_str(&existing, "notes"),
    };
    let now = now_iso_utc(rt);

    if let Err(e) = rt
        .db_run(
            "UPDATE rides SET name = ?, rpe = ?, feel = ?, notes = ?, updated_at = ?
             WHERE ride_uuid = ? AND user_id = ?",
            &[
                SqlVal::from(name),
                SqlVal::from(rpe),
                SqlVal::from(feel),
                SqlVal::from(notes),
                SqlVal::from(now),
                SqlVal::from(ride_uuid),
                SqlVal::from(auth.user_id.as_str()),
            ],
        )
        .await
    {
        return AppResponse::error(500, e);
    }

    if body.upload_strava
        && row_str(&existing, "strava_upload_status") != "uploaded"
        && let Err(err) = upload_fit_to_strava(rt, &auth.user_id, ride_uuid).await
    {
        rt.log_json(
            "warn",
            "Strava upload requested after RPE save failed",
            json!({ "ride_uuid": ride_uuid, "error": err.detail() }),
        );
    }

    match rt
        .db_first(
            "SELECT * FROM rides WHERE ride_uuid = ? AND user_id = ?",
            &[SqlVal::from(ride_uuid), SqlVal::from(auth.user_id.as_str())],
        )
        .await
    {
        Ok(Some(r)) => AppResponse::json(200, &json!({ "ride": format_ride_row(&r) })),
        Ok(None) => AppResponse::error(404, "Ride not found"),
        Err(e) => AppResponse::error(500, e),
    }
}

async fn remove_ride(rt: &dyn Runtime, req: &AppRequest, ride_uuid: &str) -> AppResponse {
    let auth = match require_ui_auth(rt, req).await {
        Ok(a) => a,
        Err(resp) => return resp,
    };
    match delete_ride(rt, &auth.user_id, ride_uuid).await {
        Ok(true) => AppResponse::json(200, &json!({ "ok": true })),
        Ok(false) => AppResponse::error(404, "Ride not found"),
        Err(e) => AppResponse::error(500, e),
    }
}

async fn ride_timeseries(rt: &dyn Runtime, req: &AppRequest, ride_uuid: &str) -> AppResponse {
    let auth = match require_ui_auth(rt, req).await {
        Ok(a) => a,
        Err(resp) => return resp,
    };
    let bucket_s = req
        .query_param("bucket_seconds")
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or(15)
        .clamp(1, 300);

    let ride = match rt
        .db_first(
            "SELECT name, sport, r2_fit_key, fit_bytes FROM rides WHERE ride_uuid = ? AND user_id = ?",
            &[SqlVal::from(ride_uuid), SqlVal::from(auth.user_id.as_str())],
        )
        .await
    {
        Ok(Some(r)) => r,
        Ok(None) => return AppResponse::error(404, "Ride not found"),
        Err(e) => return AppResponse::error(500, e),
    };
    if row_i64(&ride, "fit_bytes") <= 0 {
        return AppResponse::error(404, "FIT data not found for this activity");
    }
    let r2_key = row_str(&ride, "r2_fit_key");
    if r2_key.trim().is_empty() {
        return AppResponse::error(404, "FIT data not found for this activity");
    }
    let raw_opt = match rt.r2_get(&r2_key).await {
        Ok(b) => b,
        Err(e) => return AppResponse::error(500, e),
    };
    let Some(raw) = raw_opt.filter(|b| !b.is_empty()) else {
        return AppResponse::error(404, "FIT data not found for this activity");
    };
    let fit_bytes = match unwrap_fit_zip_bytes_checked(&raw) {
        Ok(b) => b,
        Err(e) => return AppResponse::error(422, format!("Invalid FIT archive: {e}")),
    };
    let parsed = match parse_fit_records(&fit_bytes) {
        Ok(p) => p,
        Err(e) => return AppResponse::error(422, format!("Failed to parse FIT records: {e}")),
    };
    let mut points = downsample_records(&parsed.samples, bucket_s);
    let sport = row_str(&ride, "sport");
    if sport == "running" {
        for point in &mut points {
            if let Some(cadence) = point.cadence_rpm.filter(|&c| c > 0 && c < 120) {
                point.cadence_rpm = Some(cadence.saturating_mul(2));
            }
        }
    }

    AppResponse::json(
        200,
        &json!({
            "ride_uuid": ride_uuid,
            "name": row_str(&ride, "name"),
            "bucket_seconds": bucket_s,
            "raw_samples": parsed.samples.len(),
            "points": points,
        }),
    )
}

async fn download_fit(rt: &dyn Runtime, req: &AppRequest, ride_uuid: &str) -> AppResponse {
    let auth = match require_ui_auth(rt, req).await {
        Ok(a) => a,
        Err(resp) => return resp,
    };
    let ride = match rt
        .db_first(
            "SELECT r2_fit_key, fit_bytes FROM rides WHERE ride_uuid = ? AND user_id = ?",
            &[SqlVal::from(ride_uuid), SqlVal::from(auth.user_id.as_str())],
        )
        .await
    {
        Ok(Some(r)) => r,
        Ok(None) => return AppResponse::error(404, "Ride not found"),
        Err(e) => return AppResponse::error(500, e),
    };
    if row_i64(&ride, "fit_bytes") <= 0 {
        return AppResponse::error(404, "FIT file not found in storage");
    }
    let r2_key = row_str(&ride, "r2_fit_key");
    if r2_key.trim().is_empty() {
        return AppResponse::error(404, "FIT file not found in storage");
    }
    let raw = match rt.r2_get(&r2_key).await {
        Ok(Some(raw)) if !raw.is_empty() => raw,
        Ok(_) => return AppResponse::error(404, "FIT file not found in storage"),
        Err(e) => return AppResponse::error(500, e),
    };
    let bytes = match unwrap_fit_zip_bytes_checked(&raw) {
        Ok(b) => b,
        Err(e) => return AppResponse::error(422, format!("Invalid FIT archive: {e}")),
    };
    AppResponse::bytes(200, "application/vnd.ant.fit", bytes).set_header(
        "Content-Disposition",
        format!("attachment; filename=\"{ride_uuid}.fit\""),
    )
}
