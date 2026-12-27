# Design patterns

This guide shows the patterns that ecomminux uses, and where to find them. It is written for developers
who know Magento or MedusaJS.

We prefer plain Rust code that you can read from top to bottom. We add a pattern only when it solves a
problem that we have.

## Coming from Magento or MedusaJS

**Planned** parts have a row in the [spec map](../../specs/README.md), but no code yet.

| You want to | Magento | MedusaJS | ecomminux | Status |
|---|---|---|---|---|
| Create and connect objects | Object Manager, `di.xml` | Container (Awilix) | Normal Rust code in `main` | built |
| Use another module | Service contracts (PHP interfaces) | Module services, module links | The other module's `api.rs` | rule set, first used in C1 |
| Save several things safely | Transaction in a resource model | Workflow: undoes earlier steps | Command: one database transaction | built, F3 |
| Add a check or adjust a result | Plugin (Interception) | Workflow hook, API middleware | Named hook, see [Add a hook](add-a-hook.md) | built, F11 |
| Replace an implementation | Preference | Another module or provider | Service, see [Replace a service](replace-a-service.md) | built, F12 |
| Avoid doing a request twice | Up to each API or module | Idempotency keys in workflows | Retry key: `execute_once` | built, F5 |
| Decide who may do what | ACL (`acl.xml`), integrations | Users, API keys | Permission on each command: `ACCESS` | built, F6 |
| React after a change | Event and observer | Event and subscriber | Change log | built, F4 |

## Patterns in the code

### Registry

The project lists its modules in `main`. The registry checks the list and sets modules up in the right order.
A missing module, a repeated name or a circle of needs stops the start with a clear message.

```rust
fn main() -> ExitCode {
    ecomminux_cli::run(vec![Box::new(Greeting), Box::new(People)])
}
```

Code: `framework/kernel/src/registry.rs`. Guide: [Add a module](add-a-module.md).

### Command

Each change to shop data is one type. Its fields are the input. It has a name, checks and a time limit.

```rust
let name = "Anna".to_owned();
let id = database.execute(&caller, &AddPerson { name }).await?;
```

Code: `framework/kernel/src/command/mod.rs`. Guide: [Write a command](write-a-command.md).

### Unit of Work

`Tx` is the open transaction of a command. Commands that run inside it are saved together or not at all.
Only `Database::execute` can open a `Tx` and save it.

```rust
async fn run(&self, tx: &mut Tx) -> Result<(), CommandError> {
    for name in &self.names {
        tx.run(&AddPerson { name: name.clone() }).await?;
    }
    Ok(())
}
```

Code: `framework/kernel/src/command/tx.rs`.

### Transactional Outbox

A command saves the list of what it changed together with the change. Readers follow that list, so they never
miss a change, even after a crash. Magento's changelog tables have the same purpose, but database triggers
fill them.

```rust
tx.record("people.person", id, "created");
```

Code: `framework/kernel/src/change/`. Guide: [Follow changes](follow-changes.md).

### Idempotency Key

A caller can send the same request twice, and it is done once. The key is saved in the same transaction as the
change, so PostgreSQL makes a second copy wait for the first one.

```rust
let answer = database.execute_once(&caller, &key, &AddPerson { name }).await?;
```

Code: `framework/kernel/src/command/once.rs`. Guide: [Write a command](write-a-command.md#safe-to-send-twice).

### Optimistic locking

The caller sends the version that they read. If someone else saved first, the versions differ and the edit is
refused, so nobody's work is overwritten without notice.

```rust
let next = self.version.check(current)?;
```

Read `current` with `FOR UPDATE`, in the same command. Code: `framework/kernel/src/command/version.rs`.

### Value Object

Money is not a plain number. An `Amount` always has a currency, so adding dollars to euros is an error, not a
wrong total.

```rust
let usd: Currency = "USD".parse()?;
let price = Amount::parse("12.50", usd)?;
let total = price.multiply(3)?; // 37.50 USD
```

Code: `framework/kernel/src/money/`.

### Hook

A module offers a named place, and other modules add a check or adjust a value there. The compiler checks the types,
and `ecomminux hooks` prints what runs, in which order.

```rust
vec![Hook::check(&BEFORE_ADD, is_short)]
```

Code: `framework/kernel/src/hook/`. Guide: [Add a hook](add-a-hook.md).

### Strategy

A module offers a whole part of its work as a named service, such as a calculation. Another module can bring its own implementation, and
everybody uses that one. Two replacements stop the start.

```rust
vec![GREETER.replace(Arc::new(Casual))]
```

Code: `framework/kernel/src/service.rs`. Guide: [Replace a service](replace-a-service.md).

## Patterns we do not use

- **Object Manager.** Magento chooses classes from configuration while it runs. Here, `main` creates the
  objects, so the compiler finds most mistakes before the program starts.
- **Proxy.** Magento connects many objects for each request, and a Proxy delays the expensive ones. Our
  program creates its services once, at the start, and requests share them.
- **Plugins around any method.** Several plugins on one Magento method can conflict, and it is hard to see
  what really runs. Our hooks exist only at named places, in a clear order.

This has a cost: you cannot change every method from outside. If the place you need has no hook, the module
must add one.
