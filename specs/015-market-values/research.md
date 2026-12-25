# Research: Market-specific values

## 1. One row for each product, place and language

- **Decision**: a row holds the name, the description and the attributes together. It is exactly what one request changes, so it can have one version.
- Only what differs is saved. A shop with 5 languages has up to 5 rows for a product, and not 5 for each channel.
- **Not chosen**: one row for each field. A product with 50 attributes in 5 languages would have 250 rows, and a request would need a version for each field.
- **Not chosen**: the special values inside the row of the product. Every translation would then change the version of the product and stop other editors.

## 2. Decide when reading

- **Decision**: one query loads the normal values and at most 5 rows of special ones. Plain code without a database then picks the first value for each field, so all combinations can be tested.
- A list of a channel needs only names, so the database picks them there, and only for the rows of the page. The tests compare both ways, because the same rule is written twice.
- **Not chosen**: saving the result for each channel and language. A change of one normal name would write hundreds of rows. The index (X1) is the place for this.

## 3. The main language

- **Decision**: values in the main language are saved without a language, like the normal values. A shop without any language works in the same way, and adding the first one changes no value.
- The first language that staff add is the main one.
- Changing it later only corrects which language the normal values are in. It never moves texts. It is refused while there are values in another language.

## 4. Versions

- **Decision**: the version of a row comes from one counter for all rows. A row without values is deleted.
- If each row counted from 1, this could happen: staff read version 1, somebody takes the values back, somebody else saves new ones with version 1, and staff overwrite them without noticing.
- A request without a version means "there was nothing when I read". If there is something now, it is refused.

## 5. Changes at the same moment

- **Decision**: saving takes the lock of the product, then the shared lock of the attributes, then a shared one for languages. An edit of a product takes the first two in the same order, so callers cannot wait for each other in a circle.
- Staff and a translator can wait for each other for a few milliseconds, but are not refused.
- A change of a language waits until nobody saves special values, as with attributes (C2).
- The checks that count values for attributes and types (C2, C10) also count the new table.

## 6. Other modules

- **Decision**: a new place, `catalog.before_save_special_values`, with the product, the place, the language and the values after the change.
- **Not chosen**: `catalog.before_save_product` with the product as the reader would see it. A module could not notice that these are not the normal values, and might save them as such.
- So a module that checks names must use both places. The new guide says this.

## 7. Codes of languages

- **Decision**: a language with 2 or 3 letters, then optionally a script such as `Hant`, then optionally a country such as `BR` or an area such as `419`. The case is corrected: `pt-br` is saved as `pt-BR`.
- Codes with 2 letters are checked against the full list of ISO 639-1, because `jp` for `ja` and `cz` for `cs` are common mistakes. Those with 3 letters are not, because there are thousands.
- Clients send the code and not an ID, because a code is what a web page already has.

## 8. Results

Measured on 2026-12-25 with a release build, 100,000 products with 50 attributes each, 10 markets, 50 channels, 5 languages
and 1,000,000 rows of special values.

| What | Goal | Result |
|---|---|---|
| One product for a channel and language | 50 ms | normally 2 ms. 48 ms for the first one, on a new connection |
| A page of a channel with names in a language | 200 ms | 16 ms, the slowest of 1,000 for each of two channels |
| A page of products without a name in a language | | 1 to 34 ms, or 65 ms if almost none is missing |
| Save special values | | 23 ms at most |
| Make a rule of an attribute stricter | 5 s (C2) | 0.07 s |
| Remove a language | | 0.09 s |
