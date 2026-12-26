# Data Model: Load images

## Table `catalog.loaded_image`

| Column | Rule |
|---|---|
| `product_id`, `source`, `address` | together unique |
| `place` | in the list of the last load. Empty if it is no longer in the list |
| `wanted` | the text, the translations and the option values of the last load |
| `image_id` | the image of the product. Empty if it is not there |
| `asked_at` | when a job was added. Empty if none is waiting |
| `code`, `message` | why the last job has failed |

| State | `image_id` | `asked_at` | `code` |
|---|---|---|---|
| there | set | empty | empty |
| waiting | empty | set | empty |
| failed | empty | empty | set |
| removed by staff | empty | empty | empty |

A load adds a job for failed and removed ones, and for those that have been waiting for more than a day.

## Fields of an image in a line

| Field | Rule |
|---|---|
| `address` | starts with `http://` or `https://`, up to 2,000 bytes, once in a line |
| `text`, `translations` | as in C6 |
| `linked_to` | names of values by the name of their option. Capital letters do not count |

## Changes

| Entry in the change log | Action |
|---|---|
| `catalog.product` | `images_changed`, when an image arrives or goes |
