# Sell downloads

This guide is for staff who sell files, such as books and music, and for people who build a storefront.

## Add files to a product

**1. Create a variant** with `"delivery": "download"`, as for every other product.

**2. Send each file.** The key needs `download.edit`. The answer has its `id`:

```bash
curl -X POST http://127.0.0.1:4000/v1/admin/download/files/product_file \
  -H "Authorization: Bearer $KEY" -H "File-Name: book.pdf" --data-binary @book.pdf
```

**3. Give them to the variant** within a day, with the same key:

```bash
curl -X PUT http://127.0.0.1:4000/v1/admin/download/variants/7 \
  -H "Authorization: Bearer $KEY" -H "Idempotency-Key: book-1" -H "Content-Type: application/json" \
  -d '{"files": ["12"], "downloads": 5, "days": 30}'
```

- `downloads` is for each file and each piece that was bought. `days` begin when the order is confirmed. Leave one out for no limit.
- For a later change, read the variant with `GET`, and send its `version` and the complete list.
- **New limits are only for new orders.** Old orders keep theirs.
- **New files are for everybody**, also for old orders, and each new file has its own count. So you can correct a mistake in a book. A file that you take out is gone for all buyers.

Do step 3 before you put the product on sale. Otherwise, buyers find an empty list until you do.

## Help a buyer

```bash
curl -H "Authorization: Bearer $KEY" http://127.0.0.1:4000/v1/admin/download/orders/12/files     # with `download.view`
curl -X POST http://127.0.0.1:4000/v1/admin/download/orders/12/renewal \
  -H "Authorization: Bearer $KEY" -H "Idempotency-Key: renew-12-1" -H "Content-Type: application/json" -d '{}'   # with `download.renew`
```

The first shows what is left, and when each download was started. The second lets all limits of the order begin again, from now.

## Money

- Nothing can be downloaded before the shop has the money. If the provider only holds it, the first download takes all of it, as the first
  [parcel](send-parcels.md) does.
- If a buyer never downloads and nothing is shipped, held money is not taken. [Take it yourself](refund-a-payment.md), or use a method that takes it at once.
- When you [cancel an order](cancel-an-order.md), its downloads end at once. When you refund only a part, they go on. After a full refund, no new one starts.

## For a storefront

**1. Show the files** of an own order. The list is empty until the order is confirmed:

```bash
curl -H "Visitor: $GUEST" http://127.0.0.1:4000/v1/download/my-orders/K7M-2QX-94T/files
```

**2. Start a download** when the buyer clicks. Only this counts:

```bash
curl -X POST http://127.0.0.1:4000/v1/download/my-orders/K7M-2QX-94T/files/12/download \
  -H "Visitor: $GUEST" -H "Idempotency-Key: 12-1" -H "Content-Type: application/json" -d '{}'
```

**3. Read the `address`** from the answer, with the same `Visitor`:

```bash
curl -H "Visitor: $GUEST" -o book.pdf http://127.0.0.1:4000/files/3f0c...
```

- The address works for 24 hours, as often as needed, and also for a part (`Range`). Starting the same file again in this time does not count.
- A link in a page cannot send the `Visitor`, so let your server read the file and pass it on.
- With 409, show the `detail`: not paid yet, the days are over, or no download is left.

## For modules

Follow `download.start` in the [change log](follow-changes.md). Each counted download comes once.
