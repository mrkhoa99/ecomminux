/** Chooses how buyers can pay in a market. All methods are saved together. */
import { ask, AskBeforeLeaving, Button, Changed, Loading, Message, shop, ShopForm, Title, Trouble, useChange, useShopForm } from "@ecomminux/admin";
import { useStore } from "@tanstack/react-form";
import { useQueryClient } from "@tanstack/react-query";
import { Link, useNavigate, useParams } from "@tanstack/react-router";
import { useState } from "react";
import { useMethods, useProviders } from "./data.ts";
import { begin, type Line, type Methods, newLine, type Provider, toMethods } from "./draft.ts";
import { texts } from "./texts.ts";

export default function MethodsPage() {
  const { market = "" }: { market?: string } = useParams({ strict: false });
  const methods = useMethods(market);
  const providers = useProviders();
  const error = methods.error ?? providers.error;
  /** A new one begins the form again, with what is in the shop now. */
  const [round, setRound] = useState(0);
  return (
    <>
      <Title>{texts.ofMarket}</Title>
      <p>{texts.chooseHint}</p>
      {methods.data === undefined || !providers.data ? (
        error ? <Trouble error={error} again={() => void Promise.all([methods.refetch(), providers.refetch()])} /> : <Loading />
      ) : (
        <Form
          key={`${market} ${round}`}
          market={market}
          read={methods.data}
          providers={providers.data}
          again={() => void methods.refetch().then(() => setRound((one) => one + 1))}
        />
      )}
      <p>
        <Link to="/catalog/markets/$id" params={{ id: market }}>
          {texts.toMarket}
        </Link>
      </p>
    </>
  );
}

function Form({ market, read, providers, again }: { market: string; read: Methods | null; providers: Provider[]; again: () => void }) {
  const queries = useQueryClient();
  const navigate = useNavigate();
  // As it was read first, so that the version fits what somebody sees.
  const [first] = useState(read);
  const [start] = useState(() => begin(first));
  const [isSaved, setSaved] = useState(false);
  const change = useChange((lines: Line[], headers) =>
    ask(shop.PUT("/v1/admin/payment/markets/{market}", { params: { path: { market } }, headers, body: { methods: toMethods(lines), ...(first ? { version: first.version } : {}) } })),
  );
  const own = useShopForm(
    start,
    async ({ methods }) => {
      await change.mutateAsync(methods);
      setSaved(true);
      await queries.invalidateQueries();
    },
    () => void navigate({ to: "/catalog/markets/$id", params: { id: market } }),
  );
  const { AppField, Send } = own.form;
  const isChanged = useStore(own.form.store, (state) => !state.isDefaultValue);
  const lines = useStore(own.form.store, (state) => state.values.methods);
  // One whose module is gone from the shop can stay.
  const known = [...new Set([...providers.map((one) => one.provider), ...start.methods.map((one) => one.provider)])];
  const choices = known.map((one) => ({ value: one, label: providers.find((other) => other.provider === one)?.description ?? one }));
  const isTest = (line: Line) => providers.some((one) => one.provider === line.provider && one.test);
  const next = newLine(providers, lines);
  // The problems name the lines by their number, so they go away when the lines move.
  const remove = (place: number) => {
    own.clear();
    void own.form.removeFieldValue("methods", place);
  };
  const moveUp = (place: number) => {
    own.clear();
    own.form.swapFieldValues("methods", place, place - 1);
  };
  return (
    <>
      <AskBeforeLeaving when={isChanged && !isSaved} />
      <Changed error={own.error} load={again} />
      <ShopForm of={own}>
        {lines.length === 0 ? <Message>{texts.noMethod}</Message> : null}
        {lines.map((line, place) => (
          <fieldset className="box" key={place}>
            <legend>{texts.line(place + 1)}</legend>
            <AppField name={`methods[${place}].provider`}>{(field) => <field.ChoiceField label={texts.provider} choices={choices} />}</AppField>
            {isTest(line) ? <Message>{texts.isTest(line.name || line.provider)}</Message> : null}
            <AppField name={`methods[${place}].name`}>{(field) => <field.TextField label={texts.name} hint={texts.nameHint} autoComplete="off" />}</AppField>
            <AppField name={`methods[${place}].instructions`}>{(field) => <field.LongTextField label={texts.instructions} hint={texts.instructionsHint} />}</AppField>
            <AppField name={`methods[${place}].days`}>{(field) => <field.TextField label={texts.days} hint={texts.daysHint} inputMode="numeric" autoComplete="off" />}</AppField>
            <div className="row">
              {place > 0 ? (
                <Button aria-label={texts.moveUp(place + 1)} onClick={() => moveUp(place)}>
                  {texts.earlier}
                </Button>
              ) : null}
              <Button aria-label={texts.removeLine(place + 1)} onClick={() => remove(place)}>
                {texts.remove}
              </Button>
            </div>
          </fieldset>
        ))}
        <div className="row">
          {next ? <Button onClick={() => own.form.pushFieldValue("methods", next)}>{texts.add}</Button> : null}
          <Send>{texts.save}</Send>
        </div>
      </ShopForm>
    </>
  );
}
