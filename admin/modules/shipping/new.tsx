import { Loading, Title, Trouble } from "@ecomminux/admin";
import { useParams } from "@tanstack/react-router";
import { MethodForm, ToMarket } from "./form.tsx";
import { useMarkets } from "./markets.ts";
import { texts } from "./texts.ts";

export default function NewMethodPage() {
  const { market = "" }: { market?: string } = useParams({ strict: false });
  const { data, error, refetch } = useMarkets();
  const own = data?.find((one) => one.id === market);
  return (
    <>
      <Title>{own ? texts.newIn(own.name) : texts.add}</Title>
      {own ? <MethodForm key={market} market={own} /> : data ? <p>{texts.unknownMarket}</p> : error ? <Trouble error={error} again={() => void refetch()} /> : <Loading />}
      <ToMarket id={market} />
    </>
  );
}
