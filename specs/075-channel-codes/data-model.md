# Data model: Channels by their code

## `catalog.market`

| Column | Meaning |
|---|---|
| `rest` | New. Is it for all countries that no other market has? True for at most one |
| `currency` | Can change while no module has an amount in it |

## First rows of a new shop

| Table | Row |
|---|---|
| `catalog.market` | `default`, "Default", `USD`, no countries, `rest`, closed, offers everything |
| `catalog.channel` | `default`, "Default", in this market, closed |
| `catalog.language` | `en`, "English", main |

The group `general` is already there. No table gets the code of a channel instead of its ID.
