# Open a shop to the internet

This guide is for whoever runs the servers. It says what must be in front of the platform, and how one sender cannot slow down the others.

## Put a proxy in front

The platform does not encrypt connections. A proxy such as nginx or Caddy, or the load balancer of your provider, must do this. It must also close connections that
send nothing.

Open only the public address (`ECOMMINUX_LISTEN`). The operator address (`ECOMMINUX_OPS_LISTEN`) must stay private.

## Name your proxies

Behind a proxy, all requests come from one machine. The proxy says in the header `X-Forwarded-For` who has sent them. The platform believes only machines that you name:

```bash
export ECOMMINUX_PROXIES=10.0.0.5,10.1.0.0/16
```

- Without the setting, only the same machine is believed (`127.0.0.1` and `::1`).
- **If you forget it, all shoppers have the limit of one**, and get the answer 429 when many come. The log then says once that a machine sends `X-Forwarded-For` and is not named.
- If there are several proxies one after the other, name all of them.
- Never name machines that are not yours. They could pretend to be anybody.
- **A storefront that runs on a server** is a proxy too. Name it, and let it send the address of the shopper in `X-Forwarded-For`.

## The limits

Each network address has two limits. They are on without a setting:

| Setting | Without it | What happens above it |
|---|---|---|
| `ECOMMINUX_REQUESTS_PER_MINUTE` | 3000, and 500 of them at once | 429 with the header `Retry-After` |
| `ECOMMINUX_REQUESTS_AT_ONCE` | 8 | The others wait, for up to 10 seconds. Then 429 |

- Registering, signing in, and asking for or choosing a new password count as 50 requests each. So these are 60 in a minute.
- 0 switches a limit off, for example for a load test.
- Each copy of the program counts for itself. With 4 copies, a sender can do up to 4 times as much.
- A program that loads many products should [send a file](load-products.md), which is one request.

`GET /status` at the operator address shows how many requests were refused:

```json
"limits": {"senders": 12, "refused": 0}
```

If this number grows while nobody attacks the shop, look first whether all proxies are named.

## What this does not stop

An attack from many thousands of machines needs a service in front of the shop, such as the one of your provider.

## For developers

An endpoint that needs much work, or where somebody could guess a secret, can count as several requests:

```rust
Endpoint::command::<AskReset>(Method::Post, "/password-resets").counts_as(50)
```
