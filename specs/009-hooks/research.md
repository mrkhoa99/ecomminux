# Research: Hooks

Checked on 2026-12-25 with a throwaway Rust program, sqlx 0.9.1 and PostgreSQL 18.

## 1. What a place is

- **Decision**: a constant that the owner exports in its `api.rs`, like a permission. Its type fixes what hooks get, so the compiler refuses a hook that expects something else.
- The owner lists its places in `Module::places`, and other modules list their hooks in `Module::hooks`. Everything can be checked before the storage changes.
- **Not chosen**: text names without types. A mistake would be found only when the hook runs.
- **Not chosen**: collecting hooks automatically when the program is linked. It is hard to see what is included, which is the problem that story 3 solves.

## 2. Two kinds, with different powers

| | Check | Adjustment |
|---|---|---|
| Gives back | Problems, or nothing | A new value |
| Reads shop data | Yes, inside the command | No, only what the place gives |
| Runs | In a command | Anywhere, also in a read |
| Code | `async fn` | Normal `fn` |

- Adjustments are for prices and totals. The constitution (IV) says that the same input must give the same result there. If an adjustment could read the database, a past order could not be calculated again (O4).
- **Cost of this choice**: a module with its own table for an adjustment must get its data through the place. P3 decides how the price calculation collects such data.

## 3. A check cannot change data

- **Decision**: when a check first asks for the connection, the platform sets a savepoint and makes the transaction read-only. After the last check of the place, it goes back to the savepoint, and the command can write again.
- **Tested**: a check sees what the command has written but not yet saved. `UPDATE`, `SELECT ... FOR UPDATE` and an attempt to switch writing on again are all refused by PostgreSQL. The command can write afterwards.
- **Tested**: a check that hides a database error is noticed, and the command fails.
- A place whose checks do not read costs no trip to the database. A place whose checks read costs two small ones, together, not for each check.
- **Not chosen**: the separate read-only connections. A check would not see the change that it must judge.
- Calls to a network service cannot be stopped by the platform. The guide forbids them, as for commands, and the time limit of the command also counts for hooks.

## 4. Order

- **Decision**: the order of `Registry`, which already puts each module after those that it needs, and otherwise keeps the order of the list in `main`.
- **Not chosen**: a number for each hook, as in Magento. Two modules can choose the same number, and nobody sees the result in one place.

## 5. How a command finds the hooks

- **Decision**: `Database::new` gets the registry too. The compiler then finds every place in the code that forgets it. There are 29 calls, mostly in tests.
- **Not chosen**: an extra call such as `with_hooks`. If somebody forgets it, no check runs, and nobody notices.
- A place that its owner did not list fails with an internal error when it runs, like a permission that no module declares.

## 6. Mistakes in a hook

| A check gives back | Result |
|---|---|
| Problems | Collected from all checks, then `invalid_input` |
| A temporary error, such as a lost connection | The command tries again, as always |
| Any other error, a panic, or a refusal without a reason | `internal`, and a line in the log with the place and the module |

- After a failed place, the command cannot be saved, even if it ignores the error. Nested commands (F3) already work this way.
- An adjustment gives back a value or an error. A wrong value is found by the rule of the place, directly after the module that gave it. The spec first said that only the final value is checked. Checking each one names the right module.

## 7. Replacing a place

- **Decision**: the owner adds a new place, and marks the old one with `replaced_by`. The owner runs both until the old one is removed. The start gives a warning for each hook at the old place.

## 8. The list for operators

- **Decision**: `ecomminux hooks`. It uses the same registry as the running program, so it cannot differ from what runs. It needs no database.

## 9. Cost

Release build, middle of 2,000 runs, without the hooks' own work:

| Case | Time |
|---|---|
| A place without hooks | 0.00002 ms |
| Ten hooks | 0.0006 ms |
| One query, to compare | 0.13 ms |
| One check that reads: its query and the two trips | 0.35 ms |

SC-003 allows 0.01 ms and 0.1 ms. The two trips of a check that reads count as its own work.

## 10. Results

- **SC-001**: all 24 orders of four modules, also when one needs another. What ran was always the same as the list.
- **SC-002**: 1,000 commands from 10 workers, with checks that refuse, fail or hide an error. Only those that passed all checks were saved.
- **SC-003**: 0.00006 ms for a place without hooks, and 0.0007 ms for ten, in a real command and a release build.
- **SC-004**: in a module that already exists, a check needs about 10 lines: 6 for the function, 3 for the list, and the imports. A new module with one check needs 21, with 4 lines of imports and 2 to add it to the project.
