-- PainCave D1 SQLite Migration 0007: Route loop flag & per-user default route
ALTER TABLE routes ADD COLUMN loop_route INTEGER NOT NULL DEFAULT 1;
ALTER TABLE athlete_profile ADD COLUMN default_route_id TEXT;
