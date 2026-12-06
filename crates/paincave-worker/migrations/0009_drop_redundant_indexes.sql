-- Drop indexes that duplicate earlier indexes or broader leading-column indexes.

DROP INDEX IF EXISTS idx_rides_user_day_started_at;
DROP INDEX IF EXISTS idx_ride_peaks_ride_duration;
DROP INDEX IF EXISTS idx_ride_intervals_ride_step;
