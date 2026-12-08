-- PainCave D1 SQLite Migration 0010: Audit hardening cleanup, dead table drops, and hot-path indexes

-- Drop legacy unused tables
DROP TABLE IF EXISTS oauth_tokens;
DROP TABLE IF EXISTS ui_sessions;
DROP TABLE IF EXISTS passkey;

-- Drop duplicate or superseded indexes
DROP INDEX IF EXISTS idx_ba_session_token;
DROP INDEX IF EXISTS idx_mcp_oauth_tokens_refresh;
DROP INDEX IF EXISTS idx_ride_intervals_ride;
DROP INDEX IF EXISTS idx_daily_biometrics_user_day;
DROP INDEX IF EXISTS idx_training_blocks_active;
DROP INDEX IF EXISTS idx_workouts_category;
DROP INDEX IF EXISTS idx_rides_day;
DROP INDEX IF EXISTS idx_rides_started_at;
DROP INDEX IF EXISTS idx_planned_sessions_date;
DROP INDEX IF EXISTS idx_routes_created_at;

-- Add missing hot-path indexes
CREATE INDEX IF NOT EXISTS idx_ba_session_expires_at
  ON session(expiresAt);

CREATE INDEX IF NOT EXISTS idx_ba_verification_expires_at
  ON verification(expiresAt);

CREATE INDEX IF NOT EXISTS idx_rides_strava_pending
  ON rides(strava_upload_status, updated_at)
  WHERE strava_upload_status = 'pending';

CREATE INDEX IF NOT EXISTS idx_planned_sessions_user_completed
  ON planned_sessions(user_id, completed_ride_uuid);

CREATE INDEX IF NOT EXISTS idx_rides_user_workout
  ON rides(user_id, workout_id);
