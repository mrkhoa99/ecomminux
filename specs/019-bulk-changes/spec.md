# Feature Specification: Bulk changes

**Feature Branch**: `019-bulk-changes`

**Created**: 2026-12-26

**Status**: Approved

**Map code**: C7. **Needs**: C2 (custom attributes), F5 (safe retries)

**Input**: User description: "A large file can be loaded again without duplicates."

## User Scenarios & Testing *(mandatory)*

Most merchants already have their products in another program, such as a stock system or an old shop. Nobody wants to type
20,000 products again, or send 20,000 requests. This spec lets a caller send them all in one **file**, and send the file
again whenever something has changed.

The other program does not know our IDs. So each product in the file has a **key**: the name that the other program uses
for it, such as `A-1001`. The file also says which program it comes from, its **source**, such as `erp`. The platform
remembers which product belongs to which key. That is why a second load changes the product, and does not add it again.

| The key in this source is | The SKUs in the file are | What happens |
|---|---|---|
| Known | New, or of this product | The product is changed |
| New | All new | A product is added |
| New | Some belong to one product, which has no key in this source | This product gets the key, and is changed |
| Any | Some belong to another product than the one above | Refused, and the answer names that product |

A file changes only what it contains. It never removes or archives a product because it is missing from the file.

### User Story 1 - Load a file of products (Priority: P1)

A developer exports 20,000 products from the stock system and sends them as one file. Each product has a name, a
description, attributes, options and variants.

**Why this priority**: without it, a merchant with an existing catalog cannot start. The other stories need a loaded file.

**Independent Test**: load a file into an empty shop, and compare the products with the file.

**Acceptance Scenarios**:

1. **Given** an empty shop and a file with 1,000 products, **When** it is loaded, **Then** the shop has these 1,000 products with all their values, and the answer gives the key and the ID of each.
2. **Given** a product that staff made by hand, **When** a file has a new key with a SKU of this product, **Then** the product gets the key and the values from the file, and no second one is added.
3. **Given** a file that is larger than the memory of the server, **When** it is loaded, **Then** the shop goes on answering other callers.

---

### User Story 2 - Load it again (Priority: P1)

Every night, the stock system sends the whole file again. Some products are new, a few have changed, and most are the
same. One night, the connection breaks in the middle.

**Why this priority**: this is the promise of the spec. Duplicates in a catalog are slow and annoying to clean up.

**Independent Test**: load a file, change some lines, load it again, stop a load at a random point, and load it once more.

**Acceptance Scenarios**:

1. **Given** a file that was loaded, **When** it is loaded again, **Then** nothing changes: no new product, no new version, and nothing in the change log.
2. **Given** the same file with 10 changed products and 5 new ones, **When** it is loaded, **Then** exactly these 15 are changed or added, and the answer says which.
3. **Given** a load that was interrupted at any point, also by a crash, **When** the file is loaded again, **Then** the shop is the same as after a load without an interruption.
4. **Given** a product where staff have written the description by hand, **When** a file without descriptions is loaded, **Then** the description stays.
5. **Given** two loads of the same file at the same moment, **When** both end, **Then** every product exists once.

---

### User Story 3 - See what went wrong (Priority: P2)

A file with 20,000 products has 3 mistakes, such as a colour that does not exist. The other 19,997 are loaded, and the
developer sees the line and the reason for each of the 3.

**Why this priority**: loading works without it, but real files have mistakes, and nobody finds them in 20,000 lines alone.

**Independent Test**: load a file with one mistake of each kind, and compare the answer with the mistakes.

**Acceptance Scenarios**:

1. **Given** a file in which 3 products have mistakes, **When** it is loaded, **Then** the others are saved, nothing of these 3 is saved, and the answer gives the line, the key and all problems of each.
2. **Given** a line that cannot be read at all, **When** the file is loaded, **Then** this line is named, and the lines after it are still loaded.
3. **Given** a load that has ended, **When** the caller reads the end of the answer, **Then** it says how many products were added, changed, unchanged and refused. Without this end, the caller knows that the load was interrupted.

### Edge Cases

- The same key is in the file twice: the second line is refused, and the answer names the first one.
- A variant is missing from the file: it stays as it is. To stop selling it, the file sets it to archived.
- A value of an option is missing from the file, such as "XL": it stays too. New options and values are added.
- The SKU of a variant has changed in the other program: the platform cannot know that it is the same variant. The product is refused if two variants would then have the same values, and staff change the SKU first.
- Staff have edited a value that is also in the file: the next load puts back the value from the file. A program that should not decide about a value leaves it out.
- Staff edit a product at the moment when it is loaded: no change of either side is lost, except where both write the same value. Then the later one counts.
- A product was archived by staff: a load does not change it or bring it back. The answer names it.
- A check of another module refuses a product: it counts as a mistake of this product.
- The caller has no permission: the file is refused before anything is read.
- The caller loses its permission during a load: the products from then on are refused.
- The file is empty: the load ends with zero products, and that is not a mistake.
- Two sources have the same product: it can have one key in each source.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: A caller MUST be able to send a file of any number of products in one request. Memory use MUST NOT grow with the values in the file.
- **FR-002**: Each product in the file MUST have a key of up to 200 characters, unique in its source. The platform MUST remember which product has which key, as in the table above.
- **FR-003**: A product in the file can have a type, a name, a description, attributes, options and variants, and can be set to active or draft. A new one MUST follow the same rules as one that is made by hand, and starts as a draft unless the file says otherwise.
- **FR-004**: A load MUST change only what the file contains. It MUST NOT remove a product, a variant, an option or a value because it is missing. The file can empty a description or an attribute, if it says so.
- **FR-005**: Variants MUST be found by their SKU. A SKU of another product MUST be refused.
- **FR-006**: A product that is already as the file says MUST NOT get a new version or an entry in the change log.
- **FR-007**: Each product MUST be saved fully or not at all. A mistake in one MUST NOT stop the others.
- **FR-008**: Loading a file again MUST be safe, also after an interruption or crash and at the same moment as another load. No key and no SKU MUST ever have two products.
- **FR-009**: The answer MUST give the line, the key, the ID and the result of each product while the load runs, and all problems of a refused one. It MUST end with the totals.
- **FR-010**: A load MUST need the permission to edit products, and use the same checks, change log and audit record as other edits. Callers MUST be able to find a product by its source and key.

### Key Entities

- **File**: products of one source, one on each line. It is not kept after the load.
- **Source**: the program that the products come from, with a short name such as `erp`.
- **Key**: the name of a product in its source. It belongs to exactly one product, and stays with it.
- **Result**: what happened to one product of the file: added, changed, unchanged or refused.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A file with 100,000 products is loaded into an empty shop in less than 10 minutes. Loading it again without changes takes less than 3 minutes.
- **SC-002**: While this file is loaded, the server needs less than 100 MB of additional memory, and other callers still read a product in less than 100 milliseconds.
- **SC-003**: In 100 loads that are killed at a random point and then sent again, the shop is always the same as after one load without an interruption.
- **SC-004**: While 5 callers load overlapping files and 5 others edit the same products, no key and no SKU has two products, and no edit of a value that is not in the files is lost.

## Assumptions

- **No background worker is needed.** The load runs while the file is being sent, and the answers come back at the same time. If the connection breaks, the caller sends the file again, and products that are already done are passed over quickly. Sending a file and coming back later for the result needs F8, and can be added then without a change to the file.
- **The file has one product on each line, as JSON.** A product with options and variants does not fit into one row of a spreadsheet. The admin or a small program can turn a spreadsheet into this file.
- **The file wins over staff** for the values that it contains. Otherwise the result would depend on who edited what and when, and nobody could predict it.
- **A load never archives what is missing from the file.** A broken export with half of the products would otherwise empty the shop.
- **Images, categories, markets and values in other languages are not included.** They get their own spec: C13 Load more than products, which this one adds to the map. Images from web addresses need F8 too, because fetching them is slow and can fail. C6 had expected them here.
- Trying a file without saving anything is F10 (dry run). Until then, a developer can load it into a test shop.
- Prices (P1) and stock (I1) will have their own ways to load many values, because they change much more often.
- A key cannot be moved to another product or removed yet.
- Reading the whole catalog as a file is not included. Callers use the list of products and the change log.
