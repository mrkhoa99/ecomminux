# Contract: Changes of the catalog

For modules that keep a copy. These entries are new. All others stay as they are.

| Kind | Action | When |
|---|---|---|
| `catalog.product` | `categories_changed` | It was put into a category, moved in it, or removed |
| `catalog.category` | `places_changed` | Other products got a new place, but the order is the same |
| `catalog.category` | `visibility_changed` | It is shown or hidden |
| `catalog.category` | `parent_changed` | It is inside another one now |
| `catalog.market` | `offers_all_changed` | It starts or stops to offer all products |
| `catalog.attribute` | `visibility_changed` | It is public or not |

## In `catalog::api`

```rust
/// Those of the products that are in at least one shop, in the order of the IDs.
pub async fn shop_products(db: &mut PgConnection, kinds: &DeliveryKinds, ids: &[i64]) -> Vec<ShopProduct>;

/// The next active products.
pub async fn next_active_products(db, after: i64, limit: i64) -> Vec<i64>;

/// The products that look different in shops after these changes, and the categories that are gone.
pub async fn shop_changes(db: &PgPool, changes: &[Change]) -> ShopChanges;
```
