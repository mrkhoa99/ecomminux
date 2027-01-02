# Run the admin

The admin is the website for staff. It is a separate app in the folder `admin/`, and uses only the API, as every other client does.

## Try it

```bash
docker compose up --build --wait
docker compose exec app app add-owner --name "Olga" --email olga@example.com
```

This starts the database, the shop and the admin. The second command prints an ID and a code. Open `http://127.0.0.1:4100/password#` with the code
behind `#`, and choose a password. There is no account and no password from the beginning, because they would be the same in every shop.

The first build takes some minutes, because the admin is made from the description of the compiled shop.

## Work on it

With this, a change is in the browser at once. You need Node 22.18 or newer. The shop must run at `http://127.0.0.1:4000`, for example with
`docker compose up --build --wait app`. Then make the client and start the admin:

```bash
cargo run --bin ecomminux -- api > clients/typescript/api.json
(cd clients/typescript && npm ci && npm run build)
cd admin && npm ci && npm run dev
```

Open `http://127.0.0.1:4100`. If the shop is somewhere else, set `SHOP_ADDRESS`.

**After a change of the API,** make the client again. TypeScript then shows each place in the admin that does not fit any more.

## Give it to your staff

**With Docker**, build the image with `docker build --target admin -t shop-admin .`, and start it with the address of the shop:

```bash
docker run -e SHOP=http://10.0.0.7:4000 -p 127.0.0.1:4100:8080 shop-admin
```

It has the rules for the browser already, and passes `/v1` and `/files` on to the shop. Put your proxy with encryption in front of it, and
[name both to the shop](open-to-the-internet.md#name-your-proxies). Build it again with each new version of the shop.

**Without Docker**, `npm run build` writes plain files to `admin/dist`. Any web server can give them out. **The admin and the API need the same address**, because the
API takes no requests from the pages of other addresses. With nginx:

```nginx
server {
    server_name staff.example.com;
    root /srv/admin;    # the files of admin/dist

    add_header Content-Security-Policy "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self' data: blob:; connect-src 'self'; form-action 'self'; base-uri 'none'; frame-ancestors 'none'" always;
    add_header Referrer-Policy "no-referrer" always;
    add_header X-Content-Type-Options "nosniff" always;

    location / {
        try_files $uri /index.html;
    }
    location ~ ^/(v1|files)/ {
        proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
        proxy_pass http://127.0.0.1:4000;
    }
}
```

- **Keep the content security policy.** The browser keeps the sign-in where scripts of the page can read it, and with the policy only our own
  scripts run. Never allow scripts of other companies here.
- Encryption, and who may reach this address, are as in [Open a shop to the internet](open-to-the-internet.md).
- Set `email.staff_link` to `https://staff.example.com/password#{code}`, so that the links in emails lead here, see [Send emails](send-emails.md).
- `licences.txt` has the licences of the libraries in the admin. Leave it with the files.

## Test it

```bash
cargo build --bin ecomminux
cd admin && npm run build
DATABASE_URL=postgres://postgres:postgres@127.0.0.1:54320/admin_test npm test
```

The database must exist and be empty. The tests start a real shop, and use the admin in Google Chrome.

`npm run test:first-order` begins with a shop in which nobody has done anything. The owner sets up everything with the admin, and a guest buys. If a step is missing in
the admin, it fails. It needs an empty database of its own.

`npm run test:agents` tests the [agents](use-the-agents.md) and the storefront in the same way, with prepared answers instead of a model. It needs an empty database of its own,
and `npm ci` in `agents/` and `storefront/` before.
