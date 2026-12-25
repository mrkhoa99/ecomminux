# Data Model: Change Log

The kernel gets its own schema, `kernel`, set up before any module. The name `kernel` can then no longer be used by a module.

## `kernel.change`

| Column | Type | Notes |
|---|---|---|
| `id` | `bigint` identity, primary key | The entry's unique ID |
| `transaction` | `xid8`, default `pg_current_xact_id()`, indexed | Decides who can see the entry |
| `kind` | `text` | `<module>.<record>`, such as `catalog.product` |
| `record_id` | `bigint` | |
| `action` | `text` | Such as `created`, `edited`, `archived` |
| `saved_at` | `timestamptz` | When the entry was written, just before the save |

## `kernel.reader`

| Column | Type | Notes |
|---|---|---|
| `name` | `text`, primary key | |
| `kinds` | `text[]` | Empty means all |
| `state` | `text` | See below |
| `done` | `pg_snapshot` | Everything in it is finished |
| `until` | `pg_snapshot`, can be empty | The part being read now |
| `last_id` | `bigint` | The last finished entry in that part |
| `moves` | `bigint` | Goes up with every move, so a copy that lost its lock cannot move the reader |

## `kernel.server`

One row with the server's identity, to notice a restore on another server.

## States of a reader

```text
(new) -> must_rebuild -> rebuilding -> following
              ^              |             |
              +--------------+-------------+
     entries it needed were removed, a new kind was added, or the server changed
```

A new reader starts in `must_rebuild`, because the shop may already have data.
