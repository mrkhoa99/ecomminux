/** The state of a product, and what it needs before it can be sold. */
import { ask, Button, Dialog, Message, Place, Refused, shop, Trouble, useChange, useMe } from "@ecomminux/admin";
import { useState } from "react";
import type { Product } from "../index.ts";
import { texts } from "../texts.ts";
import { missingFor } from "./draft.ts";
import type { Known } from "./known.ts";

const own = texts.selling;

interface Props {
  product: Product;
  known: Known;
  isChanged: boolean;
  changed: (state: Product["state"], version: string) => void;
}

export function SellingPart({ product, known, isChanged, changed }: Props) {
  const { data: me } = useMe();
  const [isAsking, setAsking] = useState(false);
  const change = useChange(async (state: Product["state"], headers) => {
    const params = { path: { id: product.id } };
    const body = { state, version: product.version };
    const { version } = await ask(shop.PUT("/v1/admin/catalog/products/{id}/state", { params, headers, body }));
    changed(state, version);
  });
  const go = (state: Product["state"]) => {
    setAsking(false);
    change.mutate(state);
  };
  const type = known.types.find((one) => one.id === product.type);
  const missing = missingFor(product, known.attributes, type?.attributes);
  const lacking = [
    ...(missing.hasVariant ? [] : [own.openVariant]),
    ...missing.attributes.map(({ name, variants }) => (variants ? own.forVariants(name, variants) : name)),
  ];
  const problems = change.error instanceof Refused ? (change.error.problem.problems ?? []) : [];
  const mayEdit = me?.permissions.includes("catalog.edit");
  const { state } = product;
  return (
    <section aria-label={own.now(texts.states[state])}>
      <div className="row">
        <strong className={`state ${state}`}>{own.now(texts.states[state])}</strong>
        {mayEdit && !isChanged ? (
          <>
            {state === "draft" ? (
              <Button busy={change.isPending} onClick={() => go("active")}>
                {own.activate}
              </Button>
            ) : (
              <Button busy={change.isPending} onClick={() => go("draft")}>
                {state === "active" ? own.draft : own.restore}
              </Button>
            )}
            {state === "archived" ? null : <Button onClick={() => setAsking(true)}>{own.archive}</Button>}
          </>
        ) : null}
        <Place name="catalog.product.actions" record={product} />
      </div>
      {mayEdit && isChanged ? <p className="hint">{own.saveFirst}</p> : null}
      {change.error ? <Trouble error={change.error} /> : null}
      {problems.length > 0 ? (
        <ul>
          {problems.map((one) => (
            <li key={one.field}>
              {one.field}: {one.message}
            </li>
          ))}
        </ul>
      ) : null}
      {state === "draft" && lacking.length > 0 ? (
        <Message>
          <p>{own.missing}</p>
          <ul>
            {lacking.map((one) => (
              <li key={one}>{one}</li>
            ))}
          </ul>
        </Message>
      ) : null}
      {isAsking ? (
        <Dialog title={own.question} close={() => setAsking(false)}>
          <p>{own.why}</p>
          <div className="row">
            <Button onClick={() => setAsking(false)}>{own.cancel}</Button>
            <Button kind="danger" onClick={() => go("archived")}>
              {own.archive}
            </Button>
          </div>
        </Dialog>
      ) : null}
    </section>
  );
}
