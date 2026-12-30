# ecomminux
An open-source commerce platform, built in Rust, for building, customizing, and running your business with AI agents.

**Status:** early development. The catalog has products, variants, custom attributes, product types, categories, markets
and channels, and translations, over an HTTP API. Variants have prices in each market, but shoppers do not see them yet. There is no stock or checkout.

## Try it with Docker

```bash
docker compose up --build --wait
curl -s 127.0.0.1:4001/status
```

This starts PostgreSQL, the shop and the [admin](docs/guides/run-the-admin.md). Stop it with `docker compose down`. Add `-v` to delete the data too.

## Develop

You need Rust 1.94 or newer, and Docker for PostgreSQL.

```bash
docker compose up --wait postgres
export DATABASE_URL=postgres://postgres:postgres@127.0.0.1:54320/postgres
mkdir -p files && export ECOMMINUX_FILES=files   # where images are kept
cargo run --bin ecomminux -- run
```

The tests also need an S3 server, see [Test with S3](docs/guides/store-files.md#test-with-s3). Then run
`cargo test --workspace`.

- [Add a module](docs/guides/add-a-module.md)
- [Write a command](docs/guides/write-a-command.md)
- [Add an endpoint](docs/guides/add-an-endpoint.md)
- [Try a change](docs/guides/try-a-change.md): ask what would happen, before it does
- [Use the API from a program](docs/guides/use-the-api.md): the description of all requests, and a client for TypeScript
- [Run the admin](docs/guides/run-the-admin.md): the website for staff, on your computer and on a server
- [Pages of the admin](docs/guides/admin-pages.md): how to write one, and when to use which component
- [Add a hook](docs/guides/add-a-hook.md)
- [Import in the background](docs/guides/import-in-the-background.md): large files, and files that are fetched every night
- [Run at a fixed time](docs/guides/run-at-a-fixed-time.md): every night or every few minutes, with a log
- [Add a setting](docs/guides/add-a-setting.md): a value that staff can change, or a password that nobody can read
- [Encrypt a secret](docs/guides/encrypt-a-secret.md): set the key, and replace it
- [Store files](docs/guides/store-files.md): accept images and documents, in a folder or in S3
- [Add a delivery kind](docs/guides/add-a-delivery-kind.md): sell something that is not shipped
- [Use attributes](docs/guides/use-attributes.md): fields that staff add, such as "material"
- [Use product types](docs/guides/use-product-types.md): kinds of products with their own fields, such as "Shoes"
- [Use categories](docs/guides/use-categories.md): build a tree and sort the products in it
- [Sell in markets](docs/guides/sell-in-markets.md): decide which products are for sale where
- [Show times](docs/guides/show-times.md): the date that the customer sees, in each time zone
- [Set prices](docs/guides/set-prices.md): give variants a price in each market, also from a file
- [Use special values](docs/guides/use-special-values.md): another name for a market, channel or language
- [Translate labels](docs/guides/translate-labels.md): options, attributes and categories in other languages
- [Load products from a file](docs/guides/load-products.md): from another program, again and again without duplicates
- [Show product images](docs/guides/product-images.md): photos for each variant, with texts in other languages
- [Find products](docs/guides/find-products.md): search, filter and sort products in a storefront, and see why one is missing
- [Control access](docs/guides/control-access.md)
- [Manage staff](docs/guides/manage-staff.md): sign in, invite a colleague, and give roles
- [Ask staff for a code from their phone](docs/guides/ask-for-a-code-from-the-phone.md): a second step after the password
- [Make the sign-in of staff stricter](docs/guides/add-a-sign-in-step.md): for developers
- [Sign in customers](docs/guides/sign-in-customers.md): accounts, sessions, and a new password
- [Customer groups](docs/guides/customer-groups.md): such as wholesale
- [Delete or export a customer](docs/guides/delete-or-export-a-customer.md): what goes, and what stays
- [Send emails](docs/guides/send-emails.md): through your mail server, with other words for each website
- [Read the audit record](docs/guides/read-the-audit-record.md)
- [Read the log](docs/guides/read-the-log.md)
- [Work in the background](docs/guides/work-in-the-background.md): jobs that may be slow or fail
- [Follow changes](docs/guides/follow-changes.md)
- [Keep an index](docs/guides/keep-an-index.md): a copy for fast reading, which can be built again while it is read
- [Keep answers](docs/guides/keep-answers.md): make popular pages once, until something on them changes
- [Open a shop to the internet](docs/guides/open-to-the-internet.md): the proxy in front, and limits for each sender
- [Project structure](docs/guides/project-structure.md)
- [Design patterns](docs/guides/design-patterns.md): also for Magento and MedusaJS developers
- [Spec map](specs/README.md): what is planned, and what is done
- [Project rules](.specify/memory/constitution.md)

## Licence

[Apache-2.0](LICENSE). You can use, change and sell it, also in closed products.

The [Spec Kit](https://github.com/github/spec-kit) files in `.specify` and `.claude/skills` come from GitHub, under
the [MIT licence](.specify/LICENSE).
