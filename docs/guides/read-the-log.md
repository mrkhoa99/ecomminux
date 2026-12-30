# Read the log

The program writes a log to its error output (stderr). Docker, systemd or your hosting keeps it. It can also go [to files](#have-the-log-in-files). For who did what in the
shop, use the [audit record](read-the-audit-record.md) instead.

## Choose how much

`RUST_LOG` sets the lowest level: `error`, `warn`, `info` (default), `debug` or `off`. It also works for one part:

```bash
RUST_LOG=warn ecomminux run
RUST_LOG=info,ecomminux_worker=debug ecomminux run
```

## Choose JSON

For a program that collects logs, such as Loki or Elasticsearch, each line can be one JSON object:

```bash
ECOMMINUX_LOG_FORMAT=json ecomminux run
```

`--log-format json` does the same. Panics are in the log too, with their place in the code. With `RUST_BACKTRACE=1`, they
also have the way to it.

## Have the log in files

```bash
export ECOMMINUX_LOG_FILE=/var/log/shop/shop.log
export ECOMMINUX_LOG_BACKUP=s3://my-backups/shop-logs    # or a folder, such as /mnt/backup/logs
ecomminux run
```

Each day has its own file, such as `/var/log/shop/shop.2026-12-30.log`. A large day has more: `shop.2026-12-30.2.log`. The days are in UTC, as the times in the log.
The files have everything that the error output has. Modules can have [logs of their own](#give-your-module-a-log-of-its-own) next to them. To follow it: `tail -F /var/log/shop/shop.$(date -u +%F).log`.

**Old files are backed up before they are removed:**

- When a file is finished, it is compressed and copied to `ECOMMINUX_LOG_BACKUP`. The program reads the copy back and compares it.
- Only then may the file go: after 14 days (`ECOMMINUX_LOG_DAYS`), or earlier if all files together have more than 1,000 MB (`ECOMMINUX_LOG_MB`).
- If the backup does not work, the files stay, and the log has an error each hour.
- **Without `ECOMMINUX_LOG_BACKUP`, nothing is ever removed.** The log warns once a day when there is too much. A full disk stops the shop, so set it on a real server.
- In a folder, only the user of the shop and its group can read new files. Older ones, and an older file of the scheduled jobs, keep their rights until you run `chmod o-rwx` on them.
- The program never deletes or replaces anything in the backup. How long it is kept is your decision, for example with a rule of S3.

A folder for backups must exist. The program does not create it, because it may be a disk that is not connected. S3 uses the same `AWS_` variables as the
[files of the shop](store-files.md). For S3 that is not Amazon's, set `ECOMMINUX_LOG_BACKUP_ENDPOINT` too. **Do not take a place that is public,** because the log can have private data.

Several copies on one machine can share the files, and several machines can share a backup. `ecomminux run` does not start if it cannot write the file. If that happens
later, the shop goes on, and the error output says so. The other commands write no file.

## Write a line in your module

```rust
tracing::info!(supplier = id, lines, "the price list was loaded");
```

The line is in the error output and in the files, without any setting. `error`, `warn` and `info` are there by default. Read [Private data](#private-data) first.

## Give your module a log of its own

For many lines that would hide the others, such as those of an import, open a log by name. The name can be made while the shop runs:

```rust
use ecomminux_kernel::{log::OwnLog, own_log};

let log = OwnLog::new(format!("prices-{supplier}"))?;
own_log!(log, INFO, lines, "the price list was loaded");
own_log!(log, ERROR, %error, "the price list is broken"); // in the usual log, too
```

With `ECOMMINUX_LOG_FILE=/var/log/shop/shop.log`, the lines are in `/var/log/shop/shop.own/prices-12.2026-12.log`. Nobody has to set up anything or start the shop again.

- After the level, everything is the same as in `tracing::info!`, but the field `log` is taken.
- `INFO` is only in the own file. `WARN` and `ERROR` are also in the usual log, and are [reported](#send-errors-to-another-service). Lines below `INFO` are not in the file.
- **Without `ECOMMINUX_LOG_FILE`, and in commands for operators, all lines are in the usual log**, with the name in the field `log`.
- A name has 1 to 64 small letters, digits, `_` and `-`, and begins with a letter or digit. Everything else is an error. Begin it with your module, because the same name is
  the same log. Do not use names of people or email addresses, because the name of a file is not private.
- Take a name for each supplier, not for each order. After 1,000 names, the lines of new ones are in the usual log, which says so once.
- **Each month has its own file,** because these logs are often small. A large month has more: `prices-12.2026-12.2.log`.
- The files are backed up and removed with those of the shop, and the megabytes count for all of them together. A month is backed up when it has ended, and stays until its
  last day is 14 days ago. **If the server is lost before, so are the `INFO` lines of this month.** `WARN` and `ERROR` are in the log of the shop too, which is backed up each day.
- `RUST_LOG` does not change what is in them. Lines of a scheduled job are in [their files](#have-the-scheduled-jobs-in-files), too.

## Have the scheduled jobs in files

```bash
export ECOMMINUX_SCHEDULE_LOG=/var/log/shop/schedule.log
export ECOMMINUX_LOG_BACKUP=s3://my-backups/shop-logs
ecomminux run
```

Each month has its own file, such as `/var/log/shop/schedule.2026-12.log`, with every line of the [scheduled jobs](run-at-a-fixed-time.md), and nothing else. A large month
has more. The usual log has these lines too.

- The files are backed up and removed [like the others](#have-the-log-in-files), and the megabytes count for all of them together. It also works without `ECOMMINUX_LOG_FILE`.
- A month is backed up when it has ended, and stays until its last day is 14 days ago. If the server is lost before, this file is lost. With `ECOMMINUX_LOG_FILE`, the
  lines are also in the log of the shop, which is backed up each day.
- It has the format that you chose above. `RUST_LOG` does not change what is in it.
- Copies of the program on one machine can share the files. On several machines, each has its own.
- The program does not start if it cannot write the file.

**Before spec 086, there was only one file,** `/var/log/shop/schedule.log`. The program does not write to it any more, and never copies or removes it. Copy it to your backup once.

## Find a request

Each request has an ID. The client gets it in the header `request-id`, and an error has it as `request_id`. In the log, each line
of the request has it, so ask the client for the ID and search for it.

## Send errors to another service

A module can send each error and warning to a service that tells you about them:

```rust
impl Module for Errors {
    fn reporter(&self) -> Option<Arc<dyn Reporter>> { Some(Arc::new(Sender)) }
}

impl Reporter for Sender {
    fn send<'a>(&'a self, reports: &'a [Report]) -> Sending<'a> {
        Box::pin(async move {
            // Send them, and give back an error if that fails.
            Ok(())
        })
    }
}
```

- A new error is sent at once. The same one comes again after a minute at the earliest, with its count.
- `send` has 10 seconds. If it fails, the reports come again later. No request waits for it.
- It runs on a thread of its own, so do not use the database of the shop in it. What it logs is not reported.
- Up to 200 different errors wait in memory. The log says how many more there were.
- Only `run` reports. At the command line, people see errors themselves.
- A project has one reporter at most. Two stop the start.

## Private data

The log can have private data, such as the text of a panic, so protect it. A report has less, because it goes to
another company. It has our fixed sentence, numbers, yes/no, and texts with one of these names:

`cause`, `command`, `follower`, `index`, `job`, `module`, `place`, `provider`, `result`, `service`

When you write a line for the log, keep the sentence fixed, and put everything else into fields:

```rust
tracing::warn!(order = id, %error, "the label was not printed"); // The error stays in the log.
```

Never use one of the names above for something private. Lines of other libraries are sent without any text.
