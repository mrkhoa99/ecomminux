/** How an order is paid, on its page. */
import { ask, Facts, Loading, shop, showMoney, showTime, Trouble } from "@ecomminux/admin";
import { useQuery } from "@tanstack/react-query";
import type { Order } from "../sales/index.ts";
import { texts } from "./texts.ts";

export default function PaymentOfOrder({ record }: { record: Order }) {
  return (
    <section>
      <h2>{texts.title}</h2>
      {record.payment ? <Payment id={record.payment} /> : <p>{texts.free}</p>}
    </section>
  );
}

function Payment({ id }: { id: string }) {
  const { data, error, refetch } = useQuery({
    queryKey: ["payment.payment", id],
    queryFn: () => ask(shop.GET("/v1/admin/payment/payments/{payment}", { params: { path: { payment: id } } })),
  });
  if (error) return <Trouble error={error} again={() => void refetch()} />;
  if (!data) return <Loading />;
  const all = [
    { name: texts.state, value: texts.states[data.state] ?? data.state },
    { name: texts.method, value: data.provider },
    { name: texts.amount, value: showMoney(data.amount) },
    { name: texts.changed, value: showTime(data.changed_at, data.time_zone) },
  ];
  return (
    <>
      <Facts all={all} />
      {data.test ? <p className="hint">{texts.test}</p> : null}
    </>
  );
}
