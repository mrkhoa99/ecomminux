/** What a customer has ordered, on the page of the customer. */
import { ask, type Column, shop, showMoney, showTime, Table } from "@ecomminux/admin";
import { useInfiniteQuery } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { useMemo } from "react";
import type { Customer } from "../customer/index.ts";
import type { ListedOrder } from "./index.ts";
import { texts } from "./texts.ts";

const columns: Column<ListedOrder>[] = [
  { id: "number", title: texts.number, cell: (one) => <Link to="/sales/orders/$id" params={{ id: one.id }}>{one.number}</Link> },
  { id: "time", title: texts.time, cell: (one) => showTime(one.created_at, one.time_zone) },
  { id: "state", title: texts.state, cell: (one) => texts.states[one.state] ?? one.state },
  { id: "total", title: texts.total, cell: (one) => showMoney(one.total), isNumber: true },
];

export default function OrdersOfCustomer({ record }: { record: Customer }) {
  const orders = useInfiniteQuery({
    queryKey: ["sales.of-customer", record.id],
    queryFn: ({ pageParam }) => {
      // By the account. Anybody can write this email address into an order.
      const query = { customer: record.id, limit: 20, ...(pageParam ? { after: pageParam } : {}) };
      return ask(shop.GET("/v1/admin/sales/orders", { params: { query } }));
    },
    initialPageParam: "",
    getNextPageParam: (page) => page.next,
  });
  const lines = useMemo(() => orders.data?.pages.flatMap((page) => page.items), [orders.data]);
  return (
    <section>
      <h2>{texts.title}</h2>
      <Table
        name={texts.title}
        columns={columns}
        lines={lines}
        empty={texts.noneOfCustomer}
        error={orders.error}
        again={() => void orders.refetch()}
        more={orders.hasNextPage ? () => void orders.fetchNextPage() : undefined}
        busy={orders.isFetchingNextPage}
      />
    </section>
  );
}
