/** The orders that wait for a parcel. */
import { ask, type Column, type components, shop, showMoney, showTime, Table, Title } from "@ecomminux/admin";
import { useInfiniteQuery } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { useMemo } from "react";
import { texts } from "./texts.ts";

type Order = components["schemas"]["SalesOrderSummary"];

const columns: Column<Order>[] = [
  { id: "number", title: texts.number, cell: (one) => <Link to="/sales/orders/$id" params={{ id: one.id }}>{one.number}</Link> },
  { id: "time", title: texts.time, cell: (one) => showTime(one.created_at, one.time_zone) },
  { id: "email", title: texts.email, cell: (one) => one.email },
  { id: "total", title: texts.total, cell: (one) => showMoney(one.total), isNumber: true },
];

export default function OpenOrdersPage() {
  const open = useInfiniteQuery({
    queryKey: ["fulfilment.open"],
    queryFn: ({ pageParam }) => {
      const query = pageParam ? { limit: 50, after: pageParam } : { limit: 50 };
      return ask(shop.GET("/v1/admin/fulfilment/open-orders", { params: { query } }));
    },
    initialPageParam: "",
    getNextPageParam: (page) => page.next,
  });
  const lines = useMemo(() => open.data?.pages.flatMap((page) => page.items), [open.data]);
  return (
    <>
      <Title>{texts.toSend}</Title>
      <Table
        name={texts.toSend}
        columns={columns}
        lines={lines}
        empty={texts.nothingWaits}
        error={open.error}
        again={() => void open.refetch()}
        more={open.hasNextPage ? () => void open.fetchNextPage() : undefined}
        busy={open.isFetchingNextPage}
      />
    </>
  );
}
