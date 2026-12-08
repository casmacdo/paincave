use std::sync::Arc;
use std::time::Duration;

use chrono::Utc;
use reqwest::StatusCode;
use reqwest::multipart::{Form, Part};
use tokio::sync::{Notify, broadcast};

use crate::protocol::{BridgeEvent, UploadStatus};
use crate::storage::sqlite::SqliteStore;

const MAX_STORED_ERROR_CHARS: usize = 512;

#[derive(Debug, Clone)]
pub struct UploaderConfig {
    pub api_base_url: String,
    pub bridge_token: String,
    pub retry_base_seconds: u64,
}

fn is_permanent_upload_status(status: StatusCode) -> bool {
    matches!(
        status,
        StatusCode::BAD_REQUEST
            | StatusCode::NOT_FOUND
            | StatusCode::CONFLICT
            | StatusCode::PAYLOAD_TOO_LARGE
            | StatusCode::UNPROCESSABLE_ENTITY
    )
}

fn truncate_error_message(msg: &str) -> String {
    msg.chars().take(MAX_STORED_ERROR_CHARS).collect()
}

pub async fn process_pending_uploads_once(
    client: &reqwest::Client,
    store: &SqliteStore,
    config: &UploaderConfig,
    event_tx: Option<&broadcast::Sender<BridgeEvent>>,
) -> anyhow::Result<usize> {
    if config.api_base_url.trim().is_empty() || config.bridge_token.trim().is_empty() {
        return Ok(0);
    }

    let mut uploaded = 0usize;
    let url = format!("{}/api/rides", config.api_base_url.trim_end_matches('/'));

    loop {
        let now_unix = Utc::now().timestamp();
        let Some(row) = store.next_due_upload(now_unix)? else {
            break;
        };

        let fit_part = Part::bytes(row.fit_bytes)
            .file_name(format!("{}.fit", row.ride_uuid))
            .mime_str("application/vnd.ant.fit")?;

        let form = Form::new()
            .text("summary", row.summary_json)
            .part("fit", fit_part);

        let result = client
            .post(&url)
            .header("X-Bridge-Token", &config.bridge_token)
            .multipart(form)
            .send()
            .await;

        match result {
            Ok(resp) if resp.status().is_success() => {
                let status = resp.status();
                let body = resp.text().await.unwrap_or_default();
                let strava_upload_status = serde_json::from_str::<serde_json::Value>(&body)
                    .ok()
                    .and_then(|v| {
                        v.get("strava_upload_status")
                            .and_then(|s| s.as_str())
                            .map(ToOwned::to_owned)
                    });
                store.mark_uploaded(&row.ride_uuid)?;
                uploaded += 1;
                let pending_uploads = store.pending_upload_count().unwrap_or(0);
                if let Some(tx) = event_tx {
                    let _ = tx.send(BridgeEvent::UploadStatusUpdate {
                        ride_uuid: row.ride_uuid.clone(),
                        upload_status: UploadStatus::Uploaded,
                        error: None,
                        strava_upload_status,
                        pending_uploads,
                    });
                }
                tracing::info!(ride_uuid = %row.ride_uuid, status = %status, "Uploaded ride to Cloudflare");
            }
            Ok(resp) if is_permanent_upload_status(resp.status()) => {
                let status = resp.status();
                let body = resp.text().await.unwrap_or_default();
                let msg = truncate_error_message(&format!("HTTP {status}: {body}"));
                store.mark_upload_permanent_error(&row.ride_uuid, &msg)?;
                let pending_uploads = store.pending_upload_count().unwrap_or(0);
                if let Some(tx) = event_tx {
                    let _ = tx.send(BridgeEvent::UploadStatusUpdate {
                        ride_uuid: row.ride_uuid.clone(),
                        upload_status: UploadStatus::Failed,
                        error: Some(msg.clone()),
                        strava_upload_status: None,
                        pending_uploads,
                    });
                }
                tracing::error!(
                    ride_uuid = %row.ride_uuid,
                    status = %status,
                    error = %msg,
                    "Upload rejected permanently; quarantined to avoid blocking newer rides"
                );
                continue;
            }
            Ok(resp) => {
                let status = resp.status();
                let body = resp.text().await.unwrap_or_default();
                let exp = row.attempts.clamp(0, 6) as u32;
                let backoff = (config.retry_base_seconds.saturating_mul(1u64 << exp)).min(300);
                let next_retry = now_unix + (backoff as i64);
                let msg = truncate_error_message(&format!("HTTP {status}: {body}"));
                store.mark_upload_retry(&row.ride_uuid, next_retry, &msg)?;
                let pending_uploads = store.pending_upload_count().unwrap_or(1);
                if let Some(tx) = event_tx {
                    let _ = tx.send(BridgeEvent::UploadStatusUpdate {
                        ride_uuid: row.ride_uuid.clone(),
                        upload_status: UploadStatus::Failed,
                        error: Some(msg.clone()),
                        strava_upload_status: None,
                        pending_uploads,
                    });
                }
                tracing::warn!(ride_uuid = %row.ride_uuid, backoff_s = backoff, error = %msg, "Upload failed, scheduled retry");
                break;
            }
            Err(err) => {
                let exp = row.attempts.clamp(0, 6) as u32;
                let backoff = (config.retry_base_seconds.saturating_mul(1u64 << exp)).min(300);
                let next_retry = now_unix + (backoff as i64);
                let msg = truncate_error_message(&err.to_string());
                store.mark_upload_retry(&row.ride_uuid, next_retry, &msg)?;
                let pending_uploads = store.pending_upload_count().unwrap_or(1);
                if let Some(tx) = event_tx {
                    let _ = tx.send(BridgeEvent::UploadStatusUpdate {
                        ride_uuid: row.ride_uuid.clone(),
                        upload_status: UploadStatus::Failed,
                        error: Some(msg.clone()),
                        strava_upload_status: None,
                        pending_uploads,
                    });
                }
                tracing::warn!(ride_uuid = %row.ride_uuid, backoff_s = backoff, error = %msg, "Upload network error, scheduled retry");
                break;
            }
        }
    }

    Ok(uploaded)
}

pub async fn run_uploader_loop_with_shutdown(
    store: SqliteStore,
    config: UploaderConfig,
    notify: Arc<Notify>,
    event_tx: broadcast::Sender<BridgeEvent>,
    mut shutdown_rx: tokio::sync::watch::Receiver<bool>,
) {
    let client = match reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .build()
    {
        Ok(c) => c,
        Err(err) => {
            tracing::error!(error = %err, "Failed to initialize HTTP client for uploader");
            return;
        }
    };

    loop {
        if *shutdown_rx.borrow() {
            break;
        }
        if let Err(err) =
            process_pending_uploads_once(&client, &store, &config, Some(&event_tx)).await
        {
            tracing::error!(error = %err, "Uploader pass error");
        }
        tokio::select! {
            _ = notify.notified() => {}
            _ = tokio::time::sleep(Duration::from_secs(5)) => {}
            changed = shutdown_rx.changed() => {
                if changed.is_err() || *shutdown_rx.borrow() {
                    break;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::Router;
    use axum::extract::Multipart;
    use axum::routing::post;

    async fn mock_quarantine_server(mut multipart: Multipart) -> (StatusCode, String) {
        let mut summary = String::new();
        while let Ok(Some(field)) = multipart.next_field().await {
            if field.name() == Some("summary") {
                summary = field.text().await.unwrap_or_default();
            }
        }
        if summary.contains("bad-payload") {
            let huge_body = "x".repeat(1000);
            (StatusCode::UNPROCESSABLE_ENTITY, huge_body)
        } else if summary.contains("transient-503") {
            (StatusCode::SERVICE_UNAVAILABLE, "try later".to_string())
        } else {
            (StatusCode::CREATED, "{\"ok\":true}".to_string())
        }
    }

    #[tokio::test]
    async fn permanent_4xx_quarantines_without_head_of_line_blocking_while_5xx_retries()
    -> anyhow::Result<()> {
        let app = Router::new().route("/api/rides", post(mock_quarantine_server));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
        let addr = listener.local_addr()?;
        tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        let store = SqliteStore::open_in_memory()?;
        store.finish_and_queue_upload("ride-bad", "{\"kind\":\"bad-payload\"}", &[1, 2], 100)?;
        store.finish_and_queue_upload("ride-good", "{\"kind\":\"good-payload\"}", &[3, 4], 101)?;
        store.finish_and_queue_upload("ride-503", "{\"kind\":\"transient-503\"}", &[5, 6], 102)?;

        let client = reqwest::Client::new();
        let config = UploaderConfig {
            api_base_url: format!("http://{addr}"),
            bridge_token: "token".to_string(),
            retry_base_seconds: 5,
        };

        let uploaded = process_pending_uploads_once(&client, &store, &config, None).await?;
        // ride-bad quarantined (422), loop continues to upload ride-good (201), then breaks on ride-503 (503)
        assert_eq!(uploaded, 1);
        // Only ride-503 remains pending (ride-bad is permanent_error, ride-good is deleted)
        assert_eq!(store.pending_upload_count()?, 1);
        // Stored error is truncated to <= 512 chars
        let latest_err = store.latest_upload_error()?;
        assert!(
            latest_err
                .as_deref()
                .is_some_and(|e| e.chars().count() <= 512)
        );
        Ok(())
    }
}
