/** The settings of a market, for a new one and one that exists. */
import { ask, AskBeforeLeaving, Button, Message, Refused, shop, ShopForm, showCountry, useChange, useShopForm } from "@ecomminux/admin";
import { useStore } from "@tanstack/react-form";
import { useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import type { Market } from "../index.ts";
import { begin, changes, codes, type Draft, onPage, toBody, versionFor } from "./draft.ts";
import { ownZone, zones } from "./names.ts";
import { texts } from "./texts.ts";

interface Props {
  market?: Market;
  /** Shows everything, and nothing can be changed. */
  isLocked?: boolean;
  /** Gets the ID. */
  done: (id: string) => void;
  /** Reads the market again, after somebody else has changed it. */
  again?: () => void;
}

export function MarketForm({ market, isLocked = false, done, again }: Props) {
  const queries = useQueryClient();
  // As it was read first, so that the version fits what somebody sees.
  const [first] = useState(market);
  const [start] = useState(() => begin(first, ownZone()));
  const [allZones] = useState(() => zones(start.time_zone));
  const [isSaved, setSaved] = useState(false);
  const change = useChange((draft: Draft, headers) =>
    first
      ? ask(shop.PATCH("/v1/admin/catalog/markets/{id}", { params: { path: { id: first.id } }, headers, body: { version: versionFor(first, market), ...changes(start, draft) } }))
      : ask(shop.POST("/v1/admin/catalog/markets", { headers, body: { code: draft.code.trim(), ...toBody(draft) } })),
  );
  const own = useShopForm(start, async (draft) => {
    try {
      const { id } = await change.mutateAsync(draft);
      setSaved(true);
      await queries.invalidateQueries();
      done(id);
    } catch (error) {
      if (!(error instanceof Refused)) throw error;
      // The shop says only that it cannot read a currency, and not what it wants.
      const problems = onPage(error.problem.problems ?? [], codes(draft.countries)).map((one) =>
        one.field === "currency" && one.code === "invalid" ? { ...one, message: texts.currencyProblem } : one,
      );
      throw new Refused({ ...error.problem, problems }, error.wait);
    }
  });
  const { AppField, Send } = own.form;
  const isChanged = useStore(own.form.store, (state) => !state.isDefaultValue);
  const { rest, countries } = useStore(own.form.store, (state) => state.values);
  const isConflict = own.error instanceof Refused && own.error.problem.code === "conflict";
  return (
    <>
      <AskBeforeLeaving when={isChanged && !isSaved} />
      {isConflict && again ? (
        <Message kind="bad">
          <p>{texts.changed}</p>
          <Button onClick={again}>{texts.load}</Button>
        </Message>
      ) : null}
      <ShopForm of={own} isLocked={isLocked}>
        <AppField name="name">{(field) => <field.TextField label={texts.name} autoComplete="off" />}</AppField>
        {first ? null : <AppField name="code">{(field) => <field.TextField label={texts.code} hint={texts.codeHint} autoComplete="off" spellCheck={false} />}</AppField>}
        <AppField name="currency">{(field) => <field.TextField label={texts.currency} hint={texts.currencyHint} autoComplete="off" spellCheck={false} />}</AppField>
        <AppField name="rest">{(field) => <field.CheckField label={texts.rest} />}</AppField>
        {rest ? null : (
          <>
            <AppField name="countries">{(field) => <field.TextField label={texts.countries} hint={texts.countriesHint} autoComplete="off" spellCheck={false} />}</AppField>
            {codes(countries).length > 0 ? <p>{codes(countries).map(showCountry).join(", ")}</p> : null}
          </>
        )}
        <AppField name="time_zone">{(field) => <field.ChoiceField label={texts.zone} hint={texts.zoneHint} choices={allZones} />}</AppField>
        <AppField name="offers_all">{(field) => <field.CheckField label={texts.offersAll} hint={texts.offersAllHint} />}</AppField>
        {isLocked ? null : <Send>{first ? texts.save : texts.add}</Send>}
      </ShopForm>
    </>
  );
}
