# How Magento caches a store, and what to copy

*Source: Magento Open Source, commit `8a698c4`, December 2026.*

A Magento category page can involve layout files, dozens of blocks, prices, stock and translations. Magento stays fast by avoiding that work whenever it can. The hard part is not storing the page. It is knowing **which pages to throw away** when one product changes.

## Layers of cache

| Layer | Stores | Shared by |
|---|---|---|
| Varnish, or the built-in page cache | Whole HTML pages | All visitors with the same context |
| Block cache | Pieces of HTML | Pages that use the block |
| Config, layout and other types | Merged XML and settings | All requests |

A Varnish hit never reaches PHP. That is where most of the gain comes from.

## The cache key: who can share a page?

The built-in page cache builds its key from four things (`Framework/App/PageCache/Identifier.php`):

1. Whether the request uses HTTPS
2. The base URL
3. The query string, sorted
4. A "vary" string for the visitor's context, such as customer group or currency

Two details are worth copying:

- **Marketing parameters are removed.** `utm_*`, `gclid`, `fbclid` and many others do not change the page. Without this, every ad click would be a cache miss.
- **The vary string describes a group, not a person.** Visitors in the same context share a page.

Personal data such as the cart count is not in the cached HTML. The browser loads it separately. One small personal detail in the page would otherwise make the entire page impossible to share.

## Tags: which pages use this product?

While rendering, each block reports the entities it used. Magento sends them in an `X-Magento-Tags` header:

```text
X-Magento-Tags: cat_c_12,cat_p_42,cat_p_43
```

When product 42 changes, Magento does not need a list of URLs. It asks Varnish to ban every object with the tag `cat_p_42`. This covers the product page, category pages, and any landing page that shows the product.

Look at the pattern that Magento sends:

```text
((^|,)cat_p_42(,|$))
```

The boundaries matter. Without them, `cat_p_4` would also remove `cat_p_42`.

Large updates have another problem: thousands of tags do not fit in an HTTP header. `PurgeCache` splits them into chunks, 7,680 bytes each by default.

## Stampedes: everyone misses at once

When a popular entry expires, hundreds of requests may try to rebuild it. `LockGuardedCacheLoader` handles this for expensive data such as configuration:

```text
read cache
while missing:
    if waited too long:  build it without the cache and return
    if I get the lock:   build, save, unlock
    else:                sleep a short random time, read again
```

One request does the work while the others wait. The random sleep stops them from retrying together. The deadline means that a stuck lock makes the site slower but does not stop it.

Varnish solves the same problem with **grace**: it can serve the old page for a short time while it fetches a new one. For public pages, slightly old is usually better than slow.

## Two levels: local and remote

With many web servers, reading large values from Redis on every request uses a lot of network. `RemoteSynchronizedCache` keeps a local copy on each server and stores a small version hash remotely:

1. Read the local copy.
2. Read only the remote hash.
3. If they match, use the local copy. If not, download the new value.

Each read still makes a small remote call, but not a large transfer.

## The race that tags do not solve

Tag deletion has a general weakness, in any system:

```text
Request A: reads product 42 (price 10)
Admin:     changes the price to 12, clears tag cat_p_42
Request A: saves its page with price 10
```

The invalidation happened *before* the old page was saved. The stale page now stays until it expires or the product changes again.

One solution is **versioned tags**. Each tag has a number. Invalidation increases the number and deletes nothing.

```text
before reading data:   versions = { p42: 7 }
save the page with:    versions = { p42: 7 }
on read:               current p42 is 8, so treat it as a miss
```

Request A saved its page with version 7, so nobody will use it. The cost is one extra lookup of the current versions on each read. The version must be increased **after** the database commit. Otherwise a reader can combine the new version with old data.

## What ecomminux will do

| Magento idea | Our decision |
|---|---|
| Tags from rendered entities | Keep. Collect them in the API query layer |
| Marketing parameters removed | Keep, but use a list of allowed parameters. Unknown ones are ignored |
| Private data loaded separately | Keep. Public and private endpoints are separate |
| Lock with a deadline | Keep, first inside the process, then across servers if needed |
| Delete by tag | Use versioned tags inside the app, and tag purge at the CDN |
| Redis expected at scale | Optional. In-process cache first |

A CDN cannot check our tag versions, so the race can still happen there. A short lifetime plus a second, delayed purge limits it.

The main lesson: **design invalidation before you design the cache.** If you cannot say exactly what removes an entry, do not store it.

## Read the code

- [`Identifier.php`](https://github.com/magento/magento2/blob/8a698c4f04050078bc73ee03877dc550e8522191/lib/internal/Magento/Framework/App/PageCache/Identifier.php)
- [`LockGuardedCacheLoader.php`](https://github.com/magento/magento2/blob/8a698c4f04050078bc73ee03877dc550e8522191/lib/internal/Magento/Framework/Cache/LockGuardedCacheLoader.php)
- [`RemoteSynchronizedCache.php`](https://github.com/magento/magento2/blob/8a698c4f04050078bc73ee03877dc550e8522191/lib/internal/Magento/Framework/Cache/Backend/RemoteSynchronizedCache.php)
- [`PurgeCache.php`](https://github.com/magento/magento2/blob/8a698c4f04050078bc73ee03877dc550e8522191/app/code/Magento/CacheInvalidate/Model/PurgeCache.php)
