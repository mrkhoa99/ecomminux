# Data model: Imports in the background

All tables are in the schema `import`.

## `saved`

| Column | Meaning |
|---|---|
| `id`, `name` | The name is unique |
| `load` | The name of the command, such as `catalog.load_product` |
| `fields` | The fields of the address, such as `{"source": "erp"}` |
| `address` | The web address, encrypted |
| `nightly` | Does it run every night? |
| `caller` | Who saved it last, with the ID of the access key. It runs with their permissions |
| `machine` | From the address, to show it |
| `version` | Against two changes at the same time |

## `import`

| Column | Meaning |
|---|---|
| `id`, `saved` | `saved` is empty for an uploaded file |
| `load`, `fields`, `caller`, `address` | As above, copied at the start |
| `file` | Empty until it is fetched, and after it is removed |
| `state` | `waiting`, `fetching`, `running`, `done`, `cancelled` or `failed` |
| `cancel` | It must stop soon |
| `line`, `percent` | The last line that is done, and how much of the file |
| `job` | The job that works on it now |
| `added`, `changed`, `unchanged`, `refused` | The totals up to this line |
| `code`, `reason` | Why it failed |
| `created_at`, `began_at`, `moved_at`, `ended_at` | |

At most one import of each `load` is `fetching` or `running`.

## `fresh`

| Column | Meaning |
|---|---|
| `import`, `line` | Together the key |
| `result` | What the line did. Saved together with it, and deleted when `import.line` has passed it |

## `refused`

| Column | Meaning |
|---|---|
| `import`, `line` | Together the key |
| `key`, `code`, `detail`, `problems` | As in the answer of a load |
