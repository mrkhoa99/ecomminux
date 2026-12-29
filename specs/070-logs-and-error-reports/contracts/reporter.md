# Contract: Reporter

```rust
impl Module for Errors {
    fn reporter(&self) -> Option<Arc<dyn Reporter>> { Some(Arc::new(Sender)) }
}

impl Reporter for Sender {
    fn send<'a>(&'a self, reports: &'a [Report]) -> Sending<'a> { Box::pin(async { Ok(()) }) }
}
```

- It has 10 seconds. After an error, the same reports come again, with higher counts.
- It runs on a thread of its own. It must not use the database of the shop, and connections that it opens belong to that thread.
- What it logs is not reported.

## Setting

| Option | Environment | Values |
|---|---|---|
| `--log-format` | `ECOMMINUX_LOG_FORMAT` | `text` (default), `json` |
