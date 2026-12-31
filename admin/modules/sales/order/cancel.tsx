/** Cancels an order. Nobody can undo it, so it is asked before. */
import { ask, Button, type components, Dialog, Message, shop, ShopForm, useChange, useShopForm } from "@ecomminux/admin";
import { useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import type { Order } from "../index.ts";
import { texts } from "../texts.ts";

const own = texts.cancel;
type Reason = components["schemas"]["SalesCancelReasonInput"];
const reasons: readonly Reason[] = ["cancelled_by_buyer", "not_available", "not_accepted", "other"];

export default function CancelOrder({ record }: { record: Order }) {
  const [isOpen, setOpen] = useState(false);
  // It stays open after that, and says what happens with the money.
  if (record.state === "cancelled" && !isOpen) return null;
  return (
    <>
      <Button onClick={() => setOpen(true)}>{own.button}</Button>
      {isOpen ? <Ask order={record} close={() => setOpen(false)} /> : null}
    </>
  );
}

function Ask({ order, close }: { order: Order; close: () => void }) {
  const queries = useQueryClient();
  const [money, setMoney] = useState<string>();
  const change = useChange((reason: Reason, headers) =>
    ask(shop.POST("/v1/admin/sales/orders/{order}/cancel", { params: { path: { order: order.id } }, headers, body: { reason } })),
  );
  const form = useShopForm({ reason: "cancelled_by_buyer" as Reason }, async ({ reason }) => {
    setMoney((await change.mutateAsync(reason)).money);
    void queries.invalidateQueries();
  });
  if (money) {
    return (
      <Dialog title={own.done(order.number)} close={close}>
        <Message kind={money === "by_hand" ? "info" : "good"}>
          <p>{own.money[money] ?? money}</p>
        </Message>
        <Button onClick={close}>{own.close}</Button>
      </Dialog>
    );
  }
  return (
    <Dialog title={own.question(order.number)} close={close}>
      <p>{own.why}</p>
      <ShopForm of={form}>
        <form.form.AppField name="reason">
          {(field) => <field.ChoiceField label={own.reason} hint={own.seen} choices={reasons.map((value) => ({ value, label: texts.reasons[value] ?? value }))} />}
        </form.form.AppField>
        <div className="row">
          <Button onClick={close}>{own.keep}</Button>
          <Button type="submit" kind="danger" busy={change.isPending}>
            {own.button}
          </Button>
        </div>
      </ShopForm>
    </Dialog>
  );
}
