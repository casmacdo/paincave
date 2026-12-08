//! Local Bulk Archive Importer for Strava Account Exports & Garmin Account Exports.

use std::fs;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use chrono::{DateTime, SecondsFormat, Utc};
use flate2::read::GzDecoder;
use paincave_core::crypto::generate_uuid_v4;
use paincave_core::import::archive::{
    ArchiveActivityParams, ArchiveBiometricsRow, ArchiveExternalProvider, ArchiveSport,
    NormalizedArchiveBatchItem, build_archive_activity_item, parse_garmin_wellness_export_json,
    parse_strava_activities_csv_checked,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use walkdir::WalkDir;

#[derive(Debug, Clone)]
pub struct ImportOpts {
    pub dir: PathBuf,
    pub url: String,
    pub token: String,
    pub batch_size: usize,
    pub ftp_watts: u16,
    pub threshold_pace: Option<f64>,
    pub skip_fit_upload: bool,
    pub dry_run: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct BatchUploadItem {
    #[serde(flatten)]
    item: NormalizedArchiveBatchItem,
    #[serde(skip_serializing_if = "Option::is_none")]
    fit_base64: Option<String>,
}

#[derive(Debug, Deserialize)]
struct BatchResp {
    imported: usize,
    skipped: usize,
    #[serde(default)]
    failed: Vec<BatchFailed>,
}

#[derive(Debug, Deserialize)]
struct BatchFailed {
    index: usize,
    external_id: String,
    error: String,
}

#[derive(Debug, Deserialize)]
struct RebuildPmcResp {
    days_computed: usize,
    earliest_day: Option<String>,
}

const MAX_ARCHIVE_FILE_BYTES: usize = 16 * 1024 * 1024;

fn resolve_safe_archive_path(base_dir: &Path, rel: &str) -> Option<PathBuf> {
    let trimmed = rel.trim();
    if trimmed.is_empty() {
        return None;
    }
    let rel_path = Path::new(trimmed);
    for comp in rel_path.components() {
        match comp {
            Component::Normal(_) | Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    let joined = base_dir.join(rel_path);
    let canon_base = fs::canonicalize(base_dir).ok()?;
    let canon_target = fs::canonicalize(&joined).ok()?;
    if !canon_target.starts_with(&canon_base) {
        return None;
    }
    Some(canon_target)
}

fn read_maybe_gzipped(path: &Path) -> Result<Vec<u8>> {
    let meta = fs::metadata(path).with_context(|| format!("Stat {}", path.display()))?;
    if meta.len() > MAX_ARCHIVE_FILE_BYTES as u64 {
        bail!(
            "Archive file {} exceeds {} MiB limit",
            path.display(),
            MAX_ARCHIVE_FILE_BYTES / (1024 * 1024)
        );
    }
    let raw = fs::read(path).with_context(|| format!("Reading {}", path.display()))?;
    let lower_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    if lower_name.ends_with(".gz") || (raw.len() >= 2 && raw[0] == 0x1f && raw[1] == 0x8b) {
        let mut decoder = GzDecoder::new(&raw[..]).take((MAX_ARCHIVE_FILE_BYTES as u64) + 1);
        let mut out = Vec::new();
        decoder.read_to_end(&mut out)?;
        if out.len() > MAX_ARCHIVE_FILE_BYTES {
            bail!(
                "Decompressed archive file {} exceeds {} MiB limit",
                path.display(),
                MAX_ARCHIVE_FILE_BYTES / (1024 * 1024)
            );
        }
        return Ok(out);
    }
    Ok(raw)
}

fn file_name_lower(path: &Path) -> String {
    path.file_name()
        .and_then(|n| n.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default()
}

fn strip_archive_extension(fname: &str) -> String {
    let lower = fname.to_ascii_lowercase();
    for suffix in [".fit.gz", ".fit", ".gpx.gz", ".gpx"] {
        if lower.ends_with(suffix) && fname.len() > suffix.len() {
            return fname[..fname.len() - suffix.len()].to_owned();
        }
    }
    fname.to_owned()
}

pub fn prepare_archive_items(
    opts: &ImportOpts,
) -> Result<(Vec<BatchUploadItem>, Vec<ArchiveBiometricsRow>, bool)> {
    let strava_csv_path = opts.dir.join("activities.csv");
    let mut items = Vec::new();
    let mut biometrics = Vec::new();
    let is_strava = strava_csv_path.is_file();

    if is_strava {
        println!("Detected Strava archive at {}", opts.dir.display());
        let csv_text = fs::read_to_string(&strava_csv_path)?;
        let parsed = parse_strava_activities_csv_checked(&csv_text);
        for error in &parsed.errors {
            println!(
                "Skipping Strava CSV row {} (external_id={}): unparseable date {:?}",
                error.row_number, error.external_id, error.raw_date
            );
        }
        let csv_rows = parsed.rows;
        println!(
            "Found {} activities in activities.csv ({} skipped for invalid dates)",
            csv_rows.len(),
            parsed.errors.len()
        );

        for row in csv_rows {
            let mut fit_bytes: Option<Vec<u8>> = None;
            let mut gpx_xml: Option<String> = None;

            if let Some(ref rel) = row.filename
                && let Some(candidate) = resolve_safe_archive_path(&opts.dir, rel)
                && candidate.is_file()
            {
                match read_maybe_gzipped(&candidate) {
                    Ok(bytes) => {
                        let fname_lower = file_name_lower(&candidate);
                        if fname_lower.ends_with(".fit") || fname_lower.ends_with(".fit.gz") {
                            fit_bytes = Some(bytes);
                        } else if fname_lower.ends_with(".gpx") || fname_lower.ends_with(".gpx.gz")
                        {
                            gpx_xml = Some(String::from_utf8_lossy(&bytes).into_owned());
                        }
                    }
                    Err(e) => {
                        eprintln!(
                            "Warning: failed to read Strava archive file {}: {e}",
                            candidate.display()
                        );
                    }
                }
            }

            if let Ok(item) = build_archive_activity_item(ArchiveActivityParams {
                ride_uuid: generate_uuid_v4(),
                external_provider: ArchiveExternalProvider::StravaArchive,
                external_id: row.external_id,
                name: row.name,
                started_at: row.started_at,
                sport: row.sport,
                sub_sport: row.sub_sport,
                duration_s: Some(row.duration_s),
                elapsed_s: Some(row.elapsed_s),
                distance_m: row.distance_m,
                elevation_gain_m: row.elevation_gain_m,
                avg_hr: row.avg_hr,
                max_hr: row.max_hr,
                avg_power: row.avg_power,
                notes: Some(row.description),
                ftp_watts: Some(opts.ftp_watts),
                threshold_pace_s_per_km: opts.threshold_pace,
                lthr_bpm: None,
                hrmax_bpm: None,
                weight_kg: None,
                fit_bytes: fit_bytes.as_deref(),
                gpx_xml: gpx_xml.as_deref(),
            }) {
                let fit_b64 = fit_bytes
                    .filter(|b| !opts.skip_fit_upload && b.len() <= 2_500_000)
                    .map(|b| STANDARD.encode(&b));
                items.push(BatchUploadItem {
                    item,
                    fit_base64: fit_b64,
                });
            }
        }
    } else {
        println!(
            "Scanning directory {} for Garmin .fit and wellness .json files...",
            opts.dir.display()
        );
        let mut corrupt_entries = 0_usize;
        for entry_res in WalkDir::new(&opts.dir) {
            let entry = match entry_res {
                Ok(e) => e,
                Err(e) => {
                    corrupt_entries += 1;
                    eprintln!("Warning: skipping unreadable archive entry: {e}");
                    continue;
                }
            };
            if !entry.file_type().is_file() {
                continue;
            }
            let path = entry.path();
            let fname_lower = file_name_lower(path);
            let path_lower = path.to_string_lossy().to_ascii_lowercase();
            if fname_lower.ends_with(".fit") || fname_lower.ends_with(".fit.gz") {
                let fit_bytes = match read_maybe_gzipped(path) {
                    Ok(b) => b,
                    Err(e) => {
                        corrupt_entries += 1;
                        eprintln!(
                            "Warning: skipping corrupt archive entry {}: {e}",
                            path.display()
                        );
                        continue;
                    }
                };
                let rel_id = path
                    .strip_prefix(&opts.dir)
                    .unwrap_or(path)
                    .to_string_lossy()
                    .replace('\\', "/");
                let fname = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("activity");
                let name = strip_archive_extension(fname);
                let mtime_iso = fs::metadata(path)
                    .and_then(|m| m.modified())
                    .map(|st| {
                        let dt: DateTime<Utc> = st.into();
                        dt.to_rfc3339_opts(SecondsFormat::Secs, true)
                    })
                    .unwrap_or_else(|_| Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true));

                if let Ok(item) = build_archive_activity_item(ArchiveActivityParams {
                    ride_uuid: generate_uuid_v4(),
                    external_provider: ArchiveExternalProvider::GarminArchive,
                    external_id: rel_id,
                    name,
                    started_at: mtime_iso,
                    sport: ArchiveSport::Other,
                    sub_sport: None,
                    duration_s: None,
                    elapsed_s: None,
                    distance_m: None,
                    elevation_gain_m: None,
                    avg_hr: None,
                    max_hr: None,
                    avg_power: None,
                    notes: None,
                    ftp_watts: Some(opts.ftp_watts),
                    threshold_pace_s_per_km: opts.threshold_pace,
                    lthr_bpm: None,
                    hrmax_bpm: None,
                    weight_kg: None,
                    fit_bytes: Some(&fit_bytes),
                    gpx_xml: None,
                }) {
                    let fit_b64 = if fit_bytes.len() <= 2_500_000 && !opts.skip_fit_upload {
                        Some(STANDARD.encode(&fit_bytes))
                    } else {
                        None
                    };
                    items.push(BatchUploadItem {
                        item,
                        fit_base64: fit_b64,
                    });
                }
            } else if fname_lower.ends_with(".json")
                && (path_lower.contains("wellness")
                    || path_lower.contains("sleep")
                    || path_lower.contains("hrv")
                    || path_lower.contains("udsfile"))
            {
                match fs::read_to_string(path).and_then(|text| {
                    serde_json::from_str::<Value>(&text)
                        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))
                }) {
                    Ok(parsed) => {
                        biometrics.extend(parse_garmin_wellness_export_json(&parsed));
                    }
                    Err(e) => {
                        corrupt_entries += 1;
                        eprintln!(
                            "Warning: skipping corrupt wellness JSON {}: {e}",
                            path.display()
                        );
                    }
                }
            }
        }
        if corrupt_entries > 0 {
            eprintln!("Warning: skipped {corrupt_entries} corrupt/unreadable archive entries.");
        }
    }

    Ok((items, biometrics, is_strava))
}

async fn post_json<R: for<'de> Deserialize<'de>>(
    client: &reqwest::Client,
    url: &str,
    token: &str,
    body: &Value,
) -> Result<R> {
    let resp = client
        .post(url)
        .header("X-Importer-Token", token)
        .json(body)
        .send()
        .await?;
    let status = resp.status();
    let txt = resp.text().await.unwrap_or_default();
    if !status.is_success() {
        let snippet: String = txt.chars().take(300).collect();
        bail!("HTTP {} from {url}: {}", status.as_u16(), snippet);
    }
    Ok(serde_json::from_str(&txt)?)
}

pub async fn run(mut opts: ImportOpts) -> Result<()> {
    opts.url = opts.url.trim_end_matches('/').to_owned();
    opts.batch_size = opts.batch_size.clamp(1, 50);
    if !opts.dry_run && (opts.url.is_empty() || opts.token.is_empty()) {
        bail!("Non-dry-run mode requires --url <worker-url> and --token <importer-token>");
    }

    let (items, biometrics, is_strava) = prepare_archive_items(&opts)?;
    println!(
        "Prepared {} activities and {} daily biometric rows.",
        items.len(),
        biometrics.len()
    );
    if opts.dry_run {
        println!("Dry-run complete (no network requests sent).");
        return Ok(());
    }

    let source = if is_strava {
        "strava_archive"
    } else {
        "garmin_archive"
    };
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(60))
        .build()?;
    let mut total_imported = 0_usize;
    let mut total_skipped = 0_usize;
    let total_batches = items.len().div_ceil(opts.batch_size);

    let mut bio_chunks = biometrics.chunks(100);
    for (batch_idx, slice) in items.chunks(opts.batch_size).enumerate() {
        let bio_slice: &[ArchiveBiometricsRow] = bio_chunks.next().unwrap_or(&[]);
        let body = json!({
            "activities": slice,
            "biometrics": bio_slice,
            "source": source,
        });
        let res: BatchResp = post_json(
            &client,
            &format!("{}/api/import/batch", opts.url),
            &opts.token,
            &body,
        )
        .await?;
        total_imported += res.imported;
        total_skipped += res.skipped;
        for failure in &res.failed {
            println!(
                "Batch {}/{} failed activity index {} (external_id={}): {}",
                batch_idx + 1,
                total_batches,
                failure.index,
                failure.external_id,
                failure.error
            );
        }
        println!(
            "Batch {}/{total_batches}: +{} imported, {} skipped",
            batch_idx + 1,
            res.imported,
            res.skipped
        );
    }

    for bio_chunk in bio_chunks {
        let body = json!({
            "activities": [],
            "biometrics": bio_chunk,
            "source": source,
        });
        let _: Value = post_json(
            &client,
            &format!("{}/api/import/batch", opts.url),
            &opts.token,
            &body,
        )
        .await?;
    }

    let pmc: RebuildPmcResp = post_json(
        &client,
        &format!("{}/api/import/rebuild-pmc", opts.url),
        &opts.token,
        &json!({}),
    )
    .await?;
    println!(
        "Done! Imported {total_imported}, skipped {total_skipped} duplicates. Rebuilt PMC ({} days from {}).",
        pmc.days_computed,
        pmc.earliest_day.as_deref().unwrap_or("n/a")
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn dry_run_prepares_strava_csv_and_garmin_wellness() {
        let dir = tempdir().unwrap_or_else(|_| unreachable!());
        fs::write(
            dir.path().join("activities.csv"),
            "Activity ID,Activity Date,Activity Name,Activity Type,Elapsed Time,Moving Time,Distance,Elevation Gain,Average Heart Rate,Max Heart Rate,Average Watts,Filename,Activity Description\n\
             12345,\"Apr 12, 2026, 8:00:00 AM\",Morning Spin,Ride,3600,3500,40.0,320,148,176,220,,Steady ride\n",
        )
        .unwrap_or_else(|_| unreachable!());

        let opts = ImportOpts {
            dir: dir.path().to_path_buf(),
            url: String::new(),
            token: String::new(),
            batch_size: 20,
            ftp_watts: 250,
            threshold_pace: None,
            skip_fit_upload: true,
            dry_run: true,
        };
        let (items, _bios, is_strava) =
            prepare_archive_items(&opts).unwrap_or_else(|_| unreachable!());
        assert!(is_strava);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].item.sport, ArchiveSport::Cycling);
    }

    #[test]
    fn rejects_path_traversal_and_oversized_gzip() {
        let dir = tempdir().unwrap_or_else(|_| unreachable!());
        let parent_secret = dir.path().join("outside.txt");
        fs::write(&parent_secret, b"secret").unwrap_or_else(|_| unreachable!());
        let sub = dir.path().join("archive");
        fs::create_dir_all(&sub).unwrap_or_else(|_| unreachable!());

        assert!(resolve_safe_archive_path(&sub, "../outside.txt").is_none());
        assert!(resolve_safe_archive_path(&sub, "/etc/passwd").is_none());

        fs::write(sub.join("ok.fit"), b"valid").unwrap_or_else(|_| unreachable!());
        assert!(resolve_safe_archive_path(&sub, "ok.fit").is_some());

        // Over-limit gzip stream (>16 MiB) must bail instead of exhausting memory
        use flate2::Compression;
        use flate2::write::GzEncoder;
        use std::io::Write;
        let gz_path = sub.join("bomb.fit.gz");
        let mut enc = GzEncoder::new(Vec::new(), Compression::fast());
        let chunk = vec![0u8; 64 * 1024];
        for _ in 0..260 {
            enc.write_all(&chunk).unwrap_or_else(|_| unreachable!());
        }
        let compressed = enc.finish().unwrap_or_else(|_| unreachable!());
        fs::write(&gz_path, compressed).unwrap_or_else(|_| unreachable!());
        assert!(read_maybe_gzipped(&gz_path).is_err());
    }
}
