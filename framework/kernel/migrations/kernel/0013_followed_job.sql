-- Whether the module that follows jobs is told how this one goes, see `Module::follower_of_jobs`.
ALTER TABLE job ADD COLUMN followed boolean NOT NULL DEFAULT false;
