# Research: Audit as a module

## How the module hears of a command

**Decision**: a contract `Recorder` in the framework, and `Module::recorder()`. The framework calls `saved` inside the transaction before it commits, and `failed` after a failure.

- **Refused: the change log.** A follower hears of a change later, and not of the caller, the result or a refusal. The entry would not be saved together with the change.
- **Refused: a hook at a place.** Places belong to modules and are for shop rules. Each could stop a command, and there can be many.
- **Refused: a replaceable service.** A service needs an owner with an own implementation. Here the framework would be the owner, and it should have none.

## One more trip to the database

Until now one statement wrote the change log and the entry. A module cannot add to a statement of the framework, so it sends its own. Shoppers have no entries, so carts and the checkout
are not slower. A command of staff takes one trip more, which is well below a millisecond in the same network.

## No recorder

**Decision**: the shop runs, and the log warns at each start.

**Rationale**: a small project may not want it. For permissions this will be different: without an answer, everything is refused (F26).

## Moving the tables

**Decision**: the first storage change of the module moves `kernel.audit` and `kernel.audit_change` into its own schema, and renames them to `entry` and `entry_change`.

**Rationale**: moving a table only changes its name in PostgreSQL, so it takes a moment for any size, and keeps the IDs. The framework is always set up before the modules, so the tables are there, also in
a new database. This storage change is the only place where the module touches something of the framework.

- **Refused: copying the rows.** It takes long, and twice the space.
- **Refused: both tables for a while.** Then every search needs both.

## Commands for operators

**Decision**: a module can list commands with a name, a description and options. The program shows them in its help, and refuses two with the same name or the name of one of its own.

**Refused**: leaving the command out. An operator must be able to look something up when nobody can sign in.

## Medusa

Nobody looks at Medusa's `audit` module for this work. The design comes from our own spec 007.
