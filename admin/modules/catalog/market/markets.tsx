/** Where the shop sells. */
import { askAll, type Column, shop, Table, Title, useMe } from "@ecomminux/admin";
import { useQuery } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import type { Market } from "../index.ts";
import { countryName } from "./names.ts";
import { texts } from "./texts.ts";

export const useMarkets = () =>
  useQuery({
    queryKey: ["catalog.markets"],
    queryFn: () => askAll((after) => shop.GET("/v1/admin/catalog/markets", { params: { query: after ? { after } : {} } })),
  });

const columns: Column<Market>[] = [
  {
    id: "name",
    title: texts.name,
    cell: (one) => (
      <Link to="/catalog/markets/$id" params={{ id: one.id }}>
        {one.name}
      </Link>
    ),
  },
  { id: "code", title: texts.code, cell: (one) => one.code },
  { id: "currency", title: texts.currency, cell: (one) => one.currency },
  { id: "countries", title: texts.countries, cell: (one) => (one.rest ? texts.rest : one.countries.map(countryName).join(", ") || texts.noCountry) },
  { id: "state", title: texts.state, cell: (one) => (one.open ? texts.open : texts.closed) },
];

export default function MarketsPage() {
  const { data, error, refetch } = useMarkets();
  const { data: me } = useMe();
  return (
    <>
      <Title>{texts.title}</Title>
      <p>{texts.about}</p>
      {me?.permissions.includes("catalog.manage_markets") ? (
        <p>
          <Link className="button" to="/catalog/markets/new">
            {texts.add}
          </Link>
        </p>
      ) : null}
      <Table name={texts.title} columns={columns} lines={data} empty={texts.empty} error={error} again={() => void refetch()} />
    </>
  );
}
