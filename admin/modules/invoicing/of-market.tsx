/** The company that sells in a market, on its page. */
import { ask, askIfThere, Button, Dialog, Facts, Loading, Message, type paths, shop, ShopForm, showCountry, Trouble, useChange, useMe, useShopForm } from "@ecomminux/admin";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import type { Market } from "../catalog/index.ts";
import { texts } from "./texts.ts";

type Seller = paths["/v1/admin/invoicing/markets/{market}/seller"]["get"]["responses"][200]["content"]["application/json"];

export default function SellerOfMarket({ record }: { record: Market }) {
  const { data: me } = useMe();
  const [isOpen, setOpen] = useState(false);
  const { data, error, refetch } = useQuery({
    queryKey: ["invoicing.seller", record.id],
    queryFn: () => askIfThere(shop.GET("/v1/admin/invoicing/markets/{market}/seller", { params: { path: { market: record.id } } })),
  });
  return (
    <section>
      <h2>{texts.ofMarket}</h2>
      {data === undefined ? error ? <Trouble error={error} again={() => void refetch()} /> : <Loading /> : null}
      {data === null ? <Message>{texts.noSeller}</Message> : null}
      {data ? (
        <Facts
          all={[
            { name: texts.company, value: data.name },
            { name: texts.street, value: data.street },
            { name: texts.city, value: [data.postcode, data.city].filter(Boolean).join(" ") },
            { name: texts.country, value: showCountry(data.country) },
            { name: texts.ownTaxNumber, value: data.tax_number },
            { name: texts.invoicePrefix, value: data.invoice_prefix },
            { name: texts.creditPrefix, value: data.credit_prefix },
          ]}
        />
      ) : null}
      {data !== undefined && me?.permissions.includes("invoicing.edit") ? <Button onClick={() => setOpen(true)}>{data ? texts.change : texts.set}</Button> : null}
      {isOpen && data !== undefined ? <Change market={record.id} read={data} close={() => setOpen(false)} /> : null}
    </section>
  );
}

function Change({ market, read, close }: { market: string; read: Seller | null; close: () => void }) {
  const queries = useQueryClient();
  // As it was read first, so that the version fits what somebody sees.
  const [first] = useState(read);
  const start = {
    name: first?.name ?? "",
    street: first?.street ?? "",
    postcode: first?.postcode ?? "",
    city: first?.city ?? "",
    country: first?.country ?? "",
    tax_number: first?.tax_number ?? "",
    invoice_prefix: first?.invoice_prefix ?? "",
    credit_prefix: first?.credit_prefix ?? "",
  };
  const change = useChange(({ postcode, country, ...others }: typeof start, headers) =>
    ask(
      shop.PUT("/v1/admin/invoicing/markets/{market}/seller", {
        params: { path: { market } },
        headers,
        body: { ...others, country: country.trim().toUpperCase(), ...(postcode.trim() ? { postcode } : {}), ...(first ? { version: first.version } : {}) },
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
  const field = (name: keyof typeof start, label: string, hint?: string) => (
    <AppField name={name}>{(one) => <one.TextField label={label} autoComplete="off" {...(hint ? { hint } : {})} />}</AppField>
  );
  return (
    <Dialog title={first ? texts.change : texts.set} close={close}>
      <p>{first ? texts.laterOn : texts.firstTime}</p>
      <ShopForm of={own}>
        {field("name", texts.company)}
        {field("street", texts.street)}
        {field("postcode", texts.postcode)}
        {field("city", texts.city)}
        {field("country", texts.country, texts.countryHint)}
        {field("tax_number", texts.ownTaxNumber, texts.taxNumberHint)}
        {field("invoice_prefix", texts.invoicePrefix, texts.prefixHint)}
        {field("credit_prefix", texts.creditPrefix, texts.creditHint)}
        <div className="row">
          <Button onClick={close}>{texts.cancel}</Button>
          <Send>{texts.save}</Send>
        </div>
      </ShopForm>
    </Dialog>
  );
}
