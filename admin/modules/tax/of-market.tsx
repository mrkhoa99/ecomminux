/** If the prices of a market include tax, on its page. */
import { ask, askIfThere, Button, Dialog, Facts, Loading, Message, type paths, shop, ShopForm, showCountry, Trouble, useChange, useMe, useShopForm } from "@ecomminux/admin";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { type ReactNode, useState } from "react";
import type { Market } from "../catalog/index.ts";
import { useCountries } from "./data.ts";
import { standard } from "./rates.ts";
import { texts } from "./texts.ts";

type Settings = paths["/v1/admin/tax/markets/{market}"]["get"]["responses"][200]["content"]["application/json"];

export default function TaxOfMarket({ record }: { record: Market }) {
  const { data: me } = useMe();
  const [isOpen, setOpen] = useState(false);
  const countries = useCountries();
  const settings = useQuery({
    queryKey: ["tax.market", record.id],
    queryFn: () => askIfThere(shop.GET("/v1/admin/tax/markets/{market}", { params: { path: { market: record.id } } })),
  });
  if (!countries.data || settings.data === undefined) {
    const error = countries.error ?? settings.error;
    const again = () => void Promise.all([countries.refetch(), settings.refetch()]);
    return <Section>{error ? <Trouble error={error} again={again} /> : <Loading />}</Section>;
  }
  const known = new Set(countries.data.map((one) => one.country));
  const without = record.countries.filter((one) => !known.has(one));
  const classes = [...new Set([standard, ...countries.data.flatMap((one) => one.rates.map((rate) => rate.class))])].sort();
  const { data } = settings;
  return (
    <Section>
      {data ? (
        <Facts
          all={[
            { name: texts.included, value: data.prices_include_tax ? texts.withTax : texts.withoutTax },
            { name: texts.shippingTax, value: data.shipping_class ? texts.shippingClass(data.shipping_class) : texts.asGoods },
          ]}
        />
      ) : (
        <Message>{texts.notSet}</Message>
      )}
      {without.length > 0 ? <Message>{texts.noRates(without.map(showCountry).join(", "))}</Message> : null}
      {record.rest ? <p>{texts.rest}</p> : null}
      <p>
        <Link to="/tax/countries">{texts.toRates}</Link>
      </p>
      {me?.permissions.includes("tax.edit") ? <Button onClick={() => setOpen(true)}>{texts.change}</Button> : null}
      {isOpen ? <Change market={record.id} read={data} classes={classes} close={() => setOpen(false)} /> : null}
    </Section>
  );
}

function Section({ children }: { children: ReactNode }) {
  return (
    <section>
      <h2>{texts.title}</h2>
      {children}
    </section>
  );
}

function Change({ market, read, classes, close }: { market: string; read: Settings | null; classes: string[]; close: () => void }) {
  const queries = useQueryClient();
  // As it was read first, so that the version fits what somebody sees.
  const [first] = useState(read);
  const start = { included: first?.prices_include_tax === false ? "no" : "yes", shipping_class: first?.shipping_class ?? "" };
  const change = useChange(({ included, shipping_class }: typeof start, headers) =>
    ask(
      shop.PUT("/v1/admin/tax/markets/{market}", {
        params: { path: { market } },
        headers,
        body: { prices_include_tax: included === "yes", ...(shipping_class ? { shipping_class } : {}), ...(first ? { version: first.version } : {}) },
      }),
    ),
  );
  const own = useShopForm(
    start,
    async (values) => {
      try {
        await change.mutateAsync(values);
      } finally {
        // Also after a refusal, because somebody else may have changed it.
        await queries.invalidateQueries();
      }
    },
    close,
  );
  const { AppField, Send } = own.form;
  const included = [
    { value: "yes", label: texts.withTax },
    { value: "no", label: texts.withoutTax },
  ];
  // A class that has gone from all countries can stay.
  const all = [...new Set([...classes, ...(start.shipping_class ? [start.shipping_class] : [])])];
  const shipping = [{ value: "", label: texts.asGoods }, ...all.map((one) => ({ value: one, label: texts.shippingClass(one) }))];
  return (
    <Dialog title={texts.change} close={close}>
      <p>{texts.changeWhy}</p>
      <ShopForm of={own}>
        <AppField name="included">{(field) => <field.ChoiceField label={texts.included} choices={included} />}</AppField>
        <AppField name="shipping_class">{(field) => <field.ChoiceField label={texts.shippingTax} choices={shipping} />}</AppField>
        <div className="row">
          <Button onClick={close}>{texts.cancel}</Button>
          <Send>{texts.save}</Send>
        </div>
      </ShopForm>
    </Dialog>
  );
}
