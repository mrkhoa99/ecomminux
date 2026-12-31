/** What a market could sell if it had a price. */
import { ask, type Column, shop, type paths, Table, Title, useMe } from "@ecomminux/admin";
import { useInfiniteQuery } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { useMemo } from "react";
import { AtMarket } from "./at-market.tsx";
import type { Market } from "./prices.ts";
import { texts } from "./texts.ts";

type Missing = paths["/v1/admin/pricing/markets/{market}/missing-prices"]["get"]["responses"][200]["content"]["application/json"]["items"][number];

export default function MissingPage() {
  return (
    <>
      <Title>{texts.missing}</Title>
      <p>{texts.missingHint}</p>
      <AtMarket>{(market) => <List key={market.id} market={market} />}</AtMarket>
    </>
  );
}

function List({ market }: { market: Market }) {
  const { data: me } = useMe();
  const mayEdit = !!me?.permissions.includes("pricing.edit");
  const missing = useInfiniteQuery({
    queryKey: ["pricing.missing", market.id],
    queryFn: ({ pageParam }) => {
      const query = pageParam ? { limit: 50, after: pageParam } : { limit: 50 };
      return ask(shop.GET("/v1/admin/pricing/markets/{market}/missing-prices", { params: { path: { market: market.id }, query } }));
    },
    initialPageParam: "",
    getNextPageParam: (page) => page.next,
  });
  const lines = useMemo(() => missing.data?.pages.flatMap((page) => page.items), [missing.data]);
  const columns = useMemo(
    (): Column<Missing>[] => [
      {
        id: "sku",
        title: texts.sku,
        cell: (one) =>
          mayEdit ? (
            <Link to="/pricing/products/$product" params={{ product: one.product }} search={{ market: market.id }}>
              {one.sku}
            </Link>
          ) : (
            one.sku
          ),
      },
    ],
    [mayEdit, market.id],
  );
  return (
    <section>
      <h2>{market.name}</h2>
      <Table
        name={market.name}
        columns={columns}
        lines={lines}
        empty={texts.nothingMissing}
        error={missing.error}
        again={() => void missing.refetch()}
        more={missing.hasNextPage ? () => void missing.fetchNextPage() : undefined}
        busy={missing.isFetchingNextPage}
      />
    </section>
  );
}
