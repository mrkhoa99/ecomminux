/** The field that fits the type of an attribute. */
import { texts } from "../texts.ts";
import type { ProductForm } from "./fields.tsx";
import type { Attribute } from "./known.ts";

type Name = `attributes.${string}` | `variants[${number}].attributes.${string}`;

function hintOf({ unit, min, max }: Attribute): string | undefined {
  const range = [min, max].some((one) => one !== null) ? `${min ?? "…"} – ${max ?? "…"}` : "";
  return [range, unit ?? ""].filter(Boolean).join(" ") || undefined;
}

export function AttributeField({ form, name, attribute }: { form: ProductForm; name: Name; attribute: Attribute }) {
  const { kind, choices, max_length: length } = attribute;
  const hint = hintOf(attribute);
  const own = { label: attribute.required ? `${attribute.name} *` : attribute.name, ...(hint ? { hint } : {}) };
  const nothing = { value: "", label: texts.nothing };
  const all = choices.map(({ code, name }) => ({ value: code, label: name }));
  return (
    <form.AppField name={name}>
      {(field) => {
        switch (kind) {
          case "choices":
            return <field.ChoicesField {...own} choices={all} />;
          case "choice":
            return <field.ChoiceField {...own} choices={[nothing, ...all]} />;
          case "yes_no":
            return (
              <field.ChoiceField
                {...own}
                choices={[nothing, { value: "yes", label: texts.yes }, { value: "no", label: texts.no }]}
              />
            );
          case "date":
            return <field.TextField {...own} type="date" />;
          case "number":
            return <field.TextField {...own} inputMode="decimal" />;
          default:
            return (length ?? 0) > 255 ? <field.LongTextField {...own} /> : <field.TextField {...own} />;
        }
      }}
    </form.AppField>
  );
}
