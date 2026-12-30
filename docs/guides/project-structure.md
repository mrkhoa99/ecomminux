# Project structure

ecomminux has two layers. The **framework** knows nothing about shops. **Modules** are the shop.

Folders marked `*` do not exist yet. Each one is created by the first spec that needs it.

```text
framework/
  kernel/       module contract and setup, money, commands, endpoints, hooks, services, files, change log, indexes, cache,
                the check of permissions
  cli/          starts a project, writes its log, and has the commands for operators
  files/        keeps files in a folder or in S3, and fetches them from the web
  http/         API rules: callers, errors, retry keys, versions. Later: sign-in of staff
  worker/       runs jobs, rounds, followers and indexes in the background
modules/        access, audit, cart, catalog, checkout, customer, download, fulfilment, import, inventory, invoicing, payment, pricing, promotion, sales, schedule, search, second_step, setting, shipping, tax
shop/           the default project: the program `ecomminux`, and the list of its modules in `src/lib.rs`
admin/          the website for staff, with React. It uses only the API
  modules/      the pages of each module, in a folder with the same name as in `modules/`
clients/        makes a client for TypeScript from the description of the API
examples/       sample projects
tests/          tests that start a whole project
specs/          one folder for each spec, and the map
docs/           guides and posts
```

**Rust and TypeScript are never in the same folder.** `modules/` has only Rust and SQL.

## Two rules

1. Modules use the framework. The framework never uses a module.
2. A module uses another module only through its `api.rs`.

## Inside a module

```text
modules/catalog/
  Cargo.toml
  build.rs          tells Cargo to watch `migrations`
  migrations/       storage changes for the module's own tables
  src/
    lib.rs          registers the module, and exports only it and `api`
    api.rs          what other modules can use
    commands/       changes, such as "create product"
    queries/        reads
    endpoints.rs    HTTP endpoints
    jobs/           background work
  tests/            tests on a real PostgreSQL
```

A small module leaves out the files that it does not need. Everything outside `api.rs` is private, so the
Rust compiler refuses code that breaks rule 2. For rule 1, the test `layers` in `tests/start` fails if a framework
crate uses a module.

[One command](add-a-module.md) creates a module with these files. `modules/catalog` is the first real one, so look there for an example.
