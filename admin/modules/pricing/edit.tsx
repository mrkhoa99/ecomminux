/** The prices of all variants of a product in one market. */
import { ask, AskBeforeLeaving, Button, Loading, LongTable, Message, Refused, shop, ShopForm, showMoney, Title, Trouble, useChange, useMe, useProblems, useShopForm } from "@ecomminux/admin";
import { useStore } from "@tanstack/react-form";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Link, useParams } from "@tanstack/react-router";
import { type ReactNode, useState } from "react";
import { AtMarket } from "./at-market.tsx";
import { type Before, begin, onPage, removed, toPrices } from "./draft.ts";
import { type Market, nameOf, type OfVariant, usePrices, useProduct } from "./prices.ts";
import { texts } from "./texts.ts";

export default function PricesPage() {
  const { product = "" }: { product?: string } = useParams({ strict: false });
  const { data: known } = useProduct(product);
  return (
    <>
      <Title>{known ? texts.of(known.name) : texts.title}</Title>
      <p>{texts.hint}</p>
      <AtMarket>{(market) => <InMarket key={market.id} product={product} market={market} named={(one) => nameOf(one, known?.variants)} />}</AtMarket>
      <p>
        <Link to="/catalog/products/$id" params={{ id: product }}>
          {texts.toProduct}
        </Link>
      </p>
    </>
  );
}

interface Props {
  product: string;
  market: Market;
  named: (variant: OfVariant) => string;
}

function InMarket(props: Props) {
  const prices = usePrices(props.product);
  /** A new one begins the form again, with what is in the shop now. */
  const [round, setRound] = useState(0);
  const [saved, setSaved] = useState<number>();
  if (!prices.data) return prices.error ? <Trouble error={prices.error} again={() => void prices.refetch()} /> : <Loading />;
  const restart = async (number?: number) => {
    // Never the old prices with a new form.
    const { error } = await prices.refetch();
    if (error) throw error;
    setSaved(number);
    setRound((one) => one + 1);
  };
  return (
    <section>
      <h2>{props.market.name}</h2>
      <Tax market={props.market.id} />
      {saved === undefined ? null : <Message kind="good">{texts.saved(saved)}</Message>}
      <Form key={round} {...props} variants={prices.data.variants} restart={restart} />
    </section>
  );
}

/** Whoever does not know this sets prices that are wrong by the whole tax. */
function Tax({ market }: { market: string }) {
  const { data: me } = useMe();
  const { data } = useQuery({
    queryKey: ["pricing.tax", market],
    queryFn: () => ask(shop.GET("/v1/admin/tax/markets/{market}", { params: { path: { market } } })),
    enabled: !!me?.permissions.includes("tax.view"),
  });
  return data ? <p>{data.prices_include_tax ? texts.withTax : texts.withoutTax}</p> : null;
}

function Form({ market, named, variants, restart }: Props & { variants: OfVariant[]; restart: (saved?: number) => Promise<void> }) {
  const queries = useQueryClient();
  // As it was read first, so that nothing changes below the hands of somebody, and the versions fit the prices.
  const [first] = useState(variants);
  const [before] = useState(() =>
    first.map(({ id, prices }): Before => {
      const own = prices.find((one) => one.market === market.id);
      return { variant: id, price: own && { amount: own.price.amount, version: own.version } };
    }),
  );
  const [start] = useState(() => begin(before));
  const [forAll, setForAll] = useState("");
  type Body = { prices: ReturnType<typeof toPrices>["prices"] };
  const change = useChange((body: Body, headers) =>
    ask(shop.PUT("/v1/admin/pricing/markets/{market}/base-prices", { params: { path: { market: market.id } }, headers, body })),
  );
  const own = useShopForm(start, async ({ amounts }) => {
    const { prices, places } = toPrices(before, amounts, market.currency);
    if (prices.length > 0) {
      try {
        await change.mutateAsync({ prices });
      } catch (error) {
        if (!(error instanceof Refused)) throw error;
        // The shop says only that it cannot read an amount, and not what it wants.
        const problems = (error.problem.problems ?? []).map((one) => ({
          ...one,
          field: onPage(one.field, places),
          message: one.code === "invalid" && one.field.endsWith(".price") ? texts.example : one.message,
        }));
        throw new Refused({ ...error.problem, problems }, error.wait);
      }
      void queries.invalidateQueries();
    }
    await restart(prices.length);
  });
  const isChanged = useStore(own.form.store, (state) => !state.isDefaultValue);
  const losing = useStore(own.form.store, (state) => removed(before, state.values.amounts));
  const isConflict = own.error instanceof Refused && own.error.problem.code === "conflict";
  const cells = (line: number): ReactNode[] => {
    const one = first[line];
    if (!one) return [];
    const price = before[line]?.price;
    const name = named(one);
    return [
      name,
      price ? showMoney({ amount: price.amount, currency: market.currency }) : texts.noPrice,
      <own.form.AppField key="price" name={`amounts[${line}]`}>
        {(field) => <field.TextField isInTable label={texts.priceOf(name)} inputMode="decimal" autoComplete="off" />}
      </own.form.AppField>,
    ];
  };
  return (
    <>
      <AskBeforeLeaving when={isChanged} />
      {isConflict ? (
        <Message kind="bad">
          <p>{texts.changed}</p>
          <Button onClick={() => void restart().catch(() => undefined)}>{texts.load}</Button>
        </Message>
      ) : null}
      <ShopForm of={own}>
        {first.length > 1 ? (
          <div className="filters">
            <div className="field">
              <label htmlFor="price-for-all">{texts.all}</label>
              <input
                id="price-for-all"
                value={forAll}
                inputMode="decimal"
                autoComplete="off"
                aria-describedby="price-for-all-hint"
                onChange={(event) => setForAll(event.target.value)}
              />
              <p className="hint" id="price-for-all-hint">
                {texts.allHint}
              </p>
            </div>
            <Button onClick={() => forAll.trim() && own.form.setFieldValue("amounts", first.map(() => forAll.trim()))}>{texts.useForAll}</Button>
          </div>
        ) : null}
        <Lines currency={market.currency} name={market.name} count={first.length} keyOf={(line) => first[line]?.id ?? String(line)} cells={cells} />
        {losing > 0 ? <Message>{texts.removes(losing)}</Message> : null}
        <own.form.Send>{texts.save}</own.form.Send>
      </ShopForm>
    </>
  );
}

interface LinesProps {
  currency: string;
  name: string;
  count: number;
  keyOf: (line: number) => string;
  cells: (line: number) => ReactNode[];
}

/** Inside of the form, because it goes to the first line with a problem. */
function Lines({ currency, ...props }: LinesProps) {
  const lines = useProblems("amounts").map((one) => Number(/\[(\d+)\]/.exec(one.field)?.[1]));
  const columns = [
    { id: "variant", title: texts.variant },
    { id: "now", title: texts.now },
    { id: "price", title: texts.price(currency) },
  ];
  return <LongTable {...props} columns={columns} show={lines.length > 0 ? Math.min(...lines) : undefined} />;
}
