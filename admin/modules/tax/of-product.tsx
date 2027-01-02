/** The tax class of a product, on its page. */
import { ask, Button, Dialog, Facts, Loading, Message, shop, ShopForm, showCountry, Trouble, useChange, useMe, useShopForm } from "@ecomminux/admin";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { type ReactNode, useState } from "react";
import type { Product } from "../catalog/index.ts";
import { choices, without } from "./classes.ts";
import { useCountries } from "./data.ts";
import { standard } from "./rates.ts";
import { texts } from "./texts.ts";

const own = texts.product;

export default function TaxOfProduct({ record }: { record: Product }) {
  const { data: me } = useMe();
  const [isOpen, setOpen] = useState(false);
  const countries = useCountries();
  const ofProduct = useQuery({
    queryKey: ["tax.product", record.id],
    queryFn: async () => {
      const { products } = await ask(shop.GET("/v1/admin/tax/products", { params: { query: { products: record.id } } }));
      // The shop names only those with a class of their own.
      return products[0]?.class ?? standard;
    },
  });
  if (!countries.data || !ofProduct.data) {
    const error = countries.error ?? ofProduct.error;
    const again = () => void Promise.all([countries.refetch(), ofProduct.refetch()]);
    return <Section>{error ? <Trouble error={error} again={again} /> : <Loading />}</Section>;
  }
  const name = ofProduct.data;
  const all = choices(countries.data, name);
  const asStandard = without(countries.data, name, Date.now());
  return (
    <Section>
      <Facts all={[{ name: own.class, value: name }]} />
      {asStandard.length > 0 ? <Message>{own.asStandard(name, asStandard.map(showCountry).join(", "))}</Message> : null}
      {all.length === 1 ? <p>{own.onlyStandard}</p> : null}
      <p>
        <Link to="/tax/countries">{texts.toRates}</Link>
      </p>
      {all.length > 1 && me?.permissions.includes("tax.edit") ? <Button onClick={() => setOpen(true)}>{own.change}</Button> : null}
      {isOpen ? <Change product={record.id} read={name} all={all} close={() => setOpen(false)} /> : null}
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

function Change({ product, read, all, close }: { product: string; read: string; all: readonly string[]; close: () => void }) {
  const queries = useQueryClient();
  const [start] = useState({ class: read });
  const change = useChange((body: { class: string; products: string[] }, headers) => ask(shop.PUT("/v1/admin/tax/products", { headers, body })));
  const form = useShopForm(
    start,
    async (chosen) => {
      if (chosen.class === start.class) return;
      try {
        await change.mutateAsync({ class: chosen.class, products: [product] });
      } finally {
        // Also after a refusal, because somebody else may have taken the class away.
        await queries.invalidateQueries();
      }
    },
    close,
  );
  const { AppField, Send } = form.form;
  return (
    <Dialog title={own.change} close={close}>
      <p>{own.changeWhy}</p>
      <ShopForm of={form}>
        <AppField name="class">{(field) => <field.ChoiceField label={own.class} choices={all.map((one) => ({ value: one, label: one }))} />}</AppField>
        <div className="row">
          <Button onClick={close}>{texts.cancel}</Button>
          <Send>{texts.save}</Send>
        </div>
      </ShopForm>
    </Dialog>
  );
}
