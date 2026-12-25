# Data Model: Custom attributes

Schema `catalog`.

| Table | Columns | Rules |
|---|---|---|
| `attribute` | `id`, `code`, `name`, `owner`, `kind`, `unit`, `max_length`, `min`, `max`, `decimals`, `choices`, `required`, `public`, `archived`, `version` | `code` is unique, also among archived ones. `owner` is `product` or `variant` |
| `product`, `variant` | new: `attributes` | JSON, such as `{"material": "cotton"}`. Empty for existing rows |

`choices` is an ordered list of a code and a name. It is in the row of the attribute, so that both are always read together.

## Kinds

| Kind | Value in JSON | Rules that it can have |
|---|---|---|
| `text` | `"Soft"` | `max_length`: 1 to 10,000, which is also the default |
| `number` | `"1.25"` | `min`, `max`, `decimals`: 0 to 10, by default 10. `unit` |
| `yes_no` | `true` | none |
| `date` | `"2026-12-25"` | none |
| `choice` | `"cotton"` | `choices` |
| `choices` | `["cotton", "wool"]` | `choices` |

A rule that does not belong to the kind is refused.

## Limits

| Field | Rule |
|---|---|
| Code of an attribute or choice | 1 to 40 lowercase letters, digits or underscores. It starts with a letter for an attribute |
| Name | 1 to 100 characters. Two choices of one attribute cannot have the same name |
| Unit | up to 20 characters |
| Attributes that are not archived | 500 in the shop |
| Choices | 1 to 1,000 for each attribute |
| Several choices | each one once. They are saved in the order of the attribute |

## Changes

- `code`, `owner` and `kind` never change, and the API has no field for that.
- `name`, `unit`, `public` and `required` can always change, and so can names and order of choices.
- `max_length`, `min`, `max`, `decimals` and the list of choices can change if no saved value breaks them.
- An archived attribute can only be restored.

Changes of an attribute are recorded as `catalog.attribute`, with the action `created`, `edited`, `archived` or `restored`.
Changes of a value are recorded as an edit of the product. A reader that shows names, such as the product index (X1), must
follow both.
