/** The form of a product, for a new one and for one that exists. */
import type { useShopForm } from "@ecomminux/admin";
import { useStore } from "@tanstack/react-form";
import { type ReactNode, useEffect, useRef } from "react";
import { texts } from "../texts.ts";
import { AttributeField } from "./attribute.tsx";
import { type Draft, newOption } from "./draft.ts";
import type { Attribute, Known } from "./known.ts";
import { OptionsPart } from "./options.tsx";
import { VariantsPart } from "./variants.tsx";

export type ProductForm = ReturnType<typeof useShopForm<Draft>>["form"];

/** Those of the type. One that has a value is there too, so that it can be emptied before the type changes. */
export function shownAttributes(known: Known, type: string, hasValue: (code: string) => boolean): Attribute[] {
  const codes = known.types.find((one) => one.id === type)?.attributes;
  return known.attributes.filter(({ code }) => !codes || codes.includes(code) || hasValue(code));
}

interface Props {
  form: ProductForm;
  /** What is saved. */
  start: Draft;
  known: Known;
  isNew?: boolean;
  /** Fields of other modules. */
  children?: ReactNode;
}

export function ProductFields({ form, start, known, isNew = false, children }: Props) {
  const type = useStore(form.store, (state) => state.values.type);
  const before = useRef(type);
  // A new product begins with the options of its type.
  useEffect(() => {
    if (before.current === type) return;
    before.current = type;
    const own = known.types.find((one) => one.id === type);
    const isUntouched = form.state.values.options.every((option) => option.isNew);
    if (isNew && own && isUntouched) form.setFieldValue("options", own.options.map(({ name, values }) => newOption(name, values)));
  }, [form, isNew, known, type]);
  const has = (code: string) => (start.attributes[code] ?? "").length > 0;
  const attributes = shownAttributes(known, type, has).filter((one) => one.owner === "product");
  const types = known.types.filter((one) => !one.archived || one.id === start.type).map(({ id, name }) => ({ value: id, label: name }));
  // The API can change the type, but not take it away.
  return (
    <>
      <form.AppField name="name">{(field) => <field.TextField label={texts.name} />}</form.AppField>
      <form.AppField name="description">{(field) => <field.LongTextField label={texts.description} />}</form.AppField>
      {types.length > 0 ? (
        <form.AppField name="type">
          {(field) => <field.ChoiceField label={texts.type} choices={start.type ? types : [{ value: "", label: texts.noType }, ...types]} />}
        </form.AppField>
      ) : null}
      {attributes.length > 0 ? <h2>{texts.attributes}</h2> : null}
      {attributes.map((one) => (
        <AttributeField key={one.code} form={form} name={`attributes.${one.code}`} attribute={one} />
      ))}
      <OptionsPart form={form} />
      <VariantsPart form={form} start={start} known={known} type={type} />
      {children}
    </>
  );
}
