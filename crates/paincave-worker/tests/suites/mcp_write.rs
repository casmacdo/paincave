use chrono::{Datelike, NaiveDate};
use paincave_core::crypto::sha256_base64url;
use paincave_worker::runtime::{HttpMethod, Runtime, pct_encode, shift_day, today_utc_day};
use serde_json::{Value, json};
use url::Url;

use crate::common::{
    TEST_MCP_TOKEN, create_test_session, mcp_call, resp_text, resp_val, run_local,
};

fn next_weekday_from(start: &str, target: chrono::Weekday) -> String {
    let mut cur = start.to_owned();
    for _ in 0..8 {
        if let Ok(nd) = NaiveDate::parse_from_str(&cur, "%Y-%m-%d")
            && nd.weekday() == target
        {
            return cur;
        }
        cur = shift_day(&cur, 1).unwrap_or(cur);
    }
    cur
}

#[test]
fn enforces_guardrails_dry_run_block_constraints_and_projected_tsb() {
    run_local(|rt| async move {
        let unsafe_w = mcp_call(
            &rt,
            TEST_MCP_TOKEN,
            "create_workout",
            json!({
                "spec": {
                    "schema_version": 1,
                    "name": "Dangerous Workout",
                    "steps": [{ "type": "steady", "duration_s": 360, "target_ftp": 1.75 }],
                }
            }),
        )
        .await;
        assert_eq!(unsafe_w["isError"], json!(true));
        assert!(
            unsafe_w["content"][0]["text"]
                .as_str()
                .unwrap_or("")
                .contains("guardrails")
        );

        let valid_spec = json!({
            "schema_version": 1,
            "name": "Z2 Endurance",
            "category": "endurance",
            "steps": [{ "type": "steady", "duration_s": 3600, "target_ftp": 0.68 }],
        });

        let dry = mcp_call(
            &rt,
            TEST_MCP_TOKEN,
            "create_workout",
            json!({ "spec": valid_spec, "dry_run": true }),
        )
        .await;
        assert_eq!(dry["isError"], json!(false));
        assert_eq!(dry["structuredContent"]["dry_run"], json!(true));
        assert!(
            dry["structuredContent"]["predicted"]["tss"]
                .as_f64()
                .unwrap_or(0.0)
                > 30.0
        );

        let persisted = mcp_call(
            &rt,
            TEST_MCP_TOKEN,
            "create_workout",
            json!({ "spec": valid_spec }),
        )
        .await;
        assert_eq!(persisted["isError"], json!(false));
        let workout_id = persisted["structuredContent"]["workout_id"]
            .as_str()
            .unwrap_or("")
            .to_owned();

        let today = today_utc_day(rt.as_ref());
        let upcoming_mon = next_weekday_from(&today, chrono::Weekday::Mon);
        let upcoming_wed = shift_day(&upcoming_mon, 2).unwrap_or_else(|| upcoming_mon.clone());

        let blk = mcp_call(
            &rt,
            TEST_MCP_TOKEN,
            "upsert_training_block",
            json!({
                "name": "Dynamic Test Block",
                "phase": "base",
                "start_date": today,
                "weekly_hours_target": 7.5,
                "constraints": { "mon": "rest" },
                "active": true,
            }),
        )
        .await;
        assert_eq!(blk["isError"], json!(false));

        // Schedule on Monday (rest day warning + projected PMC)
        let sched = mcp_call(
            &rt,
            TEST_MCP_TOKEN,
            "schedule_workout",
            json!({
                "scheduled_date": upcoming_mon,
                "workout_id": workout_id,
                "coach_rationale": "Checking rest constraint",
            }),
        )
        .await;
        assert_eq!(sched["isError"], json!(false));
        assert!(
            !sched["structuredContent"]["warnings"]
                .as_array()
                .map(Vec::is_empty)
                .unwrap_or(true)
        );
        assert!(sched["structuredContent"]["projected_pmc_on_date"].is_object());

        let session_id = sched["structuredContent"]["session_id"]
            .as_str()
            .unwrap_or("")
            .to_owned();

        let moved = mcp_call(
            &rt,
            TEST_MCP_TOKEN,
            "move_or_cancel_session",
            json!({ "session_id": session_id, "action": "move", "new_date": upcoming_wed }),
        )
        .await;
        assert_eq!(moved["isError"], json!(false));
        assert_eq!(moved["structuredContent"]["new_date"], json!(upcoming_wed));
        assert!(
            moved["structuredContent"]["warnings"].is_array(),
            "move response should include schedule warnings"
        );

        let note = mcp_call(
            &rt,
            TEST_MCP_TOKEN,
            "save_coaching_note",
            json!({ "category": "schedule", "content": "No intervals on Mondays" }),
        )
        .await;
        let note_id = note["structuredContent"]["note"]["id"]
            .as_str()
            .unwrap_or("")
            .to_owned();
        let arch = mcp_call(
            &rt,
            TEST_MCP_TOKEN,
            "archive_coaching_note",
            json!({ "note_id": note_id }),
        )
        .await;
        assert_eq!(arch["isError"], json!(false));
    });
}

#[test]
fn update_dry_run_requires_existing_workout_and_unknown_fields_fail_loudly() {
    run_local(|rt| async move {
        let missing = mcp_call(
            &rt,
            TEST_MCP_TOKEN,
            "update_workout",
            json!({
                "workout_id": "00000000-0000-0000-0000-000000000000",
                "dry_run": true,
                "spec": {
                    "schema_version": 1,
                    "sport": "cycling",
                    "name": "Should not pass",
                    "category": "endurance",
                    "steps": [{ "type": "steady", "duration_s": 600, "target_ftp": 0.68 }]
                }
            }),
        )
        .await;
        assert_eq!(missing["isError"], json!(true));
        assert!(
            missing["content"][0]["text"]
                .as_str()
                .unwrap_or("")
                .contains("Workout not found")
        );

        let unknown = mcp_call(
            &rt,
            TEST_MCP_TOKEN,
            "create_workout",
            json!({
                "dry_run": true,
                "spec": {
                    "schema_version": 1,
                    "sport": "running",
                    "name": "Unknown target",
                    "category": "intervals",
                    "steps": [{ "type": "interval", "duration_s": 300, "target_zone": 5 }]
                }
            }),
        )
        .await;
        assert_eq!(unknown["isError"], json!(true));
        assert!(
            unknown["content"][0]["text"]
                .as_str()
                .unwrap_or("")
                .contains("target_zone")
        );
    });
}

#[test]
fn oauth21_pkce_dcr_consent_and_refresh_token_rotation() {
    run_local(|rt| async move {
        let verifier = "mobile-pkce-verifier-0123456789abcdefghijklmnopqrstuvwxyz";
        let challenge = sha256_base64url(verifier.as_bytes());

        let prm = resp_val(
            &rt.req(
                HttpMethod::Get,
                "https://paincave.test/.well-known/oauth-protected-resource",
                vec![],
                vec![],
            )
            .await,
        );
        assert_eq!(prm["resource"], json!("https://paincave.test/mcp"));
        assert_eq!(
            prm["authorization_servers"],
            json!(["https://paincave.test"])
        );

        let asm = resp_val(
            &rt.req(
                HttpMethod::Get,
                "https://paincave.test/.well-known/oauth-authorization-server",
                vec![],
                vec![],
            )
            .await,
        );
        assert_eq!(
            asm["registration_endpoint"],
            json!("https://paincave.test/oauth/register")
        );
        assert_eq!(asm["code_challenge_methods_supported"], json!(["S256"]));

        let redirect_uri = "https://claude.ai/api/mcp/auth_callback";
        let reg = rt
            .json_req(
                HttpMethod::Post,
                "https://paincave.test/oauth/register",
                vec![],
                &json!({ "client_name": "Claude Mobile", "redirect_uris": [redirect_uri] }),
            )
            .await;
        assert_eq!(reg.status, 201);
        let client_id = resp_val(&reg)["client_id"]
            .as_str()
            .unwrap_or("")
            .to_owned();

        let bad_redir = rt
            .req(
                HttpMethod::Get,
                &format!(
                    "https://paincave.test/oauth/authorize?response_type=code&client_id={client_id}&redirect_uri={}&code_challenge={challenge}&code_challenge_method=S256",
                    pct_encode("https://evil.example/cb")
                ),
                vec![],
                vec![],
            )
            .await;
        assert_eq!(bad_redir.status, 400);

        let bad_challenge = rt
            .req(
                HttpMethod::Get,
                &format!(
                    "https://paincave.test/oauth/authorize?response_type=code&client_id={client_id}&redirect_uri={}&code_challenge=short&code_challenge_method=S256",
                    pct_encode(redirect_uri)
                ),
                vec![],
                vec![],
            )
            .await;
        assert_eq!(bad_challenge.status, 400);

        let bad_scope = rt
            .req(
                HttpMethod::Get,
                &format!(
                    "https://paincave.test/oauth/authorize?response_type=code&client_id={client_id}&redirect_uri={}&code_challenge={challenge}&code_challenge_method=S256&scope=admin",
                    pct_encode(redirect_uri)
                ),
                vec![],
                vec![],
            )
            .await;
        assert_eq!(bad_scope.status, 400);

        let cookie =
            create_test_session(&rt, "MCP Owner", "mcp-owner@example.com", true, true).await;
        let authz_get = rt
            .req(
                HttpMethod::Get,
                &format!(
                    "https://paincave.test/oauth/authorize?response_type=code&client_id={client_id}&redirect_uri={}&code_challenge={challenge}&code_challenge_method=S256&state=xyz123",
                    pct_encode(redirect_uri)
                ),
                vec![("Cookie", &cookie)],
                vec![],
            )
            .await;
        assert_eq!(authz_get.status, 200);
        let authz_html = resp_text(&authz_get);
        assert!(authz_html.contains("Claude Mobile"));
        let csrf_token = authz_html
            .split("name=\"csrf_token\" value=\"")
            .nth(1)
            .and_then(|rest| rest.split('"').next())
            .unwrap_or("")
            .to_owned();
        assert!(!csrf_token.is_empty());

        let form_body = format!(
            "client_id={client_id}&redirect_uri={}&state=xyz123&code_challenge={challenge}&code_challenge_method=S256&scope=mcp%3Atools&csrf_token={}",
            pct_encode(redirect_uri),
            pct_encode(&csrf_token),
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

        let approve = rt
            .req(
                HttpMethod::Post,
                "https://paincave.test/oauth/authorize",
                vec![
                    ("Content-Type", "application/x-www-form-urlencoded"),
                    ("Origin", "https://paincave.test"),
                    ("Cookie", &cookie),
                ],
                form_body.into_bytes(),
            )
            .await;
        assert_eq!(approve.status, 302);
        let loc_url = Url::parse(approve.header("Location").unwrap_or("")).ok();
        let auth_code = loc_url
            .as_ref()
            .and_then(|u| {
                u.query_pairs()
                    .find(|(k, _)| k == "code")
                    .map(|(_, v)| v.into_owned())
            })
            .unwrap_or_default();
        assert!(auth_code.len() > 20);
        let state_out = loc_url.as_ref().and_then(|u| {
            u.query_pairs()
                .find(|(k, _)| k == "state")
                .map(|(_, v)| v.into_owned())
        });
        assert_eq!(state_out.as_deref(), Some("xyz123"));

        let bad_token = rt
            .req(
                HttpMethod::Post,
                "https://paincave.test/oauth/token",
                vec![("Content-Type", "application/x-www-form-urlencoded")],
                format!(
                    "grant_type=authorization_code&code={auth_code}&redirect_uri={}&client_id={client_id}&code_verifier=wrong-verifier",
                    pct_encode(redirect_uri)
                )
                .into_bytes(),
            )
            .await;
        assert_eq!(bad_token.status, 400);
        assert_eq!(resp_val(&bad_token)["error"], json!("invalid_request"));

        let unsupported = rt
            .req(
                HttpMethod::Post,
                "https://paincave.test/oauth/token",
                vec![("Content-Type", "application/x-www-form-urlencoded")],
                b"grant_type=client_credentials".to_vec(),
            )
            .await;
        assert_eq!(unsupported.status, 400);
        assert_eq!(
            resp_val(&unsupported)["error"],
            json!("unsupported_grant_type")
        );

        let tok_body = format!(
            "grant_type=authorization_code&code={auth_code}&redirect_uri={}&client_id={client_id}&code_verifier={verifier}",
            pct_encode(redirect_uri)
        );
        let tok_res = rt
            .req(
                HttpMethod::Post,
                "https://paincave.test/oauth/token",
                vec![("Content-Type", "application/x-www-form-urlencoded")],
                tok_body.as_bytes().to_vec(),
            )
            .await;
        assert_eq!(tok_res.status, 200);
        let tok_val = resp_val(&tok_res);
        assert_eq!(tok_val["token_type"], json!("Bearer"));
        let access_1 = tok_val["access_token"].as_str().unwrap_or("").to_owned();
        let refresh_1 = tok_val["refresh_token"].as_str().unwrap_or("").to_owned();

        // Single-use code replay rejected
        let replay = rt
            .req(
                HttpMethod::Post,
                "https://paincave.test/oauth/token",
                vec![("Content-Type", "application/x-www-form-urlencoded")],
                tok_body.into_bytes(),
            )
            .await;
        assert_eq!(replay.status, 400);
        assert_eq!(resp_val(&replay)["error"], json!("invalid_grant"));

        let mcp1 = mcp_call(&rt, &access_1, "get_athlete_context", json!({})).await;
        assert_eq!(mcp1["isError"], json!(false));

        // Refresh rotates tokens & revokes old access_token
        let refresh_res = rt
            .req(
                HttpMethod::Post,
                "https://paincave.test/oauth/token",
                vec![("Content-Type", "application/x-www-form-urlencoded")],
                format!("grant_type=refresh_token&refresh_token={refresh_1}&client_id={client_id}")
                    .into_bytes(),
            )
            .await;
        assert_eq!(refresh_res.status, 200);
        let rotated = resp_val(&refresh_res);
        let access_2 = rotated["access_token"].as_str().unwrap_or("").to_owned();
        assert_ne!(access_2, access_1);

        let old_ping = rt
            .json_req(
                HttpMethod::Post,
                "https://paincave.test/mcp",
                vec![("Authorization", &format!("Bearer {access_1}"))],
                &json!({ "jsonrpc": "2.0", "id": 1, "method": "ping" }),
            )
            .await;
        assert_eq!(old_ping.status, 401);

        let mcp2 = mcp_call(&rt, &access_2, "get_athlete_context", json!({})).await;
        assert_eq!(mcp2["isError"], json!(false));

        let refresh_replay = rt
            .req(
                HttpMethod::Post,
                "https://paincave.test/oauth/token",
                vec![("Content-Type", "application/x-www-form-urlencoded")],
                format!("grant_type=refresh_token&refresh_token={refresh_1}&client_id={client_id}")
                    .into_bytes(),
            )
            .await;
        assert_eq!(refresh_replay.status, 400);
        assert_eq!(resp_val(&refresh_replay)["error"], json!("invalid_grant"));

        let rotated_after_replay = rt
            .json_req(
                HttpMethod::Post,
                "https://paincave.test/mcp",
                vec![("Authorization", &format!("Bearer {access_2}"))],
                &json!({ "jsonrpc": "2.0", "id": 1, "method": "ping" }),
            )
            .await;
        assert_eq!(rotated_after_replay.status, 401);
    });
}

#[test]
fn workout_spec_schema_describes_repeat_steps_and_per_type_atomic_variants() {
    run_local(|rt| async move {
        let list = resp_val(
            &rt.json_req(
                HttpMethod::Post,
                "https://paincave.test/mcp",
                vec![("Authorization", &format!("Bearer {TEST_MCP_TOKEN}"))],
                &json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }),
            )
            .await,
        );
        let tools = list["result"]["tools"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        let create = tools.iter().find(|t| t["name"] == json!("create_workout"));
        let variants = create
            .map(|t| t["inputSchema"]["properties"]["spec"]["oneOf"].clone())
            .unwrap_or_default();
        let (cycling, running, strength) = (&variants[0], &variants[1], &variants[2]);

        let cycling_steps = cycling["properties"]["steps"]["items"]["oneOf"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        assert_eq!(cycling_steps.len(), 5, "repeat + 4 atomic variants");
        let repeat = &cycling_steps[0];
        let inner = repeat["properties"]["steps"]["items"]["oneOf"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        assert_eq!(inner.len(), 4);
        let steady = &inner[0];
        assert_eq!(steady["properties"]["type"]["const"], json!("steady"));
        assert_eq!(steady["additionalProperties"], json!(false));
        assert!(steady["properties"].get("grade_pct").is_none());
        let slope = &inner[2];
        assert!(
            slope["required"]
                .as_array()
                .is_some_and(|r| r.contains(&json!("grade_pct")))
        );

        let run_repeat_items =
            &running["properties"]["steps"]["items"]["oneOf"][0]["properties"]["steps"]["items"];
        assert_eq!(run_repeat_items["additionalProperties"], json!(false));
        assert!(run_repeat_items["properties"].get("pace_zone").is_some());

        assert_eq!(
            strength["properties"]["blocks"]["items"]["properties"]["exercises"]["items"]["properties"]
                ["rest_s"]["minimum"],
            json!(0)
        );
    });
}

#[test]
fn internal_tool_failures_are_sanitized_while_input_errors_stay_informative() {
    run_local(|rt| async move {
        let missing = mcp_call(
            &rt,
            TEST_MCP_TOKEN,
            "archive_workout",
            json!({ "workout_id": "does-not-exist" }),
        )
        .await;
        assert_eq!(missing["isError"], json!(true));
        assert!(resp_text_of(&missing).contains("Workout not found: does-not-exist"));

        let broken = rt.db_run("DROP TABLE planned_sessions", &[]).await;
        assert!(broken.is_ok());
        let internal = mcp_call(
            &rt,
            TEST_MCP_TOKEN,
            "move_or_cancel_session",
            json!({ "session_id": "s1", "action": "delete" }),
        )
        .await;
        assert_eq!(internal["isError"], json!(true));
        let text = resp_text_of(&internal);
        assert_eq!(text, "Internal error while processing the request");
    });
}

fn resp_text_of(res: &Value) -> String {
    res["content"][0]["text"].as_str().unwrap_or("").to_owned()
}
