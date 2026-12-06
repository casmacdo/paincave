This file is a merged representation of a subset of the codebase, containing specifically included files, combined into a single document by Repomix.

<file_summary>
This section contains a summary of this file.

<purpose>
This file contains a packed representation of a subset of the repository's contents that is considered the most important context.
It is designed to be easily consumable by AI systems for analysis, code review,
or other automated processes.
</purpose>

<file_format>
The content is organized as follows:
1. This summary section
2. Repository information
3. Directory structure
4. Repository files (if enabled)
5. Multiple file entries, each consisting of:
  - File path as an attribute
  - Full contents of the file
</file_format>

<usage_guidelines>
- This file should be treated as read-only. Any changes should be made to the
  original repository files, not this packed version.
- When processing this file, use the file path to distinguish
  between different files in the repository.
- Be aware that this file may contain sensitive information. Handle it with
  the same level of security as you would the original repository.
</usage_guidelines>

<notes>
- Some files may have been excluded based on .gitignore rules and Repomix's configuration
- Binary files are not included in this packed representation. Please refer to the Repository Structure section for a complete list of file paths, including binary files
- Only files matching these patterns are included: crates/paincave-worker/migrations/**, crates/paincave-worker/src/auth.rs, crates/paincave-worker/src/lib.rs, crates/paincave-worker/src/runtime.rs, crates/paincave-worker/src/cf_runtime.rs, crates/paincave-worker/src/multipart.rs, crates/paincave-worker/src/mcp/oauth.rs, crates/paincave-worker/src/mcp/write_tools.rs, crates/paincave-core/src/fit/reader.rs, crates/paincave-core/src/routes/gpx.rs, crates/paincave-core/src/workout/export.rs, crates/paincave-core/src/protocol.rs
- Files matching patterns in .gitignore are excluded
- Files matching default ignore patterns are excluded
- Files are sorted by Git change count (files with more changes are at the bottom)
</notes>

</file_summary>

<directory_structure>
crates/
  paincave-core/
    src/
      fit/
        reader.rs
      routes/
        gpx.rs
      workout/
        export.rs
      protocol.rs
  paincave-worker/
    migrations/
      0001_initial.sql
      0002_mcp_oauth.sql
      0003_routes.sql
      0004_better_auth.sql
      0005_multi_user_health.sql
      0006_query_performance_indexes.sql
      0007_routes_default_and_loop.sql
      0008_audit_hardening.sql
    src/
      mcp/
        oauth.rs
        write_tools.rs
      auth.rs
      cf_runtime.rs
      lib.rs
      multipart.rs
      runtime.rs
</directory_structure>

<files>
This section contains the contents of the repository's files.

<file path="crates/paincave-worker/migrations/0001_initial.sql">
-- PainCave D1 SQLite Initial Schema (Migration 0001)
-- Compatible with Cloudflare D1 (SQLite)

PRAGMA foreign_keys = ON;

-- 1. Single-user athlete profile
CREATE TABLE IF NOT EXISTS athlete_profile (
  id INTEGER PRIMARY KEY CHECK (id = 1),
  display_name TEXT NOT NULL DEFAULT 'Athlete',
  timezone TEXT NOT NULL DEFAULT 'UTC',
  units TEXT NOT NULL DEFAULT 'metric' CHECK (units IN ('metric', 'imperial')),
  created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
  updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
);

INSERT OR IGNORE INTO athlete_profile (id, display_name, timezone, units)
VALUES (1, 'Athlete', 'UTC', 'metric');

-- 2. Dated athlete threshold history (never retroactively corrupts past TSS/IF/CTL)
CREATE TABLE IF NOT EXISTS athlete_thresholds (
  id TEXT PRIMARY KEY,
  effective_from TEXT NOT NULL, -- YYYY-MM-DD
  ftp_watts INTEGER NOT NULL CHECK (ftp_watts BETWEEN 50 AND 600),
  lthr_bpm INTEGER CHECK (lthr_bpm BETWEEN 100 AND 230),
  hrmax_bpm INTEGER CHECK (hrmax_bpm BETWEEN 120 AND 240),
  hrrest_bpm INTEGER CHECK (hrrest_bpm BETWEEN 25 AND 120),
  cp_watts INTEGER CHECK (cp_watts BETWEEN 50 AND 600),
  w_prime_j INTEGER CHECK (w_prime_j BETWEEN 2000 AND 60000),
  weight_kg REAL CHECK (weight_kg BETWEEN 35.0 AND 200.0),
  notes TEXT,
  created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
);

CREATE INDEX IF NOT EXISTS idx_athlete_thresholds_effective
  ON athlete_thresholds (effective_from DESC, created_at DESC);

-- 3. Macro/mesocycle training blocks & weekly schedule constraints
CREATE TABLE IF NOT EXISTS training_blocks (
  id TEXT PRIMARY KEY,
  name TEXT NOT NULL,
  goal_event TEXT,
  target_date TEXT, -- YYYY-MM-DD
  phase TEXT NOT NULL CHECK (phase IN ('base', 'build', 'peak', 'taper', 'recovery')),
  start_date TEXT NOT NULL, -- YYYY-MM-DD
  end_date TEXT, -- YYYY-MM-DD
  weekly_hours_target REAL NOT NULL CHECK (weekly_hours_target > 0 AND weekly_hours_target <= 35),
  constraints_json TEXT NOT NULL DEFAULT '{}', -- e.g. {"tue_max_min":60,"mon":"rest"}
  active INTEGER NOT NULL DEFAULT 1 CHECK (active IN (0, 1)),
  created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
  updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
);

CREATE INDEX IF NOT EXISTS idx_training_blocks_active
  ON training_blocks (active, start_date DESC);

-- 4. Durable LLM coaching memory across sessions
CREATE TABLE IF NOT EXISTS coaching_notes (
  id TEXT PRIMARY KEY,
  category TEXT NOT NULL CHECK (category IN ('injury', 'preference', 'response', 'equipment', 'schedule', 'general')),
  content TEXT NOT NULL,
  active INTEGER NOT NULL DEFAULT 1 CHECK (active IN (0, 1)),
  created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
  updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
);

CREATE INDEX IF NOT EXISTS idx_coaching_notes_active
  ON coaching_notes (active, category, created_at DESC);

-- 5. Canonical workout library (Zod-validated JSON + deterministic load predictions)
CREATE TABLE IF NOT EXISTS workouts (
  id TEXT PRIMARY KEY,
  name TEXT NOT NULL,
  description TEXT NOT NULL DEFAULT '',
  category TEXT NOT NULL DEFAULT 'custom',
  spec_json TEXT NOT NULL,
  duration_s INTEGER NOT NULL CHECK (duration_s > 0),
  predicted_np INTEGER,
  predicted_if REAL,
  predicted_tss REAL,
  zone_distribution_json TEXT NOT NULL DEFAULT '{}',
  version INTEGER NOT NULL DEFAULT 1,
  archived INTEGER NOT NULL DEFAULT 0 CHECK (archived IN (0, 1)),
  created_by TEXT NOT NULL DEFAULT 'user' CHECK (created_by IN ('user', 'llm', 'import')),
  created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
  updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
);

CREATE INDEX IF NOT EXISTS idx_workouts_category
  ON workouts (archived, category, updated_at DESC);

-- 6. Completed rides (idempotent by ride_uuid)
CREATE TABLE IF NOT EXISTS rides (
  ride_uuid TEXT PRIMARY KEY,
  name TEXT NOT NULL,
  source TEXT NOT NULL CHECK (source IN ('indoor_bridge', 'manual_fit', 'external_sync')),
  workout_id TEXT REFERENCES workouts(id) ON DELETE SET NULL,
  started_at TEXT NOT NULL, -- ISO-8601 UTC
  ride_day TEXT NOT NULL,   -- YYYY-MM-DD in athlete timezone
  r2_fit_key TEXT NOT NULL,
  fit_bytes INTEGER NOT NULL DEFAULT 0,

  -- Core physiological metrics
  duration_s INTEGER NOT NULL CHECK (duration_s >= 0),
  elapsed_s INTEGER NOT NULL CHECK (elapsed_s >= 0),
  work_kj REAL NOT NULL DEFAULT 0,
  avg_power INTEGER,
  np_watts INTEGER,
  intensity_factor REAL,
  tss REAL NOT NULL DEFAULT 0,
  variability_index REAL,
  avg_hr INTEGER,
  max_hr INTEGER,
  efficiency_factor REAL,
  pw_hr_decoupling REAL,
  hrr_60s INTEGER,
  time_gt_90_hrmax_s INTEGER NOT NULL DEFAULT 0,
  avg_cadence INTEGER,
  compliance_pct REAL,

  -- Distributions & quality flags
  power_zones_json TEXT NOT NULL DEFAULT '{}',
  hr_zones_json TEXT NOT NULL DEFAULT '{}',
  quality_flags_json TEXT NOT NULL DEFAULT '{}',

  -- Threshold snapshots active on ride_day
  ftp_snapshot INTEGER NOT NULL,
  lthr_snapshot INTEGER,
  hrmax_snapshot INTEGER,
  weight_kg_snapshot REAL,

  -- Post-ride subjective context
  rpe INTEGER CHECK (rpe IS NULL OR rpe BETWEEN 1 AND 10),
  feel INTEGER CHECK (feel IS NULL OR feel BETWEEN 1 AND 5),
  notes TEXT NOT NULL DEFAULT '',

  -- Outbound Strava status
  strava_upload_status TEXT NOT NULL DEFAULT 'not_connected'
    CHECK (strava_upload_status IN ('not_connected', 'pending', 'uploaded', 'failed', 'skipped')),
  strava_upload_id TEXT,
  strava_activity_id TEXT,
  strava_error TEXT,

  created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
  updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
);

CREATE INDEX IF NOT EXISTS idx_rides_day ON rides (ride_day DESC, started_at DESC);
CREATE INDEX IF NOT EXISTS idx_rides_started_at ON rides (started_at DESC);

-- 7. Calendar planned sessions
CREATE TABLE IF NOT EXISTS planned_sessions (
  id TEXT PRIMARY KEY,
  scheduled_date TEXT NOT NULL, -- YYYY-MM-DD
  workout_id TEXT NOT NULL REFERENCES workouts(id) ON DELETE RESTRICT,
  status TEXT NOT NULL DEFAULT 'planned' CHECK (status IN ('planned', 'completed', 'skipped')),
  coach_rationale TEXT NOT NULL DEFAULT '',
  completed_ride_uuid TEXT REFERENCES rides(ride_uuid) ON DELETE SET NULL,
  created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
  updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
);

CREATE INDEX IF NOT EXISTS idx_planned_sessions_date
  ON planned_sessions (scheduled_date ASC, status);

-- 8. Per-interval execution & compliance rows
CREATE TABLE IF NOT EXISTS ride_intervals (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  ride_uuid TEXT NOT NULL REFERENCES rides(ride_uuid) ON DELETE CASCADE,
  step_index INTEGER NOT NULL,
  label TEXT NOT NULL,
  mode TEXT NOT NULL CHECK (mode IN ('erg', 'slope', 'resistance')),
  is_work_interval INTEGER NOT NULL DEFAULT 0 CHECK (is_work_interval IN (0, 1)),
  planned_duration_s INTEGER NOT NULL,
  actual_duration_s INTEGER NOT NULL,
  target_watts INTEGER,
  actual_avg_watts INTEGER,
  pct_of_target REAL,
  avg_hr INTEGER,
  max_hr INTEGER,
  hr_drift_bpm INTEGER,
  avg_cadence INTEGER,
  erg_bias_pct INTEGER NOT NULL DEFAULT 100,
  status TEXT NOT NULL CHECK (status IN ('completed', 'partial', 'skipped')),
  UNIQUE (ride_uuid, step_index)
);

CREATE INDEX IF NOT EXISTS idx_ride_intervals_ride ON ride_intervals (ride_uuid, step_index);

-- 9. Mean Maximal Power (MMP) peak curve points per ride
CREATE TABLE IF NOT EXISTS ride_peaks (
  ride_uuid TEXT NOT NULL REFERENCES rides(ride_uuid) ON DELETE CASCADE,
  duration_s INTEGER NOT NULL CHECK (duration_s IN (5, 15, 30, 60, 120, 300, 480, 720, 1200, 1800, 3600)),
  watts INTEGER NOT NULL CHECK (watts >= 0),
  w_per_kg REAL,
  PRIMARY KEY (ride_uuid, duration_s)
);

CREATE INDEX IF NOT EXISTS idx_ride_peaks_duration ON ride_peaks (duration_s, watts DESC);

-- 10. Daily Performance Management Chart (PMC) rollup
CREATE TABLE IF NOT EXISTS daily_pmc (
  day TEXT PRIMARY KEY, -- YYYY-MM-DD
  total_tss REAL NOT NULL DEFAULT 0,
  ctl REAL NOT NULL DEFAULT 0,
  atl REAL NOT NULL DEFAULT 0,
  tsb REAL NOT NULL DEFAULT 0,
  ramp_rate_7d REAL NOT NULL DEFAULT 0,
  updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
);

-- 11. External OAuth tokens (e.g., Strava)
CREATE TABLE IF NOT EXISTS oauth_tokens (
  provider TEXT PRIMARY KEY,
  access_token TEXT NOT NULL,
  refresh_token TEXT NOT NULL,
  expires_at INTEGER NOT NULL, -- Unix epoch seconds
  scope TEXT NOT NULL DEFAULT '',
  athlete_external_id TEXT,
  updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
);

-- 12. Web UI sessions (stores SHA-256 token hashes only, never raw tokens)
CREATE TABLE IF NOT EXISTS ui_sessions (
  token_hash TEXT PRIMARY KEY,
  expires_at INTEGER NOT NULL, -- Unix epoch seconds
  created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
);

CREATE INDEX IF NOT EXISTS idx_ui_sessions_expires ON ui_sessions (expires_at);
</file>

<file path="crates/paincave-worker/migrations/0002_mcp_oauth.sql">
-- PainCave D1 Migration 0002: Mobile OAuth 2.1 (PKCE + DCR) & CSRF state store

CREATE TABLE IF NOT EXISTS mcp_oauth_clients (
  client_id TEXT PRIMARY KEY,
  client_name TEXT NOT NULL DEFAULT 'MCP Client',
  redirect_uris_json TEXT NOT NULL,
  token_endpoint_auth_method TEXT NOT NULL DEFAULT 'none',
  created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
);

CREATE TABLE IF NOT EXISTS mcp_oauth_codes (
  code_hash TEXT PRIMARY KEY,
  client_id TEXT NOT NULL REFERENCES mcp_oauth_clients(client_id) ON DELETE CASCADE,
  redirect_uri TEXT NOT NULL,
  code_challenge TEXT NOT NULL,
  code_challenge_method TEXT NOT NULL CHECK (code_challenge_method = 'S256'),
  scope TEXT NOT NULL DEFAULT 'mcp:tools',
  expires_at INTEGER NOT NULL,
  used INTEGER NOT NULL DEFAULT 0 CHECK (used IN (0, 1))
);

CREATE INDEX IF NOT EXISTS idx_mcp_oauth_codes_expires ON mcp_oauth_codes (expires_at);

CREATE TABLE IF NOT EXISTS mcp_oauth_tokens (
  token_hash TEXT PRIMARY KEY,
  refresh_token_hash TEXT UNIQUE,
  client_id TEXT NOT NULL REFERENCES mcp_oauth_clients(client_id) ON DELETE CASCADE,
  scope TEXT NOT NULL DEFAULT 'mcp:tools',
  expires_at INTEGER NOT NULL,
  refresh_expires_at INTEGER,
  revoked INTEGER NOT NULL DEFAULT 0 CHECK (revoked IN (0, 1)),
  created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
);

CREATE INDEX IF NOT EXISTS idx_mcp_oauth_tokens_refresh ON mcp_oauth_tokens (refresh_token_hash);

CREATE TABLE IF NOT EXISTS oauth_states (
  state_hash TEXT PRIMARY KEY,
  provider TEXT NOT NULL,
  expires_at INTEGER NOT NULL,
  created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
);

CREATE INDEX IF NOT EXISTS idx_oauth_states_expires ON oauth_states (expires_at);
</file>

<file path="crates/paincave-worker/migrations/0003_routes.sql">
-- PainCave D1 SQLite Migration 0003: Virtual & GPX Routes Library
-- Strictly UI-owned (never exposed to MCP tools).

CREATE TABLE IF NOT EXISTS routes (
  id TEXT PRIMARY KEY,
  name TEXT NOT NULL,
  source TEXT NOT NULL CHECK (source IN ('gpx', 'fit_extract', 'preset')),
  distance_m REAL NOT NULL CHECK (distance_m > 0),
  total_ascent_m REAL NOT NULL DEFAULT 0,
  max_grade_pct REAL NOT NULL DEFAULT 0,
  point_count INTEGER NOT NULL CHECK (point_count >= 2),
  r2_route_key TEXT NOT NULL,
  created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
);

CREATE INDEX IF NOT EXISTS idx_routes_created_at
  ON routes (created_at DESC);
</file>

<file path="crates/paincave-worker/migrations/0004_better_auth.sql">
-- PainCave D1 SQLite Migration 0004: Better Auth Core + Passkeys (Single-User Owner Auth)

CREATE TABLE IF NOT EXISTS user (
  id TEXT PRIMARY KEY,
  name TEXT NOT NULL,
  email TEXT NOT NULL UNIQUE,
  emailVerified INTEGER NOT NULL DEFAULT 0,
  image TEXT,
  createdAt TEXT NOT NULL,
  updatedAt TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS session (
  id TEXT PRIMARY KEY,
  expiresAt TEXT NOT NULL,
  token TEXT NOT NULL UNIQUE,
  createdAt TEXT NOT NULL,
  updatedAt TEXT NOT NULL,
  ipAddress TEXT,
  userAgent TEXT,
  userId TEXT NOT NULL REFERENCES user(id) ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS idx_ba_session_user ON session (userId);
CREATE INDEX IF NOT EXISTS idx_ba_session_token ON session (token);

CREATE TABLE IF NOT EXISTS account (
  id TEXT PRIMARY KEY,
  accountId TEXT NOT NULL,
  providerId TEXT NOT NULL,
  userId TEXT NOT NULL REFERENCES user(id) ON DELETE CASCADE,
  accessToken TEXT,
  refreshToken TEXT,
  idToken TEXT,
  accessTokenExpiresAt TEXT,
  refreshTokenExpiresAt TEXT,
  scope TEXT,
  password TEXT,
  createdAt TEXT NOT NULL,
  updatedAt TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_ba_account_user ON account (userId);

CREATE TABLE IF NOT EXISTS verification (
  id TEXT PRIMARY KEY,
  identifier TEXT NOT NULL,
  value TEXT NOT NULL,
  expiresAt TEXT NOT NULL,
  createdAt TEXT NOT NULL,
  updatedAt TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_ba_verification_identifier ON verification (identifier);

CREATE TABLE IF NOT EXISTS passkey (
  id TEXT PRIMARY KEY,
  name TEXT,
  publicKey TEXT NOT NULL,
  userId TEXT NOT NULL REFERENCES user(id) ON DELETE CASCADE,
  credentialID TEXT NOT NULL,
  counter INTEGER NOT NULL DEFAULT 0,
  deviceType TEXT NOT NULL,
  backedUp INTEGER NOT NULL DEFAULT 0,
  transports TEXT,
  createdAt TEXT,
  aaguid TEXT
);

CREATE INDEX IF NOT EXISTS idx_ba_passkey_user ON passkey (userId);
CREATE INDEX IF NOT EXISTS idx_ba_passkey_credential ON passkey (credentialID);
</file>

<file path="crates/paincave-worker/migrations/0005_multi_user_health.sql">
-- PainCave D1 SQLite Migration 0005: Multi-User Isolation & Unified Multi-Sport Health Schema
-- Safe to run over both fresh databases (0001-0004) and populated single-owner databases.

-- 1. Rebuild athlete_profile with user_id as primary key + sport/feature preferences
CREATE TABLE IF NOT EXISTS athlete_profile_v2 (
  user_id TEXT PRIMARY KEY,
  display_name TEXT NOT NULL DEFAULT 'Athlete',
  timezone TEXT NOT NULL DEFAULT 'UTC',
  units TEXT NOT NULL DEFAULT 'metric' CHECK (units IN ('metric', 'imperial')),
  primary_sports_json TEXT NOT NULL DEFAULT '["cycling"]',
  features_json TEXT NOT NULL DEFAULT '{"indoor_trainer":true}',
  created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
  updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
);

INSERT OR IGNORE INTO athlete_profile_v2 (
  user_id, display_name, timezone, units, primary_sports_json, features_json, created_at, updated_at
)
SELECT
  COALESCE((SELECT id FROM user ORDER BY createdAt ASC LIMIT 1), 'default_owner'),
  display_name,
  timezone,
  units,
  '["cycling"]',
  '{"indoor_trainer":true}',
  created_at,
  updated_at
FROM athlete_profile;

DROP TABLE athlete_profile;
ALTER TABLE athlete_profile_v2 RENAME TO athlete_profile;

-- 2. Rebuild athlete_thresholds with user_id, nullable ftp_watts (for runners), and threshold_pace_s_per_km
CREATE TABLE IF NOT EXISTS athlete_thresholds_v2 (
  id TEXT PRIMARY KEY,
  user_id TEXT NOT NULL DEFAULT 'default_owner',
  effective_from TEXT NOT NULL,
  ftp_watts INTEGER CHECK (ftp_watts IS NULL OR ftp_watts BETWEEN 50 AND 600),
  threshold_pace_s_per_km REAL CHECK (threshold_pace_s_per_km IS NULL OR threshold_pace_s_per_km BETWEEN 120 AND 900),
  lthr_bpm INTEGER CHECK (lthr_bpm IS NULL OR lthr_bpm BETWEEN 100 AND 230),
  hrmax_bpm INTEGER CHECK (hrmax_bpm IS NULL OR hrmax_bpm BETWEEN 120 AND 240),
  hrrest_bpm INTEGER CHECK (hrrest_bpm IS NULL OR hrrest_bpm BETWEEN 25 AND 120),
  cp_watts INTEGER CHECK (cp_watts IS NULL OR cp_watts BETWEEN 50 AND 600),
  w_prime_j INTEGER CHECK (w_prime_j IS NULL OR w_prime_j BETWEEN 2000 AND 60000),
  weight_kg REAL CHECK (weight_kg IS NULL OR weight_kg BETWEEN 35.0 AND 200.0),
  notes TEXT,
  created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
);

INSERT INTO athlete_thresholds_v2 (
  id, user_id, effective_from, ftp_watts, threshold_pace_s_per_km,
  lthr_bpm, hrmax_bpm, hrrest_bpm, cp_watts, w_prime_j, weight_kg, notes, created_at
)
SELECT
  id,
  COALESCE((SELECT id FROM user ORDER BY createdAt ASC LIMIT 1), 'default_owner'),
  effective_from,
  ftp_watts,
  NULL,
  lthr_bpm,
  hrmax_bpm,
  hrrest_bpm,
  cp_watts,
  w_prime_j,
  weight_kg,
  notes,
  created_at
FROM athlete_thresholds;

DROP TABLE athlete_thresholds;
ALTER TABLE athlete_thresholds_v2 RENAME TO athlete_thresholds;

CREATE INDEX IF NOT EXISTS idx_athlete_thresholds_user_effective
  ON athlete_thresholds (user_id, effective_from DESC, created_at DESC);

-- 3. Rebuild coaching_notes (LLM memory) with user_id, optional sport, and 'health' category
CREATE TABLE IF NOT EXISTS coaching_notes_v2 (
  id TEXT PRIMARY KEY,
  user_id TEXT NOT NULL DEFAULT 'default_owner',
  category TEXT NOT NULL CHECK (category IN ('injury', 'preference', 'response', 'equipment', 'schedule', 'health', 'general')),
  sport TEXT CHECK (sport IS NULL OR sport IN ('cycling', 'running', 'strength', 'mobility', 'other')),
  content TEXT NOT NULL,
  active INTEGER NOT NULL DEFAULT 1 CHECK (active IN (0, 1)),
  created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
  updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
);

INSERT INTO coaching_notes_v2 (id, user_id, category, sport, content, active, created_at, updated_at)
SELECT
  id,
  COALESCE((SELECT id FROM user ORDER BY createdAt ASC LIMIT 1), 'default_owner'),
  category,
  NULL,
  content,
  active,
  created_at,
  updated_at
FROM coaching_notes;

DROP TABLE coaching_notes;
ALTER TABLE coaching_notes_v2 RENAME TO coaching_notes;

CREATE INDEX IF NOT EXISTS idx_coaching_notes_user_active
  ON coaching_notes (user_id, active, category, created_at DESC);

-- 4. Rebuild daily_pmc with composite PRIMARY KEY (user_id, day)
CREATE TABLE IF NOT EXISTS daily_pmc_v2 (
  user_id TEXT NOT NULL DEFAULT 'default_owner',
  day TEXT NOT NULL,
  total_tss REAL NOT NULL DEFAULT 0,
  ctl REAL NOT NULL DEFAULT 0,
  atl REAL NOT NULL DEFAULT 0,
  tsb REAL NOT NULL DEFAULT 0,
  ramp_rate_7d REAL NOT NULL DEFAULT 0,
  updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
  PRIMARY KEY (user_id, day)
);

INSERT INTO daily_pmc_v2 (user_id, day, total_tss, ctl, atl, tsb, ramp_rate_7d, updated_at)
SELECT
  COALESCE((SELECT id FROM user ORDER BY createdAt ASC LIMIT 1), 'default_owner'),
  day,
  total_tss,
  ctl,
  atl,
  tsb,
  ramp_rate_7d,
  updated_at
FROM daily_pmc;

DROP TABLE daily_pmc;
ALTER TABLE daily_pmc_v2 RENAME TO daily_pmc;

-- 5. Per-user external provider connections (Strava, Garmin Personal API)
CREATE TABLE IF NOT EXISTS provider_connections (
  user_id TEXT NOT NULL,
  provider TEXT NOT NULL CHECK (provider IN ('strava', 'garmin_personal')),
  credentials_encrypted TEXT,
  access_token TEXT,
  refresh_token TEXT,
  expires_at INTEGER,
  scope TEXT NOT NULL DEFAULT '',
  external_athlete_id TEXT,
  last_sync_at TEXT,
  sync_cursor TEXT,
  last_error TEXT,
  updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
  PRIMARY KEY (user_id, provider)
);

INSERT OR IGNORE INTO provider_connections (
  user_id, provider, access_token, refresh_token, expires_at, scope, external_athlete_id, updated_at
)
SELECT
  COALESCE((SELECT id FROM user ORDER BY createdAt ASC LIMIT 1), 'default_owner'),
  provider,
  access_token,
  refresh_token,
  expires_at,
  scope,
  athlete_external_id,
  updated_at
FROM oauth_tokens
WHERE provider = 'strava';

-- 6. Extend existing FK-referenced tables cleanly via ALTER TABLE
ALTER TABLE training_blocks ADD COLUMN user_id TEXT NOT NULL DEFAULT 'default_owner';
ALTER TABLE training_blocks ADD COLUMN sport TEXT;
UPDATE training_blocks
SET user_id = (SELECT id FROM user ORDER BY createdAt ASC LIMIT 1)
WHERE EXISTS (SELECT 1 FROM user) AND user_id = 'default_owner';
CREATE INDEX IF NOT EXISTS idx_training_blocks_user_active
  ON training_blocks (user_id, active, start_date DESC);

ALTER TABLE workouts ADD COLUMN user_id TEXT NOT NULL DEFAULT 'default_owner';
ALTER TABLE workouts ADD COLUMN sport TEXT NOT NULL DEFAULT 'cycling';
UPDATE workouts
SET user_id = (SELECT id FROM user ORDER BY createdAt ASC LIMIT 1)
WHERE EXISTS (SELECT 1 FROM user) AND user_id = 'default_owner';
CREATE INDEX IF NOT EXISTS idx_workouts_user_sport
  ON workouts (user_id, archived, sport, category, updated_at DESC);

ALTER TABLE rides ADD COLUMN user_id TEXT NOT NULL DEFAULT 'default_owner';
ALTER TABLE rides ADD COLUMN sport TEXT NOT NULL DEFAULT 'cycling';
ALTER TABLE rides ADD COLUMN sub_sport TEXT;
ALTER TABLE rides ADD COLUMN external_provider TEXT;
ALTER TABLE rides ADD COLUMN external_id TEXT;
ALTER TABLE rides ADD COLUMN distance_m REAL;
ALTER TABLE rides ADD COLUMN elevation_gain_m REAL;
ALTER TABLE rides ADD COLUMN elevation_loss_m REAL;
ALTER TABLE rides ADD COLUMN avg_pace_s_per_km REAL;
ALTER TABLE rides ADD COLUMN gap_s_per_km REAL;
ALTER TABLE rides ADD COLUMN pa_hr_decoupling REAL;
ALTER TABLE rides ADD COLUMN running_dynamics_json TEXT NOT NULL DEFAULT '{}';
ALTER TABLE rides ADD COLUMN threshold_pace_snapshot REAL;
UPDATE rides
SET user_id = (SELECT id FROM user ORDER BY createdAt ASC LIMIT 1)
WHERE EXISTS (SELECT 1 FROM user) AND user_id = 'default_owner';

CREATE INDEX IF NOT EXISTS idx_rides_user_day ON rides (user_id, ride_day DESC, started_at DESC);
CREATE INDEX IF NOT EXISTS idx_rides_user_sport ON rides (user_id, sport, started_at DESC);
CREATE UNIQUE INDEX IF NOT EXISTS idx_rides_user_external_unique
  ON rides (user_id, external_provider, external_id)
  WHERE external_provider IS NOT NULL AND external_id IS NOT NULL;

ALTER TABLE planned_sessions ADD COLUMN user_id TEXT NOT NULL DEFAULT 'default_owner';
UPDATE planned_sessions
SET user_id = (SELECT id FROM user ORDER BY createdAt ASC LIMIT 1)
WHERE EXISTS (SELECT 1 FROM user) AND user_id = 'default_owner';
CREATE INDEX IF NOT EXISTS idx_planned_sessions_user_date
  ON planned_sessions (user_id, scheduled_date ASC, status);

ALTER TABLE routes ADD COLUMN user_id TEXT NOT NULL DEFAULT 'default_owner';
UPDATE routes
SET user_id = (SELECT id FROM user ORDER BY createdAt ASC LIMIT 1)
WHERE EXISTS (SELECT 1 FROM user) AND user_id = 'default_owner';
CREATE INDEX IF NOT EXISTS idx_routes_user_created_at
  ON routes (user_id, created_at DESC);

ALTER TABLE mcp_oauth_codes ADD COLUMN user_id TEXT NOT NULL DEFAULT 'default_owner';
ALTER TABLE mcp_oauth_tokens ADD COLUMN user_id TEXT NOT NULL DEFAULT 'default_owner';
ALTER TABLE oauth_states ADD COLUMN user_id TEXT NOT NULL DEFAULT 'default_owner';
UPDATE mcp_oauth_tokens
SET user_id = (SELECT id FROM user ORDER BY createdAt ASC LIMIT 1)
WHERE EXISTS (SELECT 1 FROM user) AND user_id = 'default_owner';
CREATE INDEX IF NOT EXISTS idx_mcp_oauth_tokens_user ON mcp_oauth_tokens (user_id, revoked, expires_at);

-- 7. Per-activity lap / km split table (auto-parsed from FIT laps or GPS splits)
CREATE TABLE IF NOT EXISTS activity_laps (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  user_id TEXT NOT NULL DEFAULT 'default_owner',
  ride_uuid TEXT NOT NULL REFERENCES rides(ride_uuid) ON DELETE CASCADE,
  lap_index INTEGER NOT NULL,
  duration_s INTEGER NOT NULL CHECK (duration_s >= 0),
  distance_m REAL,
  avg_pace_s_per_km REAL,
  gap_s_per_km REAL,
  avg_power INTEGER,
  avg_hr INTEGER,
  max_hr INTEGER,
  avg_cadence INTEGER,
  elevation_gain_m REAL,
  elevation_loss_m REAL,
  UNIQUE (ride_uuid, lap_index)
);

CREATE INDEX IF NOT EXISTS idx_activity_laps_user_ride
  ON activity_laps (user_id, ride_uuid, lap_index ASC);

-- 8. Daily health & readiness biometrics (auto-ingested from Garmin Personal API or archive)
CREATE TABLE IF NOT EXISTS daily_biometrics (
  user_id TEXT NOT NULL,
  day TEXT NOT NULL,
  hrv_rmssd_ms REAL,
  hrv_status TEXT,
  resting_hr_bpm INTEGER,
  sleep_duration_s INTEGER,
  sleep_deep_s INTEGER,
  sleep_rem_s INTEGER,
  sleep_light_s INTEGER,
  sleep_awake_s INTEGER,
  sleep_score INTEGER,
  body_battery_high INTEGER,
  body_battery_low INTEGER,
  body_battery_charged INTEGER,
  stress_avg INTEGER,
  steps INTEGER,
  spo2_avg REAL,
  weight_kg REAL,
  cycle_phase TEXT,
  raw_json TEXT NOT NULL DEFAULT '{}',
  source TEXT NOT NULL DEFAULT 'garmin_personal',
  updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
  PRIMARY KEY (user_id, day)
);

CREATE INDEX IF NOT EXISTS idx_daily_biometrics_user_day
  ON daily_biometrics (user_id, day DESC);

-- 9. Per-user device, importer, and personal CLI tokens (SHA-256 hashes only)
CREATE TABLE IF NOT EXISTS user_device_tokens (
  token_hash TEXT PRIMARY KEY,
  user_id TEXT NOT NULL,
  label TEXT NOT NULL,
  scope TEXT NOT NULL CHECK (scope IN ('bridge', 'importer', 'mcp')),
  last_used_at TEXT,
  created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
);

CREATE INDEX IF NOT EXISTS idx_user_device_tokens_user
  ON user_device_tokens (user_id, scope);
</file>

<file path="crates/paincave-worker/migrations/0006_query_performance_indexes.sql">
-- Query performance indexes for per-user trend, ride, workout, and calendar reads.

CREATE INDEX IF NOT EXISTS idx_rides_user_started_at
  ON rides (user_id, started_at DESC);

CREATE INDEX IF NOT EXISTS idx_rides_user_day_started_at
  ON rides (user_id, ride_day DESC, started_at DESC);

CREATE INDEX IF NOT EXISTS idx_workouts_user_archived_sport_updated
  ON workouts (user_id, archived, sport, updated_at DESC);

CREATE INDEX IF NOT EXISTS idx_planned_sessions_user_status_date
  ON planned_sessions (user_id, status, scheduled_date ASC);

CREATE INDEX IF NOT EXISTS idx_ride_peaks_ride_duration
  ON ride_peaks (ride_uuid, duration_s);

CREATE INDEX IF NOT EXISTS idx_ride_intervals_ride_step
  ON ride_intervals (ride_uuid, step_index);
</file>

<file path="crates/paincave-worker/migrations/0007_routes_default_and_loop.sql">
-- PainCave D1 SQLite Migration 0007: Route loop flag & per-user default route
ALTER TABLE routes ADD COLUMN loop_route INTEGER NOT NULL DEFAULT 1;
ALTER TABLE athlete_profile ADD COLUMN default_route_id TEXT;
</file>

<file path="crates/paincave-worker/migrations/0008_audit_hardening.sql">
-- PainCave D1 SQLite Migration 0008: Audit hardening for timezone and TSS provenance

ALTER TABLE rides ADD COLUMN tss_source TEXT NOT NULL DEFAULT 'duration_fallback';

UPDATE athlete_profile
SET timezone = 'America/Toronto'
WHERE upper(trim(timezone)) IN ('EST', 'EDT');

UPDATE athlete_profile
SET timezone = 'America/Chicago'
WHERE upper(trim(timezone)) IN ('CST', 'CDT');

UPDATE athlete_profile
SET timezone = 'America/Denver'
WHERE upper(trim(timezone)) IN ('MST', 'MDT');

UPDATE athlete_profile
SET timezone = 'America/Los_Angeles'
WHERE upper(trim(timezone)) IN ('PST', 'PDT');

UPDATE athlete_profile
SET timezone = 'America/Anchorage'
WHERE upper(trim(timezone)) IN ('AKST', 'AKDT');

UPDATE athlete_profile
SET timezone = 'Pacific/Honolulu'
WHERE upper(trim(timezone)) = 'HST';

UPDATE athlete_profile
SET timezone = 'America/St_Johns'
WHERE upper(trim(timezone)) IN ('NST', 'NDT');

UPDATE athlete_profile
SET timezone = 'UTC'
WHERE upper(trim(timezone)) = 'GMT';
</file>

<file path="crates/paincave-worker/src/cf_runtime.rs">
//! Cloudflare Workers (`wasm32-unknown-unknown`) `Runtime` implementation and entrypoint.

use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde_json::Value;
use worker::wasm_bindgen::JsValue;
use worker::{
    Context, D1Database, Data, Env, Fetch, Headers, HttpMetadata, Method, Request, RequestInit,
    Response, ScheduleContext, ScheduledEvent, console_error, console_log, console_warn, event,
    js_sys,
};

use crate::runtime::{
    AppRequest, AppResponse, DbMeta, HttpMethod, HttpRequestOut, HttpResponseOut, R2PutMeta,
    Runtime, SqlRow, SqlVal,
};
use crate::services::garmin_sync::sync_all_connected_garmin_users;
use crate::services::strava_client::retry_pending_strava_uploads;
use crate::{handle_request, is_dynamic_worker_path, max_body_bytes_for_path};

enum CfContextHandle {
    Fetch(Context),
    Scheduled(ScheduleContext),
}

/// Cloudflare Workers binding wrapper implementing `Runtime`.
pub struct CfRuntime {
    env: Env,
    ctx: CfContextHandle,
}

impl CfRuntime {
    fn db(&self) -> Result<D1Database, String> {
        self.env
            .d1("DB")
            .map_err(|e| format!("D1 binding error: {e}"))
    }

    fn bucket(&self) -> Result<worker::Bucket, String> {
        self.env
            .bucket("RIDES_BUCKET")
            .map_err(|e| format!("R2 binding error: {e}"))
    }
}

fn sql_vals_to_js(params: &[SqlVal]) -> Vec<JsValue> {
    params
        .iter()
        .map(|p| match p {
            SqlVal::Null => JsValue::NULL,
            // Bind integers as f64 because D1 rejects JS BigInt (`i64` -> `BigInt`).
            SqlVal::Int(n) => JsValue::from_f64(*n as f64),
            SqlVal::Real(v) => JsValue::from_f64(*v),
            SqlVal::Text(s) => JsValue::from_str(s),
            SqlVal::Blob(b) => js_sys::Uint8Array::from(b.as_slice()).into(),
        })
        .collect()
}

fn to_worker_method(m: HttpMethod) -> Method {
    match m {
        HttpMethod::Get | HttpMethod::Other => Method::Get,
        HttpMethod::Post => Method::Post,
        HttpMethod::Put => Method::Put,
        HttpMethod::Patch => Method::Patch,
        HttpMethod::Delete => Method::Delete,
        HttpMethod::Options => Method::Options,
        HttpMethod::Head => Method::Head,
    }
}

fn from_worker_method(m: Method) -> HttpMethod {
    match m {
        Method::Get => HttpMethod::Get,
        Method::Post => HttpMethod::Post,
        Method::Put => HttpMethod::Put,
        Method::Patch => HttpMethod::Patch,
        Method::Delete => HttpMethod::Delete,
        Method::Options => HttpMethod::Options,
        Method::Head => HttpMethod::Head,
        _ => HttpMethod::Other,
    }
}

#[async_trait(?Send)]
impl Runtime for CfRuntime {
    async fn db_all(&self, sql: &str, params: &[SqlVal]) -> Result<Vec<SqlRow>, String> {
        let db = self.db()?;
        let bound = sql_vals_to_js(params);
        let stmt = db
            .prepare(sql)
            .bind(&bound)
            .map_err(|e| format!("D1 bind error: {e}"))?;
        let res = stmt
            .all()
            .await
            .map_err(|e| format!("D1 query error: {e}"))?;
        res.results::<SqlRow>()
            .map_err(|e| format!("D1 decode error: {e}"))
    }

    async fn db_first(&self, sql: &str, params: &[SqlVal]) -> Result<Option<SqlRow>, String> {
        let db = self.db()?;
        let bound = sql_vals_to_js(params);
        let stmt = db
            .prepare(sql)
            .bind(&bound)
            .map_err(|e| format!("D1 bind error: {e}"))?;
        stmt.first::<SqlRow>(None)
            .await
            .map_err(|e| format!("D1 query error: {e}"))
    }

    async fn db_run(&self, sql: &str, params: &[SqlVal]) -> Result<DbMeta, String> {
        let db = self.db()?;
        let bound = sql_vals_to_js(params);
        let stmt = db
            .prepare(sql)
            .bind(&bound)
            .map_err(|e| format!("D1 bind error: {e}"))?;
        let res = stmt.run().await.map_err(|e| format!("D1 run error: {e}"))?;
        let changes = res
            .meta()
            .ok()
            .flatten()
            .and_then(|m| m.changes)
            .unwrap_or(0);
        Ok(DbMeta { changes })
    }

    async fn db_batch(&self, stmts: Vec<(String, Vec<SqlVal>)>) -> Result<(), String> {
        if stmts.is_empty() {
            return Ok(());
        }
        let db = self.db()?;
        let mut prepared = Vec::with_capacity(stmts.len());
        for (sql, params) in stmts {
            let bound = sql_vals_to_js(&params);
            let stmt = db
                .prepare(&sql)
                .bind(&bound)
                .map_err(|e| format!("D1 batch bind error: {e}"))?;
            prepared.push(stmt);
        }
        db.batch(prepared)
            .await
            .map_err(|e| format!("D1 batch error: {e}"))?;
        Ok(())
    }

    async fn r2_get(&self, key: &str) -> Result<Option<Vec<u8>>, String> {
        let bucket = self.bucket()?;
        let obj_opt = bucket
            .get(key)
            .execute()
            .await
            .map_err(|e| format!("R2 get error: {e}"))?;
        let Some(obj) = obj_opt else {
            return Ok(None);
        };
        let Some(body) = obj.body() else {
            return Ok(Some(Vec::new()));
        };
        let bytes = body
            .bytes()
            .await
            .map_err(|e| format!("R2 body read error: {e}"))?;
        Ok(Some(bytes))
    }

    async fn r2_put(&self, key: &str, bytes: Vec<u8>, meta: R2PutMeta) -> Result<(), String> {
        let bucket = self.bucket()?;
        let http_meta = HttpMetadata {
            content_type: meta.content_type,
            ..Default::default()
        };
        let custom: HashMap<String, String> = meta.custom.into_iter().collect();
        bucket
            .put(key, Data::Bytes(bytes))
            .http_metadata(http_meta)
            .custom_metadata(custom)
            .execute()
            .await
            .map_err(|e| format!("R2 put error: {e}"))?;
        Ok(())
    }

    async fn r2_delete(&self, key: &str) -> Result<(), String> {
        let bucket = self.bucket()?;
        bucket
            .delete(key)
            .await
            .map_err(|e| format!("R2 delete error: {e}"))
    }

    async fn http_fetch(&self, req: HttpRequestOut) -> Result<HttpResponseOut, String> {
        let headers = Headers::new();
        for (k, v) in &req.headers {
            headers
                .append(k, v)
                .map_err(|e| format!("Header error: {e}"))?;
        }
        let mut init = RequestInit::new();
        init.with_method(to_worker_method(req.method));
        init.with_headers(headers);
        if let Some(body) = req.body {
            let arr = js_sys::Uint8Array::from(body.as_slice());
            init.with_body(Some(arr.into()));
        }

        let cf_req = Request::new_with_init(&req.url, &init)
            .map_err(|e| format!("Request build error: {e}"))?;
        let mut resp = Fetch::Request(cf_req)
            .send()
            .await
            .map_err(|e| format!("Fetch error: {e}"))?;
        let status = resp.status_code();
        let resp_headers: Vec<(String, String)> = resp.headers().entries().collect();
        let bytes = resp
            .bytes()
            .await
            .map_err(|e| format!("Fetch body read error: {e}"))?;
        Ok(HttpResponseOut {
            status,
            headers: resp_headers,
            body: bytes,
        })
    }

    async fn fetch_asset(&self, _req: &AppRequest) -> Result<AppResponse, String> {
        Ok(AppResponse::error(404, "Not found"))
    }

    fn env_var(&self, name: &str) -> Option<String> {
        self.env
            .var(name)
            .ok()
            .map(|v| v.to_string())
            .or_else(|| self.env.secret(name).ok().map(|s| s.to_string()))
    }

    fn now_utc(&self) -> DateTime<Utc> {
        Utc::now()
    }

    fn spawn_background(&self, fut: Pin<Box<dyn Future<Output = ()> + 'static>>) {
        match &self.ctx {
            CfContextHandle::Fetch(ctx) => ctx.wait_until(fut),
            CfContextHandle::Scheduled(ctx) => ctx.wait_until(fut),
        }
    }

    fn log_json(&self, level: &str, message: &str, fields: Value) {
        let payload = serde_json::json!({
            "ts": self.now_utc().to_rfc3339(),
            "level": level,
            "message": message,
            "fields": fields,
        })
        .to_string();
        match level {
            "error" => console_error!("{payload}"),
            "warn" => console_warn!("{payload}"),
            _ => console_log!("{payload}"),
        }
    }
}

fn app_response_to_worker(resp: AppResponse) -> worker::Result<Response> {
    let headers = Headers::new();
    for (k, v) in &resp.headers {
        let _ = headers.append(k, v);
    }
    let out = if resp.body.is_empty() {
        Response::empty()?
    } else {
        Response::from_bytes(resp.body)?
    };
    Ok(out.with_status(resp.status).with_headers(headers))
}

#[event(fetch)]
pub async fn fetch(mut req: Request, env: Env, ctx: Context) -> worker::Result<Response> {
    let path = req.path();
    if !is_dynamic_worker_path(&path) {
        if let Ok(assets) = env.assets("ASSETS") {
            let mut asset_resp = assets.fetch_request(req).await?;
            let hdrs = asset_resp.headers_mut();
            let _ = hdrs.set("X-Content-Type-Options", "nosniff");
            let _ = hdrs.set("X-Frame-Options", "DENY");
            let _ = hdrs.set("Referrer-Policy", "no-referrer");
            return Ok(asset_resp);
        }
        return Response::error("Not Found", 404);
    }

    let method = from_worker_method(req.method());
    let url = req.url()?.to_string();
    let headers: Vec<(String, String)> = req.headers().entries().collect();
    if method == HttpMethod::Other {
        return app_response_to_worker(crate::apply_security_headers(
            AppResponse::error(405, "Method not allowed"),
            &path,
            method,
        ));
    }

    let max_body = max_body_bytes_for_path(&path);
    if !matches!(method, HttpMethod::Get | HttpMethod::Head)
        && let Some(cl_val) = headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case("content-length"))
            .and_then(|(_, v)| v.trim().parse::<usize>().ok())
        && cl_val > max_body
    {
        return app_response_to_worker(crate::apply_security_headers(
            AppResponse::error(413, "Payload too large"),
            &path,
            method,
        ));
    }

    let body = if matches!(method, HttpMethod::Get | HttpMethod::Head) {
        Vec::new()
    } else {
        req.bytes().await.unwrap_or_default()
    };
    if body.len() > max_body {
        return app_response_to_worker(crate::apply_security_headers(
            AppResponse::error(413, "Payload too large"),
            &path,
            method,
        ));
    }

    let rt: Rc<dyn Runtime> = Rc::new(CfRuntime {
        env,
        ctx: CfContextHandle::Fetch(ctx),
    });
    let app_req = AppRequest {
        method,
        url,
        headers,
        body,
    };
    let app_resp = handle_request(rt, app_req).await;
    app_response_to_worker(app_resp)
}

#[event(scheduled)]
pub async fn scheduled(_event: ScheduledEvent, env: Env, ctx: ScheduleContext) {
    let rt: Rc<dyn Runtime> = Rc::new(CfRuntime {
        env,
        ctx: CfContextHandle::Scheduled(ctx.clone()),
    });
    let rt_run = Rc::clone(&rt);
    ctx.wait_until(async move {
        if let Err(err) = sync_all_connected_garmin_users(rt_run.as_ref()).await {
            rt_run.log_json("error", "garmin cron sweep error", Value::String(err));
        }
        if let Err(err) = retry_pending_strava_uploads(rt_run.as_ref()).await {
            rt_run.log_json("warn", "strava cron retry error", Value::String(err));
        }
    });
}
</file>

<file path="crates/paincave-worker/src/multipart.rs">
//! Pure-Rust RFC-7578 `multipart/form-data` parser and serializer.
//!
//! Shared across both Cloudflare Workers (`wasm32`) and native `rusqlite` tests
//! so incoming uploads (`POST /api/rides`, `POST /api/routes/gpx`) and outbound
//! Strava uploads (`POST /api/v3/uploads`) execute identical byte logic.

const MAX_MULTIPART_PARTS: usize = 32;
const MAX_PART_HEADER_BYTES: usize = 16 * 1024;

/// A decoded field or file part from a `multipart/form-data` request body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MultipartPart {
    /// Form field `name` attribute.
    pub name: String,
    /// Optional uploaded `filename` attribute.
    pub filename: Option<String>,
    /// Optional `Content-Type` header of this part.
    pub content_type: Option<String>,
    /// Raw payload bytes of this part.
    pub data: Vec<u8>,
}

/// Extract the `boundary=...` parameter from a `Content-Type: multipart/form-data` header.
pub fn extract_boundary(content_type: &str) -> Option<String> {
    let lower = content_type.to_ascii_lowercase();
    if !lower.contains("multipart/form-data") {
        return None;
    }
    for segment in content_type.split(';') {
        let trimmed = segment.trim();
        if let Some((key, raw_val)) = trimmed.split_once('=')
            && key.trim().eq_ignore_ascii_case("boundary")
        {
            let unquoted = raw_val.trim().trim_matches('"').trim();
            if !unquoted.is_empty() {
                return Some(unquoted.to_owned());
            }
        }
    }
    None
}

/// Parse a `multipart/form-data` body given the request's `Content-Type` header.
pub fn parse_multipart(content_type: &str, body: &[u8]) -> Result<Vec<MultipartPart>, String> {
    let boundary =
        extract_boundary(content_type).ok_or_else(|| "Missing multipart boundary".to_owned())?;
    let delimiter = format!("--{boundary}").into_bytes();
    let mut parts = Vec::new();

    let mut pos = find_subsequence(body, &delimiter)
        .ok_or_else(|| "Invalid multipart body: boundary not found".to_owned())?;
    pos += delimiter.len();

    while pos < body.len() {
        if body[pos..].starts_with(b"--") {
            break;
        }
        if parts.len() >= MAX_MULTIPART_PARTS {
            return Err(format!(
                "Multipart body exceeds maximum part count ({MAX_MULTIPART_PARTS})"
            ));
        }
        if body[pos..].starts_with(b"\r\n") {
            pos += 2;
        } else if body[pos..].starts_with(b"\n") {
            pos += 1;
        } else {
            return Err("Malformed multipart boundary line ending".to_owned());
        }

        let (header_end, sep_len) = find_header_end(&body[pos..])
            .ok_or_else(|| "Malformed multipart part: missing header terminator".to_owned())?;
        if header_end > MAX_PART_HEADER_BYTES {
            return Err("Malformed multipart part: headers exceed size limit".to_owned());
        }
        let header_bytes = &body[pos..pos + header_bytes_len(header_end)];
        let header_text = String::from_utf8_lossy(header_bytes);
        pos += header_end + sep_len;

        let next_delim = find_next_boundary(&body[pos..], &delimiter)
            .ok_or_else(|| "Malformed multipart part: missing closing boundary".to_owned())?;
        let data = trim_trailing_line_break(&body[pos..pos + next_delim.content_end]).to_vec();
        pos += next_delim.next_after_delim;

        let (name, filename, part_ct) = parse_part_headers(&header_text)?;
        parts.push(MultipartPart {
            name,
            filename,
            content_type: part_ct,
            data,
        });
    }

    Ok(parts)
}

fn header_bytes_len(n: usize) -> usize {
    n
}

struct NextBoundary {
    content_end: usize,
    next_after_delim: usize,
}

fn find_header_end(buf: &[u8]) -> Option<(usize, usize)> {
    let mut i = 0;
    while i < buf.len() {
        if buf[i..].starts_with(b"\r\n\r\n") {
            return Some((i, 4));
        }
        if buf[i..].starts_with(b"\n\n") {
            return Some((i, 2));
        }
        i += 1;
    }
    None
}

fn find_subsequence(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() {
        return Some(0);
    }
    haystack.windows(needle.len()).position(|w| w == needle)
}

fn find_next_boundary(rest: &[u8], delimiter: &[u8]) -> Option<NextBoundary> {
    let mut search_from = 0;
    while let Some(rel) = find_subsequence(&rest[search_from..], delimiter) {
        let idx = search_from + rel;
        let at_line_start =
            idx == 0 || rest[..idx].ends_with(b"\r\n") || rest[..idx].ends_with(b"\n");
        let after = idx + delimiter.len();
        let followed_by_eol_or_end = after >= rest.len()
            || rest[after..].starts_with(b"\r\n")
            || rest[after..].starts_with(b"\n")
            || rest[after..].starts_with(b"--");
        if at_line_start && followed_by_eol_or_end {
            return Some(NextBoundary {
                content_end: idx,
                next_after_delim: after,
            });
        }
        search_from = idx + 1;
    }
    None
}

fn trim_trailing_line_break(bytes: &[u8]) -> &[u8] {
    if let Some(stripped) = bytes.strip_suffix(b"\r\n") {
        stripped
    } else if let Some(stripped) = bytes.strip_suffix(b"\n") {
        stripped
    } else {
        bytes
    }
}

fn parse_part_headers(
    header_text: &str,
) -> Result<(String, Option<String>, Option<String>), String> {
    let mut name: Option<String> = None;
    let mut filename: Option<String> = None;
    let mut content_type: Option<String> = None;

    for raw_line in header_text.lines() {
        let line = raw_line.trim_end_matches('\r');
        let Some((hdr_name, hdr_val)) = line.split_once(':') else {
            continue;
        };
        let hdr_name_lc = hdr_name.trim().to_ascii_lowercase();
        let hdr_val = hdr_val.trim();
        if hdr_name_lc == "content-disposition" {
            for param in hdr_val.split(';') {
                let p = param.trim();
                if let Some((k, v)) = p.split_once('=') {
                    let k_lc = k.trim().to_ascii_lowercase();
                    let v_clean = v.trim().trim_matches('"').to_owned();
                    if k_lc == "name" {
                        name = Some(v_clean);
                    } else if k_lc == "filename" {
                        filename = Some(v_clean);
                    }
                }
            }
        } else if hdr_name_lc == "content-type" && !hdr_val.is_empty() {
            content_type = Some(hdr_val.to_owned());
        }
    }

    let field_name =
        name.ok_or_else(|| "Multipart part missing Content-Disposition name".to_owned())?;
    Ok((field_name, filename, content_type))
}

/// Builder for outgoing `multipart/form-data` payloads (e.g., Strava FIT upload).
#[derive(Debug, Clone)]
pub struct MultipartBuilder {
    boundary: String,
    body: Vec<u8>,
}

impl MultipartBuilder {
    /// Construct a new builder with a random boundary token.
    pub fn new() -> Self {
        let rand_hex = paincave_core::crypto::generate_secure_token_hex(12);
        Self {
            boundary: format!("----paincaveBoundary{rand_hex}"),
            body: Vec::new(),
        }
    }

    /// Append a UTF-8 form field.
    pub fn text(mut self, name: &str, value: &str) -> Self {
        let safe_name = name.replace(['"', '\r', '\n'], "");
        self.body.extend_from_slice(
            format!(
                "--{}\r\nContent-Disposition: form-data; name=\"{safe_name}\"\r\n\r\n",
                self.boundary
            )
            .as_bytes(),
        );
        self.body.extend_from_slice(value.as_bytes());
        self.body.extend_from_slice(b"\r\n");
        self
    }

    /// Append a binary file upload field.
    pub fn file(mut self, name: &str, filename: &str, content_type: &str, bytes: &[u8]) -> Self {
        let safe_name = name.replace(['"', '\r', '\n'], "");
        let safe_file = filename.replace(['"', '\r', '\n'], "");
        self.body.extend_from_slice(
            format!(
                "--{}\r\nContent-Disposition: form-data; name=\"{safe_name}\"; filename=\"{safe_file}\"\r\nContent-Type: {content_type}\r\n\r\n",
                self.boundary
            )
            .as_bytes(),
        );
        self.body.extend_from_slice(bytes);
        self.body.extend_from_slice(b"\r\n");
        self
    }

    /// Finalize the multipart payload and return `(Content-Type, body_bytes)`.
    pub fn finish(mut self) -> (String, Vec<u8>) {
        self.body
            .extend_from_slice(format!("--{}--\r\n", self.boundary).as_bytes());
        let content_type = format!("multipart/form-data; boundary={}", self.boundary);
        (content_type, self.body)
    }
}

impl Default for MultipartBuilder {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn multipart_roundtrip_preserves_text_and_binary_parts() {
        let fit_bytes = vec![14_u8, 0x20, 0x00, 0x01, b'.', b'F', b'I', b'T', 0xFF, 0x00];
        let (ct, body) = MultipartBuilder::new()
            .text("data_type", "fit")
            .text("sport_type", "VirtualRide")
            .file("file", "ride.fit", "application/vnd.ant.fit", &fit_bytes)
            .finish();

        let parts = match parse_multipart(&ct, &body) {
            Ok(p) => p,
            Err(e) => panic!("expected valid multipart: {e}"),
        };
        assert_eq!(parts.len(), 3);
        assert_eq!(parts[0].name, "data_type");
        assert_eq!(parts[0].data, b"fit");
        assert_eq!(parts[1].name, "sport_type");
        assert_eq!(parts[1].data, b"VirtualRide");
        assert_eq!(parts[2].name, "file");
        assert_eq!(parts[2].filename.as_deref(), Some("ride.fit"));
        assert_eq!(parts[2].data, fit_bytes);
    }
}
</file>

<file path="crates/paincave-core/src/routes/gpx.rs">
use std::f64::consts::PI;
use std::sync::LazyLock;

use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::physiology::to_fixed_dp;
use crate::protocol::{RoutePoint, TelemetrySample};

const MAX_GPX_BYTES: usize = 5 * 1024 * 1024;
const MAX_GPX_RAW_POINTS: usize = 100_000;

static RE_GPX_TRK_NAME: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)<trk\b[^>]*>[\s\S]*?<name\b[^>]*>([\s\S]*?)</name>")
        .unwrap_or_else(|_| unreachable!())
});
static RE_GPX_META_NAME: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)<metadata\b[^>]*>[\s\S]*?<name\b[^>]*>([\s\S]*?)</name>")
        .unwrap_or_else(|_| unreachable!())
});
static RE_GPX_ANY_NAME: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)<name\b[^>]*>([\s\S]*?)</name>").unwrap_or_else(|_| unreachable!())
});
static RE_GPX_OPEN_PT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)<(trkpt|rtept)\b([^>]*)>").unwrap_or_else(|_| unreachable!())
});
static RE_GPX_LAT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)\blat\s*=\s*(?:"([^"]+)"|'([^']+)')"#).unwrap_or_else(|_| unreachable!())
});
static RE_GPX_LON: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)\blon\s*=\s*(?:"([^"]+)"|'([^']+)')"#).unwrap_or_else(|_| unreachable!())
});
static RE_GPX_ELE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)<ele\b[^>]*>([\s\S]*?)</ele>").unwrap_or_else(|_| unreachable!())
});

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnalyzedRoute {
    pub name: String,
    pub points: Vec<RoutePoint>,
    pub distance_m: f64,
    pub total_ascent_m: f64,
    pub total_descent_m: f64,
    pub max_grade_pct: f64,
    pub min_elevation_m: f64,
    pub max_elevation_m: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BuiltInRoutePreset {
    pub id: String,
    pub description: String,
    pub loop_route: bool,
    pub name: String,
    pub points: Vec<RoutePoint>,
    pub distance_m: f64,
    pub total_ascent_m: f64,
    pub total_descent_m: f64,
    pub max_grade_pct: f64,
    pub min_elevation_m: f64,
    pub max_elevation_m: f64,
}

pub fn haversine_meters(a: &RoutePoint, b: &RoutePoint) -> f64 {
    if !a.lat_deg.is_finite()
        || !a.lon_deg.is_finite()
        || !b.lat_deg.is_finite()
        || !b.lon_deg.is_finite()
    {
        return 0.0;
    }
    const EARTH_RADIUS_M: f64 = 6_371_000.0;
    let lat1 = a.lat_deg.to_radians();
    let lat2 = b.lat_deg.to_radians();
    let d_lat = (b.lat_deg - a.lat_deg).to_radians();
    let d_lon = (b.lon_deg - a.lon_deg).to_radians();
    let h = (d_lat / 2.0).sin().powi(2) + lat1.cos() * lat2.cos() * (d_lon / 2.0).sin().powi(2);
    2.0 * EARTH_RADIUS_M * h.sqrt().min(1.0).asin()
}

fn unescape_xml(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

fn smooth_elevations(points: &[RoutePoint]) -> Vec<RoutePoint> {
    if points.len() < 3 {
        return points.to_vec();
    }
    let mut out = points.to_vec();
    for i in 1..(points.len() - 1) {
        let smoothed = 0.25 * points[i - 1].elevation_m
            + 0.5 * points[i].elevation_m
            + 0.25 * points[i + 1].elevation_m;
        out[i].elevation_m = to_fixed_dp(smoothed, 2);
    }
    out
}

fn downsample_points(points: &[RoutePoint], max_points: usize) -> Vec<RoutePoint> {
    if points.len() <= max_points {
        return points.to_vec();
    }
    if max_points <= 1 {
        return points.first().cloned().into_iter().collect();
    }
    let mut out = Vec::with_capacity(max_points);
    let step = ((points.len() - 1) as f64) / ((max_points - 1) as f64);
    for i in 0..max_points {
        let idx = (((i as f64) * step).round() as usize).min(points.len() - 1);
        out.push(points[idx]);
    }
    out
}

pub fn analyze_route_points(
    raw_points: &[RoutePoint],
    name: &str,
    max_points: usize,
) -> Result<AnalyzedRoute, String> {
    let mut filtered: Vec<RoutePoint> = Vec::new();
    for pt in raw_points {
        if !pt.lat_deg.is_finite()
            || !pt.lon_deg.is_finite()
            || !pt.elevation_m.is_finite()
            || !(-90.0..=90.0).contains(&pt.lat_deg)
            || !(-180.0..=180.0).contains(&pt.lon_deg)
            || !(-500.0..=9000.0).contains(&pt.elevation_m)
        {
            continue;
        }
        if let Some(prev) = filtered.last()
            && haversine_meters(prev, pt) < 1.0
        {
            continue;
        }
        filtered.push(*pt);
    }

    if filtered.len() < 2 {
        return Err("Route must contain at least 2 distinct GPS points".to_string());
    }

    let mut downsampled = downsample_points(&filtered, max_points);
    for pt in &mut downsampled {
        pt.lat_deg = to_fixed_dp(pt.lat_deg, 6);
        pt.lon_deg = to_fixed_dp(pt.lon_deg, 6);
        pt.elevation_m = to_fixed_dp(pt.elevation_m, 2);
    }
    let smoothed = smooth_elevations(&downsampled);

    let mut distance_m = 0.0_f64;
    let mut total_ascent_m = 0.0_f64;
    let mut total_descent_m = 0.0_f64;
    let mut max_grade_pct = 0.0_f64;
    let mut min_elev = smoothed[0].elevation_m;
    let mut max_elev = smoothed[0].elevation_m;

    for i in 0..smoothed.len() {
        let cur = &smoothed[i];
        min_elev = min_elev.min(cur.elevation_m);
        max_elev = max_elev.max(cur.elevation_m);
        if i == 0 {
            continue;
        }
        let prev = &smoothed[i - 1];
        let seg_m = haversine_meters(prev, cur);
        if seg_m < 0.5 {
            continue;
        }
        distance_m += seg_m;
        let d_elev = cur.elevation_m - prev.elevation_m;
        if d_elev > 0.0 {
            total_ascent_m += d_elev;
        } else if d_elev < 0.0 {
            total_descent_m += -d_elev;
        }
        let grade = ((d_elev / seg_m) * 100.0).clamp(-15.0, 22.0);
        if grade > max_grade_pct {
            max_grade_pct = grade;
        }
    }

    if distance_m <= 0.0 {
        return Err("Route has zero horizontal distance".to_string());
    }

    let cleaned_name: String = name.trim().chars().take(140).collect();
    let final_name = if cleaned_name.is_empty() {
        "Imported Route".to_string()
    } else {
        cleaned_name
    };

    Ok(AnalyzedRoute {
        name: final_name,
        points: smoothed,
        distance_m: to_fixed_dp(distance_m, 1),
        total_ascent_m: to_fixed_dp(total_ascent_m, 1),
        total_descent_m: to_fixed_dp(total_descent_m, 1),
        max_grade_pct: to_fixed_dp(max_grade_pct, 1),
        min_elevation_m: to_fixed_dp(min_elev, 1),
        max_elevation_m: to_fixed_dp(max_elev, 1),
    })
}

fn strip_gpx_fallback_name(fallback: &str) -> String {
    let trimmed = fallback.trim();
    let without_ext = if trimmed.to_ascii_lowercase().ends_with(".gpx") {
        &trimmed[..trimmed.len() - 4]
    } else {
        trimmed
    };
    let mut out = String::new();
    let mut prev_space = false;
    for ch in without_ext.chars() {
        if ch == '_' || ch == '-' {
            if !prev_space {
                out.push(' ');
                prev_space = true;
            }
        } else {
            out.push(ch);
            prev_space = false;
        }
    }
    out.trim().to_string()
}

fn find_closing_tag_ci(haystack: &str, from: usize, tag_lower: &str) -> Option<(usize, usize)> {
    let bytes = haystack.as_bytes();
    let tag_bytes = tag_lower.as_bytes();
    let mut i = from;
    while i + 2 + tag_bytes.len() < bytes.len() {
        if bytes[i] == b'<'
            && bytes[i + 1] == b'/'
            && bytes[i + 2..i + 2 + tag_bytes.len()].eq_ignore_ascii_case(tag_bytes)
        {
            let mut j = i + 2 + tag_bytes.len();
            while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            if j < bytes.len() && bytes[j] == b'>' {
                return Some((i, j + 1));
            }
        }
        i += 1;
    }
    None
}

pub fn parse_gpx_route(gpx_xml: &str, fallback_name: &str) -> Result<AnalyzedRoute, String> {
    if gpx_xml.len() > MAX_GPX_BYTES {
        return Err("GPX file exceeds 5 MiB size limit".to_string());
    }
    let parsed_name = [&RE_GPX_TRK_NAME, &RE_GPX_META_NAME, &RE_GPX_ANY_NAME]
        .iter()
        .find_map(|re| {
            re.captures(gpx_xml)
                .and_then(|c| c.get(1))
                .map(|m| unescape_xml(m.as_str().trim()))
        })
        .unwrap_or_default();

    let resolved_name = if !parsed_name.is_empty() {
        parsed_name
    } else {
        let fb = strip_gpx_fallback_name(fallback_name);
        if fb.is_empty() {
            "Imported GPX Route".to_string()
        } else {
            fb
        }
    };

    let mut raw_points: Vec<RoutePoint> = Vec::new();
    let mut search_from = 0usize;
    let mut missing_trkpt_close = false;
    let mut missing_rtept_close = false;

    while let Some(caps) = RE_GPX_OPEN_PT.captures_at(gpx_xml, search_from) {
        let Some(full_match) = caps.get(0) else {
            break;
        };
        let Some(tag_match) = caps.get(1) else {
            break;
        };
        let raw_tag = tag_match.as_str();
        let is_trkpt = raw_tag.eq_ignore_ascii_case("trkpt");
        let raw_attrs = caps.get(2).map_or("", |m| m.as_str());

        let (attr_str, inner, next_pos) = if let Some(stripped) = raw_attrs.strip_suffix('/') {
            (stripped, "", full_match.end())
        } else {
            let missing_flag = if is_trkpt {
                &mut missing_trkpt_close
            } else {
                &mut missing_rtept_close
            };
            let tag_lower = if is_trkpt { "trkpt" } else { "rtept" };
            if !*missing_flag
                && let Some((c_start, c_end)) =
                    find_closing_tag_ci(gpx_xml, full_match.end(), tag_lower)
            {
                (raw_attrs, &gpx_xml[full_match.end()..c_start], c_end)
            } else {
                *missing_flag = true;
                search_from = full_match.end();
                continue;
            }
        };
        search_from = next_pos;

        let lat = RE_GPX_LAT
            .captures(attr_str)
            .and_then(|c| c.get(1).or_else(|| c.get(2)))
            .and_then(|m| m.as_str().trim().parse::<f64>().ok());
        let lon = RE_GPX_LON
            .captures(attr_str)
            .and_then(|c| c.get(1).or_else(|| c.get(2)))
            .and_then(|m| m.as_str().trim().parse::<f64>().ok());

        let (Some(lat), Some(lon)) = (lat, lon) else {
            continue;
        };
        if !lat.is_finite() || !lon.is_finite() {
            continue;
        }

        let ele = RE_GPX_ELE
            .captures(inner)
            .and_then(|c| c.get(1))
            .and_then(|m| m.as_str().trim().parse::<f64>().ok())
            .filter(|v| v.is_finite())
            .unwrap_or(0.0);

        if raw_points.len() >= MAX_GPX_RAW_POINTS {
            return Err(format!(
                "GPX track points exceed maximum allowed ({MAX_GPX_RAW_POINTS})"
            ));
        }
        raw_points.push(RoutePoint {
            lat_deg: lat,
            lon_deg: lon,
            elevation_m: ele,
        });
    }

    if raw_points.len() < 2 {
        return Err("GPX file contains fewer than 2 valid track points".to_string());
    }

    let analyzed = analyze_route_points(&raw_points, &resolved_name, 900)?;
    Ok(analyzed)
}

/// Extract and re-analyze a contiguous slice `[start_idx..=end_idx]` of route points.
pub fn trim_route_points(
    points: &[RoutePoint],
    start_idx: usize,
    end_idx: usize,
    name: &str,
) -> Result<AnalyzedRoute, String> {
    if points.len() < 2 {
        return Err("Route must contain at least 2 points".to_string());
    }
    if start_idx >= end_idx || end_idx >= points.len() {
        return Err("Invalid trim bounds for route".to_string());
    }
    let sliced = &points[start_idx..=end_idx];
    if sliced.len() < 2 {
        return Err("Trimmed route must contain at least 2 points".to_string());
    }
    analyze_route_points(sliced, name, 900)
}

pub fn extract_route_from_samples(
    samples: &[TelemetrySample],
    name: &str,
) -> Result<AnalyzedRoute, String> {
    let mut raw_points: Vec<RoutePoint> = Vec::new();
    for s in samples {
        if let (Some(lat), Some(lon)) = (s.lat_deg, s.lon_deg)
            && lat.is_finite()
            && lon.is_finite()
        {
            raw_points.push(RoutePoint {
                lat_deg: lat,
                lon_deg: lon,
                elevation_m: s.elevation_m.filter(|e| e.is_finite()).unwrap_or(0.0),
            });
        }
    }
    if raw_points.len() < 2 {
        return Err("Ride FIT file does not contain a GPS track".to_string());
    }
    let analyzed = analyze_route_points(&raw_points, name, 900)?;
    Ok(analyzed)
}

pub fn mont_royal_circuit_preset() -> BuiltInRoutePreset {
    // Public Parc du Mont-Royal / Grand Prix Cycliste de Montréal landmark loop:
    // Avenue du Parc -> Voie Camillien-Houde -> Chemin Remembrance -> Côte-des-Neiges
    // -> Boul. Édouard-Montpetit -> Côte-Sainte-Catherine -> Avenue du Parc.
    let anchors: [(f64, f64, f64); 15] = [
        (45.5142, -73.5882, 72.0),  // Avenue du Parc / Parc Jeanne-Mance base
        (45.5125, -73.5892, 85.0),  // Approach to Camillien-Houde
        (45.5091, -73.5911, 118.0), // Voie Camillien-Houde lower switchback
        (45.5065, -73.5924, 168.0), // Voie Camillien-Houde mid climb
        (45.5042, -73.5934, 212.0), // Belvédère Camillien-Houde crest
        (45.5018, -73.5964, 198.0), // Ridge transition onto Remembrance
        (45.5005, -73.5996, 174.0), // Chemin Remembrance
        (45.4995, -73.6062, 132.0), // Descent toward Côte-des-Neiges
        (45.4995, -73.6115, 96.0),  // Chemin de la Côte-des-Neiges
        (45.5040, -73.6152, 84.0),  // Turn north onto Édouard-Montpetit
        (45.5102, -73.6130, 88.0),  // Édouard-Montpetit / Vincent-d'Indy rise
        (45.5150, -73.6085, 86.0),  // Chemin de la Côte-Sainte-Catherine
        (45.5174, -73.6012, 78.0),  // Outremont false flat
        (45.5162, -73.5935, 74.0),  // Return via Laurier / Parc approach
        (45.5142, -73.5882, 72.0),  // Close loop on Avenue du Parc
    ];
    let mut points = Vec::with_capacity(anchors.len() * 6);
    for pair in anchors.windows(2) {
        let steps = 6_usize;
        for s in 0..steps {
            let t = (s as f64) / (steps as f64);
            points.push(RoutePoint {
                lat_deg: pair[0].0 + (pair[1].0 - pair[0].0) * t,
                lon_deg: pair[0].1 + (pair[1].1 - pair[0].1) * t,
                elevation_m: pair[0].2 + (pair[1].2 - pair[0].2) * t,
            });
        }
    }
    if let Some(last) = anchors.last() {
        points.push(RoutePoint {
            lat_deg: last.0,
            lon_deg: last.1,
            elevation_m: last.2,
        });
    }
    let analyzed = analyze_route_points(&points, "Mont-Royal Circuit (Montréal)", 900)
        .unwrap_or_else(|_| AnalyzedRoute {
            name: "Mont-Royal Circuit (Montréal)".to_string(),
            points,
            distance_m: 8_200.0,
            total_ascent_m: 150.0,
            total_descent_m: 150.0,
            max_grade_pct: 8.5,
            min_elevation_m: 72.0,
            max_elevation_m: 212.0,
        });
    BuiltInRoutePreset {
        id: "preset-mont-royal-loop".to_string(),
        description:
            "Public Parc du Mont-Royal looping circuit via Voie Camillien-Houde & Chemin Remembrance."
                .to_string(),
        loop_route: true,
        name: analyzed.name,
        points: analyzed.points,
        distance_m: analyzed.distance_m,
        total_ascent_m: analyzed.total_ascent_m,
        total_descent_m: analyzed.total_descent_m,
        max_grade_pct: analyzed.max_grade_pct,
        min_elevation_m: analyzed.min_elevation_m,
        max_elevation_m: analyzed.max_elevation_m,
    }
}

fn build_oval_preset(
    id: &str,
    name: &str,
    description: &str,
    radius_lat_deg: f64,
    radius_lon_deg: f64,
    steps: usize,
    elevation_fn: impl Fn(f64) -> f64,
) -> BuiltInRoutePreset {
    let mut points = Vec::with_capacity(steps + 1);
    let center_lat = 0.05;
    let center_lon = 0.05;
    for i in 0..=steps {
        let frac = (i as f64) / (steps as f64);
        let angle = frac * PI * 2.0;
        points.push(RoutePoint {
            lat_deg: center_lat + angle.sin() * radius_lat_deg,
            lon_deg: center_lon + angle.cos() * radius_lon_deg,
            elevation_m: elevation_fn(frac),
        });
    }
    let analyzed = analyze_route_points(&points, name, 900).unwrap_or_else(|_| AnalyzedRoute {
        name: name.to_string(),
        points,
        distance_m: 1000.0,
        total_ascent_m: 0.0,
        total_descent_m: 0.0,
        max_grade_pct: 0.0,
        min_elevation_m: 0.0,
        max_elevation_m: 0.0,
    });
    BuiltInRoutePreset {
        id: id.to_string(),
        description: description.to_string(),
        loop_route: true,
        name: analyzed.name,
        points: analyzed.points,
        distance_m: analyzed.distance_m,
        total_ascent_m: analyzed.total_ascent_m,
        total_descent_m: analyzed.total_descent_m,
        max_grade_pct: analyzed.max_grade_pct,
        min_elevation_m: analyzed.min_elevation_m,
        max_elevation_m: analyzed.max_elevation_m,
    }
}

fn build_switchback_climb_preset() -> BuiltInRoutePreset {
    let mut points: Vec<RoutePoint> = Vec::with_capacity(121);
    let steps = 120usize;
    let mut elev = 420.0_f64;
    for i in 0..=steps {
        let frac = (i as f64) / (steps as f64);
        let switchback = (frac * PI * 10.0).sin() * 0.0022;
        let lat = 0.08 + frac * 0.085;
        let lon = 0.08 + switchback;
        let grade_pct = 7.2 + 2.4 * (frac * PI * 6.0).sin() + if frac > 0.78 { 1.8 } else { 0.0 };
        if let Some(prev) = points.last() {
            let seg_m = haversine_meters(
                prev,
                &RoutePoint {
                    lat_deg: lat,
                    lon_deg: lon,
                    elevation_m: elev,
                },
            );
            elev += (seg_m * grade_pct) / 100.0;
        }
        points.push(RoutePoint {
            lat_deg: lat,
            lon_deg: lon,
            elevation_m: elev,
        });
    }
    let analyzed =
        analyze_route_points(&points, "HC Alpine Switchbacks", 900).unwrap_or_else(|_| {
            AnalyzedRoute {
                name: "HC Alpine Switchbacks".to_string(),
                points,
                distance_m: 10000.0,
                total_ascent_m: 800.0,
                total_descent_m: 0.0,
                max_grade_pct: 11.0,
                min_elevation_m: 420.0,
                max_elevation_m: 1220.0,
            }
        });
    BuiltInRoutePreset {
        id: "preset-alpine-climb".to_string(),
        description:
            "Sustained Hors Catégorie mountain climb with 7–11% switchbacks (~800 m gain)."
                .to_string(),
        loop_route: false,
        name: analyzed.name,
        points: analyzed.points,
        distance_m: analyzed.distance_m,
        total_ascent_m: analyzed.total_ascent_m,
        total_descent_m: analyzed.total_descent_m,
        max_grade_pct: analyzed.max_grade_pct,
        min_elevation_m: analyzed.min_elevation_m,
        max_elevation_m: analyzed.max_elevation_m,
    }
}

pub fn built_in_route_presets() -> Vec<BuiltInRoutePreset> {
    let neutral_points = [
        RoutePoint {
            lat_deg: 0.01,
            lon_deg: 0.01,
            elevation_m: 100.0,
        },
        RoutePoint {
            lat_deg: 0.0145,
            lon_deg: 0.01,
            elevation_m: 118.0,
        },
        RoutePoint {
            lat_deg: 0.0145,
            lon_deg: 0.0145,
            elevation_m: 128.0,
        },
        RoutePoint {
            lat_deg: 0.01,
            lon_deg: 0.0145,
            elevation_m: 112.0,
        },
        RoutePoint {
            lat_deg: 0.01,
            lon_deg: 0.01,
            elevation_m: 100.0,
        },
    ];
    let neutral =
        analyze_route_points(&neutral_points, "Neutral Test Loop", 900).unwrap_or(AnalyzedRoute {
            name: "Neutral Test Loop".to_string(),
            points: neutral_points.to_vec(),
            distance_m: 2000.0,
            total_ascent_m: 28.0,
            total_descent_m: 28.0,
            max_grade_pct: 3.6,
            min_elevation_m: 100.0,
            max_elevation_m: 128.0,
        });

    vec![
        build_oval_preset(
            "preset-flat-tt",
            "Flat Tempo Loop",
            "Fast 10 km circuit with gentle <1.5% false flats for tempo, sweet spot, and TT pacing.",
            0.0145,
            0.0145,
            96,
            |f| 50.0 + 8.0 * (f * PI * 2.0).sin() + 3.0 * (f * PI * 6.0).sin(),
        ),
        build_oval_preset(
            "preset-rolling-hills",
            "Rolling Punchers Circuit",
            "12 km undulating circuit with punchy 4–6% rises and fast descents.",
            0.0175,
            0.0175,
            120,
            |f| {
                120.0
                    + 42.0 * (f * PI * 2.0).sin()
                    + 26.0 * (f * PI * 6.0).sin()
                    + 14.0 * (f * PI * 10.0).cos()
            },
        ),
        build_switchback_climb_preset(),
        BuiltInRoutePreset {
            id: "preset-neutral-loop".to_string(),
            description: "Compact 2 km neutral synthetic loop matching the default bridge route."
                .to_string(),
            loop_route: true,
            name: neutral.name,
            points: neutral.points,
            distance_m: neutral.distance_m,
            total_ascent_m: neutral.total_ascent_m,
            total_descent_m: neutral.total_descent_m,
            max_grade_pct: neutral.max_grade_pct,
            min_elevation_m: neutral.min_elevation_m,
            max_elevation_m: neutral.max_elevation_m,
        },
    ]
}

pub fn get_built_in_route_preset(id: &str) -> Option<BuiltInRoutePreset> {
    if id == "preset-mont-royal-loop" {
        return Some(mont_royal_circuit_preset());
    }
    built_in_route_presets()
        .into_iter()
        .find(|preset| preset.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mont_royal_preset_and_trim_route_points_work() -> Result<(), String> {
        let mr = mont_royal_circuit_preset();
        assert_eq!(mr.id, "preset-mont-royal-loop");
        assert!(mr.loop_route);
        assert!(mr.distance_m > 5000.0);
        assert!(mr.total_ascent_m > 100.0);
        assert!(mr.points.len() > 20);

        let trimmed = trim_route_points(&mr.points, 5, 25, "Mont-Royal Trim")?;
        assert_eq!(trimmed.name, "Mont-Royal Trim");
        assert!(trimmed.distance_m > 500.0 && trimmed.distance_m < mr.distance_m);
        assert!(trim_route_points(&mr.points, 10, 10, "Invalid").is_err());

        // Oversized GPX rejected cleanly
        let huge = "x".repeat(MAX_GPX_BYTES + 1);
        assert!(parse_gpx_route(&huge, "huge.gpx").is_err());

        // Unclosed <trkpt> tags stay linear without O(N^2) backtracking
        let mut malformed = String::from("<gpx><trk><trkseg>");
        for i in 0..5000 {
            malformed.push_str(&format!(
                "<trkpt lat=\"45.{i:04}\" lon=\"-73.{i:04}\"><ele>50</ele>"
            ));
        }
        malformed.push_str("</trkseg></trk></gpx>");
        assert!(parse_gpx_route(&malformed, "unclosed.gpx").is_err());
        Ok(())
    }
}
</file>

<file path="crates/paincave-worker/src/mcp/write_tools.rs">
//! 14 state-mutating MCP tools (including the `save_coaching_note` / `archive_coaching_note` compatibility aliases) with physiological guardrails, dry-run checks, and coaching memory notes.

use serde_json::{Map, Value, json};

use crate::mcp::error::ToolError;
use crate::mcp::read_tools::{McpToolSpec, arg_opt_bool, arg_opt_f64, arg_opt_i64, arg_opt_str};
use crate::runtime::{
    Runtime, SqlVal, is_valid_day, now_iso_utc, row_bool, row_f64, row_opt_i64, row_opt_str,
    row_str,
};
use crate::services::pmc_store::{format_block_row, project_pmc_with_planned_sessions};
use crate::services::workouts_service::{
    ScheduleExclusion, check_schedule_warnings_excluding, create_workout_record,
    prepare_and_validate_workout, update_workout_record,
};

/// Per-type variants mirror the `#[serde(deny_unknown_fields)]` cycling step structs.
fn cycling_atomic_step_schemas() -> Vec<Value> {
    let common = |step_type: &str, extra: Value| {
        let mut props = json!({
            "type": { "const": step_type },
            "duration_s": { "type": "integer", "minimum": 5, "maximum": 14400 },
            "label": { "type": "string", "maxLength": 80 },
            "cadence_rpm": { "type": "integer", "minimum": 40, "maximum": 140 },
            "text_cue": { "type": "string", "maxLength": 200 }
        });
        if let (Some(base), Some(extra)) = (props.as_object_mut(), extra.as_object()) {
            for (k, v) in extra {
                base.insert(k.clone(), v.clone());
            }
        }
        let mut required = vec!["type", "duration_s"];
        if step_type == "slope" {
            required.push("grade_pct");
        }
        json!({
            "type": "object",
            "additionalProperties": false,
            "required": required,
            "properties": props
        })
    };
    vec![
        common(
            "steady",
            json!({
                "target_ftp": { "type": "number", "exclusiveMinimum": 0 },
                "target_watts": { "type": "integer", "minimum": 1, "maximum": 2500 }
            }),
        ),
        common(
            "ramp",
            json!({
                "start_ftp": { "type": "number", "exclusiveMinimum": 0 },
                "end_ftp": { "type": "number", "exclusiveMinimum": 0 },
                "start_watts": { "type": "integer", "minimum": 1, "maximum": 2500 },
                "end_watts": { "type": "integer", "minimum": 1, "maximum": 2500 }
            }),
        ),
        common(
            "slope",
            json!({ "grade_pct": { "type": "number", "minimum": -10, "maximum": 20 } }),
        ),
        common(
            "free_ride",
            json!({ "resistance_pct": { "type": "number", "minimum": 0, "maximum": 100 } }),
        ),
    ]
}

fn running_atomic_step_schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["type"],
        "properties": {
            "type": { "enum": ["warmup","steady","interval","recovery","cooldown"] },
            "duration_s": { "type": "integer", "minimum": 10, "maximum": 21600 },
            "distance_m": { "type": "integer", "minimum": 50, "maximum": 100000 },
            "pace_zone": { "type": "string", "enum": ["recovery","easy","marathon","threshold","interval","repetition"] },
            "pace_range_s_per_km": { "type": "array", "minItems": 2, "maxItems": 2, "items": { "type": "number", "minimum": 120, "maximum": 900 } },
            "hr_zone": { "type": "string", "enum": ["Z1","Z2","Z3","Z4","Z5"] },
            "hr_range_bpm": { "type": "array", "minItems": 2, "maxItems": 2, "items": { "type": "integer", "minimum": 60, "maximum": 230 } },
            "rpe": { "type": "number", "minimum": 1, "maximum": 10 },
            "open_target": { "type": "boolean" },
            "label": { "type": "string", "maxLength": 80 },
            "text_cue": { "type": "string", "maxLength": 200 }
        }
    })
}

fn workout_spec_json_schema() -> Value {
    let cycling_atomic = cycling_atomic_step_schemas();
    let mut cycling_step_variants = vec![json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["type","count","steps"],
        "properties": {
            "type": { "const": "repeat" },
            "label": { "type": "string", "maxLength": 80 },
            "count": { "type": "integer", "minimum": 2, "maximum": 50 },
            "steps": {
                "type": "array",
                "minItems": 1,
                "maxItems": 20,
                "items": { "oneOf": cycling_atomic.clone() }
            }
        }
    })];
    cycling_step_variants.extend(cycling_atomic);
    let running_atomic = running_atomic_step_schema();
    let cycling = json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["schema_version", "sport", "name", "category", "steps"],
        "properties": {
            "schema_version": { "type": "integer", "const": 1 },
            "sport": { "type": "string", "const": "cycling" },
            "name": { "type": "string", "minLength": 1, "maxLength": 120 },
            "description": { "type": "string", "maxLength": 1000 },
            "category": { "type": "string", "enum": ["recovery","endurance","tempo","sweet_spot","threshold","vo2max","anaerobic","sprint","test","custom"] },
            "steps": {
                "type": "array",
                "minItems": 1,
                "maxItems": 100,
                "items": { "oneOf": cycling_step_variants }
            }
        }
    });
    let running = json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["schema_version", "sport", "name", "category", "steps"],
        "properties": {
            "schema_version": { "type": "integer", "const": 1 },
            "sport": { "type": "string", "const": "running" },
            "name": { "type": "string", "minLength": 1, "maxLength": 120 },
            "description": { "type": "string", "maxLength": 1000 },
            "category": { "type": "string", "enum": ["recovery","easy","long_run","tempo","threshold","intervals","hills","strides","race","custom"] },
            "steps": {
                "type": "array",
                "minItems": 1,
                "maxItems": 100,
                "items": {
                    "oneOf": [
                        {
                            "type": "object",
                            "additionalProperties": false,
                            "required": ["type","count","steps"],
                            "properties": {
                                "type": { "const": "repeat" },
                                "label": { "type": "string", "maxLength": 80 },
                                "count": { "type": "integer", "minimum": 2, "maximum": 50 },
                                "steps": { "type": "array", "minItems": 1, "maxItems": 12, "items": running_atomic.clone() }
                            }
                        },
                        running_atomic
                    ]
                }
            }
        }
    });
    let strength = json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["schema_version","sport","name","category","blocks"],
        "properties": {
            "schema_version": { "type": "integer", "const": 1 },
            "sport": { "type": "string", "const": "strength" },
            "name": { "type": "string", "minLength": 1, "maxLength": 120 },
            "description": { "type": "string", "maxLength": 1000 },
            "category": { "type": "string", "enum": ["full_body","lower_body","upper_body","core_stability","power_plyo","mobility_prehab","custom"] },
            "estimated_duration_min": { "type": "integer", "minimum": 10, "maximum": 180 },
            "blocks": {
                "type": "array",
                "minItems": 1,
                "maxItems": 12,
                "items": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["label","exercises"],
                    "properties": {
                        "label": { "type": "string", "minLength": 1, "maxLength": 80 },
                        "block_type": { "type": "string", "enum": ["warmup","main","superset","circuit","accessory","mobility"] },
                        "exercises": {
                            "type": "array",
                            "minItems": 1,
                            "maxItems": 20,
                            "items": {
                                "type": "object",
                                "additionalProperties": false,
                                "required": ["name","sets","reps"],
                                "properties": {
                                    "name": { "type": "string", "minLength": 1, "maxLength": 120 },
                                    "movement_pattern": { "type": "string", "enum": ["squat","hinge","lunge","push","pull","core","plyo","carry","full_body","mobility"] },
                                    "sets": { "type": "integer", "minimum": 1, "maximum": 20 },
                                    "reps": { "oneOf": [{"type":"integer","minimum":1,"maximum":200},{"type":"string","minLength":1,"maxLength":40}] },
                                    "target_rpe_or_rir": { "type": "string", "maxLength": 40 },
                                    "load_notes": { "type": "string", "maxLength": 120 },
                                    "rest_s": { "type": "integer", "minimum": 0, "maximum": 600 },
                                    "tempo": { "type": "string", "maxLength": 24 },
                                    "notes": { "type": "string", "maxLength": 240 }
                                }
                            }
                        }
                    }
                }
            }
        }
    });
    json!({
        "oneOf": [cycling, running, strength]
    })
}

fn training_constraints_json_schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "properties": {
            "mon": { "type": "string", "enum": ["rest","train"] },
            "tue": { "type": "string", "enum": ["rest","train"] },
            "wed": { "type": "string", "enum": ["rest","train"] },
            "thu": { "type": "string", "enum": ["rest","train"] },
            "fri": { "type": "string", "enum": ["rest","train"] },
            "sat": { "type": "string", "enum": ["rest","train"] },
            "sun": { "type": "string", "enum": ["rest","train"] },
            "mon_max_min": { "type": "integer", "minimum": 0, "maximum": 1440 },
            "tue_max_min": { "type": "integer", "minimum": 0, "maximum": 1440 },
            "wed_max_min": { "type": "integer", "minimum": 0, "maximum": 1440 },
            "thu_max_min": { "type": "integer", "minimum": 0, "maximum": 1440 },
            "fri_max_min": { "type": "integer", "minimum": 0, "maximum": 1440 },
            "sat_max_min": { "type": "integer", "minimum": 0, "maximum": 1440 },
            "sun_max_min": { "type": "integer", "minimum": 0, "maximum": 1440 }
        }
    })
}

fn validate_training_constraints(value: &Value) -> Result<(), ToolError> {
    let obj = value
        .as_object()
        .ok_or_else(|| ToolError::invalid("constraints must be an object"))?;
    let allowed = [
        "mon",
        "tue",
        "wed",
        "thu",
        "fri",
        "sat",
        "sun",
        "mon_max_min",
        "tue_max_min",
        "wed_max_min",
        "thu_max_min",
        "fri_max_min",
        "sat_max_min",
        "sun_max_min",
    ];
    for (key, val) in obj {
        if !allowed.contains(&key.as_str()) {
            return Err(ToolError::invalid(format!(
                "unknown training block constraint field '{key}'"
            )));
        }
        if key.ends_with("_max_min") {
            let Some(n) = val.as_i64() else {
                return Err(ToolError::invalid(format!(
                    "constraint '{key}' must be an integer"
                )));
            };
            if !(0..=1440).contains(&n) {
                return Err(ToolError::invalid(format!(
                    "constraint '{key}' must be within 0..=1440"
                )));
            }
        } else if val.as_str().is_none_or(|v| v != "rest" && v != "train") {
            return Err(ToolError::invalid(format!(
                "constraint '{key}' must be 'rest' or 'train'"
            )));
        }
    }
    Ok(())
}

/// Catalog of all 14 state-mutating MCP tools.
pub fn write_tool_specs() -> &'static [McpToolSpec] {
    &[
        McpToolSpec {
            name: "create_workout",
            description: "Validate and optionally save a cycling, running, or strength workout spec (supports dry_run).",
            input_schema: || {
                json!({
                    "type": "object",
                    "required": ["spec"],
                    "properties": {
                        "spec": workout_spec_json_schema(),
                        "dry_run": { "type": "boolean" }
                    }
                })
            },
        },
        McpToolSpec {
            name: "update_workout",
            description: "Update an existing workout spec after guardrail verification (increments version).",
            input_schema: || {
                json!({
                    "type": "object",
                    "required": ["workout_id", "spec"],
                    "properties": {
                        "workout_id": { "type": "string" },
                        "spec": workout_spec_json_schema(),
                        "dry_run": { "type": "boolean" }
                    }
                })
            },
        },
        McpToolSpec {
            name: "schedule_workout",
            description: "Schedule a saved workout on a date, returning block constraint & multi-sport interference warnings plus projected PMC on that date.",
            input_schema: || {
                json!({
                    "type": "object",
                    "required": ["scheduled_date", "workout_id"],
                    "properties": {
                        "scheduled_date": { "type": "string" },
                        "workout_id": { "type": "string" },
                        "coach_rationale": { "type": "string" },
                        "replace_existing": { "type": "boolean" },
                        "dry_run": { "type": "boolean" }
                    }
                })
            },
        },
        McpToolSpec {
            name: "schedule_batch",
            description: "Schedule or dry-run multiple saved workouts in one request.",
            input_schema: || {
                json!({
                    "type": "object",
                    "required": ["sessions"],
                    "properties": {
                        "sessions": {
                            "type": "array",
                            "minItems": 1,
                            "maxItems": 50,
                            "items": {
                                "type": "object",
                                "required": ["scheduled_date","workout_id"],
                                "additionalProperties": false,
                                "properties": {
                                    "scheduled_date": { "type": "string", "format": "date" },
                                    "workout_id": { "type": "string" },
                                    "coach_rationale": { "type": "string" },
                                    "replace_existing": { "type": "boolean" }
                                }
                            }
                        },
                        "dry_run": { "type": "boolean" }
                    }
                })
            },
        },
        McpToolSpec {
            name: "move_or_cancel_session",
            description: "Move, skip, or delete an existing planned session.",
            input_schema: || {
                json!({
                    "type": "object",
                    "required": ["session_id", "action"],
                    "properties": {
                        "session_id": { "type": "string" },
                        "action": { "type": "string", "enum": ["move", "skip", "delete"] },
                        "new_date": { "type": "string" },
                        "reason": { "type": "string" }
                    }
                })
            },
        },
        McpToolSpec {
            name: "upsert_training_block",
            description: "Create or update an active training block with phase, weekly hours target, and day constraints.",
            input_schema: || {
                json!({
                    "type": "object",
                    "required": ["name", "phase", "start_date", "weekly_hours_target"],
                    "properties": {
                        "id": { "type": "string" },
                        "name": { "type": "string" },
                        "sport": { "type": "string" },
                        "goal_event": { "type": "string" },
                        "target_date": { "type": "string" },
                        "phase": { "type": "string" },
                        "start_date": { "type": "string" },
                        "end_date": { "type": "string" },
                        "weekly_hours_target": { "type": "number" },
                        "constraints": training_constraints_json_schema(),
                        "active": { "type": "boolean" }
                    }
                })
            },
        },
        McpToolSpec {
            name: "save_memory_note",
            description: "Save a durable LLM coaching/health memory note across conversations.",
            input_schema: || {
                json!({
                    "type": "object",
                    "required": ["category", "content"],
                    "properties": {
                        "category": { "type": "string" },
                        "sport": { "type": "string" },
                        "content": { "type": "string" }
                    }
                })
            },
        },
        McpToolSpec {
            name: "update_memory_note",
            description: "Update the content/category/sport of an existing coaching memory note.",
            input_schema: || {
                json!({
                    "type": "object",
                    "required": ["note_id"],
                    "properties": {
                        "note_id": { "type": "string" },
                        "category": { "type": "string" },
                        "sport": { "type": "string" },
                        "content": { "type": "string" }
                    }
                })
            },
        },
        McpToolSpec {
            name: "archive_memory_note",
            description: "Archive (soft-delete) an obsolete coaching memory note.",
            input_schema: || {
                json!({
                    "type": "object",
                    "required": ["note_id"],
                    "properties": {
                        "note_id": { "type": "string" }
                    }
                })
            },
        },
        McpToolSpec {
            name: "update_activity_metadata",
            description: "Update activity name, debrief RPE/feel, notes, linked workout, or TSS override.",
            input_schema: || {
                json!({
                    "type": "object",
                    "required": ["activity_uuid"],
                    "properties": {
                        "activity_uuid": { "type": "string" },
                        "name": { "type": "string", "maxLength": 200 },
                        "notes": { "type": "string", "maxLength": 2000 },
                        "rpe": { "type": ["integer","null"], "minimum": 1, "maximum": 10 },
                        "feel": { "type": ["integer","null"], "minimum": 1, "maximum": 5 },
                        "workout_id": { "type": ["string","null"] },
                        "tss_override": { "type": ["number","null"], "minimum": 0, "maximum": 1000 }
                    }
                })
            },
        },
        McpToolSpec {
            name: "archive_workout",
            description: "Soft-archive a superseded workout from the active library.",
            input_schema: || {
                json!({
                    "type": "object",
                    "required": ["workout_id"],
                    "properties": {
                        "workout_id": { "type": "string" }
                    }
                })
            },
        },
        McpToolSpec {
            name: "save_coaching_note",
            description: "Deprecated alias kept for compatibility; prefer save_memory_note. Saves a coaching preference, injury, equipment, or schedule note.",
            input_schema: || {
                json!({
                    "type": "object",
                    "required": ["category", "content"],
                    "properties": {
                        "category": { "type": "string" },
                        "sport": { "type": "string" },
                        "content": { "type": "string" }
                    }
                })
            },
        },
        McpToolSpec {
            name: "archive_coaching_note",
            description: "Deprecated alias kept for compatibility; prefer archive_memory_note. Archives a coaching note.",
            input_schema: || {
                json!({
                    "type": "object",
                    "required": ["note_id"],
                    "properties": {
                        "note_id": { "type": "string" }
                    }
                })
            },
        },
        McpToolSpec {
            name: "log_threshold_update",
            description: "Append a dated athlete threshold snapshot (FTP watts, running threshold pace, LTHR, HRmax, weight).",
            input_schema: || {
                json!({
                    "type": "object",
                    "required": ["effective_from"],
                    "properties": {
                        "effective_from": { "type": "string" },
                        "ftp_watts": { "type": "integer" },
                        "threshold_pace_s_per_km": { "type": "number" },
                        "lthr_bpm": { "type": "integer" },
                        "hrmax_bpm": { "type": "integer" },
                        "hrrest_bpm": { "type": "integer" },
                        "cp_watts": { "type": "integer" },
                        "w_prime_j": { "type": "integer" },
                        "weight_kg": { "type": "number" },
                        "notes": { "type": "string" }
                    }
                })
            },
        },
    ]
}

/// Dispatch a state-mutating MCP tool call; returns `None` if unrecognized.
pub async fn dispatch_write_tool(
    rt: &dyn Runtime,
    user_id: &str,
    name: &str,
    args: &Map<String, Value>,
) -> Option<Result<Value, ToolError>> {
    match name {
        "create_workout" => Some(tool_create_workout(rt, user_id, args).await),
        "update_workout" => Some(tool_update_workout(rt, user_id, args).await),
        "schedule_workout" => Some(tool_schedule_workout(rt, user_id, args).await),
        "schedule_batch" => Some(tool_schedule_batch(rt, user_id, args).await),
        "move_or_cancel_session" => Some(tool_move_or_cancel_session(rt, user_id, args).await),
        "upsert_training_block" => Some(tool_upsert_training_block(rt, user_id, args).await),
        "save_memory_note" | "save_coaching_note" => Some(tool_save_note(rt, user_id, args).await),
        "update_memory_note" => Some(tool_update_note(rt, user_id, args).await),
        "archive_memory_note" | "archive_coaching_note" => {
            Some(tool_archive_note(rt, user_id, args).await)
        }
        "update_activity_metadata" => Some(tool_update_activity_metadata(rt, user_id, args).await),
        "archive_workout" => Some(tool_archive_workout(rt, user_id, args).await),
        "log_threshold_update" => Some(tool_log_threshold_update(rt, user_id, args).await),
        _ => None,
    }
}

async fn tool_create_workout(
    rt: &dyn Runtime,
    user_id: &str,
    args: &Map<String, Value>,
) -> Result<Value, ToolError> {
    let spec = args
        .get("spec")
        .cloned()
        .ok_or_else(|| ToolError::invalid("spec object is required"))?;
    let dry_run = arg_opt_bool(args, "dry_run")?.unwrap_or(false);

    if dry_run {
        let prep = prepare_and_validate_workout(rt, user_id, spec)
            .await
            .map_err(ToolError::from_service)?;
        return Ok(json!({
            "dry_run": true,
            "valid": true,
            "sport": prep.sport,
            "predicted": prep.prediction,
            "warnings": prep.warnings,
        }));
    }

    let (workout, predicted, warnings) = create_workout_record(rt, user_id, spec, "llm")
        .await
        .map_err(ToolError::from_service)?;
    let workout_id = workout["id"].as_str().unwrap_or("").to_owned();
    let sport = workout["sport"].as_str().unwrap_or("cycling").to_owned();
    Ok(json!({
        "dry_run": false,
        "workout_id": workout_id,
        "sport": sport,
        "workout": workout,
        "predicted": predicted,
        "warnings": warnings,
    }))
}

async fn tool_update_workout(
    rt: &dyn Runtime,
    user_id: &str,
    args: &Map<String, Value>,
) -> Result<Value, ToolError> {
    let wid = arg_opt_str(args, "workout_id")
        .ok_or_else(|| ToolError::invalid("workout_id is required"))?;
    let existing = rt
        .db_first(
            "SELECT id FROM workouts WHERE id = ? AND user_id = ? AND archived = 0",
            &[SqlVal::from(wid.as_str()), SqlVal::from(user_id)],
        )
        .await?;
    if existing.is_none() {
        return Err(ToolError::not_found(format!("Workout not found: {wid}")));
    }
    let spec = args
        .get("spec")
        .cloned()
        .ok_or_else(|| ToolError::invalid("spec object is required"))?;
    let dry_run = arg_opt_bool(args, "dry_run")?.unwrap_or(false);

    if dry_run {
        let prep = prepare_and_validate_workout(rt, user_id, spec)
            .await
            .map_err(ToolError::from_service)?;
        return Ok(json!({
            "dry_run": true,
            "workout_id": wid,
            "sport": prep.sport,
            "predicted": prep.prediction,
            "warnings": prep.warnings,
        }));
    }

    let (workout, predicted, warnings) = update_workout_record(rt, user_id, &wid, spec)
        .await
        .map_err(ToolError::from_service)?
        .ok_or_else(|| ToolError::not_found(format!("Workout not found: {wid}")))?;
    Ok(json!({
        "dry_run": false,
        "workout_id": wid,
        "sport": workout["sport"],
        "workout": workout,
        "predicted": predicted,
        "warnings": warnings,
    }))
}

async fn tool_schedule_workout(
    rt: &dyn Runtime,
    user_id: &str,
    args: &Map<String, Value>,
) -> Result<Value, ToolError> {
    let scheduled_date = arg_opt_str(args, "scheduled_date")
        .ok_or_else(|| ToolError::invalid("scheduled_date is required"))?;
    if !is_valid_day(&scheduled_date) {
        return Err(ToolError::invalid("scheduled_date must be YYYY-MM-DD"));
    }
    let workout_id = arg_opt_str(args, "workout_id")
        .ok_or_else(|| ToolError::invalid("workout_id is required"))?;
    let coach_rationale = arg_opt_str(args, "coach_rationale").unwrap_or_default();
    let replace = arg_opt_bool(args, "replace_existing")?.unwrap_or(false);
    let dry_run = arg_opt_bool(args, "dry_run")?.unwrap_or(false);

    let workout = rt
        .db_first(
            "SELECT * FROM workouts WHERE id = ? AND user_id = ? AND archived = 0",
            &[SqlVal::from(workout_id.as_str()), SqlVal::from(user_id)],
        )
        .await?
        .ok_or_else(|| ToolError::not_found(format!("Workout not found: {workout_id}")))?;

    if !replace
        && rt
            .db_first(
                "SELECT id FROM planned_sessions WHERE user_id = ? AND scheduled_date = ? AND status = 'planned'",
                &[SqlVal::from(user_id), SqlVal::from(scheduled_date.as_str())],
            )
            .await?
            .is_some()
    {
        return Err(ToolError::invalid("A planned session already exists on that date; set replace_existing=true to overwrite"));
    }

    let exclusion = if replace {
        ScheduleExclusion::PlannedOnDate(&scheduled_date)
    } else {
        ScheduleExclusion::None
    };
    let warnings =
        check_schedule_warnings_excluding(rt, user_id, &scheduled_date, &workout, exclusion)
            .await?;
    if dry_run {
        let projected = project_pmc_with_planned_sessions(rt, user_id, &scheduled_date).await?;
        let projected_on_date = projected.into_iter().find(|p| p.day == scheduled_date);
        return Ok(json!({
            "dry_run": true,
            "scheduled": false,
            "would_schedule": true,
            "scheduled_date": scheduled_date,
            "workout_id": workout_id,
            "replace_existing": replace,
            "warnings": warnings,
            "projected_pmc_on_date": projected_on_date,
        }));
    }

    let id = paincave_core::crypto::generate_uuid_v4();
    let now = now_iso_utc(rt);
    let insert_sql = "INSERT INTO planned_sessions (
           id, user_id, scheduled_date, workout_id, status, coach_rationale, created_at, updated_at
         ) VALUES (?, ?, ?, ?, 'planned', ?, ?, ?)";
    let insert_params = vec![
        SqlVal::from(id.as_str()),
        SqlVal::from(user_id),
        SqlVal::from(scheduled_date.as_str()),
        SqlVal::from(workout_id.as_str()),
        SqlVal::from(coach_rationale.as_str()),
        SqlVal::from(now.as_str()),
        SqlVal::from(now),
    ];
    if replace {
        rt.db_batch(vec![
            (
                "DELETE FROM planned_sessions WHERE user_id = ? AND scheduled_date = ? AND status = 'planned'".to_owned(),
                vec![SqlVal::from(user_id), SqlVal::from(scheduled_date.as_str())],
            ),
            (insert_sql.to_owned(), insert_params),
        ])
        .await?;
    } else {
        rt.db_run(insert_sql, &insert_params).await?;
    }

    let projected = project_pmc_with_planned_sessions(rt, user_id, &scheduled_date).await?;
    let projected_on_date = projected.into_iter().find(|p| p.day == scheduled_date);

    Ok(json!({
        "scheduled": true,
        "session_id": id,
        "scheduled_date": scheduled_date,
        "workout_id": workout_id,
        "warnings": warnings,
        "projected_pmc_on_date": projected_on_date,
    }))
}

async fn tool_schedule_batch(
    rt: &dyn Runtime,
    user_id: &str,
    args: &Map<String, Value>,
) -> Result<Value, ToolError> {
    let sessions = args
        .get("sessions")
        .and_then(Value::as_array)
        .ok_or_else(|| ToolError::invalid("sessions must be an array"))?;
    if sessions.is_empty() || sessions.len() > 50 {
        return Err(ToolError::invalid("sessions must contain 1..=50 entries"));
    }
    let dry_run = arg_opt_bool(args, "dry_run")?.unwrap_or(false);
    let mut results = Vec::with_capacity(sessions.len());
    let mut errors = Vec::<Value>::new();

    for (index, session) in sessions.iter().enumerate() {
        let Some(obj) = session.as_object() else {
            errors.push(json!({ "index": index, "error": "session must be an object" }));
            continue;
        };
        let scheduled_date = obj
            .get("scheduled_date")
            .and_then(Value::as_str)
            .map(str::to_owned);
        let workout_id = obj
            .get("workout_id")
            .and_then(Value::as_str)
            .map(str::to_owned);
        let (Some(scheduled_date), Some(workout_id)) = (scheduled_date, workout_id) else {
            errors.push(json!({
                "index": index,
                "error": "scheduled_date and workout_id are required"
            }));
            continue;
        };

        let mut call = Map::new();
        call.insert("scheduled_date".to_owned(), json!(scheduled_date));
        call.insert("workout_id".to_owned(), json!(workout_id));
        if let Some(rationale) = obj.get("coach_rationale").and_then(Value::as_str) {
            call.insert("coach_rationale".to_owned(), json!(rationale));
        }
        if let Some(replace) = obj.get("replace_existing").and_then(Value::as_bool) {
            call.insert("replace_existing".to_owned(), json!(replace));
        }
        call.insert("dry_run".to_owned(), json!(dry_run));

        match tool_schedule_workout(rt, user_id, &call).await {
            Ok(result) => results.push(result),
            Err(error) => {
                error.log(rt, "schedule_batch");
                errors.push(json!({ "index": index, "error": error.client_message() }));
            }
        }
    }

    Ok(json!({
        "dry_run": dry_run,
        "scheduled": !dry_run && errors.is_empty(),
        "sessions": results,
        "errors": errors,
    }))
}

async fn tool_update_activity_metadata(
    rt: &dyn Runtime,
    user_id: &str,
    args: &Map<String, Value>,
) -> Result<Value, ToolError> {
    let activity_uuid = arg_opt_str(args, "activity_uuid")
        .ok_or_else(|| ToolError::invalid("activity_uuid is required"))?;
    let existing = rt
        .db_first(
            "SELECT * FROM rides WHERE ride_uuid = ? AND user_id = ?",
            &[SqlVal::from(activity_uuid.as_str()), SqlVal::from(user_id)],
        )
        .await?
        .ok_or_else(|| ToolError::not_found(format!("Activity not found: {activity_uuid}")))?;

    let name = match args.get("name") {
        Some(Value::String(name)) => {
            let name = name.trim();
            if name.is_empty() || name.chars().count() > 200 {
                return Err(ToolError::invalid("name must be 1..=200 characters"));
            }
            name.to_owned()
        }
        Some(_) => return Err(ToolError::invalid("name must be a string")),
        None => row_str(&existing, "name"),
    };
    let notes = match args.get("notes") {
        Some(Value::String(notes)) => {
            if notes.chars().count() > 2000 {
                return Err(ToolError::invalid("notes must be at most 2000 characters"));
            }
            notes.to_owned()
        }
        Some(_) => return Err(ToolError::invalid("notes must be a string")),
        None => row_str(&existing, "notes"),
    };
    let rpe = match args.get("rpe") {
        Some(Value::Null) => None,
        Some(Value::Number(n)) => {
            let value = n
                .as_i64()
                .ok_or_else(|| ToolError::invalid("rpe must be an integer"))?;
            if !(1..=10).contains(&value) {
                return Err(ToolError::invalid("rpe must be between 1 and 10"));
            }
            Some(value)
        }
        Some(_) => return Err(ToolError::invalid("rpe must be an integer or null")),
        None => row_opt_i64(&existing, "rpe"),
    };
    let feel = match args.get("feel") {
        Some(Value::Null) => None,
        Some(Value::Number(n)) => {
            let value = n
                .as_i64()
                .ok_or_else(|| ToolError::invalid("feel must be an integer"))?;
            if !(1..=5).contains(&value) {
                return Err(ToolError::invalid("feel must be between 1 and 5"));
            }
            Some(value)
        }
        Some(_) => return Err(ToolError::invalid("feel must be an integer or null")),
        None => row_opt_i64(&existing, "feel"),
    };
    let workout_id = match args.get("workout_id") {
        Some(Value::Null) => None,
        Some(Value::String(wid)) => {
            let wid = wid.trim();
            if wid.is_empty() {
                None
            } else {
                let workout = rt
                    .db_first(
                        "SELECT id FROM workouts WHERE id = ? AND user_id = ?",
                        &[SqlVal::from(wid), SqlVal::from(user_id)],
                    )
                    .await?;
                if workout.is_none() {
                    return Err(ToolError::not_found(format!("Workout not found: {wid}")));
                }
                Some(wid.to_owned())
            }
        }
        Some(_) => return Err(ToolError::invalid("workout_id must be a string or null")),
        None => row_opt_str(&existing, "workout_id"),
    };
    let (tss, tss_source) = match args.get("tss_override") {
        Some(Value::Null) => (
            row_f64(&existing, "tss"),
            row_opt_str(&existing, "tss_source").unwrap_or_else(|| "duration_fallback".to_owned()),
        ),
        Some(Value::Number(n)) => {
            let tss = n
                .as_f64()
                .ok_or_else(|| ToolError::invalid("tss_override must be a number"))?;
            if !tss.is_finite() || !(0.0..=1000.0).contains(&tss) {
                return Err(ToolError::invalid(
                    "tss_override must be finite and within 0..=1000",
                ));
            }
            (tss, "manual".to_owned())
        }
        Some(_) => return Err(ToolError::invalid("tss_override must be a number or null")),
        None => (
            row_f64(&existing, "tss"),
            row_opt_str(&existing, "tss_source").unwrap_or_else(|| "duration_fallback".to_owned()),
        ),
    };
    let now = now_iso_utc(rt);
    rt.db_run(
        "UPDATE rides SET name = ?, notes = ?, rpe = ?, feel = ?, workout_id = ?, tss = ?, tss_source = ?, updated_at = ?
         WHERE ride_uuid = ? AND user_id = ?",
        &[
            SqlVal::from(name.clone()),
            SqlVal::from(notes.clone()),
            SqlVal::from(rpe),
            SqlVal::from(feel),
            SqlVal::from(workout_id.clone()),
            SqlVal::from(tss),
            SqlVal::from(tss_source.clone()),
            SqlVal::from(now),
            SqlVal::from(activity_uuid.as_str()),
            SqlVal::from(user_id),
        ],
    )
    .await?;

    Ok(json!({
        "updated": true,
        "activity_uuid": activity_uuid,
        "name": name,
        "rpe": rpe,
        "feel": feel,
        "workout_id": workout_id,
        "tss": tss,
        "tss_source": tss_source,
    }))
}

async fn tool_archive_workout(
    rt: &dyn Runtime,
    user_id: &str,
    args: &Map<String, Value>,
) -> Result<Value, ToolError> {
    let workout_id = arg_opt_str(args, "workout_id")
        .ok_or_else(|| ToolError::invalid("workout_id is required"))?;
    let existing = rt
        .db_first(
            "SELECT id FROM workouts WHERE id = ? AND user_id = ?",
            &[SqlVal::from(workout_id.as_str()), SqlVal::from(user_id)],
        )
        .await?;
    if existing.is_none() {
        return Err(ToolError::not_found(format!(
            "Workout not found: {workout_id}"
        )));
    }
    let now = now_iso_utc(rt);
    rt.db_run(
        "UPDATE workouts SET archived = 1, updated_at = ? WHERE id = ? AND user_id = ?",
        &[
            SqlVal::from(now),
            SqlVal::from(workout_id.as_str()),
            SqlVal::from(user_id),
        ],
    )
    .await?;
    Ok(json!({
        "archived": true,
        "workout_id": workout_id,
    }))
}

async fn tool_move_or_cancel_session(
    rt: &dyn Runtime,
    user_id: &str,
    args: &Map<String, Value>,
) -> Result<Value, ToolError> {
    let session_id = arg_opt_str(args, "session_id")
        .ok_or_else(|| ToolError::invalid("session_id is required"))?;
    let action =
        arg_opt_str(args, "action").ok_or_else(|| ToolError::invalid("action is required"))?;
    let now = now_iso_utc(rt);

    let existing = rt
        .db_first(
            "SELECT * FROM planned_sessions WHERE id = ? AND user_id = ?",
            &[SqlVal::from(session_id.as_str()), SqlVal::from(user_id)],
        )
        .await?
        .ok_or_else(|| ToolError::not_found(format!("Session not found: {session_id}")))?;

    match action.as_str() {
        "delete" => {
            rt.db_run(
                "DELETE FROM planned_sessions WHERE id = ? AND user_id = ?",
                &[SqlVal::from(session_id.as_str()), SqlVal::from(user_id)],
            )
            .await?;
            Ok(json!({ "ok": true, "session_id": session_id, "action": "delete" }))
        }
        "skip" => {
            let reason = arg_opt_str(args, "reason")
                .unwrap_or_else(|| row_str(&existing, "coach_rationale"));
            rt.db_run(
                "UPDATE planned_sessions SET status = 'skipped', coach_rationale = ?, updated_at = ? WHERE id = ? AND user_id = ?",
                &[
                    SqlVal::from(reason),
                    SqlVal::from(now),
                    SqlVal::from(session_id.as_str()),
                    SqlVal::from(user_id),
                ],
            )
            .await?;
            Ok(json!({ "ok": true, "session_id": session_id, "action": "skip" }))
        }
        "move" => {
            let new_date = arg_opt_str(args, "new_date")
                .ok_or_else(|| ToolError::invalid("new_date is required for move action"))?;
            if !is_valid_day(&new_date) {
                return Err(ToolError::invalid("new_date must be YYYY-MM-DD"));
            }
            let reason = arg_opt_str(args, "reason")
                .unwrap_or_else(|| row_str(&existing, "coach_rationale"));
            rt.db_run(
                "UPDATE planned_sessions SET scheduled_date = ?, status = 'planned', coach_rationale = ?, updated_at = ? WHERE id = ? AND user_id = ?",
                &[
                    SqlVal::from(new_date.as_str()),
                    SqlVal::from(reason),
                    SqlVal::from(now),
                    SqlVal::from(session_id.as_str()),
                    SqlVal::from(user_id),
                ],
            )
            .await?;
            let mut warnings = Vec::new();
            if let Some(workout_id) =
                row_opt_str(&existing, "workout_id").filter(|id| !id.is_empty())
                && let Some(workout) = rt
                    .db_first(
                        "SELECT * FROM workouts WHERE id = ? AND user_id = ? AND archived = 0",
                        &[SqlVal::from(workout_id.as_str()), SqlVal::from(user_id)],
                    )
                    .await?
            {
                warnings = check_schedule_warnings_excluding(
                    rt,
                    user_id,
                    &new_date,
                    &workout,
                    ScheduleExclusion::Session(session_id.as_str()),
                )
                .await?;
            }
            Ok(json!({
                "ok": true,
                "session_id": session_id,
                "action": "move",
                "new_date": new_date,
                "warnings": warnings,
            }))
        }
        _ => Err(ToolError::invalid("action must be move, skip, or delete")),
    }
}

async fn tool_upsert_training_block(
    rt: &dyn Runtime,
    user_id: &str,
    args: &Map<String, Value>,
) -> Result<Value, ToolError> {
    let name = arg_opt_str(args, "name").ok_or_else(|| ToolError::invalid("name is required"))?;
    let phase =
        arg_opt_str(args, "phase").ok_or_else(|| ToolError::invalid("phase is required"))?;
    if !matches!(
        phase.as_str(),
        "base" | "build" | "peak" | "taper" | "recovery"
    ) {
        return Err(ToolError::invalid(
            "phase must be base, build, peak, taper, or recovery",
        ));
    }
    let start_date = arg_opt_str(args, "start_date")
        .ok_or_else(|| ToolError::invalid("start_date is required"))?;
    if !is_valid_day(&start_date) {
        return Err(ToolError::invalid("start_date must be YYYY-MM-DD"));
    }
    let end_date = arg_opt_str(args, "end_date");
    if let Some(ref e) = end_date
        && !is_valid_day(e)
    {
        return Err(ToolError::invalid("end_date must be YYYY-MM-DD"));
    }
    if let Some(ref end) = end_date
        && start_date > *end
    {
        return Err(ToolError::invalid(
            "start_date must be on or before end_date",
        ));
    }
    let weekly_hours_target = arg_opt_f64(args, "weekly_hours_target")?
        .ok_or_else(|| ToolError::invalid("weekly_hours_target is required"))?;
    if !(weekly_hours_target > 0.0 && weekly_hours_target <= 35.0) {
        return Err(ToolError::invalid(
            "weekly_hours_target must be > 0 and <= 35",
        ));
    }

    let sport = arg_opt_str(args, "sport");
    if let Some(ref sport) = sport
        && !matches!(
            sport.as_str(),
            "cycling" | "running" | "strength" | "mobility" | "other"
        )
    {
        return Err(ToolError::invalid(format!(
            "INVALID_REQUEST: unknown sport '{sport}'"
        )));
    }
    let goal_event = arg_opt_str(args, "goal_event");
    let target_date = arg_opt_str(args, "target_date");
    if let Some(ref target) = target_date
        && !is_valid_day(target)
    {
        return Err(ToolError::invalid("target_date must be YYYY-MM-DD"));
    }
    let active = arg_opt_bool(args, "active")?.unwrap_or(true);
    let constraints = args.get("constraints").unwrap_or(&Value::Null);
    let constraints_json = if constraints.is_null() {
        "{}".to_owned()
    } else {
        validate_training_constraints(constraints)?;
        serde_json::to_string(constraints)
            .map_err(|e| format!("Serialize constraints error: {e}"))?
    };
    let now = now_iso_utc(rt);

    let existing_id = arg_opt_str(args, "id");
    let block_id = if let Some(ref bid) = existing_id {
        let updated = rt
            .db_run(
                "UPDATE training_blocks SET
                   name = ?, sport = ?, goal_event = ?, target_date = ?, phase = ?,
                   start_date = ?, end_date = ?, weekly_hours_target = ?,
                   constraints_json = ?, active = ?, updated_at = ?
                 WHERE id = ? AND user_id = ?",
                &[
                    SqlVal::from(name.as_str()),
                    SqlVal::from(sport.as_deref()),
                    SqlVal::from(goal_event.as_deref()),
                    SqlVal::from(target_date.as_deref()),
                    SqlVal::from(phase.as_str()),
                    SqlVal::from(start_date.as_str()),
                    SqlVal::from(end_date.as_deref()),
                    SqlVal::from(weekly_hours_target),
                    SqlVal::from(constraints_json.as_str()),
                    SqlVal::from(active),
                    SqlVal::from(now.as_str()),
                    SqlVal::from(bid.as_str()),
                    SqlVal::from(user_id),
                ],
            )
            .await?;
        if updated.changes == 0 {
            return Err(ToolError::not_found(format!(
                "Training block not found: {bid}"
            )));
        }
        bid.clone()
    } else {
        let id = paincave_core::crypto::generate_uuid_v4();
        rt.db_run(
            "INSERT INTO training_blocks (
               id, user_id, name, sport, goal_event, target_date, phase,
               start_date, end_date, weekly_hours_target, constraints_json, active, created_at, updated_at
             ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
            &[
                SqlVal::from(id.as_str()),
                SqlVal::from(user_id),
                SqlVal::from(name.as_str()),
                SqlVal::from(sport.as_deref()),
                SqlVal::from(goal_event.as_deref()),
                SqlVal::from(target_date.as_deref()),
                SqlVal::from(phase.as_str()),
                SqlVal::from(start_date.as_str()),
                SqlVal::from(end_date.as_deref()),
                SqlVal::from(weekly_hours_target),
                SqlVal::from(constraints_json.as_str()),
                SqlVal::from(active),
                SqlVal::from(now.as_str()),
                SqlVal::from(now),
            ],
        )
        .await?;
        id
    };

    let row = rt
        .db_first(
            "SELECT * FROM training_blocks WHERE id = ? AND user_id = ?",
            &[SqlVal::from(block_id), SqlVal::from(user_id)],
        )
        .await?
        .ok_or_else(|| ToolError::invalid("Training block missing"))?;
    Ok(json!({ "block": format_block_row(&row) }))
}

async fn tool_save_note(
    rt: &dyn Runtime,
    user_id: &str,
    args: &Map<String, Value>,
) -> Result<Value, ToolError> {
    let category =
        arg_opt_str(args, "category").ok_or_else(|| ToolError::invalid("category is required"))?;
    if !matches!(
        category.as_str(),
        "injury" | "preference" | "response" | "equipment" | "schedule" | "health" | "general"
    ) {
        return Err(ToolError::invalid("Invalid category"));
    }
    let sport = arg_opt_str(args, "sport");
    if let Some(ref s) = sport
        && !matches!(
            s.as_str(),
            "cycling" | "running" | "strength" | "mobility" | "other"
        )
    {
        return Err(ToolError::invalid("Invalid sport tag"));
    }
    let content =
        arg_opt_str(args, "content").ok_or_else(|| ToolError::invalid("content is required"))?;
    if content.chars().count() > 1000 {
        return Err(ToolError::invalid(
            "Note content max length is 1000 characters",
        ));
    }

    let id = paincave_core::crypto::generate_uuid_v4();
    let now = now_iso_utc(rt);
    rt.db_run(
        "INSERT INTO coaching_notes (id, user_id, category, sport, content, active, created_at, updated_at)
         VALUES (?, ?, ?, ?, ?, 1, ?, ?)",
        &[
            SqlVal::from(id.as_str()),
            SqlVal::from(user_id),
            SqlVal::from(category.as_str()),
            SqlVal::from(sport.as_deref()),
            SqlVal::from(content.as_str()),
            SqlVal::from(now.as_str()),
            SqlVal::from(now),
        ],
    )
    .await?;

    let r = rt
        .db_first(
            "SELECT * FROM coaching_notes WHERE id = ? AND user_id = ?",
            &[SqlVal::from(id), SqlVal::from(user_id)],
        )
        .await?
        .ok_or_else(|| ToolError::invalid("Note missing after insert"))?;

    Ok(json!({
        "note": {
            "id": row_str(&r, "id"),
            "category": row_str(&r, "category"),
            "sport": row_opt_str(&r, "sport"),
            "content": row_str(&r, "content"),
            "active": row_bool(&r, "active"),
            "created_at": row_str(&r, "created_at"),
        }
    }))
}

async fn tool_update_note(
    rt: &dyn Runtime,
    user_id: &str,
    args: &Map<String, Value>,
) -> Result<Value, ToolError> {
    let note_id =
        arg_opt_str(args, "note_id").ok_or_else(|| ToolError::invalid("note_id is required"))?;
    let existing = rt
        .db_first(
            "SELECT * FROM coaching_notes WHERE id = ? AND user_id = ?",
            &[SqlVal::from(note_id.as_str()), SqlVal::from(user_id)],
        )
        .await?
        .ok_or_else(|| ToolError::not_found(format!("Note not found: {note_id}")))?;

    let category = arg_opt_str(args, "category").unwrap_or_else(|| row_str(&existing, "category"));
    let sport = arg_opt_str(args, "sport").or_else(|| row_opt_str(&existing, "sport"));
    let content = arg_opt_str(args, "content").unwrap_or_else(|| row_str(&existing, "content"));
    let now = now_iso_utc(rt);

    rt.db_run(
        "UPDATE coaching_notes SET category = ?, sport = ?, content = ?, updated_at = ? WHERE id = ? AND user_id = ?",
        &[
            SqlVal::from(category),
            SqlVal::from(sport),
            SqlVal::from(content),
            SqlVal::from(now),
            SqlVal::from(note_id.as_str()),
            SqlVal::from(user_id),
        ],
    )
    .await?;

    let r = rt
        .db_first(
            "SELECT * FROM coaching_notes WHERE id = ? AND user_id = ?",
            &[SqlVal::from(note_id), SqlVal::from(user_id)],
        )
        .await?
        .ok_or_else(|| ToolError::invalid("Note missing after update"))?;

    Ok(json!({
        "note": {
            "id": row_str(&r, "id"),
            "category": row_str(&r, "category"),
            "sport": row_opt_str(&r, "sport"),
            "content": row_str(&r, "content"),
            "active": row_bool(&r, "active"),
            "created_at": row_str(&r, "created_at"),
            "updated_at": row_str(&r, "updated_at"),
        }
    }))
}

async fn tool_archive_note(
    rt: &dyn Runtime,
    user_id: &str,
    args: &Map<String, Value>,
) -> Result<Value, ToolError> {
    let note_id =
        arg_opt_str(args, "note_id").ok_or_else(|| ToolError::invalid("note_id is required"))?;
    let now = now_iso_utc(rt);
    let res = rt
        .db_run(
            "UPDATE coaching_notes SET active = 0, updated_at = ? WHERE id = ? AND user_id = ?",
            &[
                SqlVal::from(now),
                SqlVal::from(note_id.as_str()),
                SqlVal::from(user_id),
            ],
        )
        .await?;
    if res.changes == 0 {
        return Err(ToolError::not_found(format!("Note not found: {note_id}")));
    }
    Ok(json!({ "ok": true, "archived": note_id }))
}

async fn tool_log_threshold_update(
    rt: &dyn Runtime,
    user_id: &str,
    args: &Map<String, Value>,
) -> Result<Value, ToolError> {
    let effective_from = arg_opt_str(args, "effective_from")
        .ok_or_else(|| ToolError::invalid("effective_from is required"))?;
    if !is_valid_day(&effective_from) {
        return Err(ToolError::invalid("effective_from must be YYYY-MM-DD"));
    }
    let ftp_watts = arg_opt_i64(args, "ftp_watts")?;
    let threshold_pace = arg_opt_f64(args, "threshold_pace_s_per_km")?;
    let lthr_bpm = arg_opt_i64(args, "lthr_bpm")?;
    let hrmax_bpm = arg_opt_i64(args, "hrmax_bpm")?;
    let hrrest_bpm = arg_opt_i64(args, "hrrest_bpm")?;
    let cp_watts = arg_opt_i64(args, "cp_watts")?;
    let w_prime_j = arg_opt_i64(args, "w_prime_j")?;
    let weight_kg = arg_opt_f64(args, "weight_kg")?;
    let notes = arg_opt_str(args, "notes");

    let id = paincave_core::crypto::generate_uuid_v4();
    let now = now_iso_utc(rt);
    rt.db_run(
        "INSERT INTO athlete_thresholds (
           id, user_id, effective_from, ftp_watts, threshold_pace_s_per_km,
           lthr_bpm, hrmax_bpm, hrrest_bpm, cp_watts, w_prime_j, weight_kg, notes, created_at
         ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        &[
            SqlVal::from(id.as_str()),
            SqlVal::from(user_id),
            SqlVal::from(effective_from.as_str()),
            SqlVal::from(ftp_watts),
            SqlVal::from(threshold_pace),
            SqlVal::from(lthr_bpm),
            SqlVal::from(hrmax_bpm),
            SqlVal::from(hrrest_bpm),
            SqlVal::from(cp_watts),
            SqlVal::from(w_prime_j),
            SqlVal::from(weight_kg),
            SqlVal::from(notes),
            SqlVal::from(now),
        ],
    )
    .await?;

    let row = rt
        .db_first(
            "SELECT * FROM athlete_thresholds WHERE id = ? AND user_id = ?",
            &[SqlVal::from(id), SqlVal::from(user_id)],
        )
        .await?
        .ok_or_else(|| ToolError::invalid("Threshold snapshot missing after insert"))?;

    Ok(json!({ "threshold": row }))
}
</file>

<file path="crates/paincave-worker/src/runtime.rs">
//! Environment-agnostic Worker runtime abstraction (`wasm32` D1/R2/Fetch vs native `rusqlite` tests).

use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;

use async_trait::async_trait;
use chrono::{DateTime, Duration, NaiveDate, Utc};
use chrono_tz::Tz;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};
use url::Url;

/// HTTP request method supported by the router and outbound `Fetch`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HttpMethod {
    Get,
    Post,
    Put,
    Patch,
    Delete,
    Options,
    Head,
    Other,
}

impl HttpMethod {
    /// Parse an HTTP method string case-insensitively.
    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_uppercase().as_str() {
            "GET" => Some(Self::Get),
            "POST" => Some(Self::Post),
            "PUT" => Some(Self::Put),
            "PATCH" => Some(Self::Patch),
            "DELETE" => Some(Self::Delete),
            "OPTIONS" => Some(Self::Options),
            "HEAD" => Some(Self::Head),
            _ => None,
        }
    }

    /// Canonical uppercase HTTP method name.
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Get => "GET",
            Self::Post => "POST",
            Self::Put => "PUT",
            Self::Patch => "PATCH",
            Self::Delete => "DELETE",
            Self::Options => "OPTIONS",
            Self::Head => "HEAD",
            Self::Other => "OTHER",
        }
    }
}

/// Environment-agnostic incoming HTTP request.
#[derive(Debug, Clone)]
pub struct AppRequest {
    pub method: HttpMethod,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl AppRequest {
    /// Construct a simple request (useful in tests and internal subrequests).
    pub fn new(method: HttpMethod, url: impl Into<String>) -> Self {
        Self {
            method,
            url: url.into(),
            headers: Vec::new(),
            body: Vec::new(),
        }
    }

    /// Return the parsed URL if valid.
    pub fn parsed_url(&self) -> Option<Url> {
        Url::parse(&self.url).ok()
    }

    /// Request path without query string (e.g. `"/api/health"`).
    pub fn path(&self) -> String {
        self.parsed_url()
            .map(|u| u.path().to_owned())
            .unwrap_or_else(|| "/".to_owned())
    }

    /// Request scheme+host origin (e.g. `"https://paincave.test"`).
    pub fn origin(&self) -> String {
        self.parsed_url()
            .map(|u| {
                let scheme = u.scheme();
                let host = u.host_str().unwrap_or("localhost");
                match u.port() {
                    Some(port) => format!("{scheme}://{host}:{port}"),
                    None => format!("{scheme}://{host}"),
                }
            })
            .unwrap_or_else(|| "https://paincave.test".to_owned())
    }

    /// Case-insensitive lookup of the first matching header value.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    /// Lookup a query string parameter by key.
    pub fn query_param(&self, key: &str) -> Option<String> {
        let u = self.parsed_url()?;
        u.query_pairs()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.into_owned())
    }

    /// Lookup a cookie value by exact cookie name from `Cookie` headers.
    pub fn cookie(&self, cookie_name: &str) -> Option<String> {
        for (k, v) in &self.headers {
            if !k.eq_ignore_ascii_case("cookie") {
                continue;
            }
            for part in v.split(';') {
                let trimmed = part.trim();
                if let Some((name, val)) = trimmed.split_once('=')
                    && name.trim() == cookie_name
                {
                    return Some(val.trim().to_owned());
                }
            }
        }
        None
    }

    /// Decode the body as UTF-8 text.
    pub fn text(&self) -> Result<String, String> {
        String::from_utf8(self.body.clone()).map_err(|e| format!("Invalid UTF-8 request body: {e}"))
    }

    /// Decode the body as JSON into `T`.
    pub fn json<T: DeserializeOwned>(&self) -> Result<T, String> {
        serde_json::from_slice(&self.body).map_err(|e| format!("Invalid JSON: {e}"))
    }

    /// Parse an `application/x-www-form-urlencoded` body into key-value pairs.
    pub fn form_urlencoded(&self) -> HashMap<String, String> {
        let mut map = HashMap::new();
        for (k, v) in url::form_urlencoded::parse(&self.body) {
            map.insert(k.into_owned(), v.into_owned());
        }
        map
    }
}

/// Environment-agnostic HTTP response supporting multi-value headers (e.g. `Set-Cookie`).
#[derive(Debug, Clone)]
pub struct AppResponse {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl AppResponse {
    /// Build a JSON response from any `Serialize` payload.
    pub fn json<T: Serialize>(status: u16, value: &T) -> Self {
        match serde_json::to_vec(value) {
            Ok(bytes) => Self {
                status,
                headers: vec![(
                    "Content-Type".to_owned(),
                    "application/json; charset=utf-8".to_owned(),
                )],
                body: bytes,
            },
            Err(_) => Self::error(500, "Failed to serialize response JSON"),
        }
    }

    /// Build a JSON `{ "error": message }` error response.
    pub fn error(status: u16, message: impl Into<String>) -> Self {
        let msg = message.into();
        let bytes = serde_json::to_vec(&serde_json::json!({ "error": msg }))
            .unwrap_or_else(|_| b"{\"error\":\"Internal server error\"}".to_vec());
        Self {
            status,
            headers: vec![(
                "Content-Type".to_owned(),
                "application/json; charset=utf-8".to_owned(),
            )],
            body: bytes,
        }
    }

    /// Build a UTF-8 plain text response.
    pub fn text(status: u16, text: impl Into<String>) -> Self {
        Self {
            status,
            headers: vec![(
                "Content-Type".to_owned(),
                "text/plain; charset=utf-8".to_owned(),
            )],
            body: text.into().into_bytes(),
        }
    }

    /// Build an HTML response.
    pub fn html(status: u16, html: impl Into<String>) -> Self {
        Self {
            status,
            headers: vec![(
                "Content-Type".to_owned(),
                "text/html; charset=utf-8".to_owned(),
            )],
            body: html.into().into_bytes(),
        }
    }

    /// Build an arbitrary binary response with explicit `Content-Type`.
    pub fn bytes(status: u16, content_type: impl Into<String>, body: Vec<u8>) -> Self {
        Self {
            status,
            headers: vec![("Content-Type".to_owned(), content_type.into())],
            body,
        }
    }

    /// Build an empty response (e.g. HTTP 202 or 204).
    pub fn empty(status: u16) -> Self {
        Self {
            status,
            headers: Vec::new(),
            body: Vec::new(),
        }
    }

    /// Build a 302 Found redirect response.
    pub fn redirect(location: impl Into<String>) -> Self {
        Self {
            status: 302,
            headers: vec![("Location".to_owned(), location.into())],
            body: Vec::new(),
        }
    }

    /// Replace any header matching `name` (case-insensitively) and set the new value.
    pub fn set_header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        let name_str = name.into();
        self.headers
            .retain(|(k, _)| !k.eq_ignore_ascii_case(&name_str));
        self.headers.push((name_str, value.into()));
        self
    }

    /// Append a header without removing existing headers with the same name (required for `Set-Cookie`).
    pub fn append_header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.headers.push((name.into(), value.into()));
        self
    }

    /// Case-insensitive lookup of the first matching header value.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    /// Return all headers matching `name` (case-insensitively).
    pub fn header_all(&self, name: &str) -> Vec<&str> {
        self.headers
            .iter()
            .filter(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
            .collect()
    }
}

/// Bind parameter passed to SQL statements (`D1` on wasm32, `rusqlite` in native tests).
#[derive(Debug, Clone, PartialEq)]
pub enum SqlVal {
    Null,
    Int(i64),
    Real(f64),
    Text(String),
    Blob(Vec<u8>),
}

impl From<&str> for SqlVal {
    fn from(value: &str) -> Self {
        Self::Text(value.to_owned())
    }
}

impl From<String> for SqlVal {
    fn from(value: String) -> Self {
        Self::Text(value)
    }
}

impl From<i64> for SqlVal {
    fn from(value: i64) -> Self {
        Self::Int(value)
    }
}

impl From<i32> for SqlVal {
    fn from(value: i32) -> Self {
        Self::Int(i64::from(value))
    }
}

impl From<u32> for SqlVal {
    fn from(value: u32) -> Self {
        Self::Int(i64::from(value))
    }
}

impl From<usize> for SqlVal {
    fn from(value: usize) -> Self {
        Self::Int(i64::try_from(value).unwrap_or(i64::MAX))
    }
}

impl From<f64> for SqlVal {
    fn from(value: f64) -> Self {
        if value.is_finite() {
            Self::Real(value)
        } else {
            Self::Null
        }
    }
}

impl From<bool> for SqlVal {
    fn from(value: bool) -> Self {
        Self::Int(i64::from(value))
    }
}

impl<T: Into<SqlVal>> From<Option<T>> for SqlVal {
    fn from(value: Option<T>) -> Self {
        match value {
            Some(v) => v.into(),
            None => Self::Null,
        }
    }
}

/// Generic JSON-keyed SQL result row (identical across D1 and `rusqlite`).
pub type SqlRow = Map<String, Value>;

/// Write metadata returned by `db_run`.
#[derive(Debug, Clone, Copy, Default)]
pub struct DbMeta {
    pub changes: usize,
}

/// R2 object metadata attached to `r2_put`.
#[derive(Debug, Clone, Default)]
pub struct R2PutMeta {
    pub content_type: Option<String>,
    pub custom: Vec<(String, String)>,
}

/// Outbound HTTP request descriptor for Strava, Google OAuth, and Garmin APIs.
#[derive(Debug, Clone)]
pub struct HttpRequestOut {
    pub method: HttpMethod,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Option<Vec<u8>>,
}

/// Outbound HTTP response captured from `http_fetch`.
#[derive(Debug, Clone)]
pub struct HttpResponseOut {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl HttpResponseOut {
    /// Whether status is 2xx.
    pub fn is_ok(&self) -> bool {
        (200..300).contains(&self.status)
    }

    /// Lookup first matching header case-insensitively.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    /// Decode response body as UTF-8 string.
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }

    /// Decode response body as JSON.
    pub fn json<T: DeserializeOwned>(&self) -> Result<T, String> {
        serde_json::from_slice(&self.body).map_err(|e| format!("Invalid JSON response: {e}"))
    }
}

/// Unified async Worker runtime trait implemented by `CfRuntime` (`wasm32`) and `TestRuntime`.
#[async_trait(?Send)]
pub trait Runtime {
    /// Execute a SQL query returning all matched rows.
    async fn db_all(&self, sql: &str, params: &[SqlVal]) -> Result<Vec<SqlRow>, String>;

    /// Execute a SQL query returning the first row if any.
    async fn db_first(&self, sql: &str, params: &[SqlVal]) -> Result<Option<SqlRow>, String>;

    /// Execute a mutating SQL statement (`INSERT`/`UPDATE`/`DELETE`) returning changed row count.
    async fn db_run(&self, sql: &str, params: &[SqlVal]) -> Result<DbMeta, String>;

    /// Execute a sequence of SQL statements in a batch.
    async fn db_batch(&self, stmts: Vec<(String, Vec<SqlVal>)>) -> Result<(), String>;

    /// Fetch raw object bytes from R2 (`None` when missing).
    async fn r2_get(&self, key: &str) -> Result<Option<Vec<u8>>, String>;

    /// Store raw object bytes into R2 with content-type and custom metadata.
    async fn r2_put(&self, key: &str, bytes: Vec<u8>, meta: R2PutMeta) -> Result<(), String>;

    /// Delete an object from R2.
    async fn r2_delete(&self, key: &str) -> Result<(), String>;

    /// Issue an outbound HTTP request (Strava, Google OAuth, Garmin Personal API).
    async fn http_fetch(&self, req: HttpRequestOut) -> Result<HttpResponseOut, String>;

    /// Forward a non-API/MCP/OAuth request to Cloudflare Static Assets SPA fallback.
    async fn fetch_asset(&self, req: &AppRequest) -> Result<AppResponse, String>;

    /// Read a Worker plaintext `var` or `secret` (`None` when unset or blank-missing).
    fn env_var(&self, name: &str) -> Option<String>;

    /// Current UTC timestamp (real clock on Workers, controllable clock in tests).
    fn now_utc(&self) -> DateTime<Utc>;

    /// Schedule background async work (`ctx.wait_until` in Workers, `spawn_local` in tests).
    fn spawn_background(&self, fut: Pin<Box<dyn Future<Output = ()> + 'static>>);

    /// Emit structured JSON log line.
    fn log_json(&self, level: &str, message: &str, fields: Value);
}

// ---------------------------------------------------------------------------
// Tolerant JSON/SQLite row extractors (D1 returns float numbers / ints uniformly)
// ---------------------------------------------------------------------------

/// Extract an optional UTF-8 string column (`None` if null or non-string).
pub fn row_opt_str(row: &SqlRow, key: &str) -> Option<String> {
    match row.get(key) {
        Some(Value::String(s)) => Some(s.clone()),
        Some(Value::Number(n)) => Some(n.to_string()),
        _ => None,
    }
}

/// Extract a string column with `""` default.
pub fn row_str(row: &SqlRow, key: &str) -> String {
    row_opt_str(row, key).unwrap_or_default()
}

/// Extract an optional integer column (`i64`), accepting integer or integral float values.
pub fn row_opt_i64(row: &SqlRow, key: &str) -> Option<i64> {
    match row.get(key) {
        Some(Value::Number(n)) => {
            if let Some(i) = n.as_i64() {
                Some(i)
            } else {
                n.as_f64().map(|f| f.round() as i64)
            }
        }
        Some(Value::String(s)) => s.trim().parse::<i64>().ok(),
        Some(Value::Bool(b)) => Some(i64::from(*b)),
        _ => None,
    }
}

/// Extract an `i64` column with `0` default.
pub fn row_i64(row: &SqlRow, key: &str) -> i64 {
    row_opt_i64(row, key).unwrap_or(0)
}

/// Extract an optional float column (`f64`).
pub fn row_opt_f64(row: &SqlRow, key: &str) -> Option<f64> {
    match row.get(key) {
        Some(Value::Number(n)) => n.as_f64().filter(|f| f.is_finite()),
        Some(Value::String(s)) => s.trim().parse::<f64>().ok().filter(|f| f.is_finite()),
        Some(Value::Bool(b)) => Some(if *b { 1.0 } else { 0.0 }),
        _ => None,
    }
}

/// Extract an `f64` column with `0.0` default.
pub fn row_f64(row: &SqlRow, key: &str) -> f64 {
    row_opt_f64(row, key).unwrap_or(0.0)
}

/// Extract a SQLite boolean (`1` / `true`).
pub fn row_bool(row: &SqlRow, key: &str) -> bool {
    match row.get(key) {
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_i64().unwrap_or(0) != 0,
        _ => false,
    }
}

// ---------------------------------------------------------------------------
// Date, UTC, URL, and environment helpers
// ---------------------------------------------------------------------------

/// Format a `DateTime<Utc>` as RFC-3339 seconds precision (`YYYY-MM-DDTHH:MM:SSZ`).
pub fn format_iso_utc(dt: DateTime<Utc>) -> String {
    dt.format("%Y-%m-%dT%H:%M:%SZ").to_string()
}

/// Format `now_utc` as `YYYY-MM-DD`.
pub fn today_utc_day(rt: &dyn Runtime) -> String {
    rt.now_utc().format("%Y-%m-%d").to_string()
}

/// Normalize fixed abbreviations and validate IANA timezone names.
pub fn normalize_timezone_name(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return None;
    }
    let mapped = match trimmed.to_ascii_uppercase().as_str() {
        "EST" | "EDT" => "America/Toronto",
        "CST" | "CDT" => "America/Chicago",
        "MST" | "MDT" => "America/Denver",
        "PST" | "PDT" => "America/Los_Angeles",
        "AKST" | "AKDT" => "America/Anchorage",
        "HST" => "Pacific/Honolulu",
        "NST" | "NDT" => "America/St_Johns",
        "GMT" | "UTC" => "UTC",
        _ => trimmed,
    };
    mapped.parse::<Tz>().ok().map(|tz| tz.to_string())
}

/// Resolve the athlete-local date for a validated IANA timezone.
pub fn local_day(rt: &dyn Runtime, timezone: &str) -> String {
    let timezone = normalize_timezone_name(timezone).unwrap_or_else(|| "UTC".to_owned());
    match timezone.parse::<Tz>() {
        Ok(tz) => rt
            .now_utc()
            .with_timezone(&tz)
            .format("%Y-%m-%d")
            .to_string(),
        Err(_) => today_utc_day(rt),
    }
}

/// Format `now_utc` as RFC-3339 UTC timestamp string.
pub fn now_iso_utc(rt: &dyn Runtime) -> String {
    format_iso_utc(rt.now_utc())
}

/// Current UNIX timestamp in whole seconds.
pub fn now_unix_s(rt: &dyn Runtime) -> i64 {
    rt.now_utc().timestamp()
}

/// Shift an ISO date (`YYYY-MM-DD`) by `delta_days` days.
pub fn shift_day(day: &str, delta_days: i64) -> Option<String> {
    let parsed = NaiveDate::parse_from_str(day, "%Y-%m-%d").ok()?;
    let shifted = parsed.checked_add_signed(Duration::days(delta_days))?;
    Some(shifted.format("%Y-%m-%d").to_string())
}

/// Validate strict `YYYY-MM-DD` calendar date.
pub fn is_valid_day(day: &str) -> bool {
    paincave_core::protocol::is_valid_iso_day(day)
        && NaiveDate::parse_from_str(day, "%Y-%m-%d").is_ok()
}

/// Weekday short key (`"mon"`..`"sun"`) for an ISO `YYYY-MM-DD` date.
pub fn weekday_short_key(day: &str) -> Option<&'static str> {
    use chrono::Datelike;
    let parsed = NaiveDate::parse_from_str(day, "%Y-%m-%d").ok()?;
    Some(match parsed.weekday() {
        chrono::Weekday::Mon => "mon",
        chrono::Weekday::Tue => "tue",
        chrono::Weekday::Wed => "wed",
        chrono::Weekday::Thu => "thu",
        chrono::Weekday::Fri => "fri",
        chrono::Weekday::Sat => "sat",
        chrono::Weekday::Sun => "sun",
    })
}

/// Inclusive UTC Monday..Sunday week range `(monday, sunday)` for any `YYYY-MM-DD` date.
pub fn iso_week_bounds(day: &str) -> Option<(String, String)> {
    use chrono::Datelike;
    let parsed = NaiveDate::parse_from_str(day, "%Y-%m-%d").ok()?;
    let offset_from_mon = i64::from(parsed.weekday().num_days_from_monday());
    let monday = parsed.checked_sub_signed(Duration::days(offset_from_mon))?;
    let sunday = monday.checked_add_signed(Duration::days(6))?;
    Some((
        monday.format("%Y-%m-%d").to_string(),
        sunday.format("%Y-%m-%d").to_string(),
    ))
}

/// Percent-encode a query parameter component.
pub fn pct_encode(s: &str) -> String {
    url::form_urlencoded::byte_serialize(s.as_bytes()).collect()
}

/// Percent-decode a URL path segment or cookie value without altering literal `+`.
pub fn pct_decode(s: &str) -> String {
    percent_decode_raw(s)
}

fn percent_decode_raw(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Ok(hex_str) = std::str::from_utf8(&bytes[i + 1..i + 3])
            && let Ok(val) = u8::from_str_radix(hex_str, 16)
        {
            out.push(val);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Helper to return a non-empty trimmed environment variable.
pub fn env_non_empty(rt: &dyn Runtime, key: &str) -> Option<String> {
    rt.env_var(key)
        .map(|v| v.trim().to_owned())
        .filter(|v| !v.is_empty())
}

/// Decode a JSON string column gracefully into `T` or fallback.
pub fn parse_json_or<T: DeserializeOwned>(raw: Option<&str>, fallback: T) -> T {
    raw.and_then(|s| serde_json::from_str::<T>(s).ok())
        .unwrap_or(fallback)
}

/// Resolve `PUBLIC_APP_URL` if configured (failing with `Err` if malformed), else request origin.
pub fn resolve_public_origin(rt: &dyn Runtime, req: &AppRequest) -> Result<String, String> {
    if let Some(configured) = env_non_empty(rt, "PUBLIC_APP_URL") {
        let parsed = Url::parse(&configured)
            .map_err(|_| "PUBLIC_APP_URL is malformed; expected a valid http(s) URL".to_owned())?;
        if parsed.scheme() != "http" && parsed.scheme() != "https" {
            return Err("PUBLIC_APP_URL must use http or https".to_owned());
        }
        let host = parsed
            .host_str()
            .ok_or_else(|| "PUBLIC_APP_URL is missing a host".to_owned())?;
        return Ok(match parsed.port() {
            Some(port) => format!("{}://{host}:{port}", parsed.scheme()),
            None => format!("{}://{host}", parsed.scheme()),
        });
    }
    Ok(req.origin())
}
</file>

<file path="crates/paincave-core/src/workout/export.rs">
use crate::physiology::js_round;
use crate::protocol::{FlattenedStep, WorkoutStepMode};
use crate::workout::flatten::flatten_workout;
use crate::workout::schema::WorkoutSpec;

fn escape_xml(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        if (ch as u32) < 0x20 && !matches!(ch, '\t' | '\n' | '\r') {
            continue;
        }
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

fn fmt_ftp(watts: u16, ftp_watts: u16) -> String {
    format!("{:.3}", f64::from(watts) / f64::from(ftp_watts))
}

pub fn to_zwo_xml(spec: &WorkoutSpec, ftp_watts: u16) -> Result<String, String> {
    let flattened = flatten_workout(spec, ftp_watts)?;
    let mut lines = vec![
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>".to_string(),
        "<workout_file>".to_string(),
        "  <author>PainCave</author>".to_string(),
        format!("  <name>{}</name>", escape_xml(&spec.name)),
        format!(
            "  <description>{}</description>",
            escape_xml(&spec.description)
        ),
        "  <sportType>bike</sportType>".to_string(),
        format!(
            "  <tags><tag name=\"{}\"/></tags>",
            escape_xml(spec.category.as_str())
        ),
        "  <workout>".to_string(),
    ];

    for step in &flattened {
        let cadence_attr = step
            .cadence_rpm
            .map_or_else(String::new, |c| format!(" Cadence=\"{c}\""));
        let text_child = step.text_cue.as_deref().map_or_else(String::new, |cue| {
            format!(
                "\n      <textevent timeoffset=\"0\" message=\"{}\"/>\n    ",
                escape_xml(cue)
            )
        });

        if step.mode == WorkoutStepMode::Erg
            && let (Some(ws), Some(we)) = (step.watts_start, step.watts_end)
        {
            if ws == we {
                let power = fmt_ftp(ws, ftp_watts);
                if text_child.is_empty() {
                    lines.push(format!(
                        "    <SteadyState Duration=\"{}\" Power=\"{power}\"{cadence_attr}/>",
                        step.duration_s
                    ));
                } else {
                    lines.push(format!(
                        "    <SteadyState Duration=\"{}\" Power=\"{power}\"{cadence_attr}>{text_child}</SteadyState>",
                        step.duration_s
                    ));
                }
            } else {
                let tag = if we > ws { "Warmup" } else { "Cooldown" };
                let p_low = fmt_ftp(ws, ftp_watts);
                let p_high = fmt_ftp(we, ftp_watts);
                if text_child.is_empty() {
                    lines.push(format!(
                        "    <{tag} Duration=\"{}\" PowerLow=\"{p_low}\" PowerHigh=\"{p_high}\"{cadence_attr}/>",
                        step.duration_s
                    ));
                } else {
                    lines.push(format!(
                        "    <{tag} Duration=\"{}\" PowerLow=\"{p_low}\" PowerHigh=\"{p_high}\"{cadence_attr}>{text_child}</{tag}>",
                        step.duration_s
                    ));
                }
            }
        } else {
            let flat_road = if step.mode == WorkoutStepMode::Slope {
                "0"
            } else {
                "1"
            };
            if text_child.is_empty() {
                lines.push(format!(
                    "    <FreeRide Duration=\"{}\" FlatRoad=\"{flat_road}\"{cadence_attr}/>",
                    step.duration_s
                ));
            } else {
                lines.push(format!(
                    "    <FreeRide Duration=\"{}\" FlatRoad=\"{flat_road}\"{cadence_attr}>{text_child}</FreeRide>",
                    step.duration_s
                ));
            }
        }
    }

    lines.push("  </workout>".to_string());
    lines.push("</workout_file>".to_string());
    lines.push(String::new());
    Ok(lines.join("\n"))
}

fn safe_file_stem(name: &str) -> String {
    let mut safe = String::new();
    let mut in_bad = false;
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
            safe.push(ch);
            in_bad = false;
        } else if !in_bad {
            safe.push('_');
            in_bad = true;
        }
    }
    let truncated: String = safe.chars().take(60).collect();
    if truncated.is_empty() {
        "workout".to_owned()
    } else {
        truncated
    }
}

fn single_line_description(spec: &WorkoutSpec) -> String {
    let raw_desc = if spec.description.is_empty() {
        spec.name.as_str()
    } else {
        spec.description.as_str()
    };
    raw_desc
        .chars()
        .map(|c| if c == '\r' || c == '\n' { ' ' } else { c })
        .collect()
}

/// Emit start/end `(minutes, value)` rows for each step, formatting the value column via `fmt_value`.
fn course_data_lines(
    flattened: &[FlattenedStep],
    ftp_watts: u16,
    fmt_value: impl Fn(u16) -> String,
) -> Vec<String> {
    let default_est = js_round(f64::from(ftp_watts) * 0.75) as u16;
    let mut lines = Vec::with_capacity(flattened.len() * 2);
    for step in flattened {
        let start_min = format!("{:.3}", f64::from(step.start_offset_s) / 60.0);
        let end_min = format!(
            "{:.3}",
            f64::from(step.start_offset_s.saturating_add(step.duration_s)) / 60.0
        );
        let w_start = step.watts_start.unwrap_or(default_est);
        let w_end = step.watts_end.unwrap_or(w_start);
        lines.push(format!("{start_min}\t{}", fmt_value(w_start)));
        lines.push(format!("{end_min}\t{}", fmt_value(w_end)));
    }
    lines
}

pub fn to_erg_text(spec: &WorkoutSpec, ftp_watts: u16) -> Result<String, String> {
    let flattened = flatten_workout(spec, ftp_watts)?;
    let safe_file_name = safe_file_stem(&spec.name);
    let desc = single_line_description(spec);

    let mut lines = vec![
        "[COURSE HEADER]".to_string(),
        "VERSION = 2".to_string(),
        "UNITS = ENGLISH".to_string(),
        format!("DESCRIPTION = {desc}"),
        format!("FILE NAME = {safe_file_name}.erg"),
        format!("FTP = {ftp_watts}"),
        "MINUTES WATTS".to_string(),
        "[END COURSE HEADER]".to_string(),
        "[COURSE DATA]".to_string(),
    ];
    lines.extend(course_data_lines(&flattened, ftp_watts, |w| w.to_string()));
    lines.push("[END COURSE DATA]".to_string());
    lines.push(String::new());
    Ok(lines.join("\n"))
}

/// MRC (`MINUTES PERCENT`) export: targets are percent of FTP rather than absolute watts.
pub fn to_mrc_text(spec: &WorkoutSpec, ftp_watts: u16) -> Result<String, String> {
    let flattened = flatten_workout(spec, ftp_watts)?;
    let safe_file_name = safe_file_stem(&spec.name);
    let desc = single_line_description(spec);

    let mut lines = vec![
        "[COURSE HEADER]".to_string(),
        "VERSION = 2".to_string(),
        "UNITS = ENGLISH".to_string(),
        format!("DESCRIPTION = {desc}"),
        format!("FILE NAME = {safe_file_name}.mrc"),
        "MINUTES PERCENT".to_string(),
        "[END COURSE HEADER]".to_string(),
        "[COURSE DATA]".to_string(),
    ];
    lines.extend(course_data_lines(&flattened, ftp_watts, |w| {
        format!("{:.1}", f64::from(w) * 100.0 / f64::from(ftp_watts))
    }));
    lines.push("[END COURSE DATA]".to_string());
    lines.push(String::new());
    Ok(lines.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec() -> Result<WorkoutSpec, serde_json::Error> {
        serde_json::from_value(serde_json::json!({
            "schema_version": 1,
            "name": "Over/Under: 2x",
            "description": "line1\nline2",
            "category": "threshold",
            "steps": [
                { "type": "steady", "duration_s": 600, "target_ftp": 0.5 },
                { "type": "repeat", "count": 2, "steps": [
                    { "type": "steady", "duration_s": 300, "target_watts": 250 }
                ]}
            ]
        }))
    }

    #[test]
    fn mrc_uses_percent_of_ftp_and_mrc_header() -> Result<(), String> {
        let text = to_mrc_text(&spec().map_err(|e| e.to_string())?, 250)?;
        let lines: Vec<&str> = text.lines().collect();
        assert!(lines.contains(&"MINUTES PERCENT"));
        assert!(!text.contains("MINUTES WATTS"));
        assert!(!text.contains("FTP ="));
        assert!(text.contains("FILE NAME = Over_Under_2x.mrc"));
        assert!(text.contains("DESCRIPTION = line1 line2"));
        let data_start = lines
            .iter()
            .position(|l| *l == "[COURSE DATA]")
            .unwrap_or(0);
        assert_eq!(lines[data_start + 1], "0.000\t50.0");
        assert_eq!(lines[data_start + 2], "10.000\t50.0");
        assert_eq!(lines[data_start + 3], "10.000\t100.0");
        assert!(text.ends_with("[END COURSE DATA]\n"));
        Ok(())
    }

    #[test]
    fn erg_output_still_uses_absolute_watts() -> Result<(), String> {
        let text = to_erg_text(&spec().map_err(|e| e.to_string())?, 250)?;
        assert!(text.contains("FTP = 250"));
        assert!(text.contains("MINUTES WATTS"));
        assert!(text.contains("0.000\t125\n10.000\t125\n10.000\t250"));
        Ok(())
    }
}
</file>

<file path="crates/paincave-worker/src/auth.rs">
//! Authentication, Google OAuth, Better Auth compatible session cookies, owner lock,
//! per-user device tokens, and MCP Bearer/OAuth verification.

use std::collections::HashSet;

use chrono::DateTime;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::runtime::{
    AppRequest, AppResponse, HttpMethod, HttpRequestOut, Runtime, SqlVal, env_non_empty,
    format_iso_utc, now_iso_utc, now_unix_s, pct_decode, pct_encode, resolve_public_origin,
    row_opt_str, row_str,
};

/// Default owner placeholder user ID migrated forward from schema 0001..0004.
pub const DEFAULT_OWNER_USER_ID: &str = "default_owner";

const SESSION_COOKIE_HTTPS: &str = "__Secure-better-auth.session_token";
const SESSION_COOKIE_HTTP: &str = "better-auth.session_token";
const LEGACY_SESSION_COOKIE: &str = "paincave_session";
const GOOGLE_STATE_COOKIE_HTTPS: &str = "__Secure-paincave_oauth_state";
const GOOGLE_STATE_COOKIE_HTTP: &str = "paincave_oauth_state";
const SESSION_TTL_SECS: i64 = 7 * 24 * 3600;
const OAUTH_STATE_TTL_SECS: i64 = 600;
const GOOGLE_AUTH_URL: &str = "https://accounts.google.com/o/oauth2/v2/auth";
const GOOGLE_TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
const GOOGLE_USERINFO_URL: &str = "https://openidconnect.googleapis.com/v1/userinfo";
const LOCAL_PREVIEW_USER_ID: &str = "local_preview";
const LOCAL_PREVIEW_EMAIL: &str = "local-preview@localhost";
const LOCAL_PREVIEW_NAME: &str = "Local Preview";

/// How the caller authenticated on the current request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthMethod {
    None,
    Session,
    Bridge,
    Importer,
    Bearer,
    OAuth,
}

/// Resolved caller identity passed down to route and service handlers.
#[derive(Debug, Clone)]
pub struct AuthContext {
    pub user_id: String,
    pub method: AuthMethod,
}

/// Signed-in user details associated with a session cookie.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionUser {
    pub id: String,
    pub email: String,
    pub name: String,
    pub image: Option<String>,
}

/// Errors emitted while creating a user with allowlist / single-owner hooks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuthCreateError {
    BadInput(String),
    Forbidden(String),
    Internal(String),
}

impl AuthCreateError {
    /// Human-readable error message.
    pub fn message(&self) -> &str {
        match self {
            Self::BadInput(m) | Self::Forbidden(m) | Self::Internal(m) => m,
        }
    }
}

/// Resolve Better Auth / session signing secret (`BETTER_AUTH_SECRET` or `SESSION_SIGNING_SECRET`).
/// Fails closed (`None`) if unset or shorter than 16 characters.
pub fn resolve_auth_secret(rt: &dyn Runtime) -> Option<String> {
    env_non_empty(rt, "BETTER_AUTH_SECRET")
        .or_else(|| env_non_empty(rt, "SESSION_SIGNING_SECRET"))
        .filter(|s| s.len() >= 16)
}

/// Ordered candidate master encryption secrets (`BETTER_AUTH_SECRET`, `SESSION_SIGNING_SECRET`).
pub fn resolve_encryption_secrets(rt: &dyn Runtime) -> Vec<String> {
    let mut secrets = Vec::new();
    for name in ["BETTER_AUTH_SECRET", "SESSION_SIGNING_SECRET"] {
        if let Some(val) = env_non_empty(rt, name)
            && val.len() >= 16
            && !secrets.iter().any(|s| s == &val)
        {
            secrets.push(val);
        }
    }
    secrets
}

/// Encrypt a provider token or credential using the primary configured master secret.
pub fn encrypt_provider_secret(rt: &dyn Runtime, plaintext: &str) -> Result<String, String> {
    let secrets = resolve_encryption_secrets(rt);
    let Some(master) = secrets.first() else {
        return Err(
            "Encryption secret (BETTER_AUTH_SECRET / SESSION_SIGNING_SECRET) is not configured"
                .to_owned(),
        );
    };
    paincave_core::crypto::encrypt_secret(plaintext, master)
        .map_err(|e| format!("Failed to encrypt provider secret: {e}"))
}

/// Decrypt a stored provider secret (`enc:v1:...`), falling back cleanly for legacy plaintext rows.
pub fn decrypt_provider_secret(rt: &dyn Runtime, stored: &str) -> Result<String, String> {
    if !stored.starts_with("enc:v1:") {
        return Ok(stored.to_owned());
    }
    let secrets = resolve_encryption_secrets(rt);
    if secrets.is_empty() {
        return Err(
            "Encryption secret (BETTER_AUTH_SECRET / SESSION_SIGNING_SECRET) is not configured"
                .to_owned(),
        );
    }
    for secret in &secrets {
        if let Ok(plain) = paincave_core::crypto::decrypt_secret(stored, secret) {
            return Ok(plain);
        }
    }
    Err("Failed to decrypt provider secret".to_owned())
}

/// Whether Google OAuth credentials + session signing secret are configured.
pub fn is_google_oauth_configured(rt: &dyn Runtime) -> bool {
    resolve_auth_secret(rt).is_some()
        && env_non_empty(rt, "GOOGLE_CLIENT_ID").is_some()
        && env_non_empty(rt, "GOOGLE_CLIENT_SECRET").is_some()
}

/// Parse normalized lowercased allowlist emails from `ALLOWED_USER_EMAILS` and `ALLOWED_OWNER_EMAIL`.
pub fn parse_allowed_user_emails(rt: &dyn Runtime) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for var_name in ["ALLOWED_USER_EMAILS", "ALLOWED_OWNER_EMAIL"] {
        if let Some(raw) = env_non_empty(rt, var_name) {
            for part in raw.split(',') {
                let norm = part.trim().to_ascii_lowercase();
                if norm.contains('@') && seen.insert(norm.clone()) {
                    out.push(norm);
                }
            }
        }
    }
    out
}

/// Constant-time string comparison backing device tokens, cookies, and OAuth secrets.
pub fn timing_safe_compare(provided: &str, expected: &str) -> bool {
    paincave_core::crypto::timing_safe_compare(provided, expected)
}

/// Sign a Better Auth `session.token` into `<token>.<base64_hmac_sha256>`.
pub fn sign_session_cookie_value(token: &str, secret: &str) -> String {
    let sig = paincave_core::crypto::hmac_sha256_base64(secret, token);
    format!("{token}.{sig}")
}

/// Verify and unwrap a Better Auth signed cookie value (raw or URL-encoded).
pub fn verify_session_cookie_value(cookie_val: &str, secret: &str) -> Option<String> {
    let decoded = pct_decode(cookie_val);
    let (token, sig) = decoded.rsplit_once('.')?;
    if token.is_empty() || sig.is_empty() {
        return None;
    }
    let expected = paincave_core::crypto::hmac_sha256_base64(secret, token);
    if timing_safe_compare(sig, &expected) {
        Some(token.to_owned())
    } else {
        None
    }
}

/// Look up the earliest registered `user.id`, falling back to `'default_owner'`.
pub async fn resolve_primary_owner_user_id(rt: &dyn Runtime) -> Result<String, String> {
    let row = rt
        .db_first(
            "SELECT id FROM user ORDER BY createdAt ASC, id ASC LIMIT 1",
            &[],
        )
        .await?;
    Ok(row
        .and_then(|r| row_opt_str(&r, "id"))
        .filter(|id| !id.is_empty())
        .unwrap_or_else(|| DEFAULT_OWNER_USER_ID.to_owned()))
}

/// Ensure an `athlete_profile` row exists for `user_id`, returning whether indoor trainer defaults on.
pub async fn ensure_athlete_profile(
    rt: &dyn Runtime,
    user_id: &str,
    display_name: &str,
    default_indoor_trainer: bool,
) -> Result<(), String> {
    let existing = rt
        .db_first(
            "SELECT user_id FROM athlete_profile WHERE user_id = ?",
            &[SqlVal::from(user_id)],
        )
        .await?;
    if existing.is_some() {
        return Ok(());
    }
    let name = if display_name.trim().is_empty() {
        "Athlete"
    } else {
        display_name.trim()
    };
    let sports = if default_indoor_trainer {
        r#"["cycling","strength"]"#
    } else {
        r#"["running","strength"]"#
    };
    let features = if default_indoor_trainer {
        r#"{"indoor_trainer":true}"#
    } else {
        r#"{"indoor_trainer":false}"#
    };
    let now = now_iso_utc(rt);
    rt.db_run(
        "INSERT OR IGNORE INTO athlete_profile
           (user_id, display_name, timezone, units, primary_sports_json, features_json, created_at, updated_at)
         VALUES (?, ?, 'UTC', 'metric', ?, ?, ?, ?)",
        &[
            SqlVal::from(user_id),
            SqlVal::from(name),
            SqlVal::from(sports),
            SqlVal::from(features),
            SqlVal::from(now.as_str()),
            SqlVal::from(now.as_str()),
        ],
    )
    .await?;
    Ok(())
}

/// Adopt all rows belonging to legacy `'default_owner'` into the first registered `user_id`.
pub async fn adopt_default_owner_rows(rt: &dyn Runtime, new_user_id: &str) -> Result<(), String> {
    if new_user_id == DEFAULT_OWNER_USER_ID {
        return Ok(());
    }
    let mut stmts: Vec<(String, Vec<SqlVal>)> = Vec::with_capacity(20);
    for table in [
        "athlete_thresholds",
        "training_blocks",
        "coaching_notes",
        "workouts",
        "rides",
        "planned_sessions",
        "routes",
        "activity_laps",
        "mcp_oauth_codes",
        "mcp_oauth_tokens",
        "oauth_states",
        "user_device_tokens",
    ] {
        stmts.push((
            format!("UPDATE {table} SET user_id = ? WHERE user_id = ?"),
            vec![
                SqlVal::from(new_user_id),
                SqlVal::from(DEFAULT_OWNER_USER_ID),
            ],
        ));
    }
    for pk_table in [
        "athlete_profile",
        "daily_pmc",
        "daily_biometrics",
        "provider_connections",
    ] {
        stmts.push((
            format!("UPDATE OR IGNORE {pk_table} SET user_id = ? WHERE user_id = ?"),
            vec![
                SqlVal::from(new_user_id),
                SqlVal::from(DEFAULT_OWNER_USER_ID),
            ],
        ));
        stmts.push((
            format!("DELETE FROM {pk_table} WHERE user_id = ?"),
            vec![SqlVal::from(DEFAULT_OWNER_USER_ID)],
        ));
    }
    rt.db_batch(stmts).await
}

/// Create a new Better Auth user with allowlist + single-owner lock + first-owner adoption hooks.
pub async fn create_user_with_hooks(
    rt: &dyn Runtime,
    email: &str,
    name: &str,
    image: Option<&str>,
) -> Result<SessionUser, AuthCreateError> {
    let norm_email = email.trim().to_ascii_lowercase();
    if norm_email.is_empty() || !norm_email.contains('@') {
        return Err(AuthCreateError::BadInput(
            "Valid email address is required".to_owned(),
        ));
    }

    let allowed = parse_allowed_user_emails(rt);
    let cnt_row = rt
        .db_first("SELECT COUNT(*) AS cnt FROM user", &[])
        .await
        .map_err(AuthCreateError::Internal)?;
    let existing_users = cnt_row
        .and_then(|r| crate::runtime::row_opt_i64(&r, "cnt"))
        .unwrap_or(0);

    if !allowed.is_empty() {
        if !allowed.iter().any(|a| a == &norm_email) {
            return Err(AuthCreateError::Forbidden(
                "Signups are restricted to invited accounts on this instance.".to_owned(),
            ));
        }
    } else if existing_users >= 1 {
        return Err(AuthCreateError::Forbidden(
            "This PainCave instance already has a registered owner account.".to_owned(),
        ));
    }

    let user_id = paincave_core::crypto::generate_uuid_v4();
    let clean_name = if name.trim().is_empty() {
        norm_email.split('@').next().unwrap_or("Athlete").to_owned()
    } else {
        name.trim().to_owned()
    };
    let now = now_iso_utc(rt);

    rt.db_run(
        "INSERT INTO user (id, name, email, emailVerified, image, createdAt, updatedAt)
         VALUES (?, ?, ?, 1, ?, ?, ?)",
        &[
            SqlVal::from(user_id.as_str()),
            SqlVal::from(clean_name.as_str()),
            SqlVal::from(norm_email.as_str()),
            SqlVal::from(image),
            SqlVal::from(now.as_str()),
            SqlVal::from(now.as_str()),
        ],
    )
    .await
    .map_err(|e| {
        if e.contains("UNIQUE") {
            AuthCreateError::Forbidden("An account with this email already exists.".to_owned())
        } else {
            AuthCreateError::Internal(e)
        }
    })?;

    let is_first_user = existing_users == 0;
    if is_first_user {
        adopt_default_owner_rows(rt, &user_id)
            .await
            .map_err(AuthCreateError::Internal)?;
        ensure_athlete_profile(rt, &user_id, &clean_name, true)
            .await
            .map_err(AuthCreateError::Internal)?;
    } else {
        ensure_athlete_profile(rt, &user_id, &clean_name, false)
            .await
            .map_err(AuthCreateError::Internal)?;
    }

    Ok(SessionUser {
        id: user_id,
        email: norm_email,
        name: clean_name,
        image: image.map(ToOwned::to_owned),
    })
}

/// Extract valid signed session user from request cookies (`None` if unauthenticated).
pub async fn get_better_auth_session_user(
    rt: &dyn Runtime,
    req: &AppRequest,
) -> Result<Option<(SessionUser, String)>, String> {
    let Some(secret) = resolve_auth_secret(rt) else {
        return Ok(None);
    };
    let is_https = is_https_request(rt, req);
    let cookie_names: &[&str] = if is_https {
        &[SESSION_COOKIE_HTTPS]
    } else {
        &[SESSION_COOKIE_HTTPS, SESSION_COOKIE_HTTP]
    };
    let mut raw_token: Option<String> = None;
    for cookie_name in cookie_names {
        if let Some(val) = req.cookie(cookie_name)
            && let Some(tok) = verify_session_cookie_value(&val, &secret)
        {
            raw_token = Some(tok);
            break;
        }
    }
    let Some(token) = raw_token else {
        return Ok(None);
    };

    let row = rt
        .db_first(
            "SELECT s.token, s.expiresAt, u.id, u.email, u.name, u.image
             FROM session s
             INNER JOIN user u ON u.id = s.userId
             WHERE s.token = ?",
            &[SqlVal::from(token.as_str())],
        )
        .await?;
    let Some(r) = row else {
        return Ok(None);
    };
    let expires_at = row_str(&r, "expiresAt");
    let now = rt.now_utc();
    let not_expired = parse_flexible_utc(&expires_at)
        .map(|exp| exp > now)
        .unwrap_or(false);
    if !not_expired {
        return Ok(None);
    }
    let user = SessionUser {
        id: row_str(&r, "id"),
        email: row_str(&r, "email"),
        name: row_str(&r, "name"),
        image: row_opt_str(&r, "image"),
    };
    Ok(Some((user, token)))
}

fn parse_flexible_utc(s: &str) -> Option<chrono::DateTime<chrono::Utc>> {
    if let Ok(dt) = DateTime::parse_from_rfc3339(s.trim()) {
        return Some(dt.with_timezone(&chrono::Utc));
    }
    if let Ok(naive) = chrono::NaiveDateTime::parse_from_str(s.trim(), "%Y-%m-%d %H:%M:%S") {
        return Some(naive.and_utc());
    }
    if let Ok(naive) = chrono::NaiveDateTime::parse_from_str(s.trim(), "%Y-%m-%dT%H:%M:%S%.fZ") {
        return Some(naive.and_utc());
    }
    None
}

async fn lookup_device_token_user(
    rt: &dyn Runtime,
    raw_token: &str,
    allowed_scopes: &[&str],
) -> Result<Option<String>, String> {
    if raw_token.len() < 16 {
        return Ok(None);
    }
    let hash = paincave_core::crypto::sha256_hex(raw_token.as_bytes());
    let row = rt
        .db_first(
            "SELECT token_hash, user_id, scope FROM user_device_tokens WHERE token_hash = ?",
            &[SqlVal::from(hash.as_str())],
        )
        .await?;
    let Some(r) = row else {
        return Ok(None);
    };
    let scope = row_str(&r, "scope");
    if !allowed_scopes.iter().any(|s| *s == scope) {
        return Ok(None);
    }
    let user_id = row_str(&r, "user_id");
    let now = now_iso_utc(rt);
    let _ = rt
        .db_run(
            "UPDATE user_device_tokens SET last_used_at = ? WHERE token_hash = ?",
            &[SqlVal::from(now), SqlVal::from(hash)],
        )
        .await;
    Ok(Some(user_id))
}

/// Require an authenticated browser UI session (`401` if missing/invalid, `503` if secret unset).
pub async fn require_ui_auth(
    rt: &dyn Runtime,
    req: &AppRequest,
) -> Result<AuthContext, AppResponse> {
    if resolve_auth_secret(rt).is_none() {
        return Err(AppResponse::error(
            503,
            "Authentication secret is not configured",
        ));
    }
    match get_better_auth_session_user(rt, req).await {
        Ok(Some((user, _))) => Ok(AuthContext {
            user_id: user.id,
            method: AuthMethod::Session,
        }),
        Ok(None) => Err(AppResponse::error(401, "Unauthorized")),
        Err(_) => Err(AppResponse::error(500, "Failed to verify session")),
    }
}

/// Allow either `X-Bridge-Token` (per-user device token or static env fallback) or a UI session.
pub async fn require_bridge_or_ui_auth(
    rt: &dyn Runtime,
    req: &AppRequest,
) -> Result<AuthContext, AppResponse> {
    if let Some(bridge_tok) = req.header("X-Bridge-Token") {
        let tok = bridge_tok.trim();
        if let Ok(Some(uid)) = lookup_device_token_user(rt, tok, &["bridge"]).await {
            return Ok(AuthContext {
                user_id: uid,
                method: AuthMethod::Bridge,
            });
        }
        let Some(expected) = env_non_empty(rt, "BRIDGE_DEVICE_TOKEN").filter(|s| s.len() >= 16)
        else {
            return Err(AppResponse::error(
                503,
                "Bridge device authentication is not configured",
            ));
        };
        if !timing_safe_compare(tok, &expected) {
            return Err(AppResponse::error(401, "Invalid bridge device token"));
        }
        let uid = resolve_primary_owner_user_id(rt)
            .await
            .map_err(|_| AppResponse::error(500, "Failed to resolve primary owner"))?;
        return Ok(AuthContext {
            user_id: uid,
            method: AuthMethod::Bridge,
        });
    }
    require_ui_auth(rt, req).await
}

/// Allow `X-Importer-Token` / `Authorization: Bearer` (scoped `'importer'` or `'bridge'`) or UI session.
pub async fn require_importer_or_ui_auth(
    rt: &dyn Runtime,
    req: &AppRequest,
) -> Result<AuthContext, AppResponse> {
    let header_token = req
        .header("X-Importer-Token")
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .or_else(|| {
            req.header("Authorization").and_then(|h| {
                h.strip_prefix("Bearer ")
                    .or_else(|| h.strip_prefix("bearer "))
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToOwned::to_owned)
            })
        });

    if let Some(tok) = header_token {
        match lookup_device_token_user(rt, &tok, &["importer", "bridge"]).await {
            Ok(Some(uid)) => {
                return Ok(AuthContext {
                    user_id: uid,
                    method: AuthMethod::Bearer,
                });
            }
            Ok(None) => return Err(AppResponse::error(401, "Invalid importer token")),
            Err(_) => return Err(AppResponse::error(500, "Failed to verify importer token")),
        }
    }

    require_ui_auth(rt, req).await
}

/// Verify `/mcp` authentication: static `MCP_BEARER_TOKEN`, per-user `mcp` device token, or OAuth access token.
pub async fn verify_mcp_auth(
    rt: &dyn Runtime,
    req: &AppRequest,
) -> Result<AuthContext, AppResponse> {
    let static_mcp = env_non_empty(rt, "MCP_BEARER_TOKEN").filter(|s| s.len() >= 16);
    let auth_secret = resolve_auth_secret(rt);
    if static_mcp.is_none() && auth_secret.is_none() {
        return Err(AppResponse::error(
            503,
            "MCP authentication is not configured",
        ));
    }

    let origin = resolve_public_origin(rt, req).unwrap_or_else(|_| req.origin());
    let challenge =
        format!(r#"Bearer resource_metadata="{origin}/.well-known/oauth-protected-resource""#);
    let unauth = || {
        AppResponse::error(401, "Unauthorized").set_header("WWW-Authenticate", challenge.clone())
    };

    let Some(auth_hdr) = req.header("Authorization") else {
        return Err(unauth());
    };
    let Some(token) = auth_hdr
        .strip_prefix("Bearer ")
        .or_else(|| auth_hdr.strip_prefix("bearer "))
        .map(str::trim)
        .filter(|s| !s.is_empty())
    else {
        return Err(unauth());
    };

    if let Some(expected) = static_mcp.as_deref()
        && timing_safe_compare(token, expected)
    {
        let uid = resolve_primary_owner_user_id(rt)
            .await
            .map_err(|_| AppResponse::error(500, "Failed to resolve primary owner"))?;
        return Ok(AuthContext {
            user_id: uid,
            method: AuthMethod::Bearer,
        });
    }

    if let Ok(Some(uid)) = lookup_device_token_user(rt, token, &["mcp"]).await {
        return Ok(AuthContext {
            user_id: uid,
            method: AuthMethod::Bearer,
        });
    }

    if token.len() >= 16 {
        let token_hash = paincave_core::crypto::sha256_hex(token.as_bytes());
        let now_s = now_unix_s(rt);
        if let Ok(Some(row)) = rt
            .db_first(
                "SELECT user_id FROM mcp_oauth_tokens
                 WHERE token_hash = ? AND revoked = 0 AND expires_at > ?",
                &[SqlVal::from(token_hash), SqlVal::from(now_s)],
            )
            .await
        {
            return Ok(AuthContext {
                user_id: row_str(&row, "user_id"),
                method: AuthMethod::OAuth,
            });
        }
    }

    Err(unauth())
}

// ---------------------------------------------------------------------------
// `/api/auth/*` HTTP Route Handlers
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
struct SocialSignInBody {
    provider: String,
    #[serde(rename = "callbackURL")]
    callback_url: Option<String>,
    #[serde(rename = "errorCallbackURL")]
    error_callback_url: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct OAuthVerificationPayload {
    callback_url: String,
    error_callback_url: String,
    code_verifier: String,
}

#[derive(Debug, Deserialize)]
struct CreateTokenBody {
    label: String,
    scope: String,
}

/// Dispatch all `/api/auth/*` endpoints.
pub async fn handle_auth_routes(rt: &dyn Runtime, req: &AppRequest) -> AppResponse {
    let path = req.path();
    match (req.method, path.as_str()) {
        (HttpMethod::Get, "/api/auth/me") | (HttpMethod::Get, "/api/auth/status") => {
            handle_auth_me(rt, req).await
        }
        (HttpMethod::Post, "/api/auth/local-preview") => handle_local_preview_login(rt, req).await,
        (HttpMethod::Post, "/api/auth/logout") | (HttpMethod::Post, "/api/auth/sign-out") => {
            handle_logout(rt, req).await
        }
        (HttpMethod::Get, "/api/auth/get-session") => handle_get_session(rt, req).await,
        (HttpMethod::Post, "/api/auth/sign-in/social") => handle_social_signin(rt, req).await,
        (HttpMethod::Get, "/api/auth/callback/google") => handle_google_callback(rt, req).await,
        (HttpMethod::Post, "/api/auth/login") => AppResponse::error(404, "Not found"),
        (HttpMethod::Post, "/api/auth/sign-in/email") => {
            AppResponse::error(400, "Email and password authentication is disabled")
        }
        (HttpMethod::Get, "/api/auth/tokens") | (HttpMethod::Get, "/api/auth/device-tokens") => {
            handle_list_tokens(rt, req).await
        }
        (HttpMethod::Post, "/api/auth/tokens") | (HttpMethod::Post, "/api/auth/device-tokens") => {
            handle_create_token(rt, req).await
        }
        (HttpMethod::Delete, p)
            if p.starts_with("/api/auth/tokens/") || p.starts_with("/api/auth/device-tokens/") =>
        {
            let hash = p
                .strip_prefix("/api/auth/tokens/")
                .or_else(|| p.strip_prefix("/api/auth/device-tokens/"))
                .unwrap_or("");
            handle_delete_token(rt, req, &pct_decode(hash)).await
        }
        _ => AppResponse::error(404, "Not found"),
    }
}

async fn handle_auth_me(rt: &dyn Runtime, req: &AppRequest) -> AppResponse {
    let secret_opt = resolve_auth_secret(rt);
    let configured = secret_opt.is_some();
    let local_preview = is_local_preview_available(rt, req);
    let allowed = parse_allowed_user_emails(rt);
    let owner_cnt = rt
        .db_first("SELECT COUNT(*) AS cnt FROM user", &[])
        .await
        .ok()
        .flatten()
        .and_then(|r| crate::runtime::row_opt_i64(&r, "cnt"))
        .unwrap_or(0);
    let has_owner = owner_cnt > 0;
    let owner_restricted = !allowed.is_empty();
    let allow_registration = !allowed.is_empty() || !has_owner;

    let session_user = if configured {
        get_better_auth_session_user(rt, req)
            .await
            .ok()
            .flatten()
            .map(|(u, _)| u)
    } else {
        None
    };
    let authenticated = session_user.is_some();
    let auth_mode: Option<&str> = if authenticated {
        Some("better_auth")
    } else {
        None
    };

    AppResponse::json(
        200,
        &json!({
            "authenticated": authenticated,
            "configured": configured,
            "auth_mode": auth_mode,
            "user": session_user,
            "has_owner": has_owner,
            "owner_email_restricted": owner_restricted,
            "allow_registration": allow_registration,
            "local_preview": local_preview,
            "providers": {
                "google": is_google_oauth_configured(rt),
            },
        }),
    )
}

fn is_local_preview_request(rt: &dyn Runtime, req: &AppRequest) -> bool {
    let development = env_non_empty(rt, "APP_ENV")
        .unwrap_or_else(|| "development".to_owned())
        .eq_ignore_ascii_case("development");
    if !development {
        return false;
    }
    let Some(url) = req.parsed_url() else {
        return false;
    };
    matches!(
        url.host_str(),
        Some("localhost") | Some("127.0.0.1") | Some("::1")
    )
}

fn is_local_preview_available(rt: &dyn Runtime, req: &AppRequest) -> bool {
    is_local_preview_request(rt, req) && resolve_auth_secret(rt).is_some()
}

async fn handle_local_preview_login(rt: &dyn Runtime, req: &AppRequest) -> AppResponse {
    if !is_local_preview_request(rt, req) {
        return AppResponse::error(
            403,
            "Local preview sign-in is only available from a local development server",
        );
    }
    let Some(secret) = resolve_auth_secret(rt) else {
        return AppResponse::error(503, "Authentication secret is not configured");
    };

    let now = now_iso_utc(rt);
    let existing = rt
        .db_first(
            "SELECT id, name, email, image FROM user ORDER BY createdAt ASC, id ASC LIMIT 1",
            &[],
        )
        .await;

    let (user_id, name, email) = match existing {
        Ok(Some(row)) => (
            row_opt_str(&row, "id").unwrap_or_default(),
            row_opt_str(&row, "name").unwrap_or_else(|| LOCAL_PREVIEW_NAME.to_owned()),
            row_opt_str(&row, "email").unwrap_or_else(|| LOCAL_PREVIEW_EMAIL.to_owned()),
        ),
        Ok(None) => {
            if let Err(e) = rt
                .db_run(
                    "INSERT INTO user (id, name, email, emailVerified, image, createdAt, updatedAt)
                     VALUES (?, ?, ?, 1, NULL, ?, ?)",
                    &[
                        SqlVal::from(LOCAL_PREVIEW_USER_ID),
                        SqlVal::from(LOCAL_PREVIEW_NAME),
                        SqlVal::from(LOCAL_PREVIEW_EMAIL),
                        SqlVal::from(now.as_str()),
                        SqlVal::from(now.as_str()),
                    ],
                )
                .await
            {
                return AppResponse::error(500, e);
            }
            (
                LOCAL_PREVIEW_USER_ID.to_owned(),
                LOCAL_PREVIEW_NAME.to_owned(),
                LOCAL_PREVIEW_EMAIL.to_owned(),
            )
        }
        Err(e) => return AppResponse::error(500, e),
    };

    if user_id.is_empty() {
        return AppResponse::error(500, "Could not resolve local preview user");
    }
    if let Err(e) = ensure_athlete_profile(rt, &user_id, &name, true).await {
        return AppResponse::error(500, e);
    }
    if let Err(e) = adopt_default_owner_rows(rt, &user_id).await {
        return AppResponse::error(500, e);
    }

    let session_id = paincave_core::crypto::generate_uuid_v4();
    let session_token = paincave_core::crypto::generate_secure_token_hex(24);
    let expires_at = format_iso_utc(rt.now_utc() + chrono::Duration::seconds(SESSION_TTL_SECS));
    if let Err(e) = rt
        .db_run(
            "INSERT INTO session (id, expiresAt, token, createdAt, updatedAt, userId)
             VALUES (?, ?, ?, ?, ?, ?)",
            &[
                SqlVal::from(session_id),
                SqlVal::from(expires_at),
                SqlVal::from(session_token.as_str()),
                SqlVal::from(now.as_str()),
                SqlVal::from(now.as_str()),
                SqlVal::from(user_id.as_str()),
            ],
        )
        .await
    {
        return AppResponse::error(500, e);
    }

    let signed_cookie_val = pct_encode(&sign_session_cookie_value(&session_token, &secret));
    let is_https = is_https_request(rt, req);
    let cookie_name = if is_https {
        SESSION_COOKIE_HTTPS
    } else {
        SESSION_COOKIE_HTTP
    };
    let secure_attr = if is_https { "; Secure" } else { "" };
    let set_cookie = format!(
        "{cookie_name}={signed_cookie_val}; Path=/; HttpOnly; SameSite=Lax; Max-Age={SESSION_TTL_SECS}{secure_attr}"
    );

    AppResponse::json(
        200,
        &json!({
            "ok": true,
            "authenticated": true,
            "user": {
                "id": user_id,
                "name": name,
                "email": email,
            },
        }),
    )
    .append_header("Set-Cookie", set_cookie)
}

async fn handle_get_session(rt: &dyn Runtime, req: &AppRequest) -> AppResponse {
    if resolve_auth_secret(rt).is_none() {
        return AppResponse::error(503, "Authentication secret is not configured");
    }
    match get_better_auth_session_user(rt, req).await {
        Ok(Some((user, _))) => AppResponse::json(
            200,
            &json!({
                "session": { "userId": user.id },
                "user": user,
            }),
        ),
        Ok(None) => AppResponse::json(200, &Value::Null),
        Err(_) => AppResponse::error(500, "Failed to verify session"),
    }
}

async fn handle_logout(rt: &dyn Runtime, req: &AppRequest) -> AppResponse {
    if let Some(secret) = resolve_auth_secret(rt) {
        for cookie_name in [SESSION_COOKIE_HTTPS, SESSION_COOKIE_HTTP] {
            if let Some(val) = req.cookie(cookie_name)
                && let Some(token) = verify_session_cookie_value(&val, &secret)
            {
                let _ = rt
                    .db_run(
                        "DELETE FROM session WHERE token = ?",
                        &[SqlVal::from(token)],
                    )
                    .await;
            }
        }
    }
    let is_https = is_https_request(rt, req);
    AppResponse::json(200, &json!({ "ok": true, "success": true }))
        .append_header(
            "Set-Cookie",
            clear_cookie_header(SESSION_COOKIE_HTTPS, true),
        )
        .append_header(
            "Set-Cookie",
            clear_cookie_header(SESSION_COOKIE_HTTP, is_https),
        )
        .append_header(
            "Set-Cookie",
            clear_cookie_header(LEGACY_SESSION_COOKIE, is_https),
        )
}

async fn handle_social_signin(rt: &dyn Runtime, req: &AppRequest) -> AppResponse {
    if resolve_auth_secret(rt).is_none() {
        return AppResponse::error(503, "Authentication secret is not configured");
    }
    let body: SocialSignInBody = match req.json() {
        Ok(b) => b,
        Err(msg) => return AppResponse::error(400, msg),
    };
    if !body.provider.eq_ignore_ascii_case("google") {
        return AppResponse::error(400, "Only Google OAuth is supported");
    }
    let Some(client_id) = env_non_empty(rt, "GOOGLE_CLIENT_ID") else {
        return AppResponse::error(503, "Google OAuth client is not configured");
    };
    if env_non_empty(rt, "GOOGLE_CLIENT_SECRET").is_none() {
        return AppResponse::error(503, "Google OAuth secret is not configured");
    }

    let base_url = match resolve_public_origin(rt, req) {
        Ok(u) => u,
        Err(msg) => return AppResponse::error(500, msg),
    };
    let redirect_uri = format!("{base_url}/api/auth/callback/google");
    let state = paincave_core::crypto::generate_secure_token_hex(16);
    let code_verifier = paincave_core::crypto::generate_secure_token_hex(32);
    let challenge = paincave_core::crypto::sha256_base64url(code_verifier.as_bytes());
    let callback_url = sanitize_relative_redirect(body.callback_url.as_deref());
    let error_callback_url = sanitize_relative_redirect(body.error_callback_url.as_deref());

    let payload = OAuthVerificationPayload {
        callback_url,
        error_callback_url,
        code_verifier,
    };
    let payload_json = serde_json::to_string(&payload).unwrap_or_default();
    let now = rt.now_utc();
    let expires_at = now + chrono::Duration::seconds(OAUTH_STATE_TTL_SECS);
    let verif_id = paincave_core::crypto::generate_uuid_v4();
    let ident = format!("google-oauth-state:{state}");

    if let Err(e) = rt
        .db_run(
            "INSERT INTO verification (id, identifier, value, expiresAt, createdAt, updatedAt)
             VALUES (?, ?, ?, ?, ?, ?)",
            &[
                SqlVal::from(verif_id),
                SqlVal::from(ident),
                SqlVal::from(payload_json),
                SqlVal::from(format_iso_utc(expires_at)),
                SqlVal::from(format_iso_utc(now)),
                SqlVal::from(format_iso_utc(now)),
            ],
        )
        .await
    {
        return AppResponse::error(500, e);
    }

    let auth_url = format!(
        "{GOOGLE_AUTH_URL}?client_id={}&redirect_uri={}&response_type=code&scope={}&state={}&code_challenge={}&code_challenge_method=S256&prompt=select_account",
        pct_encode(&client_id),
        pct_encode(&redirect_uri),
        pct_encode("openid email profile"),
        pct_encode(&state),
        pct_encode(&challenge),
    );

    let is_https = is_https_request(rt, req);
    let state_cookie_name = if is_https {
        GOOGLE_STATE_COOKIE_HTTPS
    } else {
        GOOGLE_STATE_COOKIE_HTTP
    };
    let secure_attr = if is_https { "; Secure" } else { "" };
    let state_cookie = format!(
        "{state_cookie_name}={}; Path=/api/auth/callback/google; HttpOnly; SameSite=Lax; Max-Age={OAUTH_STATE_TTL_SECS}{secure_attr}",
        pct_encode(&state),
    );

    AppResponse::json(200, &json!({ "url": auth_url, "redirect": true }))
        .append_header("Set-Cookie", state_cookie)
}

fn with_cleared_google_state_cookie(
    resp: AppResponse,
    rt: &dyn Runtime,
    req: &AppRequest,
) -> AppResponse {
    let is_https = is_https_request(rt, req);
    resp.append_header(
        "Set-Cookie",
        clear_cookie_header(GOOGLE_STATE_COOKIE_HTTPS, true),
    )
    .append_header(
        "Set-Cookie",
        clear_cookie_header(GOOGLE_STATE_COOKIE_HTTP, is_https),
    )
}

async fn handle_google_callback(rt: &dyn Runtime, req: &AppRequest) -> AppResponse {
    let Some(secret) = resolve_auth_secret(rt) else {
        return with_cleared_google_state_cookie(
            AppResponse::error(503, "Authentication secret is not configured"),
            rt,
            req,
        );
    };
    let Some(client_id) = env_non_empty(rt, "GOOGLE_CLIENT_ID") else {
        return with_cleared_google_state_cookie(
            AppResponse::error(503, "Google OAuth is not configured"),
            rt,
            req,
        );
    };
    let Some(client_secret) = env_non_empty(rt, "GOOGLE_CLIENT_SECRET") else {
        return with_cleared_google_state_cookie(
            AppResponse::error(503, "Google OAuth is not configured"),
            rt,
            req,
        );
    };

    let state = req.query_param("state").unwrap_or_default();
    let code = req.query_param("code").unwrap_or_default();
    let oauth_err = req.query_param("error");

    if state.is_empty() {
        return with_cleared_google_state_cookie(
            AppResponse::error(400, "Missing OAuth state"),
            rt,
            req,
        );
    }

    let is_https = is_https_request(rt, req);
    let cookie_state = if is_https {
        req.cookie(GOOGLE_STATE_COOKIE_HTTPS)
    } else {
        req.cookie(GOOGLE_STATE_COOKIE_HTTP)
            .or_else(|| req.cookie(GOOGLE_STATE_COOKIE_HTTPS))
    }
    .map(|v| pct_decode(&v))
    .unwrap_or_default();
    if !timing_safe_compare(&cookie_state, &state) {
        return with_cleared_google_state_cookie(
            AppResponse::error(400, "Missing or mismatched OAuth state cookie"),
            rt,
            req,
        );
    }

    let ident = format!("google-oauth-state:{state}");
    let row = match rt
        .db_first(
            "SELECT id, value, expiresAt FROM verification WHERE identifier = ?",
            &[SqlVal::from(ident.as_str())],
        )
        .await
    {
        Ok(Some(r)) => r,
        Ok(None) => {
            return with_cleared_google_state_cookie(
                AppResponse::error(400, "Invalid or expired OAuth state"),
                rt,
                req,
            );
        }
        Err(e) => return with_cleared_google_state_cookie(AppResponse::error(500, e), rt, req),
    };
    let verif_id = row_str(&row, "id");
    let deleted = rt
        .db_run(
            "DELETE FROM verification WHERE id = ?",
            &[SqlVal::from(verif_id)],
        )
        .await;
    if !matches!(deleted, Ok(meta) if meta.changes == 1) {
        return with_cleared_google_state_cookie(
            AppResponse::error(400, "Invalid or already consumed OAuth state"),
            rt,
            req,
        );
    }

    let expires_at = row_str(&row, "expiresAt");
    let not_expired = parse_flexible_utc(&expires_at)
        .map(|exp| exp > rt.now_utc())
        .unwrap_or(false);
    if !not_expired {
        return with_cleared_google_state_cookie(
            AppResponse::error(400, "OAuth state expired"),
            rt,
            req,
        );
    }

    let payload: OAuthVerificationPayload = match serde_json::from_str(&row_str(&row, "value")) {
        Ok(p) => p,
        Err(_) => {
            return with_cleared_google_state_cookie(
                AppResponse::error(400, "Corrupt OAuth verification state"),
                rt,
                req,
            );
        }
    };

    if let Some(err_code) = oauth_err {
        return with_cleared_google_state_cookie(
            AppResponse::redirect(append_error_query(&payload.error_callback_url, &err_code)),
            rt,
            req,
        );
    }
    if code.is_empty() {
        return with_cleared_google_state_cookie(
            AppResponse::redirect(append_error_query(
                &payload.error_callback_url,
                "missing_code",
            )),
            rt,
            req,
        );
    }

    let base_url = match resolve_public_origin(rt, req) {
        Ok(u) => u,
        Err(msg) => return with_cleared_google_state_cookie(AppResponse::error(500, msg), rt, req),
    };
    let redirect_uri = format!("{base_url}/api/auth/callback/google");

    let form_body = format!(
        "code={}&client_id={}&client_secret={}&redirect_uri={}&grant_type=authorization_code&code_verifier={}",
        pct_encode(&code),
        pct_encode(&client_id),
        pct_encode(&client_secret),
        pct_encode(&redirect_uri),
        pct_encode(&payload.code_verifier),
    );
    let token_resp = match rt
        .http_fetch(HttpRequestOut {
            method: HttpMethod::Post,
            url: GOOGLE_TOKEN_URL.to_owned(),
            headers: vec![(
                "Content-Type".to_owned(),
                "application/x-www-form-urlencoded".to_owned(),
            )],
            body: Some(form_body.into_bytes()),
        })
        .await
    {
        Ok(r) if r.is_ok() => r,
        _ => {
            return with_cleared_google_state_cookie(
                AppResponse::redirect(append_error_query(
                    &payload.error_callback_url,
                    "oauth_token_exchange_failed",
                )),
                rt,
                req,
            );
        }
    };

    #[derive(Deserialize)]
    struct GoogleTokenJson {
        access_token: String,
        #[allow(dead_code)]
        refresh_token: Option<String>,
        #[allow(dead_code)]
        id_token: Option<String>,
        scope: Option<String>,
    }
    #[derive(Deserialize)]
    struct GoogleUserInfo {
        sub: String,
        email: String,
        email_verified: Option<bool>,
        name: Option<String>,
        picture: Option<String>,
    }

    let token_json: GoogleTokenJson = match token_resp.json() {
        Ok(t) => t,
        Err(_) => {
            return with_cleared_google_state_cookie(
                AppResponse::redirect(append_error_query(
                    &payload.error_callback_url,
                    "invalid_token_response",
                )),
                rt,
                req,
            );
        }
    };

    let userinfo_resp = match rt
        .http_fetch(HttpRequestOut {
            method: HttpMethod::Get,
            url: GOOGLE_USERINFO_URL.to_owned(),
            headers: vec![(
                "Authorization".to_owned(),
                format!("Bearer {}", token_json.access_token),
            )],
            body: None,
        })
        .await
    {
        Ok(r) if r.is_ok() => r,
        _ => {
            return with_cleared_google_state_cookie(
                AppResponse::redirect(append_error_query(
                    &payload.error_callback_url,
                    "userinfo_failed",
                )),
                rt,
                req,
            );
        }
    };
    let info: GoogleUserInfo = match userinfo_resp.json() {
        Ok(u) => u,
        Err(_) => {
            return with_cleared_google_state_cookie(
                AppResponse::redirect(append_error_query(
                    &payload.error_callback_url,
                    "invalid_userinfo",
                )),
                rt,
                req,
            );
        }
    };
    if info.email_verified != Some(true) {
        return with_cleared_google_state_cookie(
            AppResponse::redirect(append_error_query(
                &payload.error_callback_url,
                "email_not_verified",
            )),
            rt,
            req,
        );
    }

    let norm_email = info.email.trim().to_ascii_lowercase();
    let allowed = parse_allowed_user_emails(rt);
    if !allowed.is_empty() && !allowed.iter().any(|a| a == &norm_email) {
        return with_cleared_google_state_cookie(
            AppResponse::redirect(append_error_query(
                &payload.error_callback_url,
                "access_denied",
            )),
            rt,
            req,
        );
    }

    let existing = rt
        .db_first(
            "SELECT id, email, name, image FROM user WHERE lower(email) = ?",
            &[SqlVal::from(norm_email.as_str())],
        )
        .await
        .ok()
        .flatten();

    let now_str = now_iso_utc(rt);
    let user = if let Some(u) = existing {
        let uid = row_str(&u, "id");
        let name = info
            .name
            .as_deref()
            .unwrap_or(&row_str(&u, "name"))
            .to_owned();
        let img = info.picture.or_else(|| row_opt_str(&u, "image"));
        let _ = rt
            .db_run(
                "UPDATE user SET name = ?, image = ?, updatedAt = ? WHERE id = ?",
                &[
                    SqlVal::from(name.as_str()),
                    SqlVal::from(img.as_deref()),
                    SqlVal::from(now_str.as_str()),
                    SqlVal::from(uid.as_str()),
                ],
            )
            .await;
        SessionUser {
            id: uid,
            email: norm_email.clone(),
            name,
            image: img,
        }
    } else {
        match create_user_with_hooks(
            rt,
            &norm_email,
            info.name.as_deref().unwrap_or(""),
            info.picture.as_deref(),
        )
        .await
        {
            Ok(u) => u,
            Err(err) => {
                return with_cleared_google_state_cookie(
                    AppResponse::redirect(append_error_query(
                        &payload.error_callback_url,
                        err.message(),
                    )),
                    rt,
                    req,
                );
            }
        }
    };

    // Link / update Google OAuth account row (do not persist unused Google tokens)
    let _ = rt
        .db_run(
            "DELETE FROM account WHERE userId = ? AND providerId = 'google'",
            &[SqlVal::from(user.id.as_str())],
        )
        .await;
    let account_id = paincave_core::crypto::generate_uuid_v4();
    let _ = rt
        .db_run(
            "INSERT INTO account
               (id, accountId, providerId, userId, accessToken, refreshToken, idToken, scope, createdAt, updatedAt)
             VALUES (?, ?, 'google', ?, NULL, NULL, NULL, ?, ?, ?)",
            &[
                SqlVal::from(account_id),
                SqlVal::from(info.sub),
                SqlVal::from(user.id.as_str()),
                SqlVal::from(token_json.scope),
                SqlVal::from(now_str.as_str()),
                SqlVal::from(now_str.as_str()),
            ],
        )
        .await;

    // Issue Better Auth session
    let session_id = paincave_core::crypto::generate_uuid_v4();
    let session_token = paincave_core::crypto::generate_secure_token_hex(24);
    let expires_at = format_iso_utc(rt.now_utc() + chrono::Duration::seconds(SESSION_TTL_SECS));
    if let Err(e) = rt
        .db_run(
            "INSERT INTO session (id, expiresAt, token, createdAt, updatedAt, userId)
             VALUES (?, ?, ?, ?, ?, ?)",
            &[
                SqlVal::from(session_id),
                SqlVal::from(expires_at),
                SqlVal::from(session_token.as_str()),
                SqlVal::from(now_str.as_str()),
                SqlVal::from(now_str),
                SqlVal::from(user.id),
            ],
        )
        .await
    {
        return with_cleared_google_state_cookie(AppResponse::error(500, e), rt, req);
    }

    let signed_cookie_val = pct_encode(&sign_session_cookie_value(&session_token, &secret));
    let cookie_name = if is_https {
        SESSION_COOKIE_HTTPS
    } else {
        SESSION_COOKIE_HTTP
    };
    let secure_attr = if is_https { "; Secure" } else { "" };
    let set_cookie = format!(
        "{cookie_name}={signed_cookie_val}; Path=/; HttpOnly; SameSite=Lax; Max-Age={SESSION_TTL_SECS}{secure_attr}"
    );

    with_cleared_google_state_cookie(
        AppResponse::redirect(payload.callback_url).append_header("Set-Cookie", set_cookie),
        rt,
        req,
    )
}

async fn handle_list_tokens(rt: &dyn Runtime, req: &AppRequest) -> AppResponse {
    let auth = match require_ui_auth(rt, req).await {
        Ok(a) => a,
        Err(resp) => return resp,
    };
    match rt
        .db_all(
            "SELECT token_hash, label, scope, last_used_at, created_at
             FROM user_device_tokens
             WHERE user_id = ?
             ORDER BY created_at DESC",
            &[SqlVal::from(auth.user_id)],
        )
        .await
    {
        Ok(rows) => AppResponse::json(200, &json!({ "tokens": rows })),
        Err(e) => AppResponse::error(500, e),
    }
}

async fn handle_create_token(rt: &dyn Runtime, req: &AppRequest) -> AppResponse {
    let auth = match require_ui_auth(rt, req).await {
        Ok(a) => a,
        Err(resp) => return resp,
    };
    let body: CreateTokenBody = match req.json() {
        Ok(b) => b,
        Err(msg) => return AppResponse::error(400, msg),
    };
    let label = body.label.trim();
    if label.is_empty() || label.len() > 80 {
        return AppResponse::error(400, "Token label must be 1..80 characters");
    }
    if !matches!(body.scope.as_str(), "bridge" | "importer" | "mcp") {
        return AppResponse::error(400, "Scope must be bridge, importer, or mcp");
    }

    let raw_token = format!(
        "pc_{}_{}",
        body.scope,
        paincave_core::crypto::generate_secure_token_hex(24)
    );
    let token_hash = paincave_core::crypto::sha256_hex(raw_token.as_bytes());
    let now = now_iso_utc(rt);

    match rt
        .db_run(
            "INSERT INTO user_device_tokens (token_hash, user_id, label, scope, created_at)
             VALUES (?, ?, ?, ?, ?)",
            &[
                SqlVal::from(token_hash.as_str()),
                SqlVal::from(auth.user_id),
                SqlVal::from(label),
                SqlVal::from(body.scope.as_str()),
                SqlVal::from(now),
            ],
        )
        .await
    {
        Ok(_) => AppResponse::json(
            201,
            &json!({
                "token": raw_token,
                "token_hash": token_hash,
                "label": label,
                "scope": body.scope,
            }),
        ),
        Err(e) => AppResponse::error(500, e),
    }
}

async fn handle_delete_token(rt: &dyn Runtime, req: &AppRequest, hash: &str) -> AppResponse {
    let auth = match require_ui_auth(rt, req).await {
        Ok(a) => a,
        Err(resp) => return resp,
    };
    if hash.trim().is_empty() {
        return AppResponse::error(400, "Token hash is required");
    }
    match rt
        .db_run(
            "DELETE FROM user_device_tokens WHERE token_hash = ? AND user_id = ?",
            &[SqlVal::from(hash), SqlVal::from(auth.user_id)],
        )
        .await
    {
        Ok(meta) if meta.changes > 0 => AppResponse::json(200, &json!({ "ok": true })),
        Ok(_) => AppResponse::error(404, "Token not found"),
        Err(e) => AppResponse::error(500, e),
    }
}

fn sanitize_relative_redirect(raw: Option<&str>) -> String {
    match raw {
        Some(s)
            if s.starts_with('/')
                && !s.starts_with("//")
                && !s.contains('\\')
                && !s.bytes().any(|b| b < 0x20 || b == 0x7f) =>
        {
            s.to_owned()
        }
        _ => "/".to_owned(),
    }
}

fn append_error_query(target: &str, err_code: &str) -> String {
    let (before_hash, hash_opt) = match target.split_once('#') {
        Some((before, frag)) => (before, Some(frag)),
        None => (target, None),
    };
    let sep = if before_hash.contains('?') { '&' } else { '?' };
    match hash_opt {
        Some(frag) => format!("{before_hash}{sep}error={}#{frag}", pct_encode(err_code)),
        None => format!("{before_hash}{sep}error={}", pct_encode(err_code)),
    }
}

/// True when the request arrived over HTTPS (taking `PUBLIC_APP_URL` into account).
pub fn is_https_request(rt: &dyn Runtime, req: &AppRequest) -> bool {
    if let Ok(origin) = resolve_public_origin(rt, req) {
        return origin.starts_with("https://");
    }
    req.url.starts_with("https://")
}

/// Build an expiring `Set-Cookie` header value clearing `name`.
pub fn clear_cookie_header(name: &str, secure: bool) -> String {
    let sec = if secure { "; Secure" } else { "" };
    format!("{name}=; Path=/; HttpOnly; SameSite=Lax; Max-Age=0{sec}")
}

#[cfg(test)]
mod tests {
    use super::{append_error_query, sanitize_relative_redirect};

    #[test]
    fn sanitize_relative_redirect_blocks_open_redirects_and_control_chars() {
        assert_eq!(sanitize_relative_redirect(Some("/settings")), "/settings");
        assert_eq!(sanitize_relative_redirect(Some("//evil.com")), "/");
        assert_eq!(sanitize_relative_redirect(Some("/\\evil.com")), "/");
        assert_eq!(sanitize_relative_redirect(Some("https://evil.com")), "/");
        assert_eq!(
            sanitize_relative_redirect(Some("/ok\r\nSet-Cookie: a=1")),
            "/"
        );
        assert_eq!(sanitize_relative_redirect(None), "/");
    }

    #[test]
    fn append_error_query_preserves_fragments_and_existing_params() {
        assert_eq!(
            append_error_query("/", "access_denied"),
            "/?error=access_denied"
        );
        assert_eq!(
            append_error_query("/#settings", "access_denied"),
            "/?error=access_denied#settings"
        );
        assert_eq!(
            append_error_query("/oauth/authorize?client_id=1", "missing_code"),
            "/oauth/authorize?client_id=1&error=missing_code"
        );
        assert_eq!(
            append_error_query("/oauth/authorize?client_id=1#top", "invalid_userinfo"),
            "/oauth/authorize?client_id=1&error=invalid_userinfo#top"
        );
    }
}
</file>

<file path="crates/paincave-core/src/fit/reader.rs">
use std::collections::{BTreeMap, HashMap};

use chrono::{DateTime, SecondsFormat, Utc};
use serde::{Deserialize, Serialize};

use crate::physiology::{js_round, to_fixed_dp};
use crate::protocol::TelemetrySample;

const FIT_EPOCH_UNIX_S: i64 = 631_065_600; // 1989-12-31T00:00:00Z
const MAX_FIT_BYTES: usize = 16 * 1024 * 1024;
const MAX_FIT_RECORDS: usize = 100_000;
const MAX_FIT_LAPS: usize = 2_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NormalizedFitSport {
    Cycling,
    Running,
    Strength,
    Mobility,
    Other,
}

impl NormalizedFitSport {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Cycling => "cycling",
            Self::Running => "running",
            Self::Strength => "strength",
            Self::Mobility => "mobility",
            Self::Other => "other",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ParsedFitLap {
    pub lap_index: usize,
    pub start_time_iso: Option<String>,
    pub duration_s: u32,
    pub elapsed_s: u32,
    pub distance_m: Option<f64>,
    pub avg_speed_mps: Option<f64>,
    pub avg_pace_s_per_km: Option<f64>,
    pub avg_power: Option<u16>,
    pub avg_hr: Option<u16>,
    pub max_hr: Option<u16>,
    pub avg_cadence: Option<u16>,
    pub elevation_gain_m: Option<f64>,
    pub elevation_loss_m: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ParsedFitRide {
    pub start_time_iso: Option<String>,
    pub sport: NormalizedFitSport,
    pub sport_code: Option<u8>,
    pub sub_sport: Option<u8>,
    pub sub_sport_name: Option<String>,
    pub has_gps: bool,
    pub total_distance_m: Option<f64>,
    pub total_ascent_m: Option<f64>,
    pub total_descent_m: Option<f64>,
    pub total_timer_time_s: Option<u32>,
    pub total_elapsed_time_s: Option<u32>,
    pub laps: Vec<ParsedFitLap>,
    pub samples: Vec<TelemetrySample>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DownsampledPoint {
    pub t_s: u32,
    pub watts: Option<u16>,
    pub hr_bpm: Option<u16>,
    pub cadence_rpm: Option<u16>,
    pub speed_kph: Option<f64>,
    pub lat_deg: Option<f64>,
    pub lon_deg: Option<f64>,
    pub elevation_m: Option<f64>,
}

#[derive(Debug, Clone)]
struct FitFieldDef {
    field_num: u8,
    size: u8,
    _base_type: u8,
}

#[derive(Debug, Clone)]
struct FitLocalDef {
    little_endian: bool,
    global_msg_num: u16,
    fields: Vec<FitFieldDef>,
    dev_bytes: usize,
}

struct RawRecord {
    ts: Option<u32>,
    watts: Option<u16>,
    hr: Option<u8>,
    cadence: Option<u8>,
    speed_kph: Option<f64>,
    distance_m: Option<f64>,
    lat_deg: Option<f64>,
    lon_deg: Option<f64>,
    elevation_m: Option<f64>,
}

pub fn map_fit_sport_code(
    sport_code: Option<u8>,
    sub_sport_code: Option<u8>,
) -> NormalizedFitSport {
    match sport_code {
        Some(1) | Some(11) => NormalizedFitSport::Running,
        Some(2) => NormalizedFitSport::Cycling,
        Some(10) | Some(4) => match sub_sport_code {
            Some(43..=45) => NormalizedFitSport::Mobility,
            _ => NormalizedFitSport::Strength,
        },
        None => NormalizedFitSport::Cycling,
        Some(_) => NormalizedFitSport::Other,
    }
}

pub fn map_fit_sub_sport_name(sub_sport: Option<u8>) -> Option<&'static str> {
    match sub_sport {
        Some(0) => Some("generic"),
        Some(1) => Some("treadmill"),
        Some(2) => Some("street"),
        Some(3) => Some("trail"),
        Some(4) => Some("track"),
        Some(5) => Some("spin"),
        Some(6) => Some("indoor_cycling"),
        Some(7) => Some("road"),
        Some(8) => Some("mountain"),
        Some(9) => Some("downhill"),
        Some(10) => Some("cyclocross"),
        Some(11) => Some("handcycling"),
        Some(12) => Some("track_cycling"),
        Some(13) => Some("gravel"),
        Some(14) => Some("e_bike"),
        Some(16) => Some("gravel"),
        Some(20) => Some("strength_training"),
        Some(26) => Some("indoor_cardio"),
        Some(27) => Some("hiit"),
        Some(28) => Some("rowing"),
        Some(29) => Some("elliptical"),
        Some(30) => Some("stair_climber"),
        Some(31) => Some("skiing"),
        Some(32) => Some("snowboarding"),
        Some(33) => Some("cross_country_skiing"),
        Some(34) => Some("stand_up_paddleboarding"),
        Some(35) => Some("kayaking"),
        Some(36) => Some("surfing"),
        Some(37) => Some("wind_kitesurfing"),
        Some(38) => Some("swim"),
        Some(39) => Some("open_water"),
        Some(40) => Some("pool"),
        Some(41) => Some("walking"),
        Some(42) => Some("hiking"),
        Some(43..=45) => Some("mobility"),
        Some(58) => Some("virtual_activity"),
        _ => None,
    }
}

fn read_uint(bytes: &[u8], offset: usize, size: usize, little_endian: bool) -> Option<u32> {
    if offset.checked_add(size)? > bytes.len() {
        return None;
    }
    match size {
        1 => Some(u32::from(bytes[offset])),
        2 => {
            let b = [bytes[offset], bytes[offset + 1]];
            Some(u32::from(if little_endian {
                u16::from_le_bytes(b)
            } else {
                u16::from_be_bytes(b)
            }))
        }
        4 => {
            let b = [
                bytes[offset],
                bytes[offset + 1],
                bytes[offset + 2],
                bytes[offset + 3],
            ];
            Some(if little_endian {
                u32::from_le_bytes(b)
            } else {
                u32::from_be_bytes(b)
            })
        }
        _ => None,
    }
}

fn read_sint32(bytes: &[u8], offset: usize, little_endian: bool) -> Option<i32> {
    if offset.checked_add(4)? > bytes.len() {
        return None;
    }
    let b = [
        bytes[offset],
        bytes[offset + 1],
        bytes[offset + 2],
        bytes[offset + 3],
    ];
    Some(if little_endian {
        i32::from_le_bytes(b)
    } else {
        i32::from_be_bytes(b)
    })
}

fn fit_timestamp_to_iso(fit_ts: u32) -> String {
    let unix_s = FIT_EPOCH_UNIX_S + i64::from(fit_ts);
    DateTime::<Utc>::from_timestamp(unix_s, 0)
        .map(|dt| dt.to_rfc3339_opts(SecondsFormat::Millis, true))
        .unwrap_or_else(|| "1970-01-01T00:00:00.000Z".to_string())
}

/// Pure-Rust FIT v1/v2 decoder extracting multi-sport session metadata (msg 18),
/// lap splits (msg 19), and 1Hz telemetry records (msg 20).
pub fn parse_fit_records(fit_bytes: &[u8]) -> Result<ParsedFitRide, String> {
    if fit_bytes.len() > MAX_FIT_BYTES {
        return Err("FIT file exceeds maximum allowed size (16 MiB)".to_string());
    }
    if fit_bytes.len() < 14 {
        return Err("FIT file too short".to_string());
    }
    let header_size = usize::from(fit_bytes[0]);
    if header_size < 12 || header_size > fit_bytes.len() {
        return Err(format!("Invalid FIT header size: {header_size}"));
    }
    if &fit_bytes[8..12] != b".FIT" {
        return Err("Invalid FIT signature".to_string());
    }

    let data_size =
        u32::from_le_bytes([fit_bytes[4], fit_bytes[5], fit_bytes[6], fit_bytes[7]]) as usize;
    let data_end = fit_bytes.len().min(header_size.saturating_add(data_size));

    let mut local_defs: HashMap<u8, FitLocalDef> = HashMap::new();
    let mut raw_records: Vec<RawRecord> = Vec::new();
    let mut laps: Vec<ParsedFitLap> = Vec::new();

    let mut cursor = header_size;
    let mut last_timestamp = 0u32;
    let mut start_time_fit: Option<u32> = None;
    let mut sport_code: Option<u8> = None;
    let mut sub_sport: Option<u8> = None;
    let mut total_distance_m: Option<f64> = None;
    let mut total_ascent_m: Option<f64> = None;
    let mut total_descent_m: Option<f64> = None;
    let mut total_timer_time_s: Option<u32> = None;
    let mut total_elapsed_time_s: Option<u32> = None;
    let mut has_gps = false;

    while cursor < data_end {
        let header = fit_bytes[cursor];
        cursor += 1;

        let is_compressed_ts = (header & 0x80) != 0;
        let is_definition = !is_compressed_ts && (header & 0x40) != 0;

        if is_definition {
            let local_num = header & 0x0f;
            let has_dev_data = (header & 0x20) != 0;
            if cursor + 5 > data_end {
                break;
            }
            cursor += 1; // reserved
            let arch = fit_bytes[cursor];
            cursor += 1;
            let little_endian = arch == 0;
            let Some(global_msg_u32) = read_uint(fit_bytes, cursor, 2, little_endian) else {
                break;
            };
            let global_msg_num = global_msg_u32 as u16;
            cursor += 2;
            let num_fields = usize::from(fit_bytes[cursor]);
            cursor += 1;
            if cursor + num_fields * 3 > data_end {
                break;
            }
            let mut fields = Vec::with_capacity(num_fields);
            for _ in 0..num_fields {
                fields.push(FitFieldDef {
                    field_num: fit_bytes[cursor],
                    size: fit_bytes[cursor + 1],
                    _base_type: fit_bytes[cursor + 2],
                });
                cursor += 3;
            }
            let mut dev_bytes = 0usize;
            if has_dev_data {
                if cursor >= data_end {
                    break;
                }
                let num_dev = usize::from(fit_bytes[cursor]);
                cursor += 1;
                if cursor + num_dev * 3 > data_end {
                    break;
                }
                for _ in 0..num_dev {
                    dev_bytes += usize::from(fit_bytes[cursor + 1]);
                    cursor += 3;
                }
            }
            local_defs.insert(
                local_num,
                FitLocalDef {
                    little_endian,
                    global_msg_num,
                    fields,
                    dev_bytes,
                },
            );
            continue;
        }

        let local_num = if is_compressed_ts {
            (header >> 5) & 0x03
        } else {
            header & 0x0f
        };
        let Some(def) = local_defs.get(&local_num) else {
            break;
        };
        if def.fields.is_empty() && def.dev_bytes == 0 {
            return Err("Malformed FIT file: zero-length data record definition".to_string());
        }

        let compressed_ts = if is_compressed_ts {
            let time_offset = u32::from(header & 0x1f);
            let low5 = last_timestamp & 0x1f;
            let cts = if time_offset >= low5 {
                (last_timestamp & !0x1f) + time_offset
            } else {
                (last_timestamp & !0x1f).wrapping_add(0x20 + time_offset)
            };
            last_timestamp = cts;
            Some(cts)
        } else {
            None
        };

        let mut ts = compressed_ts;
        let mut watts: Option<u16> = None;
        let mut hr: Option<u8> = None;
        let mut cadence: Option<u8> = None;
        let mut speed_kph: Option<f64> = None;
        let mut distance_m: Option<f64> = None;
        let mut lat_deg: Option<f64> = None;
        let mut lon_deg: Option<f64> = None;
        let mut legacy_elevation_m: Option<f64> = None;
        let mut enhanced_elevation_m: Option<f64> = None;

        let mut lap_start_ts: Option<u32> = None;
        let mut lap_elapsed_s: Option<u32> = None;
        let mut lap_timer_s: Option<u32> = None;
        let mut lap_distance_m: Option<f64> = None;
        let mut lap_avg_speed_mps: Option<f64> = None;
        let mut lap_avg_hr: Option<u16> = None;
        let mut lap_max_hr: Option<u16> = None;
        let mut lap_avg_cadence: Option<u16> = None;
        let mut lap_avg_power: Option<u16> = None;
        let mut lap_ascent_m: Option<f64> = None;
        let mut lap_descent_m: Option<f64> = None;

        for f in &def.fields {
            let fsize = usize::from(f.size);
            if cursor + fsize > data_end {
                cursor = data_end;
                break;
            }
            let field_offset = cursor;
            let val_opt = read_uint(fit_bytes, field_offset, fsize, def.little_endian);
            cursor += fsize;
            let Some(val) = val_opt else {
                continue;
            };

            match def.global_msg_num {
                20 => match (f.field_num, fsize) {
                    (253, 4) if val != u32::MAX => {
                        ts = Some(val);
                        last_timestamp = val;
                    }
                    (0, 4) => {
                        if let Some(semi) = read_sint32(fit_bytes, field_offset, def.little_endian)
                            && semi != i32::MAX
                        {
                            lat_deg = Some((f64::from(semi) * 180.0) / 2_147_483_648.0);
                        }
                    }
                    (1, 4) => {
                        if let Some(semi) = read_sint32(fit_bytes, field_offset, def.little_endian)
                            && semi != i32::MAX
                        {
                            lon_deg = Some((f64::from(semi) * 180.0) / 2_147_483_648.0);
                        }
                    }
                    (2, 2) if val != 0xffff => {
                        legacy_elevation_m = Some(to_fixed_dp(f64::from(val) / 5.0 - 500.0, 1));
                    }
                    (78, 4) if val != u32::MAX => {
                        if let Some(raw) = read_sint32(fit_bytes, field_offset, def.little_endian)
                            && raw != i32::MAX
                        {
                            enhanced_elevation_m =
                                Some(to_fixed_dp(f64::from(raw) / 5.0 - 500.0, 1));
                        }
                    }
                    (3, 1) if val != 0xff => hr = Some(val as u8),
                    (4, 1) if val != 0xff => cadence = Some(val as u8),
                    (5, 4) if val != u32::MAX => {
                        distance_m = Some(to_fixed_dp(f64::from(val) / 100.0, 2));
                    }
                    (7, 2) if val != 0xffff => watts = Some(val as u16),
                    (6, 2) if val != 0xffff => {
                        speed_kph = Some(to_fixed_dp((f64::from(val) / 1000.0) * 3.6, 1));
                    }
                    (73, 4) if val != u32::MAX => {
                        speed_kph = Some(to_fixed_dp((f64::from(val) / 1000.0) * 3.6, 1));
                    }
                    _ => {}
                },
                19 => match (f.field_num, fsize) {
                    (2, 4) if val != u32::MAX => lap_start_ts = Some(val),
                    (7, 4) if val != u32::MAX => {
                        lap_elapsed_s = Some(js_round(f64::from(val) / 1000.0) as u32);
                    }
                    (8, 4) if val != u32::MAX => {
                        lap_timer_s = Some(js_round(f64::from(val) / 1000.0) as u32);
                    }
                    (9, 4) if val != u32::MAX => {
                        lap_distance_m = Some(to_fixed_dp(f64::from(val) / 100.0, 2));
                    }
                    (13, 2) if val != 0xffff => lap_avg_speed_mps = Some(f64::from(val) / 1000.0),
                    (110, 4) if val != u32::MAX => {
                        lap_avg_speed_mps = Some(f64::from(val) / 1000.0);
                    }
                    (15, 1) if val != 0xff => lap_avg_hr = Some(val as u16),
                    (16, 1) if val != 0xff => lap_max_hr = Some(val as u16),
                    (17, 1) if val != 0xff => lap_avg_cadence = Some(val as u16),
                    (19, 2) if val != 0xffff => lap_avg_power = Some(val as u16),
                    (21, 2) if val != 0xffff => lap_ascent_m = Some(f64::from(val)),
                    (22, 2) if val != 0xffff => lap_descent_m = Some(f64::from(val)),
                    _ => {}
                },
                18 => match (f.field_num, fsize) {
                    (2, 4) if val != u32::MAX && start_time_fit.is_none() => {
                        start_time_fit = Some(val);
                    }
                    (5, 1) if val != 0xff && sport_code.is_none() => {
                        sport_code = Some(val as u8);
                    }
                    (6, 1) if val != 0xff && sub_sport.is_none() => {
                        sub_sport = Some(val as u8);
                    }
                    (7, 4) if val != u32::MAX => {
                        total_elapsed_time_s = Some(js_round(f64::from(val) / 1000.0) as u32);
                    }
                    (8, 4) if val != u32::MAX => {
                        total_timer_time_s = Some(js_round(f64::from(val) / 1000.0) as u32);
                    }
                    (9, 4) if val != u32::MAX => {
                        total_distance_m = Some(to_fixed_dp(f64::from(val) / 100.0, 2));
                    }
                    (22, 2) if val != 0xffff => total_ascent_m = Some(f64::from(val)),
                    (23, 2) if val != 0xffff => total_descent_m = Some(f64::from(val)),
                    _ => {}
                },
                0 if f.field_num == 4
                    && fsize == 4
                    && val != u32::MAX
                    && start_time_fit.is_none() =>
                {
                    start_time_fit = Some(val);
                }
                _ => {}
            }
        }

        cursor = cursor.saturating_add(def.dev_bytes).min(data_end);

        if def.global_msg_num == 20 {
            if raw_records.len() >= MAX_FIT_RECORDS {
                return Err(format!(
                    "FIT record count exceeds maximum allowed ({MAX_FIT_RECORDS})"
                ));
            }
            if valid_gps_coords(lat_deg, lon_deg).is_some() {
                has_gps = true;
            }
            raw_records.push(RawRecord {
                ts,
                watts,
                hr,
                cadence,
                speed_kph,
                distance_m,
                lat_deg,
                lon_deg,
                elevation_m: enhanced_elevation_m.or(legacy_elevation_m),
            });
        } else if def.global_msg_num == 19 {
            if laps.len() >= MAX_FIT_LAPS {
                return Err(format!(
                    "FIT lap count exceeds maximum allowed ({MAX_FIT_LAPS})"
                ));
            }
            let duration_s = lap_timer_s.or(lap_elapsed_s).unwrap_or(0);
            let resolved_speed = lap_avg_speed_mps.or_else(|| match (lap_distance_m, duration_s) {
                (Some(d), dur) if dur > 0 => Some(d / f64::from(dur)),
                _ => None,
            });
            let pace = resolved_speed
                .filter(|&s| s > 0.2)
                .map(|s| to_fixed_dp(1000.0 / s, 1));
            laps.push(ParsedFitLap {
                lap_index: laps.len(),
                start_time_iso: lap_start_ts.map(fit_timestamp_to_iso),
                duration_s,
                elapsed_s: lap_elapsed_s.unwrap_or(duration_s),
                distance_m: lap_distance_m,
                avg_speed_mps: resolved_speed.map(|s| to_fixed_dp(s, 3)),
                avg_pace_s_per_km: pace,
                avg_power: lap_avg_power,
                avg_hr: lap_avg_hr,
                max_hr: lap_max_hr,
                avg_cadence: lap_avg_cadence,
                elevation_gain_m: lap_ascent_m,
                elevation_loss_m: lap_descent_m,
            });
        }
    }

    let first_ts = raw_records.iter().find_map(|r| r.ts).or(start_time_fit);
    let samples = raw_records
        .into_iter()
        .enumerate()
        .map(|(idx, r)| TelemetrySample {
            t_s: match (r.ts, first_ts) {
                (Some(t), Some(ft)) => t.saturating_sub(ft),
                _ => idx as u32,
            },
            watts: r.watts,
            hr_bpm: r.hr,
            cadence_rpm: r.cadence,
            speed_kph: r.speed_kph,
            target_watts: None,
            step_index: None,
            erg_bias_pct: None,
            synthetic_route: false,
            lat_deg: r.lat_deg,
            lon_deg: r.lon_deg,
            elevation_m: r.elevation_m,
            distance_m: r.distance_m,
            grade_pct: None,
        })
        .collect();

    let resolved_start = start_time_fit.or(first_ts);
    Ok(ParsedFitRide {
        start_time_iso: resolved_start.map(fit_timestamp_to_iso),
        sport: map_fit_sport_code(sport_code, sub_sport),
        sport_code,
        sub_sport,
        sub_sport_name: map_fit_sub_sport_name(sub_sport).map(str::to_string),
        has_gps,
        total_distance_m,
        total_ascent_m,
        total_descent_m,
        total_timer_time_s,
        total_elapsed_time_s,
        laps,
        samples,
    })
}

fn valid_gps_coords(lat_opt: Option<f64>, lon_opt: Option<f64>) -> Option<(f64, f64)> {
    let (Some(lat), Some(lon)) = (lat_opt, lon_opt) else {
        return None;
    };
    if !lat.is_finite()
        || !lon.is_finite()
        || !(-90.0..=90.0).contains(&lat)
        || !(-180.0..=180.0).contains(&lon)
        || (lat == 0.0 && lon == 0.0)
    {
        return None;
    }
    Some((lat, lon))
}

pub fn downsample_records(
    samples: &[TelemetrySample],
    bucket_seconds: u32,
) -> Vec<DownsampledPoint> {
    let bucket = bucket_seconds.max(1);
    if samples.is_empty() {
        return Vec::new();
    }
    if bucket == 1 {
        return samples
            .iter()
            .map(|s| {
                let coords = valid_gps_coords(s.lat_deg, s.lon_deg);
                DownsampledPoint {
                    t_s: s.t_s,
                    watts: s.watts,
                    hr_bpm: s.hr_bpm.map(u16::from),
                    cadence_rpm: s.cadence_rpm.map(u16::from),
                    speed_kph: s.speed_kph.filter(|v| v.is_finite() && *v >= 0.0),
                    lat_deg: coords.map(|(lat, _)| lat),
                    lon_deg: coords.map(|(_, lon)| lon),
                    elevation_m: s.elevation_m.filter(|e| e.is_finite()),
                }
            })
            .collect();
    }

    #[derive(Default)]
    struct BucketAccum {
        w_sum: f64,
        w_cnt: usize,
        h_sum: f64,
        h_cnt: usize,
        c_sum: f64,
        c_cnt: usize,
        spd_sum: f64,
        spd_cnt: usize,
        lat_deg: Option<f64>,
        lon_deg: Option<f64>,
        elevation_m: Option<f64>,
    }

    let mut buckets: BTreeMap<u32, BucketAccum> = BTreeMap::new();
    for s in samples {
        let key = (s.t_s / bucket) * bucket;
        let acc = buckets.entry(key).or_default();
        if let Some(w) = s.watts {
            acc.w_sum += f64::from(w);
            acc.w_cnt += 1;
        }
        if let Some(h) = s.hr_bpm {
            acc.h_sum += f64::from(h);
            acc.h_cnt += 1;
        }
        if let Some(c) = s.cadence_rpm {
            acc.c_sum += f64::from(c);
            acc.c_cnt += 1;
        }
        if let Some(spd) = s.speed_kph.filter(|v| v.is_finite() && *v >= 0.0) {
            acc.spd_sum += spd;
            acc.spd_cnt += 1;
        }
        if let Some((lat, lon)) = valid_gps_coords(s.lat_deg, s.lon_deg) {
            acc.lat_deg = Some(lat);
            acc.lon_deg = Some(lon);
        }
        if let Some(elevation) = s.elevation_m.filter(|e| e.is_finite()) {
            acc.elevation_m = Some(elevation);
        }
    }

    buckets
        .into_iter()
        .map(|(t_s, acc)| DownsampledPoint {
            t_s,
            watts: if acc.w_cnt > 0 {
                Some(js_round(acc.w_sum / (acc.w_cnt as f64)) as u16)
            } else {
                None
            },
            hr_bpm: if acc.h_cnt > 0 {
                Some(js_round(acc.h_sum / (acc.h_cnt as f64)) as u16)
            } else {
                None
            },
            cadence_rpm: if acc.c_cnt > 0 {
                Some(js_round(acc.c_sum / (acc.c_cnt as f64)) as u16)
            } else {
                None
            },
            speed_kph: if acc.spd_cnt > 0 {
                Some(to_fixed_dp(acc.spd_sum / (acc.spd_cnt as f64), 1))
            } else {
                None
            },
            lat_deg: acc.lat_deg,
            lon_deg: acc.lon_deg,
            elevation_m: acc.elevation_m,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn downsample_ignores_null_island_and_partial_gps_pairs() {
        let mk = |t_s: u32, lat_deg: Option<f64>, lon_deg: Option<f64>| TelemetrySample {
            t_s,
            watts: Some(200),
            hr_bpm: Some(140),
            cadence_rpm: Some(90),
            speed_kph: Some(30.0),
            target_watts: None,
            step_index: None,
            erg_bias_pct: None,
            synthetic_route: false,
            lat_deg,
            lon_deg,
            elevation_m: Some(100.0),
            distance_m: None,
            grade_pct: None,
        };
        let samples = vec![
            mk(0, Some(45.5), Some(-73.5)),
            mk(1, Some(0.0), Some(0.0)),
            mk(2, Some(45.6), None),
        ];
        let one_sec = downsample_records(&samples, 1);
        assert_eq!(one_sec[0].lat_deg, Some(45.5));
        assert_eq!(one_sec[1].lat_deg, None);
        assert_eq!(one_sec[2].lat_deg, None);

        let grouped = downsample_records(&samples, 5);
        assert_eq!(grouped.len(), 1);
        assert_eq!(grouped[0].lat_deg, Some(45.5));
        assert_eq!(grouped[0].lon_deg, Some(-73.5));
    }

    #[test]
    fn parse_fit_rejects_oversized_and_zero_byte_definition_and_ignores_null_island() {
        let oversized = vec![0u8; MAX_FIT_BYTES + 1];
        assert!(parse_fit_records(&oversized).is_err());

        // Minimal 14-byte FIT header + 0-field record definition + 1 data byte -> must not spin
        let mut zero_def = vec![
            14, 0x10, 0x00, 0x00, 7, 0, 0, 0, b'.', b'F', b'I', b'T', 0x00, 0x00, 0x40, 0x00, 0x00,
            20, 0x00, 0x00, 0x00,
        ];
        let zero_def_data_len = (zero_def.len() as u32 - 14).to_le_bytes();
        zero_def[4..8].copy_from_slice(&zero_def_data_len);
        assert!(parse_fit_records(&zero_def).is_err());

        // Valid definition for record msg 20 with (0,4) lat=0 and (1,4) lon=0 (null island)
        let mut null_island = vec![
            14, 0x10, 0x00, 0x00, 0, 0, 0, 0, b'.', b'F', b'I', b'T', 0x00, 0x00, 0x40, 0x00, 0x00,
            20, 0x00, 2, 0, 4, 0x85, 1, 4, 0x85, 0x00, 0, 0, 0, 0, 0, 0, 0, 0,
        ];
        let null_island_data_len = (null_island.len() as u32 - 14).to_le_bytes();
        null_island[4..8].copy_from_slice(&null_island_data_len);
        let parsed = match parse_fit_records(&null_island) {
            Ok(p) => p,
            Err(e) => panic!("null island record should parse: {e}"),
        };
        assert!(!parsed.has_gps);
    }
}
</file>

<file path="crates/paincave-worker/src/lib.rs">
//! PainCave Pure-Rust Cloudflare Worker crate.
//!
//! All domain routing, auth, MCP, and physiology handlers run cleanly across
//! both `wasm32-unknown-unknown` (via `cf_runtime`) and native `rusqlite` tests.

#![recursion_limit = "512"]

pub mod auth;
#[cfg(target_arch = "wasm32")]
pub mod cf_runtime;
pub mod mcp;
pub mod multipart;
pub mod routes;
pub mod runtime;
pub mod services;

use std::rc::Rc;

use serde_json::json;

use crate::auth::handle_auth_routes;
use crate::mcp::oauth::handle_mcp_oauth_routes;
use crate::mcp::protocol::handle_mcp_request;
use crate::routes::athlete::handle_athlete_routes;
use crate::routes::calendar::handle_calendar_routes;
use crate::routes::fitness::handle_fitness_routes;
use crate::routes::garmin::handle_garmin_routes;
use crate::routes::import::handle_import_routes;
use crate::routes::rides::handle_ride_routes;
use crate::routes::routes_api::handle_route_routes;
use crate::routes::strava::handle_strava_routes;
use crate::routes::workouts::handle_workout_routes;
use crate::runtime::{AppRequest, AppResponse, HttpMethod, Runtime, env_non_empty};

/// Returns true when the URL path belongs to the dynamic Worker API/MCP/OAuth surface
/// rather than Cloudflare Static Assets SPA fallback.
pub fn is_dynamic_worker_path(path: &str) -> bool {
    path.starts_with("/api/")
        || path == "/mcp"
        || path.starts_with("/mcp/")
        || path.starts_with("/oauth/")
        || path.starts_with("/.well-known/")
}

/// Route-scoped maximum request payload sizes enforced before parsing JSON or multipart bodies.
pub fn max_body_bytes_for_path(path: &str) -> usize {
    match path {
        "/api/rides" | "/api/import/batch" => 16 * 1024 * 1024,
        "/api/routes/gpx" => 6 * 1024 * 1024,
        _ => 512 * 1024,
    }
}

/// Pure-Rust root request dispatcher shared identically between `wasm32` Workers and native tests.
pub async fn handle_request(rt: Rc<dyn Runtime>, req: AppRequest) -> AppResponse {
    let request_id = paincave_core::crypto::generate_uuid_v4();
    let path = req.path();

    let mut resp = if req.method == HttpMethod::Other {
        AppResponse::error(405, "Method not allowed")
    } else if !matches!(req.method, HttpMethod::Get | HttpMethod::Head)
        && req.body.len() > max_body_bytes_for_path(&path)
    {
        AppResponse::error(413, "Payload too large")
    } else {
        route_inner(Rc::clone(&rt), &req, &path).await
    };

    if resp.status >= 500 {
        let err_detail: String = String::from_utf8_lossy(&resp.body)
            .chars()
            .take(500)
            .collect();
        rt.log_json(
            "error",
            "request error response",
            json!({
                "request_id": request_id,
                "method": req.method.as_str(),
                "path": path,
                "status": resp.status,
                "detail": err_detail,
            }),
        );
        if resp.status == 500 {
            resp = AppResponse::json(
                500,
                &json!({
                    "error": "Internal server error",
                    "request_id": request_id,
                }),
            );
        }
    }

    resp = apply_security_headers(resp, &path, req.method);
    if req.url.starts_with("https://") {
        resp = resp.set_header(
            "Strict-Transport-Security",
            "max-age=31536000; includeSubDomains",
        );
    }
    resp
}

async fn route_inner(rt: Rc<dyn Runtime>, req: &AppRequest, path: &str) -> AppResponse {
    if req.method == HttpMethod::Get && path == "/api/health" {
        let app_env =
            env_non_empty(rt.as_ref(), "APP_ENV").unwrap_or_else(|| "development".to_owned());
        let build_sha = env_non_empty(rt.as_ref(), "BUILD_SHA").unwrap_or_else(|| "dev".to_owned());
        return AppResponse::json(
            200,
            &json!({
                "ok": true,
                "service": "paincave-worker",
                "env": app_env,
                "build_sha": build_sha,
            }),
        );
    }

    if req.method == HttpMethod::Get && path == "/api/version" {
        let app_env =
            env_non_empty(rt.as_ref(), "APP_ENV").unwrap_or_else(|| "development".to_owned());
        let build_sha = env_non_empty(rt.as_ref(), "BUILD_SHA").unwrap_or_else(|| "dev".to_owned());
        return AppResponse::json(
            200,
            &json!({
                "build_sha": build_sha,
                "app_env": app_env,
            }),
        );
    }

    if path.starts_with("/api/auth/") {
        return handle_auth_routes(rt.as_ref(), req).await;
    }
    if path.starts_with("/api/athlete/") {
        return handle_athlete_routes(rt.as_ref(), req).await;
    }
    if path == "/api/workouts" || path.starts_with("/api/workouts/") {
        return handle_workout_routes(rt.as_ref(), req).await;
    }
    if path == "/api/calendar" || path.starts_with("/api/calendar/") {
        return handle_calendar_routes(rt.as_ref(), req).await;
    }
    if path == "/api/rides" || path.starts_with("/api/rides/") {
        return handle_ride_routes(rt, req).await;
    }
    if path.starts_with("/api/fitness/") {
        return handle_fitness_routes(rt.as_ref(), req).await;
    }
    if path == "/api/routes" || path.starts_with("/api/routes/") {
        return handle_route_routes(rt.as_ref(), req).await;
    }
    if path.starts_with("/api/strava/") {
        return handle_strava_routes(rt.as_ref(), req).await;
    }
    if path.starts_with("/api/garmin/") {
        return handle_garmin_routes(rt.as_ref(), req).await;
    }
    if path.starts_with("/api/import/") {
        return handle_import_routes(rt.as_ref(), req).await;
    }
    if path == "/mcp" {
        return handle_mcp_request(rt.as_ref(), req).await;
    }
    if let Some(oauth_resp) = handle_mcp_oauth_routes(rt.as_ref(), req).await {
        return oauth_resp;
    }

    if is_dynamic_worker_path(path) {
        return AppResponse::error(404, "Not found");
    }

    match rt.fetch_asset(req).await {
        Ok(r) => r,
        Err(e) => AppResponse::error(500, e),
    }
}

/// Apply standard security headers and strict no-store caching to API and OAuth endpoints.
pub fn apply_security_headers(
    mut resp: AppResponse,
    path: &str,
    _method: HttpMethod,
) -> AppResponse {
    resp = resp
        .set_header("X-Content-Type-Options", "nosniff")
        .set_header("X-Frame-Options", "DENY")
        .set_header("Referrer-Policy", "no-referrer");
    if path.starts_with("/api/")
        || path.starts_with("/oauth/")
        || path == "/mcp"
        || path.starts_with("/mcp/")
    {
        resp = resp.set_header("Cache-Control", "no-store");
    }
    resp
}
</file>

<file path="crates/paincave-worker/src/mcp/oauth.rs">
//! MCP OAuth 2.1 + PKCE S256 + Dynamic Client Registration endpoints.

use std::collections::HashMap;

use serde::Deserialize;
use serde_json::json;
use url::Url;

use crate::auth::{get_better_auth_session_user, resolve_auth_secret, timing_safe_compare};
use crate::runtime::{
    AppRequest, AppResponse, HttpMethod, Runtime, SqlVal, now_iso_utc, now_unix_s, pct_encode,
    resolve_public_origin, row_i64, row_opt_i64, row_str,
};

const MAX_REGISTERED_CLIENTS: i64 = 50;
const AUTH_CODE_TTL_SECS: i64 = 300;
const ACCESS_TOKEN_TTL_SECS: i64 = 3600;
const REFRESH_TOKEN_TTL_SECS: i64 = 30 * 24 * 3600;
const OAUTH_CONSENT_CSP: &str = "default-src 'none'; style-src 'unsafe-inline'; form-action 'self'; frame-ancestors 'none'; base-uri 'none'";

#[derive(Debug, Deserialize)]
struct DcrRequest {
    client_name: Option<String>,
    redirect_uris: Vec<String>,
    token_endpoint_auth_method: Option<String>,
}

/// Dispatch `/.well-known/*` and `/oauth/*` routes.
pub async fn handle_mcp_oauth_routes(rt: &dyn Runtime, req: &AppRequest) -> Option<AppResponse> {
    let path = req.path();
    let resp = match (req.method, path.as_str()) {
        (HttpMethod::Get, "/.well-known/oauth-protected-resource")
        | (HttpMethod::Get, "/.well-known/oauth-protected-resource/mcp") => {
            protected_resource_metadata(rt, req)
        }
        (HttpMethod::Get, "/.well-known/oauth-authorization-server") => {
            authorization_server_metadata(rt, req)
        }
        (HttpMethod::Post, "/oauth/register") => dynamic_client_register(rt, req).await,
        (HttpMethod::Get, "/oauth/authorize") => authorize_get(rt, req).await,
        (HttpMethod::Post, "/oauth/authorize") => authorize_post(rt, req).await,
        (HttpMethod::Post, "/oauth/token") => token_exchange(rt, req).await,
        _ => return None,
    };
    Some(resp)
}

fn protected_resource_metadata(rt: &dyn Runtime, req: &AppRequest) -> AppResponse {
    let origin = resolve_public_origin(rt, req).unwrap_or_else(|_| req.origin());
    AppResponse::json(
        200,
        &json!({
            "resource": format!("{origin}/mcp"),
            "authorization_servers": [origin],
            "bearer_methods_supported": ["header"],
            "scopes_supported": ["mcp:tools"],
        }),
    )
}

fn authorization_server_metadata(rt: &dyn Runtime, req: &AppRequest) -> AppResponse {
    let origin = resolve_public_origin(rt, req).unwrap_or_else(|_| req.origin());
    AppResponse::json(
        200,
        &json!({
            "issuer": origin,
            "authorization_endpoint": format!("{origin}/oauth/authorize"),
            "token_endpoint": format!("{origin}/oauth/token"),
            "registration_endpoint": format!("{origin}/oauth/register"),
            "response_types_supported": ["code"],
            "grant_types_supported": ["authorization_code", "refresh_token"],
            "code_challenge_methods_supported": ["S256"],
            "token_endpoint_auth_methods_supported": ["none"],
            "scopes_supported": ["mcp:tools"],
        }),
    )
}

fn is_allowed_redirect_uri(raw: &str) -> Result<(), String> {
    if raw.len() > 1024 {
        return Err("redirect_uri exceeds 1024 characters".to_owned());
    }
    let parsed = Url::parse(raw).map_err(|_| format!("Invalid redirect_uri: {raw}"))?;
    if parsed.fragment().is_some() {
        return Err("redirect_uri must not contain a fragment".to_owned());
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err("redirect_uri must not embed credentials".to_owned());
    }
    let scheme = parsed.scheme().to_ascii_lowercase();
    match scheme.as_str() {
        "https" => {
            if parsed.host_str().is_none() {
                return Err("https redirect_uri must include a host".to_owned());
            }
            Ok(())
        }
        "http" => {
            let host = parsed
                .host_str()
                .unwrap_or("")
                .trim_matches(['[', ']'])
                .to_ascii_lowercase();
            if matches!(host.as_str(), "localhost" | "127.0.0.1" | "::1") {
                Ok(())
            } else {
                Err("Non-HTTPS redirect_uri is restricted to loopback hosts".to_owned())
            }
        }
        "javascript" | "data" | "vbscript" | "file" | "blob" | "ftp" => {
            Err("Unsafe redirect_uri scheme".to_owned())
        }
        other => {
            // RFC 8252 private-use app scheme (e.g. com.example.app://callback)
            if other.contains('.') && !other.starts_with('.') && !other.ends_with('.') {
                Ok(())
            } else {
                Err(format!("Unsupported redirect_uri scheme: {other}"))
            }
        }
    }
}

async fn dynamic_client_register(rt: &dyn Runtime, req: &AppRequest) -> AppResponse {
    if resolve_auth_secret(rt).is_none() {
        return AppResponse::error(503, "Authentication secret is not configured");
    }
    let body: DcrRequest = match req.json() {
        Ok(b) => b,
        Err(e) => return AppResponse::error(400, e),
    };
    if body.redirect_uris.is_empty() || body.redirect_uris.len() > 10 {
        return AppResponse::error(400, "redirect_uris must contain 1..=10 entries");
    }
    for raw in &body.redirect_uris {
        if let Err(msg) = is_allowed_redirect_uri(raw) {
            return AppResponse::error(400, msg);
        }
    }
    if let Some(ref m) = body.token_endpoint_auth_method
        && m != "none"
    {
        return AppResponse::error(
            400,
            "Only public clients (token_endpoint_auth_method=none) are supported",
        );
    }

    // Cap table at MAX_REGISTERED_CLIENTS; prune only unused clients first.
    let mut cnt = rt
        .db_first("SELECT COUNT(*) AS cnt FROM mcp_oauth_clients", &[])
        .await
        .ok()
        .flatten()
        .map(|r| row_i64(&r, "cnt"))
        .unwrap_or(0);
    if cnt >= MAX_REGISTERED_CLIENTS {
        let _ = rt
            .db_run(
                "DELETE FROM mcp_oauth_clients
                 WHERE client_id IN (
                   SELECT c.client_id
                   FROM mcp_oauth_clients c
                   WHERE NOT EXISTS (
                     SELECT 1 FROM mcp_oauth_tokens t
                     WHERE t.client_id = c.client_id AND t.revoked = 0
                   )
                   ORDER BY c.created_at ASC
                   LIMIT 10
                 )",
                &[],
            )
            .await;
        cnt = rt
            .db_first("SELECT COUNT(*) AS cnt FROM mcp_oauth_clients", &[])
            .await
            .ok()
            .flatten()
            .map(|r| row_i64(&r, "cnt"))
            .unwrap_or(0);
        if cnt >= MAX_REGISTERED_CLIENTS {
            return AppResponse::error(429, "Maximum registered MCP OAuth clients reached");
        }
    }

    let client_id = format!("mcp_{}", paincave_core::crypto::generate_uuid_v4());
    let client_name: String = body
        .client_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("MCP Client")
        .chars()
        .take(120)
        .collect();
    let uris_json = serde_json::to_string(&body.redirect_uris).unwrap_or_else(|_| "[]".to_owned());
    let now = now_iso_utc(rt);

    if let Err(e) = rt
        .db_run(
            "INSERT INTO mcp_oauth_clients (client_id, client_name, redirect_uris_json, token_endpoint_auth_method, created_at)
             VALUES (?, ?, ?, 'none', ?)",
            &[
                SqlVal::from(client_id.as_str()),
                SqlVal::from(client_name.as_str()),
                SqlVal::from(uris_json),
                SqlVal::from(now),
            ],
        )
        .await
    {
        return AppResponse::error(500, e);
    }

    AppResponse::json(
        201,
        &json!({
            "client_id": client_id,
            "client_name": client_name,
            "redirect_uris": body.redirect_uris,
            "token_endpoint_auth_method": "none",
            "grant_types": ["authorization_code", "refresh_token"],
            "response_types": ["code"],
        }),
    )
}

async fn validate_authorize_params(
    rt: &dyn Runtime,
    client_id: &str,
    redirect_uri: &str,
    code_challenge: &str,
    code_challenge_method: &str,
    response_type: Option<&str>,
) -> Result<String, AppResponse> {
    if resolve_auth_secret(rt).is_none() {
        return Err(AppResponse::error(
            503,
            "Authentication secret is not configured",
        ));
    }
    if let Some(rt_val) = response_type
        && rt_val != "code"
    {
        return Err(AppResponse::error(400, "Unsupported response_type"));
    }
    if code_challenge_method != "S256" || code_challenge.trim().len() < 20 {
        return Err(AppResponse::error(
            400,
            "PKCE S256 code_challenge is required",
        ));
    }
    let Some(client_row) = rt
        .db_first(
            "SELECT client_name, redirect_uris_json FROM mcp_oauth_clients WHERE client_id = ?",
            &[SqlVal::from(client_id)],
        )
        .await
        .ok()
        .flatten()
    else {
        return Err(AppResponse::error(400, "Unknown OAuth client_id"));
    };

    let allowed: Vec<String> =
        serde_json::from_str(&row_str(&client_row, "redirect_uris_json")).unwrap_or_default();
    if !allowed.iter().any(|u| u == redirect_uri) {
        return Err(AppResponse::error(400, "Unregistered redirect_uri"));
    }

    Ok(row_str(&client_row, "client_name"))
}

fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn normalized_http_origin(raw: &str) -> Option<String> {
    let parsed = Url::parse(raw.trim()).ok()?;
    if parsed.scheme() != "http" && parsed.scheme() != "https" {
        return None;
    }
    if parsed.host_str().is_none()
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || parsed.path() != "/"
        || parsed.query().is_some()
        || parsed.fragment().is_some()
    {
        return None;
    }
    Some(parsed.origin().ascii_serialization())
}

fn normalized_http_referer_origin(raw: &str) -> Option<String> {
    let parsed = Url::parse(raw.trim()).ok()?;
    if (parsed.scheme() != "http" && parsed.scheme() != "https")
        || parsed.host_str().is_none()
        || !parsed.username().is_empty()
        || parsed.password().is_some()
    {
        return None;
    }
    Some(parsed.origin().ascii_serialization())
}

fn browser_same_origin_fallback(req: &AppRequest, public_origin: &str) -> bool {
    let sec_fetch_same_origin = req
        .header("Sec-Fetch-Site")
        .map(|value| value.trim().eq_ignore_ascii_case("same-origin"))
        .unwrap_or(false);
    if !sec_fetch_same_origin {
        return false;
    }
    if let Some(referer_origin) = req
        .header("Referer")
        .and_then(normalized_http_referer_origin)
    {
        let public_matches = normalized_http_origin(public_origin)
            .is_some_and(|expected| referer_origin.eq_ignore_ascii_case(&expected));
        let request_matches = normalized_http_origin(&req.origin())
            .is_some_and(|expected| referer_origin.eq_ignore_ascii_case(&expected));
        if !public_matches && !request_matches {
            return false;
        }
    }
    true
}

fn compute_oauth_csrf_token(
    secret: &str,
    session_token: &str,
    client_id: &str,
    code_challenge: &str,
) -> String {
    paincave_core::crypto::hmac_sha256_base64(
        secret,
        &format!("oauth-csrf:{session_token}:{client_id}:{code_challenge}"),
    )
}

async fn authorize_get(rt: &dyn Runtime, req: &AppRequest) -> AppResponse {
    let client_id = req.query_param("client_id").unwrap_or_default();
    let redirect_uri = req.query_param("redirect_uri").unwrap_or_default();
    let response_type = req.query_param("response_type").unwrap_or_default();
    let code_challenge = req.query_param("code_challenge").unwrap_or_default();
    let code_challenge_method = req.query_param("code_challenge_method").unwrap_or_default();
    let state = req.query_param("state").unwrap_or_default();
    let scope = req
        .query_param("scope")
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "mcp:tools".to_owned());

    let client_name = match validate_authorize_params(
        rt,
        &client_id,
        &redirect_uri,
        &code_challenge,
        &code_challenge_method,
        Some(response_type.as_str()),
    )
    .await
    {
        Ok(name) => name,
        Err(resp) => return resp,
    };

    let session = get_better_auth_session_user(rt, req).await.ok().flatten();

    let full_return = format!(
        "/oauth/authorize?{}",
        req.parsed_url()
            .and_then(|u| u.query().map(ToOwned::to_owned))
            .unwrap_or_default()
    );

    if let Some((user, session_token)) = session {
        let Some(secret) = resolve_auth_secret(rt) else {
            return AppResponse::error(503, "Authentication secret is not configured");
        };
        let csrf_token =
            compute_oauth_csrf_token(&secret, &session_token, &client_id, &code_challenge);
        let html = format!(
            r#"<!doctype html>
<html lang="en">
<head><meta charset="utf-8"><title>Authorize PainCave MCP</title></head>
<body>
  <main style="max-width:460px;margin:48px auto;font-family:system-ui,sans-serif">
    <h1>Authorize {}</h1>
    <p>Signed in as <strong>{}</strong>.</p>
    <p>Requested scope: <code>{}</code></p>
    <form method="POST" action="/oauth/authorize">
      <input type="hidden" name="client_id" value="{}" />
      <input type="hidden" name="redirect_uri" value="{}" />
      <input type="hidden" name="state" value="{}" />
      <input type="hidden" name="code_challenge" value="{}" />
      <input type="hidden" name="code_challenge_method" value="{}" />
      <input type="hidden" name="scope" value="{}" />
      <input type="hidden" name="csrf_token" value="{}" />
      <input type="hidden" name="session_approve" value="1" />
      <button type="submit">Approve Access</button>
    </form>
  </main>
</body>
</html>"#,
            escape_html(&client_name),
            escape_html(&user.email),
            escape_html(&scope),
            escape_html(&client_id),
            escape_html(&redirect_uri),
            escape_html(&state),
            escape_html(&code_challenge),
            escape_html(&code_challenge_method),
            escape_html(&scope),
            escape_html(&csrf_token),
        );
        AppResponse::html(200, html).set_header("Content-Security-Policy", OAUTH_CONSENT_CSP)
    } else {
        let sign_in_href = format!("/?returnTo={}", pct_encode(&full_return));
        let html = format!(
            r#"<!doctype html>
<html lang="en">
<head><meta charset="utf-8"><title>Sign In — PainCave MCP</title></head>
<body>
  <main style="max-width:460px;margin:48px auto;font-family:system-ui,sans-serif">
    <h1>Authorize {}</h1>
    <p>Sign in with your Google account before approving MCP access.</p>
    <a href="{}">Sign In with Google</a>
  </main>
</body>
</html>"#,
            escape_html(&client_name),
            escape_html(&sign_in_href),
        );
        AppResponse::html(200, html).set_header("Content-Security-Policy", OAUTH_CONSENT_CSP)
    }
}

async fn authorize_post(rt: &dyn Runtime, req: &AppRequest) -> AppResponse {
    if let Some(origin) = req.header("Origin") {
        let public_origin = match resolve_public_origin(rt, req) {
            Ok(o) => o,
            Err(msg) => return AppResponse::error(500, msg),
        };
        if let Some(origin) = normalized_http_origin(origin) {
            let public_origin_matches = normalized_http_origin(&public_origin)
                .is_some_and(|expected| origin.eq_ignore_ascii_case(&expected));
            let request_origin_matches = normalized_http_origin(&req.origin())
                .is_some_and(|expected| origin.eq_ignore_ascii_case(&expected));
            if !public_origin_matches && !request_origin_matches {
                return AppResponse::error(403, "Cross-origin OAuth approval rejected");
            }
        } else if !browser_same_origin_fallback(req, &public_origin) {
            return AppResponse::error(403, "Cross-origin OAuth approval rejected");
        }
    }

    let params = parse_form_or_json(req);
    let client_id = params.get("client_id").cloned().unwrap_or_default();
    let redirect_uri = params.get("redirect_uri").cloned().unwrap_or_default();
    let state = params.get("state").cloned().unwrap_or_default();
    let code_challenge = params.get("code_challenge").cloned().unwrap_or_default();
    let code_challenge_method = params
        .get("code_challenge_method")
        .cloned()
        .unwrap_or_default();
    let scope = params
        .get("scope")
        .filter(|s| !s.is_empty())
        .cloned()
        .unwrap_or_else(|| "mcp:tools".to_owned());

    let client_name = match validate_authorize_params(
        rt,
        &client_id,
        &redirect_uri,
        &code_challenge,
        &code_challenge_method,
        None,
    )
    .await
    {
        Ok(name) => name,
        Err(resp) => return resp,
    };

    let Some((user, session_token)) = get_better_auth_session_user(rt, req).await.ok().flatten()
    else {
        let return_target = format!(
            "/oauth/authorize?client_id={}&redirect_uri={}&response_type=code&code_challenge={}&code_challenge_method=S256&state={}&scope={}",
            pct_encode(&client_id),
            pct_encode(&redirect_uri),
            pct_encode(&code_challenge),
            pct_encode(&state),
            pct_encode(&scope),
        );
        let sign_in_href = format!("/?returnTo={}", pct_encode(&return_target));
        let html = format!(
            r#"<!doctype html>
<html lang="en"><body>
  <h1>Sign In Required</h1>
  <p>Client {} requires an active PainCave session.</p>
  <a href="{}">Sign In with Google</a>
</body></html>"#,
            escape_html(&client_name),
            escape_html(&sign_in_href),
        );
        return AppResponse::html(401, html)
            .set_header("Content-Security-Policy", OAUTH_CONSENT_CSP);
    };

    let Some(secret) = resolve_auth_secret(rt) else {
        return AppResponse::error(503, "Authentication secret is not configured");
    };
    let expected_csrf =
        compute_oauth_csrf_token(&secret, &session_token, &client_id, &code_challenge);
    let provided_csrf = params.get("csrf_token").map(String::as_str).unwrap_or("");
    if !timing_safe_compare(provided_csrf, &expected_csrf) {
        return AppResponse::error(403, "Invalid or missing CSRF token");
    }

    let raw_code = paincave_core::crypto::generate_secure_token_hex(24);
    let code_hash = paincave_core::crypto::sha256_hex(raw_code.as_bytes());
    let expires_at = now_unix_s(rt) + AUTH_CODE_TTL_SECS;

    if let Err(e) = rt
        .db_run(
            "INSERT INTO mcp_oauth_codes (
               code_hash, user_id, client_id, redirect_uri, code_challenge,
               code_challenge_method, scope, expires_at, used
             ) VALUES (?, ?, ?, ?, ?, 'S256', ?, ?, 0)",
            &[
                SqlVal::from(code_hash),
                SqlVal::from(user.id),
                SqlVal::from(client_id),
                SqlVal::from(redirect_uri.as_str()),
                SqlVal::from(code_challenge),
                SqlVal::from(scope),
                SqlVal::from(expires_at),
            ],
        )
        .await
    {
        return AppResponse::error(500, e);
    }

    let mut target = redirect_uri;
    let sep = if target.contains('?') { '&' } else { '?' };
    target.push_str(&format!("{sep}code={}", pct_encode(&raw_code)));
    if !state.is_empty() {
        target.push_str(&format!("&state={}", pct_encode(&state)));
    }
    AppResponse::redirect(target)
}

async fn token_exchange(rt: &dyn Runtime, req: &AppRequest) -> AppResponse {
    if resolve_auth_secret(rt).is_none() {
        return AppResponse::error(503, "Authentication secret is not configured");
    }
    let params = parse_form_or_json(req);
    let grant_type = params.get("grant_type").map(String::as_str).unwrap_or("");
    let now_s = now_unix_s(rt);
    let now_iso = now_iso_utc(rt);

    match grant_type {
        "authorization_code" => {
            let code = params.get("code").map(String::as_str).unwrap_or("");
            let redirect_uri = params.get("redirect_uri").map(String::as_str).unwrap_or("");
            let client_id = params.get("client_id").map(String::as_str).unwrap_or("");
            let code_verifier = params
                .get("code_verifier")
                .map(String::as_str)
                .unwrap_or("");
            if code.is_empty()
                || redirect_uri.is_empty()
                || client_id.is_empty()
                || code_verifier.is_empty()
            {
                return AppResponse::error(400, "Missing required authorization_code parameters");
            }

            let code_hash = paincave_core::crypto::sha256_hex(code.as_bytes());
            let Some(row) = rt
                .db_first(
                    "SELECT user_id, client_id, redirect_uri, code_challenge, scope, expires_at, used
                     FROM mcp_oauth_codes WHERE code_hash = ?",
                    &[SqlVal::from(code_hash.as_str())],
                )
                .await
                .ok()
                .flatten()
            else {
                return AppResponse::error(400, "Invalid authorization code");
            };

            if row_i64(&row, "used") != 0 || row_i64(&row, "expires_at") < now_s {
                return AppResponse::error(400, "Authorization code expired or already used");
            }
            if row_str(&row, "client_id") != client_id
                || row_str(&row, "redirect_uri") != redirect_uri
            {
                return AppResponse::error(400, "Mismatched client_id or redirect_uri");
            }

            let challenge = row_str(&row, "code_challenge");
            let computed_challenge =
                paincave_core::crypto::sha256_base64url(code_verifier.as_bytes());
            if !paincave_core::crypto::timing_safe_compare(&computed_challenge, &challenge) {
                return AppResponse::error(400, "PKCE code_verifier mismatch");
            }

            let consumed = rt
                .db_run(
                    "UPDATE mcp_oauth_codes SET used = 1 WHERE code_hash = ? AND used = 0",
                    &[SqlVal::from(code_hash)],
                )
                .await;
            if !matches!(consumed, Ok(meta) if meta.changes == 1) {
                return AppResponse::error(400, "Authorization code already used");
            }

            issue_token_pair(
                rt,
                &row_str(&row, "user_id"),
                client_id,
                &row_str(&row, "scope"),
                now_s,
                &now_iso,
            )
            .await
        }
        "refresh_token" => {
            let raw_refresh = params
                .get("refresh_token")
                .map(String::as_str)
                .unwrap_or("");
            let client_id = params.get("client_id").map(String::as_str).unwrap_or("");
            if raw_refresh.is_empty() || client_id.is_empty() {
                return AppResponse::error(400, "Missing refresh_token or client_id");
            }
            let refresh_hash = paincave_core::crypto::sha256_hex(raw_refresh.as_bytes());
            let Some(row) = rt
                .db_first(
                    "SELECT token_hash, user_id, client_id, scope, refresh_expires_at, revoked
                     FROM mcp_oauth_tokens WHERE refresh_token_hash = ?",
                    &[SqlVal::from(refresh_hash.as_str())],
                )
                .await
                .ok()
                .flatten()
            else {
                return AppResponse::error(400, "Invalid refresh_token");
            };

            if row_i64(&row, "revoked") != 0
                || row_opt_i64(&row, "refresh_expires_at").unwrap_or(0) < now_s
                || row_str(&row, "client_id") != client_id
            {
                return AppResponse::error(400, "Refresh token expired or revoked");
            }

            let old_hash = row_str(&row, "token_hash");
            let revoked = rt
                .db_run(
                    "UPDATE mcp_oauth_tokens SET revoked = 1 WHERE token_hash = ? AND revoked = 0",
                    &[SqlVal::from(old_hash)],
                )
                .await;
            if !matches!(revoked, Ok(meta) if meta.changes == 1) {
                return AppResponse::error(400, "Refresh token already revoked");
            }

            issue_token_pair(
                rt,
                &row_str(&row, "user_id"),
                client_id,
                &row_str(&row, "scope"),
                now_s,
                &now_iso,
            )
            .await
        }
        _ => AppResponse::error(400, "Unsupported grant_type"),
    }
}

async fn issue_token_pair(
    rt: &dyn Runtime,
    user_id: &str,
    client_id: &str,
    scope: &str,
    now_s: i64,
    now_iso: &str,
) -> AppResponse {
    let raw_access = format!(
        "pcmcp_{}",
        paincave_core::crypto::generate_secure_token_hex(24)
    );
    let raw_refresh = format!(
        "pcref_{}",
        paincave_core::crypto::generate_secure_token_hex(24)
    );
    let access_hash = paincave_core::crypto::sha256_hex(raw_access.as_bytes());
    let refresh_hash = paincave_core::crypto::sha256_hex(raw_refresh.as_bytes());
    let access_exp = now_s + ACCESS_TOKEN_TTL_SECS;
    let refresh_exp = now_s + REFRESH_TOKEN_TTL_SECS;

    if let Err(e) = rt
        .db_run(
            "INSERT INTO mcp_oauth_tokens (
               token_hash, refresh_token_hash, user_id, client_id, scope,
               expires_at, refresh_expires_at, revoked, created_at
             ) VALUES (?, ?, ?, ?, ?, ?, ?, 0, ?)",
            &[
                SqlVal::from(access_hash),
                SqlVal::from(refresh_hash),
                SqlVal::from(user_id),
                SqlVal::from(client_id),
                SqlVal::from(scope),
                SqlVal::from(access_exp),
                SqlVal::from(refresh_exp),
                SqlVal::from(now_iso),
            ],
        )
        .await
    {
        return AppResponse::error(500, e);
    }

    AppResponse::json(
        200,
        &json!({
            "access_token": raw_access,
            "token_type": "Bearer",
            "expires_in": ACCESS_TOKEN_TTL_SECS,
            "refresh_token": raw_refresh,
            "scope": scope,
        }),
    )
}

fn parse_form_or_json(req: &AppRequest) -> HashMap<String, String> {
    if let Ok(serde_json::Value::Object(map)) = req.json::<serde_json::Value>() {
        let mut out = HashMap::new();
        for (k, v) in map {
            if let Some(s) = v.as_str() {
                out.insert(k, s.to_owned());
            }
        }
        return out;
    }
    req.form_urlencoded()
}
</file>

<file path="crates/paincave-core/src/protocol.rs">
use std::collections::HashSet;

use chrono::{Datelike, NaiveDate};
use serde::{Deserialize, Serialize};

use crate::physiology::mmp::MMP_DURATIONS;

/// Sentinel duration (`u32::MAX`) used for open-ended route simulation/ERG steps.
pub const OPEN_ENDED_STEP_DURATION_S: u32 = u32::MAX;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkoutStepMode {
    Erg,
    Slope,
    Resistance,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SensorConnectionState {
    Disconnected,
    Scanning,
    Connecting,
    Connected,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HrvMeasurementPhase {
    #[default]
    Idle,
    Measuring,
    Complete,
    Cancelled,
    InsufficientData,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct HrvMeasurementStatus {
    #[serde(default)]
    pub phase: HrvMeasurementPhase,
    #[serde(default)]
    pub elapsed_s: u32,
    #[serde(default)]
    pub remaining_s: u32,
    #[serde(default)]
    pub rr_count: u32,
    #[serde(default)]
    pub rmssd_ms: Option<u32>,
    #[serde(default)]
    pub average_hr_bpm: Option<u8>,
    #[serde(default)]
    pub recent_hr_bpm: Vec<u8>,
    #[serde(default)]
    pub recent_rr_ms: Vec<u16>,
    #[serde(default)]
    pub recent_ecg_uv: Vec<i32>,
    #[serde(default)]
    pub ecg_available: bool,
    #[serde(default)]
    pub ecg_running: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LiveStreamKind {
    HeartRate,
    RrIntervals,
    Ecg,
    Accelerometer,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct PolarAccelerometerSample {
    #[serde(default)]
    pub x_mg: i16,
    #[serde(default)]
    pub y_mg: i16,
    #[serde(default)]
    pub z_mg: i16,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct LiveStreamStatus {
    #[serde(default)]
    pub hr_running: bool,
    #[serde(default)]
    pub rr_running: bool,
    #[serde(default)]
    pub ecg_running: bool,
    #[serde(default)]
    pub acc_running: bool,
    #[serde(default)]
    pub battery_pct: Option<u8>,
    #[serde(default)]
    pub recent_hr_bpm: Vec<u8>,
    #[serde(default)]
    pub recent_rr_ms: Vec<u16>,
    #[serde(default)]
    pub recent_ecg_uv: Vec<i32>,
    #[serde(default)]
    pub recent_acc: Vec<PolarAccelerometerSample>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkoutExecutionState {
    Idle,
    Armed,
    Running,
    Paused,
    AutoPaused,
    Completed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UploadStatus {
    Queued,
    Uploaded,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IntervalStatus {
    Completed,
    Partial,
    Skipped,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RoutePoint {
    pub lat_deg: f64,
    pub lon_deg: f64,
    pub elevation_m: f64,
}

impl RoutePoint {
    pub fn validate(&self) -> Result<(), String> {
        if !self.lat_deg.is_finite() || !(-90.0..=90.0).contains(&self.lat_deg) {
            return Err(format!("lat_deg {} out of range [-90, 90]", self.lat_deg));
        }
        if !self.lon_deg.is_finite() || !(-180.0..=180.0).contains(&self.lon_deg) {
            return Err(format!("lon_deg {} out of range [-180, 180]", self.lon_deg));
        }
        if !self.elevation_m.is_finite() || !(-500.0..=9000.0).contains(&self.elevation_m) {
            return Err(format!(
                "elevation_m {} out of range [-500, 9000]",
                self.elevation_m
            ));
        }
        Ok(())
    }
}

fn default_true() -> bool {
    true
}

fn default_hrv_duration_s() -> u32 {
    300
}

fn default_trainer_difficulty_pct() -> u8 {
    100
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RoutePayload {
    pub name: String,
    pub points: Vec<RoutePoint>,
    #[serde(default = "default_true")]
    pub loop_route: bool,
    #[serde(default)]
    pub sim_mode: bool,
    #[serde(default = "default_trainer_difficulty_pct")]
    pub trainer_difficulty_pct: u8,
}

impl RoutePayload {
    pub fn validate(&self) -> Result<(), String> {
        if self.name.is_empty() || self.name.chars().count() > 160 {
            return Err("route name must be 1..=160 characters".to_string());
        }
        if self.points.len() < 2 || self.points.len() > 2000 {
            return Err("route points must have 2..=2000 entries".to_string());
        }
        if !(10..=100).contains(&self.trainer_difficulty_pct) {
            return Err("trainer_difficulty_pct must be within 10..=100".to_string());
        }
        for pt in &self.points {
            pt.validate()?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FlattenedStep {
    pub step_index: usize,
    pub label: String,
    pub start_offset_s: u32,
    pub duration_s: u32,
    pub mode: WorkoutStepMode,
    pub watts_start: Option<u16>,
    pub watts_end: Option<u16>,
    pub grade_pct: Option<f64>,
    pub resistance_pct: Option<f64>,
    pub cadence_rpm: Option<u16>,
    pub text_cue: Option<String>,
    pub is_work_interval: bool,
}

impl FlattenedStep {
    pub fn validate(&self) -> Result<(), String> {
        if self.label.is_empty() || self.label.chars().count() > 160 {
            return Err("flattened step label must be 1..=160 characters".to_string());
        }
        if self.duration_s == 0 {
            return Err("flattened step duration_s must be positive".to_string());
        }
        if let Some(ws) = self.watts_start
            && ws > 2500
        {
            return Err("watts_start must be <= 2500".to_string());
        }
        if let Some(we) = self.watts_end
            && we > 2500
        {
            return Err("watts_end must be <= 2500".to_string());
        }
        if let Some(g) = self.grade_pct
            && (!g.is_finite() || !(-30.0..=30.0).contains(&g))
        {
            return Err("grade_pct must be finite within -30..=30".to_string());
        }
        if let Some(r) = self.resistance_pct
            && (!r.is_finite() || !(0.0..=100.0).contains(&r))
        {
            return Err("resistance_pct must be finite within 0..=100".to_string());
        }
        if let Some(cue) = &self.text_cue
            && cue.chars().count() > 500
        {
            return Err("text_cue max length is 500".to_string());
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum BridgeCommand {
    ScanSensors,
    StartHrvMeasurement {
        #[serde(default = "default_hrv_duration_s")]
        duration_s: u32,
    },
    CancelHrvMeasurement,
    StartLiveStreams {
        streams: Vec<LiveStreamKind>,
    },
    StopLiveStreams {
        streams: Vec<LiveStreamKind>,
    },
    LoadWorkout {
        #[serde(default)]
        workout_id: Option<String>,
        #[serde(default)]
        planned_session_id: Option<String>,
        name: String,
        ftp_watts: u16,
        #[serde(default)]
        lthr_bpm: Option<u16>,
        #[serde(default)]
        hrmax_bpm: Option<u16>,
        #[serde(default)]
        weight_kg: Option<f64>,
        steps: Vec<FlattenedStep>,
        #[serde(default)]
        route: Option<RoutePayload>,
    },
    LoadRoute {
        name: String,
        ftp_watts: u16,
        #[serde(default)]
        lthr_bpm: Option<u16>,
        #[serde(default)]
        hrmax_bpm: Option<u16>,
        #[serde(default)]
        weight_kg: Option<f64>,
        route: RoutePayload,
    },
    Start,
    Pause,
    Resume,
    SkipStep,
    PrevStep,
    ExtendStep {
        seconds: i32,
    },
    SetErgBias {
        bias_pct: u16,
    },
    SetManualTarget {
        mode: WorkoutStepMode,
        #[serde(default)]
        watts: Option<u16>,
        #[serde(default)]
        grade_pct: Option<f64>,
        #[serde(default)]
        resistance_pct: Option<f64>,
    },
    SetRouteMode {
        sim_mode: bool,
        #[serde(default)]
        trainer_difficulty_pct: Option<u8>,
    },
    ClearManualTarget,
    RequestRideSummary,
    RetryUploads,
    StopAndSave {
        #[serde(default)]
        name: Option<String>,
        #[serde(default)]
        rpe: Option<u8>,
        #[serde(default)]
        feel: Option<u8>,
        #[serde(default)]
        notes: Option<String>,
        #[serde(default)]
        upload_strava: Option<bool>,
    },
    Discard,
    InjectMockFault {
        cadence_zero_seconds: u32,
    },
}

impl BridgeCommand {
    pub fn validate(&self) -> Result<(), String> {
        match self {
            Self::LoadWorkout {
                workout_id,
                planned_session_id,
                name,
                ftp_watts,
                lthr_bpm,
                hrmax_bpm,
                weight_kg,
                steps,
                route,
            } => {
                if workout_id
                    .as_ref()
                    .is_some_and(|s| s.is_empty() || s.chars().count() > 128)
                {
                    return Err("workout_id must be 1..=128 characters".to_string());
                }
                if planned_session_id
                    .as_ref()
                    .is_some_and(|s| s.is_empty() || s.chars().count() > 128)
                {
                    return Err("planned_session_id must be 1..=128 characters".to_string());
                }
                validate_athlete_load_params(name, *ftp_watts, *lthr_bpm, *hrmax_bpm, *weight_kg)?;
                if steps.is_empty() || steps.len() > 500 {
                    return Err("steps must contain 1..=500 entries".to_string());
                }
                for step in steps {
                    step.validate()?;
                }
                if let Some(r) = route {
                    r.validate()?;
                }
            }
            Self::LoadRoute {
                name,
                ftp_watts,
                lthr_bpm,
                hrmax_bpm,
                weight_kg,
                route,
            } => {
                validate_athlete_load_params(name, *ftp_watts, *lthr_bpm, *hrmax_bpm, *weight_kg)?;
                route.validate()?;
            }
            Self::ExtendStep { seconds } => {
                if !(-300..=1800).contains(seconds) {
                    return Err("extend_step seconds must be within -300..=1800".to_string());
                }
            }
            Self::SetErgBias { bias_pct } => {
                if !(50..=150).contains(bias_pct) {
                    return Err("bias_pct must be within 50..=150".to_string());
                }
            }
            Self::SetManualTarget {
                watts,
                grade_pct,
                resistance_pct,
                ..
            } => {
                if let Some(w) = watts
                    && *w > 2000
                {
                    return Err("watts must be <= 2000".to_string());
                }
                if let Some(g) = grade_pct
                    && (!g.is_finite() || !(-10.0..=20.0).contains(g))
                {
                    return Err("grade_pct must be within -10..=20".to_string());
                }
                if let Some(r) = resistance_pct
                    && (!r.is_finite() || !(0.0..=100.0).contains(r))
                {
                    return Err("resistance_pct must be within 0..=100".to_string());
                }
            }
            Self::SetRouteMode {
                trainer_difficulty_pct,
                ..
            } => {
                if let Some(diff) = trainer_difficulty_pct
                    && !(10..=100).contains(diff)
                {
                    return Err("trainer_difficulty_pct must be within 10..=100".to_string());
                }
            }
            Self::StopAndSave {
                name,
                rpe,
                feel,
                notes,
                ..
            } => {
                if let Some(title) = name
                    && (title.trim().is_empty() || title.chars().count() > 200)
                {
                    return Err("name must be 1..=200 characters".to_string());
                }
                if let Some(r) = rpe
                    && !(1..=10).contains(r)
                {
                    return Err("rpe must be within 1..=10".to_string());
                }
                if let Some(f) = feel
                    && !(1..=5).contains(f)
                {
                    return Err("feel must be within 1..=5".to_string());
                }
                if let Some(n) = notes
                    && n.chars().count() > 2000
                {
                    return Err("notes max length is 2000".to_string());
                }
            }
            Self::InjectMockFault {
                cadence_zero_seconds,
            } => {
                if !(1..=60).contains(cadence_zero_seconds) {
                    return Err("cadence_zero_seconds must be within 1..=60".to_string());
                }
            }
            Self::StartLiveStreams { streams } | Self::StopLiveStreams { streams } => {
                if streams.is_empty() || streams.len() > 4 {
                    return Err("streams must contain 1..=4 entries".to_string());
                }
                let mut unique = std::collections::HashSet::new();
                for stream in streams {
                    if !unique.insert(*stream) {
                        return Err("streams cannot contain duplicates".to_string());
                    }
                }
            }
            Self::StartHrvMeasurement { duration_s } => {
                if !(60..=900).contains(duration_s) {
                    return Err("duration_s must be within 60..=900".to_string());
                }
            }
            Self::ScanSensors
            | Self::Start
            | Self::Pause
            | Self::Resume
            | Self::SkipStep
            | Self::PrevStep
            | Self::ClearManualTarget
            | Self::RequestRideSummary
            | Self::RetryUploads
            | Self::CancelHrvMeasurement
            | Self::Discard => {}
        }
        Ok(())
    }
}

fn validate_athlete_load_params(
    name: &str,
    ftp_watts: u16,
    lthr_bpm: Option<u16>,
    hrmax_bpm: Option<u16>,
    weight_kg: Option<f64>,
) -> Result<(), String> {
    if name.is_empty() || name.chars().count() > 160 {
        return Err("name must be 1..=160 characters".to_string());
    }
    if !(50..=600).contains(&ftp_watts) {
        return Err("ftp_watts must be within 50..=600".to_string());
    }
    if let Some(lthr) = lthr_bpm
        && !(100..=230).contains(&lthr)
    {
        return Err("lthr_bpm must be within 100..=230".to_string());
    }
    if let Some(hrmax) = hrmax_bpm
        && !(120..=240).contains(&hrmax)
    {
        return Err("hrmax_bpm must be within 120..=240".to_string());
    }
    if let Some(w) = weight_kg
        && (!w.is_finite() || !(35.0..=200.0).contains(&w))
    {
        return Err("weight_kg must be within 35..=200".to_string());
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SensorStatus {
    pub trainer: SensorConnectionState,
    pub hr: SensorConnectionState,
    pub transport: String,
    #[serde(default)]
    pub hrv: HrvMeasurementStatus,
    #[serde(default)]
    pub live_stream: LiveStreamStatus,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiveHistoryPoint {
    pub t_s: u32,
    pub watts: Option<u16>,
    pub target_watts: Option<u16>,
    pub hr_bpm: Option<u8>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[allow(clippy::large_enum_variant)]
pub enum BridgeEvent {
    Telemetry {
        ts_ms: i64,
        ride_uuid: Option<String>,
        workout_name: Option<String>,
        state: WorkoutExecutionState,
        elapsed_s: u32,
        step_index: usize,
        total_steps: usize,
        step_label: Option<String>,
        step_elapsed_s: u32,
        step_remaining_s: u32,
        mode: WorkoutStepMode,
        target_watts: Option<u16>,
        target_grade_pct: Option<f64>,
        erg_bias_pct: u16,
        #[serde(default)]
        target_cadence_rpm: Option<u16>,
        watts: Option<u16>,
        watts_3s: Option<u16>,
        cadence_rpm: Option<u8>,
        hr_bpm: Option<u8>,
        speed_kph: Option<f64>,
        #[serde(default)]
        synthetic_route: bool,
        #[serde(default)]
        lat_deg: Option<f64>,
        #[serde(default)]
        lon_deg: Option<f64>,
        #[serde(default)]
        elevation_m: Option<f64>,
        #[serde(default)]
        distance_m: Option<f64>,
        #[serde(default)]
        grade_pct: Option<f64>,
        text_cue: Option<String>,
        sensors: SensorStatus,
        pending_uploads: usize,
    },
    SessionState {
        workout_name: Option<String>,
        steps: Vec<FlattenedStep>,
        #[serde(default)]
        route: Option<RoutePayload>,
        #[serde(default)]
        history: Vec<LiveHistoryPoint>,
    },
    RideSummaryPreview {
        summary: Box<RideUploadSummary>,
        sample_count: usize,
    },
    RideSaved {
        ride_uuid: String,
        upload_status: UploadStatus,
        fit_bytes: usize,
    },
    UploadStatusUpdate {
        ride_uuid: String,
        upload_status: UploadStatus,
        #[serde(default)]
        error: Option<String>,
        #[serde(default)]
        strava_upload_status: Option<String>,
        pending_uploads: usize,
    },
    Error {
        code: String,
        message: String,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TelemetrySample {
    pub t_s: u32,
    pub watts: Option<u16>,
    pub hr_bpm: Option<u8>,
    pub cadence_rpm: Option<u8>,
    #[serde(default)]
    pub speed_kph: Option<f64>,
    #[serde(default)]
    pub target_watts: Option<u16>,
    #[serde(default)]
    pub step_index: Option<usize>,
    #[serde(default)]
    pub erg_bias_pct: Option<u16>,
    #[serde(default)]
    pub synthetic_route: bool,
    #[serde(default)]
    pub lat_deg: Option<f64>,
    #[serde(default)]
    pub lon_deg: Option<f64>,
    #[serde(default)]
    pub elevation_m: Option<f64>,
    #[serde(default)]
    pub distance_m: Option<f64>,
    #[serde(default)]
    pub grade_pct: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AthleteThresholds {
    pub ftp_watts: u16,
    #[serde(default)]
    pub lthr_bpm: Option<u16>,
    #[serde(default)]
    pub hrmax_bpm: Option<u16>,
    #[serde(default)]
    pub weight_kg: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct PowerZoneSeconds {
    pub z1: u32,
    pub z2: u32,
    pub z3: u32,
    pub z4: u32,
    pub z5: u32,
    pub z6: u32,
    pub z7: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct HrZoneSeconds {
    pub z1: u32,
    pub z2: u32,
    pub z3: u32,
    pub z4: u32,
    pub z5: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct QualityFlags {
    pub power_dropouts_s: u32,
    pub hr_dropouts_s: u32,
    pub erg_smoothing_detected: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IntervalExecution {
    pub step_index: usize,
    pub label: String,
    pub mode: WorkoutStepMode,
    pub is_work_interval: bool,
    pub planned_duration_s: u32,
    pub actual_duration_s: u32,
    pub target_watts: Option<u16>,
    pub actual_avg_watts: Option<u16>,
    pub pct_of_target: Option<f64>,
    pub avg_hr: Option<u16>,
    pub max_hr: Option<u16>,
    pub hr_drift_bpm: Option<i32>,
    pub avg_cadence: Option<u16>,
    pub erg_bias_pct: u16,
    pub status: IntervalStatus,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MmpPoint {
    pub duration_s: u32,
    pub watts: u16,
    pub w_per_kg: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RideUploadSummary {
    pub ride_uuid: String,
    pub name: String,
    pub source: String,
    #[serde(default)]
    pub workout_id: Option<String>,
    #[serde(default)]
    pub planned_session_id: Option<String>,
    pub started_at: String,
    pub ride_day: String,

    pub duration_s: u32,
    pub elapsed_s: u32,
    pub work_kj: f64,
    #[serde(default)]
    pub distance_m: Option<f64>,
    #[serde(default)]
    pub elevation_gain_m: Option<f64>,
    #[serde(default)]
    pub elevation_loss_m: Option<f64>,
    pub avg_power: Option<u16>,
    pub np_watts: Option<u16>,
    pub intensity_factor: Option<f64>,
    pub tss: f64,
    pub variability_index: Option<f64>,
    pub avg_hr: Option<u16>,
    pub max_hr: Option<u16>,
    pub efficiency_factor: Option<f64>,
    pub pw_hr_decoupling: Option<f64>,
    pub hrr_60s: Option<i32>,
    pub time_gt_90_hrmax_s: u32,
    pub avg_cadence: Option<u16>,
    pub compliance_pct: Option<f64>,

    pub power_zones: PowerZoneSeconds,
    pub hr_zones: HrZoneSeconds,
    pub quality_flags: QualityFlags,

    pub ftp_snapshot: u16,
    #[serde(default)]
    pub lthr_snapshot: Option<u16>,
    #[serde(default)]
    pub hrmax_snapshot: Option<u16>,
    #[serde(default)]
    pub weight_kg_snapshot: Option<f64>,

    #[serde(default)]
    pub rpe: Option<u8>,
    #[serde(default)]
    pub feel: Option<u8>,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub upload_strava: Option<bool>,

    #[serde(default)]
    pub intervals: Vec<IntervalExecution>,
    #[serde(default)]
    pub peaks: Vec<MmpPoint>,
}

impl RideUploadSummary {
    pub fn validate(&self) -> Result<(), String> {
        if uuid::Uuid::parse_str(&self.ride_uuid).is_err() {
            return Err("ride_uuid must be a valid UUID".to_string());
        }
        let trimmed_name = self.name.trim();
        if trimmed_name.is_empty() || trimmed_name.chars().count() > 200 {
            return Err("name must be 1..=200 characters".to_string());
        }
        if !matches!(
            self.source.as_str(),
            "indoor_bridge" | "manual_fit" | "external_sync"
        ) {
            return Err("invalid ride source".to_string());
        }
        if self
            .workout_id
            .as_ref()
            .is_some_and(|s| s.is_empty() || s.chars().count() > 128)
        {
            return Err("workout_id must be 1..=128 characters".to_string());
        }
        if self
            .planned_session_id
            .as_ref()
            .is_some_and(|s| s.is_empty() || s.chars().count() > 128)
        {
            return Err("planned_session_id must be 1..=128 characters".to_string());
        }
        if self.started_at.len() < 10 || self.started_at.len() > 64 {
            return Err("started_at must be 10..=64 characters".to_string());
        }
        if !is_valid_iso_day(&self.ride_day) {
            return Err("ride_day must match YYYY-MM-DD".to_string());
        }
        if !self.work_kj.is_finite() || self.work_kj < 0.0 {
            return Err("work_kj must be non-negative".to_string());
        }
        if let Some(if_val) = self.intensity_factor
            && (!if_val.is_finite() || if_val < 0.0)
        {
            return Err("intensity_factor must be non-negative and finite".to_string());
        }
        if let Some(vi) = self.variability_index
            && (!vi.is_finite() || vi < 0.0)
        {
            return Err("variability_index must be non-negative and finite".to_string());
        }
        if let Some(ef) = self.efficiency_factor
            && (!ef.is_finite() || ef < 0.0)
        {
            return Err("efficiency_factor must be non-negative and finite".to_string());
        }
        if let Some(dec) = self.pw_hr_decoupling
            && !dec.is_finite()
        {
            return Err("pw_hr_decoupling must be finite".to_string());
        }
        if !self.tss.is_finite() || self.tss < 0.0 {
            return Err("tss must be non-negative".to_string());
        }
        if let Some(d) = self.distance_m
            && (!d.is_finite() || d < 0.0)
        {
            return Err("distance_m must be non-negative".to_string());
        }
        if let Some(g) = self.elevation_gain_m
            && (!g.is_finite() || g < 0.0)
        {
            return Err("elevation_gain_m must be non-negative".to_string());
        }
        if let Some(l) = self.elevation_loss_m
            && (!l.is_finite() || l < 0.0)
        {
            return Err("elevation_loss_m must be non-negative".to_string());
        }
        if let Some(c) = self.compliance_pct
            && (!c.is_finite() || !(0.0..=100.0).contains(&c))
        {
            return Err("compliance_pct must be within 0..=100".to_string());
        }
        if !(50..=600).contains(&self.ftp_snapshot) {
            return Err("ftp_snapshot must be within 50..=600".to_string());
        }
        if let Some(lthr) = self.lthr_snapshot
            && !(100..=230).contains(&lthr)
        {
            return Err("lthr_snapshot must be within 100..=230".to_string());
        }
        if let Some(hrmax) = self.hrmax_snapshot
            && !(120..=240).contains(&hrmax)
        {
            return Err("hrmax_snapshot must be within 120..=240".to_string());
        }
        if let Some(w) = self.weight_kg_snapshot
            && (!w.is_finite() || !(35.0..=200.0).contains(&w))
        {
            return Err("weight_kg_snapshot must be within 35..=200".to_string());
        }
        if let Some(rpe) = self.rpe
            && !(1..=10).contains(&rpe)
        {
            return Err("rpe must be within 1..=10".to_string());
        }
        if let Some(feel) = self.feel
            && !(1..=5).contains(&feel)
        {
            return Err("feel must be within 1..=5".to_string());
        }
        if self.notes.chars().count() > 2000 {
            return Err("notes max length is 2000".to_string());
        }
        if self.intervals.len() > 500 {
            return Err("intervals max count is 500".to_string());
        }
        for iv in &self.intervals {
            if iv.label.is_empty() || iv.label.chars().count() > 160 || iv.planned_duration_s == 0 {
                return Err("invalid interval execution".to_string());
            }
            if let Some(pct) = iv.pct_of_target
                && (!pct.is_finite() || pct < 0.0)
            {
                return Err("interval pct_of_target must be non-negative and finite".to_string());
            }
            if !(50..=150).contains(&iv.erg_bias_pct) {
                return Err("interval erg_bias_pct must be within 50..=150".to_string());
            }
        }
        if self.peaks.len() > MMP_DURATIONS.len() {
            return Err("peaks exceeds allowed MMP duration count".to_string());
        }
        let mut seen_durations = HashSet::with_capacity(self.peaks.len());
        for pk in &self.peaks {
            if !MMP_DURATIONS.contains(&pk.duration_s) {
                return Err(format!("invalid MMP duration {}", pk.duration_s));
            }
            if !seen_durations.insert(pk.duration_s) {
                return Err(format!("duplicate MMP duration {}", pk.duration_s));
            }
            if let Some(wpk) = pk.w_per_kg
                && (!wpk.is_finite() || wpk < 0.0)
            {
                return Err("w_per_kg must be non-negative".to_string());
            }
        }
        Ok(())
    }
}

pub fn is_valid_iso_day(day: &str) -> bool {
    let bytes = day.as_bytes();
    if !(bytes.len() == 10
        && bytes[0..4].iter().all(u8::is_ascii_digit)
        && bytes[4] == b'-'
        && bytes[5..7].iter().all(u8::is_ascii_digit)
        && bytes[7] == b'-'
        && bytes[8..10].iter().all(u8::is_ascii_digit))
    {
        return false;
    }
    NaiveDate::parse_from_str(day, "%Y-%m-%d").is_ok_and(|d| (1970..=2100).contains(&d.year()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_telemetry_json_deserializes_with_default_route_fields() -> Result<(), serde_json::Error>
    {
        let sample: TelemetrySample = serde_json::from_str(
            r#"{"t_s":12,"watts":200,"hr_bpm":145,"cadence_rpm":90,"speed_kph":32.4}"#,
        )?;
        assert!(!sample.synthetic_route);
        assert_eq!(sample.lat_deg, None);
        assert_eq!(sample.lon_deg, None);
        assert_eq!(sample.elevation_m, None);
        assert_eq!(sample.distance_m, None);
        assert_eq!(sample.grade_pct, None);
        Ok(())
    }

    #[test]
    fn legacy_stop_and_save_and_summary_deserialize_with_defaults() -> Result<(), serde_json::Error>
    {
        let cmd: BridgeCommand =
            serde_json::from_str(r#"{"type":"stop_and_save","rpe":7,"feel":4,"notes":"good"}"#)?;
        assert!(matches!(
            cmd,
            BridgeCommand::StopAndSave {
                name: None,
                rpe: Some(7),
                feel: Some(4),
                notes: Some(_),
                upload_strava: None,
            }
        ));
        assert!(cmd.validate().is_ok());

        let summary_json = r#"{
            "ride_uuid":"550e8400-e29b-41d4-a716-446655440000",
            "name":"Legacy Ride",
            "source":"indoor_bridge",
            "started_at":"2026-05-12T07:30:00Z",
            "ride_day":"2026-05-12",
            "duration_s":600,
            "elapsed_s":600,
            "work_kj":120.0,
            "avg_power":200,
            "np_watts":205,
            "intensity_factor":0.8,
            "tss":10.7,
            "variability_index":1.02,
            "avg_hr":145,
            "max_hr":165,
            "efficiency_factor":1.41,
            "pw_hr_decoupling":1.2,
            "hrr_60s":18,
            "time_gt_90_hrmax_s":0,
            "avg_cadence":90,
            "compliance_pct":98.0,
            "power_zones":{"z1":100,"z2":200,"z3":300,"z4":0,"z5":0,"z6":0,"z7":0},
            "hr_zones":{"z1":100,"z2":300,"z3":200,"z4":0,"z5":0},
            "quality_flags":{"power_dropouts_s":0,"hr_dropouts_s":0,"erg_smoothing_detected":false},
            "ftp_snapshot":255
        }"#;
        let summary: RideUploadSummary = serde_json::from_str(summary_json)?;
        assert_eq!(summary.distance_m, None);
        assert_eq!(summary.elevation_gain_m, None);
        assert_eq!(summary.elevation_loss_m, None);
        assert_eq!(summary.upload_strava, None);
        assert!(summary.validate().is_ok());
        Ok(())
    }

    #[test]
    fn resting_hrv_commands_validate_duration_bounds() {
        assert!(
            BridgeCommand::StartHrvMeasurement { duration_s: 300 }
                .validate()
                .is_ok()
        );
        assert!(
            BridgeCommand::StartHrvMeasurement { duration_s: 59 }
                .validate()
                .is_err()
        );
        assert!(
            BridgeCommand::StartHrvMeasurement { duration_s: 901 }
                .validate()
                .is_err()
        );
        assert!(BridgeCommand::CancelHrvMeasurement.validate().is_ok());
    }

    #[test]
    fn live_stream_commands_validate_unique_supported_streams() {
        assert!(
            BridgeCommand::StartLiveStreams {
                streams: vec![
                    LiveStreamKind::HeartRate,
                    LiveStreamKind::RrIntervals,
                    LiveStreamKind::Ecg,
                    LiveStreamKind::Accelerometer,
                ],
            }
            .validate()
            .is_ok()
        );
        assert!(
            BridgeCommand::StopLiveStreams {
                streams: vec![LiveStreamKind::Ecg, LiveStreamKind::Ecg],
            }
            .validate()
            .is_err()
        );
    }
}
</file>

</files>
