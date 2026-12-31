/** The prices of a product in all markets, on its page. */
import { Loading, LongTable, showMoney, Trouble, useMe } from "@ecomminux/admin";
import { Link } from "@tanstack/react-router";
import type { ReactNode } from "react";
import type { Product } from "../catalog/index.ts";
import { nameOf, useMarkets, usePrices } from "./prices.ts";
import { texts } from "./texts.ts";

export default function PricesOfProduct({ record }: { record: Product }) {
  const prices = usePrices(record.id, record.version);
  const markets = useMarkets();
  const { data: me } = useMe();
  if (record.variants.length === 0) return <Section><p>{texts.noVariants}</p></Section>;
  if (!prices.data || !markets.data) {
    const error = prices.error ?? markets.error;
    const again = () => void Promise.all([prices.refetch(), markets.refetch()]);
    return <Section>{error ? <Trouble error={error} again={again} /> : <Loading />}</Section>;
  }
  const { variants } = prices.data;
  const columns = [{ id: "variant", title: texts.variant }, ...markets.data.map(({ id, name }) => ({ id, title: name }))];
  const cells = (line: number): ReactNode[] => {
    const one = variants[line];
    if (!one) return [];
    const inMarket = (id: string) => one.prices.find((other) => other.market === id)?.price;
    return [
      nameOf(one, record.variants),
      ...markets.data.map(({ id }) => {
        const price = inMarket(id);
        return price ? showMoney(price) : texts.noPrice;
      }),
    ];
  };
  return (
    <Section>
      <LongTable name={texts.title} columns={columns} count={variants.length} keyOf={(line) => variants[line]?.id ?? String(line)} cells={cells} />
      {me?.permissions.includes("pricing.edit") ? (
        <p>
          <Link className="button" to="/pricing/products/$product" params={{ product: record.id }}>
            {texts.set}
          </Link>
        </p>
      ) : null}
    </Section>
  );
}

function Section({ children }: { children: ReactNode }) {
  return (
    <section>
      <h2>{texts.title}</h2>
      {children}
    </section>
  );
}
