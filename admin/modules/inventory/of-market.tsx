/** From where the orders of a market are sent, on its page. */
import { ask, Button, Dialog, Loading, Message, Refused, shop, ShopForm, Trouble, useChange, useMe, useShopForm } from "@ecomminux/admin";
import { useStore } from "@tanstack/react-form";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { type ReactNode, useState } from "react";
import type { Market } from "../catalog/index.ts";
import { fields, onPage, toLocations } from "./choices.ts";
import { useLocations } from "./levels.ts";
import { texts } from "./texts.ts";

type All = NonNullable<ReturnType<typeof useLocations>["data"]>;
interface Chosen {
  locations: string[];
  /** Nothing if nobody has chosen them yet. */
  version?: string | null;
}

export default function LocationsOfMarket({ record }: { record: Market }) {
  const all = useLocations();
  const { data: me } = useMe();
  const [isOpen, setOpen] = useState(false);
  const chosen = useQuery({
    queryKey: ["inventory.of-market", record.id],
    queryFn: () => ask(shop.GET("/v1/admin/inventory/markets/{market}/locations", { params: { path: { market: record.id } } })),
  });
  if (!all.data || !chosen.data) {
    const error = all.error ?? chosen.error;
    const again = () => void Promise.all([all.refetch(), chosen.refetch()]);
    return <Section>{error ? <Trouble error={error} again={again} /> : <Loading />}</Section>;
  }
  const { locations } = chosen.data;
  const nameOf = (id: string) => all.data.find((one) => one.id === id)?.name ?? texts.place(id);
  return (
    <Section>
      {locations.length === 0 ? (
        <Message>{texts.sendsNothing}</Message>
      ) : (
        <>
          <p>{texts.sendsHint}</p>
          <ol>
            {locations.map((id) => (
              <li key={id}>{nameOf(id)}</li>
            ))}
          </ol>
        </>
      )}
      {all.data.length === 0 ? <p>{texts.noLocation}</p> : null}
      {all.data.length > 0 && me?.permissions.includes("inventory.manage_locations") ? <Button onClick={() => setOpen(true)}>{texts.choose}</Button> : null}
      {isOpen ? <Choose market={record.id} all={all.data} chosen={chosen.data} close={() => setOpen(false)} /> : null}
    </Section>
  );
}

function Section({ children }: { children: ReactNode }) {
  return (
    <section>
      <h2>{texts.locations}</h2>
      {children}
    </section>
  );
}

function Choose({ market, all, chosen, close }: { market: string; all: All; chosen: Chosen; close: () => void }) {
  const queries = useQueryClient();
  // As it was read first, so that the version fits what somebody sees.
  const [{ version, locations }] = useState(chosen);
  const [start] = useState(() => ({ locations: fields(locations, all.length) }));
  const change = useChange((next: string[], headers) =>
    ask(shop.PUT("/v1/admin/inventory/markets/{market}/locations", { params: { path: { market } }, headers, body: { locations: next, ...(version ? { version } : {}) } })),
  );
  const own = useShopForm(
    start,
    async (values) => {
      const { locations: next, places } = toLocations(values.locations);
      try {
        await change.mutateAsync(next);
      } catch (error) {
        if (!(error instanceof Refused)) throw error;
        const problems = (error.problem.problems ?? []).map((one) => ({ ...one, field: onPage(one.field, places) }));
        throw new Refused({ ...error.problem, problems }, error.wait);
      } finally {
        // Also after a refusal, because somebody else may have changed it.
        await queries.invalidateQueries();
      }
    },
    close,
  );
  const shown = useStore(own.form.store, (state) => state.values.locations);
  const choices = [{ value: "", label: texts.none }, ...all.map(({ id, name }) => ({ value: id, label: name }))];
  return (
    <Dialog title={texts.choose} close={close}>
      <p>{texts.chooseHint}</p>
      <ShopForm of={own}>
        {shown.map((_, place) => (
          <own.form.AppField
            key={place}
            name={`locations[${place}]`}
            listeners={{
              // The last one is chosen, so there is room for another.
              onChange: ({ value }) => {
                if (value && place === shown.length - 1 && shown.length < Math.min(all.length, 100)) own.form.pushFieldValue("locations", "");
              },
            }}
          >
            {(field) => <field.ChoiceField label={texts.chosenPlace(place + 1)} choices={choices} />}
          </own.form.AppField>
        ))}
        <div className="row">
          <Button onClick={close}>{texts.cancel}</Button>
          <own.form.Send>{texts.save}</own.form.Send>
        </div>
      </ShopForm>
    </Dialog>
  );
}
