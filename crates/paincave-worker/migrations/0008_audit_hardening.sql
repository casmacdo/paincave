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
