/** The stock of a product, on its page. */
import { Loading, LongTable, Trouble, useMe } from "@ecomminux/admin";
import { Link } from "@tanstack/react-router";
import type { Product } from "../catalog/index.ts";
import { together, useLevels, valuesOf } from "./levels.ts";
import { texts } from "./texts.ts";

const columns = [
  { id: "variant", title: texts.variant },
  { id: "shelf", title: texts.shelf },
  { id: "held", title: texts.held },
  { id: "left", title: texts.left },
];

export default function StockOfProduct({ record }: { record: Product }) {
  const { data, error, refetch } = useLevels(record.id, record.version);
  const { data: me } = useMe();
  if (record.variants.length === 0) return <Section><p>{texts.noVariants}</p></Section>;
  if (!data) return <Section>{error ? <Trouble error={error} again={() => void refetch()} /> : <Loading />}</Section>;
  const cells = (line: number) => {
    const one = data.variants[line];
    if (!one) return [];
    const sum = together(one.levels);
    const values = valuesOf(record.variants, one.id);
    return [
      <Link key="variant" to="/inventory/products/$product/variants/$variant" params={{ product: record.id, variant: one.id }}>
        {values ? `${one.sku}, ${values}` : one.sku}
      </Link>,
      sum?.quantity ?? texts.neverCounted,
      sum?.reserved ?? "–",
      sum?.left ?? "–",
    ];
  };
  return (
    <Section>
      <LongTable name={texts.title} columns={columns} count={data.variants.length} keyOf={(line) => data.variants[line]?.id ?? String(line)} cells={cells} />
      {me?.permissions.includes("inventory.edit") ? (
        <p>
          <Link className="button" to="/inventory/products/$product/count" params={{ product: record.id }}>
            {texts.count}
          </Link>
        </p>
      ) : null}
    </Section>
  );
}

function Section({ children }: { children: React.ReactNode }) {
  return (
    <section>
      <h2>{texts.title}</h2>
      {children}
    </section>
  );
}
