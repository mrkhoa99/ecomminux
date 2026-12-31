/** The parcels of an order, on its page. */
import { ask, Button, type Column, Dialog, Facts, Loading, shop, ShopForm, showTime, Table, Trouble, useChange, useMe, useShopForm } from "@ecomminux/admin";
import { useQueryClient } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { useMemo, useState } from "react";
import type { Order } from "../sales/index.ts";
import { labels, type Parcel, type ToSend, useNameOfPlace, useParcels } from "./parcels.ts";
import { texts } from "./texts.ts";

export default function ParcelsOfOrder({ record }: { record: Order }) {
  const { data, error, refetch } = useParcels(record.id);
  const { data: me } = useMe();
  const nameOf = useNameOfPlace();
  const columns = useMemo((): Column<ToSend>[] => {
    const names = new Map(record.lines.map((one) => [one.variant, one]));
    return [
      { id: "product", title: texts.product, cell: (one) => names.get(one.variant)?.name ?? one.variant },
      { id: "from", title: texts.from, cell: (one) => nameOf(one.location) },
      { id: "pieces", title: texts.pieces, cell: (one) => one.quantity, isNumber: true },
    ];
  }, [record, nameOf]);
  if (!data) return <Section>{error ? <Trouble error={error} again={() => void refetch()} /> : <Loading />}</Section>;
  const maySend = !!me?.permissions.includes("fulfilment.send");
  // Goods are kept for an order that waits for its payment too, but they must not leave.
  const isOpen = record.state === "confirmed" && data.to_send.length > 0;
  return (
    <Section>
      {data.parcels.map((one) => (
        <OneParcel key={one.id} parcel={one} mayChange={maySend} nameOf={nameOf} />
      ))}
      {isOpen ? (
        <>
          <h3>{texts.left}</h3>
          <Table name={texts.left} columns={columns} lines={data.to_send} empty={texts.nothingLeft} />
          {maySend ? (
            <p>
              <Link className="button main" to="/fulfilment/orders/$id/send" params={{ id: record.id }}>
                {texts.sendButton}
              </Link>
            </p>
          ) : null}
        </>
      ) : (
        <p>{data.parcels.length > 0 || record.state === "confirmed" ? texts.nothingLeft : texts.nothingSent}</p>
      )}
    </Section>
  );
}

function Section({ children }: { children: React.ReactNode }) {
  return (
    <section>
      <h2>{texts.title}</h2>
      {children}
    </section>
  );
}

function OneParcel({ parcel, mayChange, nameOf }: { parcel: Parcel; mayChange: boolean; nameOf: (id: string) => string }) {
  const [open, setOpen] = useState<"edit" | "back">();
  const close = () => setOpen(undefined);
  const facts = [
    { name: texts.state, value: texts.states[parcel.state] ?? parcel.state },
    { name: texts.inside, value: parcel.lines.map((one) => `${one.quantity} × ${one.name}`).join(", ") },
    ...(parcel.location ? [{ name: texts.from, value: nameOf(parcel.location) }] : []),
    { name: texts.sentAt, value: showTime(parcel.sent_at, parcel.time_zone) },
    ...(parcel.returned_at ? [{ name: texts.returnedAt, value: showTime(parcel.returned_at, parcel.time_zone) }] : []),
    { name: texts.carrier, value: parcel.carrier ?? "–" },
    { name: texts.tracking, value: parcel.tracking ?? "–" },
  ];
  return (
    <section aria-label={texts.parcel(parcel.id)}>
      <h3>{texts.parcel(parcel.id)}</h3>
      <Facts all={facts} />
      {mayChange ? (
        <div className="row">
          <Button onClick={() => setOpen("edit")}>{texts.edit}</Button>
          {parcel.state === "sent" ? <Button onClick={() => setOpen("back")}>{texts.back}</Button> : null}
        </div>
      ) : null}
      {open === "edit" ? <Edit parcel={parcel} close={close} /> : null}
      {open === "back" ? <Back parcel={parcel} close={close} /> : null}
    </section>
  );
}

function Edit({ parcel, close }: { parcel: Parcel; close: () => void }) {
  const queries = useQueryClient();
  const change = useChange((body: ReturnType<typeof labels>, headers) =>
    ask(shop.PUT("/v1/admin/fulfilment/parcels/{parcel}", { params: { path: { parcel: parcel.id } }, headers, body })),
  );
  const own = useShopForm(
    { carrier: parcel.carrier ?? "", tracking: parcel.tracking ?? "" },
    async (draft) => {
      await change.mutateAsync(labels(draft));
      await queries.invalidateQueries();
    },
    close,
  );
  return (
    <Dialog title={texts.edit} close={close}>
      <ShopForm of={own}>
        <own.form.AppField name="carrier">{(field) => <field.TextField label={texts.carrier} />}</own.form.AppField>
        <own.form.AppField name="tracking">{(field) => <field.TextField label={texts.tracking} spellCheck={false} />}</own.form.AppField>
        <div className="row">
          <Button onClick={close}>{texts.cancel}</Button>
          <own.form.Send>{texts.save}</own.form.Send>
        </div>
      </ShopForm>
    </Dialog>
  );
}

function Back({ parcel, close }: { parcel: Parcel; close: () => void }) {
  const queries = useQueryClient();
  const change = useChange(async (restock: boolean, headers) => {
    await ask(shop.POST("/v1/admin/fulfilment/parcels/{parcel}/return", { params: { path: { parcel: parcel.id } }, headers, body: { restock } }));
    await queries.invalidateQueries();
  });
  const mark = (restock: boolean) => change.mutate(restock, { onSuccess: close });
  return (
    <Dialog title={texts.backTitle} close={close}>
      <p>{texts.backWhy}</p>
      {change.error ? <Trouble error={change.error} withReasons /> : null}
      <div className="row">
        <Button onClick={close}>{texts.cancel}</Button>
        <Button busy={change.isPending} onClick={() => mark(false)}>
          {texts.damaged}
        </Button>
        <Button busy={change.isPending} onClick={() => mark(true)}>
          {texts.onShelf}
        </Button>
      </div>
    </Dialog>
  );
}
