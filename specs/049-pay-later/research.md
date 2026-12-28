# Research: Pay later

## 1. What "confirmed" means

**Decision**: the shop can ship. Whether the money is there is a matter of the payment.

**Rationale**: with COD, the shop ships before it has the money. **Refused**: a state of the order for each way to pay. Magento mixes payment and delivery in
one state, and Medusa has three separate ones. The second is easier to keep right.

## 2. States of a payment

**Decision**: `to_collect` and `received` are new. A transfer is `waiting` until then.

**Refused**: `approved` for COD, as Medusa does. It means that a company holds the money, and nobody does.

## 3. One result

**Decision**: the row of the payment decides. Staff and the end of the time both lock it, and only the first one changes it. The order follows later, with the
command that exists.

**Refused**: a check of the time in the order. Then two rows could disagree.

## 4. Who ends the time

**Decision**: the job that finishes payments, at the end of the time. Everybody who asks for the payment after that does the same, so the job that looks at old
orders is a second way.

## 5. COD without a parcel

**Decision**: refused if one line is not shipped. **Rationale**: a gift card would arrive at once, and nobody would ever pay.

## 6. The amount

**Decision**: staff send the amount that has arrived, and another one is refused. **Rationale**: a buyer who sends too little must not get the goods because somebody
did not look.

## 7. The text for buyers

**Decision**: a copy in each payment. **Rationale**: the buyer may pay with what was shown on the first day.
