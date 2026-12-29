# Contract: HTTP

## In a line of `POST /v1/admin/catalog/sources/{source}/products`

```json
{
  "key": "A-1001",
  "images": [
    {"address": "https://img.example.com/front.jpg", "text": "Front", "translations": {"fr": "Devant"}},
    {"address": "https://img.example.com/red.jpg", "linked_to": {"Colour": ["Red"]}}
  ]
}
```

The list is complete: an image that this source has brought before and that is not in the list is removed, when all others
are there. `"images": []` removes all of them. Images that staff have added stay.

| Problem | Field | Code |
|---|---|---|
| Not a web address, or too long | `images[0].address` | `invalid` |
| The same address twice | `images[1].address` | `repeated` |
| More than 100 images, also with those of staff | `images` | `too_many` |
| An option or value that the product does not have | `images[0].linked_to.Colour` | `unknown` |
| A wrong text or language | as in C6 | as in C6 |

## `GET /v1/admin/catalog/sources/{source}/missing-images`

Needs `catalog.view`. A list with pages.

```json
{
  "items": [
    {
      "id": "7", "product": "1", "key": "A-1001", "address": "https://img.example.com/red.jpg",
      "state": "failed", "code": "status", "message": "The server answered with the status 404"
    }
  ],
  "next": null
}
```

`state` is `waiting`, `failed`, or `removed` if staff have removed the image. `?state=failed` shows only these.

| Code | Meaning |
|---|---|
| `not_public` | The address does not lead to the public internet, and the operator has not allowed it |
| `status` | The server gave no file |
| `unreachable` | No answer, or it took too long |
| `redirects` | More than 5 redirects, or a wrong one |
| `invalid` | Not an address that can be fetched |
| `too_large`, `wrong_type`, `unreadable`, `required` | As for an upload in C6 |
| `archived` | The product was archived before the image arrived |
| others | As in `PUT /products/{id}/images` |

## Setting of the program

`ECOMMINUX_FETCH_FROM`: names or IP addresses of machines that are not public, separated by commas, such as
`erp.internal,10.0.0.5`. Only the program with the role `worker` or `all` uses it.
