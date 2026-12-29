# ecomminux Constitution

## Core Principles

### I. Small Specs

- One spec MUST deliver one result that can be shown working on its own.
- One spec MUST belong to one module. Work in two modules means two specs.
- A spec MUST have at most 3 user stories and 10 functional requirements. If it needs more, split it.
- A spec MUST list the specs it depends on, and MUST NOT depend on one that comes later in the map.

Rationale: a small spec can be read, reviewed and rejected in one sitting.

### II. Modules Own Their Data

- Only the owning module may read or write its tables.
- Modules MUST call each other only through the other module's `api.rs`.
- Modules MAY use the framework. The framework MUST NOT use a module.
- Modules MUST announce changes through the change log, not by calling subscribers.
- The framework MAY use the database only for tools that every module needs: transactions, safe retries,
  the change log, jobs, indexes, the cache, the list of stored files and the setup of modules.
- Features that people manage, and their tables, MUST belong to modules. If the framework needs such a
  feature, it defines a contract, and a module fulfils it.

Rationale: a module can then change its storage without breaking the others, and a feature can change
without a change of the framework.

### III. Local Work Is One Transaction

- A command MUST save all of its changes, including its change log entries, or none of them.
- Code MUST NOT call a network service, plugin or AI model while a database transaction is open.
- Work that crosses a network MUST be recoverable after a crash at any point.

Rationale: slow calls hold locks, and a half-finished order costs a merchant money.

### IV. Exact Money

- Money MUST NOT use floating point.
- Every amount MUST carry its currency. Amounts in different currencies MUST NOT be combined.
- Price, promotion, shipping and tax rules MUST be pure: the same input gives the same result.

Rationale: totals must be reproducible, and order replay depends on it.

### V. One Path for People and Agents

- The storefront, admin, apps and AI agents MUST use the same commands and permission checks.
- Permissions and limits MUST be enforced in code, never by a prompt.
- Checkout MUST NOT depend on an AI model. The shop MUST work with every AI feature off.

Rationale: a second path would be a second place for rules to be wrong.

### VI. Tests Prove the Hard Cases

- Every acceptance scenario MUST have an automated test before its spec is marked done.
- Data tests MUST run on a real PostgreSQL database, not a mock.
- Stock, payment, change log and idempotency specs MUST include concurrency and crash tests.
- A bug fix MUST start with a test that fails because of the bug. The fix comes after it.
- Where an acceptance scenario states a clear rule, such as for prices, stock or permissions, its test
  MUST be written from the spec before the code, and MUST fail first.

Rationale: these failures do not appear in a test that runs one request at a time. A test that is
written after the code can repeat its mistakes.

### VII. Named Extension Points

- Developers extend the platform through named, versioned hooks and replaceable services. Other core
  functions MUST NOT be wrapped or replaced.
- Two modules that replace the same service MUST stop the start, with a message that names both.
- Removing a public hook or API MUST follow at least one major version of deprecation.

Rationale: merchants must be able to upgrade.

### VIII. Original Code

- Contributors MUST NOT port Magento code or copy its schema files.
- Contributors MUST NOT copy Medusa's proprietary modules (`rbac`, `audit`, `auth-oidc`).

Rationale: their licences do not allow it on our terms.

## Technical Constraints

- The backend is Rust, built as one program that runs as `server`, `worker` or `all`.
- PostgreSQL is the only required service. Redis and a search engine are optional.
- The backend serves APIs only. The storefront and admin are clients.
- A new dependency MUST be justified in the plan that adds it.

The folders are described in `docs/guides/project-structure.md`.

## Spec Workflow

1. Choose the next spec in `specs/README.md`, following its build order. A framework spec is built
   when a module first needs it, not earlier.
2. Run `/speckit-specify`, then `/speckit-clarify` if anything is unclear. A maintainer approves the spec.
3. Run `/speckit-plan`. A maintainer approves the plan.
4. Run `/speckit-tasks`, then `/speckit-analyze`, and fix what it reports.
5. Run `/speckit-implement`, then `/speckit-converge`, until it reports Converged.
6. Update the status in `specs/README.md` in the same pull request.

A spec describes what and why. Technology choices belong in the plan. If behavior must change
during implementation, the spec MUST be changed first.

## Governance

This constitution takes priority over other project documents. Every plan MUST pass its
Constitution Check, and an exception MUST be written in that plan with its reason.

An amendment needs a pull request that explains the reason and lists the affected specs, and a
maintainer's approval. Versions follow semantic versioning: MAJOR for removing or redefining a
principle, MINOR for adding one, PATCH for wording.

**Version**: 1.3.1 | **Ratified**: 2026-12-24 | **Last Amended**: 2026-12-29
