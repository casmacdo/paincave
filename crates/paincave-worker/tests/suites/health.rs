use paincave_worker::runtime::{HttpMethod, R2PutMeta, Runtime};
use serde_json::json;

use crate::common::{resp_val, run_local};

#[test]
fn serves_health_and_version_with_security_headers() {
    run_local(|rt| async move {
        let h = rt
            .req(
                HttpMethod::Get,
                "https://paincave.test/api/health",
                vec![],
                vec![],
            )
            .await;
        assert_eq!(h.status, 200);
        assert_eq!(h.header("X-Content-Type-Options"), Some("nosniff"));
        assert_eq!(h.header("X-Frame-Options"), Some("DENY"));
        assert_eq!(h.header("Cache-Control"), Some("no-store"));
        let h_val = resp_val(&h);
        assert_eq!(h_val["ok"], json!(true));
        assert_eq!(h_val["service"], json!("paincave-worker"));
        assert_eq!(h_val["build_sha"], json!("dev"));

        let v = rt
            .req(
                HttpMethod::Get,
                "https://paincave.test/api/version",
                vec![],
                vec![],
            )
            .await;
        assert_eq!(v.status, 200);
        assert_eq!(
            resp_val(&v),
            json!({ "build_sha": "dev", "app_env": "development" })
        );
    });
}

#[test]
fn applies_migrations_and_r2_binding() {
    run_local(|rt| async move {
        let profile = rt
            .db_first(
                "SELECT user_id, display_name, timezone FROM athlete_profile WHERE user_id = 'default_owner'",
                &[],
            )
            .await
            .ok()
            .flatten();
        assert!(profile.is_some());
        if let Some(p) = profile {
            assert_eq!(p["display_name"], json!("Athlete"));
            assert_eq!(p["timezone"], json!("UTC"));
        }

        let tables = rt
            .db_all(
                "SELECT name FROM sqlite_master WHERE type = 'table' ORDER BY name",
                &[],
            )
            .await
            .unwrap_or_default();
        let names: Vec<String> = tables
            .iter()
            .filter_map(|r| {
                r.get("name")
                    .and_then(|v| v.as_str())
                    .map(ToOwned::to_owned)
            })
            .collect();
        assert!(names.contains(&"rides".to_owned()));
        assert!(names.contains(&"mcp_oauth_clients".to_owned()));
        assert!(names.contains(&"daily_biometrics".to_owned()));
        assert!(names.contains(&"activity_laps".to_owned()));

        let _ = rt
            .r2_put("test/smoke.txt", b"ok".to_vec(), R2PutMeta::default())
            .await;
        let obj = rt.r2_get("test/smoke.txt").await.ok().flatten();
        assert_eq!(obj, Some(b"ok".to_vec()));
    });
}
