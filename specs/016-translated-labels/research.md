# Research: Translated labels

## 1. One word list for options

- **Decision**: one row for each option name, value and language. Products are not touched, so one request translates "Red" in all of them, and nobody who edits a product has to wait.
- **Not chosen**: options that all products share. This would change C1 and every product, and staff could no longer rename an option in one product.
- **Not chosen**: a translation on each option of each product. 5,000 T-shirts would need "Red" 5,000 times.

## 2. Which words are the same

- **Decision**: PostgreSQL compares words, always with `lower(... COLLATE pg_unicode_fast)`. This gives the same result in every database, whatever its settings are.
- The usual `lower` depends on the settings of the database. In a test, it differed from our Rust code for 1,486 of the 1,513 characters that have a lower case.
- `pg_unicode_fast` differed for 48, all in rare or historic scripts. So words are never compared in Rust, and there is only one rule.
- It needs PostgreSQL 18, which the project already uses.

## 3. Categories and attributes

- **Decision**: one row for each category or attribute and language, with its own version. The choices of an attribute are in the row of the attribute, because staff translate them together.
- The version comes from one counter, as in C5. So a translation that was taken back and saved again never has an old version.
- **Limits**: a translation can be as long as the text that it translates. Two categories next to each other can have the same translation, as option values can. Otherwise, moving a category could fail because of a language that the caller does not read.
- An archived attribute cannot be translated until it is restored, because it cannot be edited either.

## 4. Changes at the same moment

- **Decision**: each command locks what it translates, and then the languages, as C5 does.
- A category: its row. Deleting it waits, and then deletes its translations too.
- An attribute: its row. Removing a choice changes the row first, so it waits, and then takes the translations with it. The lock of all attributes (C2) is not needed, so nobody who edits products has to wait.
- Words: the whole word list. Saving 500 words takes milliseconds, and two callers with the same words in another order cannot wait for each other in a circle.
- The languages come last everywhere, so there is no circle with special values either.

## 5. Where a reader gets labels

- **Decision**: categories and attributes are read as before, with `language` added. Their names are then in this language.
- `GET /products/{id}/values`, which gives a reader the values of a product since C5, also gives its options and the labels of its attributes. A client needs one request for a page.
- `GET /products/{id}` stays as it is, because staff use it to edit.
- The list of a channel has only the names of products and no labels, so it does not change.

## 6. Labels without a translation

- **Decision**: one list for all kinds of labels: first categories, then attributes with their choices, then words. An agent can work through it until it is empty.
- The words are counted when somebody asks. **Not chosen**: a counter for each word. Every new product would then change the counter of "Size", and callers would wait for each other.
- Measured in a trial with 100,000 products, 1,800,000 option values and 72,000 words:

| Query | Nothing translated | All but one word translated |
|---|---|---|
| Look for missing words, then count | 0.5 s | stopped after more than 4 minutes |
| Count each word first, then look for missing ones | not measured | 0.9 to 1.1 s |

- So words are counted first, in a step that PostgreSQL cannot reorder (`MATERIALIZED`).
- The finished query first took up to 1.2 s. Two changes made it faster: options of archived products are left out before the values are read, and PostgreSQL does not compile this query (`jit = off`), which took 0.26 s.
- **Not chosen**: an index over all words. The query would still read one entry for each word, and every new product would write more.

## 7. The change log

- **Decision**: a translated category or attribute appears as itself, with the action `translated`. Each word is a record of its own, `catalog.word`. A program that keeps a copy then reads only what changed.

## 8. Results

Measured on 2026-12-26 with a release build, 100,000 products, 1,801,000 option values, 51,514 words, 5,000 categories and
5 languages.

| What | Goal | Result |
|---|---|---|
| One product with its labels in a language | 50 ms | normally 2 ms. 36 ms for the first one, on a new connection |
| The largest product, with 1,000 option values | 50 ms | 5 ms |
| A page of a channel | 200 ms | 3 ms at most |
| All 5,000 categories in a language | | 10 ms |
| Missing labels, if all but one word is translated | 1 s | normally 0.64 s, 0.80 s at most |
| Missing labels, if half or nothing is translated | 1 s | 0.66 s at most |
| Translate a word that 100,000 products use | | 37 ms |
| Translate 500 words | | 35 ms |
