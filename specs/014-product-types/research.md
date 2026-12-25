# Research: Product types

## 1. Two changes at the same moment

- **Decision**: a change of a type takes the lock of C2 that keeps out changes of attributes and saves of values. A save of a product with a type or with values already shares that lock.
- So a type, its attributes and the values cannot disagree. C2 measured the lock: 6 to 12 ms under load.

## 2. How a type names its attributes

- **Decision**: a list of codes in the row of the type. Codes never change, and attributes are never deleted, so the list cannot point to nothing.
- **Not chosen**: a table with one row for each attribute of a type. It would only be read as a whole.

## 3. Taking an attribute out of a type

- **Decision**: refused while products have a value, as with a stricter rule in C2. One statement counts the products of the type and their variants.
- **Not chosen**: hide the values, as for archived attributes. Then two different reasons could hide a value, and nobody would know which one.

## 4. Archived attributes and another type

Values of archived attributes are hidden, but still saved. If a product gets another type without that attribute, and the
attribute is restored later, the product has a value that its type does not have.

- **Decision**: a change of the type also looks at hidden values, and is refused. To go on, staff restore the attribute, remove the value, and archive it again. This is rare.

## 5. Results

Measured on 2026-12-25 with a release build and 100,000 products of one type, each with 3 variants.

| What | Goal | Result |
|---|---|---|
| Take out an attribute that all products have (refused) | 5 s | 0.12 to 0.14 s |
| Take out an attribute that all variants have (refused) | 5 s | 0.13 to 0.14 s |
| Take out an attribute that nobody has | 5 s | 0.14 s |
| A page of 100 products of the type | 50 ms | 0.7 ms. The first one, with a new database connection, 34 ms |

In the race test, 10 callers saved 1,000 products while the attribute was added and taken out all the time. In one run it
was taken out 22 times, refused 17 times, and 5 saves were refused. No product had a value that its type does not have.
