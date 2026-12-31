/** Staff look at a shelf, and enter what is there: all variants of a product at one location. */
import { ask, AskBeforeLeaving, Button, Loading, LongTable, Message, Refused, shop, ShopForm, Title, Trouble, useChange, useProblems, useShopForm } from "@ecomminux/admin";
import { useStore } from "@tanstack/react-form";
import { useQueryClient } from "@tanstack/react-query";
import { Link, useParams } from "@tanstack/react-router";
import { type ReactNode, useState } from "react";
import { type Before, begin, onPage, toCount } from "./draft.ts";
import { type OfVariant, useLevels, useProduct, valuesOf } from "./levels.ts";
import { AtLocation } from "./place.tsx";
import { texts } from "./texts.ts";

export default function CountPage() {
  const { product = "" }: { product?: string } = useParams({ strict: false });
  const known = useProduct(product);
  return (
    <>
      <Title>{known ? texts.countTitle(known.name) : texts.count}</Title>
      <p>{texts.countHint}</p>
      <AtLocation>{({ id, name }) => <Shelf key={id} product={product} location={id} place={name} nameOf={(variant) => valuesOf(known?.variants, variant)} />}</AtLocation>
      {known ? (
        <p>
          <Link to="/catalog/products/$id" params={{ id: product }}>
            {texts.toProduct}
          </Link>
        </p>
      ) : null}
    </>
  );
}

interface Props {
  product: string;
  location: string;
  /** The name of the location. */
  place: string;
  nameOf: (variant: string) => string;
}

function Shelf(props: Props) {
  const levels = useLevels(props.product);
  /** A new one begins the form again, with what is in the shop now. */
  const [round, setRound] = useState(0);
  const [saved, setSaved] = useState<number>();
  if (!levels.data) return levels.error ? <Trouble error={levels.error} again={() => void levels.refetch()} /> : <Loading />;
  const restart = async (number?: number) => {
    // Never the old numbers with a new form.
    const { error } = await levels.refetch();
    if (error) throw error;
    setSaved(number);
    setRound((one) => one + 1);
  };
  return (
    <section>
      <h2>{props.place}</h2>
      {saved === undefined ? null : <Message kind="good">{texts.saved(saved)}</Message>}
      <Form key={round} {...props} variants={levels.data.variants} restart={restart} />
    </section>
  );
}

function Form({ location, place, nameOf, variants, restart }: Props & { variants: OfVariant[]; restart: (saved?: number) => Promise<void> }) {
  const queries = useQueryClient();
  // As it was read first, so that nothing changes below the hands of somebody, and the versions fit the numbers.
  const [first] = useState(variants);
  const [before] = useState(() => first.map((one): Before => ({ variant: one.id, level: one.levels.find((level) => level.location === location) })));
  const [start] = useState(() => begin(before));
  const change = useChange((body: ReturnType<typeof toCount>["body"], headers) =>
    ask(shop.PUT("/v1/admin/inventory/locations/{id}/levels", { params: { path: { id: location } }, headers, body })),
  );
  const own = useShopForm(start, async (draft) => {
    const { body, places } = toCount(before, draft);
    if (body.levels.length > 0) {
      try {
        await change.mutateAsync(body);
      } catch (error) {
        if (!(error instanceof Refused)) throw error;
        const problems = (error.problem.problems ?? []).map((one) => ({ ...one, field: onPage(one.field, places) }));
        throw new Refused({ ...error.problem, problems }, error.wait);
      }
      void queries.invalidateQueries();
    }
    await restart(body.levels.length);
  });
  const isChanged = useStore(own.form.store, (state) => !state.isDefaultValue);
  const isConflict = own.error instanceof Refused && own.error.problem.code === "conflict";
  const cells = (line: number): ReactNode[] => {
    const one = first[line];
    if (!one) return [];
    const { level } = before[line] ?? {};
    const name = [one.sku, nameOf(one.id)].filter(Boolean).join(", ");
    return [
      name,
      level ? level.quantity : texts.neverCounted,
      one.levels.find((other) => other.location === location)?.reserved ?? "–",
      <own.form.AppField key="counted" name={`quantities[${line}]`}>
        {(field) => <field.TextField isInTable label={`${texts.counted}: ${name}`} inputMode="numeric" autoComplete="off" />}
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
        <Lines name={place} count={first.length} keyOf={(line) => first[line]?.id ?? String(line)} cells={cells} />
        <own.form.AppField name="note">{(field) => <field.TextField label={texts.note} hint={texts.noteHint} autoComplete="off" />}</own.form.AppField>
        <own.form.Send>{texts.saveCount}</own.form.Send>
      </ShopForm>
    </>
  );
}

const columns = [
  { id: "variant", title: texts.variant },
  { id: "shelf", title: texts.shelf },
  { id: "held", title: texts.held },
  { id: "counted", title: texts.counted },
];

/** Inside of the form, because it goes to the first line with a problem. */
function Lines(props: { name: string; count: number; keyOf: (line: number) => string; cells: (line: number) => ReactNode[] }) {
  const lines = useProblems("quantities").map((one) => Number(/\[(\d+)\]/.exec(one.field)?.[1]));
  return <LongTable {...props} columns={columns} show={lines.length > 0 ? Math.min(...lines) : undefined} />;
}
