# Research: Access as a module

## Who decides what

**Decision**: the framework knows all kinds of callers, and decides about those that need no staff list. Visitors and customers never have a permission, and the system has all. The gatekeeper is asked only about staff, apps and agents.

**Rationale**: a mistake in a module can then not open the shop for everybody on the internet. Carts and the checkout also do not get slower.

## What the gatekeeper answers

**Decision**: `known`, `allowed`, and the staff member behind the caller. For a key it gives an ID and whether it is an agent, and the framework makes the `Caller` from it.

**Rationale**: the staff member is needed for the audit record, and the module has it at hand. No module can make a customer or the system out of a key.

## Closed when it fails

**Decision**: no default answer. Without a gatekeeper the caller is unknown. An error ends the command, and the time limit of the command also counts for the question.

## One more trip to the database

One statement did everything until now. The framework still sets the time limit and looks whether the permission exists, and the module then asks its own tables.

A read by staff, apps or agents gets a short transaction, so that the time limit also counts for the module. It needs three
more trips. Reads of shoppers stay as they were.

- **Refused: keeping the answers in memory.** Access that is taken away must count at once on every copy (F6, FR-008).

## Moving the tables, in either order

`audit` moves the right to read the record with an `UPDATE` of `kernel.role_permission` in its first storage change. If `access` has already moved this table, or `audit` is added a year later, that would fail.

**Decision**: the first storage change of `access` leaves a view with the old name `kernel.role_permission`. PostgreSQL passes an `UPDATE` of such a view on to the table.

- **Refused: editing the storage change of `audit`.** A change that was applied somewhere must stay as it is.
- **Refused: `audit` needs `access`.** Then no project could have a record without this module.

The list of declared permissions, `kernel.permission`, stays in the framework, because modules declare them there.
