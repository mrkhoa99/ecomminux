/** Which location a page is about. It is in the address, so it can be sent to others. */
import { Loading, ShopForm, Trouble, useShopForm } from "@ecomminux/admin";
import { useNavigate, useSearch } from "@tanstack/react-router";
import type { ReactNode } from "react";
import { useLocations } from "./levels.ts";
import { texts } from "./texts.ts";

type Location = NonNullable<ReturnType<typeof useLocations>["data"]>[number];

/** Shows a choice if there is one, and what belongs to the chosen location below it. */
export function AtLocation({ children }: { children: (location: Location) => ReactNode }) {
  const { data, error, refetch } = useLocations();
  const search: Record<string, unknown> = useSearch({ strict: false });
  if (!data) return error ? <Trouble error={error} again={() => void refetch()} /> : <Loading />;
  // An address can have a number where the API wants a text.
  const chosen = data.find((one) => one.id === String(search["location"])) ?? data[0];
  if (!chosen) return <p>{texts.noLocation}</p>;
  return (
    <>
      {/* Its own key, because what is beside it has the ID already. */}
      {data.length > 1 ? <Choice key={`choice ${chosen.id}`} all={data} chosen={chosen.id} /> : null}
      {children(chosen)}
    </>
  );
}

function Choice({ all, chosen }: { all: readonly Location[]; chosen: string }) {
  const go = useNavigate();
  const own = useShopForm({ location: chosen }, async ({ location }) => void go({ to: ".", search: { location } }));
  return (
    <ShopForm of={own}>
      <div className="filters">
        <own.form.AppField name="location">
          {(field) => <field.ChoiceField label={texts.location} choices={all.map(({ id, name }) => ({ value: id, label: name }))} />}
        </own.form.AppField>
        <own.form.Send kind="other">{texts.show}</own.form.Send>
      </div>
    </ShopForm>
  );
}
