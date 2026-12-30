# Contract: `ecomminux_kernel::log`

```rust
let log = OwnLog::new(format!("prices-{supplier}"))?;    // InvalidLogName if the name is wrong
own_log!(log, INFO, lines, "the price list was loaded");
own_log!(log, ERROR, %error, "the price list is broken"); // also in the usual log
```

After the level, everything is the same as in `tracing::info!`. `OwnLog` is only the name, so it can be made again for each use. The field `log` is taken.
