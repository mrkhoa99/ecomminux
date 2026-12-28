# Data Model: Guest cart after sign-in

No new tables or columns. The rows of the guest go to the owner `customer {id}`:

| Table | What happens |
|---|---|
| `cart.line` | Moves to the cart of the customer. The cart of the guest is deleted when it is empty |
| `checkout.choice` | Fills in the row of the customer. The one of the guest is deleted |

The change log has `changed` for the cart and the choice of the customer, and `deleted` for those of the guest.
