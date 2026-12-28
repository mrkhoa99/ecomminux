-- When a scheduled job is added next. Whoever moves the time adds the job, so it is added once.
CREATE TABLE schedule (
    -- The kind of the job.
    kind    text PRIMARY KEY,
    next_at timestamptz NOT NULL
);
