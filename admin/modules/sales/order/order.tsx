/** One order, as it was bought. */
import { ask, type Column, Facts, Loading, Place, shop, showMoney, showTime, Table, Title, Trouble, useMe } from "@ecomminux/admin";
import { useQuery } from "@tanstack/react-query";
import { Link, useParams } from "@tanstack/react-router";
import type { Order } from "../index.ts";
import { texts } from "../texts.ts";

type Line = Order["lines"][number];

const columns: Column<Line>[] = [
  {
    id: "product",
    title: texts.product,
    cell: (one) => (
      <>
        {one.name}
        <div className="small">{Object.entries(one.options).map(([name, value]) => `${name}: ${value}`).join(", ")}</div>
      </>
    ),
  },
  { id: "sku", title: texts.sku, cell: (one) => one.sku },
  { id: "quantity", title: texts.quantity, cell: (one) => one.quantity, isNumber: true },
  { id: "total", title: texts.before, cell: (one) => showMoney(one.total), isNumber: true },
  { id: "discount", title: texts.discount, cell: (one) => showMoney(one.discount), isNumber: true },
];

export default function OrderPage() {
  const { id = "" }: { id?: string } = useParams({ strict: false });
  const { data, error, refetch } = useQuery({
    queryKey: ["sales.order", id],
    queryFn: () => ask(shop.GET("/v1/admin/sales/orders/{order}", { params: { path: { order: id } } })),
  });
  if (data) return <Shown order={data} />;
  return (
    <>
      <Title>{texts.title}</Title>
      {error ? <Trouble error={error} again={() => void refetch()} /> : <Loading />}
      <p>
        <Link to="/sales/orders">{texts.back}</Link>
      </p>
    </>
  );
}

function Shown({ order }: { order: Order }) {
  const { address } = order;
  const { data: me } = useMe();
  const place = [address.postcode, address.city, address.region].filter(Boolean).join(" ");
  const facts = [
    { name: texts.time, value: showTime(order.created_at, order.time_zone) },
    { name: texts.kind, value: order.guest ? texts.guest : order.customer && me?.permissions.includes("customer.view") ? <Link to="/customer/accounts/$id" params={{ id: order.customer }}>{texts.customer}</Link> : texts.customer },
    { name: texts.email, value: order.email },
    { name: texts.channel, value: order.channel },
  ];
  const amounts = [
    { name: texts.goods, value: showMoney(order.goods) },
    { name: texts.discount, value: showMoney(order.discount) },
    ...(order.shipping ? [{ name: texts.shipping, value: showMoney(order.shipping) }] : []),
    { name: order.prices_include_tax ? texts.taxIncluded : texts.tax, value: showMoney(order.tax) },
    { name: texts.total, value: showMoney(order.total) },
  ];
  return (
    <>
      <Title>{texts.order(order.number)}</Title>
      <div className="row">
        <strong className="state">{texts.states[order.state] ?? order.state}</strong>
        <Place name="sales.order.actions" record={order} />
      </div>
      {order.cancel_reason ? <p>{texts.reasons[order.cancel_reason] ?? order.cancel_reason}</p> : null}
      <h2>{texts.summary}</h2>
      <Facts all={facts} />
      <h2>{texts.lines}</h2>
      <Table name={texts.lines} columns={columns} lines={order.lines} empty="–" />
      <h2>{texts.amounts}</h2>
      <Facts all={amounts} />
      <h2>{texts.address}</h2>
      {order.shipping ? null : <p>{texts.nothingSent}</p>}
      <address>
        {[address.name, address.company, address.street, place, address.country].filter(Boolean).map((line, number) => (
          <div key={number}>{line}</div>
        ))}
        {address.phone ? <div>{texts.phone(address.phone)}</div> : null}
      </address>
      {order.shipping_name ? <p>{order.shipping_name}</p> : null}
      <Place name="sales.order.panels" record={order} />
    </>
  );
}
