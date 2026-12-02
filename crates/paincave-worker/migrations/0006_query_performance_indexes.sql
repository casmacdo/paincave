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
