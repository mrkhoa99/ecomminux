/** The fields of a shipping method, for a new one and one that exists. */
import { ask, AskBeforeLeaving, Button, Changed, Refused, shop, ShopForm, showCountry, useChange, useShopForm } from "@ecomminux/admin";
import { useStore } from "@tanstack/react-form";
import { useQueryClient } from "@tanstack/react-query";
import { Link, useNavigate } from "@tanstack/react-router";
import { useState } from "react";
import type { Market } from "../catalog/index.ts";
import { begin, type Draft, type Method, newPrice, onPage, toBody } from "./draft.ts";
import { texts } from "./texts.ts";

export const ToMarket = ({ id }: { id: string }) => (
  <p>
    <Link to="/catalog/markets/$id" params={{ id }}>
      {texts.toMarket}
    </Link>
  </p>
);

interface Props {
  market: Market;
  method?: Method;
  /** Reads the method again, after somebody else has changed it. */
  again?: () => void;
}

export function MethodForm({ market, method, again }: Props) {
  const queries = useQueryClient();
  const navigate = useNavigate();
  // As it was read first, so that the version fits what somebody sees.
  const [first] = useState(method);
  const [start] = useState(() => begin(first));
  const [isSaved, setSaved] = useState(false);
  const change = useChange((draft: Draft, headers) => {
    const body = toBody(draft, market.currency);
    return first
      ? ask(shop.PUT("/v1/admin/shipping/methods/{id}", { params: { path: { id: first.id } }, headers, body: { ...body, version: first.version } }))
      : ask(shop.POST("/v1/admin/shipping/methods", { headers, body: { ...body, market: market.id, code: draft.code.trim() } }));
  });
  const own = useShopForm(
    start,
    async (draft) => {
      try {
        await change.mutateAsync(draft);
      } catch (error) {
        if (!(error instanceof Refused)) throw error;
        throw new Refused({ ...error.problem, problems: onPage(error.problem.problems ?? [], draft) }, error.wait);
      }
      setSaved(true);
      await queries.invalidateQueries();
    },
    () => void navigate({ to: "/catalog/markets/$id", params: { id: market.id } }),
  );
  const { AppField, Send } = own.form;
  const isChanged = useStore(own.form.store, (state) => !state.isDefaultValue);
  const lines = useStore(own.form.store, (state) => state.values.rates);
  // One that has left the market can stay.
  const countries = [...new Set([...market.countries, ...start.countries])].map((one) => ({ value: one, label: showCountry(one) }));
  const remove = (place: number) => {
    // The problems name the lines by their number.
    own.clear();
    void own.form.removeFieldValue("rates", place);
  };
  return (
    <>
      <AskBeforeLeaving when={isChanged && !isSaved} />
      {again ? <Changed error={own.error} load={again} /> : null}
      <ShopForm of={own}>
        <AppField name="name">{(field) => <field.TextField label={texts.name} hint={texts.nameHint} autoComplete="off" />}</AppField>
        {first ? null : <AppField name="code">{(field) => <field.TextField label={texts.code} hint={texts.codeHint} autoComplete="off" spellCheck={false} />}</AppField>}
        <AppField name="active">{(field) => <field.CheckField label={texts.active} />}</AppField>
        <h2>{texts.prices}</h2>
        <p>{texts.pricesHint}</p>
        {lines.map((_, place) => (
          <fieldset className="box" key={place}>
            <legend>{texts.line(place + 1)}</legend>
            <div className="filters">
              <AppField name={`rates[${place}].up_to`}>{(field) => <field.TextField label={texts.weight} hint={texts.weightHint} inputMode="numeric" autoComplete="off" />}</AppField>
              <AppField name={`rates[${place}].price`}>
                {(field) => <field.TextField label={texts.price(market.currency)} hint={texts.priceHint} inputMode="decimal" autoComplete="off" />}
              </AppField>
            </div>
            {lines.length > 1 ? (
              <Button aria-label={texts.removeLine(place + 1)} onClick={() => remove(place)}>
                {texts.remove}
              </Button>
            ) : null}
          </fieldset>
        ))}
        <div className="row">
          <Button onClick={() => own.form.pushFieldValue("rates", newPrice())}>{texts.addPrice}</Button>
        </div>
        <AppField name="free_from">{(field) => <field.TextField label={texts.free(market.currency)} hint={texts.freeHint} inputMode="decimal" autoComplete="off" />}</AppField>
        <h2>{texts.where}</h2>
        {countries.length > 0 ? <AppField name="countries">{(field) => <field.ChoicesField label={texts.countries} hint={texts.countriesHint} choices={countries} />}</AppField> : null}
        <AppField name="only_postcodes">{(field) => <field.TextField label={texts.onlyPostcodes} hint={texts.postcodesHint} autoComplete="off" spellCheck={false} />}</AppField>
        <AppField name="not_postcodes">{(field) => <field.TextField label={texts.notPostcodes} hint={texts.postcodesHint} autoComplete="off" spellCheck={false} />}</AppField>
        <Send>{first ? texts.save : texts.add}</Send>
      </ShopForm>
    </>
  );
}
