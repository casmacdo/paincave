use std::cell::RefCell;
use std::rc::Rc;

use paincave_worker::multipart::{MultipartBuilder, parse_multipart};
use paincave_worker::runtime::{
    HttpMethod, HttpResponseOut, Runtime, SqlVal, now_unix_s, today_utc_day,
};
use serde_json::{Value, json};

use crate::common::{TEST_BRIDGE_TOKEN, create_test_session, resp_val, run_local};

fn build_virtual_gps_fit_bytes() -> Vec<u8> {
    let mut data = Vec::new();
    let deg_to_semi = |deg: f64| -> i32 { ((deg / 180.0) * 2_147_483_648.0).round() as i32 };

    // Def local 0 -> global 20 (record): timestamp(253,4), lat(0,4), lon(1,4), alt(2,2), power(7,2)
    data.extend_from_slice(&[0x40, 0x00, 0x00, 20, 0, 5]);
    data.extend_from_slice(&[253, 4, 0x86, 0, 4, 0x85, 1, 4, 0x85, 2, 2, 0x84, 7, 2, 0x84]);

    let pts: [(f64, f64, f64); 3] = [
        (45.0, 6.0, 500.0),
        (45.001, 6.0, 508.0),
        (45.002, 6.0, 516.0),
    ];
    for (idx, (lat, lon, ele)) in pts.iter().enumerate() {
        data.push(0x00);
        data.extend_from_slice(&(1_100_000_000u32 + idx as u32).to_le_bytes());
        data.extend_from_slice(&deg_to_semi(*lat).to_le_bytes());
        data.extend_from_slice(&deg_to_semi(*lon).to_le_bytes());
        let alt_enc = ((*ele + 500.0) * 5.0).round() as u16;
        data.extend_from_slice(&alt_enc.to_le_bytes());
        data.extend_from_slice(&230u16.to_le_bytes());
    }

    // Def local 1 -> global 18 (session): start_time(2,4), sub_sport(6,1)=58(virtual_activity)
    data.extend_from_slice(&[0x41, 0x00, 0x00, 18, 0, 2, 2, 4, 0x86, 6, 1, 0x00]);
    data.push(0x01);
    data.extend_from_slice(&1_100_000_000u32.to_le_bytes());
    data.push(58);

    let mut out = vec![0u8; 14];
    out[0] = 14;
    out[1] = 0x20;
    out[2..4].copy_from_slice(&21126u16.to_le_bytes());
    out[4..8].copy_from_slice(&(data.len() as u32).to_le_bytes());
    out[8..12].copy_from_slice(b".FIT");
    out.extend_from_slice(&data);
    out.extend_from_slice(&[0u8, 0u8]);
    out
}

#[test]
fn lists_no_shipped_presets_duplicates_and_deletes_user_routes() {
    run_local(|rt| async move {
        let unauth = rt
            .req(
                HttpMethod::Get,
                "https://paincave.test/api/routes",
                vec![],
                vec![],
            )
            .await;
        assert_eq!(unauth.status, 401);

        let cookie =
            create_test_session(&rt, "Routes Owner", "routes-owner@example.com", true, true).await;

        let list0 = resp_val(
            &rt.req(
                HttpMethod::Get,
                "https://paincave.test/api/routes",
                vec![("Cookie", &cookie)],
                vec![],
            )
            .await,
        );
        let arr = list0["routes"].as_array().cloned().unwrap_or_default();
        assert!(arr.iter().all(|r| r["is_preset"] != json!(true)));

        let preset = rt
            .req(
                HttpMethod::Get,
                "https://paincave.test/api/routes/preset-alpine-climb",
                vec![("Cookie", &cookie)],
                vec![],
            )
            .await;
        assert_eq!(preset.status, 404);

        let gpx_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<gpx version="1.1">
  <trk><name>Col du Test</name><trkseg>
    <trkpt lat="45.1000" lon="6.1000"><ele>900</ele></trkpt>
    <trkpt lat="45.1010" lon="6.1000"><ele>909</ele></trkpt>
    <trkpt lat="45.1020" lon="6.1000"><ele>918</ele></trkpt>
  </trkseg></trk>
</gpx>"#;

        let create = rt
            .json_req(
                HttpMethod::Post,
                "https://paincave.test/api/routes/gpx",
                vec![("Cookie", &cookie)],
                &json!({ "gpx_xml": gpx_xml }),
            )
            .await;
        assert_eq!(create.status, 201);
        let c_val = resp_val(&create);
        let route_id = c_val["route"]["id"].as_str().unwrap_or("").to_owned();
        assert_eq!(c_val["route"]["name"], json!("Col du Test"));
        assert!(c_val["route"]["distance_m"].as_f64().unwrap_or(0.0) > 200.0);
        assert_eq!(c_val["points"].as_array().map(Vec::len), Some(3));

        let fetched = resp_val(
            &rt.req(
                HttpMethod::Get,
                &format!("https://paincave.test/api/routes/{route_id}"),
                vec![("Cookie", &cookie)],
                vec![],
            )
            .await,
        );
        assert_eq!(fetched["points"].as_array().map(Vec::len), Some(3));

        let duplicate = rt
            .json_req(
                HttpMethod::Post,
                &format!("https://paincave.test/api/routes/{route_id}/duplicate"),
                vec![("Cookie", &cookie)],
                &json!({
                    "name": "Col du Test Copy",
                    "set_default": true
                }),
            )
            .await;
        assert_eq!(duplicate.status, 201);
        let duplicate_val = resp_val(&duplicate);
        let duplicate_id = duplicate_val["route"]["id"]
            .as_str()
            .unwrap_or("")
            .to_owned();
        assert_eq!(duplicate_val["route"]["name"], json!("Col du Test Copy"));
        assert_eq!(duplicate_val["route"]["is_default"], json!(true));
        assert_eq!(duplicate_val["points"].as_array().map(Vec::len), Some(3));

        let del_preset = rt
            .req(
                HttpMethod::Delete,
                "https://paincave.test/api/routes/preset-alpine-climb",
                vec![("Cookie", &cookie)],
                vec![],
            )
            .await;
        assert_eq!(del_preset.status, 404);

        let del_ok = rt
            .req(
                HttpMethod::Delete,
                &format!("https://paincave.test/api/routes/{route_id}"),
                vec![("Cookie", &cookie)],
                vec![],
            )
            .await;
        assert_eq!(del_ok.status, 200);

        let del_duplicate = rt
            .req(
                HttpMethod::Delete,
                &format!("https://paincave.test/api/routes/{duplicate_id}"),
                vec![("Cookie", &cookie)],
                vec![],
            )
            .await;
        assert_eq!(del_duplicate.status, 200);
    });
}

#[test]
fn extracts_route_from_fit_and_tags_virtual_strava_upload() {
    run_local(|rt| async move {
        let cookie =
            create_test_session(&rt, "Routes Owner", "routes-owner2@example.com", true, true).await;
        let owner = rt
            .db_first("SELECT id FROM user ORDER BY createdAt ASC LIMIT 1", &[])
            .await
            .ok()
            .flatten()
            .and_then(|r| r["id"].as_str().map(ToOwned::to_owned))
            .unwrap_or_else(|| "default_owner".to_owned());

        let future_exp = now_unix_s(rt.as_ref()) + 7200;
        let _ = rt
            .db_run(
                "INSERT OR REPLACE INTO provider_connections
                 (user_id, provider, access_token, refresh_token, expires_at, scope, external_athlete_id, updated_at)
                 VALUES (?, 'strava', 'strava-virtual-token', 'ref-1', ?, 'activity:write,read', '12345', '2026-01-01T00:00:00Z')",
                &[SqlVal::from(owner), SqlVal::from(future_exp)],
            )
            .await;

        let captured_sport: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));
        let captured_trainer: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));
        let cs = Rc::clone(&captured_sport);
        let ctr = Rc::clone(&captured_trainer);

        rt.set_http_mock(move |req| {
            if req.url == "https://www.strava.com/api/v3/uploads" {
                let ct = req
                    .headers
                    .iter()
                    .find(|(k, _)| k.eq_ignore_ascii_case("content-type"))
                    .map(|(_, v)| v.as_str())
                    .unwrap_or("");
                if let Some(body) = req.body.as_deref()
                    && let Ok(parts) = parse_multipart(ct, body)
                {
                    if let Some(st) = parts.iter().find(|p| p.name == "sport_type") {
                        *cs.borrow_mut() = Some(String::from_utf8_lossy(&st.data).into_owned());
                    }
                    if let Some(tr) = parts.iter().find(|p| p.name == "trainer") {
                        *ctr.borrow_mut() = Some(String::from_utf8_lossy(&tr.data).into_owned());
                    }
                }
                return HttpResponseOut {
                    status: 200,
                    headers: vec![("Content-Type".to_owned(), "application/json".to_owned())],
                    body: br#"{"id_str":"7777","activity_id":8888,"status":"ready","error":null}"#
                        .to_vec(),
                };
            }
            HttpResponseOut {
                status: 404,
                headers: vec![],
                body: vec![],
            }
        });

        let golden: Value = serde_json::from_str(include_str!(
            "../../../paincave-core/fixtures/golden-ride.json"
        ))
        .unwrap_or_default();
        let exp = &golden["expected"];
        let th = &golden["thresholds"];
        let ride_uuid = "550e8400-e29b-41d4-a716-446655440777";
        let today = today_utc_day(rt.as_ref());

        let summary = json!({
            "ride_uuid": ride_uuid,
            "name": "HC Virtual Climb",
            "source": "indoor_bridge",
            "started_at": format!("{today}T12:00:00Z"),
            "ride_day": today,
            "duration_s": exp["duration_s"],
            "elapsed_s": exp["elapsed_s"],
            "work_kj": exp["work_kj"],
            "avg_power": exp["avg_power"],
            "np_watts": exp["np_watts"],
            "intensity_factor": exp["intensity_factor"],
            "tss": exp["tss"],
            "variability_index": exp["variability_index"],
            "avg_hr": exp["avg_hr"],
            "max_hr": exp["max_hr"],
            "efficiency_factor": exp["efficiency_factor"],
            "pw_hr_decoupling": exp["pw_hr_decoupling"],
            "hrr_60s": exp["hrr_60s"],
            "time_gt_90_hrmax_s": exp["time_gt_90_hrmax_s"],
            "avg_cadence": exp["avg_cadence"],
            "compliance_pct": 95,
            "power_zones": exp["power_zones"],
            "hr_zones": exp["hr_zones"],
            "quality_flags": exp["quality_flags"],
            "ftp_snapshot": th["ftp_watts"],
            "notes": "SIM climb test",
            "intervals": [],
            "peaks": [],
        });

        let (ct, body) = MultipartBuilder::new()
            .text(
                "summary",
                &serde_json::to_string(&summary).unwrap_or_default(),
            )
            .file(
                "fit",
                "virtual.fit",
                "application/vnd.ant.fit",
                &build_virtual_gps_fit_bytes(),
            )
            .finish();
        let up = rt
            .req(
                HttpMethod::Post,
                "https://paincave.test/api/rides",
                vec![("X-Bridge-Token", TEST_BRIDGE_TOKEN), ("Content-Type", &ct)],
                body,
            )
            .await;
        assert_eq!(up.status, 201);
        rt.flush_background().await;

        let retry = rt
            .req(
                HttpMethod::Post,
                &format!("https://paincave.test/api/strava/retry/{ride_uuid}"),
                vec![("X-Bridge-Token", TEST_BRIDGE_TOKEN)],
                vec![],
            )
            .await;
        assert_eq!(retry.status, 200);
        assert_eq!(captured_sport.borrow().as_deref(), Some("VirtualRide"));
        assert_eq!(captured_trainer.borrow().as_deref(), None);

        let ext = rt
            .req(
                HttpMethod::Post,
                &format!("https://paincave.test/api/routes/from-ride/{ride_uuid}"),
                vec![("Cookie", &cookie)],
                vec![],
            )
            .await;
        assert_eq!(ext.status, 201);
        let ext_val = resp_val(&ext);
        assert_eq!(ext_val["route"]["source"], json!("fit_extract"));
        assert_eq!(ext_val["points"].as_array().map(Vec::len), Some(3));
        assert!(ext_val["route"]["total_ascent_m"].as_f64().unwrap_or(0.0) > 10.0);
    });
}

#[test]
fn edits_trims_and_sets_default_route() {
    run_local(|rt| async move {
        let cookie =
            create_test_session(&rt, "Route Editor", "routes-editor@example.com", true, true).await;

        let def0 = rt
            .req(
                HttpMethod::Get,
                "https://paincave.test/api/routes/default",
                vec![("Cookie", &cookie)],
                vec![],
            )
            .await;
        assert_eq!(def0.status, 404);

        let mut gpx_xml = String::from(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?><gpx version=\"1.1\"><trk><name>Montreal Pro Tour</name><trkseg>",
        );
        for i in 0..25 {
            let lat = 45.0 + (i as f64) * 0.001;
            let elevation = 100.0 + (i as f64);
            gpx_xml.push_str(&format!(
                "<trkpt lat=\"{lat:.4}\" lon=\"-73.6000\"><ele>{elevation:.1}</ele></trkpt>"
            ));
        }
        gpx_xml.push_str("</trkseg></trk></gpx>");

        let create = rt
            .json_req(
                HttpMethod::Post,
                "https://paincave.test/api/routes/gpx",
                vec![("Cookie", &cookie)],
                &json!({
                    "gpx_xml": gpx_xml,
                    "name": "Montreal Pro Tour"
                }),
            )
            .await;
        assert_eq!(create.status, 201);
        let created = resp_val(&create);
        let route_id = created["route"]["id"].as_str().unwrap_or("").to_owned();

        // With no profile override, the Montreal Pro Tour database route is the default.
        let def1 = resp_val(
            &rt.req(
                HttpMethod::Get,
                "https://paincave.test/api/routes/default",
                vec![("Cookie", &cookie)],
                vec![],
            )
            .await,
        );
        assert_eq!(def1["route"]["id"], json!(route_id));

        let copy_res = rt
            .json_req(
                HttpMethod::Post,
                &format!("https://paincave.test/api/routes/{route_id}/duplicate"),
                vec![("Cookie", &cookie)],
                &json!({
                    "name": "Montreal Pro Tour Copy",
                    "loop_route": true,
                    "set_default": true
                }),
            )
            .await;
        assert_eq!(copy_res.status, 201);
        let copy_val = resp_val(&copy_res);
        let copy_id = copy_val["route"]["id"].as_str().unwrap_or("").to_owned();
        assert_eq!(copy_val["route"]["name"], json!("Montreal Pro Tour Copy"));
        assert_eq!(copy_val["route"]["is_default"], json!(true));

        let patch_res = rt
            .json_req(
                HttpMethod::Patch,
                &format!("https://paincave.test/api/routes/{copy_id}"),
                vec![("Cookie", &cookie)],
                &json!({
                    "name": "Montreal Pro Tour Sprint",
                    "loop_route": false
                }),
            )
            .await;
        assert_eq!(patch_res.status, 200);
        let patched = resp_val(&patch_res);
        assert_eq!(patched["route"]["name"], json!("Montreal Pro Tour Sprint"));
        assert_eq!(patched["route"]["loop_route"], json!(false));

        let set_def = rt
            .req(
                HttpMethod::Post,
                &format!("https://paincave.test/api/routes/{route_id}/default"),
                vec![("Cookie", &cookie)],
                vec![],
            )
            .await;
        assert_eq!(set_def.status, 200);
        let def2 = resp_val(
            &rt.req(
                HttpMethod::Get,
                "https://paincave.test/api/routes/default",
                vec![("Cookie", &cookie)],
                vec![],
            )
            .await,
        );
        assert_eq!(def2["route"]["id"], json!(route_id));
    });
}
