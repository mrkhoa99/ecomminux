/** Everything that the shop has about a customer, as a file. */
import { ask, Button, Dialog, Message, shop, Trouble } from "@ecomminux/admin";
import { useMutation } from "@tanstack/react-query";
import { useState } from "react";
import type { Customer } from "./index.ts";
import { texts } from "./texts.ts";

const own = texts.export;

export default function ExportCustomer({ record }: { record: Customer }) {
  const [isOpen, setOpen] = useState(false);
  return (
    <>
      <Button onClick={() => setOpen(true)}>{own.button}</Button>
      {isOpen ? <Ask customer={record.id} close={() => setOpen(false)} /> : null}
    </>
  );
}

function Ask({ customer, close }: { customer: string; close: () => void }) {
  // Not a query, because the admin must not keep all of this.
  const save = useMutation({
    gcTime: 0,
    mutationFn: async () => {
      const data = await ask(shop.GET("/v1/admin/customer/accounts/{id}/data", { params: { path: { id: customer } } }));
      const address = URL.createObjectURL(new Blob([JSON.stringify(data, null, 2)], { type: "application/json" }));
      const link = Object.assign(document.createElement("a"), { href: address, download: `customer-${customer}.json` });
      link.click();
      // The browser still reads it for a moment.
      setTimeout(() => URL.revokeObjectURL(address), 10_000);
    },
  });
  return (
    <Dialog title={own.question} close={close}>
      <p>{own.why}</p>
      {save.error ? <Trouble error={save.error} withReasons /> : null}
      {save.isSuccess ? <Message kind="good">{own.done}</Message> : null}
      <div className="row">
        <Button onClick={close}>{save.isSuccess ? own.close : texts.cancel}</Button>
        {save.isSuccess ? null : (
          <Button kind="main" busy={save.isPending} onClick={() => save.mutate()}>
            {own.start}
          </Button>
        )}
      </div>
    </Dialog>
  );
}
