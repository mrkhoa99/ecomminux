# Data Model: Search and filters

The index `search.products` has version 2. All new columns have a default, so that a program with version 1 can go on.

## Table `search.product`

| New column | Rule |
|---|---|
| `words` | the words, up to 100 characters each, of the name and of the SKUs of the variants for sale |
| `sort_name` | the first 100 characters of the name, without accents and in small letters |
| `filters` | `code=value` for each public attribute of the kinds choice, choices, and yes or no. An attribute with several choices has one for each. Numbers and dates are compared in `attributes` |

## Table `search.variant`

| New column | Rule |
|---|---|
| `filters` | the same for its attributes, and `option=value` for its options, in small letters |

The two parts are separated by a control character, which no name can have. An attribute and an option with the same name
differ in the first character.
