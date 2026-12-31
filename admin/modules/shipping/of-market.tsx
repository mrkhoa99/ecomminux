/** The shipping methods of a market, on its page. */
import { askAll, type Column, Message, shop, showCountry, showMoney, Table, useMe } from "@ecomminux/admin";
import { useQuery } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { useMemo } from "react";
import type { Market } from "../catalog/index.ts";
import type { Method } from "./draft.ts";
import { texts } from "./texts.ts";

const where = ({ countries, only_postcodes, not_postcodes }: Method) =>
  [
    countries.map(showCountry).join(", ") || texts.everywhere,
    ...(only_postcodes.length ? [texts.only(only_postcodes.join(", "))] : []),
    ...(not_postcodes.length ? [texts.not(not_postcodes.join(", "))] : []),
  ].join(", ");

const prices = ({ rates, free_from }: Method) =>
  [
    ...rates.map(({ up_to, price }) => (up_to ? texts.upTo(up_to.toLocaleString(), showMoney(price)) : showMoney(price))),
    ...(free_from ? [texts.freeFrom(showMoney(free_from))] : []),
  ].join(", ");

export default function ShippingOfMarket({ record }: { record: Market }) {
  const { data: me } = useMe();
  const mayEdit = !!me?.permissions.includes("shipping.edit");
  const market = record.id;
  const { data, error, refetch } = useQuery({
    queryKey: ["shipping.methods", market],
    queryFn: () => askAll((after) => shop.GET("/v1/admin/shipping/methods", { params: { query: after ? { market, after } : { market } } })),
  });
  const columns = useMemo(
    (): Column<Method>[] => [
      {
        id: "name",
        title: texts.name,
        cell: (one) =>
          mayEdit ? (
            <Link to="/shipping/methods/$id" params={{ id: one.id }}>
              {one.name}
            </Link>
          ) : (
            one.name
          ),
      },
      { id: "where", title: texts.where, cell: where },
      { id: "prices", title: texts.prices, cell: prices },
      { id: "state", title: texts.state, cell: (one) => (one.active ? texts.offered : texts.notOffered) },
    ],
    [mayEdit],
  );
  const isMissing = data && !data.some((one) => one.active);
  return (
    <section>
      <h2>{texts.title}</h2>
      {isMissing ? <Message>{texts.none}</Message> : null}
      {data?.length === 0 ? null : <Table name={texts.title} columns={columns} lines={data} empty={texts.none} error={error} again={() => void refetch()} />}
      {mayEdit ? (
        <p>
          <Link className="button" to="/shipping/markets/$market/new" params={{ market }}>
            {texts.add}
          </Link>
        </p>
      ) : null}
    </section>
  );
}
