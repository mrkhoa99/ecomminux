/** The list of orders. What somebody looks for is in the address, so it can be sent to others, and is there again after going back. */
import { ask, Button, type Column, Place, shop, ShopForm, showMoney, showTime, Table, Title, Trouble, useColumns, useShopForm } from "@ecomminux/admin";
import { useInfiniteQuery, useQuery } from "@tanstack/react-query";
import { Link, useNavigate, useSearch } from "@tanstack/react-router";
import { useMemo } from "react";
import { daysOf, type Span, todayIn } from "./days.ts";
import type { ListedOrder, OrderFilter } from "./index.ts";
import { texts } from "./texts.ts";

const columns: Column<ListedOrder>[] = [
  {
    id: "number",
    title: texts.number,
    cell: (one) => (
      <Link to="/sales/orders/$id" params={{ id: one.id }}>
        {one.number}
      </Link>
    ),
  },
  { id: "time", title: texts.time, cell: (one) => showTime(one.created_at, one.time_zone) },
  { id: "email", title: texts.email, cell: (one) => one.email },
  { id: "state", title: texts.state, cell: (one) => texts.states[one.state] ?? one.state },
  { id: "total", title: texts.total, cell: (one) => showMoney(one.total), isNumber: true },
];

const clean = (filter: OrderFilter): OrderFilter =>
  Object.fromEntries(Object.entries(filter).filter(([, value]) => value !== undefined && value !== ""));

function Filters({ filter, change }: { filter: OrderFilter; change: (part: OrderFilter) => void }) {
  const { find = "", state = "", from = "", until = "" } = filter;
  const own = useShopForm({ find, state: state as string, from, until }, async (values) => change(values as OrderFilter));
  const { AppField, Send } = own.form;
  const states = Object.entries(texts.states).map(([value, label]) => ({ value, label }));
  return (
    <ShopForm of={own}>
      <div className="filters">
        <AppField name="find">{(field) => <field.TextField label={texts.find} type="search" spellCheck={false} />}</AppField>
        <AppField name="state">
          {(field) => <field.ChoiceField label={texts.state} choices={[{ value: "", label: texts.allStates }, ...states]} />}
        </AppField>
        <AppField name="from">{(field) => <field.TextField label={texts.from} type="date" />}</AppField>
        <AppField name="until">{(field) => <field.TextField label={texts.until} type="date" />}</AppField>
        <Send>{texts.search}</Send>
      </div>
    </ShopForm>
  );
}

/** The shop adds up. This page only shows it. */
function Sum({ from, until }: { from: string; until: string }) {
  const sums = useQuery({
    queryKey: ["sales.sums", from, until],
    queryFn: () => ask(shop.GET("/v1/admin/sales/sums", { params: { query: { from, until } } })),
  });
  if (sums.error) return <Trouble error={sums.error} again={() => void sums.refetch()} />;
  if (!sums.data) return null;
  if (sums.data.lines.length === 0) return <p>{texts.noneConfirmed}</p>;
  return sums.data.lines.map((one) => (
    <p key={one.currency}>
      <strong>{texts.confirmed(one.orders, showMoney(one.total))}</strong>
    </p>
  ));
}

export default function OrdersPage() {
  const search: Record<string, unknown> = useSearch({ strict: false });
  const navigate = useNavigate();
  // An address can have a number where the API wants a text.
  const filter: OrderFilter = clean(Object.fromEntries(Object.entries(search).map(([name, value]) => [name, String(value)])));
  const change = (part: OrderFilter) => void navigate({ to: "/sales/orders", search: clean({ ...filter, ...part }) });
  const orders = useInfiniteQuery({
    queryKey: ["sales.orders", filter],
    queryFn: ({ pageParam }) => {
      const query = { ...filter, limit: 50, ...(pageParam ? { after: pageParam } : {}) };
      return ask(shop.GET("/v1/admin/sales/orders", { params: { query } }));
    },
    initialPageParam: "",
    getNextPageParam: (page) => page.next,
  });
  const lines = useMemo(() => orders.data?.pages.flatMap((page) => page.items), [orders.data]);
  const all = useColumns("sales.orders.columns", columns);
  const spans: [Span, string][] = [["today", texts.today], ["week", texts.week], ["month", texts.month]];
  const channel = useQuery({
    queryKey: ["sales.today"],
    queryFn: () => ask(shop.GET("/v1/catalog/open-channels/{channel}", { params: { path: { channel: "default" } } })),
    retry: false,
  });
  // A shop that has closed this channel gets the day of the computer.
  const days = (span: Span) => daysOf(span, todayIn(channel.data?.time_zone));
  const isNow = (span: Span) => days(span).from === filter.from && days(span).until === filter.until;
  return (
    <>
      <Title>{texts.title}</Title>
      <div className="row" role="group" aria-label={texts.days}>
        {spans.map(([span, name]) => (
          <Button key={span} aria-pressed={isNow(span)} disabled={channel.isPending} onClick={() => change(days(span))}>
            {name}
          </Button>
        ))}
        <Button aria-pressed={!filter.from && !filter.until} onClick={() => change({ from: "", until: "" })}>
          {texts.all}
        </Button>
      </div>
      <Filters key={JSON.stringify(filter)} filter={filter} change={change} />
      <Place name="sales.orders.filters" filter={filter} change={change} />
      {filter.from && filter.until && filter.from <= filter.until ? <Sum from={filter.from} until={filter.until} /> : <p className="hint">{texts.noSum}</p>}
      <Table
        name={texts.title}
        columns={all}
        lines={lines}
        empty={texts.empty}
        error={orders.error}
        again={() => void orders.refetch()}
        more={orders.hasNextPage ? () => void orders.fetchNextPage() : undefined}
        busy={orders.isFetchingNextPage}
      />
    </>
  );
}
