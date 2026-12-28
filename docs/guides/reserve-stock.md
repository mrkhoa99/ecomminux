# Reserve stock

An order holds its pieces until they are shipped or the order is cancelled. This guide is for developers of modules that work with orders. To count and correct stock, see
[Count stock](count-stock.md).

| Word | Meaning |
|---|---|
| Level | what is on the shelf of a location |
| Reserved | what orders hold of it |
| Available | what is left for other buyers, in all locations of a market |

**1. Show what is available**, for example in a cart:

```rust
let stock = inventory::api::available_stock(database, market, &[variant]).await?;
```

`pieces` is `None` if the variant needs no stock, such as a gift card. The answer is true at this moment only, so a buyer can still be too late.

**2. Reserve** in the command that saves the order:

```rust
let lines = vec![StockLine { variant, quantity: 2 }];
tx.run(&ReserveStock { order, market, lines }).await?;
```

Everything is reserved or nothing. If something is missing, the error names each line, and says how many are available. If your command fails afterwards, nothing is reserved.

**3. Ship** when a parcel leaves. The module `fulfilment` does this, see [Send parcels](send-parcels.md). `reserved_stock` says from where:

```rust
for held in reserved_stock(tx.db(), order).await? {
    // held.variant, held.location, held.quantity
}
tx.run(&ShipStock { order, location, lines }).await?;
```

The pieces leave the reservation and the shelf. A parcel can have a part of the order.

**4. Release** if the order is cancelled or never paid:

```rust
tx.run(&ReleaseStock { order }).await?;
```

## Rules for your command

- **Lock the order first**, before you use stock.
- `ReserveStock` and `ReleaseStock` can run twice for the same order, and count once. `ShipStock` counts each time, so save in your module which parcels have left.
- Use one command for all variants of an order. Two of them in one transaction can make two orders wait for each other.
- **Release what is not paid.** A reservation never ends by itself.
- Whoever runs your command does not need the permission to change stock.

## From where

Staff set the locations of a market, the first choice first. An order goes to the first one that has all of it. If there is none, each variant goes to the first one with all of its pieces.
Only if that is not possible either, it is split.
