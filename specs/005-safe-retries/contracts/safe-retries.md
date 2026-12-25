# Contract: Safe Retries

The names are final when this spec is done.

## Running a command once

```rust
let key = RetryKey::new("customer 42", "7f3c-91aa")?;
let answer = database.execute_once(&key, &PlaceOrder { cart }).await?;
answer.output;    // what the command returned the first time
answer.repeated;  // true if an earlier copy did the work
```

The first argument names the caller. Use an ID, not a name or an email address. F6 will supply it.

The command and its output need `serde`:

```rust
#[derive(Serialize)]
pub struct PlaceOrder { pub cart: i64 }

type Output = i64; // any type with Serialize and Deserialize
```

`database.execute` works as before, for requests without a key.

## Removing old keys

`database.remove_old_requests(keep)` removes keys older than `keep`. `KEEP_REQUESTS` is the default, 24 hours. F14 runs it on a schedule.

## Promises

1. Requests with the same caller, key, command and input have one effect in total, until the key is removed.
2. A repeat gets the first answer, and changes nothing. It adds nothing to the change log.
3. A failed request does not use up its key.
4. `UnknownResult` is returned only if the database cannot be asked again in time.
5. The input is never saved, only its fingerprint.

## Rules for the author

1. Do not put a password or a secret token in the output of a command that is run with a key. The answer is saved.
2. A new field in a command should be optional and left out when empty: `#[serde(skip_serializing_if = "Option::is_none")]`. Then requests from before an update can still be repeated.
3. Do not use a `HashSet` in the input. Its order changes, so a repeat would look like another request.
4. A key protects the shop's database only. Send the payment provider its own key.
