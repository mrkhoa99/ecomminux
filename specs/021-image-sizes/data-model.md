# Data Model: Image sizes

## File (`kernel.file`)

| Field | Rule |
|---|---|
| `copy_of` | the original. Empty for a file that somebody has sent, and after the original was removed |

A copy has one use, and this is its original.

```text
sent, unused ──last step of the job──▶ copy of an image ──original removed──▶ unused ──clean-up──▶ gone
      └──────────────crash, clean-up after a day────────────────────────────────────────────────────▲
```

New copies replace the ones before, which are then unused. Their addresses work for one more day.

## Image (`catalog.product_image`)

| Field | Rule |
|---|---|
| `copies_asked` | the `RECIPE` for which a job was added. 0 for none |

## Jobs

| Kind | Input | Places | Added by |
|---|---|---|---|
| `catalog.make_copies` | `file` | 2 | the follower, for changed products |
| `catalog.make_old_copies` | `file` | 1 | the first run of the follower |

## Change log

`catalog.product` with the action `image_copies_made`, for each product with the image. Nothing if no copies were made.
