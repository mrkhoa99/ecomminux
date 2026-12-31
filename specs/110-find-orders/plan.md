# Plan: Find orders and their sums

- More filters for `GET /v1/admin/sales/orders`, and one new address, `GET /v1/admin/sales/sums`. No new permission.
- **One question instead of many reports.** Whoever asks chooses the days and the groups. The words for groups are a fixed list, and no text of a request gets into the SQL.
- **The database adds up**, in the smallest unit of the currency. The program only shows the result.
- **Days**: an index finds the times, with one more day at each end, and then the local day of the order decides.
- Orders from before the time zone was saved get the one of their channel, over the API of `catalog`.
- `humantime` checks the days. The workspace has it already.

**Constitution**: one module, exact money, currencies never mixed, one migration with only indexes, the same path for people and agents.
