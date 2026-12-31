/** Which market a page is about. It is in the address, so it can be sent to others. */
import { Loading, ShopForm, Trouble, useShopForm } from "@ecomminux/admin";
import { useNavigate, useSearch } from "@tanstack/react-router";
import type { ReactNode } from "react";
import { type Market, useMarkets } from "./prices.ts";
import { texts } from "./texts.ts";

/** Shows a choice if there is one, and what belongs to the chosen market below it. */
export function AtMarket({ children }: { children: (market: Market) => ReactNode }) {
  const { data, error, refetch } = useMarkets();
  const search: Record<string, unknown> = useSearch({ strict: false });
  if (!data) return error ? <Trouble error={error} again={() => void refetch()} /> : <Loading />;
  // An address can have a number where the API wants a text.
  const chosen = data.find((one) => one.id === String(search["market"])) ?? data[0];
  if (!chosen) return <p>{texts.noMarket}</p>;
  return (
    <>
      {/* Its own key, because what is beside it has the ID already. */}
      {data.length > 1 ? <Choice key={`choice ${chosen.id}`} all={data} chosen={chosen.id} /> : null}
      {children(chosen)}
    </>
  );
}

function Choice({ all, chosen }: { all: readonly Market[]; chosen: string }) {
  const go = useNavigate();
  const own = useShopForm({ market: chosen }, async ({ market }) => void go({ to: ".", search: { market } }));
  return (
    <ShopForm of={own}>
      <div className="filters">
        <own.form.AppField name="market">
          {(field) => <field.ChoiceField label={texts.market} choices={all.map(({ id, name }) => ({ value: id, label: name }))} />}
        </own.form.AppField>
        <own.form.Send kind="other">{texts.show}</own.form.Send>
      </div>
    </ShopForm>
  );
}
