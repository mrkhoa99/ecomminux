-- One for the shop. Times of the day are in it.
CREATE TABLE time_zone (
    id      bigint PRIMARY KEY DEFAULT 1 CHECK (id = 1),
    name    text NOT NULL,
    version bigint NOT NULL DEFAULT 1
);
INSERT INTO time_zone (name) VALUES ('UTC');

-- The next time after a moment, counted from midnight in UTC, so it never drifts. `every` is in seconds.
CREATE FUNCTION next_every(after timestamptz, every bigint) RETURNS timestamptz IMMUTABLE LANGUAGE sql
RETURN to_timestamp((div(extract(epoch FROM after), every) + 1) * every);

-- Each date has exactly one moment for a time of the day, also when the clock changes. Three days, because a moment can be
-- a day later or earlier in another zone.
CREATE FUNCTION next_daily(after timestamptz, day_time time, zone text) RETURNS timestamptz STABLE LANGUAGE sql
RETURN (
    SELECT min(moment) FROM (
        SELECT ((after AT TIME ZONE zone)::date + days + day_time) AT TIME ZONE zone AS moment
        FROM generate_series(0, 2) AS days
    ) AS moments WHERE moment > after
);

-- `day_time` is null if it is not a daily one.
CREATE FUNCTION next_time(every bigint, day_time time) RETURNS timestamptz STABLE LANGUAGE sql
RETURN CASE WHEN day_time IS NULL THEN next_every(now(), every)
    ELSE next_daily(now(), day_time, (SELECT name FROM time_zone)) END;

-- When a job is added next. Whoever moves the time adds the job, so it is added once.
CREATE TABLE schedule (
    id       bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    -- The kind of the job.
    name     text NOT NULL UNIQUE,
    -- What the code said when `next_at` was calculated, such as `every 3600` or `daily 02:10`.
    rule     text NOT NULL,
    -- Chosen by staff, for a daily one.
    own_time time,
    next_at  timestamptz NOT NULL,
    enabled  boolean NOT NULL DEFAULT true,
    -- In `run`, where it can be gone already.
    last_run bigint,
    version  bigint NOT NULL DEFAULT 1
);

-- The log. One row for each time that a schedule added its job, with all attempts.
CREATE TABLE run (
    id         bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    -- Of the schedule. It stays when the schedule is gone.
    name       text NOT NULL,
    -- Of the framework, which tells this module how the job goes.
    job_id     bigint NOT NULL UNIQUE,
    state      text NOT NULL DEFAULT 'waiting' CHECK (state IN ('waiting', 'running', 'done', 'failed')),
    -- Did somebody start it?
    by_hand    boolean NOT NULL,
    planned_at timestamptz NOT NULL,
    -- The first attempt.
    began_at   timestamptz,
    ended_at   timestamptz,
    attempts   integer NOT NULL DEFAULT 0,
    -- Why the last failed attempt failed.
    reason     text,
    CHECK ((ended_at IS NOT NULL) = (state IN ('done', 'failed')))
);
-- So a schedule never has two at the same time.
CREATE UNIQUE INDEX run_unfinished ON run (name) WHERE ended_at IS NULL;
CREATE INDEX run_name ON run (name, id);
CREATE INDEX run_state ON run (state, id);
CREATE INDEX run_planned ON run (planned_at);
