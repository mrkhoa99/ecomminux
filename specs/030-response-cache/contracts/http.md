# Contract: Response cache

`GET /v1/search/products` and `GET /v1/search/filters` have the same input and output as before. New are these headers of a good answer:

| Header | Value |
|---|---|
| `ETag` | the mark of the answer, such as `"5f1c…"` |
| `Cache-Control` | `public, no-cache`: may be kept, but ask before each use |

With `If-None-Match` and the same mark, the answer has the status 304 and no content. Errors have no mark, and nobody may keep them.

## For modules

```rust
Endpoint::shared_list("/products", list_products)
Endpoint::shared_read("/filters", filters_of_list)

async fn list_products(read: SharedRead<ListProducts>, page: PageRequest) -> Result<Page<ListedProduct>, CommandError> {
    read.depends_on("search.products");
    …
}
```

A shared endpoint is always public. Its function does not get the caller. An answer without any tag is an error.
