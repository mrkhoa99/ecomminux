# Research: Load more than products

## 1. One line or several files?

**Decision**: more fields in the line of the product.

- Everything of a product is saved together, and nobody sees it half.
- *A file for each kind*, such as one with categories and keys: the order of the files matters, and a product can be on sale before its categories are there.

## 2. How are categories named?

**Decision**: by the path of their names, as a list: `["Clothes", "T-shirts"]`.

- Other programs do not know our IDs. Names are unique next to each other (C3), so a path means one category.
- *A text such as `Clothes > T-shirts`*: names can have any character, also `>`.
- *Keys for categories, as for products*: safer when names change, but somebody has to enter them first. Can be added later.

## 3. How are they saved?

**Decision**: `tx.run` with `PlaceProducts`, `SetOffers` and `SetSpecialValues`, and only if something is different.

**Order of the locks**: `PlaceProducts` locks the category, and then the new row needs the product. A load that locks the
product first would wait in a circle with it. So the load locks its categories first, in the order of their IDs, and then
the product. It takes only those where the product must be added or removed, so that a file that is loaded again never
waits for a category.

## 4. How is an unchanged line passed over?

C7 passes over a line if its fingerprint and the version of the product are the same. But categories, settings and special
values do not change this version.

**Decision**: a **stamp** in `product_key`: a fingerprint of the categories, settings and versions of special values of the
product, and of the names and parents of all categories. If it is another one, the line is loaded in full. That is always
right, and only slower. Lines without the new fields do not look at it.

- *Loading such lines always in full*: 100,000 lines would take minutes each night.
- *Counting up the version of the product*: staff who edit the name would get a conflict when somebody moves it to a category.

## 5. Results

Measured on a laptop on 2026-12-26, without HTTP, with 5,000 categories. Each product has 2 categories, 2 languages and 1
market.

| What | Result | Limit |
|---|---|---|
| 20,000 new products | 2 min 45 s | 5 min |
| The same file again | 0.8 s | 30 s |
| Again after somebody has changed a category | 51 s | none |

After any change of a category, all lines with places are compared once more, because a path can mean another category.

**A change during a load.** A line that has nothing to do for a category does not lock it. Staff can take the product out
between the look and the save, and the stamp would then hide it from the next load. So the places are looked up once more
after the stamp is saved. If something is different, the line is tried again.
