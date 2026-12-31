/** Sends a parcel. It begins with everything that is left. */
import { ask, AskBeforeLeaving, Loading, Message, Refused, shop, ShopForm, Title, Trouble, useChange, useShopForm } from "@ecomminux/admin";
import { useStore } from "@tanstack/react-form";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Link, useNavigate, useParams } from "@tanstack/react-router";
import { useState } from "react";
import type { Order } from "../sales/index.ts";
import { type Draft, onPage, toLines } from "./draft.ts";
import { labels, type ToSend, useNameOfPlace, useParcels } from "./parcels.ts";
import { texts } from "./texts.ts";

export default function SendPage() {
  const { id = "" }: { id?: string } = useParams({ strict: false });
  const order = useQuery({
    queryKey: ["sales.order", id],
    queryFn: () => ask(shop.GET("/v1/admin/sales/orders/{order}", { params: { path: { order: id } } })),
  });
  const parcels = useParcels(id);
  const error = order.error ?? parcels.error;
  const again = () => {
    void order.refetch();
    void parcels.refetch();
  };
  return (
    <>
      <Title>{order.data ? texts.sendTitle(order.data.number) : texts.sendButton}</Title>
      {order.data && parcels.data ? (
        // As it was read first, so that nothing changes below the hands of somebody.
        <Forms order={order.data} toSend={parcels.data.to_send} />
      ) : error ? (
        <Trouble error={error} again={again} />
      ) : (
        <Loading />
      )}
      <p>
        <Link to="/sales/orders/$id" params={{ id }}>
          {texts.toOrder}
        </Link>
      </p>
    </>
  );
}

function Forms({ order, toSend }: { order: Order; toSend: ToSend[] }) {
  const [first] = useState(toSend);
  const nameOf = useNameOfPlace();
  if (order.state !== "confirmed") return <p>{texts.notConfirmed}</p>;
  if (first.length === 0) return <p>{texts.nothingLeft}</p>;
  const places = [...new Set(first.map((one) => one.location))];
  return (
    <>
      <p>{texts.zero}</p>
      {order.payment ? <Message>{texts.money}</Message> : null}
      {places.map((place) => (
        <section key={place}>
          <h2>{`${texts.from} ${nameOf(place)}`}</h2>
          <Form order={order} location={place} held={first.filter((one) => one.location === place)} button={places.length > 1 ? texts.sendFrom(nameOf(place)) : texts.send} />
        </section>
      ))}
    </>
  );
}

function Form({ order, location, held, button }: { order: Order; location: string; held: ToSend[]; button: string }) {
  const queries = useQueryClient();
  const go = useNavigate();
  const params = { path: { order: order.id } };
  type Body = { location: string; lines: { variant: string; quantity: number }[]; carrier?: string; tracking?: string };
  const change = useChange((body: Body, headers) => ask(shop.POST("/v1/admin/fulfilment/orders/{order}/parcels", { params, headers, body })));
  const [start] = useState((): Draft => ({ lines: held.map(({ variant, quantity }) => ({ variant, quantity })), carrier: "", tracking: "" }));
  const own = useShopForm(
    start,
    async (draft) => {
      const { lines, places } = toLines(draft);
      try {
        await change.mutateAsync({ location, lines, ...labels(draft) });
      } catch (error) {
        if (!(error instanceof Refused)) throw error;
        const problems = (error.problem.problems ?? []).map((one) => ({ ...one, field: onPage(one.field, places) }));
        throw new Refused({ ...error.problem, problems }, error.wait);
      }
    },
    () => {
      void queries.invalidateQueries();
      void go({ to: "/sales/orders/$id", params: { id: order.id }, replace: true, ignoreBlocker: true });
    },
  );
  const isChanged = useStore(own.form.store, (state) => !state.isDefaultValue);
  return (
    <>
      <AskBeforeLeaving when={isChanged} />
      <ShopForm of={own}>
        {held.map((one, place) => {
          const line = order.lines.find((other) => other.variant === one.variant);
          const name = [line?.name ?? one.variant, ...Object.values(line?.options ?? {})].join(", ");
          return (
            <own.form.AppField key={one.variant} name={`lines[${place}].quantity`}>
              {(field) => <field.TextField label={name} hint={texts.held(line?.sku ?? "", one.quantity)} inputMode="numeric" autoComplete="off" />}
            </own.form.AppField>
          );
        })}
        <own.form.AppField name="carrier">{(field) => <field.TextField label={texts.carrier} hint={texts.seen} />}</own.form.AppField>
        <own.form.AppField name="tracking">{(field) => <field.TextField label={texts.tracking} hint={texts.seen} spellCheck={false} autoComplete="off" />}</own.form.AppField>
        <own.form.Send>{button}</own.form.Send>
      </ShopForm>
    </>
  );
}
