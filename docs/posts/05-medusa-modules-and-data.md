# MedusaJS for Magento developers: modules, links and prices

*Source: MedusaJS 2.25.3, commit `3d67b96`, December 2026.*

If you know Magento, Medusa's code looks unusual at first. There are no XML files, no EAV tables, and no way to wrap any method. This post explains its structure using ideas you already know.

## A quick translation

| Magento | Medusa | Main difference |
|---|---|---|
| Module | Module | A Medusa module owns its data and is isolated from the others |
| Foreign key between modules | Module link | The relation lives in a separate table |
| Service contract | Module service | Resolved from a container |
| Plugin or observer inside a process | Workflow hook | Only at points chosen by the author |
| Observer after the fact | Subscriber | Runs asynchronously from an event bus |
| EAV attribute | `metadata` JSON, or your own linked module | No attribute system like Magento's |
| Website and store view | Sales channel and region | Two separate ideas |
| Customer group and catalog rule prices | Price lists and price rules | Calculated when read |
| MySQL and PHP | PostgreSQL and TypeScript | Long-running Node.js process |

## Modules do not know each other

Medusa has separate modules for product, pricing, inventory, cart, order, payment and more. The product module has **no price field**. The pricing module does not know what a product is. It only knows a **price set**: a group of prices that could belong to anything.

This is why a shipping option can use the same pricing module as a product variant.

## Links connect them

If the modules are separate, how does a variant get a price? Through a link table, `product_variant_price_set`:

```text
product_variant          product_variant_price_set        price_set
id: variant_1    <-----  variant_id: variant_1
                         price_set_id: pset_1     ----->  id: pset_1
```

There is no foreign key from the product tables to the pricing tables. The relation is defined in code, and Medusa's query layer uses it to join data:

```ts
const { data } = await query.graph({
  entity: "product",
  fields: ["title", "variants.sku", "variants.prices.amount"],
})
```

You can link your own module to a core one in the same way. A `brand` module can link to products **without changing the product tables**. This is Medusa's best answer to a familiar Magento problem: extensions that add columns to core tables.

The cost: the database does not protect a link the way a foreign key does, and a query that crosses modules can need several queries.

## Prices are calculated, not indexed

This is the largest difference from Magento.

**Magento** calculates prices in advance, for each product, website and customer group.

**Medusa** stores the rules and finds the right price on request. A price can have a currency, a quantity range, and rules such as `region_id = reg_eu`. It can also belong to a price list, such as a sale. The query then:

1. Finds the prices in the set with the right currency and quantity
2. Keeps those whose rules **all** match the context
3. Puts price list prices first, then those with more matching rules, then the lowest amount

`rules_count` is stored on each price. The query counts the matching rules and compares the two numbers, which confirms that every rule matched.

| | Magento: calculate early | Medusa: calculate on read |
|---|---|---|
| Changing a price | Needs reindexing | Visible immediately |
| Reading a price | Simple lookup | More complex query |
| Many customer groups | Table grows quickly | Little extra storage |
| Sort 500,000 products by price | Index supports it | Needs another solution |

Neither is always better. It depends on your catalog and on how often prices change.

## Stock

There are three main records:

- **Inventory item**: the physical thing you store
- **Inventory level**: the quantity of an item at one location, with `stocked_quantity` and `reserved_quantity`
- **Reservation**: quantity held for an order line

A variant links to one or more inventory items with a required quantity. A "desk set" variant can therefore use one desk and two chairs, with no special product type.

When it creates reservations, Medusa takes a lock for each inventory item through its Locking Module, checks availability, then updates the levels. In production with several servers, use a shared locking provider such as Redis or PostgreSQL.

## Search: check the date of what you read

Medusa's search features changed recently, and many articles are out of date.

- The **Index Module** is **deprecated** in this version. The source says to use `query.graph()`, which can now filter by linked data.
- A **Search Module** stores documents in a search engine through providers. PostgreSQL is one of them.

The Search Module's rebuild will look familiar. It creates a new version of the index, fills it, then makes it active. It keeps the previous version for a while, because other servers may still be reading it. It also stores the last processed key, so an interrupted rebuild can continue.

This is the same idea as Magento's replica table, with a useful addition: versions that can be resumed.

## Cache

Medusa's Caching Module also uses tags. It works out which entities are in a result from the schema, then clears the matching tags when an event such as `product.updated` arrives. The default lifetime is one hour.

It relies on events. If a script changes the database directly, no event is sent and the cache stays old until it expires.

## What ecomminux will borrow

| Idea | Decision |
|---|---|
| Each module owns its tables | Yes, one PostgreSQL schema per module |
| Price sets that are independent of products | Yes |
| Links for custom modules | Yes. Core modules can use real foreign keys where we choose |
| Prices calculated on read | For customer rules. Base prices are indexed for sorting |
| Variants made from several inventory items | Yes |
| `metadata` JSON for custom fields | Yes, but checked against a declared definition |

**A licence note:** Medusa is MIT, except the `rbac`, `audit` and `auth-oidc` packages, which need a commercial licence. Read `ENTERPRISE-LICENSE.md` before you reuse code.

The next post covers how Medusa keeps all these separate modules consistent when a customer places an order.

## Read the code

- [`product-variant-price-set.ts`](https://github.com/medusajs/medusa/blob/3d67b96e0491b29b73305696031ef396fc066db3/packages/modules/link-modules/src/definitions/product-variant-price-set.ts): a module link
- [`pricing.ts`](https://github.com/medusajs/medusa/blob/3d67b96e0491b29b73305696031ef396fc066db3/packages/modules/pricing/src/repositories/pricing.ts): price calculation
- [`versions.ts`](https://github.com/medusajs/medusa/blob/3d67b96e0491b29b73305696031ef396fc066db3/packages/modules/search/src/utils/versions.ts): search index versions
