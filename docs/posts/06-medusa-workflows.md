# Medusa workflows: an order without one big transaction

*Source: MedusaJS 2.25.3, commit `3d67b96`, December 2026.*

The previous post showed that Medusa's modules are isolated from each other. That creates a question. Placing an order touches the cart, order, inventory, promotion and payment modules. How does Medusa stop half an order from being saved?

The answer is **workflows**, and they are the most important idea in Medusa.

## A step knows how to undo itself

A step has two functions: one does the work, the other reverses it.

```ts
const reserveStep = createStep(
  "reserve",
  async (items, { container }) => {
    const inventory = container.resolve("inventory")
    const created = await inventory.createReservationItems(items)
    return new StepResponse(created, created.map((r) => r.id))
  },
  async (ids, { container }) => {
    if (!ids) return
    await container.resolve("inventory").deleteReservationItems(ids)
  }
)
```

`StepResponse` takes two values: the result for the next step, and the data needed to undo this one. If a later step fails, Medusa runs the undo functions of the completed steps in reverse order. This is the **saga pattern**.

A workflow joins steps together:

```ts
const placeOrder = createWorkflow("place-order", (input) => {
  const order = createOrderStep(input)
  reserveStep(order.items)
  authorizePaymentStep(input.payment)
  return new WorkflowResponse(order)
})
```

**This function is not normal code.** Medusa runs it once to build a graph of steps. The values are not available yet, so `if (order.total > 100)` does not work. Use `when()` for conditions, `transform()` to change data, and `parallelize()` for steps that can run together. Most beginner mistakes come from this.

## What happens when a cart is completed

`completeCartWorkflow`, simplified:

1. Take a lock on the cart
2. Check whether an order already exists for this cart. If so, return it
3. Validate items, payment session and shipping
4. Create the order
5. In parallel: create links, mark the cart complete, reserve stock, record promotion use, emit `order.placed`
6. **Authorise the payment**
7. Record the payment transactions
8. Release the lock

### Payment is near the end
Comments in the code explain why: fewer steps can fail after the payment, so there is less chance of having to reverse it. Cancelling an order record is easy. Refunding a customer is slow and visible.

Magento does this in a different order: it authorises the payment first, then saves the order.

### Retrying is safe
Step 2 makes a second call return the same order. A customer who loses their connection can press the button again.

### Events wait
`order.placed` is emitted in step 5, before the payment. That looks like a bug, but events inside a workflow are **grouped**. They are released when the workflow succeeds, and cleared if it fails. Nobody receives a confirmation email for a failed payment.

## Changing the behaviour

In Magento, you would write a plugin or an observer. In Medusa, a workflow offers **hooks** at chosen places:

```ts
completeCartWorkflow.hooks.validate(async ({ cart }) => {
  if (cart.items.length > 50) {
    throw new MedusaError(
      MedusaError.Types.INVALID_DATA,
      "Too many items"
    )
  }
})
```

You can also write your own workflow that calls Medusa's and adds steps around it.

The documentation in the code gives an important warning: **do not change the cart in this hook.** The cart was already loaded, so the order would not include your change, and the payment amount would not match either.

| | Magento plugin | Medusa hook |
|---|---|---|
| Where | Almost any public method | Only where the author allowed it |
| Freedom | Very high | Limited |
| Upgrades | Can break without warning | Safer |
| Finding what runs | Difficult | Easier |

## What a saga does not give you

**There is no isolation.** Between steps 4 and 6, the order exists in the database but is not paid. Other code can see it.

**Undo can fail too.** A refund call can time out, so undo functions must be safe to repeat.

**Undo is not a rollback.** You cannot un-send an email. Put actions like that after success.

**Crash recovery depends on your setup.** With an in-memory engine, a running workflow is lost when the process stops. For production, use an engine that stores its state, and test what happens when you kill the process during checkout.

## Events, now also on PostgreSQL

This version includes a PostgreSQL event bus. Events are rows in a table, so Redis is not required. Workers claim rows with `FOR UPDATE SKIP LOCKED`, which lets several workers take different rows without waiting for each other. Each claim is a lease: if a worker dies, the lease ends and another worker takes the event.

An event can therefore arrive **more than once**, so subscribers must handle duplicates.

One detail to know: an emitted event is written using its own database connection, not inside your module's transaction. Storing events in PostgreSQL does not by itself make them atomic with your data.

## What ecomminux will do

Medusa uses a saga for every module because modules *could* run in different places. We keep all modules in one PostgreSQL database, so we can choose:

| Work | Tool |
|---|---|
| Order, stock, promotion use, change log | One database transaction |
| Payment, shipping labels, ERP | Workflow with saved state |

Local steps need no undo code, because the database does it. Workflows are only for calls that leave our system.

We will borrow:

- Named hooks at chosen points
- Payment as late as possible
- Returning the existing order on a retry
- Leases and `SKIP LOCKED` for workers

And we will write each event in the **same transaction** as the change it describes.

The general rule: **use a transaction where you can, and a saga where you must.**

## Read the code

- [`complete-cart.ts`](https://github.com/medusajs/medusa/blob/3d67b96e0491b29b73305696031ef396fc066db3/packages/core/core-flows/src/cart/workflows/complete-cart.ts)
- [`create-step.ts`](https://github.com/medusajs/medusa/blob/3d67b96e0491b29b73305696031ef396fc066db3/packages/core/workflows-sdk/src/utils/composer/create-step.ts)
- [`event-bus-postgres`](https://github.com/medusajs/medusa/tree/3d67b96e0491b29b73305696031ef396fc066db3/packages/modules/event-bus-postgres)
