# Data Model: Translated labels

Schema `catalog`.

| Table | Columns | Rules |
|---|---|---|
| `category_label` | `category_id`, `language_id`, `name`, `description`, `version` | One row for each category and language. Deleted with its category |
| `attribute_label` | `attribute_id`, `language_id`, `name`, `choices`, `version` | One row for each attribute and language. `choices` has a text for the code of each translated choice |
| `word` | `id`, `language_id`, `option`, `value`, `option_key`, `value_key`, `text`, `version` | One row for each word and language |

- `language_id` is never the main language.
- `name` and `description` are empty (`NULL`) without a translation. A row without any translation is deleted.
- `version` comes from the sequence `label_version`, so a number is never used twice.
- In `word`, `value` is `NULL` for the name of an option. `option_key` and `value_key` are the lower case of both, calculated by PostgreSQL. `value_key` is then empty. Together with the language, they are unique.

## Which text counts

The translation into the language of the reader. If there is none, the text in the main language.

## Limits

| Field | Rule |
|---|---|
| Name of a category, an attribute or a choice | the same as for the name in the main language |
| Description of a category | the same as for the description in the main language |
| Name of an option, value, and their translations | 1 to 100 characters |
| Words in one request | 1 to 500, each only once |

## Changes

| Entry in the change log | Actions |
|---|---|
| `catalog.category` | `translated`. The version of the category stays the same |
| `catalog.attribute` | `translated`. The version of the attribute stays the same |
| `catalog.word` | `translated`, `removed` |
