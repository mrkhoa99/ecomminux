/** Everything that was counted at a location. */
import { ask, type Column, type components, shop, Table, Title } from "@ecomminux/admin";
import { useInfiniteQuery } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { useMemo } from "react";
import { left } from "./levels.ts";
import { AtLocation } from "./place.tsx";
import { texts } from "./texts.ts";

type Listed = components["schemas"]["InventoryListedLevel"];

const columns: Column<Listed>[] = [
  {
    id: "sku",
    title: texts.sku,
    cell: (one) => (
      <Link to="/inventory/products/$product/variants/$variant" params={{ product: one.product, variant: one.variant }}>
        {one.sku}
      </Link>
    ),
  },
  { id: "shelf", title: texts.shelf, cell: (one) => one.quantity, isNumber: true },
  { id: "held", title: texts.held, cell: (one) => one.reserved, isNumber: true },
  { id: "left", title: texts.left, cell: left, isNumber: true },
];

export default function StockPage() {
  return (
    <>
      <Title>{texts.title}</Title>
      <AtLocation>{({ id, name }) => <Levels key={id} location={id} name={name} />}</AtLocation>
    </>
  );
}

function Levels({ location, name }: { location: string; name: string }) {
  const levels = useInfiniteQuery({
    queryKey: ["inventory.at", location],
    queryFn: ({ pageParam }) => {
      const query = pageParam ? { limit: 50, after: pageParam } : { limit: 50 };
      return ask(shop.GET("/v1/admin/inventory/locations/{id}/levels", { params: { path: { id: location }, query } }));
    },
    initialPageParam: "",
    getNextPageParam: (page) => page.next,
  });
  const lines = useMemo(() => levels.data?.pages.flatMap((page) => page.items), [levels.data]);
  return (
    <section>
      <h2>{name}</h2>
      <Table
        name={name}
        columns={columns}
        lines={lines}
        empty={texts.nothingHere}
        error={levels.error}
        again={() => void levels.refetch()}
        more={levels.hasNextPage ? () => void levels.fetchNextPage() : undefined}
        busy={levels.isFetchingNextPage}
      />
    </section>
  );
}
