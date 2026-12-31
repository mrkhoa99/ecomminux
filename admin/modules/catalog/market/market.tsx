/** One market, with its channels and what other modules know about it. */
import { ask, Button, Dialog, Facts, Loading, Message, Place, shop, ShopForm, Title, Trouble, useChange, useMe, useShopForm } from "@ecomminux/admin";
import { useQueryClient } from "@tanstack/react-query";
import { Link, useParams } from "@tanstack/react-router";
import { useState } from "react";
import type { Market } from "../index.ts";
import { Channels } from "./channels.tsx";
import { MarketForm } from "./form.tsx";
import { useMarkets } from "./markets.tsx";
import { texts } from "./texts.ts";

export default function MarketPage() {
  const { id = "" }: { id?: string } = useParams({ strict: false });
  const { data, error, refetch } = useMarkets();
  const market = data?.find((one) => one.id === id);
  return (
    <>
      {market ? (
        <Shown key={id} market={market} />
      ) : (
        <>
          <Title>{texts.market}</Title>
          {data ? <p>{texts.unknown}</p> : error ? <Trouble error={error} again={() => void refetch()} /> : <Loading />}
        </>
      )}
      <p>
        <Link to="/catalog/markets">{texts.back}</Link>
      </p>
    </>
  );
}

function Shown({ market }: { market: Market }) {
  const queries = useQueryClient();
  const { data: me } = useMe();
  const mayEdit = !!me?.permissions.includes("catalog.manage_markets");
  const [isAsking, setAsking] = useState(false);
  /** A new one begins the form again, with what is in the shop now. */
  const [round, setRound] = useState(0);
  const [isSaved, setSaved] = useState(false);
  const restart = (saved: boolean) => {
    setSaved(saved);
    setRound((one) => one + 1);
  };
  const facts = [
    { name: texts.state, value: market.open ? texts.open : texts.closed },
    { name: texts.code, value: market.code },
  ];
  return (
    <>
      <Title>{market.name}</Title>
      {mayEdit ? (
        <div className="row">
          <Button onClick={() => setAsking(true)}>{market.open ? texts.closeIt : texts.openIt}</Button>
        </div>
      ) : null}
      {isAsking ? <OpenOrClose market={market} close={() => setAsking(false)} /> : null}
      <Facts all={facts} />
      <Channels market={market.id} mayEdit={mayEdit} />
      <Place name="catalog.market.panels" record={market} />
      <section>
        <h2>{texts.settings}</h2>
        {isSaved ? <Message kind="good">{texts.saved}</Message> : null}
        <MarketForm
          key={`${round} ${mayEdit}`}
          market={market}
          isLocked={!mayEdit}
          done={() => restart(true)}
          again={() => void queries.refetchQueries({ queryKey: ["catalog.markets"] }).then(() => restart(false))}
        />
      </section>
    </>
  );
}

function OpenOrClose({ market, close }: { market: Market; close: () => void }) {
  const queries = useQueryClient();
  // The question stays the same while the answer comes in.
  const [{ id, version, open }] = useState(market);
  const change = useChange((next: boolean, headers) =>
    ask(shop.PATCH("/v1/admin/catalog/markets/{id}", { params: { path: { id } }, headers, body: { version, open: next } })),
  );
  const own = useShopForm(
    {},
    async () => {
      try {
        await change.mutateAsync(!open);
      } finally {
        // Also after a refusal, because somebody else may have changed it.
        await queries.invalidateQueries();
      }
    },
    close,
  );
  const title = open ? texts.closeIt : texts.openIt;
  return (
    <Dialog title={title} close={close}>
      <p>{open ? texts.closeWhy : texts.openWhy}</p>
      <ShopForm of={own}>
        <div className="row">
          <Button onClick={close}>{texts.cancel}</Button>
          <own.form.Send>{title}</own.form.Send>
        </div>
      </ShopForm>
    </Dialog>
  );
}
