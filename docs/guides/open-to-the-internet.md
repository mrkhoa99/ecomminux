# Open a shop to the internet

This guide is for whoever runs the servers. It says what must be in front of the platform, and how one sender cannot slow down the others.

## Put a proxy in front

The platform does not encrypt connections. A proxy such as nginx or Caddy, or the load balancer of your provider, must do this. It must also close connections that
send nothing.

Let the proxy send the header `Strict-Transport-Security: max-age=31536000`, so that browsers never use the shop without encryption. Set it only when everything at this
address works with `https`, because browsers remember it for a year.

Open only the public address (`ECOMMINUX_LISTEN`). The operator address (`ECOMMINUX_OPS_LISTEN`) must stay private.

## Close the management

Every request that needs a permission is below `/v1/admin`, such as changing prices, coupon codes and settings. Shoppers and storefronts never need it. So
let only your office, your VPN and your own programs through:

```nginx
location ~ ^/v[0-9]+/admin/ {
    allow 203.0.113.0/24;   # the office
    deny all;
    proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
    proxy_pass http://127.0.0.1:4000;
}
location / {
    proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
    proxy_pass http://127.0.0.1:4000;
}
```

- This is a second lock. The platform still checks the permission of each request.
- A program that manages the shop from outside, such as an agent or the system of your warehouse, needs a line with `allow` too.
- **Staff sign in below `/v1/admin` too.** So those who work from home need a VPN that ends in your office network. Without it, they cannot even sign in.
- **If you leave it open to the internet,** only passwords, access keys and permissions protect the management. Anybody can then try to sign in, and one stolen
  password is enough. So first set `second_step.needed_for` to `everybody`, see [Ask staff for a code from their phone](ask-for-a-code-from-the-phone.md).
  Give each key only what it needs, and an end date.
- Uploads of large files are below `/v1/admin` as well, so set `client_max_body_size` there.

## Encrypt the connection to the database

If the database is on another machine, say so in `DATABASE_URL`:

```bash
export DATABASE_URL='postgres://shop:...@db.example.com:5432/shop?sslmode=verify-full'
```

- **Without `sslmode`, the program also takes a connection without encryption, and does not say so.** Then somebody in the network can read everything.
- `verify-full` also checks that it is the right server. If your provider has its own certificate authority, add `&sslrootcert=/path/to/ca.pem`.
- Keep backups of the database encrypted. They have the addresses and orders of all customers.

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

- Registering, signing in (staff too), asking for or choosing a new password, and entering coupon codes count as 50 requests each. So these are 60 in a minute.
- 0 switches a limit off, for example for a load test.
- Each copy of the program counts for itself. With 4 copies, a sender can do up to 4 times as much.
- A program that loads many products should [send a file](load-products.md), which is one request.

`GET /status` at the operator address shows how many requests were refused:

```json
"limits": {"senders": 12, "refused": 0}
```

If this number grows while nobody attacks the shop, look first whether all proxies are named.

## See attacks on sign-ins

The log has a warning for each of these. Let your program for logs tell you:

| Warning | What it means | What to do |
|---|---|---|
| `a staff member is blocked for 15 minutes after 10 wrong passwords or codes` | Somebody guesses for the staff member with this ID, or they have forgotten the password | Ask them. With `known_device=true`, it happened on a device that they have used before, and only that one is blocked |
| `one sender enters wrong passwords for many accounts` | One address had wrong passwords for 20 accounts in 15 minutes. Often somebody tries stolen passwords | Block the address in the proxy |

The log never has the address of the sender, because it is personal data. But each line has the `id` of the request, and the proxy can write the same ID next to the address:

```nginx
log_format shop '$remote_addr [$time_local] "$request" $status $sent_http_request_id';
access_log /var/log/nginx/shop.log shop;
```

Each copy of the program counts for itself. An attack from many addresses, each with a few accounts, gives no warning.

## What this does not stop

An attack from many thousands of machines needs a service in front of the shop, such as the one of your provider.

## For developers

An endpoint that needs much work, or where somebody could guess a secret, can count as several requests:

```rust
Endpoint::command::<AskReset>(Method::Post, "/password-resets", "Sends a message with a code for a new password").counts_as(50)
```
