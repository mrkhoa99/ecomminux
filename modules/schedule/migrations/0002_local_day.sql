-- The last local day that a job has finished for a channel. So no day is left out or done twice.
CREATE TABLE local_day (
    -- The kind of the job.
    job        text NOT NULL,
    -- Of the catalog.
    channel_id bigint NOT NULL,
    day        date NOT NULL,
    PRIMARY KEY (job, channel_id)
);
