# Research: Response cache

## 1. What is kept

**Decision**: the finished JSON of an answer. A kept page needs no database at all.

- *The rows of a query*: the rest of the work, such as the images, would still be done for each visitor.

## 2. What a page depends on

**Decision**: each page has these tags. `C` is the channel, and `K` the category. Pages without a category have the tag without `:K`.

| Tag | On which pages | Cleared when |
|---|---|---|
| `search.product:P` | those that show product P | its name changes |
| `search.products:C:K` | all of this channel and category | a product comes or goes |
| `search.places:C:K` | those in the order of staff | a product gets another place |
| `search.names:C:K` | those sorted by name, or with words | a name or SKU changes |
| `search.filters:C:K` | those with filters, and the numbers of the filters | an attribute or option changes |
| `search.products` | all | a rebuild is complete |
| `catalog.images:P` | those that show product P | its images or their copies change |
| `catalog.channel:C` | all of this channel | it or its market opens or closes |
| `catalog.languages` | all | a language is added, edited or removed |
| `catalog.attributes` | those with filters, and the numbers of the filters | an attribute or its translation is edited |
| `catalog.words` | the numbers of the filters | a translation of an option is edited |

A tag for each product alone would not be enough: a product that is new on a page is not among its tags. One tag for each category would be
right, but a new name would also clear the pages of the category that do not show it.

- *Remember the filters of each page, and test every changed product against them*: more exact, but it would be a second search engine, in Rust.

## 3. How a write knows what is different

**Decision**: it reads a short form of the old rows before it replaces them, and the same of the new rows afterwards. Only the difference is cleared.
Many edits, such as a new description, change nothing that a list shows. Only the place that is read is compared, so a rebuild is as fast as before.

- *The actions in the change log*: they say that a product was edited, but not what shoppers see of it.

## 4. Nobody gets the answer of somebody else

**Decision**: the function of a shared endpoint gets the input and the database, but not the caller. So it cannot use the caller by mistake. The name of an
answer is the whole address with all fields.

## 5. Old versions of the program

**Decision**: no answer is given for longer than 10 minutes. During an update, the old version still runs and clears nothing. The limit also
ends every mistake that a module makes with its tags.

## 6. Browsers

**Decision**: `ETag` with `Cache-Control: public, no-cache`. A client may keep the answer, but must ask each time. That is one short answer
without content.

- *`max-age`*: saves the question, but nobody could clear the copies in browsers.

## 7. Results

On a laptop, with PostgreSQL in a container.

| Criterion | Result |
|---|---|
| SC-001 | three shops with random edits and rebuilds: 3,600 kept pages, all equal to new ones |
| SC-002 | with 100,000 products, half within 0.014 ms, 99% within 0.07 ms. Before: half within 6.5 ms, 99% within 287 ms |
| SC-003 | with 20 categories and one new name, the pages of the 19 others stay |
| SC-004 | the index has an edit after 5.6 ms instead of 5.0 ms, which is 12% more. For 10,000 products at once, 14% more. A rebuild is as fast as before |
