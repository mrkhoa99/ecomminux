# Research: Bulk changes

Measured on 2026-12-26 on a development computer, with a PostgreSQL that really saves to the disk.

## 1. One request with a stream of lines

- **Decision**: the client sends the file as the body of one request. The server reads one line after the other, and streams a result for each line in the same order.
- No transaction is open while the server waits for the client (constitution, principle III).
- An interrupted load needs no clean-up. The client sends the file again.
- **Not chosen**: requests with up to 1,000 products each. Every client would have to split files, count lines and repeat parts.
- **Not chosen**: keep the file and work on it later. This needs the background worker (F8).

## 2. Clients that do not read while they send

- **Tried** with a file of 100 MB and 200,000 lines, in two ways: the server waits when the client does not read the results, or it keeps the results in memory.

| Client | The server waits | Results kept in memory |
|---|---|---|
| curl, PHP, Node (`fetch` and `http`) | works | works |
| Python (`http.client`), Ruby (`net/http`) | **hangs**: both sides wait for each other | works |

- **Decision**: results wait in memory, up to 32 MB. This is enough for about 400,000 lines without mistakes. After that, the server waits, and ends the load if the client reads nothing for 60 seconds.
- So the memory depends a little on the number of lines, but not on what is in them. The spec allows this.

## 3. One command for each product

- **Decision**: `LoadProduct` finds the product by its key or SKUs, works out the changes, and then uses the same code as `CreateProduct` and `EditProduct`. So all rules, hooks, the change log and the audit record are the same.
- Four products are saved at the same time, for all loads of a server together. The pool has 10 connections, so other callers always get one.

| Products at the same time | New products with 6 variants per second |
|---|---|
| 1 | 425 |
| 2 | 650 |
| **4** | **721** |
| 8 | 846 |

- 100,000 products then need about 2.5 minutes. The goal is 10.
- Two lines with the same SKU never run at the same time, so the first one in the file always wins.

## 4. Passing over unchanged lines

- **Decision**: the table of keys has a fingerprint of the last loaded line, and the version of the product after it. If both are still the same, the product is as the file says, and no command runs. If staff have edited the product, its version is different, and the command runs.
- One read checks 100 lines. 100,000 lines took 0.5 seconds.
- **Not chosen**: run the command for every line. It would be fast enough, but would write 100,000 entries into the audit record every night, which say only that nothing happened.
- The permission is checked again for each group of lines.
- If only something else has changed, such as an attribute that is archived now, an unchanged line is still passed over. Nothing is written, so nothing can be wrong.

## 5. Two loads of the same product

- The first load of a key looks for the product, and then locks it or its new SKUs in the order that edits use. After it has the locks, it looks again. If the answer is different now, the command starts again.
- The key is the primary key of its table, and each product can have only one key in a source. So the database refuses a second product, whatever happens.

## 6. When something is not the fault of the line

- If the database is away or busy, the server tries the line again for up to 30 seconds. Saving a line twice is safe, so this is also right when the result is unknown.
- After that, the load stops, and the last line of the answer says so. It does not refuse all lines that are left.
- When the client leaves or the server stops, the product in work is saved fully or not at all.

## 7. Names that differ only in capital letters

- C1 treats "Red" and "red" as the same value, and "TS-1" and "ts-1" as the same SKU. A load does this too, and keeps the way in which the shop writes them. Staff can rename them, and the next load does not undo that.

## 8. Results

Measured on 2026-12-26 with a release build, over HTTP, and a PostgreSQL that really saves to the disk. The file has
100,000 products with 6 variants each, and 90 MB. The client is Python, which reads the answer only at the end.

| What | Goal | Result |
|---|---|---|
| Load the file into an empty shop | 10 minutes | 2 minutes 56 seconds |
| Load it again without changes | 3 minutes | 3.3 seconds |
| Additional memory of the server | 100 MB | 23 MB |
| Read a product during a load | 100 ms | normally 3 ms. In the first measurement, the slowest of 2,885 reads took 138 ms. In a second one, all 7,849 were ready in 43 ms |

- **SC-003**: 100 loads were interrupted at a random point, half by the client and half by killing the server. 64 of them
  were hit in the middle. After sending the file again, every product had exactly one new version for each file.
- **SC-004**: 5 loads and 5 editors made 1,774 changes from files and 1,283 by hand on 40 products. Every edit was still
  there, and no key and no SKU had two products.
- **Deliberate breaks**: 32 places were broken on purpose. The tests noticed 26 at first, and all 32 after more tests.
- **A race that these tests found**: the key and the SKUs were searched one after the other. If another load added the
  product between the two, its line was refused, although it was the right product. Now one query looks for both.
