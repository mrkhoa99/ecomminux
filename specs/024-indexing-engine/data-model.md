# Data Model: Indexing engine

## Table `kernel.index_state`

| Column | Rule |
|---|---|
| `id`, `name` | such as `search.products` |
| `slot`, `version`, `switched_at` | the complete place, its version, and when it was completed. Empty before the first time |
| `building`, `building_version`, `began_at` | the place that is being filled. Empty if none |
| `after_id` | the last record of the rebuild |
| `written` | how many records the rebuild has written |
| `wanted` | an operator has asked for a rebuild |
| `worker` | goes up when a worker takes the index |

| State | Meaning |
|---|---|
| `waiting` | no worker has begun |
| `building` | the first time. It cannot be read yet |
| `rebuilding` | it is read, and built again |
| `ready` | complete |

## Changes

| Entry in the change log | Action |
|---|---|
| `kernel.index` | `switched`, when readers change to the new place |
