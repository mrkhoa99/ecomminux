# Quickstart: Local days for daily jobs

1. Write a job as in [the guide](../../docs/guides/run-at-a-fixed-time.md#at-midnight-in-each-time-zone), every hour.
2. Let it run once, so that it knows the channels.
3. `UPDATE schedule.local_day SET day = day - 1`, and start the job. Each channel comes once.
