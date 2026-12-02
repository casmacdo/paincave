use paincave_worker::auth::{AuthCreateError, create_user_with_hooks, parse_allowed_user_emails};
use paincave_worker::runtime::{HttpMethod, Runtime, SqlVal, pct_decode};
use serde_json::json;

use crate::common::{create_test_session, resp_text, resp_val, run_local};

#[test]
fn starts_google_oauth_and_removes_legacy_endpoints() {
    run_local(|rt| async move {
        let social = rt
            .json_req(
                HttpMethod::Post,
                "https://paincave.test/api/auth/sign-in/social",
                vec![("Origin", "https://paincave.test")],
                &json!({
                    "provider": "google",
                    "callbackURL": "/",
                    "errorCallbackURL": "/",
                }),
            )
            .await;
        assert_eq!(social.status, 200);
        let body = resp_val(&social);
        assert_eq!(body["redirect"], json!(true));
        let url_str = body["url"].as_str().unwrap_or("");
        assert!(url_str.contains("accounts.google.com"));
        assert!(pct_decode(url_str).contains("/api/auth/callback/google"));

        let legacy = rt
            .json_req(
                HttpMethod::Post,
                "https://paincave.test/api/auth/login",
                vec![],
                &json!({ "password": "not-valid" }),
            )
            .await;
        assert_eq!(legacy.status, 404);

        let email_pw = rt
            .json_req(
                HttpMethod::Post,
                "https://paincave.test/api/auth/sign-in/email",
                vec![("Origin", "https://paincave.test")],
                &json!({ "email": "owner@example.com", "password": "not-valid" }),
            )
            .await;
        assert_eq!(email_pw.status, 400);
    });
}

#[test]
fn reports_google_provider_and_parses_allowlists() {
    run_local(|rt| async move {
        rt.set_env("ALLOWED_OWNER_EMAIL", Some("owner@example.com"));
        assert_eq!(
            parse_allowed_user_emails(rt.as_ref()),
            vec!["owner@example.com".to_owned()]
        );

        rt.set_env("ALLOWED_OWNER_EMAIL", None);
        rt.set_env(
            "ALLOWED_USER_EMAILS",
            Some("cyclist@example.com, runner@example.com"),
        );
        assert_eq!(
            parse_allowed_user_emails(rt.as_ref()),
            vec![
                "cyclist@example.com".to_owned(),
                "runner@example.com".to_owned(),
            ]
        );

        let me0 = rt
            .req(
                HttpMethod::Get,
                "https://paincave.test/api/auth/me",
                vec![],
                vec![],
            )
            .await;
        let me0_val = resp_val(&me0);
        assert_eq!(me0_val["authenticated"], json!(false));
        assert_eq!(me0_val["has_owner"], json!(false));
        assert_eq!(me0_val["providers"]["google"], json!(true));
    });
}

#[test]
fn accepts_google_session_and_approves_mcp_oauth() {
    run_local(|rt| async move {
        rt.set_env("ALLOWED_OWNER_EMAIL", Some("owner@example.com"));
        rt.set_env("ALLOWED_USER_EMAILS", Some("owner@example.com"));
        let cookie = create_test_session(&rt, "Rider Owner", "owner@example.com", true, true).await;

        let me1 = rt
            .req(
                HttpMethod::Get,
                "https://paincave.test/api/auth/me",
                vec![("Cookie", &cookie)],
                vec![],
            )
            .await;
        let me1_val = resp_val(&me1);
        assert_eq!(me1_val["authenticated"], json!(true));
        assert_eq!(me1_val["auth_mode"], json!("better_auth"));
        assert_eq!(me1_val["has_owner"], json!(true));
        assert_eq!(me1_val["user"]["email"], json!("owner@example.com"));

        let reg = rt
            .json_req(
                HttpMethod::Post,
                "https://paincave.test/oauth/register",
                vec![],
                &json!({
                    "client_name": "Mobile MCP Test",
                    "redirect_uris": ["https://client.example/cb"],
                }),
            )
            .await;
        assert_eq!(reg.status, 201);
        let client_id = resp_val(&reg)["client_id"]
            .as_str()
            .unwrap_or("")
            .to_owned();

        let auth_get = rt
            .req(
                HttpMethod::Get,
                &format!(
                    "https://paincave.test/oauth/authorize?client_id={client_id}&redirect_uri=https%3A%2F%2Fclient.example%2Fcb&response_type=code&code_challenge=0123456789abcdefghijklmnopqrstuvwxyz&code_challenge_method=S256&state=xyz"
                ),
                vec![("Cookie", &cookie)],
                vec![],
            )
            .await;
        assert_eq!(auth_get.status, 200);
        assert!(resp_text(&auth_get).contains("Signed in as <strong>owner@example.com</strong>"));

        let form_body = format!(
            "client_id={client_id}&redirect_uri=https%3A%2F%2Fclient.example%2Fcb&state=xyz&code_challenge=0123456789abcdefghijklmnopqrstuvwxyz&code_challenge_method=S256&scope=mcp%3Atools"
        );
        let unauth_post = rt
            .req(
                HttpMethod::Post,
                "https://paincave.test/oauth/authorize",
                vec![("Content-Type", "application/x-www-form-urlencoded")],
                form_body.as_bytes().to_vec(),
            )
            .await;
        assert_eq!(unauth_post.status, 401);
        let unauth_html = resp_text(&unauth_post);
        assert!(unauth_html.contains("Sign In with Google"));
        assert!(unauth_html.contains("returnTo=%2Foauth%2Fauthorize"));

        let auth_post = rt
            .req(
                HttpMethod::Post,
                "https://paincave.test/oauth/authorize",
                vec![
                    ("Cookie", &cookie),
                    ("Content-Type", "application/x-www-form-urlencoded"),
                ],
                form_body.into_bytes(),
            )
            .await;
        assert_eq!(auth_post.status, 302);
        let loc = auth_post.header("Location").unwrap_or("");
        assert!(loc.contains("https://client.example/cb?code="));
    });
}

#[test]
fn enforces_owner_allowlist_default_owner_adoption_and_single_owner_lock() {
    run_local(|rt| async move {
        let _ = rt
            .db_run(
                "INSERT INTO coaching_notes (id, user_id, category, sport, content)
                 VALUES ('note-legacy-1', 'default_owner', 'preference', 'cycling', 'Adopt me')",
                &[],
            )
            .await;

        rt.set_env("ALLOWED_OWNER_EMAIL", Some("owner@example.com"));
        let err = create_user_with_hooks(rt.as_ref(), "intruder@example.com", "Intruder", None)
            .await
            .err();
        assert!(matches!(err, Some(AuthCreateError::Forbidden(_))));

        let owner =
            match create_user_with_hooks(rt.as_ref(), "Owner@Example.com", "Rider Owner", None)
                .await
            {
                Ok(u) => u,
                Err(e) => panic!("expected owner create to succeed: {}", e.message()),
            };
        assert_eq!(owner.email, "owner@example.com");

        let adopted = rt
            .db_first(
                "SELECT user_id FROM coaching_notes WHERE id = ?",
                &[SqlVal::from("note-legacy-1")],
            )
            .await
            .ok()
            .flatten();
        assert_eq!(
            adopted.and_then(|r| r
                .get("user_id")
                .and_then(|v| v.as_str())
                .map(ToOwned::to_owned)),
            Some(owner.id.clone())
        );

        let owner_prof = rt
            .db_first(
                "SELECT features_json FROM athlete_profile WHERE user_id = ?",
                &[SqlVal::from(owner.id.as_str())],
            )
            .await
            .ok()
            .flatten();
        let fj = owner_prof
            .and_then(|r| {
                r.get("features_json")
                    .and_then(|v| v.as_str())
                    .map(ToOwned::to_owned)
            })
            .unwrap_or_default();
        assert!(fj.contains("true"));

        // Clear allowlist -> single-owner lock rejects any second user
        rt.set_env("ALLOWED_OWNER_EMAIL", None);
        let second_err = create_user_with_hooks(rt.as_ref(), "second@example.com", "Second", None)
            .await
            .err();
        assert!(matches!(second_err, Some(AuthCreateError::Forbidden(_))));
    });
}

#[test]
fn allows_multiple_allowlisted_emails_with_first_indoor_trainer_only() {
    run_local(|rt| async move {
        rt.set_env(
            "ALLOWED_USER_EMAILS",
            Some("cyclist@example.com, runner@example.com"),
        );

        let u1 = create_user_with_hooks(rt.as_ref(), "cyclist@example.com", "Cyclist", None)
            .await
            .ok();
        let u2 = create_user_with_hooks(rt.as_ref(), "runner@example.com", "Runner", None)
            .await
            .ok();
        assert!(u1.is_some());
        assert!(u2.is_some());

        if let (Some(u1), Some(u2)) = (u1, u2) {
            let p1 = rt
                .db_first(
                    "SELECT features_json FROM athlete_profile WHERE user_id = ?",
                    &[SqlVal::from(u1.id)],
                )
                .await
                .ok()
                .flatten();
            let p2 = rt
                .db_first(
                    "SELECT features_json FROM athlete_profile WHERE user_id = ?",
                    &[SqlVal::from(u2.id)],
                )
                .await
                .ok()
                .flatten();
            assert!(
                p1.and_then(|r| r["features_json"].as_str().map(|s| s.contains("true")))
                    .unwrap_or(false)
            );
            assert!(
                p2.and_then(|r| r["features_json"].as_str().map(|s| s.contains("false")))
                    .unwrap_or(false)
            );
        }

        let stranger =
            create_user_with_hooks(rt.as_ref(), "stranger@example.com", "Stranger", None)
                .await
                .err();
        assert!(matches!(stranger, Some(AuthCreateError::Forbidden(_))));
    });
}
