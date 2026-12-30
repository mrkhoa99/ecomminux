import { Button, Message, useProblems } from "@ecomminux/admin";
import { useStore } from "@tanstack/react-form";
import { texts } from "../texts.ts";
import { newOption, type OptionDraft, settle } from "./draft.ts";
import type { ProductForm } from "./fields.tsx";

const own = texts.options;

export function OptionsPart({ form }: { form: ProductForm }) {
  const options = useStore(form.store, (state) => state.values.options);
  // Such as a value that a variant still has. Those of one field are shown there.
  const problems = useProblems("options").filter((one) => !one.field.includes("].") || one.field.endsWith(".values"));
  const change = (next: OptionDraft[]) => form.setFieldValue("options", next);
  const changeOne = (key: string, edit: (option: OptionDraft) => OptionDraft) =>
    change(options.map((option) => (option.key === key ? edit(option) : option)));
  return (
    <section>
      <h2>{own.title}</h2>
      <p className="hint">{own.why}</p>
      {problems.length > 0 ? <Message kind="bad">{problems.map((one) => one.message).join(" ")}</Message> : null}
      {options.map((option, place) => (
        <fieldset key={option.key} className="box">
          <legend className="unseen">{option.name || own.name}</legend>
          <div className="filters">
            <form.AppField name={`options[${place}].name`}>{(field) => <field.TextField label={own.name} />}</form.AppField>
            <Button onClick={() => change(options.filter((one) => one.key !== option.key))}>{own.remove(option.name)}</Button>
          </div>
          <div className="filters">
            {option.values.map((value, n) => (
              <div key={value.key} className="with-button">
                <form.AppField name={`options[${place}].values[${n}].value`}>
                  {(field) => <field.TextField label={own.value(n + 1)} />}
                </form.AppField>
                <Button
                  aria-label={own.removeValue(value.value)}
                  onClick={() =>
                    changeOne(option.key, (one) => ({ ...one, values: one.values.filter(({ key }) => key !== value.key) }))
                  }
                >
                  ×
                </Button>
              </div>
            ))}
            <form.AppField name={`options[${place}].more`}>
              {(field) => <field.TextField label={own.more} hint={own.moreHint} />}
            </form.AppField>
            <Button onClick={() => changeOne(option.key, (one) => settle([one])[0] ?? one)}>{own.addValues}</Button>
          </div>
        </fieldset>
      ))}
      <Button onClick={() => change([...options, newOption()])}>{own.add}</Button>
    </section>
  );
}
