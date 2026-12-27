# Research: Categories

Checked on 2026-12-25 with a throwaway database (PostgreSQL 18): 5,000 categories and 100,000 products in 300,000 places,
100,000 of them in one category. Half of the products were archived.

## 1. The tree

- **Decision**: each category has the ID of its parent. The whole tree is read at once and put in order in memory.
- Reading all 5,000 categories took 6 ms, so nothing has to be saved twice, such as the path or the level.
- **Not chosen**: a saved path, such as `1/5/20`. Moving a branch must then change everything inside it.

## 2. Two moves at the same moment

"A into B" and "B into A" are both fine alone, and make a loop together.

- **Decision**: every change of the tree takes a lock on the table `category`, and then loads the tree. Changes run one after another. Reads and changes of products do not wait for this lock.
- Staff change the tree rarely, so waiting for a few milliseconds is no problem.

## 3. The place of a product

- **Decision**: a place is a whole number, and new products are 2^40 apart. To put one between two others, take the number in the middle.
- In the category with 100,000 products, moving one took 2 ms.
- After about 40 products at exactly the same spot, no number is left. Then the next 1,000 products are spread out again, which took 14 ms. If that is not enough, twice as many.
- **Not chosen**: the numbers 1, 2, 3. Moving one to the top took 0.64 s, because all others change too.

## 4. Two changes of the same category at the same moment

- **Decision**: a change of its products locks the row of the category, and then reads the places. Other categories do not wait.
- Then it locks its products in the order of their IDs, as every command does. Without this, adding products locked them in the order of the request, and could wait in a circle with a change of the offers of the same products.
- Deleting or editing the category needs the same row, so it waits too. After a delete, the next caller gets "not found".

## 5. Lists of products

| What | Time |
|---|---|
| First page of 100,000, after 50,000 archived ones | 32 ms |
| A page near the end | 0.4 ms |
| A page of the largest branch, each product once | 22 ms |
| A page of a small branch | 5 ms |

- The products of one category come in their places. Those of a whole branch come by product ID, because a product can have a different place in each category.
- The first page is slower with more archived products before it. If a real shop gets near the limit, the product index (X1) solves it.

## 6. The version of a category

- An edit of the name, description or visibility needs the version, as with products. A move does not: it says where the category goes, and is checked against the newest tree.
- Placing products changes no version. The request names only what changes, so two callers do not overwrite each other.

## 7. Results

Measured on 2026-12-25 with a release build, 5,000 categories and 100,000 products in one of them. Half of the products
were archived.

| What | Goal | Result |
|---|---|---|
| Read the whole tree | 200 ms | 42 ms |
| A page of the products of one category | 50 ms | 27 ms, the slowest of 500 |
| A page of the largest branch | 500 ms | 29 ms, the slowest of 500 |
| Move one product to the same spot, 100 times | 50 ms | normally 1.6 ms, at most 37 ms |
| Move a branch of categories | | 5 ms |

The slowest move is the one that spreads out the next 1,000 products.
