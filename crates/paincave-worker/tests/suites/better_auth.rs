use paincave_worker::auth::{
    AuthCreateError, create_user_with_hooks, decrypt_provider_secret, encrypt_provider_secret,
    parse_allowed_user_emails,
};
use paincave_worker::runtime::{HttpMethod, Runtime, SqlVal, pct_decode};
use serde_json::json;

use crate::common::{create_test_session, resp_text, resp_val, run_local};

#[test]
fn provider_secrets_use_user_and_provider_bound_v2_aad() {
    run_local(|rt| async move {
        rt.set_env(
            "BETTER_AUTH_SECRET",
            Some("plan7-provider-secret-0123456789"),
        );
        let encrypted =
            encrypt_provider_secret(rt.as_ref(), "user-a", "garmin_personal", "personal-api-key")
                .unwrap_or_else(|e| panic!("encrypt: {e}"));
        assert!(encrypted.starts_with("enc:v2:"));
        assert_eq!(
            decrypt_provider_secret(rt.as_ref(), "user-a", "garmin_personal", &encrypted,)
                .ok()
                .as_deref(),
            Some("personal-api-key")
        );
        assert!(
            decrypt_provider_secret(rt.as_ref(), "user-b", "garmin_personal", &encrypted,).is_err()
        );
        assert!(decrypt_provider_secret(rt.as_ref(), "user-a", "strava", &encrypted,).is_err());
        assert!(decrypt_provider_secret(rt.as_ref(), "user-a", "strava", "enc:v9:bad").is_err());
    });
}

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
fn provides_development_only_local_preview_sign_in() {
    run_local(|rt| async move {
        let me_local = rt
            .req(
                HttpMethod::Get,
                "http://127.0.0.1:18787/api/auth/me",
                vec![],
                vec![],
            )
            .await;
        assert_eq!(me_local.status, 200);
        let me_local_val = resp_val(&me_local);
        assert_eq!(me_local_val["authenticated"], json!(false));
        assert_eq!(me_local_val["local_preview"], json!(true));

        let login = rt
            .req(
                HttpMethod::Post,
                "http://127.0.0.1:18787/api/auth/local-preview",
                vec![("Origin", "http://127.0.0.1:18787")],
                vec![],
            )
            .await;
        assert_eq!(login.status, 200);
        assert_eq!(resp_val(&login)["authenticated"], json!(true));

        let cookie_header = login
            .header_all("Set-Cookie")
            .into_iter()
            .find(|v| v.starts_with("better-auth.session_token="))
            .unwrap_or_else(|| panic!("local preview should set a session cookie"));
        let cookie_pair = cookie_header.split(';').next().unwrap_or("");
        assert!(!cookie_pair.is_empty());

        let me_authed = rt
            .req(
                HttpMethod::Get,
                "http://127.0.0.1:18787/api/auth/me",
                vec![("Cookie", cookie_pair)],
                vec![],
            )
            .await;
        assert_eq!(me_authed.status, 200);
        let me_authed_val = resp_val(&me_authed);
        assert_eq!(me_authed_val["authenticated"], json!(true));
        assert_eq!(me_authed_val["user"]["name"], json!("Local Preview"));

        rt.set_env("APP_ENV", None);
        let unset_local = rt
            .req(
                HttpMethod::Post,
                "http://127.0.0.1:18787/api/auth/local-preview",
                vec![],
                vec![],
            )
            .await;
        assert_eq!(unset_local.status, 403);

        rt.set_env("APP_ENV", Some("production"));
        let production_local = rt
            .req(
                HttpMethod::Post,
                "http://127.0.0.1:18787/api/auth/local-preview",
                vec![],
                vec![],
            )
            .await;
        assert_eq!(production_local.status, 403);

        rt.set_env("APP_ENV", Some("development"));
        let remote = rt
            .req(
                HttpMethod::Post,
                "https://paincave.test/api/auth/local-preview",
                vec![],
                vec![],
            )
            .await;
        assert_eq!(remote.status, 403);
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
                    "https://paincave.test/oauth/authorize?client_id={client_id}&redirect_uri=https%3A%2F%2Fclient.example%2Fcb&response_type=code&code_challenge=0123456789abcdefghijklmnopqrstuvwxyzABCDEFG&code_challenge_method=S256&state=xyz"
                ),
                vec![("Cookie", &cookie)],
                vec![],
            )
            .await;
        assert_eq!(auth_get.status, 200);
        let get_html = resp_text(&auth_get);
        assert!(get_html.contains("Signed in as <strong>owner@example.com</strong>"));
        let csrf_token = get_html
            .split("name=\"csrf_token\" value=\"")
            .nth(1)
            .and_then(|rest| rest.split('"').next())
            .unwrap_or("")
            .to_owned();
        assert!(!csrf_token.is_empty());

        let form_body = format!(
            "client_id={client_id}&redirect_uri=https%3A%2F%2Fclient.example%2Fcb&state=xyz&code_challenge=0123456789abcdefghijklmnopqrstuvwxyzABCDEFG&code_challenge_method=S256&scope=mcp%3Atools&csrf_token={}",
            paincave_worker::runtime::pct_encode(&csrf_token),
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

        let cross_origin_post = rt
            .req(
                HttpMethod::Post,
                "https://paincave.test/oauth/authorize",
                vec![
                    ("Origin", "https://evil.example"),
                    ("Cookie", &cookie),
                    ("Content-Type", "application/x-www-form-urlencoded"),
                ],
                form_body.as_bytes().to_vec(),
            )
            .await;
        assert_eq!(cross_origin_post.status, 403);

        let evil_origin_browser_metadata_post = rt
            .req(
                HttpMethod::Post,
                "https://paincave.test/oauth/authorize",
                vec![
                    ("Origin", "https://evil.example"),
                    ("Referer", "https://paincave.test/oauth/authorize"),
                    ("Sec-Fetch-Site", "same-origin"),
                    ("Cookie", &cookie),
                    ("Content-Type", "application/x-www-form-urlencoded"),
                ],
                form_body.as_bytes().to_vec(),
            )
            .await;
        assert_eq!(evil_origin_browser_metadata_post.status, 403);

        let null_origin_evil_referer_post = rt
            .req(
                HttpMethod::Post,
                "https://paincave.test/oauth/authorize",
                vec![
                    ("Origin", "null"),
                    ("Referer", "https://evil.example/oauth/authorize"),
                    ("Sec-Fetch-Site", "same-origin"),
                    ("Cookie", &cookie),
                    ("Content-Type", "application/x-www-form-urlencoded"),
                ],
                form_body.as_bytes().to_vec(),
            )
            .await;
        assert_eq!(null_origin_evil_referer_post.status, 403);

        let missing_csrf_post = rt
            .req(
                HttpMethod::Post,
                "https://paincave.test/oauth/authorize",
                vec![
                    ("Origin", "https://paincave.test"),
                    ("Cookie", &cookie),
                    ("Content-Type", "application/x-www-form-urlencoded"),
                ],
                format!(
                    "client_id={client_id}&redirect_uri=https%3A%2F%2Fclient.example%2Fcb&state=xyz&code_challenge=0123456789abcdefghijklmnopqrstuvwxyzABCDEFG&code_challenge_method=S256&scope=mcp%3Atools"
                )
                .into_bytes(),
            )
            .await;
        assert_eq!(missing_csrf_post.status, 403);

        rt.set_env("PUBLIC_APP_URL", Some("https://public.example"));
        let browser_fallback_post = rt
            .req(
                HttpMethod::Post,
                "https://paincave.test/oauth/authorize",
                vec![
                    ("Origin", "null"),
                    ("Sec-Fetch-Site", "same-origin"),
                    ("Cookie", &cookie),
                    ("Content-Type", "application/x-www-form-urlencoded"),
                ],
                form_body.as_bytes().to_vec(),
            )
            .await;
        assert_eq!(browser_fallback_post.status, 302);

        let auth_post = rt
            .req(
                HttpMethod::Post,
                "https://paincave.test/oauth/authorize",
                vec![
                    ("Origin", "https://paincave.test/"),
                    ("Cookie", &cookie),
                    ("Content-Type", "application/x-www-form-urlencoded"),
                ],
                form_body.into_bytes(),
            )
            .await;
        assert_eq!(auth_post.status, 302);
        let loc = auth_post.header("Location").unwrap_or("");
        assert!(loc.contains("https://client.example/cb?code="));
        rt.set_env("PUBLIC_APP_URL", None);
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

#[test]
fn enforces_body_limits_http_methods_mcp_batch_dcr_caps_and_google_oauth_guards() {
    use paincave_worker::runtime::HttpResponseOut;

    run_local(|rt| async move {
        rt.set_env("ALLOWED_OWNER_EMAIL", Some("owner@example.com"));
        let cookie = create_test_session(&rt, "Owner", "owner@example.com", true, true).await;

        // 405 on unknown HTTP method & non-GET workout flattened/export routes
        let bad_method = rt
            .req(
                HttpMethod::Other,
                "https://paincave.test/api/health",
                vec![],
                vec![],
            )
            .await;
        assert_eq!(bad_method.status, 405);

        let bad_export = rt
            .req(
                HttpMethod::Post,
                "https://paincave.test/api/workouts/w1/flattened",
                vec![("Cookie", &cookie)],
                vec![],
            )
            .await;
        assert_eq!(bad_export.status, 405);

        // 413 on oversized general API payload (>512 KiB)
        let huge = vec![b'a'; 600 * 1024];
        let too_big = rt
            .req(
                HttpMethod::Post,
                "https://paincave.test/api/workouts",
                vec![("Cookie", &cookie), ("Content-Type", "application/json")],
                huge,
            )
            .await;
        assert_eq!(too_big.status, 413);

        // MCP batch > 20 rejected
        let batch_items: Vec<_> = (0..21)
            .map(|i| json!({ "jsonrpc": "2.0", "id": i, "method": "ping" }))
            .collect();
        let mcp_batch = rt
            .json_req(
                HttpMethod::Post,
                "https://paincave.test/mcp",
                vec![(
                    "Authorization",
                    &format!("Bearer {}", crate::common::TEST_MCP_TOKEN),
                )],
                &json!(batch_items),
            )
            .await;
        assert_eq!(mcp_batch.status, 400);

        // Unsafe DCR redirect_uri rejected
        for bad_uri in [
            "javascript:alert(1)",
            "http://evil.example/cb",
            "https://user:pass@evil.example/cb",
            "https://client.example/cb#frag",
        ] {
            let bad_dcr = rt
                .json_req(
                    HttpMethod::Post,
                    "https://paincave.test/oauth/register",
                    vec![],
                    &json!({ "redirect_uris": [bad_uri] }),
                )
                .await;
            assert_eq!(bad_dcr.status, 400, "uri {bad_uri} should fail");
        }

        // Google OAuth: state cookie required, email_verified == Some(true) required,
        // existing un-allowlisted user blocked, and unused Google tokens stored as NULL
        let social = rt
            .json_req(
                HttpMethod::Post,
                "https://paincave.test/api/auth/sign-in/social",
                vec![("Origin", "https://paincave.test")],
                &json!({
                    "provider": "google",
                    "callbackURL": "/#overview",
                    "errorCallbackURL": "/",
                }),
            )
            .await;
        assert_eq!(social.status, 200);
        let oauth_state_cookie = social
            .header_all("Set-Cookie")
            .into_iter()
            .find_map(|h| h.split(';').next().map(str::trim))
            .filter(|kv| kv.starts_with("__Secure-paincave_oauth_state="))
            .unwrap_or("")
            .to_owned();
        assert!(!oauth_state_cookie.is_empty());

        let auth_url_str = resp_val(&social)["url"].as_str().unwrap_or("").to_owned();
        let state_param = url::Url::parse(&auth_url_str)
            .ok()
            .and_then(|u| {
                u.query_pairs()
                    .find(|(k, _)| k == "state")
                    .map(|(_, v)| v.into_owned())
            })
            .unwrap_or_default();

        // Missing cookie -> 400
        let missing_cookie_cb = rt
            .req(
                HttpMethod::Get,
                &format!(
                    "https://paincave.test/api/auth/callback/google?code=c1&state={}",
                    paincave_worker::runtime::pct_encode(&state_param)
                ),
                vec![],
                vec![],
            )
            .await;
        assert_eq!(missing_cookie_cb.status, 400);

        // Mock Google token + userinfo with verified=false first
        let social2 = rt
            .json_req(
                HttpMethod::Post,
                "https://paincave.test/api/auth/sign-in/social",
                vec![("Origin", "https://paincave.test")],
                &json!({ "provider": "google" }),
            )
            .await;
        let state_cookie_2 = social2
            .header_all("Set-Cookie")
            .into_iter()
            .find_map(|h| h.split(';').next().map(str::trim))
            .filter(|kv| kv.starts_with("__Secure-paincave_oauth_state="))
            .unwrap_or("")
            .to_owned();
        let state_2 = url::Url::parse(resp_val(&social2)["url"].as_str().unwrap_or(""))
            .ok()
            .and_then(|u| {
                u.query_pairs()
                    .find(|(k, _)| k == "state")
                    .map(|(_, v)| v.into_owned())
            })
            .unwrap_or_default();

        let verified_flag = std::rc::Rc::new(std::cell::Cell::new(false));
        let vf = std::rc::Rc::clone(&verified_flag);
        rt.set_http_mock(move |req| {
            if req.url == "https://oauth2.googleapis.com/token" {
                return HttpResponseOut {
                    status: 200,
                    headers: vec![("Content-Type".to_owned(), "application/json".to_owned())],
                    body: serde_json::to_vec(&json!({
                        "access_token": "google-secret-access",
                        "refresh_token": "google-secret-refresh",
                        "id_token": "google-secret-id",
                        "scope": "openid email profile",
                    }))
                    .unwrap_or_default(),
                };
            }
            if req.url == "https://openidconnect.googleapis.com/v1/userinfo" {
                let verified_field = if vf.get() {
                    json!(true)
                } else {
                    serde_json::Value::Null
                };
                return HttpResponseOut {
                    status: 200,
                    headers: vec![("Content-Type".to_owned(), "application/json".to_owned())],
                    body: serde_json::to_vec(&json!({
                        "sub": "google-sub-1",
                        "email": "owner@example.com",
                        "email_verified": verified_field,
                        "name": "Owner",
                    }))
                    .unwrap_or_default(),
                };
            }
            HttpResponseOut {
                status: 404,
                headers: vec![],
                body: vec![],
            }
        });

        let unverified_cb = rt
            .req(
                HttpMethod::Get,
                &format!(
                    "https://paincave.test/api/auth/callback/google?code=c2&state={}",
                    paincave_worker::runtime::pct_encode(&state_2)
                ),
                vec![("Cookie", &state_cookie_2)],
                vec![],
            )
            .await;
        assert_eq!(unverified_cb.status, 302);
        assert!(
            unverified_cb
                .header("Location")
                .unwrap_or("")
                .contains("email_not_verified")
        );

        // Verified callback succeeds and stores NULL Google tokens
        verified_flag.set(true);
        let social3 = rt
            .json_req(
                HttpMethod::Post,
                "https://paincave.test/api/auth/sign-in/social",
                vec![("Origin", "https://paincave.test")],
                &json!({ "provider": "google", "callbackURL": "/#ok" }),
            )
            .await;
        let state_cookie_3 = social3
            .header_all("Set-Cookie")
            .into_iter()
            .find_map(|h| h.split(';').next().map(str::trim))
            .filter(|kv| kv.starts_with("__Secure-paincave_oauth_state="))
            .unwrap_or("")
            .to_owned();
        let state_3 = url::Url::parse(resp_val(&social3)["url"].as_str().unwrap_or(""))
            .ok()
            .and_then(|u| {
                u.query_pairs()
                    .find(|(k, _)| k == "state")
                    .map(|(_, v)| v.into_owned())
            })
            .unwrap_or_default();

        let ok_cb = rt
            .req(
                HttpMethod::Get,
                &format!(
                    "https://paincave.test/api/auth/callback/google?code=c3&state={}",
                    paincave_worker::runtime::pct_encode(&state_3)
                ),
                vec![("Cookie", &state_cookie_3)],
                vec![],
            )
            .await;
        assert_eq!(ok_cb.status, 302);
        assert_eq!(ok_cb.header("Location"), Some("/#ok"));

        let acct = rt
            .db_first(
                "SELECT accessToken, refreshToken, idToken FROM account WHERE providerId = 'google'",
                &[],
            )
            .await
            .ok()
            .flatten()
            .unwrap_or_default();
        assert_eq!(acct.get("accessToken"), Some(&serde_json::Value::Null));
        assert_eq!(acct.get("refreshToken"), Some(&serde_json::Value::Null));
        assert_eq!(acct.get("idToken"), Some(&serde_json::Value::Null));

        // get-session omits raw session token
        let gs = rt
            .req(
                HttpMethod::Get,
                "https://paincave.test/api/auth/get-session",
                vec![("Cookie", &cookie)],
                vec![],
            )
            .await;
        assert_eq!(gs.status, 200);
        assert!(resp_val(&gs)["session"].get("token").is_none());

        // DCR eviction preserves active clients with valid non-revoked tokens
        let active_client_id = "mcp_active_protected_client";
        let _ = rt
            .db_run(
                "INSERT INTO mcp_oauth_clients (client_id, client_name, redirect_uris_json, token_endpoint_auth_method, created_at)
                 VALUES (?, 'Active Client', '[\"https://client.example/cb\"]', 'none', '2000-01-01T00:00:00Z')",
                &[SqlVal::from(active_client_id)],
            )
            .await;
        let _ = rt
            .db_run(
                "INSERT INTO mcp_oauth_tokens (token_hash, refresh_token_hash, user_id, client_id, scope, expires_at, refresh_expires_at, revoked, created_at)
                 VALUES ('tok_hash_active', 'ref_hash_active', 'default_owner', ?, 'mcp:tools', 4102444800, 4102444800, 0, '2026-01-01T00:00:00Z')",
                &[SqlVal::from(active_client_id)],
            )
            .await;
        for i in 0..55 {
            let _ = rt
                .json_req(
                    HttpMethod::Post,
                    "https://paincave.test/oauth/register",
                    vec![],
                    &json!({ "client_name": format!("Temp {i}"), "redirect_uris": ["https://client.example/cb"] }),
                )
                .await;
        }
        let still_exists = rt
            .db_first(
                "SELECT client_id FROM mcp_oauth_clients WHERE client_id = ?",
                &[SqlVal::from(active_client_id)],
            )
            .await
            .ok()
            .flatten();
        assert!(still_exists.is_some());
    });
}
