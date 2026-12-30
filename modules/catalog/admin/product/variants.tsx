import { Button, Dialog, LongTable, Message, useProblems } from "@ecomminux/admin";
import { useStore } from "@tanstack/react-form";
import { type ReactNode, useState } from "react";
import { texts } from "../texts.ts";
import { AttributeField } from "./attribute.tsx";
import { combine, type Draft, MOST_VARIANTS, newVariant } from "./draft.ts";
import { type ProductForm, shownAttributes } from "./fields.tsx";
import type { Known } from "./known.ts";

const own = texts.variants;

interface Props {
  form: ProductForm;
  start: Draft;
  known: Known;
  type: string;
}

export function VariantsPart({ form, start, known, type }: Props) {
  const variants = useStore(form.store, (state) => state.values.variants);
  const options = useStore(form.store, (state) => state.values.options);
  const [begin, setBegin] = useState("");
  const [isTooMany, setTooMany] = useState(false);
  const [open, setOpen] = useState<string>();
  const problems = useProblems("variants");
  // Such as two variants with the same values. Those of one field are shown there.
  const others = problems.filter((one) => /^variants(\[\d+\](\.values)?)?$/.test(one.field));
  const wrong = problems.map((one) => Number(one.field.match(/^variants\[(\d+)\]/)?.[1] ?? -1)).find((line) => line >= 0);
  const has = (code: string) => start.variants.some((variant) => (variant.attributes[code] ?? "").length > 0);
  const attributes = shownAttributes(known, type, has).filter((one) => one.owner === "variant");

  const makeAll = () => {
    const next = combine(form.state.values, known.attributes, begin);
    setTooMany(!next);
    if (!next) return;
    form.setFieldValue("options", next.options);
    form.setFieldValue("variants", next.variants);
  };
  const add = () => {
    setTooMany(variants.length >= MOST_VARIANTS);
    if (variants.length < MOST_VARIANTS) form.setFieldValue("variants", [...variants, newVariant(known.attributes)]);
  };
  const deliveries = known.deliveries.map(({ name }) => ({ value: name, label: name }));
  const columns = [
    ...options.map((option) => ({ id: option.key, title: option.name })),
    { id: "sku", title: texts.sku },
    { id: "barcode", title: own.barcode },
    { id: "delivery", title: own.delivery },
    ...(attributes.length > 0 ? [{ id: "attributes", title: texts.attributes }] : []),
    { id: "state", title: texts.state },
  ];

  const cells = (line: number): ReactNode[] => {
    const variant = variants[line];
    if (!variant) return [];
    const label = (what: string) => own.label(what, line + 1);
    const inIt = problems.filter((one) => one.field.startsWith(`variants[${line}].attributes.`));
    const kinds = variant.isNew ? [{ value: "", label: own.asType }, ...deliveries] : deliveries;
    return [
      ...options.map((option) => (
        <form.AppField key={option.key} name={`variants[${line}].choices.${option.key}`}>
          {(field) => (
            <field.ChoiceField
              isInTable
              label={label(option.name)}
              choices={[{ value: "", label: texts.nothing }, ...option.values.map((one) => ({ value: one.key, label: one.value }))]}
            />
          )}
        </form.AppField>
      )),
      <form.AppField key="sku" name={`variants[${line}].sku`}>
        {(field) => <field.TextField isInTable label={label(texts.sku)} spellCheck={false} />}
      </form.AppField>,
      <form.AppField key="barcode" name={`variants[${line}].barcode`}>
        {(field) => <field.TextField isInTable label={label(own.barcode)} spellCheck={false} />}
      </form.AppField>,
      <form.AppField key="delivery" name={`variants[${line}].delivery`}>
        {(field) => <field.ChoiceField isInTable label={label(own.delivery)} choices={kinds} />}
      </form.AppField>,
      ...(attributes.length > 0
        ? [
            <div key="attributes">
              <Button aria-label={own.moreOf(variant.sku)} aria-invalid={inIt.length > 0} onClick={() => setOpen(variant.key)}>
                {own.more}
              </Button>
              {inIt.length > 0 ? <p className="problem">{inIt.map((one) => one.message).join(" ")}</p> : null}
            </div>,
          ]
        : []),
      variant.isNew ? (
        <Button
          key="state"
          aria-label={label(own.remove)}
          onClick={() => form.setFieldValue("variants", variants.filter((one) => one.key !== variant.key))}
        >
          {own.remove}
        </Button>
      ) : (
        <form.AppField key="state" name={`variants[${line}].archived`}>
          {(field) => <field.CheckField label={own.archived} />}
        </form.AppField>
      ),
    ];
  };
  const opened = variants.findIndex((variant) => variant.key === open);
  return (
    <section>
      <h2>{own.title}</h2>
      {options.length > 0 ? (
        <div className="filters">
          <div className="field">
            <label htmlFor="sku-begin">{own.begin}</label>
            <input id="sku-begin" value={begin} onChange={(event) => setBegin(event.target.value)} aria-describedby="sku-hint" />
            <p className="hint" id="sku-hint">
              {own.beginHint}
            </p>
          </div>
          <Button onClick={makeAll}>{own.combine}</Button>
        </div>
      ) : null}
      {isTooMany ? <Message kind="bad">{own.tooMany}</Message> : null}
      {others.length > 0 ? <Message kind="bad">{[...new Set(others.map((one) => one.message))].join(" ")}</Message> : null}
      <p className="hint">{own.count(variants.length)}</p>
      <LongTable
        name={own.title}
        columns={columns}
        count={variants.length}
        keyOf={(line) => variants[line]?.key ?? String(line)}
        cells={cells}
        show={wrong}
      />
      <Button onClick={add}>{own.add}</Button>
      {open !== undefined && opened >= 0 ? (
        <Dialog title={own.moreOf(variants[opened]?.sku ?? "")} close={() => setOpen(undefined)}>
          {attributes.map((one) => (
            <AttributeField key={one.code} form={form} name={`variants[${opened}].attributes.${one.code}`} attribute={one} />
          ))}
          <Button kind="main" onClick={() => setOpen(undefined)}>
            {own.close}
          </Button>
        </Dialog>
      ) : null}
    </section>
  );
}
