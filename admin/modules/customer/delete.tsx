/** Deletes the account of a customer. Nobody can undo it, so it is asked before. */
import { ask, Button, Dialog, Message, shop, Trouble, useChange } from "@ecomminux/admin";
import { useQueryClient } from "@tanstack/react-query";
import { useNavigate } from "@tanstack/react-router";
import { useState } from "react";
import type { Customer } from "./index.ts";
import { texts } from "./texts.ts";

const own = texts.delete;

export default function DeleteCustomer({ record }: { record: Customer }) {
  const [isOpen, setOpen] = useState(false);
  return (
    <>
      <Button onClick={() => setOpen(true)}>{own.button}</Button>
      {isOpen ? <Ask customer={record} close={() => setOpen(false)} /> : null}
    </>
  );
}

function Ask({ customer, close }: { customer: Customer; close: () => void }) {
  const queries = useQueryClient();
  const go = useNavigate();
  const change = useChange((id: string, headers) => ask(shop.DELETE("/v1/admin/customer/accounts/{id}", { params: { path: { id } }, headers, body: {} })));
  if (change.isSuccess) {
    const leave = async () => {
      await go({ to: "/customer/accounts" });
      // Only now, because the page of the customer would ask for somebody who is gone.
      queries.removeQueries({ queryKey: ["customer.account", customer.id] });
      queries.removeQueries({ queryKey: ["customer.addresses", customer.id] });
      await queries.invalidateQueries();
    };
    return (
      <Dialog title={own.done} close={() => void leave()}>
        <Message kind="good">{own.left}</Message>
        <Button onClick={() => void leave()}>{own.close}</Button>
      </Dialog>
    );
  }
  return (
    <Dialog title={own.question(customer.name)} close={close}>
      <p>{own.why}</p>
      <p>{own.gone}</p>
      <p>{own.stays}</p>
      {change.error ? <Trouble error={change.error} withReasons /> : null}
      <div className="row">
        <Button onClick={close}>{own.keep}</Button>
        <Button kind="danger" busy={change.isPending} onClick={() => change.mutate(customer.id)}>
          {own.button}
        </Button>
      </div>
    </Dialog>
  );
}
