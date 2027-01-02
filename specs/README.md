# Spec map

The core modules, divided into small specs. Each row becomes one Spec Kit feature.

- **Code** is permanent, such as `C2`. The folder number, such as `001-`, is given when the spec is written.
- **Needs** lists the specs that must be done first.
- **Status**: `planned` (only a row here), `draft` (written, waiting for approval), `approved`, `building`, `done`.
- The size rules are in the [constitution](../.specify/memory/constitution.md), principle I.

## Build order

The stages group specs by subject. We do not finish the whole framework before the first module, because
a framework that no module uses is a guess.

1. **Core framework:** F1, F2, F3, F4, F5, F6, F9, F11.
2. **First real module:** C1. If the framework is awkward to use, we fix it here.
3. **Everything else, in map order.** A framework spec is built just before the first module that needs it,
   such as F16 before X1. F7, F10 and F19 are built before staff or agents can change a real shop,
   and F20 before a shop is open to the internet.

The folders are described in [Project structure](../docs/guides/project-structure.md).

## Stage 1: framework

| Code | Spec | Done when | Needs | Status |
|---|---|---|---|---|
| F1 | [Module setup](001-module-setup/spec.md) | A new module starts with the platform and sets up its own storage | - | building |
| F2 | [Money](002-money/spec.md) | Amounts add, split and round exactly in every supported currency | F1 | done |
| F3 | [Commands](003-commands/spec.md) | A change across two modules is saved fully or not at all | F1 | building |
| F4 | [Change log](004-change-log/spec.md) | Concurrent writers and a killed reader lose no changes | F3 | done |
| F5 | [Safe retries](005-safe-retries/spec.md) | The same request sent twice has one effect | F3 | done |
| F6 | [Identity and permissions](006-identity-permissions/spec.md) | A person, app or agent can do only what its scopes allow | F3, F4, F5 | done |
| F7 | [Audit record](007-audit-record/spec.md) | Every command shows who ran it, for whom, and the result | F6 | done |
| F8 | [Background worker](020-background-worker/spec.md) | A job interrupted by a crash is finished by another worker | F4 | done |
| F9 | [HTTP API rules](008-http-api-rules/spec.md) | Errors, paging and versions look the same on every endpoint | F5, F6, F7 | done |
| F10 | [Dry run](065-dry-run/spec.md) | A command reports its exact changes without saving them | F4 | done |
| F11 | [Hooks](009-hooks/spec.md) | A module adds a check or adjustment at a named place, in a clear order | F3 | done |
| F12 | [Replaceable services](040-replaceable-services/spec.md) | A module replaces a named service, and two replacements stop the start | F1 | done |
| F13 | [Settings](057-settings/spec.md), in their own module `setting` | A module declares a setting with a type and default, and staff can change it | F3, F6 | done |
| F14 | [Scheduled jobs](073-scheduled-jobs/spec.md), in their own module `schedule` | A job runs on time, once, however many workers there are, and staff see how it went | F8, F25 | done |
| F15 | [Tagged cache](029-tagged-cache/spec.md) | Clearing a tag removes every answer that used it, on every copy | F8 | done |
| F16 | [Indexing engine](024-indexing-engine/spec.md) | An index follows the change log, and can be rebuilt while it is read | F4, F8 | done |
| F17 | [File storage](017-file-storage/spec.md) | A module saves and serves files, on disk or in cloud storage | F3 | done |
| F18 | [Create a module](102-create-module/spec.md) | One command creates a new module that starts and passes its tests | F9, F11 | done |
| F19 | [Staff sign-in, and managing staff and roles](077-staff-sign-in/spec.md) | A staff member can sign in, sign out and reset a password. An admin adds staff over the API, and gives them roles with only some permissions, such as promotions. Built right after C18 | F6, F9, F22, C18 | done |
| F20 | [Request limits](063-request-limits/spec.md) | One caller that sends too much does not slow down the others | F9 | done |
| F21 | [API description](093-api-description/spec.md) | A program can read which endpoints exist, and a client library is made from it | F9 | done |
| F22 | [Send emails](058-send-emails/spec.md), in their own module `email` | Messages of the shop reach a customer through the mail server of the merchant | F8, F12, F13, U1 | done |
| F23 | [No audit entries of shoppers](066-no-shopper-audit/spec.md) | The audit record has what staff, apps and agents did, and does not grow with every cart | F7 | done |
| F25 | [Audit as a module](068-audit-module/spec.md), `audit` | The framework has no audit tables, and every entry is still saved together with its change | F7, F23 | done |
| F26 | [Access as a module](069-access-module/spec.md), `access` | Staff, apps, agents, roles and keys belong to a module, and without an answer from it everything is refused | F6, F25 | done |
| F27 | [Sessions in the module `customer`](071-customer-sessions/spec.md) | The framework has no table for sessions of customers | U1, F26 | done |
| F29 | [Logs and error reports](070-logs-and-error-reports/spec.md) | An operator can choose JSON for the log, and a module can send each error and warning to another service, without private data and without slowing requests | F9 | done |
| F30 | [Second step at staff sign-in, in its own module](078-second-step/spec.md) | After the password, a staff member enters a code from their phone. A setting says whether this is off, free to choose, or needed for everybody or for some roles. A lost phone locks nobody out for good. It uses only the places that every developer can use. Before a shop opens `/v1/admin` to the internet | F19 | done |
| F31 | [Security review](081-security-review/spec.md) | Before the first real shop, the whole platform is checked for ways to get in, to get more permissions and to read private data. Each finding is fixed, or is on this map | F19, F30, C18, F33 | done |
| F32 | [Log file](079-log-file/spec.md) | A setting names a file, and the whole log goes there too, not only to the error output. Finished files are backed up before they are removed. The scheduled jobs keep their own file | F29, F14 | done |
| F33 | [Own log files of modules](080-own-log-files/spec.md) | A developer opens a log by name in the code, also with a name that is only known while the shop runs, such as one for each supplier. It gets its own files next to the log file, without a setting or a new start. They are backed up like the others | F32 | done |
| F34 | [Strangers cannot block an account](084-known-devices/spec.md) | Somebody who knows the address of a customer or staff member cannot keep them from signing in with wrong passwords, and guessing stays as slow as now | F19, U1, F20 | done |
| F35 | [The log of the scheduled jobs is backed up](086-schedule-log-backup/spec.md) | It is copied to the backup like the others. No log is ever lost: a file leaves the server only when its copy was checked, and the backup keeps everything | F32, F33 | done |
| F36 | [Attacks on sign-ins are seen](083-attacks-are-seen/spec.md) | When an account of staff is blocked, or one sender tries many accounts, an operator sees it in the log, without passwords and addresses. The ID of the request leads to the sender in the log of the proxy | F19, F20, F29 | done |
| F37 | [The API explains itself](122-explained-api/spec.md) | Each request says what it does, the same idea has the same name everywhere, and fields about a person are marked, so that agents and developers need not guess | F21, F9 | done |

## Stage 2: catalog and search

| Code | Spec | Done when | Needs | Status |
|---|---|---|---|---|
| C1 | [Products and variants](010-products/spec.md) | Staff can create, edit and archive a product with variants | F4, F6, F9, F11 | done |
| C2 | [Custom attributes](011-custom-attributes/spec.md) | Staff can add a validated attribute without a developer | C1 | done |
| C10 | [Product types](014-product-types/spec.md) | Staff can make a type, such as "Shoes", that gives its options and attributes to new products | C2 | done |
| C3 | [Categories](012-categories/spec.md) | A product appears in a category tree, in a chosen order | C1 | done |
| C4 | [Markets and channels](013-markets-channels/spec.md) | A product can be sold in one market and hidden in another | C1 | done |
| C5 | [Market-specific values](015-market-values/spec.md) | A name can differ by market, channel or language, with a clear fallback | C2, C4 | done |
| C11 | [Translated labels](016-translated-labels/spec.md) | Names of options, choices, attributes and categories can be translated | C3, C5 | done |
| C6 | [Product media](018-product-media/spec.md) | Images can be added, ordered and linked to variants | C1, F17 | done |
| C12 | [Image sizes](021-image-sizes/spec.md) | A phone loads a small image, and not the photo as it was sent | C6, F8 | done |
| C7 | [Bulk changes](019-bulk-changes/spec.md) | A large file can be loaded again without duplicates | C2, F5 | done |
| C13 | [Load more than products](022-load-places/spec.md) | A file can also bring categories, markets and translations | C3, C5, C7 | done |
| C14 | [Load images](023-load-images/spec.md) | A file can bring images from web addresses | C6, C7, F8 | done |
| X1 | [Product index](025-product-index/spec.md) | An edited product is updated in the index without a rebuild | C2, C3, C4, C5, F16 | done |
| X2 | [Full product rebuild](026-full-product-rebuild/spec.md) | A rebuild of a large catalog finishes while shoppers read and staff edit | X1 | done |
| X3 | [Search and filters](027-search-filters/spec.md) | A shopper can search, filter, sort and page | X1, F9 | done |
| X5 | [Filter counts](028-filter-counts/spec.md) | A shopper sees which values can be chosen, and how many products each one has | X3 | done |
| X4 | [Response cache](030-response-cache/spec.md) | An edit clears only the pages that show that product | X1, F9, F15 | done |

## Stage 3: price, stock and customers

| Code | Spec | Done when | Needs | Status |
|---|---|---|---|---|
| U1 | [Customer accounts](056-customer-accounts/spec.md) | A shopper can register, sign in and reset a password | F9 | done |
| U2 | [Customer groups](059-customer-groups/spec.md) | Staff can put customers in groups, such as wholesale | U1 | done |
| U3 | [Customer addresses](062-customer-addresses/spec.md) | A customer can save and choose addresses | U1 | done |
| U4 | [Customers change their own details](089-own-details/spec.md) | A customer can change their name, password and email address. A new address counts after a link sent to it was opened | U1, F22 | done |
| U5 | [Delete and export the data of a customer](088-customer-data/spec.md) | A customer can get all their data, and have the account deleted. Orders, invoices, parcels and credit notes stay as they are, and a list has the orders of deleted customers | U1, U3, O2, N1, O7 | done |
| U6 | [Clean old orders of deleted customers](092-clean-old-orders/spec.md) | Staff choose an age, see how many orders there are, and remove the personal data from them. Invoices and credit notes keep it | U5 | done |
| P1 | [Base prices](031-base-prices/spec.md) | A variant has a price in each market | F2, C4 | done |
| P2 | [Price lists](032-price-lists/spec.md) | A quantity or date can have its own price | P1 | done |
| P3 | [Price calculation](034-price-calculation/spec.md) | The same input always gives the same price and the reasons | P2, F11 | done |
| P4 | [Prices in the index](033-prices-in-index/spec.md) | Lists can be sorted and filtered by price | P1, X1 | done |
| D7 | [One product for shoppers](112-shop-product/spec.md) | A shopper opens a product and gets the variants that the cart needs | P4 | building |
| P5 | [Customer group prices](060-customer-group-prices/spec.md) | A customer group, such as wholesale, can have its own prices | P2, U2 | done |
| I1 | [Stock levels](037-stock-levels/spec.md) | Staff can count and correct stock at each location | F4, C1 | done |
| I2 | [Stock reservation](038-stock-reservation/spec.md) | Many buyers cannot reserve more units than exist | I1 | done |
| C9 | [Bundles](094-bundles/spec.md), in their own module `bundle` | Staff put a product together from options with parts, and only allowed choices are accepted | C1, C4, F11 | draft |
| C20 | [Price of a bundle](095-bundle-prices/spec.md) | A choice costs the sum of its parts, or the own price of the bundle with extras | C9, P3, P5 | draft |
| C21 | [Bundles in lists](096-bundles-in-lists/spec.md) | A list shows from which price on a bundle can be bought, and follows its parts | C9, C20, P4, X3 | draft |

## Stage 4: cart and totals

| Code | Spec | Done when | Needs | Status |
|---|---|---|---|---|
| A1 | [Cart lines](039-cart-lines/spec.md) | A guest can add, change and remove products | P3, I1, F9, F11 | done |
| A2 | [Guest cart after sign-in](061-cart-after-sign-in/spec.md) | Guest and customer carts join in a predictable way | A1, U1 | done |
| M1 | [Promotion rules](035-promotion-rules/spec.md) | A discount applies with a reason and never passes its limit | P3 | done |
| M2 | [Coupon codes](036-coupon-codes/spec.md) | A code with 100 uses cannot be used 101 times | M1 | done |
| S1 | [Shipping rates](041-shipping-rates/spec.md) | A cart and address give the available methods and prices | F2, C4, F12 | done |
| T1 | [Tax calculation](042-tax-calculation/spec.md) | Tax is correct for prices with and without tax included | F2, C4, F12 | done |
| A3 | [Cart totals](043-cart-totals/spec.md) | Subtotal, discount, shipping and tax always add up | A1, M1, S1, T1 | done |
| A4 | [Bundles in the cart](097-bundles-in-cart/spec.md) | The same bundle can be in a cart with different choices, with the right price and stock | C9, C20, A1, A2 | draft |

## Stage 5: payment and orders

| Code | Spec | Done when | Needs | Status |
|---|---|---|---|---|
| Y1 | [Payment provider contract](044-payment-providers/spec.md) | A test provider can approve, decline and time out | F2, F5, F12 | done |
| O1 | [Place an order](045-place-order/spec.md) | Stock and a pending order are saved together | A3, I2, Y1 | done |
| O2 | [Finish an order](046-finish-order/spec.md) | A payment result confirms the order or releases stock, once | O1 | done |
| O3 | [Recover stuck orders](047-recover-orders/spec.md) | A crash at any point ends in a correct order | O2, F8 | done |
| O4 | [Calculation record](048-calculation-record/spec.md) | A past order can be calculated again with the same result | O2 | done |
| Y4 | [Pay later](049-pay-later/spec.md) | Orders with COD and bank transfer end correctly, with and without the money | O2, O3 | done |
| Y2 | [Provider notices](050-provider-notices/spec.md) | Late, repeated and out-of-order notices are safe | O2, F9 | done |
| Y3 | [Capture and refund](051-capture-refund/spec.md) | Staff can refund part of a payment, never more than was paid | Y1, O2 | done |
| O5 | [Cancel an order](052-cancel-order/spec.md) | Cancelling returns stock and money correctly | Y3 | done |
| O7 | [Guest flag of an order](087-guest-flag/spec.md) | Staff see if a guest or a customer has ordered, also for old orders | O1, U1 | done |
| O6 | [Fulfil an order](053-fulfil-order/spec.md), in its own module `fulfilment` | Staff can ship an order in several parcels | O5 | done |
| N1 | [Invoices and credit notes](054-invoices/spec.md), in their own module `invoicing` | An invoice never changes, and its numbers have no gaps | O4, Y3 | done |
| A5 | [Totals with bundles](098-bundle-totals/spec.md) | Discounts, tax and shipping of a bundle always add up | A4, A3, M1, S1, T1, O4 | draft |
| O8 | [Order a bundle](099-order-bundles/spec.md) | An order reserves the parts, and keeps what was in the bundle | A5, O1, O2, O5, I2 | draft |
| O9 | [Send a bundle](100-send-bundles/spec.md) | A bundle is sent together or in parts, as staff have decided | O8, O6 | draft |
| O10 | [Find orders and their sums](110-find-orders/spec.md) | Staff and agents find orders, and get the sums of any days from the orders of now | O1, C16 | building |
| N2 | [Bundles on invoices](101-bundles-on-invoices/spec.md) | An invoice shows a bundle, its parts and the right tax of each rate | O8, N1 | draft |
| C15 | [Imports in the background](074-background-imports/spec.md), in their own module `import` | A worker loads a file that staff upload or that the shop fetches at a fixed time, and staff see the progress and the refused lines | C7, F6, F14 | done |
| C17 | [Channels by their code](075-channel-codes/spec.md) | Every request of a client names a channel by its code, such as `fr`, and never by its ID. A new shop has the channel `default`, which counts if a request names none. Anybody can look up an open channel | C4, O2 | done |
| C18 | [Addresses for staff](076-staff-addresses/spec.md) | Every request that needs a permission is below `/v1/admin`, so a shop can block it from the internet. Settings, coupon codes and all other management stay closed for customers and visitors | C17 | done |
| C16 | [Time zones for markets and channels](090-time-zones/spec.md) | One function shows every time of an order and its documents in the time zone of the shop's customers. Each order keeps its time zone | C17, O2, N1 | done |
| C19 | [Local days for daily jobs](091-local-days/spec.md) | The schedule keeps its one time zone, as in Magento. A job that runs every hour can ask which channels have a new day, and no day is left out or done twice | F14, C16 | done |
| C22 | [Staff find products by name](109-find-by-name/spec.md) | Staff look for words of a name, also of drafts. The admin needs it for its list | C1, C10 | done |
| C8 | [Downloadable products](055-downloads/spec.md), in their own module `download` | A buyer can download a file after payment, within its limits | C1, F17, O2 | done |

O4 must be done before the first real order. An order saved without its inputs can never be replayed.

## Stage 6: the admin

A separate app in the folder `admin/`. It is a client of the API like any other.

| Code | Spec | Done when | Needs | Status |
|---|---|---|---|---|
| W1 | [Basic admin](104-admin-base/spec.md) | Staff sign in with all steps, and see only what they may do | F19, F30, F21 | done |
| W2 | [Places for modules](105-admin-places/spec.md) | A module adds pages and panels without a change of the admin | W1, F18 | done |
| W3 | [Products in the admin](106-admin-products/spec.md) | Staff find, add and edit products, on pages that other modules can add to | W1, W2, C1, C2, C6 | done |
| W4 | [Skills for changing the admin](107-admin-skills/spec.md) | An AI tool adds a page or a panel in the right way, and an agent finds mistakes | W2, W3 | done |
| W5 | [Skills for a new admin UI](108-admin-ui-skills/spec.md) | The same for whole new pages, and for a shop with its own admin | W1, W4 | done |
| W6 | [Orders in the admin](111-admin-orders/spec.md) | Staff find and read orders, on pages that other modules can add to | W1, W2, O10 | done |
| W7 | [Send and cancel orders in the admin](115-send-orders/spec.md) | Staff send an order in parcels, cancel it, and read its invoices | W6, O5, O6, N1 | done |
| W8 | [Stock in the admin](116-admin-stock/spec.md) | Staff see the stock, correct it with a reason, count a shelf, and see what has happened | W3, W7, I1, I2 | done |
| W9 | [Customers in the admin](117-admin-customers/spec.md) | Staff find a customer, see the orders and addresses, change the group, and export or delete the data | W6, U1 | done |
| W10 | [Prices in the admin](118-admin-prices/spec.md) | Staff set the price of each variant in each market, and find the variants without one | W3, P1, T1 | done |
| W11 | [Markets, channels and locations in the admin](119-admin-markets/spec.md) | Staff set up where the shop sells, and from where it sends | W8, W10, C4, I1 | done |
| W12 | [Tax, shipping, payment and the seller in the admin](120-admin-charges/spec.md) | Staff set up how the shop charges and sends, so a new shop needs no API | W11, T1, S1, Y1, Y4, N1 | done |
| W13 | [Weight and tax class of a product in the admin](121-admin-weight-tax/spec.md) | Staff set the weight and tax class of a product, and a test goes from an empty shop to the first order with the admin only | W3, W12, T1, S1 | done |
| G1 | [Agents for staff and shoppers](113-agents/spec.md) | Staff get reports by asking, and shoppers order by talking | O10, D7, W2 | building |
| G2 | [A small storefront](114-storefront/spec.md) | A shopper sees the products, and talks to the agent beside them | G1, D7 | building |

## Later

Plugins, change sets, agent tools, importers from other platforms and the storefront get their own rows when
the stage they depend on is close to done.
