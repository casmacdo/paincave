//! Consolidated integration test binary porting all 14 `apps/worker/test/*.test.ts` suites.

mod common;

#[path = "suites/audit_regressions.rs"]
mod audit_regressions;
#[path = "suites/auth_athlete.rs"]
mod auth_athlete;
#[path = "suites/better_auth.rs"]
mod better_auth;
#[path = "suites/bulk_import.rs"]
mod bulk_import;
#[path = "suites/garmin_sync.rs"]
mod garmin_sync;
#[path = "suites/health.rs"]
mod health;
#[path = "suites/mcp_health_brief.rs"]
mod mcp_health_brief;
#[path = "suites/mcp_read.rs"]
mod mcp_read;
#[path = "suites/mcp_write.rs"]
mod mcp_write;
#[path = "suites/migrations_multi_user.rs"]
mod migrations_multi_user;
#[path = "suites/multi_user_isolation.rs"]
mod multi_user_isolation;
#[path = "suites/rides_fitness.rs"]
mod rides_fitness;
#[path = "suites/routes.rs"]
mod routes;
#[path = "suites/strava.rs"]
mod strava;
#[path = "suites/workouts_calendar.rs"]
mod workouts_calendar;
