# Read the log

The program writes a log to its error output (stderr). Docker, systemd or your hosting keeps it. For who did what in the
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
