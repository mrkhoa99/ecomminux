/** The weights of a product, on its page. */
import { Loading, LongTable, Message, Trouble, useMe } from "@ecomminux/admin";
import { Link } from "@tanstack/react-router";
import { type ReactNode, useMemo } from "react";
import type { Product } from "../catalog/index.ts";
import { texts } from "./texts.ts";
import { nameOf, useNotShipped, useWeights } from "./variants.ts";

const own = texts.weights;
const columns = [
  { id: "variant", title: own.variant },
  { id: "weight", title: own.title },
];

export default function WeightsOfProduct({ record }: { record: Product }) {
  const { variants } = record;
  const weights = useWeights(useMemo(() => variants.map((one) => one.id), [variants]));
  const notShipped = useNotShipped();
  const { data: me } = useMe();
  if (variants.length === 0) return <Section><p>{own.noVariants}</p></Section>;
  if (!weights.data || !notShipped.data) {
    const error = weights.error ?? notShipped.error;
    const again = () => void Promise.all([weights.refetch(), notShipped.refetch()]);
    return <Section>{error ? <Trouble error={error} again={again} /> : <Loading />}</Section>;
  }
  const shipped = variants.filter((one) => !notShipped.data.includes(one.delivery));
  if (shipped.length === 0) return <Section><p>{own.nothingShipped}</p></Section>;
  const isMissing = shipped.some((one) => !one.archived && !weights.data.has(one.id));
  const cells = (line: number): ReactNode[] => {
    const one = variants[line];
    if (!one) return [];
    const grams = weights.data.get(one.id);
    return [nameOf(one), !shipped.includes(one) ? own.notShipped : grams === undefined ? own.none : own.grams(grams)];
  };
  return (
    <Section>
      {isMissing ? <Message>{own.missing}</Message> : null}
      <LongTable name={own.title} columns={columns} count={variants.length} keyOf={(line) => variants[line]?.id ?? String(line)} cells={cells} />
      {me?.permissions.includes("shipping.edit") ? (
        <p>
          <Link className="button" to="/shipping/products/$product" params={{ product: record.id }}>
            {own.set}
          </Link>
        </p>
      ) : null}
    </Section>
  );
}

function Section({ children }: { children: ReactNode }) {
  return (
    <section>
      <h2>{own.title}</h2>
      {children}
    </section>
  );
}
