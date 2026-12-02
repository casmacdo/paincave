use paincave_worker::auth::timing_safe_compare;
use paincave_worker::runtime::HttpMethod;
use serde_json::json;

use crate::common::{create_test_session, resp_val, run_local};

#[test]
fn timing_safe_secret_comparisons() {
    assert!(timing_safe_compare("abc123", "abc123"));
    assert!(!timing_safe_compare("abc123", "abc1234"));
    assert!(!timing_safe_compare("", ""));
}

#[test]
fn rejects_unauth_and_fails_closed_when_secrets_missing() {
    run_local(|rt| async move {
        let unauth = rt
            .req(
                HttpMethod::Get,
                "https://paincave.test/api/athlete/profile",
                vec![],
                vec![],
            )
            .await;
        assert_eq!(unauth.status, 401);

        let legacy_login = rt
            .json_req(
                HttpMethod::Post,
                "https://paincave.test/api/auth/login",
                vec![],
                &json!({ "password": "wrong-password" }),
            )
            .await;
        assert_eq!(legacy_login.status, 404);

        let me_res = rt
            .req(
                HttpMethod::Get,
                "https://paincave.test/api/auth/me",
                vec![],
                vec![],
            )
            .await;
        assert_eq!(me_res.status, 200);
        let me = resp_val(&me_res);
        assert_eq!(me["authenticated"], json!(false));
        assert_eq!(me["configured"], json!(true));

        // Fail closed 503 if auth secrets are absent
        rt.set_env("BETTER_AUTH_SECRET", None);
        rt.set_env("SESSION_SIGNING_SECRET", None);
        let fail_closed = rt
            .req(
                HttpMethod::Get,
                "https://paincave.test/api/athlete/profile",
                vec![],
                vec![],
            )
            .await;
        assert_eq!(fail_closed.status, 503);
    });
}

#[test]
fn session_login_athlete_crud_and_logout_revocation() {
    run_local(|rt| async move {
        let cookie =
            create_test_session(&rt, "Rider One", "rider-one@example.com", true, true).await;

        let put_prof = rt
            .json_req(
                HttpMethod::Put,
                "https://paincave.test/api/athlete/profile",
                vec![("Cookie", &cookie)],
                &json!({ "display_name": "Rider One", "timezone": "UTC", "units": "metric" }),
            )
            .await;
        assert_eq!(put_prof.status, 200);

        let t1 = rt
            .json_req(
                HttpMethod::Post,
                "https://paincave.test/api/athlete/thresholds",
                vec![("Cookie", &cookie)],
                &json!({
                    "effective_from": "2026-10-01",
                    "ftp_watts": 250,
                    "lthr_bpm": 170,
                    "hrmax_bpm": 188,
                    "weight_kg": 72.5,
                }),
            )
            .await;
        assert_eq!(t1.status, 201);
        let threshold_id = resp_val(&t1)["threshold"]["id"]
            .as_str()
            .unwrap_or("")
            .to_owned();
        assert!(!threshold_id.is_empty());

        let deleted = rt
            .req(
                HttpMethod::Delete,
                &format!("https://paincave.test/api/athlete/thresholds/{threshold_id}"),
                vec![("Cookie", &cookie)],
                vec![],
            )
            .await;
        assert_eq!(deleted.status, 200);
        assert_eq!(resp_val(&deleted)["ok"], json!(true));

        let thresholds = rt
            .req(
                HttpMethod::Get,
                "https://paincave.test/api/athlete/thresholds",
                vec![("Cookie", &cookie)],
                vec![],
            )
            .await;
        assert_eq!(thresholds.status, 200);
        assert!(
            resp_val(&thresholds)["thresholds"]
                .as_array()
                .is_some_and(|rows| rows.is_empty())
        );

        let blk = rt
            .json_req(
                HttpMethod::Post,
                "https://paincave.test/api/athlete/blocks",
                vec![("Cookie", &cookie)],
                &json!({
                    "name": "Winter Sweet Spot Base",
                    "phase": "base",
                    "start_date": "2026-11-01",
                    "weekly_hours_target": 8,
                    "constraints": { "mon": "rest", "tue_max_min": 60 },
                    "active": true,
                }),
            )
            .await;
        assert_eq!(blk.status, 201);

        let note_res = rt
            .json_req(
                HttpMethod::Post,
                "https://paincave.test/api/athlete/notes",
                vec![("Cookie", &cookie)],
                &json!({
                    "category": "preference",
                    "content": "Keep Tuesday workouts <= 60m",
                }),
            )
            .await;
        assert_eq!(note_res.status, 201);
        let note_id = resp_val(&note_res)["note"]["id"]
            .as_str()
            .unwrap_or("")
            .to_owned();

        let del_note = rt
            .req(
                HttpMethod::Delete,
                &format!("https://paincave.test/api/athlete/notes/{note_id}"),
                vec![("Cookie", &cookie)],
                vec![],
            )
            .await;
        assert_eq!(del_note.status, 200);

        let logout = rt
            .req(
                HttpMethod::Post,
                "https://paincave.test/api/auth/logout",
                vec![("Cookie", &cookie)],
                vec![],
            )
            .await;
        assert_eq!(logout.status, 200);

        let after_logout = rt
            .req(
                HttpMethod::Get,
                "https://paincave.test/api/athlete/profile",
                vec![("Cookie", &cookie)],
                vec![],
            )
            .await;
        assert_eq!(after_logout.status, 401);
    });
}
