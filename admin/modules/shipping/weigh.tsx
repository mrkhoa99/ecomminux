/** The weights of all variants of a product that are shipped. */
import { ask, AskBeforeLeaving, Button, Loading, LongTable, Message, Refused, shop, ShopForm, Title, Trouble, useChange, useProblems, useShopForm } from "@ecomminux/admin";
import { useStore } from "@tanstack/react-form";
import { useQueryClient } from "@tanstack/react-query";
import { Link, useParams } from "@tanstack/react-router";
import { type ReactNode, useMemo, useState } from "react";
import { texts } from "./texts.ts";
import { nameOf, useNotShipped, useProduct, useWeights, type Variant } from "./variants.ts";
import { begin, onPage, removed, toWeights } from "./weights.ts";

const own = texts.weights;

export default function WeightsPage() {
  const { product = "" }: { product?: string } = useParams({ strict: false });
  const known = useProduct(product);
  return (
    <>
      <Title>{known.data ? own.of(known.data.name) : own.title}</Title>
      <p>{own.hint}</p>
      {known.data ? <Weights key={product} variants={known.data.variants} /> : known.error ? <Trouble error={known.error} again={() => void known.refetch()} /> : <Loading />}
      <p>
        <Link to="/catalog/products/$id" params={{ id: product }}>
          {own.toProduct}
        </Link>
      </p>
    </>
  );
}

function Weights({ variants }: { variants: readonly Variant[] }) {
  const notShipped = useNotShipped();
  const shipped = useMemo(() => notShipped.data && variants.filter((one) => !notShipped.data.includes(one.delivery)), [variants, notShipped.data]);
  const weights = useWeights(useMemo(() => shipped?.map((one) => one.id), [shipped]));
  /** A new one begins the form again, with what is in the shop now. */
  const [round, setRound] = useState(0);
  const [saved, setSaved] = useState<number>();
  if (!shipped || !weights.data) {
    const error = notShipped.error ?? weights.error;
    return error ? <Trouble error={error} again={() => void Promise.all([notShipped.refetch(), weights.refetch()])} /> : <Loading />;
  }
  if (shipped.length === 0) return <p>{own.nothingShipped}</p>;
  const restart = async (number: number) => {
    // Never the old weights with a new form.
    const { error } = await weights.refetch();
    if (error) throw error;
    setSaved(number);
    setRound((one) => one + 1);
  };
  return (
    <>
      {saved === undefined ? null : <Message kind="good">{own.saved(saved)}</Message>}
      <Form key={round} variants={shipped} weights={weights.data} restart={restart} />
    </>
  );
}

interface Props {
  variants: readonly Variant[];
  weights: ReadonlyMap<string, number>;
  restart: (saved: number) => Promise<void>;
}

function Form({ variants, weights, restart }: Props) {
  const queries = useQueryClient();
  // As it was read first, so that nothing changes below the hands of somebody.
  const [first] = useState(variants);
  const [before] = useState(() => first.map(({ id }) => ({ variant: id, grams: weights.get(id) })));
  const [start] = useState(() => begin(before));
  const [forAll, setForAll] = useState("");
  const change = useChange((body: Pick<ReturnType<typeof toWeights>, "weights">, headers) => ask(shop.PUT("/v1/admin/shipping/weights", { headers, body })));
  const form = useShopForm(start, async ({ grams }) => {
    const { weights: changed, places } = toWeights(before, grams);
    if (changed.length > 0) {
      try {
        await change.mutateAsync({ weights: changed });
      } catch (error) {
        if (!(error instanceof Refused)) throw error;
        const problems = (error.problem.problems ?? []).map((one) => ({ ...one, field: onPage(one.field, places) }));
        throw new Refused({ ...error.problem, problems }, error.wait);
      }
      void queries.invalidateQueries();
    }
    await restart(changed.length);
  });
  const { AppField, Send } = form.form;
  const isChanged = useStore(form.form.store, (state) => !state.isDefaultValue);
  const losing = useStore(form.form.store, (state) => removed(before, state.values.grams));
  const cells = (line: number): ReactNode[] => {
    const one = first[line];
    if (!one) return [];
    const name = nameOf(one);
    const grams = before[line]?.grams;
    return [
      name,
      grams === undefined ? own.none : own.grams(grams),
      <AppField key="grams" name={`grams[${line}]`}>
        {(field) => <field.TextField isInTable label={own.weightOf(name)} inputMode="numeric" autoComplete="off" />}
      </AppField>,
    ];
  };
  return (
    <>
      <AskBeforeLeaving when={isChanged} />
      <ShopForm of={form}>
        {first.length > 1 ? (
          <div className="filters">
            <div className="field">
              <label htmlFor="weight-for-all">{own.all}</label>
              <input id="weight-for-all" value={forAll} inputMode="numeric" autoComplete="off" aria-describedby="weight-for-all-hint" onChange={(event) => setForAll(event.target.value)} />
              <p className="hint" id="weight-for-all-hint">
                {own.allHint}
              </p>
            </div>
            <Button onClick={() => forAll.trim() && form.form.setFieldValue("grams", first.map(() => forAll.trim()))}>{own.useForAll}</Button>
          </div>
        ) : null}
        <Lines count={first.length} keyOf={(line) => first[line]?.id ?? String(line)} cells={cells} />
        {losing > 0 ? <Message>{own.removes(losing)}</Message> : null}
        <Send>{own.save}</Send>
      </ShopForm>
    </>
  );
}

const columns = [
  { id: "variant", title: own.variant },
  { id: "now", title: own.now },
  { id: "grams", title: own.inGrams },
];

/** Inside of the form, because it goes to the first line with a problem. */
function Lines(props: { count: number; keyOf: (line: number) => string; cells: (line: number) => ReactNode[] }) {
  const lines = useProblems("grams").map((one) => Number(/\[(\d+)\]/.exec(one.field)?.[1]));
  return <LongTable name={own.title} {...props} columns={columns} show={lines.length > 0 ? Math.min(...lines) : undefined} />;
}
