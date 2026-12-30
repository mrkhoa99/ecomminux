# Add a module

A module is a named part of the platform with its own tables. One command creates one that starts and passes its tests. You
need Rust 1.94 or newer, and Docker.

**1. Create it:**

```bash
cargo run --bin ecomminux -- new-module gift_cards
```

The folder `modules/gift_cards` has a small module: a table of items, a request that adds one, a list, two permissions and
three tests. The command also adds it to the workspace and to the list of the shop in `shop/src/lib.rs`.

**2. Test it:**

```bash
docker compose up --wait postgres
export DATABASE_URL=postgres://postgres:postgres@127.0.0.1:54320/postgres
cargo test -p gift_cards
```

**3. Start the shop:**

```bash
mkdir -p /tmp/shop-files && export ECOMMINUX_FILES=/tmp/shop-files
cargo run --bin ecomminux -- run
```

**4. Check it** in a second terminal. `gift_cards` has the state `ready`:

```bash
curl -s 127.0.0.1:4001/status
```

**5. Make it yours.** Replace "item" with what your module is about, and the first line of `src/lib.rs` with what it does.
What each file is for is in [Project structure](project-structure.md#inside-a-module). The table is `gift_cards.item`,
because each module has its own PostgreSQL schema.

**6. Give it pages for staff,** if it needs any: [Pages of the admin](admin-pages.md). They are in `admin/modules/gift_cards`.

Commit `Cargo.lock` too. It changes with the first build.

## Rules

- If your module needs another one, name it in `needs()`. It is then set up first. Otherwise the order of
  the list counts, also for [hooks](add-a-hook.md).
- List the module's permissions in `permissions()`, see [Control access](control-access.md).
- For values that staff can change, see [Add a setting](add-a-setting.md).
- To add a rule to another module, use a [hook](add-a-hook.md).
- To use your own list of staff and apps, use `gatekeeper()`, see [Control access](control-access.md#without-the-module).
- For a command that operators type, such as `audit`, use `operator_commands()`. `modules/audit/src/operator.rs` is an example.
- Never edit a storage change after a release. Add `0002_...sql` instead.
- Do not write `BEGIN`, `COMMIT` or `-- no-transaction` in a storage change.
- Do not read or change another module's tables.
- Keep `build.rs`. Without it, Cargo does not notice new `.sql` files.
- The new module is a copy of `examples/new_module`. If your team starts all modules in another way, change that example.
- A module can also be a single file, as in `examples/hello`. Then add it to the list yourself.
