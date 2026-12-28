# Data Model: Request limits

Nothing is saved. In memory, each copy has for each sender:

| Field | Meaning |
|---|---|
| Address | IPv4, or the first 64 bits of IPv6 |
| Left | How many requests it can send now, at most a sixth of the limit for a minute |
| At | When this was true |
| Places | How many more requests can be answered at the same time |
