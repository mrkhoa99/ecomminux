# Data Model: Filter counts

Nothing is stored. The answer has:

| Part | Content |
|---|---|
| `products` | the number of products in the list |
| `attributes` | public ones of the kinds yes or no, choice, choices, number and date that products of the list have, in the order in which staff added them |
| `options` | at most 50, the ones with the most common values first |

A value belongs to the products that fulfil every filter but the one for the same attribute or option.
