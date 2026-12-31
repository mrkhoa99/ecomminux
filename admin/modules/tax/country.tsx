/** All tax rates of a country. They are saved together. */
import { ask, AskBeforeLeaving, askIfThere, Button, Changed, Loading, shop, ShopForm, showCountry, Title, Trouble, useChange, useShopForm } from "@ecomminux/admin";
import { useStore } from "@tanstack/react-form";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Link, useNavigate, useParams } from "@tanstack/react-router";
import { useState } from "react";
import { begin, type Country, type Line, newLine, toRates } from "./rates.ts";
import { texts } from "./texts.ts";

export default function CountryPage() {
  const { country = "" }: { country?: string } = useParams({ strict: false });
  const { data, error, refetch } = useQuery({
    queryKey: ["tax.country", country],
    queryFn: () => askIfThere(shop.GET("/v1/admin/tax/countries/{country}", { params: { path: { country } } })),
  });
  /** A new one begins the form again, with what is in the shop now. */
  const [round, setRound] = useState(0);
  return (
    <>
      <Title>{texts.ratesOf(showCountry(country))}</Title>
      <p>{texts.ratesHint}</p>
      <p>{texts.changeHint}</p>
      {data === undefined ? (
        error ? <Trouble error={error} again={() => void refetch()} /> : <Loading />
      ) : (
        <Form key={`${country} ${round}`} country={country} read={data} again={() => void refetch().then(() => setRound((one) => one + 1))} />
      )}
      <p>
        <Link to="/tax/countries">{texts.back}</Link>
      </p>
    </>
  );
}

function Form({ country, read, again }: { country: string; read: Country | null; again: () => void }) {
  const queries = useQueryClient();
  const navigate = useNavigate();
  // As it was read first, so that the version fits what somebody sees.
  const [first] = useState(read);
  const [start] = useState(() => begin(first));
  const [isSaved, setSaved] = useState(false);
  const change = useChange((lines: Line[], headers) =>
    ask(shop.PUT("/v1/admin/tax/countries/{country}", { params: { path: { country } }, headers, body: { rates: toRates(lines), ...(first ? { version: first.version } : {}) } })),
  );
  const own = useShopForm(
    start,
    async ({ rates }) => {
      await change.mutateAsync(rates);
      setSaved(true);
      await queries.invalidateQueries();
    },
    () => void navigate({ to: "/tax/countries" }),
  );
  const { AppField, Send } = own.form;
  const isChanged = useStore(own.form.store, (state) => !state.isDefaultValue);
  const lines = useStore(own.form.store, (state) => state.values.rates);
  const remove = (place: number) => {
    // The problems name the lines by their number.
    own.clear();
    void own.form.removeFieldValue("rates", place);
  };
  return (
    <>
      <AskBeforeLeaving when={isChanged && !isSaved} />
      <Changed error={own.error} load={again} />
      <ShopForm of={own}>
        {lines.map((_, place) => (
          <fieldset className="box" key={place}>
            <legend>{texts.line(place + 1)}</legend>
            <div className="filters">
              <AppField name={`rates[${place}].class`}>{(field) => <field.TextField label={texts.class} hint={texts.classHint} autoComplete="off" spellCheck={false} />}</AppField>
              <AppField name={`rates[${place}].percent`}>{(field) => <field.TextField label={texts.percent} hint={texts.percentHint} inputMode="decimal" autoComplete="off" />}</AppField>
              <AppField name={`rates[${place}].starts_at`}>{(field) => <field.TextField label={texts.starts} hint={texts.startsHint} type="datetime-local" />}</AppField>
            </div>
            {lines.length > 1 ? (
              <Button aria-label={texts.removeLine(place + 1)} onClick={() => remove(place)}>
                {texts.remove}
              </Button>
            ) : null}
          </fieldset>
        ))}
        <div className="row">
          <Button onClick={() => own.form.pushFieldValue("rates", newLine())}>{texts.add}</Button>
          <Send>{texts.save}</Send>
        </div>
      </ShopForm>
    </>
  );
}
