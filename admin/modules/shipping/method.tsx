import { ask, Loading, shop, Title, Trouble } from "@ecomminux/admin";
import { useQuery } from "@tanstack/react-query";
import { useParams } from "@tanstack/react-router";
import { useState } from "react";
import { MethodForm, ToMarket } from "./form.tsx";
import { useMarkets } from "./markets.ts";
import { texts } from "./texts.ts";

export default function MethodPage() {
  const { id = "" }: { id?: string } = useParams({ strict: false });
  const markets = useMarkets();
  const method = useQuery({
    queryKey: ["shipping.method", id],
    queryFn: () => ask(shop.GET("/v1/admin/shipping/methods/{id}", { params: { path: { id } } })),
  });
  /** A new one begins the form again, with what is in the shop now. */
  const [round, setRound] = useState(0);
  const market = markets.data?.find((one) => one.id === method.data?.market);
  const error = method.error ?? markets.error;
  if (!method.data || !market) {
    const again = () => void Promise.all([method.refetch(), markets.refetch()]);
    return (
      <>
        <Title>{texts.title}</Title>
        {error ? <Trouble error={error} again={again} /> : <Loading />}
      </>
    );
  }
  return (
    <>
      <Title>{method.data.name}</Title>
      <MethodForm key={`${id} ${round}`} market={market} method={method.data} again={() => void method.refetch().then(() => setRound((one) => one + 1))} />
      <ToMarket id={market.id} />
    </>
  );
}
