use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::Context;
use rusqlite::{Connection, OptionalExtension, params};

use crate::protocol::TelemetrySample;

#[derive(Debug, Clone)]
pub struct PendingUploadRow {
    pub ride_uuid: String,
    pub summary_json: String,
    pub fit_bytes: Vec<u8>,
    pub attempts: i64,
    pub next_retry_at: i64,
}

#[derive(Debug, Clone)]
pub struct RecoveredActiveRide {
    pub ride_uuid: String,
    pub name: String,
    pub started_at: String,
    pub sample_count: i64,
}

#[derive(Clone)]
pub struct SqliteStore {
    conn: Arc<Mutex<Connection>>,
}

impl SqliteStore {
    pub fn open(path: &Path) -> anyhow::Result<Self> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(path)?;
        conn.busy_timeout(Duration::from_secs(5))?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS active_rides (
               ride_uuid TEXT PRIMARY KEY,
               name TEXT NOT NULL,
               started_at TEXT NOT NULL,
               meta_json TEXT NOT NULL,
               finished INTEGER NOT NULL DEFAULT 0
             );
             CREATE TABLE IF NOT EXISTS ride_samples (
               ride_uuid TEXT NOT NULL,
               t_s INTEGER NOT NULL,
               sample_json TEXT NOT NULL,
               PRIMARY KEY (ride_uuid, t_s)
             );
             CREATE TABLE IF NOT EXISTS pending_uploads (
               ride_uuid TEXT PRIMARY KEY,
               summary_json TEXT NOT NULL,
               fit_bytes BLOB NOT NULL,
               attempts INTEGER NOT NULL DEFAULT 0,
               next_retry_at INTEGER NOT NULL DEFAULT 0,
               last_error TEXT,
               created_at INTEGER NOT NULL,
               status TEXT NOT NULL DEFAULT 'pending'
             );",
        )?;
        // Backfill status column for databases created before permanent_error quarantine existed.
        if let Err(err) = conn.execute(
            "ALTER TABLE pending_uploads ADD COLUMN status TEXT NOT NULL DEFAULT 'pending'",
            [],
        ) && !err.to_string().contains("duplicate column name")
        {
            return Err(err.into());
        }
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    pub fn open_in_memory() -> anyhow::Result<Self> {
        Self::open(Path::new(":memory:"))
    }

    fn lock_conn(&self) -> anyhow::Result<std::sync::MutexGuard<'_, Connection>> {
        self.conn
            .lock()
            .map_err(|e| anyhow::anyhow!("SQLite mutex poisoned: {e}"))
    }

    #[cfg(test)]
    pub(crate) fn drop_pending_uploads_for_test(&self) -> anyhow::Result<()> {
        let conn = self.lock_conn()?;
        conn.execute_batch("DROP TABLE IF EXISTS pending_uploads;")?;
        Ok(())
    }

    #[cfg(test)]
    pub(crate) fn drop_active_rides_for_test(&self) -> anyhow::Result<()> {
        let conn = self.lock_conn()?;
        conn.execute_batch("DROP TABLE IF EXISTS active_rides;")?;
        Ok(())
    }

    #[cfg(test)]
    pub(crate) fn insert_raw_sample_for_test(
        &self,
        ride_uuid: &str,
        t_s: i64,
        raw_json: &str,
    ) -> anyhow::Result<()> {
        let conn = self.lock_conn()?;
        conn.execute(
            "INSERT OR REPLACE INTO ride_samples (ride_uuid, t_s, sample_json) VALUES (?, ?, ?)",
            params![ride_uuid, t_s, raw_json],
        )?;
        Ok(())
    }

    pub fn begin_ride(
        &self,
        ride_uuid: &str,
        name: &str,
        started_at: &str,
        meta_json: &str,
    ) -> anyhow::Result<()> {
        let conn = self.lock_conn()?;
        conn.execute(
            "INSERT OR REPLACE INTO active_rides (ride_uuid, name, started_at, meta_json, finished)
             VALUES (?, ?, ?, ?, 0)",
            params![ride_uuid, name, started_at, meta_json],
        )?;
        Ok(())
    }

    pub fn update_ride_metadata(&self, ride_uuid: &str, meta_json: &str) -> anyhow::Result<()> {
        let conn = self.lock_conn()?;
        let updated = conn.execute(
            "UPDATE active_rides SET meta_json = ? WHERE ride_uuid = ? AND finished = 0",
            params![meta_json, ride_uuid],
        )?;
        if updated == 0 {
            anyhow::bail!("unfinished ride {ride_uuid} no longer exists");
        }
        Ok(())
    }

    pub fn load_ride_metadata(&self, ride_uuid: &str) -> anyhow::Result<Option<String>> {
        let conn = self.lock_conn()?;
        conn.query_row(
            "SELECT meta_json FROM active_rides WHERE ride_uuid = ? AND finished = 0",
            params![ride_uuid],
            |row| row.get(0),
        )
        .optional()
        .context("loading active ride metadata")
    }

    pub fn load_ride_samples(&self, ride_uuid: &str) -> anyhow::Result<Vec<TelemetrySample>> {
        let conn = self.lock_conn()?;
        let mut stmt = conn.prepare(
            "SELECT t_s, sample_json FROM ride_samples WHERE ride_uuid = ? ORDER BY t_s ASC",
        )?;
        let rows = stmt
            .query_map(params![ride_uuid], |row| {
                let t_s: i64 = row.get(0)?;
                let json: String = row.get(1)?;
                Ok((t_s, json))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        let mut samples = Vec::with_capacity(rows.len());
        for (t_s, json) in rows {
            match serde_json::from_str::<TelemetrySample>(&json) {
                Ok(sample) => samples.push(sample),
                Err(err) => {
                    tracing::warn!(
                        ride_uuid = %ride_uuid,
                        t_s,
                        error = %err,
                        "Skipping corrupt sample_json row during ride recovery"
                    );
                }
            }
        }
        Ok(samples)
    }

    pub fn append_sample(&self, ride_uuid: &str, sample: &TelemetrySample) -> anyhow::Result<()> {
        let json = serde_json::to_string(sample)?;
        let conn = self.lock_conn()?;
        conn.execute(
            "INSERT OR REPLACE INTO ride_samples (ride_uuid, t_s, sample_json) VALUES (?, ?, ?)",
            params![ride_uuid, sample.t_s, json],
        )?;
        Ok(())
    }

    pub fn finish_and_queue_upload(
        &self,
        ride_uuid: &str,
        summary_json: &str,
        fit_bytes: &[u8],
        now_unix: i64,
    ) -> anyhow::Result<()> {
        let mut conn = self.lock_conn()?;
        let tx = conn.transaction()?;
        tx.execute(
            "INSERT OR REPLACE INTO pending_uploads
               (ride_uuid, summary_json, fit_bytes, attempts, next_retry_at, last_error, created_at, status)
             VALUES (?, ?, ?, 0, ?, NULL, ?, 'pending')",
            params![ride_uuid, summary_json, fit_bytes, now_unix, now_unix],
        )?;
        tx.execute(
            "DELETE FROM ride_samples WHERE ride_uuid = ?",
            params![ride_uuid],
        )?;
        tx.execute(
            "DELETE FROM active_rides WHERE ride_uuid = ?",
            params![ride_uuid],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn discard_ride(&self, ride_uuid: &str) -> anyhow::Result<()> {
        let mut conn = self.lock_conn()?;
        let tx = conn.transaction()?;
        tx.execute(
            "DELETE FROM ride_samples WHERE ride_uuid = ?",
            params![ride_uuid],
        )?;
        tx.execute(
            "DELETE FROM active_rides WHERE ride_uuid = ?",
            params![ride_uuid],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn detect_unfinished_rides(&self) -> anyhow::Result<Vec<RecoveredActiveRide>> {
        let conn = self.lock_conn()?;
        let mut stmt = conn.prepare(
            "SELECT ar.ride_uuid, ar.name, ar.started_at, COUNT(rs.t_s) AS cnt
             FROM active_rides ar
             LEFT JOIN ride_samples rs ON rs.ride_uuid = ar.ride_uuid
             WHERE ar.finished = 0
             GROUP BY ar.ride_uuid",
        )?;
        let rows = stmt
            .query_map([], |r| {
                Ok(RecoveredActiveRide {
                    ride_uuid: r.get(0)?,
                    name: r.get(1)?,
                    started_at: r.get(2)?,
                    sample_count: r.get(3)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn prune_empty_orphaned_rides(
        &self,
        keep_ride_uuid: Option<&str>,
    ) -> anyhow::Result<usize> {
        let conn = self.lock_conn()?;
        let deleted = if let Some(keep) = keep_ride_uuid {
            conn.execute(
                "DELETE FROM active_rides
                 WHERE finished = 0
                   AND ride_uuid != ?
                   AND NOT EXISTS (
                     SELECT 1 FROM ride_samples rs WHERE rs.ride_uuid = active_rides.ride_uuid
                   )",
                params![keep],
            )?
        } else {
            conn.execute(
                "DELETE FROM active_rides
                 WHERE finished = 0
                   AND NOT EXISTS (
                     SELECT 1 FROM ride_samples rs WHERE rs.ride_uuid = active_rides.ride_uuid
                   )",
                [],
            )?
        };
        Ok(deleted)
    }

    pub fn pending_upload_count(&self) -> anyhow::Result<usize> {
        let conn = self.lock_conn()?;
        let cnt: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM pending_uploads WHERE status = 'pending'",
                [],
                |r| r.get(0),
            )
            .context("counting pending uploads")?;
        Ok(cnt.max(0) as usize)
    }

    pub fn next_due_upload(&self, now_unix: i64) -> anyhow::Result<Option<PendingUploadRow>> {
        let conn = self.lock_conn()?;
        let row = conn
            .query_row(
                "SELECT ride_uuid, summary_json, fit_bytes, attempts, next_retry_at
                 FROM pending_uploads
                 WHERE status = 'pending' AND next_retry_at <= ?
                 ORDER BY created_at ASC
                 LIMIT 1",
                params![now_unix],
                |r| {
                    Ok(PendingUploadRow {
                        ride_uuid: r.get(0)?,
                        summary_json: r.get(1)?,
                        fit_bytes: r.get(2)?,
                        attempts: r.get(3)?,
                        next_retry_at: r.get(4)?,
                    })
                },
            )
            .optional()?;
        Ok(row)
    }

    pub fn mark_uploaded(&self, ride_uuid: &str) -> anyhow::Result<()> {
        let conn = self.lock_conn()?;
        conn.execute(
            "DELETE FROM pending_uploads WHERE ride_uuid = ?",
            params![ride_uuid],
        )?;
        Ok(())
    }

    pub fn mark_upload_retry(
        &self,
        ride_uuid: &str,
        next_retry_at: i64,
        error: &str,
    ) -> anyhow::Result<()> {
        let conn = self.lock_conn()?;
        conn.execute(
            "UPDATE pending_uploads
             SET attempts = attempts + 1, next_retry_at = ?, last_error = ?
             WHERE ride_uuid = ?",
            params![next_retry_at, error, ride_uuid],
        )?;
        Ok(())
    }

    pub fn mark_upload_permanent_error(&self, ride_uuid: &str, error: &str) -> anyhow::Result<()> {
        let conn = self.lock_conn()?;
        conn.execute(
            "UPDATE pending_uploads
             SET status = 'permanent_error', attempts = attempts + 1, last_error = ?
             WHERE ride_uuid = ?",
            params![error, ride_uuid],
        )?;
        Ok(())
    }

    pub fn reset_retry_timers(&self) -> anyhow::Result<usize> {
        let conn = self.lock_conn()?;
        let changed = conn.execute(
            "UPDATE pending_uploads SET next_retry_at = 0 WHERE status = 'pending'",
            [],
        )?;
        Ok(changed)
    }

    pub fn latest_upload_error(&self) -> anyhow::Result<Option<String>> {
        let conn = self.lock_conn()?;
        conn.query_row(
            "SELECT last_error FROM pending_uploads
             WHERE last_error IS NOT NULL AND trim(last_error) != ''
             ORDER BY created_at DESC LIMIT 1",
            [],
            |row| row.get(0),
        )
        .optional()
        .context("loading latest upload error")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn persists_crash_recovery_and_upload_queue_state() -> anyhow::Result<()> {
        let store = SqliteStore::open_in_memory()?;
        store.begin_ride("uuid-1", "Test Ride", "2026-11-26T10:00:00Z", "{}")?;
        store.append_sample(
            "uuid-1",
            &TelemetrySample {
                t_s: 0,
                watts: Some(200),
                hr_bpm: Some(135),
                cadence_rpm: Some(90),
                speed_kph: Some(30.0),
                target_watts: Some(200),
                step_index: Some(0),
                erg_bias_pct: Some(100),
                synthetic_route: false,
                lat_deg: None,
                lon_deg: None,
                elevation_m: None,
                distance_m: None,
                grade_pct: None,
                bearing_deg: None,
            },
        )?;

        let unfinished = store.detect_unfinished_rides()?;
        assert_eq!(unfinished.len(), 1);
        assert_eq!(unfinished[0].sample_count, 1);

        store.update_ride_metadata("uuid-1", "{\"elapsed_s\":1}")?;
        assert_eq!(
            store.load_ride_metadata("uuid-1")?.as_deref(),
            Some("{\"elapsed_s\":1}")
        );
        let recovered_samples = store.load_ride_samples("uuid-1")?;
        assert_eq!(recovered_samples.len(), 1);
        assert_eq!(recovered_samples[0].t_s, 0);

        store.finish_and_queue_upload("uuid-1", "{\"ride_uuid\":\"uuid-1\"}", &[1, 2, 3], 1000)?;
        assert_eq!(store.detect_unfinished_rides()?.len(), 0);
        assert_eq!(store.pending_upload_count()?, 1);

        let due = store.next_due_upload(1000)?;
        assert!(due.is_some());
        store.mark_upload_retry("uuid-1", 1010, "503")?;
        assert!(store.next_due_upload(1005)?.is_none());
        assert!(store.next_due_upload(1010)?.is_some());

        store.mark_uploaded("uuid-1")?;
        assert_eq!(store.pending_upload_count()?, 0);
        Ok(())
    }

    #[test]
    fn skips_corrupt_samples_and_prunes_empty_orphans_and_quarantines_permanent_errors()
    -> anyhow::Result<()> {
        let store = SqliteStore::open_in_memory()?;
        store.begin_ride("orphan-0", "Old Empty", "2026-11-25T10:00:00Z", "{}")?;
        store.begin_ride("latest-1", "Latest", "2026-11-26T10:00:00Z", "{}")?;
        store.insert_raw_sample_for_test("latest-1", 0, "{not valid json")?;
        store.append_sample(
            "latest-1",
            &TelemetrySample {
                t_s: 1,
                watts: Some(180),
                hr_bpm: Some(130),
                cadence_rpm: Some(85),
                speed_kph: Some(29.0),
                target_watts: Some(180),
                step_index: Some(0),
                erg_bias_pct: Some(100),
                synthetic_route: false,
                lat_deg: None,
                lon_deg: None,
                elevation_m: None,
                distance_m: None,
                grade_pct: None,
                bearing_deg: None,
            },
        )?;

        let pruned = store.prune_empty_orphaned_rides(Some("latest-1"))?;
        assert_eq!(pruned, 1);
        let unfinished = store.detect_unfinished_rides()?;
        assert_eq!(unfinished.len(), 1);
        assert_eq!(unfinished[0].ride_uuid, "latest-1");

        let recovered = store.load_ride_samples("latest-1")?;
        assert_eq!(recovered.len(), 1);
        assert_eq!(recovered[0].t_s, 1);

        store.finish_and_queue_upload("bad-ride", "{}", &[1, 2], 100)?;
        store.finish_and_queue_upload("good-ride", "{}", &[3, 4], 101)?;
        store.mark_upload_permanent_error("bad-ride", "HTTP 400: bad payload")?;
        assert_eq!(store.pending_upload_count()?, 1);
        let next = store.next_due_upload(200)?;
        assert_eq!(
            next.as_ref().map(|r| r.ride_uuid.as_str()),
            Some("good-ride")
        );
        Ok(())
    }
}
