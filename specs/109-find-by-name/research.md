# Research: Staff find products by name

- **PostgreSQL did not use the index at first.** It took the function for words as almost free, and read all names (190 ms if nothing was found). With its real cost, it takes 8 ms.
- With 100,000 products, half of them archived: `product` (all fit) at most 43 ms for each page, `product 7777` 14 ms, and a word that does not exist 8 ms. Measured with a program that is not optimized.
- Three deliberate mistakes were noticed: any word is enough, only whole words, and the type is ignored.
