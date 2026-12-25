# Research: Products and variants

Checked on 2026-12-25 with a throwaway database (PostgreSQL 18) and a small Rust program.

## 1. How a change is saved

- **Decision**: lock the product, load all of it, apply the change in memory, check the result, then save the difference. The rules are in one file without a database, so they are easy to test.
- A product with 1,000 variants is loaded in 2 ms, so loading everything is cheap.
- **Trap, tested**: one statement that locks the product and reads its variants can give the new version with the old variants, if somebody else has just saved. So the lock comes first, and a second statement reads.
- A read without a lock uses one single statement for everything. The version and the content then always belong together.
- All rules run in one step, so the answer has every problem, up to 20. As everywhere (F9), a field that is left out or has a wrong form is answered before that.

## 2. One edit command, and a separate one for the state

- **Decision**: `EditProduct` has only optional fields. `options` is the complete new list if it is given, because its order counts. `variants` has only the variants that change: with an ID to edit one, and without to add one.
- **Why not one command for each small change**: adding the size L needs a new value and new variants in one step, or the product is wrong in between.
- **Decision**: `SetProductState` is separate, so that the audit record shows clearly who put a product on sale.
- An edit that changes nothing saves nothing, and the version stays.

## 3. SKUs

- **Decision**: the SKU is saved as staff write it, without spaces around it. A second column has it in lower case, and is unique.
- **Two products at the same moment**: PostgreSQL refuses the second one, but does not say clearly which SKU is wrong. The command then tries again, finds the SKU that is now taken, and names it in the answer.
- **Tested**: two variants can swap their SKUs in one edit, because the rule is checked at the end of the statement.
- SKUs are always saved in the same order, so that two products do not block each other.

## 4. Options and values

- **Decision**: tables for options and values, with IDs, so that they can be renamed and later get images (C6). A variant has a sorted list of its value IDs, which must be unique in the product. PostgreSQL then also refuses two equal variants.
- **Not chosen**: a table with one row for each variant and value. It has up to 5,000 rows for a product, and cannot refuse two equal variants.
- In the API, a variant names its values as words, such as `{"Size": "M"}`. Clients do not need to know IDs before they create a product.

## 5. Delivery kinds from other modules

- **Decision**: an adjustment place (F11) whose value is the list of kinds. Each module adds its own kinds to it. Commands and reads can both use it, and `ecomminux hooks` shows which module adds kinds.
- **Tested**: it works with the hooks that we have, and takes 0.003 ms.
- Two modules with the same kind: every request that needs the list fails, and the log names the second module. **This is found at the first request, not at the start.** A start check needs a framework change, which one mistake that is this easy to see does not justify yet.
- **Not chosen**: a setting of the catalog in `main`. A command cannot reach it without a global variable.

## 6. When other modules can refuse

- **Decision**: `catalog.before_save_product` runs after the product is written, but before it is final. The hook then gets real IDs, and nothing stays if it refuses.
- It runs for create, edit and "make active". **It does not run for archiving and restoring.** If it did, a shop that adds a barcode rule could not archive its old products, and could not restore them to add the barcode.

## 7. The default project moves

- `ecomminux`, the program with all core modules, is built in `framework/cli`. With the first core module, the framework would use a module, which rule II forbids.
- **Decision**: a small crate `shop/` with only `main.rs`. `framework/cli` stays a library.
- A new test reads the dependencies of all framework crates, and fails if one is in `modules/`. `project-structure.md` has promised this check for C1.

## 8. Speed

| What | Time | Goal |
|---|---|---|
| Insert 1,000 variants | 9 ms | 2 s for the whole command |
| Read the JSON of 1,000 variants (93 KB) in a request | 3 ms | |
| A page of the list, 100,000 products with half of them archived | less than 0.2 ms | 50 ms |
| Find a product by SKU, 300,000 variants | 0.2 ms | 50 ms |

These are times in PostgreSQL or of one step. Section 9 has the finished commands.

## 9. Results

- **SC-001**: 1,000 products from 10 workers, for 100 pairs of SKUs. Exactly 100 were saved, and no part of the others. Each refused one named both SKUs.
- **SC-002**: 1,000 edits by 10 callers to 3 products. Every accepted edit was there at the end. A reader never saw parts of two versions.
- **SC-003**: a product with 1,000 variants is created in 0.05 s.
- **SC-004**: with 100,000 products, the slowest of 1,502 pages took 14 ms, and finding a SKU 1.3 ms. This is without the time on the network, and other work was running on the same computer. To measure again: `cargo test --release -p catalog --test speed -- --ignored --nocapture`.
- **SC-006**: a module that exists needs about 5 lines: the kind, one line in its list, and the imports. A new module needs 14, and 3 more to add it to the project.

## 10. Two new products with the same SKU (found with C2)

Section 9 missed that such callers could wait for each other: SKUs are checked at the end of a statement, so both had
already written theirs. PostgreSQL notices this only after a second, and on a busy computer some callers reached their
time limit. No wrong data was saved.

**Decision**: before the check for taken SKUs, a save takes a lock for each new SKU, always in the same order. The second
caller waits for the first one, and then learns that the SKU is taken.
